//! Die einzelnen Fenster und Leisten.

use super::format::{decimal, percent, population};
use super::{
    LeftTab, UiState, analysis, diplomacy, economy, endgame, finance, fleets, siege, tech,
};
use crate::battle_view::campaign::{BattleMarker, WATCH, can_watch};
use crate::endings;
use crate::history::PriceHistory;
use crate::map::Selection;
use crate::saves::SaveDir;
use crate::session::{Notice, SessionRequest};
use crate::siege_markers::SiegeMarker;
use crate::time_control::{SPEED_LABELS, SimSpeed};
use bevy_egui::egui::{self, Align, Align2, Color32, Layout, RichText};
use sim::chronicle::{Chronicle, ChronicleKind};
use sim::clock::{SimClock, date_of_tick};
use sim::command::{QueuedCommand, SimCommand};
use sim::data::{GameData, Rgb};
use sim::diplomacy::Diplomacy;
use sim::economy::{Economy, to_credits};
use sim::endgame::Endgame;
use sim::finance::Finance;
use sim::fleet::{Battles, Fleets};
use sim::galaxy::Galaxy;
use sim::ids::{BattleId, PlanetId, PolityId, SystemId};
use sim::logistics::Logistics;
use sim::polity::{Polities, can_claim};
use sim::siege::{SiegeCard, Sieges};
use sim::state::SimConfig;
use sim::tech::Research;

/// Lesender Blick auf die laufende Partie.
pub struct SimRefs<'a> {
    pub data: &'a GameData,
    pub galaxy: &'a Galaxy,
    pub polities: &'a Polities,
    pub clock: &'a SimClock,
    pub config: &'a SimConfig,
    pub chronicle: &'a Chronicle,
    pub economy: &'a Economy,
    pub finance: &'a Finance,
    pub logistics: &'a Logistics,
    pub fleets: &'a Fleets,
    pub battles: &'a Battles,
    pub research: &'a Research,
    pub diplomacy: &'a Diplomacy,
    pub sieges: &'a Sieges,
    /// Wege der Welten, Schicksal des Spielers und der Ausgang der Partie.
    pub endgame: &'a Endgame,
    pub history: &'a PriceHistory,
    /// Befehle, die auf den nächsten Takt warten (die Zeit steht). Nur zum Lesen: Was
    /// schon vorgemerkt ist, bietet die Oberfläche nicht an, als wäre nichts geschehen.
    pub pending: &'a [QueuedCommand],
}

/// Der Teil des Bildschirms unter der Kopfleiste. Die Fenster der Partie bleiben in ihm,
/// auch wenn das Spielfenster kleiner wird: Datum, Pause und Stufen bleiben erreichbar.
pub fn window_area(ctx: &egui::Context, bar_bottom: f32) -> egui::Rect {
    let screen = ctx.content_rect();
    egui::Rect::from_min_max(egui::pos2(screen.left(), bar_bottom), screen.max)
}

/// Höchste Höhe für den Inhalt eines Fensters, das in `area` ganz Platz haben soll: Titel
/// und Rahmen brauchen ihren Teil.
pub fn window_room(area: egui::Rect) -> f32 {
    (area.height() - 64.0).max(160.0)
}

/// Was der Spieler in der Oberfläche ausgelöst hat.
#[derive(Clone, Debug)]
pub enum UiAction {
    Session(SessionRequest),
    TogglePause,
    SetSpeed(usize),
    Select(Selection),
    Focus(SystemId),
    /// Emittenten an der Börse zeigen.
    ShowIssuer(sim::ids::IssuerId),
    Command(SimCommand),
    /// Ein laufendes Gefecht der Partie in der Schlachtansicht zeigen.
    WatchBattle(sim::ids::BattleId),
    /// Das Fenster „Belagerung“ bei der Belagerung dieser Welt öffnen.
    ShowSiege(PlanetId),
    /// Das Fenster „Diplomatie“ bei dieser Gemeinschaft öffnen.
    ShowDiplomacy(PolityId),
    /// Die Belagerung dieser Welt in der Orbitansicht zeigen.
    WatchSiege(PlanetId),
    /// Die vorgemerkte Antwort auf diesen Vorschlag zurücknehmen, ehe sie gilt.
    RetractAnswer(u32),
    Quit,
}

pub const ACCENT: Color32 = Color32::from_rgb(250, 180, 64);
pub const MUTED: Color32 = Color32::from_rgb(140, 150, 165);

/// Text für Einzelheiten und Erläuterungen: kleiner als der Fließtext, aber gut lesbar.
pub fn detail(text: impl Into<String>) -> RichText {
    RichText::new(text).size(11.0)
}

pub fn apply_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    // Deckend: Durch leicht durchsichtige Leisten, Tafeln und Fenster schienen die
    // Beschriftungen der Karte und die Markierungen der Schlacht in ihren Text.
    visuals.panel_fill = Color32::from_rgb(14, 17, 26);
    visuals.window_fill = Color32::from_rgb(18, 22, 33);
    visuals.selection.bg_fill = Color32::from_rgb(60, 90, 140);
    ctx.set_visuals(visuals);
}

/// Leiste aus einer linken und einer rechtsbündigen Gruppe. Reicht die Breite nicht für
/// beide nebeneinander (schmales Fenster), rückt die rechte Gruppe in eine zweite Zeile,
/// statt die linke zu überdecken.
pub fn split_bar(
    ui: &mut egui::Ui,
    left: impl FnOnce(&mut egui::Ui),
    right: impl FnOnce(&mut egui::Ui),
) {
    // Wie breit die rechte Gruppe ist, zeigt sich erst beim Zeichnen; es zählt die Breite
    // aus dem vorigen Durchlauf.
    let id = ui.id().with("rechte_gruppe");
    let known: Option<f32> = ui.data(|data| data.get_temp(id));
    let full = ui.available_width();
    let gap = ui.spacing().item_spacing.x * 2.0;
    let mut right = Some(right);
    let mut measured = None;
    ui.horizontal(|ui| {
        left(ui);
        let used = ui.min_rect().width();
        if known.is_none_or(|width| used + gap + width <= full)
            && let Some(right) = right.take()
        {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                right(ui);
                measured = Some(ui.min_rect().width());
            });
        }
    });
    if let Some(right) = right {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                right(ui);
                measured = Some(ui.min_rect().width());
            });
        });
    }
    if let Some(width) = measured {
        ui.data_mut(|data| data.insert_temp(id, width));
    }
}

pub fn color32(color: Rgb) -> Color32 {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(byte(color.0), byte(color.1), byte(color.2))
}

/// Knöpfe des Hauptmenüs und des Menüs der Partie, die Tests und README nennen.
pub const CONTINUE: &str = "Weiterspielen";
pub const LOAD_MENU: &str = "Laden …";
pub const SAVE_MENU: &str = "Speichern …";
pub const QUICKSAVE: &str = "Schnellspeichern (F5)";
pub const QUICKLOAD: &str = "Schnellladen (F9)";

pub fn main_menu(root: &mut egui::Ui, state: &mut UiState, actions: &mut Vec<UiAction>) {
    egui::Window::new("hauptmenue")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(root.ctx(), |ui| {
            ui.set_width(380.0);
            ui.vertical_centered(|ui| {
                ui.add_space(10.0);
                ui.label(RichText::new("KONFLUENZ").size(40.0).strong().color(ACCENT));
                ui.label(RichText::new("Es kann nur eine Gemeinschaft geben.").italics());
                ui.add_space(18.0);
            });
            ui.vertical_centered_justified(|ui| {
                if ui
                    .add(egui::Button::new(
                        RichText::new(crate::tutorial::TITLE)
                            .size(18.0)
                            .color(ACCENT),
                    ))
                    .on_hover_text(tutorial_hint())
                    .clicked()
                {
                    actions.push(UiAction::Session(SessionRequest::Tutorial));
                }
            });
            ui.vertical_centered(|ui| {
                ui.small("Für den Anfang: eine ruhige Partie mit Begleiter.");
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.label("Seed");
                ui.add(egui::TextEdit::singleline(&mut state.seed_text).desired_width(140.0));
                if ui.button("Würfeln").clicked() {
                    state.seed_text = random_seed().to_string();
                }
            });
            ui.small("Gleicher Seed, gleiche Galaxie, gleicher Verlauf.");
            ui.add_space(10.0);
            let seed = state.seed_text.trim().parse::<u64>();
            ui.vertical_centered_justified(|ui| {
                if ui
                    .add_enabled(
                        seed.is_ok(),
                        egui::Button::new(RichText::new("Neue Partie").size(18.0)),
                    )
                    .on_disabled_hover_text("Der Seed muss eine ganze Zahl sein.")
                    .clicked()
                    && let Ok(seed) = seed
                {
                    actions.push(UiAction::Session(SessionRequest::NewGame { seed }));
                }
                let newest = state.saves.newest_loadable().map(|entry| {
                    (
                        entry.path.clone(),
                        format!(
                            "Lädt den jüngsten Spielstand: „{}“\n{}",
                            entry.title(),
                            super::saves::entry_line(entry)
                        ),
                    )
                });
                let button = ui
                    .add_enabled(newest.is_some(), egui::Button::new(CONTINUE))
                    .on_disabled_hover_text("Noch kein Spielstand vorhanden.");
                if let Some((path, hover)) = newest
                    && button.on_hover_text(hover).clicked()
                {
                    actions.push(UiAction::Session(SessionRequest::Load(path)));
                }
                if ui
                    .add_enabled(
                        !state.saves.entries().is_empty(),
                        egui::Button::new(LOAD_MENU),
                    )
                    .on_hover_text("Alle Spielstände, der jüngste zuerst.")
                    .on_disabled_hover_text("Noch kein Spielstand vorhanden.")
                    .clicked()
                {
                    state.saves.open_load();
                }
                if ui
                    .button("Gefechtsübung")
                    .on_hover_text("Ein einzelnes Gefecht mit frei gewählten Flotten, in 3D.")
                    .clicked()
                {
                    state.practice_open = true;
                }
                if ui.button("Beenden").clicked() {
                    actions.push(UiAction::Quit);
                }
            });
            ui.add_space(6.0);
        });
}

