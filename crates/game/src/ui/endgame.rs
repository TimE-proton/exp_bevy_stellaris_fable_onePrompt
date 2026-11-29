//! Das Ende der Partie in der Oberfläche.
//!
//! Die Endspiel-Leiste oben in der Tafel „Gemeinschaften“ zeigt jederzeit, wie nah die
//! Galaxie einem Ende ist: wie viele souveräne Verbünde bleiben, wie die Menschen zum
//! führenden kamen (beigetreten oder genommen) und wie weit die Bevölkerung von ihrem
//! Zusammenbruch entfernt ist. Ihre Zahlen stammen aus derselben Zählung, über die der Kern
//! entscheidet (`sim::endgame::census`).
//!
//! Ist der Ausgang geschrieben, steht die Simulation still, und das Endbild deckt den
//! ganzen Schirm: Metamorphose oder Auslöschung, mit der Überlebenden, dem Jahr, den
//! Menschen, die beitraten oder genommen wurden, und dem, was aus der eigenen Gemeinschaft
//! geworden ist. „Weiter ansehen“ gibt den Blick auf die stillstehende Galaxie frei,
//! „Hauptmenü“ beendet die Partie. Das Endbild erscheint je geladener Partie genau einmal
//! von selbst; die Leiste öffnet es wieder.

use super::format::{percent, population};
use super::panels::{ACCENT, MUTED, SimRefs, UiAction, color32, detail};
use crate::session::SessionRequest;
use bevy_egui::egui::{self, Align, Color32, Layout, RichText};
use sim::clock::Date;
use sim::endgame::{self, BlocCensus, Ending, Outcome, PlayerFate};
use sim::ids::PolityId;

/// Überschrift der Leiste; Tests und README nennen sie.
pub const BAR_TITLE: &str = "Endspiel";
/// Knöpfe des Endbilds und der Leiste.
pub const LOOK_ON: &str = "Weiter ansehen";
pub const TO_MENU: &str = "Hauptmenü";
pub const SHOW_END: &str = "Endbild zeigen";
/// Was der Spieler liest, wenn er nach dem Ende noch einen Befehl gibt.
pub const ENDED_COMMANDS: &str = "Die Partie ist entschieden: Befehle gelten nicht mehr.";
/// Erklärung beider Enden, als Schwebetext der Leiste.
pub const ENDINGS_HINT: &str = "Jede Partie endet genau einmal, auf eine von zwei Arten.\n\n\
     Metamorphose: Es bleibt ein einziger souveräner Verbund, und in ihm sind mehr Menschen \
     beigetreten (Übertritt, Vereinigung, gewollter Schutz), als genommen wurden. Die Galaxie \
     ist durch Zustimmung eins geworden.\n\n\
     Auslöschung: Es bleibt ein einziger souveräner Verbund, aber in ihm wurden mehr Menschen \
     genommen (erobert, unterworfen), als beitraten; ein Gleichstand zählt ebenso. Auslöschung \
     ist es auch, wenn kein Verbund mehr souverän ist oder die Bevölkerung der Galaxie \
     zusammenbricht.\n\n\
     Souverän ist ein freier Verbund (eine Gemeinschaft mit allen, die ihr unterstehen), der \
     einen Mindestanteil der Bevölkerung aller hält. Bleiben mehrere lange unverändert \
     nebeneinander, beginnt der Endkampf: Dann endet jeder Krieg zwischen ihnen mit einer \
     Unterwerfung.";

/// Farben der beiden Enden: Metamorphose in hellem Türkis, Auslöschung in Glutrot.
pub const METAMORPHOSIS_COLOR: Color32 = Color32::from_rgb(110, 225, 200);
pub const EXTINCTION_COLOR: Color32 = Color32::from_rgb(235, 85, 70);
/// Beigetreten und genommen, in Leiste und Endbild gleich.
pub const JOINED_COLOR: Color32 = Color32::from_rgb(95, 200, 150);
pub const FORCED_COLOR: Color32 = Color32::from_rgb(220, 90, 75);

pub fn ending_color(ending: Ending) -> Color32 {
    match ending {
        Ending::Metamorphosis => METAMORPHOSIS_COLOR,
        Ending::Extinction => EXTINCTION_COLOR,
    }
}

/// Zustand des Endbilds (kein Spielzustand).
#[derive(Debug, Clone, Default)]
pub struct EndUi {
    /// Wird das Endbild gerade gezeigt?
    pub open: bool,
    /// Tag des Ausgangs, zu dem das Endbild schon von selbst erschienen ist.
    shown_for: Option<u64>,
}

impl EndUi {
    /// Eine andere Partie: Ist sie schon entschieden, erscheint ihr Endbild von neuem.
    pub fn forget_game(&mut self) {
        *self = Self::default();
    }

    /// Öffnet das Endbild, sobald ein Ausgang vorliegt, den es noch nicht gezeigt hat.
    /// Gibt zurück, ob es eben erschienen ist.
    pub fn notice(&mut self, outcome: Option<&Outcome>) -> bool {
        match outcome {
            Some(outcome) if self.shown_for != Some(outcome.day) => {
                self.shown_for = Some(outcome.day);
                self.open = true;
                true
            }
            Some(_) => false,
            None => {
                self.shown_for = None;
                self.open = false;
                false
            }
        }
    }
}

