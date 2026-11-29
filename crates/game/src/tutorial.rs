//! Einführung: eine echte Partie mit festem Seed und ein Begleiter, der Schritt für Schritt
//! durch die Bedienung führt.
//!
//! Der Begleiter steht unten in der rechten Tafel und deckt nichts von der Karte ab. Jeder
//! Schritt erklärt in wenigen Sätzen, wozu etwas gut ist, und nennt ein oder zwei Ziele. Ein
//! Ziel hakt sich von selbst ab, sobald der Spieler es wirklich getan hat: abgelesen an der
//! Oberfläche (Reiter, Fenster, Auswahl, Kamera, Uhr) und an den Befehlen, die er schickt.
//! Einen Knopf „Weiter“ gibt es nicht, nur „Überspringen“ und „Einführung beenden“.
//!
//! Der Fortschritt gehört der Oberfläche, nicht der Simulation: Er steht im Kopf eines
//! Spielstands (`SaveMeta::tutorial`) und kehrt beim Laden zurück; in den Zustand der Partie
//! geht er nie ein.

use crate::map::{MapCamera, Selection};
use crate::state::{AppState, ViewState};
use crate::time_control::SimSpeed;
use crate::ui::panels::{ACCENT, MUTED, detail};
use crate::ui::{LeftTab, UiState};
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, RichText};
use sim::clock::SimClock;
use sim::command::SimCommand;
use sim::galaxy::Galaxy;
use sim::ids::{PolityId, SystemId};
use sim::state::SimConfig;

/// Seed der Einführung. Gewählt nach einem Blick auf die Seeds 1 bis 24: Die nächste fremde
/// Hauptwelt liegt vier Sprünge entfernt, in zwei Sprüngen warten sechs gut bewohnbare
/// freie Welten, Handel ist mit allen fünf Nachbarn möglich, und in 25 Jahren ohne Spieler
/// gerät die erste Gemeinschaft in keinen Krieg.
pub const SEED: u64 = 21;

/// Knopf im Hauptmenü und Überschrift des Begleiters.
pub const TITLE: &str = "Einführung";
pub const SKIP: &str = "Überspringen";
pub const END: &str = "Einführung beenden";
/// Rückfrage nach „Einführung beenden“: Beenden lässt sich nicht zurücknehmen.
pub const END_ASK: &str = "Einführung wirklich beenden?";
pub const END_YES: &str = "Ja, beenden";
pub const END_NO: &str = "Nein, weiter";
pub const HIDE: &str = "Ausblenden";
/// Knopf im Hilfefenster, solange der Begleiter ausgeblendet ist.
pub const SHOW: &str = "Einführung zeigen";
/// Knopf, wenn alle Schritte hinter dem Spieler liegen.
pub const CLOSE: &str = "Einführung schließen";
/// Wie lange ein erfüllter Schritt abgehakt stehen bleibt, ehe der nächste kommt (Sekunden).
const CHEER_SECONDS: f32 = 1.0;
/// Tage, die im Schritt „Die Zeit“ vergehen sollen.
const DAYS_TO_PASS: u64 = 5;

/// Ein Ziel innerhalb eines Schritts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    MapMoved,
    OtherSystem,
    OwnWorld,
    MarketTab,
    PriceChart,
    ProductionTab,
    ChainsOpen,
    FreeWorld,
    Colony,
    TimeRuns,
    DaysPassed,
    TechOpen,
    TechTarget,
    FleetsOpen,
    FleetOrder,
    DiplomacyOpen,
    Proposal,
    AnalysisOpen,
    SecondDossier,
    EndingsOpen,
    FinanceOpen,
}

/// Ein Schritt der Einführung.
pub struct Step {
    pub title: &'static str,
    /// Zwei bis vier kurze Sätze: wozu das gut ist und was zu tun ist.
    pub text: &'static str,
    pub goals: &'static [(Goal, &'static str)],
    /// Hält die Zeit an, sobald der Schritt beginnt: Er will in Ruhe auf der Karte
    /// angesehen werden.
    pub pauses: bool,
}

