//! Spieler nach Drehbuch: Eine Gemeinschaft, deren Diplomatie eine feste Strategie führt,
//! wie es ein menschlicher Spieler täte. Wirtschaft, Rüstung und Flotten führt weiter die
//! KI; die Strategie handelt nur über gewöhnliche Befehle und wird von den anderen wie
//! jede Gemeinschaft beobachtet.
//!
//! - [`PlayerStyle::Diplomat`] sucht die Vereinigung: Verträge Stufe um Stufe mit den
//!   kulturell nächsten Gemeinschaften, Anteilstausch unter Investitionsvertrag, die
//!   Vereinigung unter eigener Führung, Schutz für Kleine; nie Krieg. Erklärt ihr jemand
//!   den Krieg, bietet sie Frieden an, ohne Bedingungen oder, wenn sie vorn liegt, gegen
//!   Tribut (Welten nimmt sie nie). Sie gibt nach, wenn der Krieg verloren ist, aber
//!   unterwirft sich erst, wenn er weit verloren ist, und tritt Welten erst ab, wenn sie
//!   deutlich zurückliegt. Wird sie klein und bedroht, sucht sie Schutz beim stärksten
//!   Partner, mit dem sie Verteidigung oder Union verbindet. Ihre Flotte hält sie zur
//!   Abschreckung auf dem Mehrfachen der Startflotte ([`super::diplomat_player`]).
//! - [`PlayerStyle::Conqueror`] erobert: Vom Jahr [`CONQUEST_FROM_YEAR`] an erklärt sie
//!   dem schwächsten ihrer drei nächsten freien Nachbarn den Krieg mit dem Ziel der
//!   Unterwerfung, sobald ihre Flotte dessen geschätzte erreicht, und fordert die
//!   Unterwerfung, sobald das Band es erlaubt, nach zwei Jahren mit Vorsprung wenigstens
//!   Tribut (genommene Welten bleiben genommen); ein Krieg, der nach vier Jahren nichts
//!   einbringt, endet ohne Bedingungen. Zwischen zwei Kriegen erholt sie sich, bis die
//!   Kriegsmüdigkeit gesunken ist. Vom Jahr 100 an wagt sie auch Stärkere. Den Rücken hält
//!   sie sich mit Handel und Nichtangriff frei, die sie Stärkeren anträgt und von jedem
//!   annimmt, den sie nicht angreift; wird ein Vertragspartner ihr Ziel, kündigt sie
//!   vorher und wartet die Frist ab. Schutz, Vereinigung und höhere Stufen lehnt sie ab;
//!   Kriege, die andere ihr erklären, beendet sie gern ohne Bedingungen. Ihre Flotten führt
//!   ein Drehbuch ([`super::ScriptedAct::Command`]).
//! - [`PlayerStyle::Holdout`] verweigert sich: Sie schlägt nichts vor und beantwortet
//!   nichts; Vorschläge an sie verfallen. Wirtschaft und Flotten führt weiter die KI. So
//!   prüft der Sweep, dass auch eine Partie mit einer Gemeinschaft, die nie verhandelt,
//!   genau einmal endet.

use super::Headless;
use crate::ai::AiState;
use crate::ai::diplomat::{may_propose, swap_deal};
use crate::clock::{DAYS_PER_MONTH, DAYS_PER_YEAR, TICKS_PER_DAY};
use crate::command::SimCommand;
use crate::diplomacy::rules::next_rung;
use crate::diplomacy::sight::{Ground, Perspective};
use crate::diplomacy::{Deal, PeaceTerms, TreatyKind, WarAim, proposals, war};
use crate::ids::PolityId;

/// Strategie eines Spielers nach Drehbuch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerStyle {
    /// Vereinigung durch Verträge, Beteiligungen und Schutz.
    Diplomat,
    /// Eroberung durch Kriege mit dem Ziel der Unterwerfung.
    Conqueror,
    /// Verweigerung: keine Vorschläge, keine Antworten.
    Holdout,
}

/// Vom Beginn dieses Jahres an erklärt der Eroberer Kriege.
pub const CONQUEST_FROM_YEAR: u64 = 20;

/// Ab diesem Verhältnis der eigenen Flotte zur oberen Schätzung der fremden erklärt der
/// Eroberer den Krieg.
const CONQUEST_ODDS: f32 = 1.0;

/// Schutz bietet der Diplomat auch bedrohten Partnern an, die weniger als diesen Anteil
/// seiner Macht haben.
const WARD_RATIO: f32 = 0.5;

/// Ist der Partner einer Union um diesen Faktor stärker, folgt ihm der Diplomat in der
/// Vereinigung, statt sie selbst zu führen.
const FOLLOW_RATIO: f32 = 1.25;

