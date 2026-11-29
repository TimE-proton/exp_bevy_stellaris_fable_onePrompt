//! Fenster „Speichern“ und „Laden“ mit ihren Rückfragen.

use super::{SimRefs, UiAction};
use super::panels::{ACCENT, MUTED, detail, window_room};
use crate::saves::{NAME_MAX, SaveDir, SaveEntry, SaveKind, SaveTracker, real_date};
use crate::session::SessionRequest;
use bevy_egui::egui::{self, Align, Align2, Color32, Layout, RichText};
use std::path::PathBuf;

pub const SAVE_TITLE: &str = "Speichern";
pub const LOAD_TITLE: &str = "Laden";
/// Knopf im Fenster „Speichern“.
pub const SAVE: &str = "Speichern";
pub const OVERWRITE_TITLE: &str = "Überschreiben?";
pub const OVERWRITE: &str = "Ja, überschreiben";
pub const DELETE_TITLE: &str = "Löschen?";
pub const DELETE: &str = "Ja, löschen";
pub const DISCARD_TITLE: &str = "Fortschritt verwerfen?";
pub const DISCARD: &str = "Ja, laden";
pub const NO: &str = "Nein";
/// Überschrift der Liste im Fenster „Speichern“.
pub const EXISTING: &str = "Vorhandene Spielstände";
/// Knöpfe je Zeile der Liste; für Vorleseprogramme und Tests mit dem Namen des Stands.
pub const LOAD: &str = "Laden";
pub const REMOVE: &str = "Löschen";

const BAD: Color32 = Color32::from_rgb(235, 110, 95);
/// Text eines Stands, der sich nicht laden lässt.
const GREYED: Color32 = Color32::from_rgb(105, 110, 120);

/// Beschriftung des Knopfs „Laden“ oder „Löschen“ in der Zeile eines Stands, wie
/// Vorleseprogramme und Tests ihn finden.
pub fn row_button(what: &str, title: &str) -> String {
    format!("{what}: {title}")
}

/// Eine Rückfrage, die auf Antwort wartet.
#[derive(Clone, Debug, PartialEq)]
pub enum Confirm {
    Overwrite { path: PathBuf, name: String },
    Delete { path: PathBuf, title: String },
    Load { path: PathBuf, title: String, days: u64 },
}

/// Zustand der beiden Fenster.
#[derive(Clone, Debug, Default)]
pub struct SavesUi {
    pub save_open: bool,
    pub load_open: bool,
    /// Eingabe im Fenster „Speichern“.
    pub name: String,
    pub confirm: Option<Confirm>,
    /// Das Fenster „Speichern“ ist eben aufgegangen und bekommt einen Vorschlag.
    fresh: bool,
    /// Verzeichnis der Spielstände, wie es zuletzt gelesen wurde.
    pub dir: PathBuf,
    /// Gelesene Liste und wofür sie gelesen wurde.
    entries: Vec<SaveEntry>,
    listed: Option<(u32, bool, bool, bool)>,
}

impl SavesUi {
    /// Liest das Verzeichnis neu, wenn sich darin etwas geändert hat oder ein Fenster
    /// auf- oder zugeht. Nicht in jedem Frame: Jeder Stand wird dazu geöffnet.
    pub fn refresh(&mut self, dir: &SaveDir, tracker: &SaveTracker, in_menu: bool) {
        let key = (tracker.changes, self.save_open, self.load_open, in_menu);
        if self.listed != Some(key) || self.dir != dir.0 {
            self.dir = dir.0.clone();
            self.entries = crate::saves::list(&dir.0);
            self.listed = Some(key);
        }
    }

    pub fn entries(&self) -> &[SaveEntry] {
        &self.entries
    }

    /// Gibt es einen Schnellspeicher, den F9 laden kann?
    pub fn has_quicksave(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.kind == SaveKind::Quick)
    }

    /// Der jüngste Stand, der sich laden lässt.
    pub fn newest_loadable(&self) -> Option<&SaveEntry> {
        self.entries.iter().find(|entry| entry.loadable())
    }

    pub fn open_save(&mut self) {
        self.save_open = true;
        self.load_open = false;
        self.fresh = true;
    }

    pub fn open_load(&mut self) {
        self.load_open = true;
        self.save_open = false;
    }

    /// Nach Laden oder Neubeginn gilt nichts mehr von dem, was hier wartete.
    pub fn forget_game(&mut self) {
        self.confirm = None;
        self.name.clear();
    }
}

