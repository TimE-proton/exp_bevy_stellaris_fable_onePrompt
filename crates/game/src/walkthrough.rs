//! Ein Spieler klickt sich durch das ganze Spiel: Hauptmenü, Partie mit Forschung,
//! Haushalt und Flotten, Gefechtsübung und zurück. Anders als die Tests der einzelnen
//! Teile schickt dieser keine Bitten an die Systeme, sondern klickt wie ein Mensch auf
//! die Knöpfe, die gerade gezeichnet sind. So fällt auf, wenn ein Knopf nichts auslöst, ein Wechsel das Spiel
//! beendet oder ein Klick auf eine Leiste in die Szene dahinter durchschlägt.

use crate::battle_view::feed::BattleFeed;
use crate::battle_view::practice::PracticeBattle;
use crate::battle_view::{SelectedShip, ViewFrame, ViewOptions};
use crate::map::Selection;
use crate::state::AppState;
use crate::testing::TestGame;
use crate::time_control::SimSpeed;
use crate::ui::{TechTab, UiState};
use bevy::prelude::*;
use sim::clock::SimClock;
use sim::galaxy::Galaxy;
use sim::state::SimConfig;
use sim::tech::Research;

/// Ein Schiff, das frei in der Szene steht (nicht unter einer Tafel), mit seiner Stelle
/// im Bild.
fn ship_in_the_open(game: &TestGame) -> Vec2 {
    let frame = game.resource::<ViewFrame>();
    let battle = game.resource::<BattleFeed>().battle().expect("Gefecht");
    battle
        .ships
        .iter()
        .enumerate()
        .filter(|(_, ship)| ship.status.in_play())
        .filter_map(|(index, _)| Some(frame.projector.project(frame.position(index)?)?.0))
        .find(|at| at.x > 300.0 && at.x < 1200.0 && at.y > 60.0 && at.y < 880.0)
        .expect("ein Schiff in der freien Szene")
}

fn battle_tick(game: &TestGame) -> u64 {
    game.resource::<PracticeBattle>().battle.tick
}

/// Eine Technologie, die der Spieler jetzt erforschen kann und die nicht schon sein Ziel
/// ist: Nummer und Name.
fn open_technology(game: &TestGame) -> (u16, String) {
    let data = game.resource::<sim::GameData>();
    let research = game.resource::<Research>();
    let player = game.resource::<SimConfig>().player.expect("Spieler");
    let target = research.get(player).and_then(|entry| entry.target);
    let tech = research
        .available(data, player)
        .into_iter()
        .find(|tech| Some(*tech) != target)
        .expect("eine erforschbare Technologie");
    (tech, data.techs[tech as usize].name.clone())
}

/// Der Spieler öffnet das Forschungsfenster, legt ein Ziel fest, sieht nach den anderen
/// und schließt es wieder. Kein Klick davon erreicht die Karte dahinter.
fn visit_the_technology_window(game: &mut TestGame) {
    let selected = game.resource::<Selection>().system;
    assert!(selected.is_some(), "das Heimatsystem ist gewählt");
    assert!(game.window_rect("Forschung").is_none());
    game.click_on("Forschung");
    assert!(game.window_rect("Forschung").is_some());
    let (tech, name) = open_technology(game);
    game.click_on(&format!("Erforschen: {name}"));
    game.frames(6);
    // Die Zeit läuft: Der Befehl gilt sofort, ein Hinweis auf Wartendes erscheint nicht.
    assert_ne!(
        game.resource::<crate::session::Notice>().text,
        crate::ui::COMMAND_WAITS
    );
    let player = game.resource::<SimConfig>().player.expect("Spieler");
    let entry = game.resource::<Research>().get(player).expect("Forschung");
    assert_eq!(entry.target, Some(tech), "das Ziel ist {name}");
    assert!(!entry.auto);
    game.click_on("Einschätzung der anderen");
    assert_eq!(game.resource::<UiState>().tech_tab, TechTab::Others);
    assert!(game.text("Einblick").is_some());
    game.click_on("Eigene Forschung");
    assert!(game.text("Wirkung der eigenen Technik").is_some());
    game.click_on("Forschung");
    // Das Fenster blendet sich einige Frames lang aus.
    game.frames(10);
    assert!(game.window_rect("Forschung").is_none());
    assert_eq!(game.resource::<Selection>().system, selected);
}

