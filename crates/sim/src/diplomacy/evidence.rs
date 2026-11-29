//! Öffentliche Taten, Dossiers und Indizien.
//!
//! Jede diplomatische Tat (Kriegserklärung, Kriegsziel, Antrag einer Bindung, Antwort auf
//! einen Vorschlag) wird mit dem öffentlichen Bild der Lage festgehalten, in der sie
//! geschah ([`Act`]). Täglich bewerten die Beobachter die Taten des Vortags: Für jede der
//! vier Grundhaltungen fragt [`super::occasion::log_likelihood`], wie gut sie die Tat
//! erklärt, und das Dossier des Beobachters ([`Dossier`]) verschiebt sich zugunsten der
//! besser erklärenden (`logit += k · Sichtbarkeit · ln P`, verschoben auf höchstens 0 und
//! begrenzt auf −3). Die Einschätzung ist der Softmax der Logits, ihre Unsicherheit
//! ±0,35/√(1 + Gewicht). Indizien verblassen mit `half_life_months`.
//!
//! Dieses Modul kennt keine verborgene Haltung: Es sieht nur, was getan wurde.

use super::occasion::{Archetype, Observed, Occasion, log_likelihood};
use crate::data::{ArchetypeDef, DiplomacyLevers};
use crate::ids::PolityId;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Art einer Tat und des Indizes, das sie hinterlässt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActKind {
    /// Kriegserklärung (Eröffnung: Zuschlagen).
    Strike,
    /// Antrag einer Bindung, der erste eines Jahres (Eröffnung: Binden).
    Bind,
    /// Kriegsziel bei der Erklärung.
    Aim,
    /// Antwort auf einen Vorschlag.
    Answer,
    /// Rüstung im Verhältnis zur Bedrohung (stetig).
    Arming,
    /// Ein Jahr ohne Kriegserklärung und ohne Annäherung (Eröffnung: Abwarten).
    Restraint,
    /// Ein verhängtes Embargo.
    Embargo,
}

impl ActKind {
    pub fn label(self) -> &'static str {
        match self {
            ActKind::Strike => "Kriegserklärung",
            ActKind::Bind => "Annäherung",
            ActKind::Aim => "Kriegsziel",
            ActKind::Answer => "Antwort",
            ActKind::Arming => "Rüstung",
            ActKind::Restraint => "Zurückhaltung",
            ActKind::Embargo => "Embargo",
        }
    }

    /// Gewicht des Indizes nach `diplomacy.ron`.
    pub fn weight(self, levers: &DiplomacyLevers) -> f32 {
        let weights = &levers.clue_weight;
        match self {
            ActKind::Strike | ActKind::Bind | ActKind::Restraint | ActKind::Embargo => {
                weights.opening
            }
            ActKind::Aim => weights.terms,
            ActKind::Answer => weights.answer,
            ActKind::Arming => weights.continuous,
        }
    }
}

/// Wer eine Tat sieht.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Audience {
    /// Alle, auch das öffentliche Bild.
    Public,
    /// Nur der, dem sie galt (eine abgelehnte Anfrage etwa).
    Counterpart,
}

/// Eine diplomatische Tat mit dem öffentlichen Bild der Lage, in der sie geschah.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Act {
    pub day: u64,
    pub actor: PolityId,
    pub toward: PolityId,
    pub kind: ActKind,
    pub occasion: Occasion,
    pub observed: Observed,
    pub audience: Audience,
    /// Quelle in Worten, für das Indiz („lehnt den Vertrag Handel ab“).
    pub source: String,
}

/// Ein Indiz im Dossier: was die Einschätzung bewegt hat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clue {
    pub day: u64,
    pub kind: ActKind,
    pub toward: PolityId,
    /// Änderung der Einschätzung je Grundhaltung (Reihenfolge von [`Archetype::ALL`]).
    pub delta: [f32; 4],
    pub source: String,
}