pub const STEPS: [Step; 12] = [
    Step {
        title: "Die Karte",
        text: "Die Galaxie ist ein Netz aus Sternsystemen und Routen. Wer die Wege kennt, sieht, \
               wohin er wachsen kann und woher Gefahr kommt. Ziehen Sie die Karte mit der \
               rechten Maustaste oder W A S D, zoomen Sie mit dem Mausrad, und klicken Sie ein \
               anderes System an.",
        goals: &[
            (Goal::MapMoved, "Karte verschoben oder gezoomt"),
            (Goal::OtherSystem, "ein anderes System gewählt"),
        ],
        pauses: true,
    },
    Step {
        title: "Die eigene Welt",
        text: "Alles beginnt auf einer einzigen Welt. Die Übersicht links zeigt, wie viele \
               Menschen sie trägt und welche Vorkommen in ihrem Boden liegen; daraus entstehen \
               die Güter Ihrer Wirtschaft. Ein Klick auf den Namen Ihrer Gemeinschaft in der \
               Liste rechts führt nach Hause.",
        goals: &[(Goal::OwnWorld, "eigene Welt in der Übersicht gewählt")],
        pauses: true,
    },
    Step {
        title: "Der Markt",
        text: "Jedes System hat seinen eigenen Markt. Ein Preis über dem Richtpreis heißt: Das \
               Gut ist hier knapp, Händler bringen es her, und wer es herstellt, verdient. Am \
               ersten Tag stehen noch alle bei 100 %; sobald die Zeit läuft, zeigt das \
               Diagramm, was knapp wird. Öffnen Sie den Reiter „Markt“ und nehmen Sie ein Gut \
               ins Diagramm oder heraus.",
        goals: &[
            (Goal::MarketTab, "Reiter „Markt“ geöffnet"),
            (
                Goal::PriceChart,
                "ein Gut im Diagramm ein- oder ausgeblendet",
            ),
        ],
        pauses: true,
    },
    Step {
        title: "Produktion und Ketten",
        text: "Betriebe machen aus Vorkommen Güter und aus Gütern bessere Güter; gebaut wird, \
               wo es sich lohnt. Der Reiter „Produktion“ zeigt, was Ihre Welt herstellt, das \
               Fenster „Ketten“, welches Gut woraus entsteht. So erkennen Sie, welche Welt sich \
               zu besiedeln lohnt.",
        goals: &[
            (
                Goal::ProductionTab,
                "Reiter „Produktion“ einer eigenen Welt",
            ),
            (Goal::ChainsOpen, "Fenster „Ketten“ geöffnet"),
        ],
        pauses: true,
    },
    Step {
        title: "Eine neue Welt",
        text: "Gewachsen wird vor allem durch Kolonien: Jede bringt Menschen, Vorkommen und \
               Steuern. Wählen Sie eine freie Welt im eigenen oder einem Nachbarsystem und \
               drücken Sie in ihrer Übersicht „Kolonie gründen“. Die Siedler kommen von der \
               Hauptwelt, die Gründung bezahlt der Staat.",
        goals: &[
            (Goal::FreeWorld, "eine freie Welt gewählt"),
            (Goal::Colony, "„Kolonie gründen“ gedrückt"),
        ],
        pauses: true,
    },
    Step {
        title: "Die Zeit",
        text: "Bisher stand die Zeit still. Mit der Leertaste oder den Stufen oben läuft sie, \
               bei 1× ein Tag je Sekunde. Unten in der Chronik steht, was in der Galaxie \
               geschieht: Gründungen, Verträge, Kriege. Lassen Sie fünf Tage vergehen.",
        goals: &[
            (Goal::TimeRuns, "Zeit laufen gelassen"),
            (Goal::DaysPassed, "fünf Tage vergangen"),
        ],
        pauses: false,
    },
    Step {
        title: "Forschung",
        text: "Technik macht Betriebe ergiebiger, Schiffe stärker und Welten bewohnbarer. Ohne \
               Ziel forscht Ihre Gemeinschaft von selbst; mit einem Ziel bestimmen Sie die \
               Richtung. Öffnen Sie „Forschung“ und wählen Sie, was als Nächstes kommt.",
        goals: &[
            (Goal::TechOpen, "Fenster „Forschung“ geöffnet"),
            (Goal::TechTarget, "ein Forschungsziel gewählt"),
        ],
        pauses: true,
    },
    Step {
        title: "Flotten",
        text: "Ohne Schiffe ist jede Welt eine Einladung. Das Fenster „Flotten“ zeigt Ihre \
               Verbände, im Reiter „Werften und Kosten“ bestellen Sie neue. Bestellen Sie ein \
               Schiff oder schicken Sie eine Flotte in ein anderes System.",
        goals: &[
            (Goal::FleetsOpen, "Fenster „Flotten“ geöffnet"),
            (
                Goal::FleetOrder,
                "ein Schiff bestellt oder eine Flotte bewegt",
            ),
        ],
        pauses: true,
    },
    Step {
        title: "Diplomatie",
        text: "Die anderen Gemeinschaften verfolgen eigene Ziele und verraten sie nicht. \
               Verträge beginnen mit Handel; auf ihm baut alles Weitere auf, bis hin zur \
               Vereinigung. In der Gründerzeit bis 2440 lehnen noch alle ab, nennen aber ihren \
               Grund. Öffnen Sie „Diplomatie“ (F2), wählen Sie eine Gemeinschaft und schlagen \
               Sie Handel vor.",
        goals: &[
            (Goal::DiplomacyOpen, "Fenster „Diplomatie“ geöffnet"),
            (Goal::Proposal, "einen Vorschlag gemacht"),
        ],
        pauses: true,
    },
    Step {
        title: "Analyse",
        text: "Was die anderen wirklich wollen, zeigt sich nur an ihrem Handeln. Das Fenster \
               „Analyse“ (F3) sammelt Ihre Beobachtungen zu einem Dossier und nennt, wofür \
               eine Gemeinschaft am ehesten steht. Je länger Sie zusehen, desto sicherer das \
               Bild.",
        goals: &[
            (Goal::AnalysisOpen, "Fenster „Analyse“ geöffnet"),
            (
                Goal::SecondDossier,
                "Dossier einer zweiten Gemeinschaft angesehen",
            ),
        ],
        pauses: true,
    },
    Step {
        title: "Das Endspiel",
        text: "Oben rechts steht, wie nah die Galaxie einem Ende ist. Die Partie endet, wenn ein \
               einziger Verbund übrig bleibt: als Metamorphose, wenn ihm mehr Menschen \
               beigetreten sind, als er genommen hat, sonst als Auslöschung. Welches Ende es \
               wird, entscheiden auch Sie.",
        goals: &[(Goal::EndingsOpen, "Erklärung „Die zwei Enden“ geöffnet")],
        pauses: true,
    },
    Step {
        title: "Zugabe: Börse und Staat",
        text: "Betriebe gehören Aktionären, der Staat lebt von Steuern und Anleihen. In „Börse“ \
               kaufen Sie Anteile, in „Staat“ legen Sie Steuersatz und Rücklage fest. Der \
               Schritt ist freiwillig; überspringen Sie ihn, wenn Sie gleich spielen wollen.",
        goals: &[(Goal::FinanceOpen, "Fenster „Börse“ oder „Staat“ geöffnet")],
        pauses: true,
    },
];

