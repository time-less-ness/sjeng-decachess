//! A camera that moves around the board. No Godot nodes here, only numbers.

use chesscore::{BoardSize, Forward, Setup};
use godot::builtin::{Vector2, Vector3};

use crate::board::FRAME;
use crate::tray;

/// Of the picture of the old board, in degrees.
const CLASSIC_YAW: f32 = -41.0;
const CLASSIC_PITCH: f32 = 62.0;
pub const FIELD_OF_VIEW: f32 = 45.0;

const PITCH_MIN: f32 = 8.0;
const PITCH_MAX: f32 = 89.9;
const NEAREST: f32 = 2.5;
const DEGREES_PER_PIXEL: f32 = 0.25;
/// The board with the captured pieces beside it takes this part of the window in the classic view.
const FILL: f32 = 0.94;
/// How fast the camera follows (1/s).
const FOLLOW: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    /// Degrees. 0: white is near. Positive: the camera goes to the right.
    yaw: f32,
    /// Degrees. 90: from straight above.
    pitch: f32,
    distance: f32,
    /// On the board.
    target: Vector3,
    /// The camera looks this far to the right of the target, and behind it.
    /// It turns with the camera, so that the board stays in the middle.
    shift: Vector2,
}

impl Pose {
    /// The way from the target to the eye.
    fn back(&self) -> Vector3 {
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        let (up, flat) = self.pitch.to_radians().sin_cos();
        Vector3::new(sin * flat, up, cos * flat)
    }

    fn right(&self) -> Vector3 {
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        Vector3::new(cos, 0.0, -sin)
    }

    fn looks_at(&self) -> Vector3 {
        let right = self.right();
        self.target + right * self.shift.x + Vector3::UP.cross(right) * self.shift.y
    }

    /// Where a point is on the screen. -1 to 1 is the height of the window.
    fn on_screen(&self, point: Vector3) -> Vector2 {
        let back = self.back();
        let right = self.right();
        let from_eye = point - self.looks_at() - back * self.distance;
        let depth = -from_eye.dot(back) * (FIELD_OF_VIEW / 2.0).to_radians().tan();
        Vector2::new(from_eye.dot(right), from_eye.dot(back.cross(right))) / depth
    }

    /// The place on the board that is at a point of the screen. None: the sky.
    fn under(&self, screen: Vector2) -> Option<Vector3> {
        let (back, right) = (self.back(), self.right());
        let spread = (FIELD_OF_VIEW / 2.0).to_radians().tan();
        let way = (right * screen.x + back.cross(right) * screen.y) * spread - back;
        let eye = self.looks_at() + back * self.distance;
        // Near the horizon the place is far away, and of no use.
        (way.y < -0.05).then(|| eye - way * (eye.y / way.y))
    }

    /// The view of the old picture, with all of the board and the captured pieces in the window.
    /// `half`: half the size of all that must be seen.
    /// `yaw`: from white's side, or half a turn more for black.
    fn classic(half: Vector2, window: Window, yaw: f32) -> Self {
        let mut pose = Self {
            yaw,
            pitch: CLASSIC_PITCH,
            distance: 4.0 * half.length(),
            target: Vector3::ZERO,
            shift: Vector2::ZERO,
        };
        let (x, z) = (half.x, half.y);
        let corners = [(x, z), (-x, z), (-x, -z), (x, -z)];
        // Each round gets nearer to the best distance and centre.
        for _ in 0..30 {
            let seen = corners.map(|(x, z)| pose.on_screen(Vector3::new(x, 0.0, z)));
            let (mut low, mut high) = (seen[0], seen[0]);
            for p in seen {
                low = low.coord_min(p);
                high = high.coord_max(p);
            }
            let size = (high - low) / 2.0;
            let middle = (high + low) / 2.0 - Vector2::new(window.middle(), 0.0);
            let shift = middle * pose.distance * 0.4;
            pose.shift += Vector2::new(shift.x, shift.y / pose.pitch.to_radians().sin());
            pose.distance *= (size.x / window.half_width()).max(size.y) / FILL;
        }
        pose
    }
}

/// The window. 1 is half its height, as in `on_screen`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    /// Width / height.
    pub aspect: f32,
    /// The width of what covers the right side.
    pub covered: f32,
}

impl Window {
    pub fn new(pixels: Vector2, covered: f32) -> Self {
        let aspect = pixels.x / pixels.y.max(1.0);
        Self {
            aspect,
            // Some of the window must stay for the board.
            covered: (2.0 * covered / pixels.y.max(1.0)).min(1.2 * aspect),
        }
    }