impl Clue {
    /// Die Grundhaltung, für die das Indiz am stärksten spricht.
    pub fn points_to(&self) -> Archetype {
        let best = (0..4)
            .max_by(|a, b| self.delta[*a].total_cmp(&self.delta[*b]))
            .unwrap_or(0);
        Archetype::from_index(best)
    }
}

/// Was ein Beobachter aus den Taten einer Gemeinschaft schließt.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Dossier {
    /// Logits je Grundhaltung.
    pub logit: [f32; 4],
    /// Gesammeltes Gewicht der Indizien.
    pub weight: f32,
    /// Geglättete Überraschung: wie schlecht die bisherige Einschätzung die jüngsten Taten
    /// vorhersagte, über das Erwartete hinaus.
    pub surprise: f32,
    /// Tag, an dem die Einschätzung zuletzt als überholt galt.
    pub break_day: Option<u64>,
    /// Jüngste Indizien, älteste zuerst.
    pub clues: VecDeque<Clue>,
}

impl Dossier {
    /// Einschätzung: Wahrscheinlichkeit je Grundhaltung (Softmax der Logits).
    pub fn belief(&self) -> [f32; 4] {
        let top = self.logit.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let exp = self.logit.map(|logit| (logit - top).exp());
        let sum: f32 = exp.iter().sum();
        exp.map(|value| value / sum)
    }

    /// Halbe Breite der Unsicherheit jeder Einschätzung.
    pub fn band(&self) -> f32 {
        0.35 / (1.0 + self.weight.max(0.0)).sqrt()
    }

    /// Vertrauen, das die Einschätzung rechtfertigt: Σ Einschätzung · Vertragstreue.
    pub fn trust(&self, profiles: &[ArchetypeDef]) -> f32 {
        self.belief()
            .iter()
            .zip(profiles)
            .map(|(belief, profile)| belief * profile.honor)
            .sum()
    }

    /// Bewertet eine beobachtete Tat und legt das Indiz ab. `visibility` 0..1: wie
    /// deutlich der Beobachter sie sah.
    pub fn observe(
        &mut self,
        act: &Act,
        visibility: f32,
        profiles: &[ArchetypeDef],
        levers: &DiplomacyLevers,
    ) {
        let k = act.kind.weight(levers) * visibility.clamp(0.0, 1.0);
        if k <= 0.0 || profiles.len() < 4 {
            return;
        }
        // Bewertet wird mit den weicheren Hebeln der Beobachter.
        let seen = levers.for_observers();
        let mut ll = [0.0f32; 4];
        for (slot, profile) in ll.iter_mut().zip(profiles) {
            *slot = log_likelihood(profile, &act.occasion, act.observed, &seen);
        }
        let top = ll.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        if !top.is_finite() {
            return;
        }
        let before = self.belief();
        // Überraschung: Wie unwahrscheinlich war die Tat nach der bisherigen Einschätzung,
        // gemessen an dem, was diese Einschätzung im Mittel erwartete?
        if !matches!(act.occasion, Occasion::Arming { .. }) {
            let predicted: f32 = before
                .iter()
                .zip(ll)
                .map(|(belief, ll)| belief * ll.exp())
                .sum();
            let surprisal = -predicted.max(1e-6).ln();
            let options = act.occasion.options().len().max(2) as f32;
            let expected = options.ln() * 0.5;
            self.surprise += 0.3 * (surprisal - expected - self.surprise);
            if self.surprise > levers.surprise_break && self.weight > 2.0 {
                self.break_day = Some(act.day);
                self.logit = self.logit.map(|logit| logit * 0.5);
                self.weight *= 0.5;
                self.surprise = 0.0;
            }
        }
        for (logit, ll) in self.logit.iter_mut().zip(ll) {
            *logit += k * (ll - top).clamp(-3.0, 0.0);
        }
        // Die Logits nur relativ: der größte bei 0, damit nichts davonläuft.
        let top = self.logit.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        self.logit = self.logit.map(|logit| logit - top);
        self.weight += k;
        let after = self.belief();
        let mut delta = [0.0; 4];
        for index in 0..4 {
            delta[index] = after[index] - before[index];
        }
        self.clues.push_back(Clue {
            day: act.day,
            kind: act.kind,
            toward: act.toward,
            delta,
            source: act.source.clone(),
        });
        while self.clues.len() > levers.clues_kept {
            self.clues.pop_front();
        }
    }