/// Der Spieler sieht in den Haushalt, bestellt im Flottenfenster ein Schiff, streicht
/// den Auftrag wieder und schließt beide Fenster. Kein Klick erreicht die Karte dahinter.
fn visit_the_state_and_fleet_windows(game: &mut TestGame) {
    use crate::ui::{budget, fleets};
    use sim::fleet::Fleets;

    let selected = game.resource::<Selection>().system;
    game.click_on("Staat");
    assert!(game.window_rect("Staatsfinanzen").is_some());
    assert!(game.text(budget::HEADING).is_some());
    game.click_on("Staat");
    game.frames(10);
    assert!(game.window_rect("Staatsfinanzen").is_none());

    game.click_on(fleets::TITLE);
    assert!(game.window_rect(fleets::TITLE).is_some());
    assert!(game.button(fleets::SHOW_ON_MAP).is_some());
    game.click_on(fleets::TAB_YARDS);
    let player = game.resource::<SimConfig>().player.expect("Spieler");
    let data = game.resource::<sim::GameData>();
    let design = data.design_index("dolch").expect("Entwurf");
    let name = data.designs[design as usize].name.clone();
    game.click_on(&format!("{}: {name}", fleets::ORDER));
    game.frames(6);
    let order = {
        let fleets = game.resource::<Fleets>();
        let orders: Vec<_> = fleets.orders_of(player).collect();
        assert_eq!(orders.len(), 1, "der Auftrag steht in der Werft");
        assert_eq!(orders[0].design, design);
        orders[0].id
    };
    game.click_on(&format!("{}: Nr. {order}", fleets::CANCEL));
    game.frames(6);
    assert_eq!(game.resource::<Fleets>().orders_of(player).count(), 0);
    game.click_on(fleets::TAB_FLEETS);
    game.click_on(fleets::TITLE);
    game.frames(10);
    assert!(game.window_rect(fleets::TITLE).is_none());
    assert_eq!(game.resource::<Selection>().system, selected);
}

#[test]
fn a_player_clicks_from_campaign_to_practice_and_back_again() {
    let mut game = TestGame::start("");
    assert_eq!(game.state(), AppState::MainMenu);

    for round in 0..3 {
        // --- Partie: beginnen, Zeit laufen lassen, über das Menü zurück ---
        game.click_on("Neue Partie");
        game.frames(4);
        assert_eq!(game.state(), AppState::InGame, "Runde {round}");
        assert!(game.world().contains_resource::<Galaxy>());
        game.key(KeyCode::Space);
        game.frames(12);
        assert!(game.resource::<SimClock>().tick > 0, "die Zeit läuft");
        visit_the_technology_window(&mut game);
        visit_the_state_and_fleet_windows(&mut game);
        assert_eq!(game.button("Zum Hauptmenü"), None, "das Menü ist noch zu");
        game.key(KeyCode::Escape);
        game.click_on("Zum Hauptmenü");
        game.frames(4);
        assert_eq!(game.state(), AppState::MainMenu, "Runde {round}");
        assert!(!game.world().contains_resource::<Galaxy>());

        // --- Gefechtsübung: aufstellen und beginnen ---
        game.click_on("Gefechtsübung");
        game.click_on("Gefecht beginnen");
        game.frames(6);
        assert_eq!(game.state(), AppState::Practice, "Runde {round}");
        assert_eq!(battle_tick(&game), 0);
        assert!(game.resource::<SimSpeed>().paused);

        // Ein Schiff wählen; die Knöpfe der Kopfleiste tun ihre Arbeit, ohne dass der Klick
        // in die Szene durchschlägt und die Auswahl aufhebt.
        let at = ship_in_the_open(&game);
        game.click(at);
        let selected = game.resource::<SelectedShip>().0;
        assert!(selected.is_some(), "Klick auf ein Schiff wählt es");
        let labels = game.resource::<ViewOptions>().labels;
        game.click_on("Namen");
        assert_eq!(game.resource::<ViewOptions>().labels, !labels);
        game.click_on("Übersicht");
        game.click_on("Gefecht");
        assert_eq!(game.resource::<SelectedShip>().0, selected);

        // Die Zeit läuft mit der schnellsten Stufe bis zum Ende des Gefechts.
        game.click_on("25×");
        assert!(!game.resource::<SimSpeed>().paused);
        for _ in 0..1500 {
            if game.resource::<PracticeBattle>().battle.finished {
                break;
            }
            game.frames(1);
        }
        assert!(game.resource::<PracticeBattle>().battle.finished);
        assert_eq!(game.resource::<SelectedShip>().0, selected);

        // „Neu starten“ in der Bilanz, während die Uhr noch läuft: Das Gefecht steht wieder
        // am Anfang und wartet.
        game.frames(3);
        assert!(!game.resource::<SimSpeed>().paused, "die Uhr läuft weiter");
        game.click_on("Neu starten");
        game.frames(10);
        assert_eq!(game.state(), AppState::Practice);
        assert_eq!(battle_tick(&game), 0, "Runde {round}");
        assert!(game.resource::<SimSpeed>().paused);
        assert_eq!(game.resource::<SelectedShip>().0, None);

        // „Verlassen“ führt ins Hauptmenü; von der Übung bleibt nichts.
        game.click_on("Verlassen");
        game.frames(4);
        assert_eq!(game.state(), AppState::MainMenu, "Runde {round}");
        assert!(!game.world().contains_resource::<PracticeBattle>());
    }
}