    /// The middle of the free part.
    fn middle(&self) -> f32 {
        -self.covered / 2.0
    }

    /// Half the width of the free part.
    fn half_width(&self) -> f32 {
        self.aspect - self.covered / 2.0
    }
}

pub struct Orbit {
    /// Half the size of the squares.
    half: Vector2,
    /// The same with the frame, and the captured pieces beside it.
    whole: Vector2,
    window: Window,
    /// Nothing has moved since the classic view.
    is_classic: bool,
    is_flipped: bool,
    /// Of the classic view.
    yaw: f32,
    want: Pose,
    now: Pose,
}

impl Orbit {
    /// `black`: the player sits on black's side.
    pub fn new(
        size: BoardSize,
        setup: Setup,
        forward: Forward,
        window: Window,
        black: bool,
    ) -> Self {
        let half = Vector2::new(size.files() as f32, size.ranks() as f32) / 2.0;
        let whole = half + Vector2::new(FRAME + tray::room(size, setup, forward), FRAME);
        let yaw = CLASSIC_YAW + if black { 180.0 } else { 0.0 };
        let pose = Pose::classic(whole, window, yaw);
        Self {
            half,
            whole,
            window,
            is_classic: true,
            is_flipped: false,
            yaw,
            want: pose,
            now: pose,
        }
    }

    /// Half a turn around the centre of the board: what the player on the other side sees.
    pub fn flip(&mut self) {
        // The second flip goes back the same way.
        self.want.yaw += if self.is_flipped { -180.0 } else { 180.0 };
        self.is_flipped = !self.is_flipped;
        self.want.target.x *= -1.0;
        self.want.target.z *= -1.0;
        // From now on, the classic view is from this side.
        let from_white = (self.want.yaw - CLASSIC_YAW).to_radians().cos() >= 0.0;
        self.yaw = CLASSIC_YAW + if from_white { 0.0 } else { 180.0 };
    }

    /// Back to the view of the old picture.
    pub fn classic(&mut self) {
        self.is_classic = true;
        self.want = Pose::classic(self.whole, self.window, self.yaw);
        // Take the short way round.
        self.want.yaw += 360.0 * ((self.now.yaw - self.yaw) / 360.0).round();
    }

    /// Call it when the window or the panel can have changed. The classic view fits itself to
    /// the free part. All other views only go to the side with it.
    pub fn set_window(&mut self, window: Window) {
        if window == self.window {
            return;
        }
        let aside = self.window.middle() - window.middle();
        self.window = window;
        if self.is_classic {
            self.classic();
        } else {
            let tan = (FIELD_OF_VIEW / 2.0).to_radians().tan();
            self.want.shift.x += aside * self.want.distance * tan;
        }
    }

    /// For a mouse or finger move in pixels: the board follows the hand.
    pub fn turn(&mut self, pixels: Vector2) {
        self.is_classic = false;
        self.want.yaw -= pixels.x * DEGREES_PER_PIXEL;
        let pitch = self.want.pitch + pixels.y * DEGREES_PER_PIXEL;
        self.want.pitch = pitch.clamp(PITCH_MIN, PITCH_MAX);
    }

    /// Moves the board with the hand. `screen`: the height of the window in pixels.
    pub fn pan(&mut self, pixels: Vector2, screen: f32) {
        self.is_classic = false;
        let seen = 2.0 * self.want.distance * (FIELD_OF_VIEW / 2.0).to_radians().tan();
        let step = pixels * (seen / screen.max(1.0));
        let (sin, cos) = self.want.yaw.to_radians().sin_cos();
        let t = &mut self.want.target;
        // Seen flat, a move to the back is longer.
        let deep = step.y / self.want.pitch.to_radians().sin().max(0.3);
        t.x -= step.x * cos + deep * sin;
        t.z -= deep * cos - step.x * sin;
        self.keep_target(1.0);
    }

