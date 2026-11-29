//! Chronik: was in der Galaxie geschah. Quelle für Ereignislog und Headless-Ausgabe.

use crate::ids::{PolityId, SystemId};
use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChronicleKind {
    Info,
    Colony,
    Economy,
    Finance,
    Cohesion,
    Tech,
    War,
    Diplomacy,
    End,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChronicleEntry {
    pub tick: u64,
    pub kind: ChronicleKind,
    pub polity: Option<PolityId>,
    pub system: Option<SystemId>,
    pub text: String,
}

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Chronicle {
    /// Die jüngsten Einträge, älteste zuerst.
    pub entries: VecDeque<ChronicleEntry>,
    /// Zahl aller je geschriebenen Einträge.
    pub total: u64,
    /// Texte, die [`Chronicle::push_unless_recent`] zuletzt schrieb, mit ihrem Takt: Die
    /// Einträge selbst fallen nach [`Chronicle::CAPACITY`] heraus, oft schon vor Ablauf
    /// des Fensters.
    #[serde(default)]
    pub repeats: std::collections::BTreeMap<String, u64>,
}

impl Chronicle {
    /// So viele Einträge bleiben im Zustand; ältere fallen heraus.
    pub const CAPACITY: usize = 400;

    pub fn push(
        &mut self,
        tick: u64,
        kind: ChronicleKind,
        polity: Option<PolityId>,
        system: Option<SystemId>,
        text: impl Into<String>,
    ) {
        if self.entries.len() >= Self::CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(ChronicleEntry {
            tick,
            kind,
            polity,
            system,
            text: text.into(),
        });
        self.total += 1;
    }

    /// Wie [`Chronicle::push`], aber nur, wenn derselbe Text nicht schon innerhalb der
    /// letzten `window` Takte steht: Wiederholte Angebote und Absagen eines langen Krieges
    /// stehen einmal im Jahr in der Chronik, nicht bei jedem Mal. Meldet, ob geschrieben
    /// wurde.
    pub fn push_unless_recent(
        &mut self,
        tick: u64,
        window: u64,
        kind: ChronicleKind,
        polity: Option<PolityId>,
        text: impl Into<String>,
    ) -> bool {
        let text = text.into();
        let since = tick.saturating_sub(window);
        self.repeats.retain(|_, written| *written >= since);
        let recent = self.repeats.contains_key(&text)
            || self
                .entries
                .iter()
                .rev()
                .take_while(|entry| entry.tick >= since)
                .any(|entry| entry.kind == kind && entry.text == text);
        if recent {
            return false;
        }
        self.repeats.insert(text.clone(), tick);
        self.push(tick, kind, polity, None, text);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeated_text_stays_out_even_after_its_entry_fell_out_of_the_chronicle() {
        let mut chronicle = Chronicle::default();
        let window = 1000;
        assert!(chronicle.push_unless_recent(0, window, ChronicleKind::Diplomacy, None, "Angebot"));
        // Viele andere Einträge drängen den ersten aus der Chronik.
        for tick in 1..=(Chronicle::CAPACITY as u64 + 10) {
            chronicle.push(
                tick,
                ChronicleKind::Info,
                None,
                None,
                format!("Eintrag {tick}"),
            );
        }
        assert!(
            !chronicle
                .entries
                .iter()
                .any(|entry| entry.text == "Angebot")
        );
        // Innerhalb des Fensters bleibt dasselbe Angebot ungenannt, danach steht es wieder.
        assert!(!chronicle.push_unless_recent(
            900,
            window,
            ChronicleKind::Diplomacy,
            None,
            "Angebot"
        ));
        assert!(chronicle.push_unless_recent(
            1001,
            window,
            ChronicleKind::Diplomacy,
            None,
            "Angebot"
        ));
        // Alte Vermerke verfallen.
        chronicle.push_unless_recent(5000, window, ChronicleKind::Diplomacy, None, "Anderes");
        assert_eq!(chronicle.repeats.len(), 1);
    }
}