    /// Monatlich: Alte Indizien verblassen. Die Logits und das Gewicht schrumpfen mit der
    /// Halbwertszeit; die Einschätzung kehrt so langsam zur Gleichverteilung zurück.
    pub fn decay(&mut self, levers: &DiplomacyLevers) {
        let factor = 0.5f32.powf(1.0 / levers.half_life_months.max(1.0));
        self.logit = self.logit.map(|logit| logit * factor);
        self.weight *= factor;
        self.surprise *= factor;
    }

    /// Die führende Grundhaltung und ihre Einschätzung.
    pub fn leading(&self) -> (Archetype, f32) {
        let belief = self.belief();
        let best = (0..4)
            .max_by(|a, b| belief[*a].total_cmp(&belief[*b]).then(b.cmp(a)))
            .unwrap_or(0);
        (Archetype::from_index(best), belief[best])
    }
}

/// Monatlich: Zurückhaltung als Tat. Zu ihrem Monat im Jahr (dem Monat, in dem auch die
/// KI ihre Eröffnung gegenüber der anderen wählt: (7i + 3j) mod 12) hat sich jede freie
/// Gemeinschaft `i` gegenüber jeder freien `j` zurückgehalten, wenn sie ihr seit einem Jahr
/// weder den Krieg erklärt noch etwas anderes als Frieden vorgeschlagen hat. Nicht in der
/// Gründerzeit, nicht im Krieg (wer Krieg führt, eröffnet keinen zweiten). Was die Lage
/// verwehrt, rechnet die Gelegenheit [`Occasion::Restraint`] dem Abwarten zu. Gilt für
/// jede Gemeinschaft gleich, ob die KI sie führt oder ein Mensch.
pub fn restraint_acts(ground: &super::sight::Ground) -> Vec<Act> {
    let day = ground.day;
    // Im ersten Jahr nach der Gründerzeit gibt es noch kein Jahr, in dem man sich hätte
    // zurückhalten können.
    let founding = ground.data.diplomacy.levers.founding_years * crate::clock::DAYS_PER_YEAR;
    if day < founding + crate::clock::DAYS_PER_YEAR {
        return Vec::new();
    }
    let month = (day / crate::clock::DAYS_PER_MONTH) % 12;
    let free: Vec<PolityId> = ground
        .polities
        .alive()
        .map(|polity| polity.id)
        .filter(|id| ground.diplomacy.is_free(*id))
        .collect();
    let mut acts = Vec::new();
    for actor in free.iter().copied() {
        if ground.diplomacy.is_at_war(actor) {
            continue;
        }
        for other in free.iter().copied().filter(|other| *other != actor) {
            if (7 * actor.index() as u64 + 3 * other.index() as u64) % 12 != month {
                continue;
            }
            let recent = ground
                .diplomacy
                .last_approach
                .get(&(actor, other))
                .is_some_and(|last| day < last + crate::clock::DAYS_PER_YEAR);
            if recent {
                continue;
            }
            let picture = ground.picture(super::sight::Perspective::Public, actor, other);
            // Eine Stufe, die `actor` jetzt antragen könnte (reif und nach einer Ablehnung
            // nicht gesperrt).
            let rung = super::rules::next_rung(ground, actor, other).filter(|kind| {
                super::rules::may_propose(
                    ground.diplomacy,
                    actor,
                    other,
                    &super::Deal::Treaty(*kind),
                    day,
                )
            });
            acts.push(Act {
                day,
                actor,
                toward: other,
                kind: ActKind::Restraint,
                occasion: Occasion::Restraint { picture, rung },
                observed: Observed::Option(super::occasion::WAIT),
                audience: Audience::Public,
                source: format!(
                    "hält sich gegenüber {} zurück",
                    ground.polities.get(other).name
                ),
            });
        }
    }
    acts
}