/// Ab dieser Kriegsmüdigkeit beginnt der Eroberer keinen neuen Krieg.
const REST_WEARINESS: f64 = 40.0;

/// Nach so vielen Monaten ohne Vorsprung, der Tribut erlaubt, beendet der Eroberer seinen
/// Krieg ohne Bedingungen.
const STALLED_MONTHS: u32 = 48;

/// Von diesem Jahr an genügt dem Eroberer dieses Verhältnis.
const LATE_YEAR: u64 = 100;
const LATE_ODDS: f32 = 0.6;

/// Übernimmt die Diplomatie von `who`: Die KI tut dort fortan nichts mehr.
pub fn take_over(sim: &mut Headless, who: PolityId) {
    sim.world_mut()
        .resource_mut::<AiState>()
        .diplomacy_hold
        .insert(who);
}

/// Ein Monatszug des Spielers nach Drehbuch.
pub fn play(sim: &mut Headless, who: PolityId, style: PlayerStyle) {
    let commands = {
        let world = sim.world();
        let Some(ground) = Ground::of_world(world) else {
            return;
        };
        let alive = ground
            .polities
            .list
            .get(who.index())
            .is_some_and(|polity| polity.alive);
        if !alive || !ground.diplomacy.is_free(who) {
            return;
        }
        if style == PlayerStyle::Holdout {
            return;
        }
        let mut commands = answers(&ground, who, style);
        match style {
            PlayerStyle::Diplomat => diplomat(&ground, who, &mut commands),
            PlayerStyle::Conqueror => conqueror(&ground, who, &mut commands),
            PlayerStyle::Holdout => {}
        }
        commands
    };
    for command in commands {
        sim.issue(who, command);
    }
}

/// Antworten auf offene Vorschläge an den Spieler, drei Tage nach Eingang.
fn answers(ground: &Ground, who: PolityId, style: PlayerStyle) -> Vec<SimCommand> {
    let levers = &ground.data.diplomacy.levers;
    ground
        .diplomacy
        .proposals
        .iter()
        .filter(|proposal| proposal.to == who && ground.day >= proposal.made_day + 3)
        .map(|proposal| {
            let other = proposal.from;
            let accept = match (style, &proposal.deal) {
                (PlayerStyle::Diplomat, Deal::Peace(terms)) if terms.yielder == Some(who) => {
                    // Nachgeben, wenn der Krieg verloren ist: Welten erst bei deutlichem
                    // Rückstand, die Unterwerfung erst, wenn er weit verloren ist.
                    let lead = war::lead_of(ground.diplomacy, ground.finance, levers, who, other);
                    if terms.subjugate {
                        lead <= -levers.terms_subjugate
                    } else if !terms.cede.is_empty() {
                        lead <= -levers.terms_tribute
                    } else {
                        lead <= -levers.terms_tribute / 2.0
                    }
                }
                (PlayerStyle::Diplomat, _) => true,
                (PlayerStyle::Conqueror, Deal::Peace(terms)) => {
                    let lead = war::lead_of(ground.diplomacy, ground.finance, levers, who, other);
                    // Kriege, die andere ihr erklärt haben, beendet sie gern ohne Bedingungen:
                    // Sie führt lieber ihren eigenen.
                    let theirs = ground
                        .diplomacy
                        .war_between(who, other)
                        .is_some_and(|known| known.attacker != who);
                    terms.yielder == Some(other)
                        || lead <= -30.0
                        || (theirs && terms.yielder != Some(who))
                }
                // Den Rücken frei halten: Handel und Nichtangriff mit jedem, mit dem sie
                // keinen Krieg führt.
                (
                    PlayerStyle::Conqueror,
                    Deal::Treaty(TreatyKind::Trade | TreatyKind::NonAggression),
                ) => !ground.diplomacy.is_at_war(other),
                (PlayerStyle::Conqueror | PlayerStyle::Holdout, _) => false,
            };
            SimCommand::AnswerProposal {
                proposal: proposal.id,
                accept,
            }
        })
        .collect()
}

/// Ein Vorschlag, wenn er zulässig und nichts Gleiches offen ist.
fn propose(ground: &Ground, who: PolityId, to: PolityId, deal: Deal, out: &mut Vec<SimCommand>) {
    if !may_propose(ground.diplomacy, who, to, &deal, ground.day) {
        return;
    }
    if proposals::check_deal(
        ground.data,
        ground.galaxy,
        ground.polities,
        ground.diplomacy,
        ground.finance,
        who,
        to,
        &deal,
    )
    .is_ok()
    {
        out.push(SimCommand::Propose { to, deal });
    }
}