fn random_seed() -> u64 {
    // Nur für den Vorschlag im Menü; die Partie selbst hängt allein am gewählten Seed.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.subsec_nanos())
        .unwrap_or(1);
    (nanos % 1_000_000) as u64
}

pub fn in_game(
    root: &mut egui::Ui,
    sim: &SimRefs,
    state: &mut UiState,
    speed: &SimSpeed,
    selection: &Selection,
    markers: &[BattleMarker],
    actions: &mut Vec<UiAction>,
) {
    // Karten der Belagerungen und Probeläufe gelten für einen Tag und eine Lage.
    state.siege.cache.refresh(sim);
    let bar =
        egui::Panel::top("kopfleiste").show(root, |ui| top_bar(ui, sim, state, speed, actions));
    egui::Panel::bottom("chronik")
        .resizable(true)
        .default_size(118.0)
        .size_range(60.0..=320.0)
        .show(root, |ui| {
            chronicle(ui, sim, state.siege.cache.cards(), actions)
        });
    egui::Panel::left("auswahl")
        .resizable(true)
        .default_size(430.0)
        .size_range(300.0..=640.0)
        .show(root, |ui| left_panel(ui, sim, state, selection, actions));
    let guide = state.tutorial.shown();
    let right_panel = egui::Panel::right("gemeinschaften")
        .resizable(true)
        .default_size(290.0)
        // Breit genug für lange Namen neben dem Stand der Beziehung („untersteht“).
        .size_range(220.0..=460.0)
        .show(root, |ui| {
            if state.tutorial.shown() {
                // Der Begleiter der Einführung steht unten in der Tafel und deckt nichts von
                // der Karte ab; die Gemeinschaften darüber rollen, wenn der Platz knapp wird.
                egui::Panel::bottom("einfuehrung")
                    .resizable(false)
                    .show(ui, |ui| crate::tutorial::guide(ui, &mut state.tutorial));
                egui::ScrollArea::vertical()
                    .id_salt("gemeinschaften_rollen")
                    .auto_shrink([false, false])
                    .show(ui, |ui| polities_panel(ui, sim, &mut state.end, actions));
            } else {
                polities_panel(ui, sim, &mut state.end, actions);
            }
        });

    let ctx = root.ctx().clone();
    battle_markers(&ctx, root.available_rect_before_wrap(), markers, actions);
    let shown_planet = shown_planet(sim, selection);
    let mut area = window_area(&ctx, bar.response.rect.bottom());
    if guide {
        // Die Fenster bleiben links der rechten Tafel: Der Begleiter der Einführung soll
        // lesbar bleiben, während der Spieler tut, was er erklärt.
        area.max.x = area.max.x.min(right_panel.response.rect.left());
    }
    economy::chains_window(&ctx, area, sim, &mut state.chains_open, shown_planet);
    economy::flows_window(&ctx, area, sim, &mut state.flows_open, None);
    fleets::fleets_window(&ctx, area, sim, state, selection, actions);
    tech::tech_window(&ctx, area, sim, state, actions);
    siege::siege_window(&ctx, area, sim, &mut state.siege, actions);
    // Diplomatie und Analyse sind hoch; sie enden über der Chronik, damit deren jüngste
    // Einträge lesbar bleiben.
    let map = root.available_rect_before_wrap();
    let above_chronicle = egui::Rect::from_min_max(
        area.min,
        egui::pos2(area.right(), map.bottom().max(area.top() + 240.0)),
    );
    diplomacy::diplomacy_window(&ctx, above_chronicle, sim, &mut state.diplomacy, actions);
    analysis::analysis_window(&ctx, above_chronicle, sim, &mut state.diplomacy);
    finance::exchange_window(&ctx, area, sim, state, actions);
    finance::treasury_window(&ctx, area, sim, state, actions);
    if state.menu_open {
        pause_menu(root.ctx(), state, actions);
    }
    if state.help_open {
        let tutorial = &mut state.tutorial;
        help_window_with(root.ctx(), &mut state.help_open, HelpTopic::Map, |ui| {
            if tutorial.active && !tutorial.open {
                ui.add_space(6.0);
                if ui
                    .button(RichText::new(crate::tutorial::SHOW).color(ACCENT))
                    .on_hover_text(
                        "Zeigt den Begleiter der Einführung wieder in der rechten Tafel.",
                    )
                    .clicked()
                {
                    tutorial.open = true;
                }
            }
        });
    }
}

/// Ein Knopf zur Schlachtansicht, wie er an mehreren Stellen steht. `place` unterscheidet
/// die Stellen für Vorleseprogramme.
pub fn watch_button(ui: &mut egui::Ui, place: &str) -> bool {
    let button = ui
        .small_button(RichText::new(WATCH).color(Color32::from_rgb(235, 110, 95)))
        .on_hover_text(
            "Zeigt das laufende Gefecht in der Schlachtansicht. Es läuft mit der Zeit der \
             Partie weiter; „Verlassen“ führt jederzeit zurück zur Karte.",
        );
    if !place.is_empty() {
        button.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{WATCH}: {place}"))
        });
    }
    button.clicked()
}

/// An der Marke jedes sichtbaren Gefechts auf der Karte steht der Knopf zur
/// Schlachtansicht, soweit die Marke im freien Teil der Karte liegt. Die Knöpfe liegen
/// in der Ebene der Karte, unter allen Fenstern.
fn battle_markers(
    ctx: &egui::Context,
    free: egui::Rect,
    markers: &[BattleMarker],
    actions: &mut Vec<UiAction>,
) {
    for marker in markers {
        let pos = egui::pos2(marker.at.x + 14.0, marker.at.y + 12.0);
        if !free.shrink(8.0).contains(pos) {
            continue;
        }
        egui::Area::new(egui::Id::new(("gefechtsmarke", marker.id.0)))
            .order(egui::Order::Background)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                if watch_button(ui, &marker.system) {
                    actions.push(UiAction::WatchBattle(marker.id));
                }
            });
    }
}

/// An der Marke jeder sichtbaren Belagerung steht ein Knopf in der Farbe ihrer Phase: Er
/// nennt Nummer und Name der Phase (und ob sie ruht), erklärt im Schwebetext die Marke und
/// öffnet das Fenster „Belagerung“. Die Knöpfe liegen in der Ebene der Karte, unter allen
/// Fenstern, über dem Knopf eines Gefechts im selben System.
pub fn siege_markers(
    ctx: &egui::Context,
    free: egui::Rect,
    markers: &[SiegeMarker],
    actions: &mut Vec<UiAction>,
) {
    for marker in markers {
        let pos = egui::pos2(
            marker.at.x + 16.0,
            marker.at.y - 34.0 - 22.0 * marker.row as f32,
        );
        if !free.shrink(8.0).contains(pos) {
            continue;
        }
        egui::Area::new(egui::Id::new(("belagerungsmarke", marker.planet.0)))
            .order(egui::Order::Background)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let button = ui
                    .small_button(RichText::new(marker.label()).color(color32(marker.color())))
                    .on_hover_text(marker.tooltip());
                button.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        true,
                        format!("{}: {}", siege::TITLE, marker.planet_name),
                    )
                });
                if button.clicked() {
                    actions.push(UiAction::ShowSiege(marker.planet));
                }
            });
    }
}

/// Was von der Oberfläche der Partie bleibt, solange die Schlachtansicht gezeigt wird.
pub fn battle_menu(root: &mut egui::Ui, state: &mut UiState, actions: &mut Vec<UiAction>) {
    if state.menu_open {
        pause_menu(root.ctx(), state, actions);
    }
}

/// Was der Spieler an der Zeitsteuerung geklickt hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeClick {
    Toggle,
    Level(usize),
}

/// Wie viele Planeten noch frei sind, in der Kopfleiste: „12/90 frei“.
pub fn free_label(free: usize, total: usize) -> String {
    format!("{free}/{total} frei")
}

/// Knopf der Kopfleiste für das Fenster „Warenflüsse“, kurz gehalten.
pub const FLOWS: &str = "Flüsse";

