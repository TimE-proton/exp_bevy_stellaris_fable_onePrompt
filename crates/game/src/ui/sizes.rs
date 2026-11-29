//! Passen die Fenster der Partie und des Hauptmenüs in beide Fenstergrößen, für die das
//! Spiel gebaut ist? Fenster mit eigener Prüfung (Forschung, Flotten, Diplomatie, …) prüfen
//! sich selbst.

use super::UiState;
use crate::state::AppState;
use crate::testing::TestGame;
use bevy::prelude::Vec2;

const SIZES: [Vec2; 2] = [Vec2::new(1280.0, 720.0), Vec2::new(1600.0, 900.0)];

fn fits(game: &mut TestGame, title: &str, size: Vec2) {
    let rect = game
        .window_rect(title)
        .unwrap_or_else(|| panic!("Fenster „{title}“ fehlt bei {size}"));
    assert!(
        rect.left() >= 0.0
            && rect.top() >= 0.0
            && rect.right() <= size.x + 0.5
            && rect.bottom() <= size.y + 0.5,
        "„{title}“ {rect:?} ragt bei {size} über den Rand"
    );
}

/// Öffnet ein Fenster über seinen Schalter im Zustand der Oberfläche, prüft es und schließt
/// es wieder.
fn check(game: &mut TestGame, title: &str, size: Vec2, flag: fn(&mut UiState) -> &mut bool) {
    *flag(&mut game.world_mut().resource_mut::<UiState>()) = true;
    game.frames(5);
    fits(game, title, size);
    *flag(&mut game.world_mut().resource_mut::<UiState>()) = false;
    game.frames(10);
}

#[test]
fn the_windows_of_the_game_fit_both_window_sizes() {
    let mut game = TestGame::start("--seed 3");
    game.frames(4);
    assert_eq!(game.state(), AppState::InGame);
    let windows: [(&str, fn(&mut UiState) -> &mut bool); 6] = [
        ("Hilfe", |state| &mut state.help_open),
        ("Menü", |state| &mut state.menu_open),
        ("Produktionsketten", |state| &mut state.chains_open),
        ("Warenflüsse", |state| &mut state.flows_open),
        ("Börse", |state| &mut state.exchange_open),
        ("Staatsfinanzen", |state| &mut state.treasury_open),
    ];
    for size in SIZES {
        game.resize(size);
        game.frames(3);
        for (title, flag) in windows {
            check(&mut game, title, size, flag);
        }
    }
}

#[test]
fn the_main_menu_fits_both_window_sizes() {
    let mut game = TestGame::start("");
    assert_eq!(game.state(), AppState::MainMenu);
    for size in SIZES {
        game.resize(size);
        game.frames(4);
        fits(&mut game, "hauptmenue", size);
        // Alle Knöpfe sind zu sehen.
        for label in ["Neue Partie", "Gefechtsübung", "Beenden"] {
            let at = game
                .button(label)
                .unwrap_or_else(|| panic!("„{label}“ fehlt"));
            assert!(at.y < size.y, "{label}");
        }
        assert!(game.disabled_button(super::panels::CONTINUE).is_some());
        assert!(game.disabled_button(super::panels::LOAD_MENU).is_some());
    }
}
