//! Startgröße des Spielfensters. Das Fenster öffnet mit 1600×900 Punkten; ist der
//! Bildschirm kleiner, wird es auf den Bildschirm verkleinert und in dessen Ecke gesetzt,
//! sobald die Engine den Bildschirm kennt. Sonst ragten Kopfleiste, rechte Tafel und
//! Chronik über den Rand, und ohne Fenstermanager ließe sich das Fenster nicht verschieben.

use bevy::prelude::*;
use bevy::window::{Monitor, PrimaryMonitor, PrimaryWindow, WindowPosition};

/// Gewünschte Größe des Fensters in logischen Punkten.
pub const PREFERRED: Vec2 = Vec2::new(1600.0, 900.0);

/// Wie viele Frames das Spiel auf die Angaben zum Bildschirm wartet, bevor es aufgibt.
const PATIENCE: u32 = 120;

/// Fenstergröße für einen Bildschirm mit `screen` logischen Punkten, oder `None`, wenn die
/// gewünschte Größe passt. Größer als gewünscht wird das Fenster nie.
pub fn fitted(screen: Vec2) -> Option<Vec2> {
    if screen.x <= 0.0 || screen.y <= 0.0 {
        return None;
    }
    let size = PREFERRED.min(screen.floor());
    (size != PREFERRED).then_some(size)
}

/// Fügt die Anpassung hinzu. Nur für das echte Fenster; die Systemtests haben keinen
/// Bildschirm.
pub fn plugin(app: &mut App) {
    app.add_systems(Update, fit_to_monitor);
}

/// Passt das Fenster einmal an den Hauptbildschirm an, sobald dieser bekannt ist.
fn fit_to_monitor(
    mut done: Local<bool>,
    mut waited: Local<u32>,
    primary: Query<&Monitor, With<PrimaryMonitor>>,
    monitors: Query<&Monitor>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    if *done {
        return;
    }
    *waited += 1;
    let Some(monitor) = primary.iter().next().or_else(|| monitors.iter().next()) else {
        *done = *waited > PATIENCE;
        return;
    };
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    *done = true;
    let scale = monitor.scale_factor.max(0.1) as f32;
    let screen = monitor.physical_size().as_vec2() / scale;
    if let Some(size) = fitted(screen) {
        info!(
            "Bildschirm {}×{} ist kleiner als {}×{}; Fenster {}×{}",
            screen.x, screen.y, PREFERRED.x, PREFERRED.y, size.x, size.y
        );
        window.resolution.set(size.x, size.y);
        window.position = WindowPosition::At(monitor.physical_position);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_never_grows_beyond_a_small_screen() {
        assert_eq!(fitted(Vec2::new(1920.0, 1080.0)), None);
        assert_eq!(fitted(Vec2::new(1600.0, 900.0)), None);
        assert_eq!(
            fitted(Vec2::new(1280.0, 720.0)),
            Some(Vec2::new(1280.0, 720.0))
        );
        // Nur eine Seite zu klein: die andere bleibt bei der gewünschten Größe.
        assert_eq!(
            fitted(Vec2::new(2560.0, 768.0)),
            Some(Vec2::new(1600.0, 768.0))
        );
        assert_eq!(
            fitted(Vec2::new(1366.5, 768.0)),
            Some(Vec2::new(1366.0, 768.0))
        );
        // Unsinnige Angaben ändern nichts.
        assert_eq!(fitted(Vec2::ZERO), None);
    }
}