/// Beschriftung des Pausenknopfs, solange die Zeit läuft und solange sie steht.
pub const RUNNING_LABEL: &str = "⏸ Pause";
pub const PAUSED_LABEL: &str = "▶ PAUSIERT";

/// Pause und Geschwindigkeitsstufen, wie sie in der Kopfleiste der Partie und in der
/// Orbitansicht stehen.
pub fn time_controls(ui: &mut egui::Ui, speed: &SimSpeed) -> Option<TimeClick> {
    let mut clicked = None;
    // Der Knopf sagt selbst, dass die Zeit steht, und ist in beiden Zuständen gleich
    // breit: So bricht die Leiste beim Anhalten nicht um, und nichts darunter springt.
    let text = if speed.paused {
        RichText::new(PAUSED_LABEL).color(ACCENT).strong()
    } else {
        RichText::new(RUNNING_LABEL)
    };
    let font = egui::TextStyle::Button.resolve(ui.style());
    let widest = [PAUSED_LABEL, RUNNING_LABEL]
        .into_iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let size = egui::vec2(widest + 2.0 * ui.spacing().button_padding.x, 0.0);
    if ui
        .add(egui::Button::selectable(speed.paused, text).min_size(size))
        .on_hover_text(if speed.paused {
            "Die Zeit steht. Leertaste oder ein Klick lässt sie weiterlaufen."
        } else {
            "Leertaste"
        })
        .clicked()
    {
        clicked = Some(TimeClick::Toggle);
    }
    for (level, label) in SPEED_LABELS.iter().enumerate() {
        let active = !speed.paused && speed.level == level;
        if ui
            .selectable_label(active, *label)
            .on_hover_text(format!("Taste {}", level + 1))
            .clicked()
        {
            clicked = Some(TimeClick::Level(level));
        }
    }
    clicked
}

fn top_bar(
    ui: &mut egui::Ui,
    sim: &SimRefs,
    state: &mut UiState,
    speed: &SimSpeed,
    actions: &mut Vec<UiAction>,
) {
    let fate = state.player_fate;
    let left = |ui: &mut egui::Ui| {
        ui.add_space(4.0);
        match sim.config.player {
            Some(player) => {
                let polity = sim.polities.get(player);
                ui.label(
                    RichText::new(&polity.name)
                        .strong()
                        .color(color32(polity.color)),
                );
                ui.separator();
                // Kurz gehalten, damit die Leiste bei 1600 Pixeln in einer Zeile bleibt.
                ui.label(format!(
                    "{} Planeten · {} · Kasse {}",
                    sim.galaxy.planets_of(player).count(),
                    population(sim.galaxy.population_of(player)),
                    decimal(to_credits(sim.economy.treasury(player)), 0)
                ))
                .on_hover_text("Planeten, Bevölkerung und Staatskasse (Credits)");
                if sim.diplomacy.is_at_war(player) {
                    ui.label(
                        RichText::new("IM KRIEG")
                            .color(Color32::from_rgb(235, 110, 95))
                            .strong(),
                    );
                }
            }
            None => {
                ui.label(RichText::new("Beobachter").strong());
                // Wer seine Gemeinschaft verloren hat, liest hier, warum er nur zusieht.
                if let Some(label) = endings::fate_label(fate) {
                    ui.label(RichText::new(label).color(Color32::from_rgb(235, 110, 95)))
                        .on_hover_text(endings::OUT_REASON);
                }
            }
        }
        ui.separator();
        ui.label(
            RichText::new(sim.clock.date().to_string())
                .monospace()
                .strong(),
        );
        if let Some(outcome) = &sim.endgame.outcome {
            // Nach dem Ende läuft keine Zeit mehr: Statt der Zeitsteuerung steht das Ende da.
            ui.label(
                RichText::new(format!("ENDE · {}", outcome.ending.label()))
                    .color(endgame::ending_color(outcome.ending))
                    .strong(),
            )
            .on_hover_text(
                "Die Partie ist entschieden, die Galaxie steht still. Die Leiste „Endspiel“ \
                 rechts zeigt das Endbild wieder.",
            );
        } else {
            match time_controls(ui, speed) {
                Some(TimeClick::Toggle) => actions.push(UiAction::TogglePause),
                Some(TimeClick::Level(level)) => actions.push(UiAction::SetSpeed(level)),
                None => {}
            }
        }
    };
    let right = |ui: &mut egui::Ui| {
        // Etwas enger als sonst: So bleibt die Leiste bei 1600 Pixeln Breite in einer Zeile.
        ui.spacing_mut().item_spacing.x = 6.0;
        if ui.button("Menü").on_hover_text("Esc").clicked() {
            state.menu_open = !state.menu_open;
        }
        if ui.button("Hilfe").on_hover_text("F1").clicked() {
            state.help_open = !state.help_open;
        }
        ui.separator();
        ui.toggle_value(&mut state.diplomacy.open, diplomacy_label(sim))
            .on_hover_text(
                "F2 · Beziehungen, Verträge, Krieg und Frieden. Die Zahl nennt offene \
                 Vorschläge an uns.",
            );
        ui.toggle_value(&mut state.diplomacy.analysis_open, analysis::TITLE)
            .on_hover_text("F3 · Was wir über die Haltung der anderen zu wissen glauben.");
        ui.toggle_value(&mut state.fleets_open, fleets::TITLE);
        ui.toggle_value(
            &mut state.siege.open,
            siege::toggle_label(siege::concerning(sim)),
        )
        .on_hover_text(
            "Belagerungen, Truppen und Landungen. Die Zahl nennt die Belagerungen, an denen \
             die eigene Gemeinschaft beteiligt ist.",
        );
        ui.toggle_value(&mut state.tech_open, tech::TITLE);
        ui.toggle_value(&mut state.treasury_open, "Staat");
        ui.toggle_value(&mut state.exchange_open, "Börse");
        ui.toggle_value(&mut state.chains_open, "Ketten");
        ui.toggle_value(&mut state.flows_open, FLOWS)
            .on_hover_text("Warenflüsse zwischen den Systemen");
        ui.separator();
        let free = sim
            .galaxy
            .planets
            .iter()
            .filter(|planet| planet.owner.is_none())
            .count();
        // Kurz gehalten: Die Leiste soll bei 1600 Pixeln Breite auch im Krieg, mit langem
        // Namen und großen Zahlen in einer Zeile bleiben.
        let total = sim.galaxy.planets.len();
        ui.label(RichText::new(free_label(free, total)).color(if free == 0 {
            ACCENT
        } else {
            MUTED
        }))
        .on_hover_text(format!(
            "{free} von {total} Planeten sind noch frei (unbesiedelt)."
        ));
    };
    split_bar(ui, left, right);
}

/// Das laufende Gefecht, von dem ein Eintrag der Chronik berichtet, wenn der Spieler es
/// ansehen darf.
fn battle_of_entry(sim: &SimRefs, entry: &sim::chronicle::ChronicleEntry) -> Option<BattleId> {
    if entry.kind != ChronicleKind::War {
        return None;
    }
    let battle = sim.battles.in_system(entry.system?)?;
    // Einträge aus der Zeit vor dem Gefecht gelten einem früheren.
    let began = sim.clock.tick.saturating_sub(battle.tick);
    (entry.tick >= began && can_watch(sim.galaxy, sim.fleets, sim.config.player, battle))
        .then_some(battle.id)
}

fn chronicle(ui: &mut egui::Ui, sim: &SimRefs, sieges: &[SiegeCard], actions: &mut Vec<UiAction>) {
    ui.label(RichText::new("Chronik").strong());
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for entry in &sim.chronicle.entries {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(date_of_tick(entry.tick).to_string())
                            .monospace()
                            .color(MUTED),
                    );
                    let color = match entry.polity {
                        Some(polity) => color32(sim.polities.get(polity).color),
                        None => chronicle_color(entry.kind),
                    };
                    ui.label(RichText::new(&entry.text).color(color));
                    if let Some(battle) = battle_of_entry(sim, entry)
                        && watch_button(ui, "Chronik")
                    {
                        actions.push(UiAction::WatchBattle(battle));
                    }
                    if let Some(planet) = siege::siege_of_entry(sim, sieges, entry)
                        && ui
                            .small_button(RichText::new(siege::SHOW_SIEGE).color(ACCENT))
                            .on_hover_text("Öffnet das Fenster „Belagerung“ bei dieser Welt.")
                            .clicked()
                    {
                        actions.push(UiAction::ShowSiege(planet));
                    }
                });
            }
        });
}

fn chronicle_color(kind: ChronicleKind) -> Color32 {
    match kind {
        ChronicleKind::War => Color32::from_rgb(230, 90, 80),
        ChronicleKind::End => ACCENT,
        _ => Color32::from_rgb(200, 205, 215),
    }
}

/// Die Welt, deren Einzelheiten gezeigt werden: die gewählte, sonst die erste des Systems.
fn shown_planet(sim: &SimRefs, selection: &Selection) -> Option<PlanetId> {
    let system = sim.galaxy.system(selection.system?);
    selection
        .planet
        .filter(|id| system.planets.contains(id))
        .or(system.planets.first().copied())
}

