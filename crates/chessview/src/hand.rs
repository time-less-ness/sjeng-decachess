//! What a mouse or trackpad move means. As in Blender, with the changes made for openworld.

use godot::builtin::Vector2;

/// Trackpad steps are small: this many mouse pixels each.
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
pub fn drag(pixels: Vector2, right_button: bool, keys: Keys) -> Act {
    if keys.ctrl {
        Act::Zoom((-pixels.y * ZOOM_PER_PIXEL).exp())
    } else if keys.shift || right_button {
        Act::Pan(pixels)
    } else {
        Act::Turn(pixels)
    }
}

/// Two fingers on a trackpad. `delta`: from Godot. `natural`: the macOS scroll setting.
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
        assert_eq!(drag(v, false, NONE), Act::Turn(v));
        assert_eq!(drag(v, false, SHIFT), Act::Pan(v));
        assert_eq!(drag(v, true, NONE), Act::Pan(v));
        // Up: nearer.
        assert!(matches!(drag(v, false, CTRL), Act::Zoom(f) if f > 1.0));
        // On macOS, Ctrl + left button comes as the right button.
        assert!(matches!(drag(v, true, CTRL), Act::Zoom(f) if f > 1.0));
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