/// Wie ein Schritt ausgegangen ist.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    #[default]
    Open,
    Done,
    Skipped,
}

impl Mark {
    fn sign(self) -> char {
        match self {
            Mark::Open => 'o',
            Mark::Done => 'e',
            Mark::Skipped => 'u',
        }
    }

    fn of_sign(sign: char) -> Self {
        match sign {
            'e' => Mark::Done,
            'u' => Mark::Skipped,
            _ => Mark::Open,
        }
    }
}

/// Befehle, nach denen ein Ziel fragt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sent {
    Research,
    Fleet,
    Proposal,
    Claim,
}

/// Wie die Oberfläche aussah, als der Schritt begann.
#[derive(Clone, Debug, PartialEq)]
struct Baseline {
    camera: (Vec2, f32),
    system: Option<SystemId>,
    day: u64,
    /// Auswahl des Preisdiagramms, sobald der Markt sie zum ersten Mal festgelegt hat.
    chart: Option<Vec<bool>>,
    /// Dossier, das die Analyse zuerst zeigte.
    dossier: Option<PolityId>,
    /// Hat der Spieler seit Beginn des Schritts etwas gewählt (auch dasselbe noch einmal)?
    picked: bool,
}

/// Was der Begleiter in einem Frame an Oberfläche und Partie abliest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub camera: (Vec2, f32),
    pub system: Option<SystemId>,
    /// In diesem Frame hat der Spieler auf der Karte oder in einer Tafel etwas gewählt.
    pub picked: bool,
    /// Die Welt, die die linke Tafel zeigt, gehört dem Spieler.
    pub own_world: bool,
    /// Die Welt, die die linke Tafel zeigt, gehört niemandem.
    pub free_world: bool,
    pub tab: LeftTab,
    pub chart: Vec<bool>,
    pub chains: bool,
    pub tech: bool,
    pub fleets: bool,
    pub diplomacy: bool,
    pub analysis: bool,
    pub dossier: Option<PolityId>,
    pub endings: bool,
    pub finance: bool,
    pub paused: bool,
    pub day: u64,
}

impl Baseline {
    fn of(seen: &Seen) -> Self {
        Self {
            camera: seen.camera,
            system: seen.system,
            day: seen.day,
            chart: None,
            dossier: None,
            picked: false,
        }
    }
}

/// Stand der Einführung: Teil des Zustands der Oberfläche.
#[derive(Clone, Debug, Default)]
pub struct TutorialUi {
    /// Läuft in dieser Partie eine Einführung?
    pub active: bool,
    /// Steht der Begleiter in der Tafel? Ausgeblendet holt ihn die Hilfe zurück.
    pub open: bool,
    pub marks: [Mark; STEPS.len()],
    /// Schritt, für den Ausgangslage und Pause schon gelten.
    entered: Option<usize>,
    baseline: Option<Baseline>,
    /// Ziele des laufenden Schritts, die erfüllt sind.
    ticked: Vec<Goal>,
    /// Befehle, die der Spieler seit Beginn der Einführung geschickt hat.
    sent: Vec<Sent>,
    /// Verbleibende Sekunden, die ein erfüllter Schritt noch abgehakt stehen bleibt.
    cheer: Option<f32>,
    /// „Einführung beenden“ wurde gedrückt; der Begleiter fragt nach.
    pub confirm_end: bool,
}