fn left_panel(
    ui: &mut egui::Ui,
    sim: &SimRefs,
    state: &mut UiState,
    selection: &Selection,
    actions: &mut Vec<UiAction>,
) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.selectable_value(&mut state.tab, LeftTab::Overview, "Übersicht");
        ui.selectable_value(&mut state.tab, LeftTab::Market, "Markt");
        ui.selectable_value(&mut state.tab, LeftTab::Production, "Produktion");
        ui.selectable_value(&mut state.tab, LeftTab::Ownership, "Besitz");
    });
    ui.separator();
    match (state.tab, selection.system) {
        (LeftTab::Market, Some(system)) => {
            ui.heading(&sim.galaxy.system(system).name);
            economy::market_tab(ui, sim, state, system);
        }
        (LeftTab::Production, Some(system)) => {
            planet_picker(ui, sim, system, selection, actions);
            if let Some(planet) = shown_planet(sim, selection) {
                economy::production_tab(ui, sim, planet);
            }
        }
        (LeftTab::Ownership, Some(system)) => {
            planet_picker(ui, sim, system, selection, actions);
            if let Some(planet) = shown_planet(sim, selection) {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        finance::ownership_tab(ui, sim, planet, actions);
                    });
            }
        }
        _ => selection_panel(ui, sim, state, selection, actions),
    }
}

/// Kurze Planetenleiste für die Reiter, die sich auf eine Welt beziehen.
fn planet_picker(
    ui: &mut egui::Ui,
    sim: &SimRefs,
    system: SystemId,
    selection: &Selection,
    actions: &mut Vec<UiAction>,
) {
    let shown = shown_planet(sim, selection);
    ui.horizontal_wrapped(|ui| {
        for planet_id in &sim.galaxy.system(system).planets {
            let planet = sim.galaxy.planet(*planet_id);
            if ui
                .selectable_label(shown == Some(*planet_id), &planet.name)
                .clicked()
            {
                actions.push(UiAction::Select(Selection {
                    system: Some(system),
                    planet: Some(*planet_id),
                }));
            }
        }
    });
}

fn selection_panel(
    ui: &mut egui::Ui,
    sim: &SimRefs,
    state: &mut UiState,
    selection: &Selection,
    actions: &mut Vec<UiAction>,
) {
    let Some(system_id) = selection.system else {
        ui.add_space(6.0);
        ui.label(RichText::new("Kein System gewählt").strong());
        ui.label("Linksklick auf ein System der Karte wählt es aus.");
        return;
    };
    let galaxy = sim.galaxy;
    let system = galaxy.system(system_id);
    let star = &sim.data.galaxy.stars[system.star as usize];
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.heading(&system.name);
        if ui.small_button("zentrieren").clicked() {
            actions.push(UiAction::Focus(system_id));
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&star.name).color(color32(star.color)));
        ui.label(format!("· Netzlage {}", percent(system.centrality)))
            .on_hover_text("Anteil der kürzesten Wege durch die Galaxie, die hier durchlaufen.");
        if system.chokepoint {
            ui.label(RichText::new("· Engpass").color(ACCENT).strong())
                .on_hover_text(
                    "Brückenkopf zwischen zwei Clustern. Wer ihn hält, kontrolliert den Durchgang.",
                );
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Routen:").color(MUTED));
        for neighbor in galaxy.neighbors(system_id) {
            let other = galaxy.system(neighbor.system);
            let lane = galaxy.lane(neighbor.lane);
            let mut text = RichText::new(&other.name);
            if lane.bridge {
                text = text.color(ACCENT);
            }
            if ui
                .link(text)
                .on_hover_text(format!("Länge {}", decimal(lane.length as f64, 0)))
                .clicked()
            {
                actions.push(UiAction::Select(Selection {
                    system: Some(neighbor.system),
                    planet: None,
                }));
                actions.push(UiAction::Focus(neighbor.system));
            }
        }
    });
    ui.separator();

    egui::Grid::new("planeten")
        .striped(true)
        .num_columns(6)
        .show(ui, |ui| {
            for title in ["Planet", "Typ", "Besitzer", "Bevölkerung", "Bewohnb.", "g"] {
                ui.label(RichText::new(title).color(MUTED).small());
            }
            ui.end_row();
            for planet_id in &system.planets {
                let planet = galaxy.planet(*planet_id);
                let kind = &sim.data.planet_kinds[planet.kind as usize];
                if ui
                    .selectable_label(selection.planet == Some(*planet_id), &planet.name)
                    .clicked()
                {
                    actions.push(UiAction::Select(Selection {
                        system: Some(system_id),
                        planet: Some(*planet_id),
                    }));
                }
                ui.label(RichText::new(&kind.name).color(color32(kind.color)));
                match planet.owner {
                    Some(owner) => {
                        let polity = sim.polities.get(owner);
                        ui.label(RichText::new(&polity.short).color(color32(polity.color)));
                    }
                    None => {
                        ui.label(RichText::new("frei").color(MUTED));
                    }
                }
                if planet.owner.is_some() {
                    ui.label(population(planet.population));
                } else {
                    ui.label(RichText::new("–").color(MUTED));
                }
                ui.label(percent(planet.habitability));
                ui.label(decimal(planet.gravity as f64, 2));
                ui.end_row();
            }
        });

    let planet_id = selection
        .planet
        .filter(|id| system.planets.contains(id))
        .or_else(|| {
            // Ohne ausdrückliche Wahl zeigt die Tafel die erste Welt des Systems.
            system.planets.first().copied()
        });
    if let Some(planet_id) = planet_id {
        ui.separator();
        // Mit der Tafel der Verteidigung wird die Welt länger als die Tafel hoch ist.
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                planet_details(ui, sim, planet_id, actions);
                if sim.config.player.is_some()
                    && sim.galaxy.planet(planet_id).owner == sim.config.player
                {
                    ui.add_space(6.0);
                    egui::CollapsingHeader::new(
                        RichText::new(siege::defense::HEADING).color(ACCENT),
                    )
                    .default_open(true)
                    .show(ui, |ui| {
                        siege::defense::defense_editor(
                            ui,
                            sim,
                            planet_id,
                            &mut state.siege,
                            actions,
                        );
                    });
                }
            });
    }
}

fn planet_details(
    ui: &mut egui::Ui,
    sim: &SimRefs,
    planet_id: PlanetId,
    actions: &mut Vec<UiAction>,
) {
    let planet = sim.galaxy.planet(planet_id);
    let kind = &sim.data.planet_kinds[planet.kind as usize];
    ui.label(RichText::new(format!("{} · {}", planet.name, kind.name)).strong());
    egui::Grid::new("planet_details")
        .num_columns(2)
        .show(ui, |ui| {
            let mut row = |label: &str, value: String| {
                ui.label(RichText::new(label).color(MUTED));
                ui.label(value);
                ui.end_row();
            };
            row(
                "Schwerkraft",
                format!("{} g", decimal(planet.gravity as f64, 2)),
            );
            row("Atmosphäre", planet.atmosphere.label().to_string());
            row(
                "Klima",
                format!(
                    "{} °C im Mittel, {} Wasser",
                    planet.temperature.round() as i32,
                    percent(planet.water)
                ),
            );
            row("Bewohnbarkeit", percent(planet.habitability));
            row("Tragfähigkeit", population(planet.capacity));
            if planet.owner.is_some() {
                row(
                    "Bevölkerung",
                    format!(
                        "{} ({} ausgelastet)",
                        population(planet.population),
                        percent((planet.population / planet.capacity) as f32)
                    ),
                );
            }
        });
    ui.add_space(4.0);
    ui.label(RichText::new("Vorkommen").color(MUTED));
    if planet.deposits.is_empty() {
        ui.label("keine");
    }
    egui::Grid::new("vorkommen").num_columns(3).show(ui, |ui| {
        for deposit in &planet.deposits {
            ui.label(&sim.data.good(deposit.good).name);
            ui.add(
                egui::ProgressBar::new((deposit.richness / 2.4).clamp(0.04, 1.0))
                    .desired_width(90.0)
                    .desired_height(8.0)
                    .fill(ACCENT),
            );
            ui.label(RichText::new(decimal(deposit.richness as f64, 2)).color(MUTED));
            ui.end_row();
        }
    });

    if planet.owner.is_none()
        && let Some(player) = sim.config.player
    {
        ui.add_space(8.0);
        let verdict = can_claim(
            sim.galaxy,
            sim.polities,
            &sim.data.balance.colonization,
            sim.economy.treasury(player),
            player,
            planet_id,
            sim.clock.day(),
        );
        let button = egui::Button::new(RichText::new("Kolonie gründen").strong());
        if ui.add_enabled(verdict.is_ok(), button).clicked() {
            actions.push(UiAction::Command(SimCommand::ClaimPlanet {
                planet: planet_id,
            }));
        }
        match verdict {
            Ok(()) => {
                ui.small(format!(
                    "{} Siedler ziehen von der Hauptwelt um. Die Gründung kostet {} Credits.",
                    population(sim.data.balance.colonization.settlers),
                    decimal(sim.data.balance.colonization.cost, 0)
                ));
            }
            Err(reason) => {
                ui.label(RichText::new(format!("Nicht möglich: {reason}.")).color(MUTED));
            }
        }
    }
}

