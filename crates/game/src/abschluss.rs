//! Abschlussprüfung: Eine ganze Partie, wie ein Mensch sie spielt. Vom Hauptmenü in die
//! Einführung, ein paar Schritte mit ihr, beenden; eine neue Partie mit Kolonie und allen
//! großen Fenstern; unter eigenem Namen speichern, weiterspielen, laden und vergleichen;
//! einen Stand kurz vor dem Ende laden, bis zum Endbild spulen und zurück ins Hauptmenü.
//! Alles mit Klicks und Tasten auf das, was gerade gezeichnet ist.
//!
//! Nebenbei sammelt der Test, was einem Menschen auffiele: Fenster, die über den Rand
//! ragen, englische Wörter oder Reste von Programmausgaben in der Oberfläche. Er gibt sie
//! am Ende aus. Was davon ein bestätigter Befund ist, steht unten als eigener Test mit
//! `#[ignore = "Befund …"]`.

use crate::map::{MapCamera, Selection};
use crate::state::AppState;
use crate::testing::TestGame;
use crate::time_control::SimSpeed;
use crate::tutorial::{self, Mark};
use crate::ui::{UiState, analysis, diplomacy, endgame, fleets, saves, tech};
use bevy::prelude::*;
use bevy_egui::egui::accesskit::Role;
use bevy_egui::{EguiOutput, PrimaryEguiContext};
use sim::clock::{DAYS_PER_MONTH, SimClock, TICKS_PER_DAY};
use sim::command::{CommandLog, CommandOutcome, SimCommand};
use sim::endgame::{Endgame, Ending, Path};
use sim::galaxy::Galaxy;
use sim::ids::{PlanetId, PolityId, SystemId};
use sim::state::{SAVE_FORMAT, SaveGame, SimConfig, SimState};

/// Name, unter dem der Spieler speichert.
const SAVE_NAME: &str = "Abschluss Probe";
/// Wörter, die in einer deutschen Oberfläche nichts zu suchen haben, und Reste von
/// Programmausgaben (`Some(`, `PolityId(` …).
const FOREIGN: [&str; 24] = [
    "Save", "Load", "Loading", "Error", "Cancel", "Close", "Settings", "Quit", "Resume", "Delete",
    "Fleet", "Research", "Market", "Yes", "None", "true", "false", "NaN", "inf", "Some(", "Id(",
    "TODO", "{", "}",
];

/// Was einem Menschen beim Spielen auffällt, ohne dass das Spiel stehen bleibt.
/// Jede Beobachtung steht einmal da, beim ersten Ort, an dem sie auffiel.
#[derive(Default)]
struct Observations {
    keys: Vec<String>,
    notes: Vec<String>,
}

impl Observations {
    fn note(&mut self, text: String) {
        self.note_once(text.clone(), text);
    }

    fn note_once(&mut self, key: String, text: String) {
        if !self.keys.contains(&key) {
            eprintln!("BEOBACHTUNG: {text}");
            self.keys.push(key);
            self.notes.push(text);
        }
    }
}

