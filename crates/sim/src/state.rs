//! Gesamtzustand der Simulation: Erzeugen, Speichern, Laden, Prüfsumme.
//!
//! Jedes Teilsystem hält seinen Zustand als eigene Resource. Die Liste hier ist die eine
//! Stelle, die festlegt, was zum Spielstand gehört; neue Teilsysteme tragen sich ein.

use crate::ai::AiState;
use crate::chronicle::{Chronicle, ChronicleKind};
use crate::clock::SimClock;
use crate::command::{CommandLog, CommandQueue};
use crate::data::GameData;
use crate::diplomacy::{Diplomacy, setup_diplomacy};
use crate::economy::{Economy, setup_economy};
use crate::endgame::Endgame;
use crate::finance::{Finance, setup_finance};
use crate::fleet::{Battles, Fleets, setup_fleets};
use crate::galaxy::{Galaxy, generate_galaxy};
use crate::hash::Fnv64;
use crate::ids::PolityId;
use crate::logistics::{Logistics, setup_logistics};
use crate::polity::{Polities, found_polities};
use crate::siege::{Sieges, setup_sieges};
use crate::tech::{Research, setup_research};
use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;

/// Einstellungen einer Partie.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimConfig {
    pub seed: u64,
    /// Vom Menschen geführte Gemeinschaft; `None` = alle von der KI geführt.
    pub player: Option<PolityId>,
}