/// Bittet die Oberfläche, eine Einführung aufzunehmen, sobald die Partie steht: neu begonnen
/// oder aus einem Spielstand mit diesem Fortschritt.
#[derive(Resource, Clone, Debug)]
pub struct TutorialStart(pub String);

impl TutorialUi {
    /// Eine Einführung von vorn.
    pub fn fresh() -> Self {
        Self {
            active: true,
            open: true,
            ..default()
        }
    }

    /// Fortschritt, wie er im Spielstand steht: je Schritt ein Zeichen.
    pub fn from_marks(text: &str) -> Self {
        let mut tutorial = Self::fresh();
        for (mark, sign) in tutorial.marks.iter_mut().zip(text.chars()) {
            *mark = Mark::of_sign(sign);
        }
        tutorial
    }

    /// Fortschritt für den Spielstand; `None`, wenn keine Einführung läuft.
    pub fn marks_text(&self) -> Option<String> {
        self.active
            .then(|| self.marks.iter().map(|mark| mark.sign()).collect())
    }

    /// Der Schritt, der gerade an der Reihe ist; `None`, wenn alle hinter dem Spieler liegen.
    pub fn current(&self) -> Option<usize> {
        self.marks.iter().position(|mark| *mark == Mark::Open)
    }

    pub fn shown(&self) -> bool {
        self.active && self.open
    }

    /// Erfüllte Ziele des laufenden Schritts.
    pub fn ticked(&self, goal: Goal) -> bool {
        self.ticked.contains(&goal)
    }

    /// Ist der laufende Schritt erfüllt und wartet nur noch, bis der nächste kommt?
    pub fn cheering(&self) -> bool {
        self.cheer.is_some()
    }

    pub fn skip(&mut self) {
        if let Some(step) = self.current() {
            self.marks[step] = Mark::Skipped;
        }
    }

    pub fn end(&mut self) {
        *self = Self::default();
    }

    /// Merkt sich, welche Befehle der Spieler gegeben hat.
    pub fn note_command(&mut self, command: &SimCommand) {
        if !self.active {
            return;
        }
        let sent = match command {
            SimCommand::SetResearchTarget { .. } => Sent::Research,
            SimCommand::BuildShip { .. }
            | SimCommand::BuildClass { .. }
            | SimCommand::MoveFleet { .. } => Sent::Fleet,
            SimCommand::Propose { .. } => Sent::Proposal,
            SimCommand::ClaimPlanet { .. } => Sent::Claim,
            _ => return,
        };
        if !self.sent.contains(&sent) {
            self.sent.push(sent);
        }
    }

    fn met(&self, goal: Goal, seen: &Seen, base: &Baseline) -> bool {
        match goal {
            Goal::MapMoved => {
                let (at, scale) = base.camera;
                seen.camera.0.distance(at) > 40.0 * scale.max(0.1)
                    || (seen.camera.1 / scale.max(1e-6) - 1.0).abs() > 0.12
            }
            Goal::OtherSystem => seen.system.is_some() && seen.system != base.system,
            // Zu Beginn ist die Heimat schon gewählt: Es zählt erst, wenn der Spieler sie
            // selbst wählt.
            Goal::OwnWorld => base.picked && seen.tab == LeftTab::Overview && seen.own_world,
            Goal::MarketTab => seen.tab == LeftTab::Market && seen.system.is_some(),
            Goal::PriceChart => base
                .chart
                .as_ref()
                .is_some_and(|chart| *chart != seen.chart),
            Goal::ProductionTab => seen.tab == LeftTab::Production && seen.own_world,
            Goal::ChainsOpen => seen.chains,
            // Gleich in welchem Reiter: Der Knopf steht in der Übersicht, das sagt der Text.
            Goal::FreeWorld => seen.free_world,
            Goal::Colony => self.sent.contains(&Sent::Claim),
            Goal::TimeRuns => !seen.paused,
            Goal::DaysPassed => seen.day >= base.day + DAYS_TO_PASS,
            Goal::TechOpen => seen.tech,
            Goal::TechTarget => self.sent.contains(&Sent::Research),
            Goal::FleetsOpen => seen.fleets,
            Goal::FleetOrder => self.sent.contains(&Sent::Fleet),
            Goal::DiplomacyOpen => seen.diplomacy,
            Goal::Proposal => self.sent.contains(&Sent::Proposal),
            Goal::AnalysisOpen => seen.analysis,
            Goal::SecondDossier => {
                seen.analysis
                    && seen.dossier.is_some()
                    && base.dossier.is_some()
                    && seen.dossier != base.dossier
            }
            Goal::EndingsOpen => seen.endings,
            Goal::FinanceOpen => seen.finance,
        }
    }