/// Wie nah die Galaxie einem Ende ist: die Zahlen der Leiste.
#[derive(Debug, Clone, PartialEq)]
pub struct Gauge {
    /// Häupter der souveränen Verbünde, in ID-Reihenfolge.
    pub sovereigns: Vec<PolityId>,
    /// Der bevölkerungsreichste souveräne Verbund (sonst der größte freie).
    pub leader: Option<BlocCensus>,
    /// Bevölkerung aller (Mio.) und Höchststand der Partie.
    pub population: f64,
    pub peak: f64,
    /// Monate in Folge unter der Schwelle des Zusammenbruchs, und die Hebel dazu.
    pub months_below: u32,
    pub collapse_share: f64,
    pub collapse_months: u32,
    /// Jahre, seit sich die Zahl der Souveräne nicht geändert hat, und ab wie vielen der
    /// Endkampf beginnt.
    pub still_years: u64,
    pub still_limit: u64,
}

/// Wie groß ist die Gefahr des Zusammenbruchs?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    Low,
    Raised,
    Acute,
}

impl Gauge {
    pub fn of(sim: &SimRefs) -> Self {
        let levers = &sim.data.balance.endgame;
        let census = endgame::census(sim.galaxy, sim.polities, sim.diplomacy, sim.endgame);
        let sovereigns = endgame::sovereign_heads(&census, levers);
        let biggest = |only_sovereign: bool| {
            census
                .blocs
                .iter()
                .filter(|bloc| !only_sovereign || sovereigns.contains(&bloc.head))
                // Bei gleicher Bevölkerung die kleinere Nummer, wie überall im Kern.
                .max_by(|a, b| {
                    a.population
                        .total_cmp(&b.population)
                        .then(b.head.cmp(&a.head))
                })
                .copied()
        };
        Self {
            leader: biggest(true).or_else(|| biggest(false)),
            sovereigns,
            population: census.population,
            peak: census.peak.max(census.population),
            months_below: census.months_below,
            collapse_share: levers.collapse_share,
            collapse_months: levers.collapse_months,
            still_years: sim.endgame.still_years(sim.clock.day()),
            still_limit: sim.data.diplomacy.levers.endgame_still_years,
        }
    }

    /// Anteil der Bevölkerung am Höchststand der Partie.
    pub fn of_peak(&self) -> f64 {
        if self.peak > 0.0 {
            self.population / self.peak
        } else {
            1.0
        }
    }

    pub fn risk(&self) -> Risk {
        if self.months_below > 0 {
            Risk::Acute
        } else if self.of_peak() < self.collapse_share + 0.2 {
            Risk::Raised
        } else {
            Risk::Low
        }
    }

    /// Wohin der führende Verbund weist, bliebe er allein.
    pub fn tendency(&self) -> Option<Ending> {
        self.leader.map(|leader| {
            if leader.joined > leader.forced {
                Ending::Metamorphosis
            } else {
                Ending::Extinction
            }
        })
    }

    /// Mehrere Souveräne stehen schon so lange still, dass der Endkampf gilt.
    pub fn final_struggle(&self) -> bool {
        self.sovereigns.len() >= 2 && self.still_years >= self.still_limit
    }
}

/// Zeile „4 souveräne Verbünde“.
pub fn sovereigns_label(count: usize) -> String {
    match count {
        0 => "kein souveräner Verbund".into(),
        1 => "1 souveräner Verbund".into(),
        n => format!("{n} souveräne Verbünde"),
    }
}

/// Ein Balken aus zwei Teilen: beigetreten links, genommen rechts, im Verhältnis der beiden.
/// Ohne beide bleibt er leer.
fn path_bar(ui: &mut egui::Ui, width: f32, height: f32, joined: f64, forced: f64) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2.0, Color32::from_rgb(38, 44, 58));
    let sum = joined + forced;
    if sum <= 0.0 {
        return;
    }
    let split = rect.left() + rect.width() * (joined / sum) as f32;
    let left = egui::Rect::from_min_max(rect.min, egui::pos2(split, rect.bottom()));
    let right = egui::Rect::from_min_max(egui::pos2(split, rect.top()), rect.max);
    painter.rect_filled(left, 2.0, JOINED_COLOR);
    painter.rect_filled(right, 2.0, FORCED_COLOR);
    painter.line_segment(
        [
            egui::pos2(rect.center().x, rect.top() - 2.0),
            egui::pos2(rect.center().x, rect.bottom() + 2.0),
        ],
        egui::Stroke::new(1.0, Color32::from_gray(230)),
    );
}