/// Ein Spieler verfolgt eine Belagerung: von der Kopfleiste ins Fenster, auf die Karte,
/// über die Marke am System zurück ins Fenster, in die Orbitansicht, dort mit der Kamera
/// unterwegs, bis die Welt fällt, und über das Ergebnis zurück zur Karte.
#[test]
fn a_player_follows_a_siege_from_the_map_into_orbit_until_the_world_falls() {
    use crate::battle_view::BattleCamera;
    use crate::battle_view::orbit::hud::RESULT_TITLE;
    use crate::battle_view::orbit::{BACK, TO_WINDOW, WATCH, WatchedSiege};
    use crate::siege_markers::SiegeMarkers;
    use crate::state::ViewState;
    use crate::testing::conquest;
    use crate::ui::{fleets, siege};
    use bevy::input::ButtonState;
    use sim::ids::PolityId;

    let path = conquest::save_file(conquest::GROUND, Some(PolityId(0)), "rundgang_belagerung");
    let mut game = TestGame::start(&format!("--load {}", path.display()));
    game.frames(6);
    let _ = std::fs::remove_file(&path);
    assert_eq!(game.state(), AppState::InGame);
    let view = |game: &TestGame| *game.resource::<State<ViewState>>().get();
    let eye = |game: &mut TestGame| {
        let world = game.world_mut();
        world
            .query_filtered::<&Transform, With<BattleCamera>>()
            .single(world)
            .expect("Schlachtkamera")
            .translation
    };

    // Kopfleiste: Das Fenster nennt die eigene Belagerung; „Auf der Karte zeigen“ führt
    // die Karte zu ihrem System.
    game.click_on(&siege::toggle_label(1));
    game.frames(3);
    assert!(game.window_rect(siege::TITLE).is_some());
    game.click_on(fleets::SHOW_ON_MAP);
    game.frames(40);
    let planet = game
        .resource::<UiState>()
        .siege
        .chosen
        .expect("gewählte Belagerung");
    let system = game.resource::<Galaxy>().planet(planet).system;
    assert_eq!(game.resource::<Selection>().system, Some(system));
    game.click_on(&siege::toggle_label(1));
    game.frames(10);
    assert!(game.window_rect(siege::TITLE).is_none());

    // Karte: Am System steht die Marke mit der Phase; ein Klick öffnet das Fenster wieder.
    let marker = game.resource::<SiegeMarkers>().0[0].clone();
    assert_eq!(marker.planet, planet);
    assert_eq!(marker.phase_number, 4);
    game.click_on(&format!("{}: {}", siege::TITLE, marker.planet_name));
    game.frames(3);
    assert!(game.window_rect(siege::TITLE).is_some());
    assert_eq!(
        game.resource::<Selection>().system,
        Some(system),
        "der Klick auf die Marke wählt auf der Karte nichts anderes"
    );

    // Orbitansicht: Die Kamera fliegt mit den Tasten der Schlachtansicht, „Übersicht“
    // holt sie zurück.
    game.click_on(WATCH);
    game.frames(4);
    assert_eq!(view(&game), ViewState::Siege);
    let home = eye(&mut game);
    game.key_event(KeyCode::KeyW, ButtonState::Pressed);
    game.frames(20);
    game.key_event(KeyCode::KeyW, ButtonState::Released);
    game.frames(20);
    let moved = eye(&mut game);
    assert!(
        moved.distance(home) > 50.0,
        "W bewegt die Kamera: {home} → {moved}"
    );
    game.click_on("Übersicht");
    game.frames(3);
    assert!(
        eye(&mut game).distance(home) < 1.0,
        "zurück in der Übersicht"
    );
    // Hin und her zwischen Ansicht und Fenster.
    game.click_on(TO_WINDOW);
    game.frames(4);
    assert_eq!(view(&game), ViewState::Galaxy);
    assert!(game.window_rect(siege::TITLE).is_some());
    game.click_on(WATCH);
    game.frames(4);
    assert_eq!(view(&game), ViewState::Siege);

    // Die Zeit läuft, bis die Welt fällt: Das Ergebnis erscheint, die Partie hält an.
    game.click_on("25×");
    assert!(!game.resource::<SimSpeed>().paused);
    for _ in 0..400 {
        if game.resource::<WatchedSiege>().ended() {
            break;
        }
        game.frames(1);
    }
    game.frames(3);
    assert!(game.resource::<WatchedSiege>().ended(), "die Welt fällt");
    assert!(game.resource::<SimSpeed>().paused);
    assert!(game.window_rect(RESULT_TITLE).is_some());
    assert_eq!(
        game.resource::<Galaxy>().planet(planet).owner,
        Some(PolityId(0))
    );
    // Zurück zur Karte: dieselbe Auswahl, keine Belagerung mehr, die Marke ist fort.
    game.click_on(BACK);
    game.frames(6);
    assert_eq!(view(&game), ViewState::Galaxy);
    assert_eq!(game.resource::<Selection>().system, Some(system));
    assert!(game.resource::<SiegeMarkers>().0.is_empty());
    assert!(game.world().get_resource::<WatchedSiege>().is_none());
}

