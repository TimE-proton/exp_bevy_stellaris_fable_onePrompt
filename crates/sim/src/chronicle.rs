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
        let recent = self
            .entries
            .iter()
            .rev()
            .take_while(|entry| entry.tick >= since)
            .any(|entry| entry.kind == kind && entry.text == text);
        if recent {
            return false;
        }
        self.push(tick, kind, polity, None, text);
        true
    }
}