    /// Liest einen Frame ab und hakt ab, was erfüllt ist. Gibt `true` zurück, wenn gerade
    /// ein Schritt begonnen hat, der die Zeit anhält.
    pub fn observe(&mut self, seen: &Seen, seconds: f32) -> bool {
        if !self.active {
            return false;
        }
        let Some(step) = self.current() else {
            return false;
        };
        let mut pause = false;
        let entering = self.entered != Some(step);
        if entering {
            self.entered = Some(step);
            self.baseline = None;
            self.ticked.clear();
            self.cheer = None;
            pause = STEPS[step].pauses;
        }
        let mut base = self.baseline.take().unwrap_or_else(|| Baseline::of(seen));
        if base.chart.is_none() && !seen.chart.is_empty() {
            base.chart = Some(seen.chart.clone());
        }
        if base.dossier.is_none() && seen.analysis {
            base.dossier = seen.dossier;
        }
        // Eine Wahl im Frame, in dem der Schritt beginnt, gehört noch zum vorigen.
        base.picked |= seen.picked && !entering;
        for (goal, _) in STEPS[step].goals {
            if !self.ticked.contains(goal) && self.met(*goal, seen, &base) {
                self.ticked.push(*goal);
            }
        }
        self.baseline = Some(base);
        if STEPS[step]
            .goals
            .iter()
            .all(|(goal, _)| self.ticked.contains(goal))
        {
            let left = self.cheer.unwrap_or(CHEER_SECONDS) - seconds;
            if left <= 0.0 && self.cheer.is_some() {
                self.marks[step] = Mark::Done;
                self.cheer = None;
                // Der nächste Schritt beginnt im selben Frame: Hält er die Zeit an, steht sie,
                // sobald er zu sehen ist.
                return self.observe(seen, 0.0) || (pause && self.open);
            } else {
                self.cheer = Some(left.max(0.0));
            }
        }
        // Ausgeblendet hält der Begleiter nichts an: Der Spieler sähe nicht, warum die Zeit
        // steht. Die Schritte haken sich trotzdem weiter ab.
        pause && self.open
    }
}

pub struct TutorialPlugin;