macro_rules! sim_state {
    ($( $field:ident : $ty:ty ),* $(,)?) => {
        /// Abbild aller Zustands-Resources.
        #[derive(Clone, Debug, Default, Serialize, Deserialize)]
        pub struct SimState {
            $( #[serde(default)] pub $field: $ty, )*
        }

        impl SimState {
            /// Liest den Zustand aus der Welt. `None`, wenn keine Partie läuft.
            pub fn capture(world: &World) -> Option<Self> {
                Some(Self { $( $field: world.get_resource::<$ty>()?.clone(), )* })
            }

            /// Setzt den Zustand in die Welt ein und ersetzt eine laufende Partie.
            pub fn install(mut self, world: &mut World) {
                self.galaxy.rebuild_index();
                // Ältere Spielstände kennen neuere Listen je Gemeinschaft noch nicht.
                self.economy.sync_polities();
                $( world.insert_resource(self.$field); )*
            }

            /// Entfernt die Partie aus der Welt.
            pub fn remove(world: &mut World) {
                $( world.remove_resource::<$ty>(); )*
            }
        }

        /// Prüfsumme über den gesamten Zustand. `None`, wenn keine Partie läuft.
        pub fn hash_world(world: &World) -> Option<u64> {
            let mut hasher = Fnv64::new();
            let mut scratch = Vec::new();
            $( hasher.write_value(world.get_resource::<$ty>()?, &mut scratch); )*
            Some(hasher.finish())
        }
    };
}

sim_state! {
    config: SimConfig,
    clock: SimClock,
    galaxy: Galaxy,
    polities: Polities,
    economy: Economy,
    finance: Finance,
    research: Research,
    logistics: Logistics,
    fleets: Fleets,
    battles: Battles,
    sieges: Sieges,
    diplomacy: Diplomacy,
    endgame: Endgame,
    queue: CommandQueue,
    log: CommandLog,
    chronicle: Chronicle,
    ai: AiState,
}

/// Abweichung der Geldmenge vom Soll (Anfangsbestand plus ausgewiesene Schöpfung).
/// Muss immer null sein: Geld wird nur verschoben.
pub fn money_drift(world: &World) -> Option<i64> {
    let economy = world.get_resource::<Economy>()?;
    let logistics = world.get_resource::<Logistics>()?;
    let finance = world.get_resource::<Finance>()?;
    let in_transit = world
        .get_resource::<crate::economy::EquityFlows>()
        .map_or(0, |flows| flows.in_transit());
    Some(
        economy.money_in_accounts() + logistics.money() + finance.money() + in_transit
            - economy.initial_money
            - economy.minted,
    )
}

impl SimState {
    /// Neue Partie aus Daten und Einstellungen. Reine Funktion.
    pub fn generate(data: &GameData, mut config: SimConfig) -> Self {
        let mut galaxy = generate_galaxy(data, config.seed);
        let polities = found_polities(data, &mut galaxy, config.seed);
        if config
            .player
            .is_some_and(|player| player.index() >= polities.list.len())
        {
            config.player = None;
        }
        let mut chronicle = Chronicle::default();
        chronicle.push(
            0,
            ChronicleKind::Info,
            None,
            None,
            format!(
                "{} Gemeinschaften teilen sich {} Systeme. Der Raum ist endlich.",
                polities.list.len(),
                galaxy.systems.len()
            ),
        );
        let mut economy = setup_economy(data, &galaxy, &polities);
        let mut logistics = setup_logistics(data, &galaxy, &polities);
        economy.initial_money += logistics.money();
        // Die Eliten erhalten ihr Geld aus dem der Haushalte: Die Summe bleibt gleich.
        let finance = setup_finance(data, &galaxy, &polities, &mut economy, &logistics);
        let research = setup_research(data, &polities);
        // Das Startwissen wirkt vom ersten Takt an, auch für Befehle vor dem ersten Tag.
        research.publish_effects(&mut economy, &mut logistics);
        let mut fleets = setup_fleets(data, &galaxy, &polities);
        let mut battles = Battles::default();
        // Jede Liste je Gemeinschaft steht von Beginn an vollständig; später wächst sie
        // nur noch, wenn eine Gemeinschaft gegründet wird.
        crate::fleet::succession::size_for_polities(&mut fleets, &mut battles, polities.list.len());
        let diplomacy = setup_diplomacy(data, &polities);
        let endgame = Endgame::new(galaxy.planets.len());
        let sieges = setup_sieges(data, &galaxy, &polities);
        let polity_count = polities.list.len();
        let minds = crate::ai::mind::Minds::deal(data, config.seed, polity_count);
        Self {
            config,
            clock: SimClock::default(),
            galaxy,
            polities,
            economy,
            finance,
            research,
            logistics,
            fleets,
            battles,
            sieges,
            diplomacy,
            endgame,
            queue: CommandQueue::default(),
            log: CommandLog::default(),
            chronicle,
            ai: AiState {
                minds,
                ..AiState::default()
            },
        }
    }

    pub fn hash(&self) -> u64 {
        let mut world = World::new();
        self.clone().install(&mut world);
        hash_world(&world).expect("gerade eingesetzt")
    }
}

/// Startet eine neue Partie in `world`. Braucht die Resource [`GameData`].
pub fn new_game(world: &mut World, config: SimConfig) {
    let state = SimState::generate(world.resource::<GameData>(), config);
    state.install(world);
}

/// Format 2: Flotten bestehen aus Schiffen und führen Bauaufträge.
/// Format 3: Gefechte laufen im taktischen Rechner und gehören zum Spielstand.
/// Format 4: Forschung gehört zum Spielstand; Gefechte kennen das Patt und keine
/// Gefechtspause mehr.
/// Format 5: Staatshaushalt, Führung der Flotten durch die Gemeinschaften, Waffenruhe
/// und der letzte Stand beendeter Gefechte gehören zum Spielstand.
/// Format 6: Belagerungen, Verteidigung der Welten, Truppen an Bord, das Ende von
/// Gemeinschaften und die Feldzüge der KI gehören zum Spielstand.
/// Format 7: Diplomatie (Beziehungen, Verträge, Vorschläge, Kriegsziele), die verborgenen
/// Haltungen und Pläne der KI und der Ausgang der Partie gehören zum Spielstand.
/// Format 8: Kopf mit Angaben je Stand, Verlauf der Belagerungswege, Nachschub der Truppen an
/// Bord, Wiederholungssperre der Chronik und der Fortschritt der Einführung.
pub const SAVE_FORMAT: u32 = 8;

/// Spielstand auf der Platte (RON).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveGame {
    pub format: u32,
    /// Prüfsumme der Spieldaten, mit denen gespeichert wurde.
    pub data_hash: u64,
    pub state: SimState,
}