/// Einmal im Jahr: Rüstung als stetige Tat (nur mit `continuous_evidence`). Jede freie
/// Gemeinschaft, die keinen Krieg führt, zeigt in ihrem Monat ((5i + 2) mod 12), wie viel
/// Flotte sie im Verhältnis zu ihrer Wirtschaft hält: Anteil an allen Flotten durch Anteil
/// an allen Einnahmen, beides aus der öffentlichen Messung. Die Führung rüstet nach ihrer
/// Haltung um den Faktor (arm0 + arm1 · Bedrohung) gegen das Mittel der vier
/// Grundhaltungen; der Beobachter rechnet das Verhältnis mit diesem Mittel auf das Maß der
/// Profile um und vergleicht ([`Occasion::Arming`]). Krieg, Verluste und Rüstung für einen
/// Schlag verzerren die Zahl; die Streuung `blur` trägt dem Rechnung. Nicht in der
/// Gründerzeit: Da rüsten alle gleich.
pub fn arming_acts(ground: &super::sight::Ground) -> Vec<Act> {
    let levers = &ground.data.diplomacy.levers;
    let day = ground.day;
    let founding = levers.founding_years * crate::clock::DAYS_PER_YEAR;
    if !levers.continuous_evidence || day < founding + crate::clock::DAYS_PER_YEAR {
        return Vec::new();
    }
    let month = (day / crate::clock::DAYS_PER_MONTH) % 12;
    let profiles = anchored_profiles(ground.data);
    let free: Vec<PolityId> = ground
        .polities
        .alive()
        .map(|polity| polity.id)
        .filter(|id| ground.diplomacy.is_free(*id))
        .collect();
    let mut acts = Vec::new();
    for actor in free.iter().copied() {
        if (5 * actor.index() as u64 + 2) % 12 != month || ground.diplomacy.is_at_war(actor) {
            continue;
        }
        let entry = ground.diplomacy.surveyed(actor);
        let Some(other) = free.iter().copied().find(|other| *other != actor) else {
            continue;
        };
        if entry.econ_share <= 0.0 || profiles.is_empty() {
            continue;
        }
        let threat = ground
            .picture(super::sight::Perspective::Public, actor, other)
            .threat;
        let mean = profiles
            .iter()
            .map(|profile| profile.arm0 + profile.arm1 * threat)
            .sum::<f32>()
            / profiles.len() as f32;
        let relative = entry.fleet_share / entry.econ_share;
        acts.push(Act {
            day,
            actor,
            toward: actor,
            kind: ActKind::Arming,
            occasion: Occasion::Arming {
                threat,
                blur: ARMING_BLUR,
            },
            observed: Observed::Value(relative * mean),
            audience: Audience::Public,
            source: format!(
                "hält {:.0} % aller Flotten bei {:.0} % aller Einnahmen",
                100.0 * entry.fleet_share,
                100.0 * entry.econ_share
            ),
        });
    }
    acts
}

/// Zusätzliche Streuung der Rüstung als Indiz: Krieg, Verluste und Werftzeiten verzerren
/// das Verhältnis von Flotte und Wirtschaft.
const ARMING_BLUR: f32 = 0.06;