impl Plugin for TutorialPlugin {
    fn build(&self, app: &mut App) {
        // Nach `Update`: Dann hat die Karte einer neuen Partie ihre Kamera schon auf die
        // Heimat gestellt, und die Ausgangslage des ersten Schritts ist die, die der Spieler
        // sieht.
        app.add_systems(
            PostUpdate,
            track
                .run_if(in_state(AppState::InGame))
                .run_if(in_state(ViewState::Galaxy)),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn track(
    mut commands: Commands,
    start: Option<Res<TutorialStart>>,
    time: Res<Time<Real>>,
    mut ui_state: ResMut<UiState>,
    selection: Res<Selection>,
    camera: Single<(&Transform, &Projection), With<MapCamera>>,
    galaxy: Option<Res<Galaxy>>,
    config: Option<Res<SimConfig>>,
    clock: Option<Res<SimClock>>,
    mut speed: ResMut<SimSpeed>,
) {
    if let Some(start) = start {
        ui_state.tutorial = TutorialUi::from_marks(&start.0);
        commands.remove_resource::<TutorialStart>();
    }
    if !ui_state.tutorial.active {
        return;
    }
    let (Some(galaxy), Some(config), Some(clock)) = (galaxy, config, clock) else {
        return;
    };
    let (transform, projection) = *camera;
    let scale = match projection {
        Projection::Orthographic(ortho) => ortho.scale,
        _ => 1.0,
    };
    // Die Welt, die die linke Tafel zeigt.
    let shown = selection.system.and_then(|system| {
        let planets = &galaxy.system(system).planets;
        selection
            .planet
            .filter(|planet| planets.contains(planet))
            .or(planets.first().copied())
    });
    let own_world = shown.is_some_and(|planet| {
        config.player.is_some() && galaxy.planet(planet).owner == config.player
    });
    let free_world = shown.is_some_and(|planet| galaxy.planet(planet).owner.is_none());
    let seen = Seen {
        camera: (transform.translation.truncate(), scale),
        system: selection.system,
        picked: selection.is_changed(),
        own_world,
        free_world,
        tab: ui_state.tab,
        chart: ui_state.chart_goods.clone(),
        chains: ui_state.chains_open,
        tech: ui_state.tech_open,
        fleets: ui_state.fleets_open,
        diplomacy: ui_state.diplomacy.open,
        analysis: ui_state.diplomacy.analysis_open,
        dossier: ui_state.diplomacy.analysis_chosen,
        endings: ui_state.end.endings_open,
        finance: ui_state.exchange_open || ui_state.treasury_open,
        paused: speed.paused,
        day: clock.day(),
    };
    if ui_state.tutorial.observe(&seen, time.delta_secs()) {
        speed.paused = true;
    }
}

const DONE_COLOR: Color32 = Color32::from_rgb(120, 200, 130);
/// Ring eines übersprungenen Schritts: deutlich heller als die offenen Punkte.
const SKIPPED_COLOR: Color32 = Color32::from_rgb(160, 166, 178);

/// Der Begleiter, unten in der rechten Tafel.
pub fn guide(ui: &mut egui::Ui, tutorial: &mut TutorialUi) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(TITLE).strong().color(ACCENT));
        if let Some(step) = tutorial.current() {
            ui.label(detail(format!("Schritt {} von {}", step + 1, STEPS.len())).color(MUTED));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button(HIDE)
                .on_hover_text("Blendet den Begleiter aus. Die Hilfe (F1) zeigt ihn wieder.")
                .clicked()
            {
                tutorial.open = false;
            }
        });
    });
    progress(ui, tutorial);
    let Some(step) = tutorial.current() else {
        let done = tutorial
            .marks
            .iter()
            .filter(|mark| **mark == Mark::Done)
            .count();
        let headline = if done == STEPS.len() {
            "Geschafft: Sie kennen jetzt alle Teile des Spiels.".to_string()
        } else {
            format!(
                "Die Einführung ist zu Ende: {done} von {} Schritten erledigt.",
                STEPS.len()
            )
        };
        ui.add(egui::Label::new(RichText::new(headline).color(DONE_COLOR).strong()).wrap());
        ui.add(
            egui::Label::new(detail(
                "Die Partie geht als ganz gewöhnliche weiter. Die Hilfe (F1) nennt jederzeit \
                 die Tasten.",
            ))
            .wrap(),
        );
        if ui.button(CLOSE).clicked() {
            tutorial.end();
        }
        ui.add_space(4.0);
        return;
    };
    let current = &STEPS[step];
    ui.label(RichText::new(current.title).strong());
    ui.add(egui::Label::new(RichText::new(current.text).size(12.0)).wrap());
    ui.add_space(2.0);
    for (goal, label) in current.goals {
        let (sign, color) = if tutorial.ticked(*goal) {
            ("✔", DONE_COLOR)
        } else {
            ("○", ACCENT)
        };
        ui.add(egui::Label::new(RichText::new(format!("{sign} {label}")).color(color)).wrap());
    }
    if tutorial.confirm_end {
        end_question(ui, tutorial);
        ui.add_space(4.0);
        return;
    }
    ui.horizontal(|ui| {
        // Beide Knöpfe behalten ihren Platz, auch während „Geschafft!“ steht: Ein Klick auf
        // „Überspringen“ im Augenblick, in dem ein Schritt erfüllt ist, trifft nie „Beenden“.
        let slot = egui::vec2(SKIP_WIDTH, ui.spacing().interact_size.y);
        if tutorial.cheering() {
            ui.add_sized(
                slot,
                egui::Label::new(RichText::new("Geschafft!").color(DONE_COLOR).strong()),
            );
        } else if ui
            .add_sized(slot, egui::Button::new(SKIP).small())
            .on_hover_text("Lässt diesen Schritt aus und geht zum nächsten.")
            .clicked()
        {
            tutorial.skip();
        }
        if ui
            .small_button(END)
            .on_hover_text(
                "Beendet die Einführung nach einer Rückfrage. Die Partie läuft als gewöhnliche \
                 weiter; eine neue Einführung beginnt im Hauptmenü.",
            )
            .clicked()
        {
            tutorial.confirm_end = true;
        }
    });
    ui.add_space(4.0);
}

/// Breite des Platzes für „Überspringen“ und „Geschafft!“.
const SKIP_WIDTH: f32 = 96.0;

/// Rückfrage, ehe die Einführung endet: Zurück geht es nur mit einer neuen Partie.
fn end_question(ui: &mut egui::Ui, tutorial: &mut TutorialUi) {
    ui.add(egui::Label::new(RichText::new(END_ASK).strong().color(ACCENT)).wrap());
    ui.add(
        egui::Label::new(detail(
            "Der Begleiter kommt in dieser Partie nicht zurück. „Ausblenden“ nimmt ihn nur \
             aus der Tafel.",
        ))
        .wrap(),
    );
    ui.horizontal(|ui| {
        if ui.small_button(END_YES).clicked() {
            tutorial.end();
        }
        if ui.small_button(END_NO).clicked() {
            tutorial.confirm_end = false;
        }
    });
}