/// Die Endspiel-Leiste: kompakt, oben in der Tafel „Gemeinschaften“.
pub fn bar(ui: &mut egui::Ui, sim: &SimRefs, end: &mut EndUi) {
    let header = ui.horizontal(|ui| {
        ui.label(RichText::new(BAR_TITLE).strong());
        if let Some(outcome) = &sim.endgame.outcome {
            ui.label(
                RichText::new(format!(
                    "{} · {}",
                    outcome.ending.label(),
                    Date::from_day(outcome.day).year
                ))
                .color(ending_color(outcome.ending))
                .strong(),
            );
        }
    });
    header.response.on_hover_text(ENDINGS_HINT);
    if let Some(outcome) = &sim.endgame.outcome {
        ui.add(egui::Label::new(detail(survivor_line(sim, outcome)).color(MUTED)).wrap());
        if ui
            .small_button(RichText::new(SHOW_END).color(ending_color(outcome.ending)))
            .on_hover_text("Zeigt noch einmal, wie die Partie endete.")
            .clicked()
        {
            end.open = true;
        }
        return;
    }
    let gauge = Gauge::of(sim);
    let count = gauge.sovereigns.len();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(sovereigns_label(count))
                .color(if count <= 2 { ACCENT } else { MUTED })
                .strong(),
        )
        .on_hover_text(
            "Freie Verbünde mit einem Mindestanteil der Bevölkerung. Bleibt einer allein, \
             endet die Partie.",
        );
        // Je Souverän ein Punkt in seiner Farbe.
        for head in &gauge.sovereigns {
            let polity = sim.polities.get(*head);
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(9.0, 9.0), egui::Sense::hover());
            ui.painter()
                .circle_filled(rect.center(), 4.0, color32(polity.color));
            response.on_hover_text(&polity.name);
        }
        if gauge.final_struggle() {
            ui.label(RichText::new("· Endkampf").color(EXTINCTION_COLOR).strong())
                .on_hover_text(
                    "Die Souveräne stehen lange unverändert nebeneinander: Jeder Krieg \
                     zwischen ihnen endet jetzt mit einer Unterwerfung.",
                );
        } else if count >= 2 && gauge.still_years * 2 >= gauge.still_limit {
            ui.label(
                detail(format!(
                    "· Stillstand {} J.",
                    gauge.still_years.min(gauge.still_limit)
                ))
                .color(MUTED),
            )
            .on_hover_text(format!(
                "Seit {} Jahren ist kein Verbund hinzugekommen oder weggefallen. Nach {} \
                 Jahren beginnt der Endkampf.",
                gauge.still_years, gauge.still_limit
            ));
        }
    });
    if let Some(leader) = gauge.leader {
        let polity = sim.polities.get(leader.head);
        let share = leader.population / gauge.population.max(1e-9);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(detail("Führend:").color(MUTED));
            ui.label(detail(&polity.name).color(color32(polity.color)).strong());
            ui.label(detail(format!("({})", percent(share as f32))).color(MUTED));
            if let Some(tendency) = gauge.tendency() {
                ui.label(
                    detail(format!("· Tendenz {}", tendency.label()))
                        .color(ending_color(tendency))
                        .strong(),
                )
                .on_hover_text(
                    "Bliebe dieser Verbund allein, endete die Partie so: Metamorphose, wenn \
                     in ihm mehr Menschen beigetreten sind, als genommen wurden.",
                );
            }
        });
        let width = ui.available_width().min(260.0);
        path_bar(ui, width, 8.0, leader.joined, leader.forced);
        ui.label(
            detail(format!(
                "beigetreten {} · genommen {}",
                population(leader.joined),
                population(leader.forced)
            ))
            .color(MUTED),
        )
        .on_hover_text(
            "Bevölkerung der Welten, die dem führenden Verbund beitraten oder genommen wurden, \
             jeweils im Augenblick ihres Wechsels. Selbst besiedelte Welten zählen nicht.",
        );
    }
    let (risk_text, risk_color) = match gauge.risk() {
        Risk::Low => ("gering", MUTED),
        Risk::Raised => ("erhöht", ACCENT),
        Risk::Acute => ("akut", EXTINCTION_COLOR),
    };
    let below = if gauge.months_below > 0 {
        format!(
            ", {} von {} Monaten unter der Schwelle",
            gauge.months_below, gauge.collapse_months
        )
    } else {
        String::new()
    };
    ui.add(
        egui::Label::new(
            detail(format!(
                "Zusammenbruch {risk_text} · {} des Höchststands{below}",
                percent(gauge.of_peak() as f32)
            ))
            .color(risk_color),
        )
        .wrap(),
    )
    .on_hover_text(format!(
        "Fällt die Bevölkerung aller unter {} ihres Höchststands und bleibt {} Monate in \
         Folge darunter, bricht die Galaxie zusammen: Auslöschung ohne Überlebende.",
        percent(gauge.collapse_share as f32),
        gauge.collapse_months
    ));
}

/// Satz über die Überlebende, wie Leiste und Endbild ihn nennen.
pub fn survivor_line(sim: &SimRefs, outcome: &Outcome) -> String {
    match (outcome.ending, outcome.survivor) {
        (Ending::Metamorphosis, Some(survivor)) => format!(
            "Die Galaxie ist in {} aufgegangen.",
            sim.polities.get(survivor).name
        ),
        (Ending::Extinction, Some(survivor)) => format!(
            "{} bleibt als einzige souveräne Gemeinschaft zurück.",
            sim.polities.get(survivor).name
        ),
        (_, None) if sim.endgame.months_below >= sim.data.balance.endgame.collapse_months => {
            "Die Bevölkerung der Galaxie ist zusammengebrochen; keine Gemeinschaft überdauert."
                .into()
        }
        (_, None) => "Keine souveräne Gemeinschaft besteht mehr.".into(),
    }
}

/// Warum es dieses Ende ist, in einem Satz.
pub fn reason_line(outcome: &Outcome) -> String {
    let (joined, forced) = (population(outcome.joined), population(outcome.forced));
    match (outcome.ending, outcome.survivor) {
        (Ending::Metamorphosis, _) => format!(
            "Beigetreten sind Welten mit {joined}, genommen wurden Welten mit {forced}: Die \
             Galaxie wurde mehr durch Zustimmung eins als durch Gewalt."
        ),
        (Ending::Extinction, Some(_)) if outcome.joined == outcome.forced => format!(
            "Beigetreten und genommen halten sich die Waage ({joined}): Ohne ein Mehr an \
             Zustimmung bleibt es die Auslöschung."
        ),
        (Ending::Extinction, Some(_)) => format!(
            "Genommen wurden Welten mit {forced}, beigetreten sind nur Welten mit {joined}: \
             Was blieb, blieb durch Gewalt."
        ),
        (Ending::Extinction, None) => format!(
            "In der ganzen Galaxie waren beigetreten {joined}, genommen {forced}. Niemand \
             blieb, der beides hätte tragen können."
        ),
    }
}

