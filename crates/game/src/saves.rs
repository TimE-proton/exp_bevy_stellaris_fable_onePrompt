//! Spielstände auf der Platte: Verzeichnis, Dateinamen, Liste und automatisches Speichern.
//!
//! Jeder Stand liegt als eigene Datei in `saves/`. Was die Liste über ihn zeigt (Name,
//! Gemeinschaft, Datum der Partie, Zeit des Speicherns), steht in seinem Kopf und wird
//! gelesen, ohne den Zustand zu deuten (siehe [`SaveHeader`]).

use crate::session::{SessionEpoch, SessionRequest};
use crate::state::AppState;
use bevy::prelude::*;
use sim::clock::{DAYS_PER_YEAR, SimClock, TICKS_PER_DAY};
use sim::state::{SAVE_FORMAT, SaveHeader, SaveMeta};
use std::path::{Path, PathBuf};

/// Zahl der Plätze für automatische Stände; sie werden der Reihe nach überschrieben.
pub const AUTO_SLOTS: u8 = 3;
/// Längster Name, den das Fenster „Speichern“ annimmt.
pub const NAME_MAX: usize = 40;
/// Dateiname des Schnellspeichers.
const QUICK_STEM: &str = "schnell";

/// Verzeichnis der Spielstände. Im Programm `saves/` neben dem Aufruf; die Tests geben
/// jedem Spiel ein eigenes.
#[derive(Resource, Clone, Debug)]
pub struct SaveDir(pub PathBuf);

impl Default for SaveDir {
    fn default() -> Self {
        Self(PathBuf::from("saves"))
    }
}

impl SaveDir {
    /// Schnellspeichern und -laden (F5, F9).
    pub fn quick(&self) -> PathBuf {
        self.0.join(format!("{QUICK_STEM}.ron"))
    }

    /// Platz `slot` (1 bis [`AUTO_SLOTS`]) der automatischen Stände.
    pub fn auto(&self, slot: u8) -> PathBuf {
        self.0.join(format!("auto_{slot}.ron"))
    }

    /// Datei für einen Stand mit diesem Namen.
    pub fn named(&self, name: &str) -> PathBuf {
        self.0.join(format!("{}.ron", file_stem(name)))
    }
}

/// Art eines Stands, am Dateinamen erkannt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveKind {
    /// Im Fenster „Speichern“ benannt.
    Named,
    /// F5.
    Quick,
    /// Einmal im Spieljahr, Platz 1 bis 3.
    Auto(u8),
}

impl SaveKind {
    pub fn of(path: &Path) -> Self {
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("");
        if stem == QUICK_STEM {
            return SaveKind::Quick;
        }
        stem.strip_prefix("auto_")
            .and_then(|slot| slot.parse::<u8>().ok())
            .filter(|slot| (1..=AUTO_SLOTS).contains(slot))
            .map_or(SaveKind::Named, SaveKind::Auto)
    }

    /// Name, den ein Stand dieser Art beim Speichern bekommt.
    pub fn default_name(self, path: &Path) -> String {
        match self {
            SaveKind::Named => path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("Spielstand")
                .to_string(),
            SaveKind::Quick => QUICK_LABEL.to_string(),
            SaveKind::Auto(slot) => format!("{AUTO_LABEL} {slot}"),
        }
    }
}

pub const QUICK_LABEL: &str = "Schnellspeicher";
pub const AUTO_LABEL: &str = "Automatisch";

/// Dateiname (ohne Endung) zu einem Namen: Umlaute umschrieben, Buchstaben klein, alles
/// außer Buchstaben, Ziffern und Bindestrich wird zum Unterstrich. Die Namen des
/// Schnellspeichers und der automatischen Stände bleiben diesen vorbehalten.
pub fn file_stem(name: &str) -> String {
    let mut stem = String::new();
    for sign in name.trim().chars() {
        let replaced = match sign {
            'ä' | 'Ä' => "ae",
            'ö' | 'Ö' => "oe",
            'ü' | 'Ü' => "ue",
            'ß' | 'ẞ' => "ss",
            _ => "",
        };
        if !replaced.is_empty() {
            stem.push_str(replaced);
        } else if sign.is_ascii_alphanumeric() || sign == '-' {
            stem.push(sign.to_ascii_lowercase());
        } else if !stem.ends_with('_') {
            stem.push('_');
        }
    }
    let mut stem: String = stem.trim_matches('_').chars().take(NAME_MAX).collect();
    if stem.is_empty() {
        stem = "spielstand".into();
    }
    if SaveKind::of(Path::new(&stem)) != SaveKind::Named {
        stem.push_str("_eigen");
    }
    stem
}