/// Stelle des Fensters, an der ein System der Karte liegt.
fn system_on_screen(game: &mut TestGame, system: sim::ids::SystemId) -> Vec2 {
    use crate::map::MapCamera;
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

/// Der Schritt der Einführung, der an der Reihe ist.
fn tutorial_step(game: &TestGame) -> Option<usize> {
    game.resource::<UiState>().tutorial.current()
}

/// Lässt Frames laufen, bis der Begleiter beim Schritt `next` steht (Zählung ab null), und
/// prüft, dass alle früheren erledigt sind.
fn wait_for_step(game: &mut TestGame, next: usize) {
    use crate::tutorial::Mark;
    for _ in 0..400 {
        if tutorial_step(game) == Some(next) {
            break;
        }
        game.frames(1);
    }
    assert_eq!(
        tutorial_step(game),
        Some(next),
        "der Begleiter ist weitergegangen"
    );
    let marks = game.resource::<UiState>().tutorial.marks;
    assert!(
        marks[..next].iter().all(|mark| *mark == Mark::Done),
        "alles bis hier ist erledigt: {marks:?}"
    );
    assert!(
        game.text(crate::tutorial::STEPS[next].title).is_some(),
        "der Begleiter zeigt „{}“",
        crate::tutorial::STEPS[next].title
    );
}

/// Ohne Zutun bleibt der Schritt stehen: Nichts hakt sich ab, was der Spieler nicht tat.
fn stays_put(game: &mut TestGame, step: usize) {
    game.frames(70);
    assert_eq!(
        tutorial_step(game),
        Some(step),
        "Schritt {} wartet",
        step + 1
    );
}

/// Ein Neuling folgt der Einführung: vom Knopf im Hauptmenü über alle zwölf Schritte, jeder mit
/// echten Klicks und Tasten, bis der Begleiter sich verabschiedet.
#[test]
fn a_newcomer_follows_the_tutorial_from_the_menu_to_the_end() {
    use crate::tutorial::{self, CLOSE};
    use crate::ui::{analysis, diplomacy, economy, endgame, fleets};

    let mut game = TestGame::start("");
    game.click_on(tutorial::TITLE);
    game.frames(4);
    assert_eq!(game.state(), AppState::InGame);
    assert_eq!(game.resource::<SimConfig>().seed, tutorial::SEED);
    assert!(game.resource::<UiState>().tutorial.shown());
    let me = game.resource::<SimConfig>().player.expect("Spieler");
    let home = game.resource::<Selection>().system.expect("Heimat gewählt");

    // 1 Die Karte: verschieben, dann ein anderes System anklicken.
    wait_for_step(&mut game, 0);
    stays_put(&mut game, 0);
    game.drag(
        MouseButton::Right,
        Vec2::new(800.0, 400.0),
        Vec2::new(-60.0, 30.0),
    );
    game.frames(3);
    assert!(
        game.resource::<UiState>()
            .tutorial
            .ticked(tutorial::Goal::MapMoved)
    );
    let other = {
        let galaxy = game.resource::<Galaxy>().clone();
        galaxy
            .systems
            .iter()
            .map(|system| system.id)
            .filter(|id| *id != home)
            .find(|id| {
                let at = system_on_screen(&mut game, *id);
                at.x > 470.0 && at.x < 1270.0 && at.y > 80.0 && at.y < 720.0
            })
            .expect("ein anderes System im Bild")
    };
    let at = system_on_screen(&mut game, other);
    game.click(at);
    assert_eq!(game.resource::<Selection>().system, Some(other));

    // 2 Die eigene Welt: zurück zur Heimat, die Hauptwelt in der Liste wählen.
    wait_for_step(&mut game, 1);
    stays_put(&mut game, 1);
    let at = system_on_screen(&mut game, home);
    game.click(at);
    let capital = {
        let polities = game.resource::<sim::polity::Polities>();
        polities.get(me).capital.expect("Hauptwelt")
    };
    let capital_name = game.resource::<Galaxy>().planet(capital).name.clone();
    game.click_on(&capital_name);
    assert_eq!(game.resource::<Selection>().planet, Some(capital));

    // 3 Der Markt: Reiter öffnen, ein Gut ins Diagramm nehmen.
    wait_for_step(&mut game, 2);
    game.click_on("Markt");
    stays_put(&mut game, 2);
    let good = game.resource::<sim::GameData>().goods[0].name.clone();
    let at = game
        .checkbox(&format!("{}: {good}", economy::CHART))
        .expect("Ankreuzfeld des Diagramms");
    game.click(at);

    // 4 Produktion und Ketten.
    wait_for_step(&mut game, 3);
    game.click_on("Produktion");
    stays_put(&mut game, 3);
    game.click_on("Ketten");

    // 5 Eine neue Welt: eine freie Welt in Reichweite wählen und „Kolonie gründen“.
    wait_for_step(&mut game, 4);
    game.click_on("Ketten");
    stays_put(&mut game, 4);
    let colony = {
        let galaxy = game.resource::<Galaxy>().clone();
        let polities = game.resource::<sim::polity::Polities>().clone();
        let balance = game
            .resource::<sim::GameData>()
            .balance
            .colonization
            .clone();
        let treasury = game.resource::<sim::economy::Economy>().treasury(me);
        let day = game.resource::<SimClock>().day();
        let mut free: Vec<_> = galaxy
            .planets
            .iter()
            .filter(|planet| {
                sim::polity::can_claim(&galaxy, &polities, &balance, treasury, me, planet.id, day)
                    .is_ok()
            })
            .map(|planet| (planet.system != home, planet.id))
            .collect();
        // Am liebsten in der Heimat, sonst im Nachbarsystem, das im Bild liegt.
        free.sort();
        free.into_iter()
            .map(|(_, planet)| planet)
            .find(|planet| {
                let at = system_on_screen(&mut game, galaxy.planet(*planet).system);
                at.x > 470.0 && at.x < 1270.0 && at.y > 80.0 && at.y < 720.0
            })
            .expect("eine freie Welt in Reichweite")
    };
    let (colony_system, colony_name) = {
        let planet = game.resource::<Galaxy>().planet(colony).clone();
        (planet.system, planet.name)
    };
    let at = system_on_screen(&mut game, colony_system);
    game.click(at);
    game.click_on(&colony_name);
    assert_eq!(game.resource::<Selection>().planet, Some(colony));
    game.frames(3);
    assert!(
        game.resource::<UiState>()
            .tutorial
            .ticked(tutorial::Goal::FreeWorld)
    );
    // Vom vorigen Schritt steht noch „Produktion“; der Knopf steht in der Übersicht.
    game.click_on("Übersicht");
    game.click_on("Kolonie gründen");

    // 6 Die Zeit: laufen lassen, bis fünf Tage vergangen sind; danach steht sie wieder.
    wait_for_step(&mut game, 5);
    assert!(game.resource::<SimSpeed>().paused);
    let day = game.resource::<SimClock>().day();
    game.key(KeyCode::Space);
    game.click_on("5×");
    wait_for_step(&mut game, 6);
    assert!(game.resource::<SimClock>().day() >= day + 5);
    assert!(
        game.resource::<SimSpeed>().paused,
        "die Forschung wird bei stehender Zeit erklärt"
    );

    // 7 Forschung: Fenster öffnen, ein Ziel wählen.
    game.click_on("Forschung");
    stays_put(&mut game, 6);
    let (_, name) = open_technology(&game);
    game.click_on(&format!("Erforschen: {name}"));
    wait_for_step(&mut game, 7);
    game.click_on("Forschung");

    // 8 Flotten: in der Werft ein Schiff bestellen.
    game.click_on(fleets::TITLE);
    stays_put(&mut game, 7);
    game.click_on(fleets::TAB_YARDS);
    let design = {
        let data = game.resource::<sim::GameData>();
        let design = data.design_index("dolch").expect("Entwurf");
        data.designs[design as usize].name.clone()
    };
    game.click_on(&format!("{}: {design}", fleets::ORDER));
    wait_for_step(&mut game, 8);
    game.click_on(fleets::TITLE);

    // 9 Diplomatie: über die Liste rechts eine Gemeinschaft öffnen und Handel vorschlagen.
    let partner = {
        let polities = game.resource::<sim::polity::Polities>();
        polities
            .list
            .iter()
            .find(|polity| polity.id != me && polity.alive)
            .map(|polity| (polity.id, polity.name.clone()))
            .expect("eine andere Gemeinschaft")
    };
    game.click_on(&format!("{}: {}", diplomacy::TITLE, partner.1));
    game.frames(3);
    assert_eq!(game.resource::<UiState>().diplomacy.chosen, Some(partner.0));
    stays_put(&mut game, 8);
    game.click_on(&format!("{}: Handel", diplomacy::PROPOSE));
    wait_for_step(&mut game, 9);
    game.key(KeyCode::F2);

    // 10 Analyse: das Fenster öffnen und das Dossier einer zweiten Gemeinschaft ansehen.
    game.key(KeyCode::F3);
    game.frames(3);
    stays_put(&mut game, 9);
    let first = game
        .resource::<UiState>()
        .diplomacy
        .analysis_chosen
        .expect("ein Dossier");
    let second = {
        let polities = game.resource::<sim::polity::Polities>();
        polities
            .list
            .iter()
            .find(|polity| polity.id != me && polity.id != first && polity.alive)
            .map(|polity| polity.name.clone())
            .expect("eine zweite Gemeinschaft")
    };
    game.click_on(&second);
    wait_for_step(&mut game, 10);
    game.key(KeyCode::F3);
    game.frames(10);
    assert!(game.window_rect(analysis::TITLE).is_none());

    // 11 Das Endspiel: die Erklärung der zwei Enden öffnen.
    stays_put(&mut game, 10);
    game.click_on(endgame::ENDINGS);
    assert!(game.window_rect(endgame::ENDINGS).is_some());
    wait_for_step(&mut game, 11);
    game.click_on(endgame::ENDINGS);

    // 12 Zugabe: die Börse.
    stays_put(&mut game, 11);
    game.click_on("Börse");
    for _ in 0..200 {
        if tutorial_step(&game).is_none() {
            break;
        }
        game.frames(1);
    }
    assert_eq!(tutorial_step(&game), None, "alle Schritte erledigt");
    game.click_on("Börse");
    game.frames(3);
    // Was die Schritte verlangten, ist wirklich in der Partie angekommen.
    // Die Zeit steht seit dem Schritt „Forschung“: Bestellung und Vorschlag warten auf den
    // nächsten Takt. Läuft sie, kommen beide in der Partie an.
    game.key(KeyCode::Space);
    game.frames(30);
    let log = game.resource::<sim::command::CommandLog>();
    let applied = |wanted: fn(&sim::command::SimCommand) -> bool| {
        log.entries.iter().any(|entry| {
            entry.polity == me
                && wanted(&entry.command)
                && entry.outcome == sim::command::CommandOutcome::Applied
        })
    };
    assert!(applied(|command| matches!(
        command,
        sim::command::SimCommand::BuildShip { .. }
    )));
    assert!(applied(|command| matches!(
        command,
        sim::command::SimCommand::Propose { .. }
    )));
    assert!(applied(|command| matches!(
        command,
        sim::command::SimCommand::SetResearchTarget { .. }
    )));
    assert!(applied(|command| matches!(
        command,
        sim::command::SimCommand::ClaimPlanet { .. }
    )));
    assert_eq!(
        game.resource::<Galaxy>().planet(colony).owner,
        Some(me),
        "die Kolonie ist gegründet"
    );
    game.key(KeyCode::Space);
    game.click_on(CLOSE);
    game.frames(3);
    assert!(!game.resource::<UiState>().tutorial.active);
    assert!(game.button(CLOSE).is_none());
}

/// Überspringen, Ausblenden, über die Hilfe zurückholen, speichern und laden, beenden.
#[test]
fn the_tutorial_can_be_skipped_hidden_reopened_saved_and_ended() {
    use crate::tutorial::{self, END, HIDE, Mark, SHOW, SKIP};

    let mut game = TestGame::start("");
    game.click_on(tutorial::TITLE);
    game.frames(6);
    assert_eq!(tutorial_step(&game), Some(0));
    game.click_on(SKIP);
    game.frames(2);
    assert_eq!(tutorial_step(&game), Some(1));
    assert_eq!(game.resource::<UiState>().tutorial.marks[0], Mark::Skipped);
    assert!(game.text(tutorial::STEPS[1].title).is_some());

    // Ausgeblendet steht nichts mehr in der Tafel; die Hilfe holt den Begleiter zurück.
    game.click_on(HIDE);
    game.frames(2);
    assert!(game.text(tutorial::STEPS[1].title).is_none());
    assert!(game.resource::<UiState>().tutorial.active);
    game.key(KeyCode::F1);
    game.click_on(SHOW);
    game.frames(2);
    assert!(game.text(tutorial::STEPS[1].title).is_some());
    assert!(
        game.button(SHOW).is_none(),
        "solange er steht, bietet die Hilfe nichts an"
    );
    game.key(KeyCode::F1);

    // Gespeichert und geladen geht es beim selben Schritt weiter, auch nach dem Ende.
    game.key(KeyCode::F5);
    game.frames(3);
    let marks = game.resource::<UiState>().tutorial.marks;
    let header = sim::state::SaveHeader::read(&game.save_dir().join("schnell.ron"))
        .expect("Kopf des Stands");
    assert_eq!(
        header.meta.and_then(|meta| meta.tutorial).as_deref(),
        Some("uooooooooooo")
    );
    // Beenden fragt nach; „Nein“ lässt alles, wie es war.
    game.click_on(END);
    game.frames(2);
    assert!(game.text(tutorial::END_ASK).is_some());
    assert!(game.button(SKIP).is_none(), "solange die Frage steht");
    game.click_on(tutorial::END_NO);
    game.frames(2);
    assert!(game.resource::<UiState>().tutorial.shown());
    assert!(game.text(tutorial::END_ASK).is_none());
    game.click_on(END);
    game.frames(2);
    game.click_on(tutorial::END_YES);
    game.frames(2);
    assert!(!game.resource::<UiState>().tutorial.active);
    assert!(game.text(tutorial::STEPS[1].title).is_none());
    game.key(KeyCode::F1);
    assert!(
        game.button(SHOW).is_none(),
        "nach dem Ende gibt es nichts zu zeigen"
    );
    game.key(KeyCode::F1);
    game.key(KeyCode::F9);
    game.frames(6);
    assert!(game.resource::<UiState>().tutorial.shown());
    assert_eq!(game.resource::<UiState>().tutorial.marks, marks);
    assert_eq!(tutorial_step(&game), Some(1));

    // Eine gewöhnliche neue Partie kennt keine Einführung.
    game.key(KeyCode::Escape);
    game.click_on("Zum Hauptmenü");
    game.frames(4);
    game.click_on("Neue Partie");
    game.frames(4);
    assert!(!game.resource::<UiState>().tutorial.active);
    assert!(game.button(SKIP).is_none());
}

/// Der Begleiter bleibt auch im kleinen Fenster ganz in der rechten Tafel und lesbar.
#[test]
fn the_tutorial_guide_fits_beside_the_map_at_both_sizes() {
    use crate::tutorial::{self, END, SKIP};

    let mut game = TestGame::start("");
    game.click_on(tutorial::TITLE);
    game.frames(6);
    for size in [Vec2::new(1280.0, 720.0), Vec2::new(1600.0, 900.0)] {
        game.resize(size);
        for step in 0..tutorial::STEPS.len() {
            {
                let mut ui = game.world_mut().resource_mut::<UiState>();
                ui.tutorial = crate::tutorial::TutorialUi::fresh();
                for done in 0..step {
                    ui.tutorial.marks[done] = crate::tutorial::Mark::Skipped;
                }
            }
            game.frames(3);
            let title = game
                .text(tutorial::STEPS[step].title)
                .unwrap_or_else(|| panic!("„{}“ bei {size:?}", tutorial::STEPS[step].title));
            for at in [
                title,
                game.button(SKIP)
                    .unwrap_or_else(|| panic!("Überspringen in Schritt {step} bei {size:?}")),
                game.button(END)
                    .unwrap_or_else(|| panic!("Beenden in Schritt {step} bei {size:?}")),
            ] {
                assert!(
                    at.x > size.x - 470.0 && at.x < size.x && at.y > 0.0 && at.y < size.y - 60.0,
                    "{at:?} rechts in der Tafel über der Chronik bei {size:?}"
                );
            }
            if step == 8 {
                // Ein breites Fenster bleibt links des Begleiters und deckt ihn nicht zu.
                game.key(KeyCode::F2);
                game.frames(3);
                let window = game
                    .window_rect(crate::ui::diplomacy::TITLE)
                    .expect("Fenster");
                let heading = game.text(tutorial::TITLE).expect("Überschrift");
                assert!(
                    window.right() <= heading.x - 30.0,
                    "{window:?} deckt den Begleiter bei {heading:?} ({size:?})"
                );
                game.key(KeyCode::F2);
                game.frames(10);
            }
            // Die Endspiel-Leiste oben in der Tafel bleibt sichtbar.
            let bar = game.text(crate::ui::endgame::BAR_TITLE).expect("Leiste");
            assert!(bar.y < 90.0, "{bar:?}");
            assert!(bar.y < title.y);
        }
    }
}

/// Wer den Begleiter ausblendet, spielt ungestört: Kein Schritt hält mehr die Zeit an.
#[test]
fn a_hidden_tutorial_guide_never_stops_the_time() {
    use crate::tutorial::{self, HIDE, SKIP};

    let mut game = TestGame::start("");
    game.click_on(tutorial::TITLE);
    game.frames(6);
    // Bis „Die Zeit“ überspringen, dann ausblenden und die Zeit laufen lassen.
    for step in 0..5 {
        assert_eq!(tutorial_step(&game), Some(step));
        game.click_on(SKIP);
        game.frames(2);
    }
    assert_eq!(tutorial_step(&game), Some(5));
    game.click_on(HIDE);
    game.frames(2);
    let day = game.resource::<SimClock>().day();
    game.key(KeyCode::Space);
    game.click_on("5×");
    for _ in 0..400 {
        if tutorial_step(&game) != Some(5) {
            break;
        }
        game.frames(1);
    }
    assert_eq!(tutorial_step(&game), Some(6), "„Die Zeit“ hakt sich ab");
    game.frames(30);
    assert!(
        !game.resource::<SimSpeed>().paused,
        "„Forschung“ hält die Zeit nicht an, solange niemand den Begleiter sieht"
    );
    assert!(game.resource::<SimClock>().day() > day + 5);
}