/// Was aus der Gemeinschaft des Spielers geworden ist. `led` ist die Gemeinschaft, die er
/// zuletzt geführt hat, auch wenn er inzwischen nur noch zusieht.
pub fn player_line(sim: &SimRefs, outcome: &Outcome, led: Option<PolityId>) -> String {
    let survivor = outcome.survivor;
    let survivor_name = survivor.map(|id| sim.polities.get(id).name.clone());
    match (sim.config.player.or(led), sim.endgame.player) {
        (None, _) => "Sie haben die Partie als Beobachter verfolgt.".into(),
        (Some(me), PlayerFate::Merged) => format!(
            "Ihre Gemeinschaft {} ist schon vorher in einer Vereinigung aufgegangen; Sie haben \
             das Ende als Beobachter erlebt.",
            sim.polities.get(me).name
        ),
        (Some(me), PlayerFate::Out) => {
            let name = &sim.polities.get(me).name;
            match (sim.polities.get(me).alive, &survivor_name) {
                (true, Some(lord)) if sim.diplomacy.head(me) == survivor.unwrap_or(me) => {
                    format!(
                        "Ihre Gemeinschaft {name} untersteht {lord}; Sie haben das Ende als \
                         Beobachter erlebt."
                    )
                }
                (true, _) => format!(
                    "Ihre Gemeinschaft {name} war schon vorher nicht mehr frei; Sie haben das \
                     Ende als Beobachter erlebt."
                ),
                (false, _) => format!(
                    "Ihre Gemeinschaft {name} hat schon vorher geendet; Sie haben das Ende als \
                     Beobachter erlebt."
                ),
            }
        }
        (Some(me), PlayerFate::Active) => {
            let name = &sim.polities.get(me).name;
            if survivor == Some(me) {
                match outcome.ending {
                    Ending::Metamorphosis => format!(
                        "Ihre Gemeinschaft {name} hat die Galaxie vereint, mehr durch \
                         Zustimmung als durch Gewalt."
                    ),
                    Ending::Extinction => format!(
                        "Ihre Gemeinschaft {name} hat als einzige überdauert, durch Gewalt."
                    ),
                }
            } else if !sim.polities.get(me).alive {
                format!("Ihre Gemeinschaft {name} besteht nicht mehr.")
            } else if let (Some(lord), true) = (
                &survivor_name,
                survivor.is_some_and(|head| sim.diplomacy.head(me) == head),
            ) {
                format!(
                    "Ihre Gemeinschaft {name} besteht weiter, als Teil des Verbunds von {lord}."
                )
            } else {
                format!("Ihre Gemeinschaft {name} besteht, aber nicht mehr als souveräne Macht.")
            }
        }
    }
}

/// Wie viele Gemeinschaften die Partie hatte, wie viele noch bestehen und wie viele davon
/// im Verbund der Überlebenden.
pub fn tally_line(sim: &SimRefs, outcome: &Outcome) -> String {
    let all = sim.polities.list.len();
    let alive = sim.polities.alive().count();
    let ended = all - alive;
    let ended = match ended {
        0 => "keine hat geendet".to_string(),
        1 => "eine hat geendet".to_string(),
        n => format!("{n} haben geendet"),
    };
    let Some(survivor) = outcome.survivor else {
        return format!("Von {all} Gemeinschaften bestehen {alive} ohne Macht fort, {ended}.");
    };
    let within = sim
        .polities
        .alive()
        .filter(|polity| polity.id != survivor && sim.diplomacy.head(polity.id) == survivor)
        .count();
    format!(
        "Von {all} Gemeinschaften bestehen {alive}, {within} davon im Verbund von {}; {ended}.",
        sim.polities.get(survivor).name
    )
}

/// Das Endbild über dem ganzen Schirm. Zeichnet nichts, solange es geschlossen ist.
pub fn end_screen(
    ctx: &egui::Context,
    sim: &SimRefs,
    end: &mut EndUi,
    led: Option<PolityId>,
    actions: &mut Vec<UiAction>,
) {
    let Some(outcome) = sim.endgame.outcome else {
        return;
    };
    if !end.open {
        return;
    }
    let screen = ctx.content_rect();
    let color = ending_color(outcome.ending);
    egui::Area::new(egui::Id::new("endbild"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            // Die ganze Fläche fängt Klicks ab: Darunter liegt die stillstehende Karte.
            let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            backdrop(ui.painter(), rect, sim, &outcome);
            let width = (rect.width() - 80.0).clamp(320.0, 760.0);
            let content = egui::Rect::from_center_size(
                rect.center(),
                egui::vec2(width, (rect.height() - 40.0).max(200.0)),
            );
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(content)
                    .layout(Layout::top_down(Align::Center)),
                |ui| {
                    let compact = rect.height() < 800.0;
                    ui.add_space(if compact { 24.0 } else { 70.0 });
                    ui.label(
                        RichText::new(match outcome.ending {
                            Ending::Metamorphosis => "DIE PARTIE IST ENTSCHIEDEN",
                            Ending::Extinction => "DIE PARTIE IST ZU ENDE",
                        })
                        .size(14.0)
                        .color(color.gamma_multiply(0.8)),
                    );
                    ui.label(
                        RichText::new(outcome.ending.label())
                            .size(if compact { 46.0 } else { 58.0 })
                            .strong()
                            .color(color),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(survivor_line(sim, &outcome))
                            .size(20.0)
                            .color(Color32::from_gray(235)),
                    );
                    let date = Date::from_day(outcome.day);
                    ui.label(
                        RichText::new(format!("am {date}, nach {} Jahren", outcome.year()))
                            .size(15.0)
                            .color(Color32::from_gray(180)),
                    );
                    ui.add_space(if compact { 14.0 } else { 26.0 });
                    let bar_width = width.min(520.0);
                    ui.horizontal(|ui| {
                        ui.add_space(((width - bar_width) / 2.0).max(0.0));
                        ui.vertical(|ui| {
                            ui.set_width(bar_width);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "beigetreten {}",
                                        population(outcome.joined)
                                    ))
                                    .color(JOINED_COLOR)
                                    .strong(),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "genommen {}",
                                            population(outcome.forced)
                                        ))
                                        .color(FORCED_COLOR)
                                        .strong(),
                                    );
                                });
                            });
                            path_bar(ui, bar_width, 14.0, outcome.joined, outcome.forced);
                        });
                    });
                    ui.add_space(10.0);
                    let text = |ui: &mut egui::Ui, text: String, color: Color32| {
                        ui.add(
                            egui::Label::new(RichText::new(text).size(15.0).color(color)).wrap(),
                        );
                    };
                    text(ui, reason_line(&outcome), Color32::from_gray(205));
                    ui.add_space(if compact { 10.0 } else { 18.0 });
                    text(ui, player_line(sim, &outcome, led), color);
                    ui.add_space(4.0);
                    text(ui, tally_line(sim, &outcome), Color32::from_gray(160));
                    ui.add_space(if compact { 16.0 } else { 30.0 });
                    ui.horizontal(|ui| {
                        let button = |label: &str| {
                            egui::Button::new(RichText::new(label).size(17.0))
                                .min_size(egui::vec2(180.0, 36.0))
                        };
                        ui.add_space(((width - 2.0 * 180.0 - 16.0) / 2.0).max(0.0));
                        if ui
                            .add(button(LOOK_ON))
                            .on_hover_text(
                                "Schließt das Endbild. Die Galaxie steht still; Karte, Fenster \
                                 und Chronik bleiben zum Ansehen offen. Die Leiste „Endspiel“ \
                                 zeigt das Endbild wieder.",
                            )
                            .clicked()
                        {
                            end.open = false;
                        }
                        ui.add_space(16.0);
                        if ui
                            .add(button(TO_MENU))
                            .on_hover_text("Beendet die Partie und kehrt zum Hauptmenü zurück.")
                            .clicked()
                        {
                            end.open = false;
                            actions.push(UiAction::Session(SessionRequest::QuitToMenu));
                        }
                    });
                },
            );
        });
}