/// Die vier Annahmen der Beobachter: Jede Gemeinschaft beginnt mit einer der vier
/// Grundhaltungen als Schwerpunkt (`anchor_main`, die übrigen je `anchor_rest`), so steht
/// es in `diplomacy.ron`. Beobachter messen Taten an diesen Mischungen, nicht an den reinen
/// Profilen: Welche Grundhaltung eine Gemeinschaft wirklich trägt, wissen sie nicht.
pub fn anchored_profiles(data: &crate::data::GameData) -> Vec<ArchetypeDef> {
    let levers = &data.diplomacy.levers;
    let archetypes = &data.diplomacy.archetypes;
    (0..archetypes.len())
        .map(|main| {
            let mut weights = vec![levers.anchor_rest.max(0.0); archetypes.len()];
            weights[main] = levers.anchor_main.max(0.0);
            let sum: f32 = weights.iter().sum();
            if sum > 0.0 {
                weights.iter_mut().for_each(|weight| *weight /= sum);
            }
            ArchetypeDef::blend(archetypes, &weights)
        })
        .collect()
}

/// Stellt eine Tat zur Bewertung ein. Bewertet wird am nächsten Tagesbeginn.
pub fn log_act(diplomacy: &mut super::Diplomacy, act: Act) {
    diplomacy.pending_acts.push(act);
}