/// Was die Fenster über die Partie wissen müssen.
pub struct SaveScope<'a> {
    pub dir: &'a SaveDir,
    pub tracker: &'a SaveTracker,
    /// Takt der laufenden Partie; `None` im Hauptmenü und in der Gefechtsübung.
    pub tick: Option<u64>,
    /// Vorschlag für den Namen: Gemeinschaft und Jahr.
    pub suggestion: String,
}

/// Name, den das Fenster „Speichern“ vorschlägt: Gemeinschaft und Jahr.
pub fn suggestion(sim: &SimRefs) -> String {
    let community = sim
        .config
        .player
        .map_or("Beobachter", |player| sim.polities.get(player).name.as_str());
    format!("{community} {}", sim.clock.date().year)
}

/// Farbfeld der Gemeinschaft vor dem Namen.
fn swatch(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 2.0, color);
}

/// Zweite Zeile eines Stands: Gemeinschaft, Datum der Partie, Zeit des Speicherns.
pub fn entry_line(entry: &SaveEntry) -> String {
    let saved = format!("gespeichert {}", real_date(entry.saved_at));
    let Some(meta) = &entry.meta else {
        return format!("ohne Angaben · {saved}");
    };
    let community = if meta.community.is_empty() {
        "Beobachter"
    } else {
        meta.community.as_str()
    };
    let years = match meta.years_played() {
        1 => "1 Jahr".to_string(),
        years => format!("{years} Jahre"),
    };
    let ending = meta
        .ending
        .as_ref()
        .map(|ending| format!(" · entschieden: {ending}"))
        .unwrap_or_default();
    format!(
        "{community} · {} ({years}){ending} · Seed {} · {saved}",
        meta.date(),
        meta.seed
    )
}

/// Kopfzeile eines Stands: Farbe, Name, Art. Grau, wenn er sich nicht laden lässt.
fn entry_title(ui: &mut egui::Ui, entry: &SaveEntry) {
    let color = entry
        .meta
        .as_ref()
        .map_or(MUTED, |meta| {
            Color32::from_rgb(meta.color[0], meta.color[1], meta.color[2])
        });
    let loadable = entry.loadable();
    swatch(ui, if loadable { color } else { GREYED });
    let title = RichText::new(entry.title()).strong();
    ui.label(if loadable { title } else { title.color(GREYED) });
    if entry.kind == SaveKind::Quick {
        // Was F9 lädt.
        ui.label(detail("F5 / F9").color(MUTED));
    }
}

fn entry_details(ui: &mut egui::Ui, entry: &SaveEntry) {
    let color = if entry.loadable() { MUTED } else { GREYED };
    ui.add(egui::Label::new(detail(entry_line(entry)).color(color)).wrap());
    if let Some(problem) = &entry.problem {
        ui.add(egui::Label::new(detail(problem).color(BAD)).wrap());
    }
}

/// Zeichnet die Fenster und Rückfragen, die gerade offen sind.
pub fn windows(
    ctx: &egui::Context,
    area: egui::Rect,
    state: &mut SavesUi,
    scope: &SaveScope,
    actions: &mut Vec<UiAction>,
) {
    if state.fresh {
        state.fresh = false;
        if state.name.trim().is_empty() {
            state.name = scope.suggestion.chars().take(NAME_MAX).collect();
        }
    }
    if state.save_open && scope.tick.is_some() {
        save_window(ctx, area, state, scope, actions);
    } else {
        state.save_open = false;
    }
    if state.load_open {
        load_window(ctx, area, state, scope, actions);
    }
    confirm_window(ctx, state, actions);
}

fn list_height(area: egui::Rect, taken: f32) -> f32 {
    (window_room(area) - taken).max(120.0)
}

