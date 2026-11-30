//! Fenster „Speichern“ und „Laden“ mit ihren Rückfragen.

use super::panels::{ACCENT, MUTED, detail, window_room};
use super::{SimRefs, UiAction};
use crate::saves::{DAMAGED, NAME_MAX, SaveDir, SaveEntry, SaveKind, SaveTracker, real_date};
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
/// Antwort der Rückfrage vor „Zum Hauptmenü“.
pub const LEAVE: &str = "Ja, zum Hauptmenü";
/// Antwort der Rückfrage vor „Spiel beenden“.
pub const QUIT: &str = "Ja, beenden";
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
    Overwrite {
        path: PathBuf,
        name: String,
        /// Name des Stands, der heute in der Datei steht; er geht verloren.
        existing: String,
    },
    Delete {
        path: PathBuf,
        title: String,
    },
    Load {
        path: PathBuf,
        title: String,
        days: u64,
    },
    /// Die Partie verlassen: ins Hauptmenü oder ganz beenden (`quit`).
    Leave {
        days: u64,
        quit: bool,
    },
}

/// Zustand der beiden Fenster.
#[derive(Clone, Debug, Default)]
pub struct SavesUi {
    pub save_open: bool,
    pub load_open: bool,
    /// Eingabe im Fenster „Speichern“.
    pub name: String,
    pub confirm: Option<Confirm>,
    /// Ganze Tage seit dem letzten Speichern in der laufenden Partie; 0 im Hauptmenü und
    /// in der Gefechtsübung. Steht vom letzten Frame da, wenn das Menü der Partie fragt.
    pub unsaved_days: u64,
    /// Das Fenster „Speichern“ ist eben aufgegangen und bekommt einen Vorschlag.
    fresh: bool,
    /// Das Namensfeld soll den Fokus bekommen.
    focus_name: bool,
    /// Datei, die „Name übernehmen“ gewählt hat. Sie gilt, bis der Name im Feld sich
    /// ändert; so überschreibt der übernommene Name genau den Stand, von dem er kommt, auch
    /// wenn dessen Datei anders heißt, als der Name es ergäbe.
    target: Option<PathBuf>,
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
            for entry in &mut self.entries {
                if entry.problem.is_none() && tracker.broken.contains(&entry.path) {
                    entry.problem = Some(DAMAGED.to_string());
                }
            }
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
        self.confirm = None;
        self.fresh = true;
    }

    pub fn open_load(&mut self) {
        self.load_open = true;
        self.save_open = false;
        self.confirm = None;
    }

    /// Wie die Liste einen Stand nennt. Tragen zwei Stände denselben Namen, steht der
    /// Dateiname dahinter, damit sie sich unterscheiden lassen.
    pub fn shown_title(&self, entry: &SaveEntry) -> String {
        let title = entry.title();
        let clash = self
            .entries
            .iter()
            .any(|other| other.path != entry.path && other.title() == title);
        match entry.path.file_name().and_then(|name| name.to_str()) {
            Some(file) if clash => format!("{title} ({file})"),
            _ => title,
        }
    }

    /// Verlässt die Partie ins Hauptmenü oder beendet das Spiel. Sind seit dem letzten
    /// Speichern ganze Tage vergangen, fragt das Spiel vorher, wie vor dem Laden.
    pub fn leave(&mut self, quit: bool, actions: &mut Vec<UiAction>) {
        let days = self.unsaved_days;
        if days > 0 {
            self.confirm = Some(Confirm::Leave { days, quit });
        } else {
            actions.push(leave_action(quit));
        }
    }

    /// Nach Laden oder Neubeginn gilt nichts mehr von dem, was hier wartete.
    pub fn forget_game(&mut self) {
        self.confirm = None;
        self.name.clear();
        self.target = None;
    }
}

fn leave_action(quit: bool) -> UiAction {
    if quit {
        UiAction::Quit
    } else {
        UiAction::Session(SessionRequest::QuitToMenu)
    }
}

