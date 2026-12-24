//! What a mouse or trackpad move means. As in Blender, with the changes made for openworld.

use godot::builtin::Vector2;
use godot::classes::{DisplayServer, Engine};
use godot::obj::Singleton;

/// The speed of all two-finger moves on macOS, for each point that macOS scrolls.
/// Change this one if they are too fast or too slow.
const TRACKPAD_SPEED: f32 = 0.18;
/// Godot before 4.8 made the scroll points of macOS smaller by this. Later ones give them as they are.
const OLD_GODOT_SCROLL: f32 = 0.03;
/// More mouse pixels for each trackpad step.
const TRACKPAD_TURN: f32 = 3.4;
const TRACKPAD_SIDE: f32 = 3.0;
/// A move of 100 pixels zooms by a factor of e.
const ZOOM_PER_PIXEL: f32 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// As a drag of the board by so many pixels.
    Turn(Vector2),
    Pan(Vector2),
    /// Above 1: nearer.
    Zoom(f32),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Keys {
    pub shift: bool,
    /// Ctrl or Cmd.
    pub ctrl: bool,
}

/// A mouse move with a button held.
/// `scale`: pixels for each point of the display, 2 for Retina. A turn or zoom must not depend on it.
/// A pan is in pixels, because the board stays under the pointer.
pub fn drag(pixels: Vector2, scale: f32, right_button: bool, keys: Keys) -> Act {
    if keys.ctrl {
        Act::Zoom((-pixels.y / scale * ZOOM_PER_PIXEL).exp())
    } else if keys.shift || right_button {
        Act::Pan(pixels)
    } else {
        Act::Turn(pixels / scale)
    }
}

/// Two fingers on a trackpad. `delta`: from Godot, times `trackpad_scale`. `natural`: the macOS scroll setting.
pub fn two_fingers(delta: Vector2, natural: bool, keys: Keys) -> Act {
    // The way of the fingers: macOS turns the scroll round when natural scrolling is on.
    let fingers = if natural { -delta } else { delta };
    if keys.ctrl {
        Act::Zoom((-fingers.y * ZOOM_PER_PIXEL).exp())
    } else if keys.shift {
        // Against the fingers, and faster to the sides.
        Act::Pan(-Vector2::new(fingers.x * TRACKPAD_SIDE, fingers.y))
    } else {
        Act::Turn(fingers * TRACKPAD_TURN)
    }
}

/// Makes two-finger moves equally fast with all versions of Godot.
pub fn trackpad_scale() -> f32 {
    if !cfg!(target_os = "macos") {
        return 1.0;
    }
    let version = Engine::singleton().get_version_info();
    let part = |key: &str| version.get(key).map_or(0, |v| v.to::<i64>());
    trackpad_scale_for(part("major"), part("minor"))
}

fn trackpad_scale_for(major: i64, minor: i64) -> f32 {
    if (major, minor) < (4, 8) {
        TRACKPAD_SPEED / OLD_GODOT_SCROLL
    } else {
        TRACKPAD_SPEED
    }
}

/// Pixels for each point in the mouse moves from Godot. macOS counts moves in points, and Godot
/// multiplies them by the scale of the sharpest display.
pub fn mouse_scale() -> f32 {
    if !cfg!(target_os = "macos") {
        return 1.0;
    }
    DisplayServer::singleton().screen_get_max_scale().max(1.0)
}

/// The macOS setting "natural scrolling". Godot does not tell it. Other systems: on.
pub fn natural_scroll() -> bool {
    if !cfg!(target_os = "macos") {
        return true;
    }
    std::process::Command::new("defaults")
        .args(["read", "-g", "com.apple.swipescrolldirection"])
        .output()
        .map_or(true, |o| String::from_utf8_lossy(&o.stdout).trim() != "0")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Keys = Keys {
        shift: false,
        ctrl: false,
    };
    const SHIFT: Keys = Keys {
        shift: true,
        ctrl: false,
    };
    const CTRL: Keys = Keys {
        shift: false,
        ctrl: true,
    };

    #[test]
    fn mouse() {
        let v = Vector2::new(10.0, -20.0);
        assert_eq!(drag(v, 1.0, false, NONE), Act::Turn(v));
        assert_eq!(drag(v, 1.0, false, SHIFT), Act::Pan(v));
        assert_eq!(drag(v, 1.0, true, NONE), Act::Pan(v));
        // Up: nearer.
        assert!(matches!(drag(v, 1.0, false, CTRL), Act::Zoom(f) if f > 1.0));
        // On macOS, Ctrl + left button comes as the right button.
        assert!(matches!(drag(v, 1.0, true, CTRL), Act::Zoom(f) if f > 1.0));
    }

    #[test]
    fn retina_does_not_change_turn_and_zoom() {
        let v = Vector2::new(10.0, -20.0);
        for keys in [NONE, CTRL] {
            assert_eq!(drag(v * 2.0, 2.0, false, keys), drag(v, 1.0, false, keys));
        }
        // The board stays under the pointer.
        assert_eq!(drag(v, 2.0, false, SHIFT), Act::Pan(v));
    }

    #[test]
    fn trackpad_is_equally_fast_with_old_and_new_godot() {
        let points = 100.0;
        let old = points * OLD_GODOT_SCROLL * trackpad_scale_for(4, 7);
        let new = points * trackpad_scale_for(4, 8);
        assert!((old - new).abs() < 1e-3, "{old} {new}");
        assert_eq!(trackpad_scale_for(5, 0), trackpad_scale_for(4, 8));
    }

    #[test]
    fn trackpad_follows_the_fingers_with_both_settings() {
        // Fingers go right and down.
        let fingers = Vector2::new(1.0, 1.0);
        for (delta, natural) in [(-fingers, true), (fingers, false)] {
            let act = |keys| two_fingers(delta, natural, keys);
            assert!(matches!(act(NONE), Act::Turn(v) if v.x > 0.0 && v.y > 0.0));
            assert!(matches!(act(SHIFT), Act::Pan(v) if v.x < 0.0 && v.y < 0.0));
            assert!(matches!(act(CTRL), Act::Zoom(f) if f < 1.0));
        }
    }
}