fn save_window(
    ctx: &egui::Context,
    area: egui::Rect,
    state: &mut SavesUi,
    scope: &SaveScope,
    actions: &mut Vec<UiAction>,
) {
    let mut open = true;
    let room = window_room(area);
    egui::Window::new(SAVE_TITLE)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .constrain_to(area)
        .max_height(room)
        .pivot(Align2::CENTER_TOP)
        .default_pos([area.center().x, area.top() + 24.0])
        .show(ctx, |ui| {
            ui.set_width(520.0_f32.min(area.width() - 40.0));
            let mut submit = false;
            ui.horizontal(|ui| {
                ui.label("Name");
                let field = ui.add(
                    egui::TextEdit::singleline(&mut state.name)
                        .char_limit(NAME_MAX)
                        .hint_text("Name des Spielstands")
                        .desired_width(320.0),
                );
                if field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
                let named = !state.name.trim().is_empty();
                if ui
                    .add_enabled(named, egui::Button::new(RichText::new(SAVE).strong()))
                    .on_disabled_hover_text("Der Stand braucht einen Namen.")
                    .clicked()
                {
                    submit = true;
                }
            });
            let name = state.name.trim().to_string();
            let path = scope.dir.named(&name);
            ui.label(
                detail(format!(
                    "Datei: {}",
                    path.display()
                ))
                .color(MUTED),
            );
            if submit && !name.is_empty() {
                if path.is_file() {
                    state.confirm = Some(Confirm::Overwrite {
                        path: path.clone(),
                        name: name.clone(),
                    });
                } else {
                    state.save_open = false;
                    actions.push(UiAction::Session(SessionRequest::SaveNamed {
                        path: path.clone(),
                        name: name.clone(),
                    }));
                }
            }
            ui.add_space(6.0);
            ui.separator();
            ui.label(RichText::new(EXISTING).color(ACCENT));
            ui.label(
                detail("Ein Klick auf einen Namen übernimmt ihn; gleicher Name überschreibt.")
                    .color(MUTED),
            );
            let named: Vec<&SaveEntry> = state
                .entries
                .iter()
                .filter(|entry| entry.kind == SaveKind::Named)
                .collect();
            let mut take = None;
            egui::ScrollArea::vertical()
                .id_salt("speichern_liste")
                .max_height(list_height(area, 150.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if named.is_empty() {
                        ui.label(detail("Noch keine benannten Spielstände.").color(MUTED));
                    }
                    for entry in &named {
                        ui.horizontal(|ui| {
                            entry_title(ui, entry);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .small_button("Name übernehmen")
                                    .on_hover_text("Setzt diesen Namen ins Feld oben.")
                                    .clicked()
                                {
                                    take = Some(entry.title());
                                }
                            });
                        });
                        entry_details(ui, entry);
                        ui.add_space(4.0);
                    }
                });
            if let Some(title) = take {
                state.name = title;
            }
            ui.add_space(2.0);
            ui.label(
                detail(
                    "F5 speichert schnell in den Schnellspeicher; einmal im Spieljahr \
                     speichert das Spiel selbst (drei Plätze „Automatisch“, reihum).",
                )
                .color(MUTED),
            );
        });
    if !open {
        state.save_open = false;
    }
}