/// Was in der Liste der Gemeinschaften bei einer steht, die nicht mehr besteht.
pub const ENDED: &str = "beendet";
pub const ENDED_HINT: &str = "Diese Gemeinschaft besteht nicht mehr: Ihre letzte Welt ist \
     gefallen, oder sie ist in einer anderen aufgegangen.";

fn polities_panel(
    ui: &mut egui::Ui,
    sim: &SimRefs,
    end: &mut endgame::EndUi,
    actions: &mut Vec<UiAction>,
) {
    ui.add_space(4.0);
    // Ganz oben, immer sichtbar: wie nah die Galaxie einem Ende ist.
    endgame::bar(ui, sim, end);
    ui.separator();
    ui.label(RichText::new("Gemeinschaften").strong());
    let total: f64 = sim
        .galaxy
        .planets
        .iter()
        .map(|planet| planet.population)
        .sum();
    let mut truces: Vec<(PolityId, u64)> = Vec::new();
    egui::Grid::new("gemeinschaften")
        .striped(true)
        .num_columns(6)
        .show(ui, |ui| {
            for title in ["", "Planeten", "Bevölkerung", "Anteil", "Schiffe", ""] {
                ui.label(RichText::new(title).color(MUTED).small());
            }
            ui.end_row();
            for polity in &sim.polities.list {
                let mut name = RichText::new(&polity.name).color(color32(polity.color));
                if sim.config.player == Some(polity.id) {
                    name = name.strong();
                }
                if !polity.alive {
                    name = name.strikethrough();
                }
                let hover = if polity.alive {
                    polity.motto.clone()
                } else {
                    format!("{}\n\n{ENDED_HINT}", polity.motto)
                };
                if ui.link(name).on_hover_text(hover).clicked()
                    && let Some(capital) = polity.capital
                {
                    let system = sim.galaxy.planet(capital).system;
                    actions.push(UiAction::Select(Selection {
                        system: Some(system),
                        planet: Some(capital),
                    }));
                    actions.push(UiAction::Focus(system));
                }
                // Eine beendete Gemeinschaft hält nichts mehr: glatt null, kein „−0“.
                let people = sim.galaxy.population_of(polity.id) + 0.0;
                ui.label(sim.galaxy.planets_of(polity.id).count().to_string());
                ui.label(population(people));
                ui.label(percent((people / total.max(1.0)) as f32));
                // Die Gemeinschaften rüsten selbst: Die Zahl zeigt, wer wie stark ist. Genau
                // kennt sie nur jede Gemeinschaft selbst; von den anderen steht die Spanne,
                // die auch das Fenster „Analyse“ nennt.
                let (fleets, ships) = sim
                    .fleets
                    .of(polity.id)
                    .fold((0, 0), |(fleets, ships), fleet| {
                        (fleets + 1, ships + fleet.ships.len())
                    });
                let band = diplomacy::fleet_band(sim, sim.config.player, polity.id);
                let shown = diplomacy::band_text(ships as f64, band);
                let hover = if band == (1.0, 1.0) {
                    format!(
                        "{ships} Schiffe in {fleets} {}",
                        if fleets == 1 { "Flotte" } else { "Flotten" }
                    )
                } else {
                    format!(
                        "Geschätzt: {shown} Schiffe. Genau kennt die Zahl nur {} selbst; die \
                         Spanne wird enger mit mehr Einblick (Fenster „Analyse“).",
                        polity.name
                    )
                };
                ui.label(shown).on_hover_text(hover);
                match sim.config.player {
                    Some(player) if player != polity.id && polity.alive => {
                        let status = diplomacy::status(sim, player, polity.id);
                        if let Some(until) =
                            sim.diplomacy
                                .truce_until(player, polity.id, sim.clock.day())
                        {
                            truces.push((polity.id, until - sim.clock.day()));
                        }
                        let button = ui
                            // Klein gesetzt: Die Spalte ist schmal, und die Tafel soll bei
                            // ihrer Grundbreite alles zeigen.
                            .small_button(
                                RichText::new(&status.label).size(11.0).color(status.color),
                            )
                            .on_hover_text(format!(
                                "{}\nEin Klick öffnet das Fenster „Diplomatie“.",
                                status.hover
                            ));
                        let name = format!("{}: {}", diplomacy::TITLE, polity.name);
                        button.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name)
                        });
                        if button.clicked() {
                            actions.push(UiAction::ShowDiplomacy(polity.id));
                        }
                    }
                    _ if !polity.alive => {
                        ui.label(RichText::new(ENDED).color(MUTED).small())
                            .on_hover_text(ENDED_HINT);
                    }
                    _ => {
                        ui.label("");
                    }
                }
                ui.end_row();
            }
        });
    for (a, b) in &sim.diplomacy.wars {
        ui.label(detail(war_line(sim, *a, *b)).color(MUTED));
    }
    for (polity, days) in truces {
        ui.label(detail(truce_line(&sim.polities.get(polity).name, days)).color(MUTED));
    }
}

/// Beschriftung des Knopfs „Diplomatie“ in der Kopfleiste, mit der Zahl offener
/// Vorschläge an die eigene Gemeinschaft.
pub fn diplomacy_label(sim: &SimRefs) -> String {
    let waiting = sim.config.player.map_or(0, |player| {
        sim.diplomacy
            .proposals
            .iter()
            .filter(|proposal| proposal.to == player)
            .count()
    });
    if waiting == 0 {
        diplomacy::TITLE.to_string()
    } else {
        format!("{} ({waiting})", diplomacy::TITLE)
    }
}

/// Eine Zeile je Krieg: Wer mit wem im Krieg liegt, sieht auch, wer nicht beteiligt ist.
pub fn war_line(sim: &SimRefs, a: PolityId, b: PolityId) -> String {
    format!(
        "Krieg: {} gegen {}",
        sim.polities.get(a).name,
        sim.polities.get(b).name
    )
}

/// Warum der Knopf „Krieg“ gesperrt ist: Nach einem Friedensschluss gilt eine Waffenruhe.
pub fn truce_text(days: u64) -> String {
    format!(
        "Waffenruhe: Nach dem Friedensschluss lässt sich noch {days} Tage kein Krieg \
         erklären."
    )
}

/// Eine Zeile je Waffenruhe des Spielers unter der Liste: mit wem und wie lange noch.
pub fn truce_line(name: &str, days: u64) -> String {
    format!("Waffenruhe mit {name}: noch {days} Tage")
}

/// Knöpfe im Menü der Partie.
pub const TO_MENU: &str = "Zum Hauptmenü";
pub const QUIT_GAME: &str = "Spiel beenden";

fn pause_menu(ctx: &egui::Context, state: &mut UiState, actions: &mut Vec<UiAction>) {
    let dir = SaveDir(state.saves.dir.clone());
    egui::Window::new("Menü")
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_width(260.0);
            ui.vertical_centered_justified(|ui| {
                if ui.button("Weiter").clicked() {
                    state.menu_open = false;
                }
                if ui
                    .button(SAVE_MENU)
                    .on_hover_text("Unter einem eigenen Namen speichern (F6).")
                    .clicked()
                {
                    state.menu_open = false;
                    state.saves.open_save();
                }
                if ui
                    .add_enabled(
                        !state.saves.entries().is_empty(),
                        egui::Button::new(LOAD_MENU),
                    )
                    .on_hover_text("Einen Spielstand aus der Liste laden (F8).")
                    .on_disabled_hover_text("Noch kein Spielstand vorhanden.")
                    .clicked()
                {
                    state.menu_open = false;
                    state.saves.open_load();
                }
                if ui.button(QUICKSAVE).clicked() {
                    actions.push(UiAction::Session(SessionRequest::Save(dir.quick())));
                }
                if ui
                    .add_enabled(state.saves.has_quicksave(), egui::Button::new(QUICKLOAD))
                    .on_disabled_hover_text("Noch kein Schnellspeicher (F5).")
                    .clicked()
                {
                    actions.push(UiAction::Session(SessionRequest::Load(dir.quick())));
                }
                // Beide fragen vorher, wenn seit dem letzten Speichern Tage vergangen sind.
                if ui.button(TO_MENU).clicked() {
                    state.menu_open = false;
                    state.saves.leave(false, actions);
                }
                if ui.button(QUIT_GAME).clicked() {
                    state.menu_open = false;
                    state.saves.leave(true, actions);
                }
            });
        });
}