/// Täglich: Die Beobachter bewerten die eingestellten Taten. Wer eine Tat sieht, hängt an
/// ihrem Publikum; der Täter bewertet sich nicht selbst. Danach stehen die Taten im
/// öffentlichen Protokoll (auch die nicht öffentlichen: Das Protokoll ist Geschichte, die
/// Oberfläche zeigt nur, was der Betrachter sehen durfte).
pub fn score_pending(
    diplomacy: &mut super::Diplomacy,
    polities: &crate::polity::Polities,
    data: &crate::data::GameData,
) {
    let profiles = &anchored_profiles(data);
    let levers = &data.diplomacy.levers;
    let acts = std::mem::take(&mut diplomacy.pending_acts);
    for act in acts {
        for observer in polities.alive().map(|polity| polity.id) {
            if observer == act.actor
                || (act.audience == Audience::Counterpart && observer != act.toward)
            {
                continue;
            }
            diplomacy
                .dossiers
                .entry((observer, act.actor))
                .or_default()
                .observe(&act, 1.0, profiles, levers);
        }
        if act.audience == Audience::Public {
            diplomacy
                .public_face
                .entry(act.actor)
                .or_default()
                .observe(&act, 1.0, profiles, levers);
        }
        diplomacy.acts.push_back(act);
        while diplomacy.acts.len() > levers.acts_kept {
            diplomacy.acts.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;
    use crate::diplomacy::occasion::{Answering, Picture, choice_probs};
    use crate::diplomacy::relations::TreatyKind;
    use crate::rng::{Domain, Rng};

    fn varied_picture(rng: &mut Rng) -> Picture {
        Picture {
            ratio: (rng.f64() as f32 - 0.5) * 2.0,
            trend_gap: (rng.f64() as f32 - 0.5) * 0.1,
            share_me: 0.2,
            share_other: 0.2,
            own_fleet: 100.0,
            other_fleet: (
                50.0 + 100.0 * rng.f64() as f32,
                150.0 + 100.0 * rng.f64() as f32,
            ),
            hops: 2.0 + 4.0 * rng.f64() as f32,
            dep: 0.4 * rng.f64() as f32,
            aff: 0.5 + 0.5 * rng.f64() as f32,
            trust: 0.4 + 0.4 * rng.f64() as f32,
            tension: 50.0 * rng.f64() as f32,
            want: 0.5 * rng.f64() as f32,
            rungs: (3.0 * rng.f64()).floor() as f32,
            lead: (rng.f64() as f32 - 0.5) * 80.0,
            weariness: 60.0 * rng.f64() as f32,
            ..Picture::default()
        }
    }

    fn occasion(rng: &mut Rng) -> Occasion {
        let picture = varied_picture(rng);
        match (rng.f64() * 4.0) as usize {
            0 => Occasion::Opening(picture),
            1 => Occasion::Aim(picture),
            2 => Occasion::Answer(
                Answering::Treaty(TreatyKind::ALL[(rng.f64() * 6.0) as usize]),
                picture,
            ),
            _ => Occasion::Answer(
                Answering::Peace {
                    cost: 0.4 * rng.f64() as f32,
                    gain: 0.0,
                },
                picture,
            ),
        }
    }

    fn draw(probs: &[f32], roll: f64) -> usize {
        let mut acc = 0.0;
        for (index, p) in probs.iter().enumerate() {
            acc += *p as f64;
            if roll < acc {
                return index;
            }
        }
        probs.len() - 1
    }

    fn act(occasion: Occasion, option: usize, day: u64) -> Act {
        Act {
            day,
            actor: PolityId(1),
            toward: PolityId(0),
            kind: match occasion {
                Occasion::Opening(_) => ActKind::Bind,
                Occasion::Aim(_) => ActKind::Aim,
                _ => ActKind::Answer,
            },
            occasion,
            observed: Observed::Option(option),
            audience: Audience::Public,
            source: "Prüfung".into(),
        }
    }

    #[test]
    fn an_observer_converges_on_the_true_archetype() {
        let data = GameData::load_workspace().unwrap();
        let (profiles, levers) = (&data.diplomacy.archetypes, &data.diplomacy.levers);
        for truth in Archetype::ALL {
            let mut hits = 0;
            for seed in 0..6u64 {
                let mut rng = Rng::stream(seed, Domain::Diplomacy, truth.index() as u64, 7);
                let mut dossier = Dossier::default();
                for day in 0..120 {
                    let occasion = occasion(&mut rng);
                    let probs = choice_probs(&profiles[truth.index()], &occasion, levers);
                    let option = draw(&probs, rng.f64());
                    dossier.observe(&act(occasion, option, day), 1.0, profiles, levers);
                }
                if dossier.leading().0 == truth {
                    hits += 1;
                }
                assert!(dossier.band() < 0.1);
            }
            assert!(hits >= 5, "{truth:?}: nur {hits} von 6 erkannt");
        }
    }

    #[test]
    fn random_acts_do_not_single_out_an_archetype() {
        let data = GameData::load_workspace().unwrap();
        let (profiles, levers) = (&data.diplomacy.archetypes, &data.diplomacy.levers);
        // Taten ohne jeden Bezug zur Lage: Jede Wahl gleich wahrscheinlich.
        let mut leaders = [0usize; 4];
        let mut confident = 0;
        for seed in 0..12u64 {
            let mut rng = Rng::stream(seed, Domain::Diplomacy, 99, 3);
            let mut dossier = Dossier::default();
            for day in 0..120 {
                let occasion = occasion(&mut rng);
                let options = occasion.options().len();
                let option = ((rng.f64() * options as f64) as usize).min(options - 1);
                dossier.observe(&act(occasion, option, day), 1.0, profiles, levers);
                dossier.decay(levers);
            }
            let (leader, belief) = dossier.leading();
            leaders[leader.index()] += 1;
            if belief > 0.9 {
                confident += 1;
            }
        }
        // Zufall ist niemandes Handschrift: Keine Haltung wird fast sicher, oder die
        // Einschätzung bricht immer wieder als überholt zusammen.
        assert!(
            confident <= 6,
            "{confident} von 12 Dossiers sicher: {leaders:?}"
        );
    }

    #[test]
    fn decay_returns_toward_uniform() {
        let data = GameData::load_workspace().unwrap();
        let levers = &data.diplomacy.levers;
        let mut dossier = Dossier {
            logit: [0.0, -2.0, -2.0, -2.0],
            weight: 10.0,
            ..Dossier::default()
        };
        let first = dossier.belief()[0];
        for _ in 0..120 {
            dossier.decay(levers);
        }
        assert!(dossier.belief()[0] < first);
        assert!(dossier.weight < 3.0);
        assert!((Dossier::default().belief()[0] - 0.25).abs() < 1e-6);
    }
}