/// Ein Stand in der Liste.
#[derive(Clone, Debug)]
pub struct SaveEntry {
    pub path: PathBuf,
    pub kind: SaveKind,
    /// Angaben aus dem Kopf; fehlen bei Ständen, die vor ihnen geschrieben wurden.
    pub meta: Option<SaveMeta>,
    /// Warum sich der Stand nicht laden lässt; `None`, wenn er sich laden lässt.
    pub problem: Option<String>,
    /// Zeitpunkt des Speicherns (Sekunden seit 1970); ohne Angaben der der Datei.
    pub saved_at: u64,
}

impl SaveEntry {
    pub fn read(path: PathBuf) -> Self {
        let kind = SaveKind::of(&path);
        let modified = std::fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |elapsed| elapsed.as_secs());
        let (meta, problem) = match SaveHeader::read(&path) {
            Ok(header) => {
                let problem = incompatibility(header.format)
                    .or_else(|| (!complete(&path)).then(|| DAMAGED.to_string()));
                (header.meta, problem)
            }
            Err(_) => (None, Some(UNREADABLE.to_string())),
        };
        let saved_at = meta
            .as_ref()
            .map(|meta| meta.saved_at)
            .filter(|at| *at > 0)
            .unwrap_or(modified);
        Self {
            path,
            kind,
            meta,
            problem,
            saved_at,
        }
    }

    /// Was die Liste als Namen zeigt.
    pub fn title(&self) -> String {
        match (self.kind, &self.meta) {
            (SaveKind::Named, Some(meta)) if !meta.name.is_empty() => meta.name.clone(),
            (SaveKind::Named, _) => self.kind.default_name(&self.path),
            (SaveKind::Auto(slot), _) => format!("{AUTO_LABEL} {slot}"),
            (SaveKind::Quick, _) => QUICK_LABEL.to_string(),
        }
    }

    pub fn loadable(&self) -> bool {
        self.problem.is_none()
    }
}

pub const UNREADABLE: &str = "Datei unlesbar oder kein Spielstand";
/// Kopf in Ordnung, der Rest nicht: abgeschnitten oder beim Laden gescheitert.
pub const DAMAGED: &str = "Datei beschädigt oder unvollständig";

/// Endet die Datei, wie ein ganzer Spielstand endet (mit der schließenden Klammer)? Liest
/// nur ihre letzten Bytes; ein abgeschnittener Stand fällt so auf, ohne ihn zu deuten.
fn complete(path: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let length = file.metadata().map_or(0, |meta| meta.len());
    let mut tail = Vec::new();
    if file
        .seek(SeekFrom::Start(length.saturating_sub(64)))
        .is_err()
        || file.read_to_end(&mut tail).is_err()
    {
        return false;
    }
    tail.iter()
        .rev()
        .find(|byte| !byte.is_ascii_whitespace())
        .is_some_and(|byte| *byte == b')')
}

/// Warum ein Stand dieses Formats sich nicht laden lässt.
pub fn incompatibility(format: u32) -> Option<String> {
    use std::cmp::Ordering;
    match format.cmp(&SAVE_FORMAT) {
        Ordering::Equal => None,
        Ordering::Less => Some(format!(
            "Ältere Fassung des Spiels (Speicherformat {format}); diese liest Format \
             {SAVE_FORMAT}."
        )),
        Ordering::Greater => Some(format!(
            "Neuere Fassung des Spiels (Speicherformat {format}); diese liest Format \
             {SAVE_FORMAT}."
        )),
    }
}

/// Alle Stände im Verzeichnis, der jüngste zuerst.
pub fn list(dir: &Path) -> Vec<SaveEntry> {
    let Ok(files) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<SaveEntry> = files
        .filter_map(|file| file.ok())
        .map(|file| file.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "ron"))
        .map(SaveEntry::read)
        .collect();
    entries.sort_by(|a, b| {
        b.saved_at
            .cmp(&a.saved_at)
            .then_with(|| a.path.cmp(&b.path))
    });
    entries
}

/// Sekunden seit 1970 nach der Uhr des Rechners. Nur für die Angaben eines Stands.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Zeitpunkt als „29.11.2026, 14:03 UTC“.
pub fn real_date(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    // Kalendertag aus Tagen seit 1970 (nach Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{day:02}.{month:02}.{year}, {:02}:{:02} UTC",
        rest / 3600,
        rest % 3600 / 60
    )
}