/// Alle Texte der Oberfläche (Beschriftungen und Werte) aus dem Baum für Vorleseprogramme.
fn all_texts(game: &mut TestGame) -> Vec<(Role, String)> {
    let world = game.world_mut();
    let Ok(output) = world
        .query_filtered::<&EguiOutput, With<PrimaryEguiContext>>()
        .single(world)
    else {
        return Vec::new();
    };
    let Some(tree) = output.platform_output.accesskit_update.as_ref() else {
        return Vec::new();
    };
    tree.nodes
        .iter()
        .flat_map(|(_, node)| {
            [node.label(), node.value()]
                .into_iter()
                .flatten()
                .map(|text| (node.role(), text.to_string()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Sieht die Oberfläche durch wie ein Mensch: fremde Wörter, Fenster über dem Rand.
fn look_around(game: &mut TestGame, seen: &mut Observations, place: &str, windows: &[&str]) {
    for (role, text) in all_texts(game) {
        for word in FOREIGN {
            let hit = if word.chars().all(char::is_alphabetic) {
                text.split(|sign: char| !sign.is_alphanumeric())
                    .any(|part| part == word)
            } else {
                text.contains(word)
            };
            if hit {
                seen.note_once(
                    format!("{role:?} {text}"),
                    format!("{place} (zuerst): „{word}“ in {role:?} „{text}“"),
                );
            }
        }
    }
    let size = {
        let world = game.world_mut();
        world
            .query_filtered::<&Window, With<bevy::window::PrimaryWindow>>()
            .single(world)
            .expect("Hauptfenster")
            .size()
    };
    for title in windows {
        match game.window_rect(title) {
            None => seen.note(format!("{place}: Fenster „{title}“ nicht zu sehen")),
            Some(rect) => {
                if rect.left() < -0.5
                    || rect.top() < -0.5
                    || rect.right() > size.x + 0.5
                    || rect.bottom() > size.y + 0.5
                {
                    seen.note(format!(
                        "{place}: Fenster „{title}“ {rect:?} ragt über den Rand von {size}"
                    ));
                }
            }
        }
    }
}

fn me(game: &TestGame) -> PolityId {
    game.resource::<SimConfig>().player.expect("Spieler")
}

fn tick(game: &TestGame) -> u64 {
    game.resource::<SimClock>().tick
}

/// Stelle des Fensters, an der ein System der Karte liegt.
fn system_on_screen(game: &mut TestGame, system: SystemId) -> Vec2 {
    let pos = Vec2::from(game.resource::<Galaxy>().system(system).pos);
    let world = game.world_mut();
    let (camera, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<MapCamera>>()
        .single(world)
        .expect("Kartenkamera");
    camera
        .world_to_viewport(transform, pos.extend(0.0))
        .expect("im Bild")
}

/// Liegt die Stelle frei auf der Karte, nicht unter einer Tafel?
fn in_the_open(at: Vec2) -> bool {
    at.x > 470.0 && at.x < 1150.0 && at.y > 80.0 && at.y < 720.0
}

fn tutorial_step(game: &TestGame) -> Option<usize> {
    game.resource::<UiState>().tutorial.current()
}

/// Wartet, bis der Begleiter beim Schritt `next` steht, und prüft die früheren.
fn wait_for_step(game: &mut TestGame, next: usize) {
    for _ in 0..400 {
        if tutorial_step(game) == Some(next) {
            break;
        }
        game.frames(1);
    }
    assert_eq!(tutorial_step(game), Some(next), "der Begleiter geht weiter");
    let marks = game.resource::<UiState>().tutorial.marks;
    assert!(
        marks[..next].iter().all(|mark| *mark == Mark::Done),
        "alles bis hier ist wirklich erledigt: {marks:?}"
    );
    assert!(
        game.text(tutorial::STEPS[next].title).is_some(),
        "der Begleiter zeigt „{}“",
        tutorial::STEPS[next].title
    );
}

/// Eine Technologie, die der Spieler jetzt erforschen kann und die nicht schon sein Ziel
/// ist: Nummer und Name.
fn open_technology(game: &TestGame) -> (u16, String) {
    let data = game.resource::<sim::GameData>();
    let research = game.resource::<sim::tech::Research>();
    let player = me(game);
    let target = research.get(player).and_then(|entry| entry.target);
    let tech = research
        .available(data, player)
        .into_iter()
        .find(|tech| Some(*tech) != target)
        .expect("eine erforschbare Technologie");
    (tech, data.techs[tech as usize].name.clone())
}

/// Eine freie Welt, die der Spieler jetzt besiedeln darf, deren System frei im Bild liegt.
fn free_world_in_view(game: &mut TestGame) -> PlanetId {
    let player = me(game);
    let home = game.resource::<Selection>().system;
    let galaxy = game.resource::<Galaxy>().clone();
    let polities = game.resource::<sim::polity::Polities>().clone();
    let balance = game
        .resource::<sim::GameData>()
        .balance
        .colonization
        .clone();
    let treasury = game.resource::<sim::economy::Economy>().treasury(player);
    let day = game.resource::<SimClock>().day();
    let mut free: Vec<_> = galaxy
        .planets
        .iter()
        .filter(|planet| {
            sim::polity::can_claim(
                &galaxy, &polities, &balance, treasury, player, planet.id, day,
            )
            .is_ok()
        })
        .map(|planet| (Some(planet.system) != home, planet.id))
        .collect();
    free.sort();
    free.into_iter()
        .map(|(_, planet)| planet)
        .find(|planet| in_the_open(system_on_screen(game, galaxy.planet(*planet).system)))
        .expect("eine freie Welt in Reichweite, frei im Bild")
}

/// Hat der Spieler diesen Befehl gegeben, und ist er angekommen?
fn applied(game: &TestGame, wanted: impl Fn(&SimCommand) -> bool) -> bool {
    let player = me(game);
    game.resource::<CommandLog>().entries.iter().any(|entry| {
        entry.polity == player && wanted(&entry.command) && entry.outcome == CommandOutcome::Applied
    })
}

/// Wie gegeben, gleich mit welchem Ausgang (für Befehle, die der Kern ablehnen darf).
fn issued(game: &TestGame, wanted: impl Fn(&SimCommand) -> bool) -> Option<CommandOutcome> {
    let player = me(game);
    game.resource::<CommandLog>()
        .entries
        .iter()
        .rev()
        .find(|entry| entry.polity == player && wanted(&entry.command))
        .map(|entry| entry.outcome.clone())
}

/// Lässt die Zeit `frames` Frames laufen (Leertaste hin und zurück).
fn let_time_run(game: &mut TestGame, frames: usize) {
    assert!(game.resource::<SimSpeed>().paused, "vorher steht die Zeit");
    game.key(KeyCode::Space);
    game.frames(frames);
    game.key(KeyCode::Space);
    game.frames(2);
    assert!(game.resource::<SimSpeed>().paused);
}

/// Schließt ein Fenster über seinen Knopf in der Kopfleiste und wartet das Ausblenden ab.
fn close_by_toggle(game: &mut TestGame, toggle: &str, title: &str) {
    game.click_on(toggle);
    game.frames(10);
    assert!(game.window_rect(title).is_none(), "„{title}“ ist zu");
}

/// Stand der Partie, den Speichern und Laden erhalten müssen.
#[derive(Debug, PartialEq)]
struct Snapshot {
    tick: u64,
    date: String,
    treasury: sim::economy::Money,
    planets: Vec<PlanetId>,
}

fn snapshot(game: &TestGame) -> Snapshot {
    let player = me(game);
    let mut planets: Vec<PlanetId> = game
        .resource::<Galaxy>()
        .planets_of(player)
        .map(|planet| planet.id)
        .collect();
    planets.sort();
    Snapshot {
        tick: tick(game),
        date: game.resource::<SimClock>().date().to_string(),
        treasury: game.resource::<sim::economy::Economy>().treasury(player),
        planets,
    }
}

/// Eine Partie (Seed 3, Spieler 0) zwei Tage vor dem ersten Monatswechsel, in der sich
/// alle anderen dem Spieler gewollt unterstellt haben: Beim Monatswechsel bleibt ein
/// Souverän, die Metamorphose. Nach dem Vorbild der Tests in `ui/endgame.rs`.
fn state_before_metamorphosis(data: &sim::GameData) -> SimState {
    let me = PolityId(0);
    let mut state = SimState::generate(
        data,
        SimConfig {
            seed: 3,
            player: Some(me),
        },
    );
    state.galaxy.rebuild_index();
    state.clock = SimClock {
        tick: (DAYS_PER_MONTH - 2) * TICKS_PER_DAY,
    };
    let others: Vec<PolityId> = state
        .polities
        .alive()
        .map(|polity| polity.id)
        .filter(|id| *id != me)
        .collect();
    for other in others {
        state.diplomacy.standing[other.index()] = sim::diplomacy::Standing {
            overlord: Some(me),
            voluntary: true,
            since_day: 0,
        };
        let planets: Vec<(PlanetId, f64)> = state
            .galaxy
            .planets_of(other)
            .map(|planet| (planet.id, planet.population))
            .collect();
        for (planet, people) in planets {
            state.endgame.tag(planet, Path::Joined, people, 0.2);
        }
    }
    state
}

#[test]
fn a_whole_game_from_the_main_menu_to_the_end_and_back() {
    let mut seen = Observations::default();
    let mut game = TestGame::start("");
    assert_eq!(game.state(), AppState::MainMenu);
    look_around(&mut game, &mut seen, "Hauptmenü", &["hauptmenue"]);

    // --- (1) Einführung: starten und drei Schritte wirklich erledigen ---
    game.click_on(tutorial::TITLE);
    game.frames(4);
    assert_eq!(game.state(), AppState::InGame);
    assert_eq!(game.resource::<SimConfig>().seed, tutorial::SEED);
    assert!(game.resource::<UiState>().tutorial.shown());
    let player = me(&game);
    let home = game.resource::<Selection>().system.expect("Heimat gewählt");

    // 1 Die Karte: verschieben, dann ein anderes System anklicken.
    wait_for_step(&mut game, 0);
    look_around(&mut game, &mut seen, "Einführung, Schritt 1", &[]);
    game.drag(
        MouseButton::Right,
        Vec2::new(800.0, 400.0),
        Vec2::new(-60.0, 30.0),
    );
    game.frames(3);
    let other = {
        let ids: Vec<SystemId> = game
            .resource::<Galaxy>()
            .systems
            .iter()
            .map(|system| system.id)
            .filter(|id| *id != home)
            .collect();
        ids.into_iter()
            .find(|id| in_the_open(system_on_screen(&mut game, *id)))
            .expect("ein anderes System frei im Bild")
    };
    let at = system_on_screen(&mut game, other);
    game.click(at);
    assert_eq!(game.resource::<Selection>().system, Some(other));

    // 2 Die eigene Welt: zurück zur Heimat, die Hauptwelt in der Liste wählen.
    wait_for_step(&mut game, 1);
    let at = system_on_screen(&mut game, home);
    game.click(at);
    let capital = game
        .resource::<sim::polity::Polities>()
        .get(player)
        .capital
        .expect("Hauptwelt");
    let capital_name = game.resource::<Galaxy>().planet(capital).name.clone();
    game.click_on(&capital_name);
    assert_eq!(game.resource::<Selection>().planet, Some(capital));

    // 3 Der Markt: Reiter öffnen, ein Gut ins Diagramm nehmen.
    wait_for_step(&mut game, 2);
    game.click_on("Markt");
    let good = game.resource::<sim::GameData>().goods[0].name.clone();
    let at = game
        .checkbox(&format!("{}: {good}", crate::ui::economy::CHART))
        .expect("Ankreuzfeld des Diagramms");
    game.click(at);
    wait_for_step(&mut game, 3);
    look_around(&mut game, &mut seen, "Einführung, Schritt 4", &[]);

    // --- (2) Einführung beenden: Rückfrage, „Ja“ ---
    // Im ersten Frame eines neuen Schritts steht der Begleiter noch um eine Zeile höher
    // (egui misst die neue Tafel erst nach); ein Mensch klickt nicht so schnell.
    game.frames(3);
    game.click_on(tutorial::END);
    game.frames(2);
    assert!(game.text(tutorial::END_ASK).is_some(), "Rückfrage steht");
    game.click_on(tutorial::END_YES);
    game.frames(3);
    assert!(!game.resource::<UiState>().tutorial.active);
    assert!(game.button(tutorial::SKIP).is_none());
    assert!(game.text(tutorial::STEPS[3].title).is_none());

    // --- (3) Neue Partie: übers Menü ins Hauptmenü, beginnen, Zeit laufen lassen ---
    game.key(KeyCode::Escape);
    game.frames(2);
    look_around(&mut game, &mut seen, "Pausenmenü (Einführung)", &["Menü"]);
    game.click_on("Zum Hauptmenü");
    game.frames(4);
    assert_eq!(game.state(), AppState::MainMenu);
    game.click_on("Neue Partie");
    game.frames(4);
    assert_eq!(game.state(), AppState::InGame);
    assert!(!game.resource::<UiState>().tutorial.active);
    let player = me(&game);
    assert!(
        game.resource::<SimSpeed>().paused,
        "eine Partie beginnt angehalten"
    );
    let started = tick(&game);
    let_time_run(&mut game, 40);
    assert!(tick(&game) > started, "die Zeit läuft");
    look_around(&mut game, &mut seen, "Karte", &[]);

    // Eine Kolonie gründen: System anklicken, Welt wählen, Knopf in der Übersicht.
    let colony = free_world_in_view(&mut game);
    let (colony_system, colony_name) = {
        let planet = game.resource::<Galaxy>().planet(colony).clone();
        (planet.system, planet.name)
    };
    let at = system_on_screen(&mut game, colony_system);
    game.click(at);
    assert_eq!(game.resource::<Selection>().system, Some(colony_system));
    if game.button(&colony_name).is_none() {
        // Der Reiter der rechten Tafel stammt noch aus der Einführung („Markt“); dort steht
        // keine Liste der Welten. Ein Mensch schaltet auf „Übersicht“.
        seen.note(format!(
            "Neue Partie: Reiter der Welt-Tafel aus der vorigen Partie übernommen, Liste der \
             Welten von {} nicht zu sehen, erst nach „Übersicht“",
            game.resource::<Galaxy>().system(colony_system).name
        ));
        game.click_on("Übersicht");
    }
    game.click_on(&colony_name);
    assert_eq!(game.resource::<Selection>().planet, Some(colony));
    if game.button("Kolonie gründen").is_none() {
        game.click_on("Übersicht");
    }
    look_around(&mut game, &mut seen, "Welt vor der Gründung", &[]);
    game.click_on("Kolonie gründen");
    let_time_run(&mut game, 10);
    assert!(applied(&game, |command| matches!(
        command,
        SimCommand::ClaimPlanet { .. }
    )));
    assert_eq!(game.resource::<Galaxy>().planet(colony).owner, Some(player));

    // Die Fenster im kleinen Fenster (1280 × 720): Dort fällt am ehesten auf, was über den
    // Rand ragt.
    game.resize(Vec2::new(1280.0, 720.0));
    game.frames(4);

    // Forschung: ein Ziel festlegen.
    game.click_on(tech::TITLE);
    game.frames(3);
    look_around(&mut game, &mut seen, "Forschung", &[tech::TITLE]);
    let (technology, name) = open_technology(&game);
    game.click_on(&format!("{}: {name}", tech::RESEARCH));
    game.frames(3);
    close_by_toggle(&mut game, tech::TITLE, tech::TITLE);

    // Flotten: in der Werft ein Schiff bestellen.
    game.click_on(fleets::TITLE);
    game.frames(3);
    look_around(&mut game, &mut seen, "Flotten", &[fleets::TITLE]);
    game.click_on(fleets::TAB_YARDS);
    let design = {
        let data = game.resource::<sim::GameData>();
        let design = data.design_index("dolch").expect("Entwurf");
        data.designs[design as usize].name.clone()
    };
    look_around(&mut game, &mut seen, "Flotten, Werften", &[fleets::TITLE]);
    game.click_on(&format!("{}: {design}", fleets::ORDER));
    game.frames(3);
    game.click_on(fleets::TAB_FLEETS);
    close_by_toggle(&mut game, fleets::TITLE, fleets::TITLE);

    // Diplomatie: eine Gemeinschaft aus der Liste rechts, Handel vorschlagen.
    let partner = {
        let polities = game.resource::<sim::polity::Polities>();
        polities
            .list
            .iter()
            .find(|polity| polity.id != player && polity.alive)
            .map(|polity| (polity.id, polity.name.clone()))
            .expect("eine andere Gemeinschaft")
    };
    game.click_on(&format!("{}: {}", diplomacy::TITLE, partner.1));
    game.frames(3);
    assert_eq!(game.resource::<UiState>().diplomacy.chosen, Some(partner.0));
    look_around(&mut game, &mut seen, "Diplomatie", &[diplomacy::TITLE]);
    game.click_on(&format!("{}: Handel", diplomacy::PROPOSE));
    game.frames(3);
    game.key(KeyCode::F2);
    game.frames(10);
    assert!(game.window_rect(diplomacy::TITLE).is_none());

    // Analyse: das Dossier einer zweiten Gemeinschaft ansehen.
    game.click_on(analysis::TITLE);
    game.frames(3);
    look_around(&mut game, &mut seen, "Analyse", &[analysis::TITLE]);
    let first = game.resource::<UiState>().diplomacy.analysis_chosen;
    let second = {
        let polities = game.resource::<sim::polity::Polities>();
        polities
            .list
            .iter()
            .find(|polity| polity.id != player && Some(polity.id) != first && polity.alive)
            .map(|polity| (polity.id, polity.name.clone()))
            .expect("eine zweite Gemeinschaft")
    };
    game.click_on(&second.1);
    game.frames(2);
    assert_eq!(
        game.resource::<UiState>().diplomacy.analysis_chosen,
        Some(second.0)
    );
    close_by_toggle(&mut game, analysis::TITLE, analysis::TITLE);

    // Börse: alle Gemeinschaften zeigen, einen eigenen Betrieb wählen, Anteile kaufen.
    game.click_on("Börse");
    game.frames(3);
    look_around(&mut game, &mut seen, "Börse", &["Börse"]);
    // Ein Eintrag der Kursliste (dort stehen erst die eigenen Betriebe).
    let names: Vec<String> = {
        let finance = game.resource::<sim::finance::Finance>();
        let galaxy = game.resource::<Galaxy>();
        let logistics = game.resource::<sim::logistics::Logistics>();
        finance
            .issuers
            .keys()
            .map(|id| sim::finance::issuer_name(galaxy, logistics, *id))
            .collect()
    };
    let first_issuer = names
        .into_iter()
        .find(|name| game.button(name).is_some())
        .expect("ein Betrieb in der Kursliste");
    game.click_on(&first_issuer);
    game.frames(2);
    assert!(
        game.resource::<UiState>().issuer.is_some(),
        "Emittent gewählt"
    );
    look_around(&mut game, &mut seen, "Börse mit Emittent", &["Börse"]);
    game.click_on("Kaufen");
    let_time_run(&mut game, 6);
    assert!(
        issued(&game, |command| matches!(
            command,
            SimCommand::BuyShares { .. }
        ))
        .is_some(),
        "der Kauf ist beim Kern angekommen"
    );
    close_by_toggle(&mut game, "Börse", "Börse");

    // Staat: Haushalt ansehen, eine Anleihe ausgeben.
    game.click_on("Staat");
    game.frames(3);
    look_around(&mut game, &mut seen, "Staat", &["Staatsfinanzen"]);
    assert!(game.text(crate::ui::budget::HEADING).is_some());
    let at = game.button("Ausgeben").expect("Knopf „Ausgeben“");
    let rect = game.window_rect("Staatsfinanzen").expect("Fenster");
    if !rect.contains(bevy_egui::egui::pos2(at.x, at.y)) {
        // Der Knopf liegt weiter unten im rollenden Fenster: hinrollen.
        game.scroll(Vec2::new(rect.center().x, rect.center().y), -30.0);
    }
    let at = game.button("Ausgeben").expect("Knopf „Ausgeben“");
    game.click(at);
    let_time_run(&mut game, 6);
    assert!(
        issued(&game, |command| matches!(
            command,
            SimCommand::IssueBonds { .. }
        ))
        .is_some(),
        "die Anleihe ist beim Kern angekommen"
    );
    close_by_toggle(&mut game, "Staat", "Staatsfinanzen");
    game.resize(crate::testing::WINDOW);
    game.frames(4);

    // Die Befehle aus den Fenstern sind in der Partie angekommen.
    let_time_run(&mut game, 20);
    let research = game
        .resource::<sim::tech::Research>()
        .get(player)
        .expect("Forschung");
    assert_eq!(research.target, Some(technology), "Forschungsziel {name}");
    assert!(applied(&game, |command| matches!(
        command,
        SimCommand::BuildShip { .. }
    )));
    assert!(applied(&game, |command| matches!(
        command,
        SimCommand::Propose { .. }
    )));

    // --- (4) Über das Pausenmenü unter eigenem Namen speichern ---
    game.key(KeyCode::Escape);
    game.frames(2);
    look_around(&mut game, &mut seen, "Pausenmenü", &["Menü"]);
    game.click_on(crate::ui::panels::SAVE_MENU);
    game.frames(2);
    look_around(&mut game, &mut seen, "Speichern", &[saves::SAVE_TITLE]);
    game.type_text(SAVE_NAME);
    assert_eq!(game.resource::<UiState>().saves.name, SAVE_NAME);
    let saved = snapshot(&game);
    game.click_on(saves::SAVE);
    game.frames(3);
    let path = crate::saves::SaveDir(game.save_dir()).named(SAVE_NAME);
    assert!(path.is_file(), "{path:?} geschrieben");
    assert!(
        path.starts_with(std::env::temp_dir()),
        "gespeichert wird ins temporäre Verzeichnis"
    );
    assert!(!game.resource::<UiState>().saves.save_open);

    // Weiterspielen: Zeit, eine zweite Kolonie, wenn sich eine findet.
    let_time_run(&mut game, 60);
    let later = snapshot(&game);
    assert!(later.tick > saved.tick);
    assert_ne!(later.date, saved.date, "das Datum ist weitergegangen");

    // Über „Laden“ zurück: Rückfrage wegen ungesicherter Tage, dann der alte Stand.
    game.key(KeyCode::Escape);
    game.frames(2);
    game.click_on(crate::ui::panels::LOAD_MENU);
    game.frames(3);
    look_around(&mut game, &mut seen, "Laden", &[saves::LOAD_TITLE]);
    game.click_on(&saves::row_button(saves::LOAD, SAVE_NAME));
    game.frames(2);
    assert!(
        game.window_rect(saves::DISCARD_TITLE).is_some(),
        "Rückfrage"
    );
    look_around(
        &mut game,
        &mut seen,
        "Rückfrage beim Laden",
        &[saves::DISCARD_TITLE],
    );
    game.click_on(saves::DISCARD);
    game.frames(6);
    assert_eq!(game.state(), AppState::InGame);
    let loaded = snapshot(&game);
    assert_eq!(loaded, saved, "Datum, Kasse und Planeten wie gespeichert");
    assert!(loaded.planets.contains(&colony), "die Kolonie ist dabei");
    assert!(
        game.resource::<SimSpeed>().paused,
        "nach dem Laden steht die Zeit"
    );

    // --- (5) Ein Stand am Rand des Endes: ablegen, über „Laden“ wählen, bis zum Ende ---
    let edge = crate::saves::SaveDir(game.save_dir()).named("Vor dem Ende");
    {
        let data = game.resource::<sim::GameData>().clone();
        SaveGame {
            format: SAVE_FORMAT,
            data_hash: data.hash,
            state: state_before_metamorphosis(&data),
        }
        .write(&edge)
        .expect("Stand vor dem Ende schreiben");
    }
    let edge_title = crate::saves::list(&game.save_dir())
        .into_iter()
        .find(|entry| entry.path == edge)
        .expect("Stand in der Liste")
        .title();
    let ruler = {
        let data = game.resource::<sim::GameData>().clone();
        state_before_metamorphosis(&data)
            .polities
            .get(PolityId(0))
            .name
            .clone()
    };
    game.key(KeyCode::F8);
    game.frames(3);
    game.click_on(&saves::row_button(saves::LOAD, &edge_title));
    game.frames(8);
    assert_eq!(game.resource::<SimConfig>().seed, 3);
    assert!(game.button(endgame::LOOK_ON).is_none(), "noch kein Endbild");
    game.key(KeyCode::Digit6);
    let mut frames = 0;
    while !game.resource::<Endgame>().ended() {
        game.frames(1);
        frames += 1;
        assert!(frames < 400, "die Partie endet nicht");
    }
    game.frames(4);
    let outcome = game.resource::<Endgame>().outcome.expect("Ausgang");
    assert_eq!(outcome.ending, Ending::Metamorphosis);
    assert_eq!(outcome.survivor, Some(PolityId(0)));
    assert!(
        game.resource::<SimSpeed>().paused,
        "das Ende hält die Zeit an"
    );
    assert!(
        game.text("Metamorphose").is_some(),
        "Endbild der Metamorphose"
    );
    assert!(
        game.text(&format!("Die Galaxie ist in {ruler} aufgegangen."))
            .is_some(),
        "das Endbild nennt die Gemeinschaft"
    );
    assert!(game.text("Auslöschung").is_none(), "nicht das andere Ende");
    look_around(&mut game, &mut seen, "Endbild", &[]);
    for label in [endgame::LOOK_ON, endgame::TO_MENU] {
        assert!(game.button(label).is_some(), "Knopf „{label}“");
    }

    // --- (6) Vom Endbild zurück ins Hauptmenü ---
    game.click_on(endgame::TO_MENU);
    game.frames(10);
    assert_eq!(game.state(), AppState::MainMenu);
    assert!(!game.world().contains_resource::<Galaxy>());
    assert!(game.window_rect("hauptmenue").is_some());
    look_around(&mut game, &mut seen, "Hauptmenü danach", &["hauptmenue"]);
    // Das Hauptmenü bietet den gespeicherten Stand zum Weiterspielen an.
    assert!(game.button(crate::ui::panels::CONTINUE).is_some());

    eprintln!("{} Beobachtungen", seen.notes.len());
}

/// Der Hinweis am Knopf „Einführung“ im Hauptmenü nennt die Zahl der Schritte richtig.
#[test]
#[ignore = "Befund: Der Hinweis am Knopf „Einführung“ spricht von elf Schritten, es sind zwölf \
            (ui/panels.rs, main_menu)"]
fn the_tutorial_hint_in_the_main_menu_counts_the_steps_right() {
    let mut game = TestGame::start("");
    let at = game.button(tutorial::TITLE).expect("Knopf „Einführung“");
    game.move_pointer(at);
    game.frames(60);
    let hint = all_texts(&mut game)
        .into_iter()
        .map(|(_, text)| text)
        .find(|text| text.starts_with("Eine echte Partie mit ruhigem Start."))
        .expect("Hinweis am Knopf");
    assert_eq!(tutorial::STEPS.len(), 12);
    assert!(hint.contains("zwölf"), "Hinweis: „{hint}“");
}
