//! Öffentliche Regeln der Führung: was jede Gemeinschaft über die Gründerzeit, die Reife
//! einer Vertragsstufe und den Frieden im Krieg um Unterwerfung weiß.
//!
//! Die KI hält sich an diese Regeln, und die Beobachter kennen sie: Eine Antwort, die
//! eine Regel vorschreibt, verrät über die Haltung nichts und geht nicht als Indiz ein
//! (siehe `command::answer`). Dieses Modul kennt keine verborgene Haltung.

use super::occasion::DeclineReason;
use super::relations::{TreatyKind, WarAim};
use super::sight::Ground;
use super::{Deal, Proposal, war};
use crate::clock::{DAYS_PER_YEAR, TICKS_PER_DAY};
use crate::data::GameData;
use crate::ids::PolityId;

/// Ist die Gründerzeit vorbei? In ihr besiedeln die Gemeinschaften nur: Sie tragen keine
/// Bindungen an und gehen keine ein; Frieden schließen sie.
pub fn strategy_open(data: &GameData, day: u64) -> bool {
    day >= data.diplomacy.levers.founding_years * DAYS_PER_YEAR
}

/// Ist diese Stufe reif? Ihre Voraussetzungen haben lange genug gehalten
/// (`rung_hold_months`), und eine Union verlangt kulturelle Nähe
/// (`Diplomacy::merge_affinity_needed`). Vertrauen wächst nicht schneller.
pub fn rung_ripe(ground: &Ground, a: PolityId, b: PolityId, kind: TreatyKind) -> bool {
    let levers = &ground.data.diplomacy.levers;
    // Eine Union nur mit kulturell Nahen: Sie soll in die Vereinigung führen können.
    if kind == TreatyKind::Union
        && ground.diplomacy.affinity(a, b) < ground.diplomacy.merge_affinity_needed(levers, a, b)
    {
        return false;
    }
    let hold = u64::from(levers.rung_hold_months) * 30;
    let Some(relation) = ground.diplomacy.relation(a, b) else {
        return true;
    };
    kind.requires().iter().all(|need| {
        relation
            .treaty(*need)
            .is_some_and(|treaty| ground.day >= treaty.since_day + hold)
    })
}

/// Kann `from` diesen Vorschlag jetzt machen (nichts Gleiches offen, keine Sperre nach
/// einer Ablehnung)?
pub fn may_propose(
    diplomacy: &super::Diplomacy,
    from: PolityId,
    to: PolityId,
    deal: &Deal,
    day: u64,
) -> bool {
    let code = deal.code();
    !diplomacy
        .proposals_between(from, to)
        .any(|open| open.deal.code() == code)
        && diplomacy
            .blocked
            .get(&(from, to, code))
            .is_none_or(|until| *until <= day)
}

/// Nächste Vertragsstufe, die die beiden jetzt schließen könnten.
pub fn next_rung(ground: &Ground, a: PolityId, b: PolityId) -> Option<TreatyKind> {
    TreatyKind::ALL.into_iter().find(|kind| {
        super::treaties::check_treaty(ground.diplomacy, ground.polities, a, b, *kind).is_ok()
            && rung_ripe(ground, a, b, *kind)
    })
}

/// Führt `me` einen Krieg um die Unterwerfung des Absenders, hat die halbe Frist nicht
/// verbraucht und ist noch nicht müde oder liegt vorn? Dann nimmt sie keinen Frieden an,
/// der ihr die Unterwerfung nicht bringt. Nach der halben Frist nimmt sie, was der
/// Vorsprung erlaubt.
pub fn presses_on(ground: &Ground, me: PolityId, proposal: &Proposal) -> bool {
    let levers = &ground.data.diplomacy.levers;
    let Deal::Peace(terms) = &proposal.deal else {
        return false;
    };
    let Some(known) = ground.diplomacy.war_between(me, proposal.from) else {
        return false;
    };
    let lead = war::lead_of(ground.diplomacy, ground.finance, levers, me, proposal.from);
    let early = war::months(known, ground.day * TICKS_PER_DAY) < levers.war_max_months / 2;
    let fresh = war::weariness(ground.finance, me) < 50.0;
    known.attacker == me
        && known.aim == WarAim::Subjugation
        && !(terms.subjugate && terms.yielder == Some(proposal.from))
        && early
        && (fresh || lead >= levers.terms_tribute)
}

/// Schreibt eine öffentliche Regel die Ablehnung dieses Vorschlags an `me` vor? Dann der
/// Grund. In der Gründerzeit wird nur über Frieden verhandelt; eine Vertragsstufe, die
/// noch nicht reif ist, nimmt niemand an; im Krieg um Unterwerfung nimmt der Angreifer
/// keinen Frieden ohne sie, solange er drängt ([`presses_on`]).
pub fn declined_by_rule(
    ground: &Ground,
    me: PolityId,
    proposal: &Proposal,
) -> Option<DeclineReason> {
    match &proposal.deal {
        // Im Endkampf gibt es keinen Frieden ohne Unterwerfung.
        Deal::Peace(terms)
            if !terms.subjugate && ground.diplomacy.is_last_stand(me, proposal.from) =>
        {
            Some(DeclineReason::LastStand)
        }
        Deal::Peace(_) => presses_on(ground, me, proposal).then_some(DeclineReason::Ahead),
        _ if !strategy_open(ground.data, ground.day) => Some(DeclineReason::Founding),
        Deal::Treaty(kind) if !rung_ripe(ground, me, proposal.from, *kind) => Some(
            if *kind == TreatyKind::Union && rung_ripe_but_culture(ground, me, proposal.from) {
                DeclineReason::CulturalDistance
            } else {
                DeclineReason::RungTooHigh
            },
        ),
        _ => None,
    }
}

/// Fehlt einer Union nur die kulturelle Nähe?
fn rung_ripe_but_culture(ground: &Ground, a: PolityId, b: PolityId) -> bool {
    let levers = &ground.data.diplomacy.levers;
    ground.diplomacy.affinity(a, b) < ground.diplomacy.merge_affinity_needed(levers, a, b)
}