/// Wann zuletzt gespeichert wurde und welcher automatische Platz der nächste ist.
#[derive(Resource, Debug, Default)]
pub struct SaveTracker {
    /// Takt der laufenden Partie beim letzten Speichern oder Laden; `None` für eine neue
    /// Partie, die noch nie gespeichert wurde.
    pub saved_tick: Option<u64>,
    /// Nächster automatischer Platz; `None`, bis das Verzeichnis gelesen ist.
    next_auto: Option<u8>,
    /// Zählt jede Änderung im Verzeichnis (Speichern, Löschen); die Liste liest dann neu.
    pub changes: u32,
    /// Stände, deren Laden in dieser Sitzung an ihrem Inhalt scheiterte; die Liste zeigt
    /// sie grau, bis sie neu geschrieben werden.
    pub broken: Vec<PathBuf>,
}

impl SaveTracker {
    /// Ganze Tage seit dem letzten Speichern oder Laden.
    pub fn unsaved_days(&self, tick: u64) -> u64 {
        tick.saturating_sub(self.saved_tick.unwrap_or(0)) / TICKS_PER_DAY
    }

    /// Nimmt den nächsten automatischen Platz: zuerst einen freien, sonst den nach dem
    /// jüngsten, reihum.
    pub fn take_auto_slot(&mut self, dir: &SaveDir) -> u8 {
        let slot = *self.next_auto.get_or_insert_with(|| {
            let newest = (1..=AUTO_SLOTS)
                .filter_map(|slot| {
                    let path = dir.auto(slot);
                    path.is_file()
                        .then(|| (SaveEntry::read(path).saved_at, slot))
                })
                .max();
            let free = (1..=AUTO_SLOTS).find(|slot| !dir.auto(*slot).is_file());
            free.or(newest.map(|(_, slot)| slot % AUTO_SLOTS + 1))
                .unwrap_or(1)
        });
        self.next_auto = Some(slot % AUTO_SLOTS + 1);
        slot
    }
}

pub struct SavesPlugin;

impl Plugin for SavesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SaveDir>()
            .init_resource::<SaveTracker>()
            .add_systems(Update, autosave.run_if(in_state(AppState::InGame)));
    }
}

/// Speichert einmal im Spieljahr, sobald ein neues Jahr beginnt. Nicht gleich nach dem
/// Laden oder Beginnen: Das Jahr, in dem die Partie auf den Bildschirm kam, zählt nicht.
fn autosave(
    clock: Option<Res<SimClock>>,
    epoch: Res<SessionEpoch>,
    dir: Res<SaveDir>,
    mut tracker: ResMut<SaveTracker>,
    mut seen: Local<Option<(SessionEpoch, u64)>>,
    mut requests: MessageWriter<SessionRequest>,
) {
    let Some(clock) = clock else {
        return;
    };
    let year = clock.day() / DAYS_PER_YEAR;
    match *seen {
        Some((known, last)) if known == *epoch => {
            if year > last {
                let slot = tracker.take_auto_slot(&dir);
                requests.write(SessionRequest::Save(dir.auto(slot)));
                *seen = Some((known, year));
            }
        }
        _ => *seen = Some((*epoch, year)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_follow_the_name_and_leave_the_reserved_ones_alone() {
        assert_eq!(file_stem("Erster Versuch"), "erster_versuch");
        assert_eq!(file_stem("  Größe & Mühe!  "), "groesse_muehe");
        assert_eq!(file_stem("Über/../etc"), "ueber_etc");
        assert_eq!(file_stem("Krieg-2"), "krieg-2");
        assert_eq!(file_stem(""), "spielstand");
        assert_eq!(file_stem("***"), "spielstand");
        assert_eq!(file_stem("Schnell"), "schnell_eigen");
        assert_eq!(file_stem("auto 2"), "auto_2_eigen");
        assert_eq!(file_stem("auto 7"), "auto_7");
        assert_eq!(file_stem(&"x".repeat(90)).len(), NAME_MAX);
        let dir = SaveDir::default();
        assert_eq!(SaveKind::of(&dir.quick()), SaveKind::Quick);
        assert_eq!(SaveKind::of(&dir.auto(3)), SaveKind::Auto(3));
        assert_eq!(SaveKind::of(&dir.named("auto_1")), SaveKind::Named);
    }

    #[test]
    fn real_dates_are_written_the_german_way() {
        assert_eq!(real_date(0), "01.01.1970, 00:00 UTC");
        assert_eq!(real_date(951_782_400 + 3_723), "29.02.2000, 01:02 UTC");
        assert_eq!(real_date(1_795_996_800), "30.11.2026, 00:00 UTC");
    }

    #[test]
    fn unsaved_days_count_from_the_last_save() {
        let mut tracker = SaveTracker::default();
        assert_eq!(tracker.unsaved_days(TICKS_PER_DAY - 1), 0);
        assert_eq!(tracker.unsaved_days(3 * TICKS_PER_DAY), 3);
        tracker.saved_tick = Some(3 * TICKS_PER_DAY);
        assert_eq!(tracker.unsaved_days(3 * TICKS_PER_DAY + 5), 0);
    }
}