/// Hinweis am Knopf „Einführung“. Die Zahl der Schritte folgt aus der Einführung selbst,
/// damit Text und Ablauf nicht auseinanderlaufen.
pub fn tutorial_hint() -> String {
    const WORDS: [&str; 21] = [
        "null",
        "einem",
        "zwei",
        "drei",
        "vier",
        "fünf",
        "sechs",
        "sieben",
        "acht",
        "neun",
        "zehn",
        "elf",
        "zwölf",
        "dreizehn",
        "vierzehn",
        "fünfzehn",
        "sechzehn",
        "siebzehn",
        "achtzehn",
        "neunzehn",
        "zwanzig",
    ];
    let count = crate::tutorial::STEPS.len();
    let word = WORDS
        .get(count)
        .map_or_else(|| count.to_string(), |w| (*w).to_string());
    format!(
        "Eine echte Partie mit ruhigem Start. Ein Begleiter führt in {word} kurzen Schritten \
         durch Karte, Markt, Forschung, Flotten, Diplomatie und Endspiel."
    )
}

/// Tasten der Galaxiekarte.
pub const MAP_KEYS: [(&str, &str); 12] = [
    ("Linksklick", "System wählen"),
    ("Rechte/mittlere Maustaste ziehen", "Karte verschieben"),
    ("W A S D / Pfeile", "Karte verschieben"),
    ("Mausrad", "Zoomen"),
    ("Leertaste", "Pause"),
    ("1 – 6", "Geschwindigkeit ½× bis 25×"),
    ("+ / −", "schneller / langsamer"),
    ("F2", "Diplomatie"),
    ("F3", "Analyse"),
    ("F5 / F9", "Schnellspeichern / Schnellladen"),
    ("F6 / F8", "Fenster „Speichern“ / „Laden“"),
    ("Esc", "Menü"),
];

/// Tasten der Schlachtansicht.
pub const BATTLE_KEYS: [(&str, &str); 16] = [
    ("W A S D", "Kamera vor, zurück, seitwärts"),
    ("E / Q", "Kamera steigen / sinken"),
    ("Rechte Maustaste halten", "Umsehen"),
    (
        "M",
        "Umsehen ein- und ausschalten, ohne die Maustaste zu halten",
    ),
    ("Umschalt links", "schneller fliegen"),
    ("Mausrad", "Fluggeschwindigkeit ändern"),
    (
        "Ziffernblock 7 / 1 / 3",
        "Blick von oben / von vorn / von der Seite (mit Strg: Gegenseite)",
    ),
    ("U", "Übersicht: alle Schiffe auf dem Feld im Blick"),
    ("G", "Zum Schwerpunkt des Gefechts"),
    ("Linksklick", "Schiff wählen (ins Leere: Auswahl aufheben)"),
    (
        "F",
        "Gewähltes Schiff heranholen (ohne Auswahl: Gefechtsschwerpunkt)",
    ),
    ("V", "Gewähltes Schiff verfolgen"),
    (
        "T",
        "Taktische Einblendung: Flottenanker, Reichweiten, Ziellinie",
    ),
    ("N", "Namen an nahen Schiffen"),
    (
        "Leertaste, 1 – 6, + / −",
        "Pause und Geschwindigkeit wie in der Partie",
    ),
    ("Esc", "Gefechtsübung verlassen (in der Partie: Menü)"),
];

/// Tasten der Orbitansicht.
pub const ORBIT_KEYS: [(&str, &str); 10] = [
    ("W A S D", "Kamera vor, zurück, seitwärts"),
    ("E / Q", "Kamera steigen / sinken"),
    ("Rechte Maustaste halten", "Umsehen"),
    (
        "M",
        "Umsehen ein- und ausschalten, ohne die Maustaste zu halten",
    ),
    ("Umschalt links", "schneller fliegen"),
    ("Mausrad", "Fluggeschwindigkeit ändern"),
    ("U", "Übersicht: Welt und Flotte im Blick"),
    (
        "Leertaste, 1 – 6, + / −",
        "Pause und Geschwindigkeit wie in der Partie",
    ),
    ("F5 / F9", "Schnellspeichern / Schnellladen"),
    ("Esc", "Menü"),
];

/// Die fünf Phasen einer Belagerung, wie die Hilfe der Orbitansicht sie erklärt.
pub const SIEGE_PHASES: [(&str, &str); 5] = [
    (
        "1 Anmarsch",
        "Orbitalstationen halten den Orbit und das System offen; die Flotte muss sie erst \
         niederkämpfen.",
    ),
    (
        "2 Einschließung",
        "Der Belagerer hält den Orbit. Die Garnison zehrt von ihren Vorräten.",
    ),
    (
        "3 Beschuss",
        "Feuer aus dem Orbit auf Schild, Geschütze und Bunker, gezielt oder flächig; \
         schnell, aber es kostet Beute und Zusammenhalt.",
    ),
    (
        "4 Bodenkrieg",
        "Gelandete Truppen kämpfen Zone um Zone; die Kappen am Boden zeigen, wer welche \
         Zone hält.",
    ),
    (
        "5 Untergrund",
        "Die Oberfläche ist verloren, Reguläre halten die Bunker. Feuer aus dem Orbit \
         erreicht sie nicht mehr.",
    ),
];

/// Wofür das Hilfefenster gerade gilt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpTopic {
    /// Galaxiekarte der Partie.
    Map,
    /// Schlachtansicht und Gefechtsübung.
    Battle,
    /// Orbitansicht einer Belagerung.
    Orbit,
}

/// Breite des Hilfefensters; die Zeilen brechen darin um.
const HELP_WIDTH: f32 = 560.0;

fn help_line(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(text).wrap());
}

/// Hilfefenster mit der Bedienung der Ansicht, in der es geöffnet wird. Es bleibt im
/// Bild und rollt, wenn der Platz nicht reicht.
pub fn help_window(ctx: &egui::Context, open: &mut bool, topic: HelpTopic) {
    help_window_with(ctx, open, topic, |_| {});
}

/// Hilfefenster mit einem Zusatz am Ende, etwa dem Knopf, der die Einführung wieder zeigt.
pub fn help_window_with(
    ctx: &egui::Context,
    open: &mut bool,
    topic: HelpTopic,
    extra: impl FnOnce(&mut egui::Ui),
) {
    let keys: &[(&str, &str)] = match topic {
        HelpTopic::Map => &MAP_KEYS,
        HelpTopic::Battle => &BATTLE_KEYS,
        HelpTopic::Orbit => &ORBIT_KEYS,
    };
    // Unter der Kopfleiste jeder Ansicht (auf schmalen Fenstern zweizeilig).
    let mut area = ctx.content_rect().shrink(4.0);
    area.min.y += HELP_TOP;
    let room = window_room(area);
    egui::Window::new("Hilfe")
        .open(open)
        .resizable(false)
        .collapsible(false)
        .constrain_to(area)
        .default_pos(area.min + egui::vec2(8.0, 8.0))
        .default_width(HELP_WIDTH.min(area.width() - 24.0))
        // Ohne Vorgabe bliebe die Rollfläche bei der Standardhöhe eines Fensters stehen,
        // auch wenn Platz für alles ist.
        .default_height(room)
        .max_height(room)
        .show(ctx, |ui| {
            ui.set_width(HELP_WIDTH.min(area.width() - 40.0));
            egui::ScrollArea::vertical()
                .id_salt("hilfe_rollen")
                .max_height(room - 8.0)
                .show(ui, |ui| {
                    help_content(ui, keys, topic);
                    extra(ui);
                });
        });
}

/// Abstand des Hilfefensters vom oberen Rand: Platz für die Kopfleiste.
const HELP_TOP: f32 = 44.0;

fn help_content(ui: &mut egui::Ui, keys: &[(&str, &str)], topic: HelpTopic) {
    if topic == HelpTopic::Orbit {
        ui.label(RichText::new("Orbitansicht").color(ACCENT).strong());
    }
    egui::Grid::new("hilfe")
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for (keys, what) in keys {
                ui.label(RichText::new(*keys).strong());
                ui.add(egui::Label::new(*what).wrap());
                ui.end_row();
            }
        });
    ui.add_space(6.0);
    match topic {
        HelpTopic::Battle => {
            help_line(
                ui,
                "Kleine Markierungen stehen für Schiffe, die aus der Ferne kaum zu \
                         sehen sind: Dreieck = Jäger und Korvette, Raute = Fregatte, Pfeil = \
                         Kreuzer, Sechseck = Schlachtschiff, Rechteck = Träger. Hohl = auf dem \
                         Rückzug, grau = treibt, Kreuz = Wrack.",
            );
            help_line(
                ui,
                "Ein Klick auf ein Schiff zeigt Rumpf, Schild, Panzerung und jedes Modul.",
            );
        }
        HelpTopic::Orbit => {
            ui.label(RichText::new("Die fünf Phasen der Belagerung").color(ACCENT));
            egui::Grid::new("hilfe_phasen")
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    for (phase, what) in SIEGE_PHASES {
                        ui.label(RichText::new(phase).strong());
                        ui.add(egui::Label::new(what).wrap());
                        ui.end_row();
                    }
                });
            ui.add_space(6.0);
            help_line(
                ui,
                "Gezeigt wird die Belagerung der Simulation, Tag für Tag mit der Uhr \
                         der Partie. Hält der Belagerer den Orbit nicht, ruht sie: Niemand \
                         zehrt dann an Vorräten oder Garnison.",
            );
            help_line(
                ui,
                "Wer belagert oder belagert wird, gibt seine Befehle im kleinen \
                         Fenster „Befehle“ unten rechts: Feuerstufe, Sturm, Landen, \
                         Belagerung aufheben oder die Befehle der Garnison.",
            );
            help_line(
                ui,
                "„Zur Karte“ verlässt die Ansicht, „Belagerungsfenster“ öffnet auf \
                         der Karte das Fenster „Belagerung“ bei dieser Welt.",
            );
        }
        HelpTopic::Map => {
            help_line(
                ui,
                "Gelbe Routen sind Brücken zwischen Clustern, Rauten markieren Engpässe.",
            );
            help_line(
                ui,
                "Ringe um ein System: gelb = unruhige Welt, orange = autonom, rot \
                         doppelt = blockiert.",
            );
            help_line(
                ui,
                "Dreiecke sind Flotten. Roter Ring = im Gefecht, gelber Bogen = \
                         sammelt sich nach einem Abzug.",
            );
            help_line(
                ui,
                "Ring aus fünf Abschnitten um ein System = Belagerung; so viele \
                         leuchten wie die Phase, grau gestrichelt = sie ruht. Der Knopf am \
                         System öffnet das Fenster „Belagerung“.",
            );
            help_line(
                ui,
                "Reiter „Besitz“ zeigt, warum eine Welt zum Reich hält oder nicht.",
            );
            help_line(
                ui,
                "Gespeichert wird im Menü (Esc) unter eigenem Namen, mit F5 in den \
                         Schnellspeicher und einmal im Spieljahr von selbst.",
            );
        }
    }
}