/// Andere freie, lebende Gemeinschaften.
fn others(ground: &Ground, who: PolityId) -> Vec<PolityId> {
    ground
        .polities
        .alive()
        .map(|polity| polity.id)
        .filter(|id| *id != who && ground.diplomacy.is_free(*id))
        .collect()
}

fn diplomat(ground: &Ground, who: PolityId, out: &mut Vec<SimCommand>) {
    let levers = &ground.data.diplomacy.levers;
    let mut partners = others(ground, who);
    // Die kulturell Nächsten zuerst.
    partners.sort_by(|a, b| {
        ground
            .diplomacy
            .affinity(who, *b)
            .total_cmp(&ground.diplomacy.affinity(who, *a))
            .then(a.cmp(b))
    });
    for other in partners.iter().copied() {
        if let Some(known) = ground.diplomacy.war_between(who, other) {
            // Liegt sie vorn, verlangt sie Tribut, sonst Frieden ohne Bedingungen.
            let lead = war::lead_of(ground.diplomacy, ground.finance, levers, who, other);
            let band = war::terms_band(
                Some(known),
                lead,
                proposals::capital_taken(ground.diplomacy, ground.polities, who, other),
                who,
                levers,
            );
            let terms = if band.concessions {
                PeaceTerms {
                    yielder: Some(other),
                    cede: Vec::new(),
                    tribute_years: levers.terms_years / 2,
                    subjugate: false,
                }
            } else {
                PeaceTerms::white()
            };
            propose(ground, who, other, Deal::Peace(terms), out);
            continue;
        }
        let relation = ground.diplomacy.relation(who, other);
        if relation.is_some_and(|relation| {
            relation.has(TreatyKind::Union) && relation.merge_months >= levers.merge_hold_months
        }) {
            // Die Vereinigung unter eigener Führung; ist der Partner deutlich stärker,
            // folgt sie ihm: Ein großer Verbund aus Beitritten ist ihr Ziel, nicht der
            // eigene Vorrang.
            let own = ground.diplomacy.surveyed(who).power;
            let lead = if ground.power_estimate(Some(who), other) > FOLLOW_RATIO * own {
                other
            } else {
                who
            };
            propose(ground, who, other, Deal::Merge { lead }, out);
            continue;
        }
        // Schutz für Kleine, sobald gemessen ist, wer klein ist; ebenso für Schwächere,
        // die ihr schon Nichtangriff zugesagt haben und bedroht sind.
        let power = ground.diplomacy.surveyed(other).power;
        let own = ground.diplomacy.surveyed(who).power;
        let weaker_partner = power > 0.0
            && power < WARD_RATIO * own
            && ground
                .diplomacy
                .has_treaty(who, other, TreatyKind::NonAggression)
            && ground.picture(Perspective::Public, other, who).threat >= 0.5;
        if power > 0.0 && (power < levers.minor_share || weaker_partner) {
            propose(ground, who, other, Deal::Protectorate { ward: other }, out);
        }
        if let Some(kind) = next_rung(ground, who, other) {
            propose(ground, who, other, Deal::Treaty(kind), out);
        }
        if let Some(deal) = swap_deal(ground, who, other) {
            propose(ground, who, other, deal, out);
        }
    }
    shelter(ground, who, &partners, out);
}

/// Klein und bedroht: Schutz beim stärksten Partner, mit dem Verteidigung oder Union
/// besteht, einmal im Jahr.
fn shelter(ground: &Ground, who: PolityId, partners: &[PolityId], out: &mut Vec<SimCommand>) {
    let levers = &ground.data.diplomacy.levers;
    let own = ground.diplomacy.surveyed(who).power;
    if own <= 0.0 || own >= levers.minor_share || !(ground.day / DAYS_PER_MONTH).is_multiple_of(12)
    {
        return;
    }
    let threatened = partners.iter().any(|other| {
        ground.diplomacy.at_war(who, *other)
            || ground.picture(Perspective::Own, who, *other).threat >= 0.5
    });
    if !threatened {
        return;
    }
    let lord = partners
        .iter()
        .copied()
        .filter(|lord| {
            !ground.diplomacy.at_war(who, *lord)
                && !ground.diplomacy.is_at_war(*lord)
                && (ground.diplomacy.has_treaty(who, *lord, TreatyKind::Defence)
                    || ground.diplomacy.has_treaty(who, *lord, TreatyKind::Union))
        })
        .map(|lord| (ground.power_estimate(Some(who), lord), lord))
        .filter(|(power, _)| *power > own)
        .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
        .map(|(_, lord)| lord);
    if let Some(lord) = lord {
        propose(ground, who, lord, Deal::Protectorate { ward: who }, out);
    }
}