fn load_window(
    ctx: &egui::Context,
    area: egui::Rect,
    state: &mut SavesUi,
    scope: &SaveScope,
    actions: &mut Vec<UiAction>,
) {
    let mut open = true;
    let room = window_room(area);
    let mut chosen: Option<Confirm> = None;
    let mut load_now: Option<PathBuf> = None;
    egui::Window::new(LOAD_TITLE)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .constrain_to(area)
        .max_height(room)
        .pivot(Align2::CENTER_TOP)
        .default_pos([area.center().x, area.top() + 24.0])
        .show(ctx, |ui| {
            ui.set_width(600.0_f32.min(area.width() - 40.0));
            if state.entries.is_empty() {
                ui.label("Noch keine Spielstände.");
                ui.label(
                    detail(format!(
                        "Gespeichert wird im Menü der Partie, mit F5 oder einmal im Spieljahr \
                         von selbst; die Stände liegen in {}.",
                        scope.dir.0.display()
                    ))
                    .color(MUTED),
                );
                return;
            }
            ui.label(
                detail(format!(
                    "Der jüngste zuerst. Die Stände liegen in {}.",
                    scope.dir.0.display()
                ))
                .color(MUTED),
            );
            egui::ScrollArea::vertical()
                .id_salt("laden_liste")
                .max_height(list_height(area, 40.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for entry in &state.entries {
                        let title = entry.title();
                        ui.horizontal(|ui| {
                            entry_title(ui, entry);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let delete = ui.small_button(REMOVE).on_hover_text(
                                    "Löscht die Datei; das Spiel fragt vorher nach.",
                                );
                                let label = row_button(REMOVE, &title);
                                delete.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Button,
                                        true,
                                        label.clone(),
                                    )
                                });
                                if delete.clicked() {
                                    chosen = Some(Confirm::Delete {
                                        path: entry.path.clone(),
                                        title: title.clone(),
                                    });
                                }
                                let loadable = entry.loadable();
                                let load = ui
                                    .add_enabled(
                                        loadable,
                                        egui::Button::new(RichText::new(LOAD).strong()),
                                    )
                                    .on_disabled_hover_text(
                                        entry.problem.clone().unwrap_or_default(),
                                    );
                                let label = row_button(LOAD, &title);
                                load.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Button,
                                        loadable,
                                        label.clone(),
                                    )
                                });
                                if load.clicked() {
                                    let days = scope
                                        .tick
                                        .map_or(0, |tick| scope.tracker.unsaved_days(tick));
                                    if days > 0 {
                                        chosen = Some(Confirm::Load {
                                            path: entry.path.clone(),
                                            title: title.clone(),
                                            days,
                                        });
                                    } else {
                                        load_now = Some(entry.path.clone());
                                    }
                                }
                            });
                        });
                        entry_details(ui, entry);
                        ui.add_space(4.0);
                        ui.separator();
                    }
                });
        });
    if let Some(confirm) = chosen {
        state.confirm = Some(confirm);
    }
    if let Some(path) = load_now {
        state.load_open = false;
        actions.push(UiAction::Session(SessionRequest::Load(path)));
    }
    if !open {
        state.load_open = false;
    }
}

/// Die Rückfrage, die gerade wartet, in der Mitte über allem.
fn confirm_window(ctx: &egui::Context, state: &mut SavesUi, actions: &mut Vec<UiAction>) {
    let Some(confirm) = state.confirm.clone() else {
        return;
    };
    let (title, text, yes) = match &confirm {
        Confirm::Overwrite { name, .. } => (
            OVERWRITE_TITLE,
            format!("Einen Spielstand „{name}“ gibt es schon. Überschreiben?"),
            OVERWRITE,
        ),
        Confirm::Delete { title, .. } => (
            DELETE_TITLE,
            format!("„{title}“ endgültig löschen?"),
            DELETE,
        ),
        Confirm::Load { title, days, .. } => (
            DISCARD_TITLE,
            format!(
                "Seit dem letzten Speichern sind {} vergangen. Wer „{title}“ lädt, verliert \
                 sie. Trotzdem laden?",
                if *days == 1 {
                    "1 Tag".to_string()
                } else {
                    format!("{days} Tage")
                }
            ),
            DISCARD,
        ),
    };
    let mut answer = None;
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_width(340.0);
            ui.add(egui::Label::new(text).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new(yes).color(ACCENT)).clicked() {
                    answer = Some(true);
                }
                if ui.button(NO).clicked() {
                    answer = Some(false);
                }
            });
        });
    match answer {
        Some(true) => {
            state.confirm = None;
            match confirm {
                Confirm::Overwrite { path, name } => {
                    state.save_open = false;
                    actions.push(UiAction::Session(SessionRequest::SaveNamed { path, name }));
                }
                Confirm::Delete { path, .. } => {
                    actions.push(UiAction::Session(SessionRequest::Delete(path)));
                }
                Confirm::Load { path, .. } => {
                    state.load_open = false;
                    actions.push(UiAction::Session(SessionRequest::Load(path)));
                }
            }
        }
        Some(false) => state.confirm = None,
        None => {}
    }
}