#[derive(Debug)]
pub enum SaveError {
    NoGame,
    Io(std::io::Error),
    Encode(String),
    Decode(String),
    Format { found: u32 },
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::NoGame => write!(f, "keine laufende Partie"),
            SaveError::Io(error) => write!(f, "Dateifehler: {error}"),
            SaveError::Encode(error) => write!(f, "Speichern fehlgeschlagen: {error}"),
            SaveError::Decode(error) => write!(f, "Spielstand unlesbar: {error}"),
            SaveError::Format { found } => write!(
                f,
                "Spielstand hat Format {found}, dieses Programm liest Format {SAVE_FORMAT}"
            ),
        }
    }
}

impl std::error::Error for SaveError {}

impl SaveGame {
    pub fn capture(world: &World) -> Result<Self, SaveError> {
        let state = SimState::capture(world).ok_or(SaveError::NoGame)?;
        let data_hash = world
            .get_resource::<GameData>()
            .map(|data| data.hash)
            .unwrap_or(0);
        Ok(Self {
            format: SAVE_FORMAT,
            data_hash,
            state,
        })
    }

    pub fn to_ron(&self) -> Result<String, SaveError> {
        ron::to_string(self).map_err(|error| SaveError::Encode(error.to_string()))
    }

    pub fn from_ron(text: &str) -> Result<Self, SaveError> {
        // Erst nur die Formatnummer: Der Zustand eines älteren Formats lässt sich oft gar
        // nicht entschlüsseln, und gemeldet werden soll das Format, nicht der Folgefehler.
        #[derive(Deserialize)]
        struct Header {
            format: u32,
        }
        let header: Header =
            ron::from_str(text).map_err(|error| SaveError::Decode(error.to_string()))?;
        if header.format != SAVE_FORMAT {
            return Err(SaveError::Format {
                found: header.format,
            });
        }
        ron::from_str(text).map_err(|error| SaveError::Decode(error.to_string()))
    }

    pub fn write(&self, path: &Path) -> Result<(), SaveError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(SaveError::Io)?;
        }
        std::fs::write(path, self.to_ron()?).map_err(SaveError::Io)
    }

    pub fn read(path: &Path) -> Result<Self, SaveError> {
        Self::from_ron(&std::fs::read_to_string(path).map_err(SaveError::Io)?)
    }

    /// Passen die Spieldaten zu denen, mit denen gespeichert wurde?
    pub fn matches_data(&self, data: &GameData) -> bool {
        self.data_hash == data.hash
    }
}

/// Angaben zu einem Spielstand, die sich lesen lassen, ohne den Zustand zu deuten: für die
/// Liste der Spielstände. Sie stehen in der Datei gleich hinter dem Speicherformat und
/// gehören nicht zur Simulation; der Kern liest sie beim Laden nicht einmal.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveMeta {
    /// Name, den der Spieler dem Stand gegeben hat.
    pub name: String,
    /// Name der Gemeinschaft des Spielers; leer, wenn niemand spielt.
    pub community: String,
    /// Ihre Farbe (RGB).
    pub color: [u8; 3],
    /// Takt der Partie beim Speichern.
    pub tick: u64,
    pub seed: u64,
    /// Zeitpunkt des Speicherns in Sekunden seit 1970 (UTC). Nur für die Anzeige.
    pub saved_at: u64,
    /// Ausgang der Partie, wenn sie entschieden ist („Metamorphose“, „Auslöschung“).
    pub ending: Option<String>,
    /// Fortschritt der Einführung, wenn der Stand aus ihr stammt: je Schritt ein Zeichen.
    /// Gehört allein der Oberfläche; der Kern deutet es nicht.
    pub tutorial: Option<String>,
}