/// Wo der Hinweis steht: unten in der Mitte dessen, was Leisten und Tafeln frei lassen.
pub fn notice_place(screen: egui::Rect, free: egui::Rect) -> (egui::Pos2, Align2) {
    let free = free.intersect(screen);
    (
        egui::pos2(free.center().x, free.bottom() - 10.0),
        Align2::CENTER_BOTTOM,
    )
}

pub fn notice(root: &mut egui::Ui, notice: &Notice) {
    if notice.seconds_left <= 0.0 || notice.text.is_empty() {
        return;
    }
    // Am unteren Rand der freien Fläche, mittig zwischen den Seitentafeln: Oben läge der
    // Hinweis auf den Titelzeilen und Reitern der Fenster, die dort beginnen.
    let (at, pivot) = notice_place(root.ctx().content_rect(), root.available_rect_before_wrap());
    egui::Area::new("hinweis".into())
        // Über allen Fenstern: Ein Klick in ein Fenster hebt es sonst über den Hinweis, und
        // eine Ablehnung bliebe ungelesen.
        .order(egui::Order::Foreground)
        .pivot(pivot)
        .fixed_pos(at)
        .interactable(false)
        .show(root.ctx(), |ui| {
            let color = if notice.is_error {
                Color32::from_rgb(235, 110, 95)
            } else {
                Color32::WHITE
            };
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width(520.0);
                ui.label(RichText::new(&notice.text).color(color));
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::state::SimState;

    struct Fixture {
        data: GameData,
        state: SimState,
    }

    fn fixture() -> Fixture {
        let data = GameData::load_workspace().unwrap();
        let mut state = SimState::generate(
            &data,
            SimConfig {
                seed: 3,
                player: Some(sim::ids::PolityId(0)),
            },
        );
        state.galaxy.rebuild_index();
        Fixture { data, state }
    }

    impl Fixture {
        fn refs<'a>(&'a self, history: &'a PriceHistory) -> SimRefs<'a> {
            SimRefs {
                data: &self.data,
                galaxy: &self.state.galaxy,
                polities: &self.state.polities,
                clock: &self.state.clock,
                config: &self.state.config,
                chronicle: &self.state.chronicle,
                economy: &self.state.economy,
                finance: &self.state.finance,
                logistics: &self.state.logistics,
                fleets: &self.state.fleets,
                battles: &self.state.battles,
                pending: &[],
                sieges: &self.state.sieges,
                endgame: &self.state.endgame,
                research: &self.state.research,
                diplomacy: &self.state.diplomacy,
                history,
            }
        }
    }

    /// Zeichnet ein Frame ohne Fenster und Grafikkarte.
    fn frame(mut draw: impl FnMut(&mut egui::Ui)) {
        let ctx = egui::Context::default();
        apply_style(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1600.0, 900.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| draw(ui));
        // Ohne Renderer nimmt niemand die Schriftatlas-Textur ab; ausdrücklich verwerfen.
        output.textures_delta.clear();
    }

    #[test]
    fn main_menu_draws_without_a_window() {
        let mut state = UiState::default();
        let mut actions = Vec::new();
        frame(|ui| main_menu(ui, &mut state, &mut actions));
        assert!(
            actions.is_empty(),
            "ohne Eingabe darf nichts ausgelöst werden"
        );
    }

    #[test]
    fn game_screen_draws_for_every_system_and_tab() {
        let fixture = fixture();
        let mut history = PriceHistory::default();
        history.record(0, &fixture.state.economy);
        history.record(5, &fixture.state.economy);
        let refs = fixture.refs(&history);
        let speed = SimSpeed::default();
        for tab in [
            LeftTab::Overview,
            LeftTab::Market,
            LeftTab::Production,
            LeftTab::Ownership,
        ] {
            let mut state = UiState {
                menu_open: true,
                help_open: true,
                flows_open: true,
                chains_open: true,
                fleets_open: true,
                tech_open: true,
                exchange_open: true,
                exchange_all: true,
                treasury_open: true,
                issuer: fixture.state.finance.issuers.keys().next().copied(),
                tab,
                ..Default::default()
            };
            for system in &fixture.state.galaxy.systems {
                for planet in std::iter::once(None).chain(system.planets.iter().copied().map(Some))
                {
                    let selection = Selection {
                        system: Some(system.id),
                        planet,
                    };
                    let mut actions = Vec::new();
                    frame(|ui| {
                        in_game(ui, &refs, &mut state, &speed, &selection, &[], &mut actions)
                    });
                    assert!(
                        actions.is_empty(),
                        "ohne Eingabe darf nichts ausgelöst werden"
                    );
                }
            }
            let mut actions = Vec::new();
            frame(|ui| {
                in_game(
                    ui,
                    &refs,
                    &mut state,
                    &speed,
                    &Selection::default(),
                    &[],
                    &mut actions,
                )
            });
        }
    }

    #[test]
    fn bars_panels_and_windows_of_the_campaign_are_opaque() {
        use crate::ui::testing::Screen;

        let fixture = fixture();
        let history = PriceHistory::default();
        let refs = fixture.refs(&history);
        let speed = SimSpeed::default();
        let selection = Selection {
            system: Some(SystemId(0)),
            planet: None,
        };
        let mut state = UiState {
            menu_open: true,
            help_open: true,
            flows_open: true,
            chains_open: true,
            fleets_open: true,
            tech_open: true,
            exchange_open: true,
            treasury_open: true,
            ..Default::default()
        };
        let mut notice_text = Notice::default();
        notice_text.info("Gespeichert: saves/schnell.ron");
        let mut screen = Screen::new(1600.0, 900.0);
        let mut draw = |ui: &mut egui::Ui| {
            in_game(
                ui,
                &refs,
                &mut state,
                &speed,
                &selection,
                &[],
                &mut Vec::new(),
            );
            notice(ui, &notice_text);
        };
        // Neue Fenster blenden sich über einige Durchläufe ein; gemessen wird danach.
        for _ in 0..8 {
            screen.settle(&mut draw);
        }
        let painted = screen.settle(&mut draw);
        // Kopfleiste, Chronik, beide Seitentafeln, acht Fenster und der Hinweis: Durch
        // keinen dieser Hintergründe scheint die Karte.
        let backgrounds: Vec<_> = painted
            .rects
            .iter()
            .filter(|(rect, _)| rect.width() >= 200.0 && rect.height() >= 20.0)
            .collect();
        assert!(
            backgrounds.len() >= 13,
            "{} Hintergründe",
            backgrounds.len()
        );
        for (rect, color) in backgrounds {
            assert_eq!(color.a(), 255, "Hintergrund {rect:?} ist durchsichtig");
        }
        // Die vier Leisten und Tafeln sind darunter: je ein Hintergrund an jedem Rand.
        let at_edge = |edge: fn(&egui::Rect) -> bool| {
            painted
                .rects
                .iter()
                .any(|(rect, color)| edge(rect) && color.a() == 255)
        };
        assert!(
            at_edge(|rect| rect.top() <= 0.0 && rect.width() >= 1590.0),
            "Kopfleiste"
        );
        assert!(
            at_edge(|rect| rect.bottom() >= 900.0 && rect.width() >= 1590.0),
            "Chronik"
        );
        assert!(
            at_edge(|rect| rect.left() <= 0.0 && rect.height() >= 300.0 && rect.width() < 800.0),
            "linke Tafel"
        );
        assert!(
            at_edge(|rect| rect.right() >= 1600.0
                && rect.height() >= 300.0
                && rect.width() < 800.0),
            "rechte Tafel"
        );
    }

    #[test]
    fn the_top_bar_wraps_instead_of_overlapping_in_narrow_windows() {
        use crate::ui::testing::{Screen, overlap};

        let fixture = fixture();
        let history = PriceHistory::default();
        let refs = fixture.refs(&history);
        let speed = SimSpeed::default();
        let selection = Selection::default();
        for (width, rows) in [(1600.0, 1), (1280.0, 2), (1024.0, 2)] {
            let mut state = UiState::default();
            let mut screen = Screen::new(width, 720.0);
            let painted = screen.settle(|ui| {
                in_game(
                    ui,
                    &refs,
                    &mut state,
                    &speed,
                    &selection,
                    &[],
                    &mut Vec::new(),
                )
            });
            // Was über den Reitern der linken Tafel steht, gehört zur Kopfleiste.
            let below = painted.text("Übersicht").expect("Reiter").top();
            let bar: Vec<(String, egui::Rect)> = painted
                .texts
                .iter()
                .filter(|(_, rect)| rect.bottom() <= below)
                .cloned()
                .collect();
            assert!(bar.len() >= 15, "{} Texte in der Leiste", bar.len());
            assert_eq!(overlap(&bar), None, "Kopfleiste bei {width} Pixeln Breite");
            let bottom = bar
                .iter()
                .map(|(_, rect)| rect.bottom())
                .fold(0.0, f32::max);
            assert_eq!(bottom > 30.0, rows == 2, "Leiste endet bei {bottom}");
        }
        // Die Knöpfe der zweiten Zeile tun weiter ihren Dienst.
        let mut state = UiState::default();
        let mut screen = Screen::new(1024.0, 720.0);
        let painted = screen.settle(|ui| {
            in_game(
                ui,
                &refs,
                &mut state,
                &speed,
                &selection,
                &[],
                &mut Vec::new(),
            )
        });
        let at = painted.text("Flotten").unwrap().center();
        assert!(!state.fleets_open);
        screen.click(at, |ui| {
            in_game(
                ui,
                &refs,
                &mut state,
                &speed,
                &selection,
                &[],
                &mut Vec::new(),
            )
        });
        assert!(state.fleets_open);
    }

    #[test]
    fn the_production_tab_reckons_with_the_technology_of_the_owner() {
        use crate::ui::testing::Screen;
        use sim::economy::{expected_return, unit_economics_at};

        // Die erste Gemeinschaft beherrscht den ganzen Zweig Wirtschaft: Ihre Werke werfen
        // deutlich mehr ab, und damit rechnet der Kern.
        let mut fixture = fixture();
        let me = sim::ids::PolityId(0);
        let top = fixture
            .data
            .techs
            .iter()
            .rposition(|tech| tech.branch == sim::data::TechBranch::Economy)
            .expect("Zweig Wirtschaft") as u16;
        fixture.state.research.grant(&fixture.data, me, top);
        let (economy, logistics) = (&mut fixture.state.economy, &mut fixture.state.logistics);
        fixture.state.research.publish_effects(economy, logistics);
        let factor = fixture.state.economy.yield_factor(me);
        assert!(factor > 1.2, "Ertragsfaktor {factor}");

        let capital = fixture.state.polities.get(me).capital.unwrap();
        let planet = fixture.state.galaxy.planet(capital);
        let local = fixture.state.economy.planet(capital);
        let market = fixture.state.economy.market(planet.system);
        // Die Rendite jedes Rezepts, das sich hier betreiben lässt, einmal mit der Technik
        // der Gemeinschaft und einmal ohne.
        let returns = |tech: f64| -> Vec<(String, String)> {
            fixture
                .data
                .recipes
                .iter()
                .map(|recipe| {
                    let unit =
                        unit_economics_at(&fixture.data, planet, local.wage, market, recipe, tech);
                    (recipe, unit)
                })
                .filter(|(_, unit)| unit.local_yield > 0.0)
                .map(|(recipe, unit)| {
                    let yearly = expected_return(&fixture.data, market, &unit);
                    (recipe.name.clone(), percent(yearly as f32))
                })
                .collect()
        };
        let (with_tech, without) = (returns(factor), returns(1.0));
        assert!(with_tech.len() >= 4 && with_tech != without);

        let history = PriceHistory::default();
        let refs = fixture.refs(&history);
        let speed = SimSpeed::default();
        let selection = Selection {
            system: Some(planet.system),
            planet: Some(capital),
        };
        let mut state = UiState {
            tab: LeftTab::Production,
            ..Default::default()
        };
        let mut screen = Screen::new(1600.0, 900.0);
        let painted = screen.settle(|ui| {
            in_game(
                ui,
                &refs,
                &mut state,
                &speed,
                &selection,
                &[],
                &mut Vec::new(),
            )
        });
        // Unter „Was sich hier lohnt“ steht je Rezept die Rendite rechts neben dem Namen.
        let heading = painted
            .text("Was sich hier lohnt")
            .expect("Abschnitt")
            .bottom();
        let mut checked = 0;
        for ((name, expected), (_, plain)) in with_tech.iter().zip(&without) {
            let Some(row) = painted
                .all(name)
                .into_iter()
                .find(|rect| rect.top() > heading)
            else {
                // Die Liste zeigt nur die acht besten.
                continue;
            };
            let shown = painted
                .texts
                .iter()
                .filter(|(_, rect)| {
                    (rect.center().y - row.center().y).abs() < 4.0 && rect.left() > row.right()
                })
                .min_by(|a, b| a.1.left().total_cmp(&b.1.left()))
                .map(|(text, _)| text.as_str())
                .expect("Rendite neben dem Namen");
            assert_eq!(shown, expected, "{name}: ohne Technik wären es {plain}");
            checked += 1;
        }
        assert!(checked >= 4, "nur {checked} Rezepte geprüft");
    }

    #[test]
    fn pausing_does_not_move_the_top_bar() {
        use crate::ui::testing::Screen;

        // Der Pausenknopf ist in beiden Zuständen gleich breit und sagt selbst, dass die
        // Zeit steht: Daneben steht kein weiteres Wort, das die Leiste verlängerte.
        let width_of = |paused: bool| {
            let speed = SimSpeed { paused, level: 2 };
            let mut screen = Screen::new(1600.0, 200.0);
            let mut width = 0.0;
            let painted = screen.settle(|ui| {
                ui.horizontal(|ui| {
                    time_controls(ui, &speed);
                    width = ui.min_rect().width();
                });
            });
            assert_eq!(painted.text(PAUSED_LABEL).is_some(), paused);
            assert_eq!(painted.text(RUNNING_LABEL).is_some(), !paused);
            width
        };
        assert_eq!(width_of(true), width_of(false));

        // In der Leiste der Partie steht damit jeder Knopf an derselben Stelle, ob die
        // Zeit läuft oder steht, auch im Krieg und mit einem langen Namen.
        let mut fixture = fixture();
        let me = sim::ids::PolityId(0);
        let other = sim::ids::PolityId(1);
        fixture.state.polities.get_mut(me).name = "Karawane von Meridian".to_string();
        fixture.state.diplomacy.wars.insert((me, other));
        let history = PriceHistory::default();
        let refs = fixture.refs(&history);
        assert!(refs.diplomacy.is_at_war(me));
        let selection = Selection::default();
        for width in [1600.0, 1280.0] {
            let place = |paused: bool| {
                let speed = SimSpeed { paused, level: 2 };
                let mut state = UiState::default();
                let mut screen = Screen::new(width, 720.0);
                let painted = screen.settle(|ui| {
                    in_game(
                        ui,
                        &refs,
                        &mut state,
                        &speed,
                        &selection,
                        &[],
                        &mut Vec::new(),
                    )
                });
                assert!(painted.text("IM KRIEG").is_some());
                // Bei 1600 Pixeln bleibt die Leiste auch so in einer Zeile.
                let menu = painted.text("Menü").expect("Menü");
                assert_eq!(menu.top() < 20.0, width == 1600.0, "{menu:?}");
                ["Flotten", "Belagerung", "Menü", "Übersicht"].map(|label| {
                    let rect = painted.text(label).expect(label);
                    (rect.left().round(), rect.top().round())
                })
            };
            assert_eq!(place(true), place(false), "bei {width} Pixeln Breite");
        }
    }

    #[test]
    fn the_notice_stands_at_the_bottom_of_the_free_area() {
        // Unten in der Mitte dessen, was Leisten und Tafeln frei lassen: nicht auf den
        // Titelzeilen der Fenster, die unter der Kopfleiste beginnen.
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 900.0));
        let free = egui::Rect::from_min_max(egui::pos2(430.0, 33.0), egui::pos2(1600.0, 780.0));
        let (at, pivot) = notice_place(screen, free);
        assert_eq!(pivot, Align2::CENTER_BOTTOM);
        assert_eq!(at, egui::pos2(1015.0, 770.0));
        assert!(at.y > 56.0 + 400.0, "weit unter den Titelzeilen");
    }

    #[test]
    fn notice_draws_and_expires() {
        let mut text = Notice::default();
        text.error("Etwas ging schief");
        frame(|ui| notice(ui, &text));
        text.seconds_left = 0.0;
        frame(|ui| notice(ui, &text));
    }
}