fn conqueror(ground: &Ground, who: PolityId, out: &mut Vec<SimCommand>) {
    let levers = &ground.data.diplomacy.levers;
    let day = ground.day;
    let rivals = others(ground, who);
    let at_war: Vec<PolityId> = rivals
        .iter()
        .copied()
        .filter(|other| ground.diplomacy.at_war(who, *other))
        .collect();
    for other in &at_war {
        let Some(known) = ground.diplomacy.war_between(who, *other) else {
            continue;
        };
        let lead = war::lead_of(ground.diplomacy, ground.finance, levers, who, *other);
        let band = war::terms_band(
            Some(known),
            lead,
            proposals::capital_taken(ground.diplomacy, ground.polities, who, *other),
            who,
            levers,
        );
        let months = war::months(known, day * TICKS_PER_DAY);
        let terms = if band.subjugation {
            Some(PeaceTerms {
                yielder: Some(*other),
                cede: Vec::new(),
                tribute_years: levers.terms_years / 2,
                subjugate: true,
            })
        } else if lead >= levers.terms_tribute && months >= 24 {
            // Genommene Welten bleiben genommen: Nach zwei Jahren nimmt sie Tribut und
            // sucht sich das nächste Ziel.
            Some(PeaceTerms {
                yielder: Some(*other),
                cede: Vec::new(),
                tribute_years: levers.terms_years / 2,
                subjugate: false,
            })
        } else if (lead <= -levers.terms_tribute && months >= 12)
            || (lead < levers.terms_tribute && months >= STALLED_MONTHS)
        {
            // Ein Krieg, der nichts einbringt, kostet nur: Frieden und Erholung.
            Some(PeaceTerms::white())
        } else {
            None
        };
        if let Some(terms) = terms {
            propose(ground, who, *other, Deal::Peace(terms), out);
        }
    }
    if !at_war.is_empty() || day < CONQUEST_FROM_YEAR * DAYS_PER_YEAR {
        return;
    }
    // Den Rücken frei halten: Stärkeren Handel und Nichtangriff antragen.
    let own_power = ground.diplomacy.surveyed(who).power;
    for other in &rivals {
        if ground.power_estimate(Some(who), *other) > own_power {
            for kind in [TreatyKind::Trade, TreatyKind::NonAggression] {
                if !ground.diplomacy.has_treaty(who, *other, kind) {
                    propose(ground, who, *other, Deal::Treaty(kind), out);
                    break;
                }
            }
        }
    }
    // Erst erholen: Mit hoher Kriegsmüdigkeit beginnt sie keinen neuen Krieg.
    if war::weariness(ground.finance, who) >= REST_WEARINESS {
        return;
    }
    // Der nächste freie Nachbar, mit dem keine Waffenruhe gilt.
    let Some(home) = ground
        .polities
        .get(who)
        .capital
        .map(|capital| ground.galaxy.planet(capital).system)
    else {
        return;
    };
    let hops = ground.galaxy.hops_from(home);
    // Unter den drei nächsten Nachbarn der schwächste.
    let mut near: Vec<(u32, PolityId)> = rivals
        .iter()
        .copied()
        .filter(|other| ground.diplomacy.truce_until(who, *other, day).is_none())
        .filter_map(|other| {
            let seat = ground.polities.get(other).capital?;
            let distance = hops
                .get(ground.galaxy.planet(seat).system.index())
                .copied()?;
            Some((distance, other))
        })
        .collect();
    near.sort();
    let target = near
        .into_iter()
        .take(3)
        .map(|(_, other)| (ground.power_estimate(Some(who), other), other))
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(_, other)| other);
    let Some(target) = target else {
        return;
    };
    let own = ground.diplomacy.surveyed(who).fleet_value;
    let foe = ground.fleet_estimate(Some(who), target).hi;
    // Spät in der Partie, wenn sie nicht mehr wächst, wagt sie auch den Ebenbürtigen.
    let odds = if day >= LATE_YEAR * DAYS_PER_YEAR {
        LATE_ODDS
    } else {
        CONQUEST_ODDS
    };
    if own < odds * foe {
        return;
    }
    // Wer mit ihr Verträge hält, dem kündigt sie zuerst und wartet die Frist ab.
    if let Some(relation) = ground.diplomacy.relation(who, target)
        && let Some(base) = TreatyKind::ALL.into_iter().find(|kind| relation.has(*kind))
    {
        let ending =
            relation.treaties[base.index()].is_some_and(|treaty| treaty.ends_day.is_some());
        if !ending {
            out.push(SimCommand::CancelTreaty {
                with: target,
                kind: base,
            });
        }
        return;
    }
    out.push(SimCommand::DeclareWarWithAim {
        target,
        aim: WarAim::Subjugation,
    });
}