impl SaveMeta {
    /// Beschreibt den Zustand einer Partie. `saved_at` kommt von der Uhr des Rechners und
    /// geht nie in die Simulation ein.
    pub fn describe(state: &SimState, name: impl Into<String>, saved_at: u64) -> Self {
        let player = state
            .config
            .player
            .and_then(|player| state.polities.list.get(player.index()));
        let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        Self {
            name: name.into(),
            community: player.map(|polity| polity.name.clone()).unwrap_or_default(),
            color: player.map_or([150, 150, 150], |polity| {
                [
                    byte(polity.color.0),
                    byte(polity.color.1),
                    byte(polity.color.2),
                ]
            }),
            tick: state.clock.tick,
            seed: state.config.seed,
            saved_at,
            ending: state
                .endgame
                .outcome
                .map(|outcome| outcome.ending.label().to_string()),
            tutorial: None,
        }
    }

    /// Datum der Partie beim Speichern.
    pub fn date(&self) -> crate::clock::Date {
        crate::clock::date_of_tick(self.tick)
    }

    /// Volle Jahre seit Spielbeginn.
    pub fn years_played(&self) -> u64 {
        self.tick / crate::clock::TICKS_PER_DAY / crate::clock::DAYS_PER_YEAR
    }
}

/// Kopf eines Spielstands: was vor dem Zustand steht.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveHeader {
    pub format: u32,
    /// Fehlt in Ständen, die vor den Angaben geschrieben wurden.
    pub meta: Option<SaveMeta>,
}

/// So steht ein Spielstand mit Angaben in der Datei. Die Felder von [`SaveGame`] in
/// derselben Reihenfolge, dazwischen die Angaben: Der Kern liest die Datei als
/// [`SaveGame`] und übergeht sie.
#[derive(Serialize)]
struct SaveFile<'a> {
    format: u32,
    meta: &'a SaveMeta,
    data_hash: u64,
    state: &'a SimState,
}

/// Wie viel vom Anfang einer Datei für ihren Kopf gelesen wird. Die Angaben sind kurz.
const HEADER_BYTES: usize = 16 * 1024;

impl SaveGame {
    pub fn to_ron_with(&self, meta: &SaveMeta) -> Result<String, SaveError> {
        ron::to_string(&SaveFile {
            format: self.format,
            meta,
            data_hash: self.data_hash,
            state: &self.state,
        })
        .map_err(|error| SaveError::Encode(error.to_string()))
    }

    /// Schreibt den Stand mit seinen Angaben. Erst in eine Nebendatei, die dann an die
    /// Stelle der alten tritt: Bricht das Schreiben ab, bleibt der alte Stand lesbar.
    pub fn write_with(&self, meta: &SaveMeta, path: &Path) -> Result<(), SaveError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(SaveError::Io)?;
        }
        let text = self.to_ron_with(meta)?;
        let mut partial = path.as_os_str().to_owned();
        partial.push(".neu");
        let partial = std::path::PathBuf::from(partial);
        std::fs::write(&partial, text).map_err(SaveError::Io)?;
        std::fs::rename(&partial, path).map_err(SaveError::Io)
    }
}

impl SaveHeader {
    /// Liest Format und Angaben vom Anfang eines Spielstands, ohne den Zustand zu deuten.
    pub fn from_ron(text: &str) -> Result<Self, SaveError> {
        use serde::de::{self, MapAccess, Visitor};

        /// Hört auf, sobald hinter Format und Angaben das nächste Feld beginnt.
        struct Head<'a>(&'a mut Option<SaveHeader>);
        const STOP: &str = "Kopf gelesen";