/// Der Hintergrund des Endbilds, je Ende in eigener Stimmung. Metamorphose: Die Farben der
/// Gemeinschaften laufen in Ringen auf die der Überlebenden zu, in hellem Licht.
/// Auslöschung: Asche und erloschene Punkte um eine einzelne harte Glut.
fn backdrop(painter: &egui::Painter, rect: egui::Rect, sim: &SimRefs, outcome: &Outcome) {
    let center = egui::pos2(rect.center().x, rect.top() + rect.height() * 0.5);
    let radius = rect.width().max(rect.height()) * 0.75;
    let colors: Vec<Color32> = sim
        .polities
        .list
        .iter()
        .map(|polity| color32(polity.color))
        .collect();
    let survivor = outcome
        .survivor
        .map(|id| color32(sim.polities.get(id).color));
    match outcome.ending {
        Ending::Metamorphosis => {
            painter.rect_filled(rect, 0.0, Color32::from_rgb(6, 16, 24));
            // Ein weiches Licht in der Mitte, aus vielen durchscheinenden Scheiben.
            let glow = survivor.unwrap_or(METAMORPHOSIS_COLOR);
            for step in (1..=24).rev() {
                let share = step as f32 / 24.0;
                painter.circle_filled(
                    center,
                    radius * 0.55 * share,
                    glow.gamma_multiply(0.018 * (1.0 - share) + 0.004),
                );
            }
            // Je Gemeinschaft ein Ring aus Punkten, der nach innen in die Farbe der
            // Überlebenden übergeht.
            let count = colors.len().max(1);
            for (index, color) in colors.iter().enumerate() {
                let ring = 0.22 + 0.5 * (index as f32 + 0.5) / count as f32;
                let dots = 40 + index * 6;
                for dot in 0..dots {
                    let angle =
                        std::f32::consts::TAU * dot as f32 / dots as f32 + index as f32 * 0.37;
                    let r = radius * 0.7 * ring;
                    let at = center + egui::vec2(angle.cos(), angle.sin() * 0.62) * r;
                    let mix = lerp_color(*color, glow, 1.0 - ring);
                    painter.circle_filled(at, 1.6 + 1.4 * (1.0 - ring), mix.gamma_multiply(0.55));
                }
            }
        }
        Ending::Extinction => {
            painter.rect_filled(rect, 0.0, Color32::from_rgb(12, 6, 6));
            for step in (1..=20).rev() {
                let share = step as f32 / 20.0;
                painter.circle_filled(
                    center,
                    radius * 0.5 * share,
                    EXTINCTION_COLOR.gamma_multiply(0.02 * (1.0 - share)),
                );
            }
            // Erloschene Gemeinschaften: graue Punkte, nach einem festen Muster verstreut.
            let mut seed: u32 = 0x9E37_79B9 ^ (outcome.day as u32);
            let mut next = || {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                (seed as f32) / (u32::MAX as f32)
            };
            for color in &colors {
                for _ in 0..26 {
                    let at = egui::pos2(
                        rect.left() + rect.width() * next(),
                        rect.top() + rect.height() * next(),
                    );
                    let ash = lerp_color(*color, Color32::from_gray(70), 0.8);
                    painter.circle_filled(at, 1.2 + 1.6 * next(), ash.gamma_multiply(0.5));
                }
            }
            // Die Überlebende: eine einzelne Glut über allem, in ihrer Farbe.
            if let Some(color) = survivor {
                // Unter dem Text, wo der Schirm leer ist.
                let at = egui::pos2(center.x, rect.top() + rect.height() * 0.8);
                for step in (1..=8).rev() {
                    painter.circle_filled(at, 4.0 + 3.0 * step as f32, color.gamma_multiply(0.05));
                }
                painter.circle_filled(at, 5.0, color);
            }
        }
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::PriceHistory;
    use crate::state::AppState;
    use crate::testing::{TestGame, diplomacy_scene};
    use crate::time_control::SimSpeed;
    use bevy::prelude::{KeyCode, Vec2};
    use sim::GameData;
    use sim::clock::{DAYS_PER_MONTH, SimClock, TICKS_PER_DAY};
    use sim::diplomacy::Standing;
    use sim::endgame::{Endgame, Path};
    use sim::state::{SAVE_FORMAT, SaveGame, SimConfig, SimState};
    use std::path::PathBuf;

    const ME: PolityId = PolityId(0);

    /// Eine frische Partie (Seed 3, Spieler 0) am Tag vor dem ersten Monatswechsel.
    fn fresh() -> (GameData, SimState) {
        let data = GameData::load_workspace().expect("Spieldaten");
        let mut state = SimState::generate(
            &data,
            SimConfig {
                seed: 3,
                player: Some(ME),
            },
        );
        state.galaxy.rebuild_index();
        (data, state)
    }

    /// Alle anderen haben sich dem Spieler gewollt unterstellt, ihre Welten sind ihm
    /// beigetreten: Beim nächsten Monatswechsel bleibt ein Souverän, die Metamorphose.
    fn before_metamorphosis(state: &mut SimState) {
        let others: Vec<PolityId> = state
            .polities
            .alive()
            .map(|polity| polity.id)
            .filter(|id| *id != ME)
            .collect();
        for other in others {
            state.diplomacy.standing[other.index()] = Standing {
                overlord: Some(ME),
                voluntary: true,
                since_day: 0,
            };
            let planets: Vec<(sim::ids::PlanetId, f64)> = state
                .galaxy
                .planets_of(other)
                .map(|planet| (planet.id, planet.population))
                .collect();
            for (planet, people) in planets {
                state.endgame.tag(planet, Path::Joined, people, 0.2);
            }
        }
    }

    /// Die Bevölkerung liegt seit fast zwei Jahren weit unter ihrem Höchststand: Beim
    /// nächsten Monatswechsel bricht die Galaxie zusammen, die Auslöschung.
    fn before_collapse(data: &GameData, state: &mut SimState) {
        let levers = &data.balance.endgame;
        state.endgame.peak_population = 1.0e9;
        state.endgame.months_below = levers.collapse_months - 1;
    }

    fn save(data: &GameData, state: &SimState, name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("konfluenz_test_{}_{name}.ron", std::process::id()));
        SaveGame {
            format: SAVE_FORMAT,
            data_hash: data.hash,
            state: state.clone(),
        }
        .write(&path)
        .expect("Spielstand schreiben");
        path
    }

    struct Refs {
        data: GameData,
        state: SimState,
        history: PriceHistory,
    }

    impl Refs {
        fn refs(&self) -> SimRefs<'_> {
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
                research: &self.state.research,
                diplomacy: &self.state.diplomacy,
                sieges: &self.state.sieges,
                endgame: &self.state.endgame,
                history: &self.history,
                pending: &[],
            }
        }
    }

    #[test]
    fn the_end_screen_opens_once_per_outcome_and_again_for_another_game() {
        let outcome = Outcome {
            ending: Ending::Extinction,
            survivor: Some(PolityId(2)),
            day: 36_000,
            joined: 1.0,
            forced: 2.0,
        };
        let mut end = EndUi::default();
        assert!(!end.notice(None));
        assert!(!end.open);
        assert!(end.notice(Some(&outcome)), "erscheint mit dem Ausgang");
        assert!(end.open);
        end.open = false;
        for _ in 0..3 {
            assert!(!end.notice(Some(&outcome)), "nur einmal von selbst");
        }
        assert!(!end.open);
        // Eine andere Partie (geladen): Ihr Ausgang erscheint wieder.
        end.forget_game();
        assert!(end.notice(Some(&outcome)));
    }

    #[test]
    fn the_gauge_counts_what_the_core_counts() {
        let (data, mut state) = fresh();
        let levers = data.balance.endgame.clone();
        // Ein Teil der Welten der zweiten Gemeinschaft ist ihr beigetreten, einer genommen.
        let second = PolityId(1);
        let worlds: Vec<(sim::ids::PlanetId, f64)> = state
            .galaxy
            .planets_of(second)
            .map(|planet| (planet.id, planet.population))
            .collect();
        state.endgame.tag(worlds[0].0, Path::Forced, 700.0, 0.4);
        if let Some((planet, _)) = worlds.get(1) {
            state.endgame.tag(*planet, Path::Joined, 300.0, 0.1);
        }
        let holder = Refs {
            data,
            state,
            history: PriceHistory::default(),
        };
        let sim = holder.refs();
        let gauge = Gauge::of(&sim);
        let census = endgame::census(sim.galaxy, sim.polities, sim.diplomacy, sim.endgame);
        assert_eq!(gauge.sovereigns, endgame::sovereign_heads(&census, &levers));
        assert_eq!(gauge.population, census.population);
        let biggest = census
            .blocs
            .iter()
            .filter(|bloc| gauge.sovereigns.contains(&bloc.head))
            .map(|bloc| bloc.population)
            .fold(0.0, f64::max);
        let leader = gauge.leader.expect("ein führender Verbund");
        assert_eq!(leader.population, biggest);
        assert!(census.blocs.contains(&leader));
        let second_bloc = census
            .blocs
            .iter()
            .find(|bloc| bloc.head == second)
            .unwrap();
        assert_eq!(second_bloc.forced, 700.0);
        assert_eq!(
            gauge.tendency(),
            Some(if leader.joined > leader.forced {
                Ending::Metamorphosis
            } else {
                Ending::Extinction
            })
        );
        assert_eq!(gauge.risk(), Risk::Low, "am Anfang bricht nichts zusammen");
        assert!(!gauge.final_struggle());
        // Unter der Schwelle: akut.
        let mut low = gauge.clone();
        low.months_below = 3;
        assert_eq!(low.risk(), Risk::Acute);
    }

    #[test]
    fn the_bar_shows_the_census_in_a_running_game_at_both_sizes() {
        let path = diplomacy_scene::save_file("endspiel_leiste");
        let mut game = TestGame::start(&format!("--load {}", path.display()));
        game.frames(8);
        let _ = std::fs::remove_file(&path);
        let (count, leader) = {
            let world = game.world();
            let census = endgame::census(
                world.resource(),
                world.resource(),
                world.resource(),
                world.resource::<Endgame>(),
            );
            let data = world.resource::<GameData>();
            let heads = endgame::sovereign_heads(&census, &data.balance.endgame);
            let leader = census
                .blocs
                .iter()
                .filter(|bloc| heads.contains(&bloc.head))
                .max_by(|a, b| a.population.total_cmp(&b.population))
                .copied()
                .unwrap();
            (heads.len(), leader)
        };
        for size in [Vec2::new(1600.0, 900.0), Vec2::new(1280.0, 720.0)] {
            game.resize(size);
            game.frames(4);
            let at = game.text(BAR_TITLE).expect("die Leiste");
            assert!(at.y < 80.0, "oben in der Tafel: {at:?}");
            assert!(game.text(&sovereigns_label(count)).is_some());
            let polities = game.resource::<sim::polity::Polities>().clone();
            assert!(game.text(&polities.get(leader.head).name).is_some());
            let line = format!(
                "beigetreten {} · genommen {}",
                population(leader.joined),
                population(leader.forced)
            );
            let (x, _) = game
                .labels()
                .into_iter()
                .find(|(text, _)| *text == line)
                .map(|(_, rect)| (rect.right(), rect))
                .expect("Zahlen des führenden Verbunds");
            assert!(x <= size.x, "passt in die Tafel");
            assert!(
                game.labels()
                    .iter()
                    .any(|(text, _)| text.starts_with("Zusammenbruch gering"))
            );
        }
    }

    /// Lädt den Stand und lässt die Zeit laufen, bis der Kern den Ausgang schreibt.
    fn until_the_end(path: &std::path::Path) -> TestGame {
        let mut game = TestGame::start(&format!("--load {}", path.display()));
        game.frames(6);
        let _ = std::fs::remove_file(path);
        assert!(game.text(LOOK_ON).is_none(), "vor dem Ende kein Endbild");
        game.key(KeyCode::Digit6);
        let mut frames = 0;
        while !game.resource::<Endgame>().ended() {
            game.frames(1);
            frames += 1;
            assert!(frames < 400, "die Partie endet nicht");
        }
        game.frames(3);
        game
    }

    #[test]
    fn the_metamorphosis_halts_the_game_shows_its_screen_once_and_both_buttons_work() {
        let (data, mut state) = fresh();
        state.clock = SimClock {
            tick: (DAYS_PER_MONTH - 2) * TICKS_PER_DAY,
        };
        before_metamorphosis(&mut state);
        let name = state.polities.get(ME).name.clone();
        let mut game = until_the_end(&save(&data, &state, "metamorphose"));
        let outcome = game.resource::<Endgame>().outcome.expect("Ausgang");
        assert_eq!(outcome.ending, Ending::Metamorphosis);
        assert_eq!(outcome.survivor, Some(ME));
        // Das Endbild steht, die Zeit auch.
        assert!(game.resource::<SimSpeed>().paused);
        assert!(game.text("Metamorphose").is_some());
        assert!(
            game.text(&format!("Die Galaxie ist in {name} aufgegangen."))
                .is_some()
        );
        assert!(
            game.labels()
                .iter()
                .any(|(text, _)| text.starts_with(&format!("Ihre Gemeinschaft {name} hat die")))
        );
        let tick = game.resource::<SimClock>().tick;
        // Auch mit laufender Zeit rechnet nichts mehr.
        game.key(KeyCode::Space);
        game.frames(30);
        assert_eq!(game.resource::<SimClock>().tick, tick);
        for size in [Vec2::new(1280.0, 720.0), Vec2::new(1600.0, 900.0)] {
            game.resize(size);
            game.frames(4);
            for label in [LOOK_ON, TO_MENU] {
                let at = game.button(label).expect(label);
                assert!(at.x < size.x && at.y < size.y, "{label} {at:?} in {size:?}");
            }
        }
        // „Weiter ansehen“: Die stillstehende Galaxie, das Endbild kommt nicht von selbst
        // wieder.
        game.click_on(LOOK_ON);
        game.frames(20);
        assert!(game.button(LOOK_ON).is_none());
        assert!(game.text("ENDE · Metamorphose").is_some(), "Kopfleiste");
        assert_eq!(game.resource::<SimClock>().tick, tick);
        // Die Leiste zeigt es wieder; „Hauptmenü“ beendet die Partie.
        game.click_on(SHOW_END);
        game.frames(4);
        assert!(game.button(LOOK_ON).is_some());
        game.click_on(TO_MENU);
        game.frames(10);
        assert_eq!(game.state(), AppState::MainMenu);
    }

    #[test]
    fn a_collapse_ends_in_extinction_without_survivors() {
        let (data, mut state) = fresh();
        state.clock = SimClock {
            tick: (DAYS_PER_MONTH - 2) * TICKS_PER_DAY,
        };
        before_collapse(&data, &mut state);
        let mut game = until_the_end(&save(&data, &state, "zusammenbruch"));
        let outcome = game.resource::<Endgame>().outcome.expect("Ausgang");
        assert_eq!(
            (outcome.ending, outcome.survivor),
            (Ending::Extinction, None)
        );
        assert!(game.text("Auslöschung").is_some());
        assert!(
            game.text(
                "Die Bevölkerung der Galaxie ist zusammengebrochen; keine Gemeinschaft \
                 überdauert."
            )
            .is_some()
        );
        // Ein Befehl nach dem Ende geht nicht mehr in die Warteschlange.
        game.click_on(LOOK_ON);
        game.frames(6);
        game.key(KeyCode::F2);
        game.frames(6);
        let pending = game.resource::<sim::command::CommandQueue>().pending.len();
        let at = game
            .button("Krieg erklären")
            .expect("Knopf „Krieg erklären“");
        game.click(at);
        game.frames(4);
        assert_eq!(
            game.resource::<sim::command::CommandQueue>().pending.len(),
            pending
        );
        assert_eq!(
            game.resource::<crate::session::Notice>().text,
            ENDED_COMMANDS
        );
    }

    #[test]
    fn the_players_fate_is_told_in_every_case() {
        let (data, mut state) = fresh();
        let lord = PolityId(1);
        let outcome = Outcome {
            ending: Ending::Extinction,
            survivor: Some(lord),
            day: 100 * sim::clock::DAYS_PER_YEAR,
            joined: 10.0,
            forced: 20.0,
        };
        let me = state.polities.get(ME).name.clone();
        let lord_name = state.polities.get(lord).name.clone();
        let line = |state: &SimState, led: Option<PolityId>| {
            let holder = Refs {
                data: data.clone(),
                state: state.clone(),
                history: PriceHistory::default(),
            };
            player_line(&holder.refs(), &outcome, led)
        };
        // Die Überlebende ist eine andere, der Spieler besteht unter ihr.
        state.diplomacy.standing[ME.index()] = Standing {
            overlord: Some(lord),
            voluntary: false,
            since_day: 0,
        };
        assert_eq!(
            line(&state, None),
            format!(
                "Ihre Gemeinschaft {me} besteht weiter, als Teil des Verbunds von {lord_name}."
            )
        );
        // Unterstellt schon vor dem Ende: Er sah als Beobachter zu.
        state.config.player = None;
        state.endgame.player = PlayerFate::Out;
        assert_eq!(
            line(&state, Some(ME)),
            format!(
                "Ihre Gemeinschaft {me} untersteht {lord_name}; Sie haben das Ende als \
                 Beobachter erlebt."
            )
        );
        state.endgame.player = PlayerFate::Merged;
        assert!(line(&state, Some(ME)).contains("in einer Vereinigung aufgegangen"));
        state.endgame.player = PlayerFate::Active;
        assert_eq!(
            line(&state, None),
            "Sie haben die Partie als Beobachter verfolgt."
        );
        // Der Spieler ist die Überlebende.
        state.config.player = Some(lord);
        assert!(line(&state, None).contains("hat als einzige überdauert"));
    }

    /// Schreibt Spielstände kurz vor und nach den beiden Enden echter Partien ohne Spieler
    /// (Seeds aus dem Sweep über 250 Jahre) in das Verzeichnis aus `KONFLUENZ_ENDSTAENDE`:
    /// `vor_<ende>.ron` zwanzig Tage vor dem Ausgang als Beobachter, `<ende>_sieger.ron`
    /// nach dem Ausgang mit der Überlebenden als Spieler, `<ende>_teil.ron` mit einer
    /// Gemeinschaft, die ihr untersteht, und `jahr60.ron` mitten in der Partie (Spieler 0).
    /// Aufruf: `KONFLUENZ_ENDSTAENDE=/pfad cargo test -p game -- --ignored endstaende`.
    #[test]
    #[ignore = "schreibt Spielstände für Bildschirmfotos"]
    fn endstaende() {
        use sim::harness::Headless;
        let Ok(dir) = std::env::var("KONFLUENZ_ENDSTAENDE") else {
            return;
        };
        let dir = PathBuf::from(dir);
        let data = GameData::load_workspace().expect("Spieldaten");
        let write = |state: SimState, name: &str| {
            SaveGame {
                format: SAVE_FORMAT,
                data_hash: data.hash,
                state,
            }
            .write(&dir.join(format!("{name}.ron")))
            .expect("Spielstand schreiben");
        };
        for (seed, name) in [(4, "metamorphose"), (1, "ausloeschung")] {
            let config = SimConfig { seed, player: None };
            let mut sim = Headless::new(data.clone(), config.clone());
            if name == "metamorphose" {
                sim.run_days(60 * sim::clock::DAYS_PER_YEAR);
                let mut state = sim.state();
                state.config.player = Some(ME);
                write(state, "jahr60");
            }
            while sim.outcome().is_none() {
                assert!(
                    sim.clock().day() < 250 * sim::clock::DAYS_PER_YEAR,
                    "Seed {seed} endet nicht"
                );
                sim.run_days(sim::clock::DAYS_PER_YEAR);
            }
            let outcome = sim.outcome().unwrap();
            println!("Seed {seed}: {:?}", outcome);
            let mut before = Headless::new(data.clone(), config);
            before.run_days(outcome.day - 20);
            assert!(before.outcome().is_none());
            write(before.state(), &format!("vor_{name}"));
            let state = sim.state();
            let survivor = outcome.survivor.expect("eine Überlebende");
            let mut won = state.clone();
            won.config.player = Some(survivor);
            write(won, &format!("{name}_sieger"));
            if let Some(part) = state
                .polities
                .alive()
                .map(|polity| polity.id)
                .find(|id| *id != survivor && state.diplomacy.head(*id) == survivor)
            {
                let mut part_state = state.clone();
                part_state.config.player = Some(part);
                write(part_state, &format!("{name}_teil"));
            }
        }
    }
}