/// „1 Tag“ oder „N Tage“.
fn days_text(days: u64) -> String {
    if days == 1 {
        "1 Tag".to_string()
    } else {
        format!("{days} Tage")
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
    let community = sim.config.player.map_or("Beobachter", |player| {
        sim.polities.get(player).name.as_str()
    });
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
    // Im ersten Jahr sagt das Datum schon alles.
    let years = match meta.years_played() {
        0 => String::new(),
        1 => " (1 Jahr gespielt)".to_string(),
        years => format!(" ({years} Jahre gespielt)"),
    };
    let ending = meta
        .ending
        .as_ref()
        .map(|ending| format!(" · entschieden: {ending}"))
        .unwrap_or_default();
    let tutorial = if meta.tutorial.is_some() {
        " · Einführung"
    } else {
        ""
    };
    format!(
        "{community} · {}{years}{ending}{tutorial} · Seed {} · {saved}",
        meta.date(),
        meta.seed
    )
}

/// Kopfzeile eines Stands: Farbe, Name, Art. Grau, wenn er sich nicht laden lässt.
fn entry_title(ui: &mut egui::Ui, entry: &SaveEntry, title: &str) {
    let color = entry.meta.as_ref().map_or(MUTED, |meta| {
        Color32::from_rgb(meta.color[0], meta.color[1], meta.color[2])
    });
    let loadable = entry.loadable();
    swatch(ui, if loadable { color } else { GREYED });
    let title = RichText::new(title).strong();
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
    state.unsaved_days = scope
        .tick
        .map_or(0, |tick| scope.tracker.unsaved_days(tick));
    if state.fresh {
        state.fresh = false;
        state.focus_name = true;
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
                let output = egui::TextEdit::singleline(&mut state.name)
                    .char_limit(NAME_MAX)
                    .hint_text("Name des Spielstands")
                    .desired_width(320.0)
                    .show(ui);
                let field = output.response;
                if field.changed() {
                    state.target = None;
                }
                if state.focus_name {
                    // Gleich lostippen: Das Feld hat den Fokus, sobald das Fenster aufgeht,
                    // und der Vorschlag ist markiert, sodass Tippen ihn ersetzt.
                    state.focus_name = false;
                    field.request_focus();
                    let mut edit = output.state;
                    edit.cursor
                        .set_char_range(Some(egui::text::CCursorRange::select_all(&output.galley)));
                    edit.store(ui.ctx(), field.id);
                }
                if field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
                if field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                    // Esc im Feld schließt das Fenster, wie Esc sonst auch.
                    state.save_open = false;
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
            let path = state
                .target
                .clone()
                .unwrap_or_else(|| scope.dir.named(&name));
            ui.label(detail(format!("Datei: {}", path.display())).color(MUTED));
            if submit && !name.is_empty() {
                if path.is_file() {
                    state.confirm = Some(Confirm::Overwrite {
                        path: path.clone(),
                        name: name.clone(),
                        existing: SaveEntry::read(path.clone()).title(),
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
                        let shown = state.shown_title(entry);
                        ui.horizontal(|ui| {
                            entry_title(ui, entry, &shown);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .small_button("Name übernehmen")
                                    .on_hover_text("Setzt diesen Namen ins Feld oben.")
                                    .clicked()
                                {
                                    take = Some((entry.title(), entry.path.clone()));
                                }
                            });
                        });
                        entry_details(ui, entry);
                        ui.add_space(4.0);
                    }
                });
            if let Some((title, path)) = take {
                state.name = title;
                state.target = Some(path);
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
                         von selbst; die Stände liegen in {}/.",
                        scope.dir.0.display()
                    ))
                    .color(MUTED),
                );
                return;
            }
            ui.label(
                detail(format!(
                    "Der jüngste zuerst. Die Stände liegen in {}/.",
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
                        let title = state.shown_title(entry);
                        ui.horizontal(|ui| {
                            entry_title(ui, entry, &title);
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
    let id = egui::Id::new(Some(match &confirm {
        Confirm::Overwrite { .. } => OVERWRITE_TITLE,
        Confirm::Delete { .. } => DELETE_TITLE,
        Confirm::Load { .. } | Confirm::Leave { .. } => DISCARD_TITLE,
    }));
    // Eine neue Rückfrage liegt über dem Fenster, aus dem sie kommt.
    ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id));
    let (title, text, yes) = match &confirm {
        Confirm::Overwrite {
            name,
            existing,
            path,
        } => (
            OVERWRITE_TITLE,
            if existing == name {
                format!("Einen Spielstand „{name}“ gibt es schon. Überschreiben?")
            } else {
                // Verschiedene Namen können dieselbe Datei ergeben; genannt wird, was
                // verloren geht.
                format!(
                    "„{name}“ wird in {} gespeichert. Dort steht schon der Spielstand \
                     „{existing}“. Überschreiben?",
                    path.display()
                )
            },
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
                days_text(*days)
            ),
            DISCARD,
        ),
        Confirm::Leave { days, quit } => (
            DISCARD_TITLE,
            format!(
                "Seit dem letzten Speichern sind {} vergangen. Sie gehen verloren. {}",
                days_text(*days),
                if *quit {
                    "Trotzdem beenden?"
                } else {
                    "Trotzdem zum Hauptmenü?"
                }
            ),
            if *quit { QUIT } else { LEAVE },
        ),
    };
    let mut answer = None;
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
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
                Confirm::Overwrite { path, name, .. } => {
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
                Confirm::Leave { quit, .. } => actions.push(leave_action(quit)),
            }
        }
        Some(false) => state.confirm = None,
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saves::{SaveDir, SaveEntry};
    use crate::state::AppState;
    use crate::testing::TestGame;
    use crate::time_control::SimSpeed;
    use crate::ui::UiState;
    use bevy::prelude::{KeyCode, Vec2};
    use sim::clock::{DAYS_PER_YEAR, SimClock, TICKS_PER_DAY};
    use sim::polity::Polities;
    use sim::state::{SAVE_FORMAT, SaveHeader, SimConfig};

    fn campaign() -> TestGame {
        let mut game = TestGame::start("--seed 3");
        game.frames(4);
        assert_eq!(game.state(), AppState::InGame);
        game
    }

    fn run_days(game: &mut TestGame, frames: usize) {
        *game.world_mut().resource_mut::<SimSpeed>() = SimSpeed {
            paused: false,
            level: 5,
        };
        game.frames(frames);
        game.world_mut().resource_mut::<SimSpeed>().paused = true;
        game.frames(2);
    }

    fn ui(game: &mut TestGame) -> &mut SavesUi {
        // Nur zum Lesen und für das Namensfeld; alles andere geht über Klicks.
        &mut game
            .app
            .world_mut()
            .resource_mut::<UiState>()
            .into_inner()
            .saves
    }

    fn tick(game: &TestGame) -> u64 {
        game.resource::<SimClock>().tick
    }

    fn header(path: &std::path::Path) -> SaveHeader {
        SaveHeader::read(path).expect("Kopf lesbar")
    }

    fn fits(game: &mut TestGame, title: &str, size: Vec2) {
        let rect = game
            .window_rect(title)
            .unwrap_or_else(|| panic!("Fenster „{title}“ fehlt bei {size}"));
        assert!(
            rect.left() >= 0.0
                && rect.top() >= 0.0
                && rect.right() <= size.x
                && rect.bottom() <= size.y,
            "„{title}“ {rect:?} ragt bei {size} über den Rand"
        );
    }

    #[test]
    fn saving_overwriting_and_loading_through_the_windows() {
        let mut game = campaign();
        run_days(&mut game, 30);
        let saved_tick = tick(&game);
        assert!(saved_tick > TICKS_PER_DAY);
        let player = game.resource::<SimConfig>().player.unwrap();
        let community = game.resource::<Polities>().get(player).name.clone();

        // F6 öffnet „Speichern“ mit einem Vorschlag aus Gemeinschaft und Jahr.
        game.key(KeyCode::F6);
        game.frames(2);
        assert!(game.window_rect(SAVE_TITLE).is_some());
        assert!(
            ui(&mut game).name.starts_with(&community),
            "{}",
            ui(&mut game).name
        );
        // Das Feld hat den Fokus, der Vorschlag ist markiert: Tippen ersetzt ihn.
        game.type_text("Erster Versuch");
        assert_eq!(ui(&mut game).name, "Erster Versuch");
        game.click_on(SAVE);
        game.frames(3);
        let path = SaveDir(game.save_dir()).named("Erster Versuch");
        assert!(path.ends_with("erster_versuch.ron"), "{path:?}");
        let head = header(&path);
        assert_eq!(head.format, SAVE_FORMAT);
        let meta = head.meta.expect("Angaben");
        assert_eq!(meta.name, "Erster Versuch");
        assert_eq!(meta.community, community);
        assert_eq!(meta.tick, saved_tick);
        assert_eq!(meta.seed, 3);
        assert!(meta.saved_at > 1_700_000_000);
        assert!(
            !ui(&mut game).save_open,
            "das Fenster schließt nach dem Speichern"
        );

        // Derselbe Name später: Das Spiel fragt erst.
        run_days(&mut game, 20);
        game.key(KeyCode::F6);
        game.frames(2);
        ui(&mut game).name = "Erster Versuch".into();
        game.frames(1);
        game.click_on(SAVE);
        game.frames(2);
        assert!(game.window_rect(OVERWRITE_TITLE).is_some());
        game.click_on(NO);
        game.frames(3);
        assert_eq!(
            header(&path).meta.unwrap().tick,
            saved_tick,
            "nicht überschrieben"
        );
        assert!(game.window_rect(OVERWRITE_TITLE).is_none());
        game.click_on(SAVE);
        game.frames(2);
        game.click_on(OVERWRITE);
        game.frames(3);
        let later = tick(&game);
        assert!(later > saved_tick);
        assert_eq!(header(&path).meta.unwrap().tick, later);

        // Weiterspielen, dann über „Laden“ zurück: Das Spiel fragt, weil Tage ungesichert
        // sind, und stellt Datum und Gemeinschaft wieder her.
        run_days(&mut game, 20);
        assert!(tick(&game) > later + TICKS_PER_DAY);
        game.key(KeyCode::F8);
        game.frames(3);
        assert!(game.window_rect(LOAD_TITLE).is_some());
        game.click_on(&row_button(LOAD, "Erster Versuch"));
        game.frames(2);
        assert!(game.window_rect(DISCARD_TITLE).is_some());
        game.click_on(DISCARD);
        game.frames(6);
        assert_eq!(tick(&game), later);
        assert_eq!(game.resource::<Polities>().get(player).name, community);
        assert!(!ui(&mut game).load_open);
        // Esc im Namensfeld schließt das Fenster, ohne das Menü zu öffnen.
        game.key(KeyCode::F6);
        game.frames(2);
        assert!(ui(&mut game).save_open);
        game.key(KeyCode::Escape);
        assert!(!ui(&mut game).save_open);
        assert!(!game.resource::<UiState>().menu_open);
        // Esc schließt erst die Rückfrage, dann das Fenster, und erst dann kommt das Menü.
        game.key(KeyCode::F8);
        game.frames(3);
        game.click_on(&row_button(REMOVE, "Erster Versuch"));
        game.frames(2);
        assert!(ui(&mut game).confirm.is_some());
        game.key(KeyCode::Escape);
        assert!(ui(&mut game).confirm.is_none());
        assert!(ui(&mut game).load_open);
        game.key(KeyCode::Escape);
        assert!(!ui(&mut game).load_open);
        assert!(!game.resource::<UiState>().menu_open);
        game.key(KeyCode::Escape);
        assert!(game.resource::<UiState>().menu_open);
        game.key(KeyCode::Escape);
        assert!(path.is_file());
        // Gleich nach dem Laden ist nichts ungesichert: Laden fragt nicht.
        game.key(KeyCode::F8);
        game.frames(3);
        game.click_on(&row_button(LOAD, "Erster Versuch"));
        game.frames(6);
        assert!(ui(&mut game).confirm.is_none());
        assert_eq!(tick(&game), later);
    }

    #[test]
    fn the_load_window_greys_incompatible_saves_and_deletes_after_asking() {
        let mut game = campaign();
        run_days(&mut game, 10);
        let dir = SaveDir(game.save_dir());
        // F5 und ein Stand aus einer älteren Fassung, dazu eine Datei, die keiner ist.
        game.key(KeyCode::F5);
        game.frames(3);
        assert!(dir.quick().is_file());
        let old = dir.named("alt");
        std::fs::write(&old, "(format:3,data_hash:1,state:(galaxy:42))").unwrap();
        std::fs::write(dir.named("kaputt"), "kein Spielstand").unwrap();

        game.key(KeyCode::F8);
        game.frames(3);
        assert!(
            game.button(&row_button(LOAD, crate::saves::QUICK_LABEL))
                .is_some()
        );
        assert!(game.disabled_button(&row_button(LOAD, "alt")).is_some());
        assert!(game.button(&row_button(LOAD, "alt")).is_none());
        assert!(game.disabled_button(&row_button(LOAD, "kaputt")).is_some());
        let reason = crate::saves::incompatibility(3).unwrap();
        assert!(game.text(&reason).is_some(), "Grund fehlt: {reason}");
        assert!(game.text(crate::saves::UNREADABLE).is_some());
        // Der jüngste steht oben; die Liste kennt alle drei.
        let entries: Vec<SaveEntry> = ui(&mut game).entries().to_vec();
        assert_eq!(entries.len(), 3);

        // Löschen fragt; „Nein“ lässt die Datei liegen.
        game.click_on(&row_button(REMOVE, "alt"));
        game.frames(2);
        assert!(game.window_rect(DELETE_TITLE).is_some());
        game.click_on(NO);
        game.frames(2);
        assert!(old.is_file());
        game.click_on(&row_button(REMOVE, "alt"));
        game.frames(2);
        game.click_on(DELETE);
        game.frames(3);
        assert!(!old.is_file());
        assert!(game.button(&row_button(REMOVE, "alt")).is_none());
        assert_eq!(ui(&mut game).entries().len(), 2);
    }

    #[test]
    fn autosave_rotates_through_three_places_once_a_year() {
        let mut game = campaign();
        let dir = SaveDir(game.save_dir());
        let year = DAYS_PER_YEAR * TICKS_PER_DAY;
        // Die Zeit steht; nur die Uhr springt über den Jahreswechsel.
        for (years, slot) in [(1, 1), (2, 2), (3, 3), (4, 1), (5, 2)] {
            game.world_mut().resource_mut::<SimClock>().tick = years * year + 3;
            game.frames(3);
            let meta = header(&dir.auto(slot)).meta.expect("Angaben");
            assert_eq!(meta.tick, years * year + 3, "Jahr {years}, Platz {slot}");
            assert_eq!(meta.name, format!("{} {slot}", crate::saves::AUTO_LABEL));
        }
        assert!(!dir.auto(4).exists());
        // Im selben Jahr nicht noch einmal.
        let before = header(&dir.auto(3)).meta.unwrap();
        game.world_mut().resource_mut::<SimClock>().tick = 5 * year + 400;
        game.frames(3);
        assert_eq!(header(&dir.auto(3)).meta.unwrap(), before);
        // In der Liste heißen sie „Automatisch“.
        game.key(KeyCode::F8);
        game.frames(3);
        assert!(
            game.button(&row_button(
                LOAD,
                &format!("{} 2", crate::saves::AUTO_LABEL)
            ))
            .is_some()
        );
    }

    #[test]
    fn the_main_menu_continues_with_the_newest_save_and_lists_all() {
        let mut game = campaign();
        run_days(&mut game, 10);
        game.key(KeyCode::F5);
        game.frames(3);
        let saved = tick(&game);
        game.send(crate::session::SessionRequest::QuitToMenu);
        game.frames(4);
        assert_eq!(game.state(), AppState::MainMenu);
        assert!(game.button(crate::ui::panels::LOAD_MENU).is_some());
        game.click_on(crate::ui::panels::LOAD_MENU);
        game.frames(3);
        assert!(game.window_rect(LOAD_TITLE).is_some());
        assert!(game.window_rect("hauptmenue").is_none());
        game.click_on(&row_button(LOAD, crate::saves::QUICK_LABEL));
        game.frames(6);
        assert_eq!(game.state(), AppState::InGame);
        assert_eq!(tick(&game), saved);
        game.send(crate::session::SessionRequest::QuitToMenu);
        game.frames(4);
        game.click_on(crate::ui::panels::CONTINUE);
        game.frames(6);
        assert_eq!(game.state(), AppState::InGame);
        assert_eq!(tick(&game), saved);
    }

    #[test]
    fn the_windows_fit_both_window_sizes() {
        let mut game = campaign();
        let dir = SaveDir(game.save_dir());
        // Genug Stände, dass die Liste rollen muss.
        for index in 0..14 {
            game.send(crate::session::SessionRequest::SaveNamed {
                path: dir.named(&format!("Stand {index}")),
                name: format!("Stand mit einem recht langen Namen {index}"),
            });
            game.frames(1);
        }
        game.frames(2);
        for size in [Vec2::new(1280.0, 720.0), Vec2::new(1600.0, 900.0)] {
            game.resize(size);
            game.frames(3);
            game.key(KeyCode::F6);
            game.frames(4);
            fits(&mut game, SAVE_TITLE, size);
            ui(&mut game).name = "Stand 0".into();
            game.frames(1);
            game.click_on(SAVE);
            game.frames(2);
            game.click_on(NO);
            game.frames(2);
            game.key(KeyCode::F8);
            game.frames(4);
            fits(&mut game, LOAD_TITLE, size);
            // Die oberste Zeile: Welche das ist, hängt an der Sekunde des Speicherns, und eine
            // weiter unten kann außerhalb der Rollfläche liegen.
            let top = ui(&mut game).entries()[0].title();
            game.click_on(&row_button(REMOVE, &top));
            game.frames(3);
            fits(&mut game, DELETE_TITLE, size);
            game.click_on(NO);
            game.key(KeyCode::F8);
            game.frames(10);
        }
    }

    /// Die F-Tasten wirken auch, während das Namensfeld den Fokus hat: F6 schließt
    /// „Speichern“ wieder, F8 wechselt zu „Laden“.
    #[test]
    fn function_keys_work_while_the_name_field_has_the_focus() {
        let mut game = campaign();
        game.key(KeyCode::F6);
        game.frames(2);
        assert!(ui(&mut game).save_open);
        game.frames(2);
        assert!(
            game.resource::<bevy_egui::input::EguiWantsInput>()
                .wants_any_keyboard_input(),
            "das Namensfeld hat den Fokus"
        );
        game.key(KeyCode::F6);
        game.frames(2);
        assert!(!ui(&mut game).save_open, "F6 schließt „Speichern“");
        assert!(game.window_rect(SAVE_TITLE).is_none());
        game.key(KeyCode::F6);
        game.frames(2);
        assert!(ui(&mut game).save_open);
        game.key(KeyCode::F8);
        game.frames(2);
        assert!(!ui(&mut game).save_open);
        assert!(ui(&mut game).load_open, "F8 wechselt zu „Laden“");
        game.key(KeyCode::F8);
        game.frames(2);
        assert!(!ui(&mut game).load_open);
    }

    /// Im Hauptmenü öffnet F8 „Laden“; Esc schließt erst die Rückfrage, dann die Liste.
    #[test]
    fn the_main_menu_knows_f8_and_esc() {
        let mut game = campaign();
        game.key(KeyCode::F5);
        game.frames(3);
        game.send(crate::session::SessionRequest::QuitToMenu);
        game.frames(4);
        assert_eq!(game.state(), AppState::MainMenu);
        game.key(KeyCode::F8);
        game.frames(3);
        assert!(game.window_rect(LOAD_TITLE).is_some());
        game.click_on(&row_button(REMOVE, crate::saves::QUICK_LABEL));
        game.frames(2);
        assert!(game.window_rect(DELETE_TITLE).is_some());
        game.key(KeyCode::Escape);
        game.frames(2);
        assert!(game.window_rect(DELETE_TITLE).is_none());
        assert!(game.window_rect(LOAD_TITLE).is_some());
        game.key(KeyCode::Escape);
        game.frames(2);
        assert!(game.window_rect(LOAD_TITLE).is_none());
        assert!(game.button(crate::ui::panels::CONTINUE).is_some());
        assert_eq!(game.state(), AppState::MainMenu);
        game.key(KeyCode::F8);
        game.frames(3);
        assert!(game.window_rect(LOAD_TITLE).is_some());
        game.key(KeyCode::F8);
        game.frames(3);
        assert!(game.window_rect(LOAD_TITLE).is_none());
        assert!(
            SaveDir(game.save_dir()).quick().is_file(),
            "nichts gelöscht"
        );
    }

    /// Ein abgeschnittener Stand steht gleich grau in der Liste; einer, dessen Inhalt erst
    /// beim Laden scheitert, meldet das auf Deutsch, ist danach grau, und „Weiterspielen“
    /// nimmt ihn nicht wieder.
    #[test]
    fn damaged_saves_are_greyed_and_never_continued() {
        let mut game = campaign();
        run_days(&mut game, 10);
        let dir = SaveDir(game.save_dir());
        game.key(KeyCode::F5);
        game.frames(3);
        let good = std::fs::read_to_string(dir.quick()).unwrap();
        assert!(good.len() > 40_000);
        // Abgeschnitten wie eine halb kopierte Datei; die Angaben im Kopf sind heil.
        let cut = dir.named("abgeschnitten");
        std::fs::write(&cut, &good[..good.len() / 2]).unwrap();
        // Heiler Anfang und heiles Ende, kaputte Mitte; neuer als der Schnellspeicher.
        let middle = good.len() / 2;
        let broken = dir.named("verdorben");
        std::fs::write(
            &broken,
            format!("{}§§kaputt§§{}", &good[..middle], &good[middle + 40..]),
        )
        .unwrap();
        let saved_at = header(&dir.quick()).meta.unwrap().saved_at;
        let text = std::fs::read_to_string(&broken).unwrap();
        let old_at = format!("saved_at:{saved_at}");
        assert!(text.contains(&old_at), "Zeit im Kopf");
        std::fs::write(
            &broken,
            text.replacen(&old_at, &format!("saved_at:{}", saved_at + 60), 1),
        )
        .unwrap();
        // Alle drei tragen den Namen des Schnellspeichers: Die Liste nennt die Dateien.
        let quick = crate::saves::QUICK_LABEL;
        game.key(KeyCode::F8);
        game.frames(3);
        assert!(
            game.disabled_button(&row_button(LOAD, &format!("{quick} (abgeschnitten.ron)")))
                .is_some(),
            "abgeschnitten ist grau"
        );
        assert!(
            game.button(&row_button(LOAD, &format!("{quick} (verdorben.ron)")))
                .is_some()
        );
        assert!(
            game.button(&row_button(LOAD, &format!("{quick} (schnell.ron)")))
                .is_some()
        );
        assert!(game.text(crate::saves::DAMAGED).is_some());
        let newest = ui(&mut game)
            .newest_loadable()
            .map(|entry| entry.path.clone());
        assert_eq!(newest, Some(broken.clone()), "noch sieht er heil aus");
        game.key(KeyCode::F8);
        game.frames(2);

        // Laden scheitert mit einem deutschen Satz; die Partie bleibt.
        let at = tick(&game);
        game.send(crate::session::SessionRequest::Load(broken.clone()));
        game.frames(3);
        let notice = game.resource::<crate::session::Notice>().clone();
        assert!(notice.is_error);
        assert!(
            notice.text.contains("beschädigt oder unvollständig")
                && notice.text.contains("verdorben.ron")
                && !notice.text.contains("Expected"),
            "{}",
            notice.text
        );
        assert_eq!(tick(&game), at);
        game.frames(2);
        let entry = ui(&mut game)
            .entries()
            .iter()
            .find(|entry| entry.path == broken)
            .cloned()
            .expect("in der Liste");
        assert_eq!(entry.problem.as_deref(), Some(crate::saves::DAMAGED));
        assert_eq!(
            ui(&mut game)
                .newest_loadable()
                .map(|entry| entry.path.clone()),
            Some(dir.quick())
        );

        // „Weiterspielen“ im Hauptmenü nimmt den heilen Schnellspeicher.
        game.send(crate::session::SessionRequest::QuitToMenu);
        game.frames(4);
        game.click_on(crate::ui::panels::CONTINUE);
        game.frames(6);
        assert_eq!(game.state(), AppState::InGame);
        assert_eq!(tick(&game), at);
    }

    /// Verschiedene Namen, dieselbe Datei: Die Rückfrage nennt den Stand, der verloren geht.
    /// „Name übernehmen“ überschreibt genau den Stand, von dem der Name kommt.
    #[test]
    fn overwriting_names_the_save_that_is_lost() {
        let mut game = campaign();
        let dir = SaveDir(game.save_dir());
        game.send(crate::session::SessionRequest::SaveNamed {
            path: dir.named("Krieg 2"),
            name: "Krieg 2".into(),
        });
        game.frames(3);
        game.key(KeyCode::F6);
        game.frames(2);
        game.type_text("KRIEG!2");
        game.click_on(SAVE);
        game.frames(2);
        let Some(Confirm::Overwrite { existing, path, .. }) = ui(&mut game).confirm.clone() else {
            panic!("Rückfrage fehlt");
        };
        assert_eq!(existing, "Krieg 2");
        assert_eq!(path, dir.named("Krieg 2"));
        let asked = game
            .labels()
            .into_iter()
            .any(|(text, _)| text.contains("„Krieg 2“") && text.contains("„KRIEG!2“"));
        assert!(asked, "die Rückfrage nennt beide Namen");
        game.click_on(NO);
        game.frames(2);
        game.key(KeyCode::F6);
        game.frames(2);

        // Eine Datei, deren Name nicht zu ihrem Stand passt (von Hand umbenannt).
        std::fs::remove_file(dir.named("Krieg 2")).unwrap();
        let renamed = dir.0.join("von_hand.ron");
        game.send(crate::session::SessionRequest::SaveNamed {
            path: renamed.clone(),
            name: "Wunschname".into(),
        });
        game.frames(3);
        game.key(KeyCode::F6);
        game.frames(2);
        game.click_on("Name übernehmen");
        game.frames(2);
        assert_eq!(ui(&mut game).name, "Wunschname");
        game.click_on(SAVE);
        game.frames(2);
        assert!(game.window_rect(OVERWRITE_TITLE).is_some());
        game.click_on(OVERWRITE);
        game.frames(3);
        assert!(renamed.is_file());
        assert!(
            !dir.named("Wunschname").exists(),
            "keine zweite Datei neben dem übernommenen Stand"
        );
    }

    #[test]
    fn leaving_the_game_asks_before_unsaved_days_are_lost() {
        use crate::ui::panels::{QUIT_GAME, TO_MENU};

        let mut game = campaign();
        // Gleich zu Beginn ist nichts verloren: „Zum Hauptmenü“ fragt nicht.
        game.key(KeyCode::Escape);
        game.frames(2);
        game.click_on(TO_MENU);
        game.frames(4);
        assert_eq!(game.state(), AppState::MainMenu);

        // Nach ein paar Tagen fragt es, und „Nein“ lässt die Partie stehen.
        game.click_on("Neue Partie");
        game.frames(4);
        run_days(&mut game, 30);
        let days = ui(&mut game).unsaved_days;
        assert!(days > 0);
        game.key(KeyCode::Escape);
        game.frames(2);
        game.click_on(TO_MENU);
        game.frames(2);
        assert!(game.window_rect(DISCARD_TITLE).is_some());
        assert_eq!(
            ui(&mut game).confirm,
            Some(Confirm::Leave { days, quit: false })
        );
        game.click_on(NO);
        game.frames(3);
        assert_eq!(game.state(), AppState::InGame);
        assert!(ui(&mut game).confirm.is_none());

        // „Spiel beenden“ fragt ebenso; „Nein“ beendet nichts.
        game.key(KeyCode::Escape);
        game.frames(2);
        game.click_on(QUIT_GAME);
        game.frames(2);
        assert_eq!(
            ui(&mut game).confirm,
            Some(Confirm::Leave { days, quit: true })
        );
        game.click_on(NO);
        game.frames(3);
        assert!(game.app.should_exit().is_none());
        assert_eq!(game.state(), AppState::InGame);

        // „Ja, zum Hauptmenü“ verlässt die Partie.
        game.key(KeyCode::Escape);
        game.frames(2);
        game.click_on(TO_MENU);
        game.frames(2);
        game.click_on(LEAVE);
        game.frames(4);
        assert_eq!(game.state(), AppState::MainMenu);

        // Nach dem Speichern beendet „Spiel beenden“ ohne Rückfrage.
        game.click_on("Neue Partie");
        game.frames(4);
        run_days(&mut game, 30);
        game.key(KeyCode::F5);
        game.frames(3);
        assert_eq!(ui(&mut game).unsaved_days, 0);
        game.key(KeyCode::Escape);
        game.frames(2);
        game.click_on(QUIT_GAME);
        assert_eq!(game.run_to_exit(3), bevy::app::AppExit::Success);
        assert!(ui(&mut game).confirm.is_none());
    }

    #[test]
    fn yes_on_the_question_before_quitting_ends_the_game() {
        use crate::ui::panels::QUIT_GAME;

        let mut game = campaign();
        run_days(&mut game, 30);
        game.key(KeyCode::Escape);
        game.frames(2);
        game.click_on(QUIT_GAME);
        game.frames(2);
        assert!(game.window_rect(DISCARD_TITLE).is_some());
        game.click_on(QUIT);
        assert_eq!(game.run_to_exit(3), bevy::app::AppExit::Success);
    }
}