        impl<'de> Visitor<'de> for Head<'_> {
            type Value = ();
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                write!(f, "einen Spielstand")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "format" => {
                            let format = map.next_value::<u32>()?;
                            *self.0 = Some(SaveHeader { format, meta: None });
                        }
                        "meta" => {
                            let meta = map.next_value::<SaveMeta>()?;
                            if let Some(header) = self.0.as_mut() {
                                header.meta = Some(meta);
                            }
                        }
                        _ => return Err(de::Error::custom(STOP)),
                    }
                }
                Ok(())
            }
        }

        // Nur der Anfang, an einer Zeichengrenze abgeschnitten.
        let mut end = text.len().min(HEADER_BYTES);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let mut found = None;
        let mut deserializer = ron::Deserializer::from_str(&text[..end])
            .map_err(|error| SaveError::Decode(error.to_string()))?;
        let result = serde::Deserializer::deserialize_struct(
            &mut deserializer,
            "SaveGame",
            &["format", "meta", "data_hash", "state"],
            Head(&mut found),
        );
        match (found, result) {
            (Some(header), _) => Ok(header),
            (None, Err(error)) => Err(SaveError::Decode(error.to_string())),
            (None, Ok(())) => Err(SaveError::Decode("kein Speicherformat".into())),
        }
    }

    /// Liest den Kopf der Datei; vom Rest nur, was dafür nötig ist.
    pub fn read(path: &Path) -> Result<Self, SaveError> {
        use std::io::Read;
        let mut bytes = Vec::with_capacity(HEADER_BYTES);
        std::fs::File::open(path)
            .and_then(|file| file.take(HEADER_BYTES as u64).read_to_end(&mut bytes))
            .map_err(SaveError::Io)?;
        let text = match std::str::from_utf8(&bytes) {
            Ok(text) => text,
            // Mitten in einem Zeichen abgeschnitten: bis zum letzten ganzen.
            Err(error) => {
                std::str::from_utf8(&bytes[..error.valid_up_to()]).expect("bis hierher gültig")
            }
        };
        Self::from_ron(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn save() -> SaveGame {
        let data = GameData::load_workspace().unwrap();
        let mut state = SimState::generate(
            &data,
            SimConfig {
                seed: 3,
                player: Some(PolityId(0)),
            },
        );
        state.clock.tick = 2 * crate::clock::TICKS_PER_DAY * crate::clock::DAYS_PER_YEAR + 45;
        SaveGame {
            format: SAVE_FORMAT,
            data_hash: data.hash,
            state,
        }
    }

    #[test]
    fn the_header_is_read_without_the_state_and_the_core_skips_it() {
        let save = save();
        let meta = SaveMeta::describe(&save.state, "Erster Versuch (ä)", 1_700_000_000);
        assert_eq!(meta.community, save.state.polities.list[0].name);
        assert_eq!(meta.years_played(), 2);
        assert_eq!(meta.seed, 3);
        assert_eq!(meta.ending, None);
        let text = save.to_ron_with(&meta).unwrap();
        assert!(text.starts_with(&format!("(format:{SAVE_FORMAT},meta:(")));
        let header = SaveHeader::from_ron(&text).unwrap();
        assert_eq!(header.format, SAVE_FORMAT);
        assert_eq!(header.meta.as_ref(), Some(&meta));
        // Der Kern liest denselben Text als gewöhnlichen Spielstand.
        let loaded = SaveGame::from_ron(&text).unwrap();
        assert_eq!(loaded.state.hash(), save.state.hash());

        // Ein Stand ohne Angaben hat trotzdem einen Kopf.
        let plain = save.to_ron().unwrap();
        let header = SaveHeader::from_ron(&plain).unwrap();
        assert_eq!((header.format, header.meta), (SAVE_FORMAT, None));
        // Ebenso ein alter, dessen Zustand sich nicht mehr deuten ließe.
        let old = SaveHeader::from_ron("(format:3,data_hash:1,state:(galaxy:42))").unwrap();
        assert_eq!((old.format, old.meta), (3, None));
        assert!(SaveHeader::from_ron("kein Spielstand").is_err());
        assert!(SaveHeader::from_ron("").is_err());

        // Über die Datei, auch wenn der Kopf nur ein Bruchteil von ihr ist.
        let path = std::env::temp_dir().join(format!("konfluenz_kopf_{}.ron", std::process::id()));
        save.write_with(&meta, &path).unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() > HEADER_BYTES as u64);
        assert_eq!(SaveHeader::read(&path).unwrap().meta, Some(meta));
        assert!(SaveGame::read(&path).is_ok());
        let _ = std::fs::remove_file(&path);
    }
}