    /// Above 1: nearer. The place on the board under `pointer` stays under it.
    /// `pointer`: from the middle of the window, up is positive, 1 is half the height.
    pub fn zoom(&mut self, factor: f32, pointer: Vector2) {
        self.is_classic = false;
        let whole = self.whole();
        let before = self.want.under(pointer);
        let old = self.want.distance;
        self.want.distance = (old / factor).clamp(NEAREST, 2.0 * whole);
        self.want.shift *= self.want.distance / old;
        if let (Some(a), Some(b)) = (before, self.want.under(pointer)) {
            self.want.target += a - b;
        }
        // On the way out, the board comes back to the middle.
        let reach = if factor < 1.0 {
            (2.0 - 2.0 * self.want.distance / whole).clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.keep_target(reach);
    }

    fn keep_target(&mut self, reach: f32) {
        let most = (self.half + Vector2::new(FRAME, FRAME)) * reach;
        let t = &mut self.want.target;
        t.x = t.x.clamp(-most.x, most.x);
        t.z = t.z.clamp(-most.y, most.y);
    }

    /// Moves toward the wanted view for one frame.
    pub fn update(&mut self, seconds: f32) {
        let part = 1.0 - (-FOLLOW * seconds).exp();
        let (a, b) = (&mut self.now, &self.want);
        a.yaw += (b.yaw - a.yaw) * part;
        a.pitch += (b.pitch - a.pitch) * part;
        a.distance += (b.distance - a.distance) * part;
        a.target += (b.target - a.target) * part;
        a.shift += (b.shift - a.shift) * part;
    }

    /// From the eye to the board when all of the board is in the window.
    pub fn whole(&self) -> f32 {
        Pose::classic(self.whole, self.window, self.yaw).distance
    }

    pub fn eye(&self) -> Vector3 {
        self.now.looks_at() + self.now.back() * self.now.distance
    }

    pub fn target(&self) -> Vector3 {
        self.now.looks_at()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(aspect: f32, covered: f32) -> Window {
        Window { aspect, covered }
    }

    /// The box around the board on the screen: low, high.
    fn seen(o: &Orbit) -> (Vector2, Vector2) {
        let (x, z) = (o.whole.x, o.whole.y);
        let corners = [(x, z), (-x, z), (-x, -z), (x, -z)];
        let p = corners.map(|(x, z)| o.now.on_screen(Vector3::new(x, 0.0, z)));
        let low = p.iter().fold(p[0], |a, b| a.coord_min(*b));
        (low, p.iter().fold(p[0], |a, b| a.coord_max(*b)))
    }

    fn new(size: &str, window: Window, black: bool) -> Orbit {
        let size = size.parse().unwrap();
        Orbit::new(size, Setup::for_size(size), Forward::Full, window, black)
    }

    fn orbit() -> Orbit {
        new("10x10", window(1.6, 0.0), false)
    }

    fn settle(o: &mut Orbit) {
        (0..200).for_each(|_| o.update(0.05));
    }

    #[test]
    fn classic_view_has_a1_near_the_viewer() {
        // Nearest corner: a1, at -x and +z.
        let eye = orbit().eye();
        assert!(eye.x < 0.0 && eye.z > 0.0 && eye.y > 0.0);
        // For black: the opposite corner.
        let black = new("10x10", window(1.6, 0.0), true).eye();
        assert!(black.distance_to(Vector3::new(-eye.x, eye.y, -eye.z)) < 1e-2);
    }

    #[test]
    fn classic_view_shows_the_whole_board() {
        for size in ["8x8", "10x10", "14x18", "26x8", "8x26", "26x26"] {
            for (aspect, black) in [(0.6, false), (1.0, true), (1.6, false), (2.4, true)] {
                let o = new(size, window(aspect, 0.0), black);
                let (x, z) = (o.whole.x, o.whole.y);
                let mut most = 0f32;
                for (x, z) in [(x, z), (-x, z), (-x, -z), (x, -z)] {
                    let p = o.now.on_screen(Vector3::new(x, 0.0, z));
                    most = most.max(p.x.abs() / aspect).max(p.y.abs());
                }
                assert!((0.9..0.96).contains(&most), "{size} {aspect}: {most}");
            }
        }
    }

    #[test]
    fn board_is_in_the_middle_of_the_free_part() {
        let mut o = orbit();
        let check = |o: &Orbit, covered: f32| {
            let (low, high) = seen(o);
            let (left, right) = (low.x + 1.6, 1.6 - covered - high.x);
            assert!((left - right).abs() < 0.01 && left > 0.0, "{left} {right}");
            assert!((low.y + high.y).abs() < 0.01);
        };
        check(&o, 0.0);
        // The panel opens, and closes again.
        for covered in [0.5, 0.0] {
            o.set_window(window(1.6, covered));
            settle(&mut o);
            check(&o, covered);
        }
    }

    #[test]
    fn panel_moves_another_view_only_to_the_side() {
        let mut o = orbit();
        o.turn(Vector2::new(100.0, 50.0));
        o.zoom(1.5, Vector2::ZERO);
        settle(&mut o);
        let (yaw, distance) = (o.now.yaw, o.now.distance);
        let before = o.now.on_screen(o.now.target);
        o.set_window(window(1.6, 0.5));
        settle(&mut o);
        let after = o.now.on_screen(o.now.target);
        assert!((before.x - after.x - 0.25).abs() < 0.02, "{before} {after}");
        assert!((o.now.yaw - yaw).abs() < 1e-3 && (o.now.distance - distance).abs() < 1e-3);
    }

    #[test]
    fn flip_shows_the_view_of_the_other_player() {
        let opposite = |a: Vector3, b: Vector3| {
            assert!(
                a.distance_to(Vector3::new(-b.x, b.y, -b.z)) < 0.01,
                "{a} {b}"
            );
        };
        let mut o = orbit();
        o.flip();
        settle(&mut o);
        let black = new("10x10", window(1.6, 0.0), true);
        assert!(o.eye().distance_to(black.eye()) < 0.01);
        // The classic view stays on this side.
        o.classic();
        settle(&mut o);
        assert!(o.eye().distance_to(black.eye()) < 0.01);

        // Any other view, also beside the panel: half a turn around the centre.
        o.set_window(window(1.6, 0.5));
        o.turn(Vector2::new(130.0, -70.0));
        o.zoom(2.0, Vector2::new(0.5, 0.3));
        settle(&mut o);
        let (eye, target) = (o.eye(), o.target());
        o.flip();
        settle(&mut o);
        opposite(o.eye(), eye);
        opposite(o.target(), target);
        o.flip();
        settle(&mut o);
        assert!(o.eye().distance_to(eye) < 0.01);
    }

    #[test]
    fn classic_view_is_from_the_side_after_a_flip() {
        // By hand to the side of black, then a flip: this is the side of white.
        let mut o = orbit();
        let white = o.eye();
        o.turn(Vector2::new(180.0 / DEGREES_PER_PIXEL, 0.0));
        o.flip();
        o.classic();
        settle(&mut o);
        assert!(o.eye().distance_to(white) < 0.01);
    }

    #[test]
    fn goes_back_to_classic() {
        let mut o = orbit();
        let start = o.eye();
        o.turn(Vector2::new(3000.0, -100.0));
        o.pan(Vector2::new(50.0, 80.0), 1000.0);
        o.zoom(2.0, Vector2::ZERO);
        settle(&mut o);
        assert!(o.eye().distance_to(start) > 1.0);
        o.classic();
        settle(&mut o);
        assert!(o.eye().distance_to(start) < 0.01);
    }

    #[test]
    fn never_goes_under_the_board_or_away() {
        let mut o = orbit();
        for _ in 0..100 {
            o.turn(Vector2::new(7.0, -500.0));
            o.zoom(0.5, Vector2::ZERO);
            o.pan(Vector2::new(900.0, -900.0), 500.0);
        }
        settle(&mut o);
        assert!(o.eye().y > 0.5 && o.eye().length() < 100.0);
        (0..100).for_each(|_| o.zoom(2.0, Vector2::ZERO));
        settle(&mut o);
        assert!(o.eye().distance_to(o.target()) >= NEAREST - 0.01);
    }

    #[test]
    fn zooms_to_the_place_under_the_pointer() {
        let mut o = orbit();
        // On square a1, then on j10.
        for square in [Vector3::new(-4.5, 0.0, 4.5), Vector3::new(4.5, 0.0, -4.5)] {
            let pointer = o.want.on_screen(square);
            assert!(o.want.under(pointer).unwrap().distance_to(square) < 1e-3);
            for _ in 0..12 {
                o.zoom(1.1, pointer);
            }
            assert!(o.want.on_screen(square).distance_to(pointer) < 0.01);
            // And all the way out: the whole board is in the middle again.
            for _ in 0..20 {
                o.zoom(1.0 / 1.1, pointer);
            }
            assert!(o.want.target.length() < 1e-3);
            o.classic();
        }
    }

    #[test]
    fn pan_moves_the_board_with_the_hand() {
        // White is near: a move to the right shows more of the left side.
        let mut o = orbit();
        o.want.yaw = 0.0;
        o.pan(Vector2::new(100.0, 0.0), 1000.0);
        assert!(o.want.target.x < 0.0 && o.want.target.z.abs() < 1e-5);
        o.want.yaw = 90.0;
        o.want.target = Vector3::ZERO;
        o.pan(Vector2::new(100.0, 0.0), 1000.0);
        assert!(o.want.target.z > 0.0 && o.want.target.x.abs() < 1e-5);
    }
}