/// Je Schritt ein Punkt: grün erledigt, gelb an der Reihe, dunkel noch offen; ein
/// übersprungener Schritt ist ein heller grauer Ring.
fn progress(ui: &mut egui::Ui, tutorial: &TutorialUi) {
    let current = tutorial.current();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for (index, (mark, step)) in tutorial.marks.iter().zip(&STEPS).enumerate() {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            match mark {
                Mark::Skipped => {
                    ui.painter().circle_stroke(
                        rect.center(),
                        3.5,
                        egui::Stroke::new(1.5, SKIPPED_COLOR),
                    );
                }
                _ => {
                    let color = match mark {
                        Mark::Done => DONE_COLOR,
                        Mark::Open if current == Some(index) => ACCENT,
                        _ => Color32::from_rgb(55, 60, 72),
                    };
                    ui.painter().circle_filled(rect.center(), 4.0, color);
                }
            }
            let state = match mark {
                Mark::Done => "erledigt",
                Mark::Skipped => "übersprungen",
                Mark::Open if current == Some(index) => "an der Reihe",
                Mark::Open => "noch offen",
            };
            response.on_hover_text(format!("{}. {} · {state}", index + 1, step.title));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen() -> Seen {
        Seen {
            camera: (Vec2::new(10.0, 20.0), 1.0),
            system: Some(SystemId(3)),
            paused: true,
            ..default()
        }
    }

    /// Lässt Frames vergehen, bis der Schritt abgehakt ist (höchstens drei Sekunden).
    fn settle(tutorial: &mut TutorialUi, seen: &Seen) {
        for _ in 0..150 {
            tutorial.observe(seen, 0.02);
        }
    }

    #[test]
    fn a_step_ticks_off_only_when_its_goals_are_met_and_then_after_a_moment() {
        let mut tutorial = TutorialUi::fresh();
        let mut now = seen();
        assert!(
            tutorial.observe(&now, 0.02),
            "der erste Schritt hält die Zeit an"
        );
        settle(&mut tutorial, &now);
        assert_eq!(tutorial.current(), Some(0), "nichts getan, nichts abgehakt");
        now.camera.0.x += 200.0;
        tutorial.observe(&now, 0.02);
        assert!(tutorial.ticked(Goal::MapMoved));
        assert!(!tutorial.ticked(Goal::OtherSystem));
        now.system = Some(SystemId(4));
        tutorial.observe(&now, 0.02);
        assert!(tutorial.cheering());
        assert_eq!(
            tutorial.current(),
            Some(0),
            "der erfüllte Schritt bleibt kurz stehen"
        );
        settle(&mut tutorial, &now);
        assert_eq!(tutorial.current(), Some(1));
        assert_eq!(tutorial.marks[0], Mark::Done);
    }

    #[test]
    fn the_home_world_counts_only_once_the_player_chooses_it_himself() {
        let mut tutorial = TutorialUi::fresh();
        tutorial.marks[0] = Mark::Skipped;
        let mut now = seen();
        now.own_world = true;
        // Die Wahl beim Start der Partie gehört nicht zum Schritt.
        now.picked = true;
        tutorial.observe(&now, 0.02);
        now.picked = false;
        settle(&mut tutorial, &now);
        assert_eq!(tutorial.current(), Some(1), "die Heimat war schon gewählt");
        now.picked = true;
        tutorial.observe(&now, 0.02);
        now.picked = false;
        settle(&mut tutorial, &now);
        assert_eq!(
            tutorial.marks[1],
            Mark::Done,
            "ein Klick auf die eigene Welt genügt"
        );
    }

    #[test]
    fn commands_count_from_the_start_of_the_tutorial() {
        let mut tutorial = TutorialUi::fresh();
        tutorial.note_command(&SimCommand::SetResearchTarget { tech: Some(1) });
        for step in 0..6 {
            tutorial.marks[step] = Mark::Skipped;
        }
        let mut now = seen();
        now.tech = true;
        settle(&mut tutorial, &now);
        assert_eq!(tutorial.marks[6], Mark::Done);
        // Ohne laufende Einführung merkt sie sich nichts.
        let mut idle = TutorialUi::default();
        idle.note_command(&SimCommand::SetResearchTarget { tech: Some(1) });
        assert!(idle.sent.is_empty());
    }

    #[test]
    fn the_progress_survives_a_save() {
        let mut tutorial = TutorialUi::fresh();
        tutorial.marks[0] = Mark::Done;
        tutorial.marks[1] = Mark::Skipped;
        let text = tutorial.marks_text().expect("läuft");
        assert_eq!(text, "euoooooooooo");
        let back = TutorialUi::from_marks(&text);
        assert_eq!(back.marks, tutorial.marks);
        assert!(back.shown());
        assert_eq!(back.current(), Some(2));
        assert_eq!(TutorialUi::default().marks_text(), None);
    }

    #[test]
    fn the_time_step_lets_time_run_and_the_next_one_stops_it() {
        let mut tutorial = TutorialUi::fresh();
        for step in 0..5 {
            tutorial.marks[step] = Mark::Skipped;
        }
        let mut now = seen();
        now.day = 10;
        assert!(!tutorial.observe(&now, 0.02), "„Die Zeit“ hält nichts an");
        now.paused = false;
        now.day = 14;
        settle(&mut tutorial, &now);
        assert_eq!(tutorial.current(), Some(5), "erst vier Tage");
        now.day = 15;
        for _ in 0..150 {
            if tutorial.observe(&now, 0.02) {
                break;
            }
        }
        assert_eq!(tutorial.current(), Some(6), "Forschung ist an der Reihe");
    }

    /// Ausgeblendet hält der Begleiter die Zeit nie an; seine Schritte gehen trotzdem weiter.
    #[test]
    fn a_hidden_guide_never_stops_the_time() {
        let mut tutorial = TutorialUi::fresh();
        for step in 0..5 {
            tutorial.marks[step] = Mark::Skipped;
        }
        tutorial.open = false;
        let mut now = seen();
        now.day = 10;
        tutorial.observe(&now, 0.02);
        now.paused = false;
        now.day = 15;
        let mut paused = false;
        for _ in 0..150 {
            paused |= tutorial.observe(&now, 0.02);
        }
        assert_eq!(tutorial.current(), Some(6), "„Die Zeit“ ist erledigt");
        assert!(!paused, "„Forschung“ begann, ohne die Zeit anzuhalten");
        // Wieder eingeblendet hält der nächste Schritt, der es will, sie wieder an.
        tutorial.open = true;
        now.tech = true;
        tutorial.note_command(&SimCommand::SetResearchTarget { tech: Some(1) });
        let mut paused = false;
        for _ in 0..150 {
            paused |= tutorial.observe(&now, 0.02);
        }
        assert_eq!(tutorial.current(), Some(7));
        assert!(paused, "„Flotten“ hält die Zeit an");
    }

    #[test]
    fn the_colony_step_wants_a_free_world_and_a_founding() {
        let mut tutorial = TutorialUi::fresh();
        for step in 0..4 {
            tutorial.marks[step] = Mark::Skipped;
        }
        assert_eq!(STEPS[4].title, "Eine neue Welt");
        let mut now = seen();
        now.free_world = true;
        settle(&mut tutorial, &now);
        assert!(tutorial.ticked(Goal::FreeWorld));
        assert_eq!(tutorial.current(), Some(4), "gegründet ist noch nichts");
        tutorial.note_command(&SimCommand::ClaimPlanet {
            planet: sim::ids::PlanetId(7),
        });
        settle(&mut tutorial, &now);
        assert_eq!(tutorial.marks[4], Mark::Done);
    }

    #[test]
    fn every_step_explains_itself_in_two_to_four_sentences() {
        for step in &STEPS {
            let sentences = step.text.matches(['.', '!', '?']).count();
            assert!(
                (2..=4).contains(&sentences),
                "„{}“: {sentences} Sätze",
                step.title
            );
            assert!(!step.goals.is_empty() && step.goals.len() <= 2);
        }
    }

    /// Der Seed der Einführung beginnt ruhig: keine fremde Hauptwelt in der Nähe, Platz zum
    /// Wachsen, Handel mit allen möglich.
    #[test]
    fn the_tutorial_seed_starts_calm() {
        use sim::harness::Headless;
        let data = sim::GameData::load_workspace().expect("Spieldaten");
        let me = PolityId(0);
        let sim = Headless::new(
            data.clone(),
            SimConfig {
                seed: SEED,
                player: Some(me),
            },
        );
        let galaxy = sim.galaxy();
        let polities = sim.polities();
        let home = galaxy
            .planet(polities.get(me).capital.expect("Hauptwelt"))
            .system;
        let mut jumps = vec![u32::MAX; galaxy.systems.len()];
        jumps[home.index()] = 0;
        let mut queue = std::collections::VecDeque::from([home]);
        while let Some(system) = queue.pop_front() {
            for neighbor in galaxy.neighbors(system) {
                if jumps[neighbor.system.index()] == u32::MAX {
                    jumps[neighbor.system.index()] = jumps[system.index()] + 1;
                    queue.push_back(neighbor.system);
                }
            }
        }
        let nearest = polities
            .list
            .iter()
            .filter(|polity| polity.id != me)
            .filter_map(|polity| polity.capital)
            .map(|capital| jumps[galaxy.planet(capital).system.index()])
            .min()
            .expect("Nachbarn");
        assert!(
            nearest >= 4,
            "nächste fremde Hauptwelt {nearest} Sprünge entfernt"
        );
        let room = galaxy
            .planets
            .iter()
            .filter(|planet| {
                planet.owner.is_none()
                    && jumps[planet.system.index()] <= 2
                    && planet.habitability >= 0.4
            })
            .count();
        assert!(
            room >= 4,
            "{room} gut bewohnbare freie Welten in zwei Sprüngen"
        );
    }
}
