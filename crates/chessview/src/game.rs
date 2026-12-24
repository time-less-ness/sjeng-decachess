use std::path::Path;

use chesscore::{Color as Side, Level, Move, Position, Sq};
use godot::classes::camera_3d::ProjectionType;
use godot::classes::environment::BgMode;
use godot::classes::{
    Camera3D, ConfigFile, DisplayServer, Environment, Input, InputEvent, InputEventKey,
    InputEventMagnifyGesture, InputEventMouseButton, InputEventMouseMotion, InputEventPanGesture,
    Os, ProjectSettings, WorldEnvironment,
};
use godot::global::{Error, Key, MouseButton, MouseButtonMask};
use godot::prelude::*;

use crate::args::Args;
use crate::board::{mark, square_at, Board, FRAME};
use crate::figures::Figures;
use crate::hand::{drag, mouse_scale, natural_scroll, trackpad_scale, two_fingers, Act, Keys};
use crate::mirror::{self, Mirror};
use crate::orbit::{Orbit, Window, FIELD_OF_VIEW};
use crate::pieces::{add_lights, PieceSet};
use crate::play::{Config, Play, Player};
use crate::selftest::SelfTest;
use crate::thoughts::{Show, Thoughts};
use crate::ui::{Command, Ui};
use piecemaker::fill;
use piecemaker::sets::{self, Place, MANIFEST};

/// In the title bar. Also in project.godot.
const NAME: &str = "Sjeng Decachess";
/// What the game remembers for the next start.
const SETTINGS: &str = "user://settings.cfg";
const WHEEL_ZOOM: f32 = 1.1;
/// The pieces float this far above the board. The gap to the reflection is two times this, so
/// the board looks like glass. The board also does not hide the lines at their feet.
const LIFT: f32 = 0.008;
/// On large boards they float higher: this part of the distance to the eye. If not, the lines
/// around them get too thin.
const LIFT_FAR: f32 = 0.0002;
/// A mouse move of less than this many pixels is a click.
const CLICK: f32 = 6.0;
/// The computer shows its move after this many seconds or later.
const PAUSE: f32 = 0.45;

/// The hand moves a piece at this part of the height of the eye, or lower.
const HAND_LEVEL: f32 = 0.5;

/// Where the hand took a piece.
#[derive(Clone, Copy, Debug, Default)]
struct Grab {
    /// From the foot of the piece, along the board.
    from_foot: Vector3,
    /// The hand moves at this height above the board.
    level: f32,
    /// From the pointer to the point at that height. Not zero only if the eye is low.
    pixels: Vector2,
}

/// The left button is down.
#[derive(Clone, Copy, Debug)]
struct Press {
    /// The own piece that was under the pointer.
    piece: Option<Sq>,
    grab: Grab,
    /// It was chosen before this press.
    again: bool,
    /// How far the mouse went.
    way: Vector2,
    moved: bool,
    /// Esc: the mouse does nothing more until the button is up.
    over: bool,
}

/// The main node.
#[derive(GodotClass)]
#[class(base = Node3D, init)]
pub struct ChessGame {
    args: Args,
    pub orbit: Option<Orbit>,
    pub camera: Option<Gd<Camera3D>>,
    mirror: Option<Mirror>,
    natural_scroll: bool,
    /// Makes the two-finger moves from Godot equally fast on all computers.
    trackpad_scale: f32,
    /// All piece sets on the disk, and the number of the one in use.
    pub sets: Vec<Place>,
    pub set_now: usize,
    pub set: Option<PieceSet>,
    /// The pieces are this far above the board.
    lift: f32,
    board: Option<Board>,
    pub figures: Option<Figures>,
    pub play: Option<Play>,
    pub ui: Option<Ui>,
    pub thoughts: Option<Thoughts>,
    /// The last thought in words, and its number of positions.
    words: Option<(u64, String)>,
    pub chosen: Option<Sq>,
    /// A pawn move that waits for the answer "promote to".
    promotion: Option<(Sq, Sq)>,
    pointer: Vector2,
    press: Option<Press>,
    /// Seconds since the last move.
    rest: f32,
    self_test: Option<SelfTest>,
    frames: u32,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for ChessGame {
    fn ready(&mut self) {
        let args = Os::singleton().get_cmdline_user_args();
        match Args::parse(args.as_slice().iter().map(GString::to_string)) {
            Ok(args) => self.args = args,
            Err(e) => {
                return self.give_up(&e, false);
            }
        }
        // The window adds "(DEBUG)" when the Godot editor program runs the game. The display server
        // does not. Later, because the window can set its title again when it starts.
        let mut display = DisplayServer::singleton();
        display.call_deferred("window_set_title", &[NAME.to_variant()]);
        if let Err(e) = self.find_pieces() {
            // A person with no terminal must also see why.
            return self.give_up(&e, self.args.shot.is_none() && !self.args.self_test);
        }
        let mut env = Environment::new_gd();
        env.set_background(BgMode::COLOR);
        env.set_bg_color(Color::WHITE);
        add_lights(&mut self.to_gd().upcast(), &mut env);
        let mut world = WorldEnvironment::new_alloc();
        world.set_environment(&env);
        self.base_mut().add_child(&world);
        self.natural_scroll = natural_scroll();
        self.trackpad_scale = trackpad_scale();
        let mut me: Gd<Node3D> = self.to_gd().upcast();
        self.mirror = Some(Mirror::new(&mut me));

        let mut thoughts = Thoughts::new(&mut me);
        thoughts.show = self.args.thinking.unwrap_or_default();
        self.thoughts = Some(thoughts);
        let names: Vec<String> = self.sets.iter().map(|s| s.name.clone()).collect();
        let mut ui = Ui::new(&mut me, &names);
        if self.args.bare || self.args.old || self.args.top {
            ui.hide();
        }
        self.ui = Some(ui);

        let mut camera = Camera3D::new_alloc();
        camera.set_fov(FIELD_OF_VIEW);
        camera.set_cull_mask(!(mirror::LAYER | mirror::TINT) & 0xf_ffff);
        self.base_mut().add_child(&camera);
        self.camera = Some(camera.clone());
        let mut config = Config::for_size(self.args.size);
        if self.args.shot.is_some() || !self.args.moves.is_empty() {
            config.players = [Player::Human; 2];
        }
        self.new_game(config);
        let size = self.args.size;
        if self.args.top {
            self.orbit = None;
            camera.set_projection(ProjectionType::ORTHOGONAL);
            camera.set_size(size.ranks() as f32 + 2.0 * FRAME + 0.28);
            camera.set_position(Vector3::UP * 20.0);
            camera.rotate_x(-std::f32::consts::FRAC_PI_2);
        } else if self.args.old {
            self.orbit = None;
            // Solved from the corners of the old board in its picture.
            camera.set_fov(64.2);
            camera.set_position(Vector3::new(-6.003, 12.087, 6.504));
            camera.set_rotation_degrees(Vector3::new(-54.427, -39.416, 0.0));
        } else if let Some(orbit) = &mut self.orbit {
            orbit.turn(Vector2::new(self.args.turn.0, self.args.turn.1));
            orbit.zoom(self.args.zoom.unwrap_or(1.0), Vector2::ZERO);
            orbit.update(100.0);
        }
        self.place_camera();
        self.pose_for_picture();
        self.self_test = self.args.self_test.then(SelfTest::default);

        godot_print!("ready: board {size}");
    }

    fn process(&mut self, delta: f64) {
        if self.set.is_none() {
            // It could not start.
            return;
        }
        let window = self.free_window();
        if let Some(orbit) = &mut self.orbit {
            orbit.set_window(window);
            orbit.update(delta as f32);
        }
        self.place_camera();
        self.step(delta as f32);

        self.frames += 1;
        // The first frames have no fonts and shaders yet, and a thought must grow.
        let frame = if self.args.thinking.is_some() {
            240
        } else {
            20
        };
        if self.frames == frame {
            if let Some(file) = self.args.shot.clone() {
                self.save_picture(&file);
            }
        }
        if let Some(mut test) = self.self_test.take() {
            test.step(self, delta as f32);
            self.self_test = Some(test);
        }
    }

    fn unhandled_input(&mut self, event: Gd<InputEvent>) {
        let event = match event.try_cast::<InputEventMouseMotion>() {
            Ok(e) => return self.mouse_moved(&e),
            Err(e) => e,
        };
        let event = match event.try_cast::<InputEventMouseButton>() {
            Ok(e) => return self.mouse_button(&e),
            Err(e) => e,
        };
        let event = match event.try_cast::<InputEventPanGesture>() {
            Ok(e) => {
                let keys = Keys {
                    shift: e.is_shift_pressed(),
                    ctrl: e.is_ctrl_pressed() || e.is_meta_pressed(),
                };
                let act = two_fingers(
                    e.get_delta() * self.trackpad_scale,
                    self.natural_scroll,
                    keys,
                );
                return self.act(act, e.get_position());
            }
            Err(e) => e,
        };
        let event = match event.try_cast::<InputEventMagnifyGesture>() {
            Ok(e) => {
                if e.get_factor() > 0.0 {
                    self.act(Act::Zoom(e.get_factor()), e.get_position());
                }
                return;
            }
            Err(e) => e,
        };
        if let Ok(e) = event.try_cast::<InputEventKey>() {
            if e.is_pressed() && !e.is_echo() {
                self.key(&e);
            }
        }
    }
}

impl ChessGame {
    pub fn base_tree(&self) -> Gd<godot::classes::SceneTree> {
        self.base().get_tree()
    }

    pub fn base_viewport(&self) -> Gd<godot::classes::Viewport> {
        self.base().get_viewport().expect("the game is in the tree")
    }

    /// It cannot start. `show`: also in a window.
    fn give_up(&mut self, why: &str, show: bool) {
        godot_error!("{why}");
        let can_ask = DisplayServer::singleton().get_name().to_string() != "headless";
        if show && can_ask {
            Os::singleton().alert_ex(why).title(NAME).done();
        }
        self.base().get_tree().quit_ex().exit_code(2).done();
    }

    /// Finds the piece sets, and loads the one to start with.
    fn find_pieces(&mut self) -> Result<(), String> {
        let project = ProjectSettings::singleton().globalize_path("res://");
        let program = Os::singleton().get_executable_path();
        // Beside the project folder, or beside the program.
        let folders: Vec<_> = [project, program]
            .iter()
            .filter_map(|p| Some(Path::new(&p.to_string()).parent()?.join(sets::FOLDER)))
            .collect();
        self.sets = sets::find(&folders);
        // A person can add only the meshes: then put them in folders and write the other files.
        self.sets.retain(|p| match fill::fill(&p.path) {
            Ok(done) => {
                for (from, to) in &done.moved {
                    godot_print!("piece set {}: {from} is now {to}", p.name);
                }
                if !done.new.is_empty() {
                    godot_print!("piece set {}: made {} files", p.name, done.new.len());
                }
                true
            }
            Err(e) => {
                godot_warn!("piece set {}: {e}", p.name);
                p.path.join(MANIFEST).is_file()
            }
        });
        if self.sets.is_empty() {
            return Err(format!(
                "There are no chess pieces. Unzip ChessPieces.zip into the folder {}, or type \
                 \"make pieces\".",
                folders[0].display()
            ));
        }
        let find = |name: &str| self.sets.iter().position(|s| s.name == name);
        if let Some(name) = self.args.pieces.as_deref() {
            self.set_now = find(name).ok_or_else(|| {
                let names: Vec<_> = self.sets.iter().map(|s| s.name.as_str()).collect();
                format!("no piece set {name}. There are: {}", names.join(", "))
            })?;
        } else {
            let usual = find("Round").unwrap_or(0);
            let last = self.last_set().and_then(|name| find(&name));
            self.set_now = usual;
            // The files of the last set can have an error now. Then the game must still start.
            if let Some(last) = last.filter(|last| *last != usual) {
                match self.load_set(last) {
                    Ok(set) => {
                        self.set = Some(set);
                        self.set_now = last;
                        return Ok(());
                    }
                    Err(e) => godot_warn!("{e}"),
                }
            }
        }
        self.set = Some(self.load_set(self.set_now)?);
        self.keep_set();
        Ok(())
    }

    /// Pictures and the self-test do not use or change the settings of the player.
    fn has_settings(&self) -> bool {
        self.args.shot.is_none() && !self.args.self_test
    }

    /// The name of the piece set of the last game.
    fn last_set(&self) -> Option<String> {
        let mut file = ConfigFile::new_gd();
        if !self.has_settings() || file.load(SETTINGS) != Error::OK {
            return None;
        }
        file.get_value("pieces", "set").try_to::<String>().ok()
    }

    /// The next game starts with the piece set in use now.
    fn keep_set(&self) {
        if !self.has_settings() {
            return;
        }
        let mut file = ConfigFile::new_gd();
        // On the first start there is no file.
        let _ = file.load(SETTINGS);
        let name = &self.sets[self.set_now].name;
        file.set_value("pieces", "set", &name.to_variant());
        if file.save(SETTINGS) != Error::OK {
            godot_warn!("cannot write {SETTINGS}");
        }
    }

    fn load_set(&self, number: usize) -> Result<PieceSet, String> {
        let place = &self.sets[number];
        PieceSet::load(place, self.lift).map_err(|e| format!("piece set {}: {e}", place.name))
    }

    /// Another piece set in the same game. If it has an error, the old one stays.
    fn change_set(&mut self, number: usize) {
        if number == self.set_now || number >= self.sets.len() {
            return;
        }
        let set = match self.load_set(number) {
            Ok(set) => set,
            Err(e) => return godot_error!("{e}"),
        };
        if let Some(figures) = &mut self.figures {
            figures.change_set(&set);
        }
        // The ghosts come again with the new pieces.
        if let Some(thoughts) = &mut self.thoughts {
            thoughts.clear();
        }
        self.set = Some(set);
        self.set_now = number;
        self.keep_set();
        self.use_colors();
    }

    /// Tells the reflections if the pieces have colours.
    fn use_colors(&mut self) {
        let on = self.set.as_ref().is_some_and(PieceSet::has_colors);
        if let Some(mirror) = &mut self.mirror {
            mirror.set_colors(on);
        }
        if let Some(board) = &mut self.board {
            board.set_colors(on);
        }
    }

    fn free_window(&self) -> Window {
        let covered = self.ui.as_ref().map_or(0.0, Ui::covered);
        Window::new(self.window_size(), covered)
    }

    pub fn window_size(&self) -> Vector2 {
        let view = self.base().get_viewport();
        view.map_or(Vector2::new(1600.0, 1000.0), |v| v.get_visible_rect().size)
    }

    /// A new board with a new game.
    fn new_game(&mut self, config: Config) {
        let size = config.size;
        let window = self.free_window();
        let black = config.seen_from() == Side::Black;
        let orbit = Orbit::new(size, config.setup, config.forward, window, black);
        let lift = (LIFT_FAR * orbit.whole()).max(LIFT);
        self.lift = lift;
        self.orbit = Some(orbit);

        if let Some(old) = self.board.take() {
            old.free();
        }
        if let Some(old) = self.figures.take() {
            old.free();
        }
        let mut me: Gd<Node3D> = self.to_gd().upcast();
        let mirror = self.mirror.as_ref().map(Mirror::textures);
        let mirror = mirror.unwrap_or_default();
        self.board = Some(Board::new(&mut me, size, mirror));
        if let Some(set) = &mut self.set {
            set.set_lift(lift);
        }
        self.figures = Some(Figures::new(&mut me, lift));
        self.use_colors();

        let seed = godot::classes::Time::singleton().get_unix_time_from_system() as u64;
        self.play = Some(Play::new(config, seed));
        self.words = None;
        if let Some(thoughts) = &mut self.thoughts {
            thoughts.clear();
        }
        self.let_go();
        self.show_position(false);
    }

    /// Nothing is chosen, and nothing is in the hand. A piece in the hand goes back to its square.
    fn let_go(&mut self) {
        self.drop_piece(None);
        if let Some((from, _)) = self.promotion.take() {
            self.put_back(from);
        }
        self.chosen = None;
    }

    fn show_position(&mut self, moving: bool) {
        self.rest = 0.0;
        if let (Some(figures), Some(set), Some(play)) = (&mut self.figures, &self.set, &self.play) {
            figures.show(set, play.position(), moving);
        }
    }

    /// All that goes on without the mouse.
    fn step(&mut self, seconds: f32) {
        let commands = self.ui.as_ref().map(Ui::commands).unwrap_or_default();
        for command in commands {
            self.command(command);
        }
        // A release over the panel does not come to us.
        if self.press.is_some() && self.self_test.is_none() {
            let held = Input::singleton().is_mouse_button_pressed(MouseButton::LEFT);
            if !held {
                self.drop_piece(None);
            }
        }
        self.rest += seconds;
        let (Some(figures), Some(play)) = (&mut self.figures, &mut self.play) else {
            return;
        };
        figures.update(seconds);
        if let (Some(thoughts), Some(set)) = (&mut self.thoughts, &self.set) {
            thoughts.update(seconds, set, play, !figures.is_moving());
        }
        if let Some(t) = play.thinking() {
            if self.words.as_ref().is_none_or(|w| w.0 != t.nodes) {
                self.words = Some((t.nodes, play.thought(&t)));
            }
        }
        let seen = self.thoughts.as_ref().is_none_or(Thoughts::is_seen);
        // In a picture the computer only thinks.
        let ready = self.rest > PAUSE && !figures.is_moving() && seen && self.args.shot.is_none();
        if ready && play.poll().is_some() {
            self.let_go();
            self.show_position(true);
        }
        self.show_marks();
        if let (Some(ui), Some(play)) = (&mut self.ui, &self.play) {
            ui.show(play);
            ui.show_pieces(self.set_now);
            if let Some(thoughts) = &self.thoughts {
                ui.show_thought(thoughts.show, self.words.as_ref().map(|w| w.1.as_str()));
            }
        }
    }

    fn command(&mut self, command: Command) {
        let (Some(play), Some(ui)) = (&mut self.play, &mut self.ui) else {
            return;
        };
        match command {
            Command::AskNew => ui.ask_new(play.config()),
            Command::Help if ui.is_help() => ui.close(),
            Command::Help => ui.show_help(),
            Command::New(config) => {
                ui.close();
                self.new_game(config);
            }
            Command::Undo | Command::Forward => {
                ui.close();
                let done = match command {
                    Command::Undo => play.undo(),
                    _ => play.forward(),
                };
                self.let_go();
                if done {
                    self.words = None;
                    self.show_position(true);
                }
            }
            Command::Hurry => {
                play.hurry();
                if let Some(thoughts) = &mut self.thoughts {
                    thoughts.hurry();
                }
            }
            Command::StartAuto => {
                play.start_auto();
                self.let_go();
            }
            Command::StopAuto => {
                play.stop_auto();
                self.words = None;
            }
            Command::Thinking(show) => {
                if let Some(thoughts) = &mut self.thoughts {
                    thoughts.show = show;
                }
            }
            Command::Pieces(number) => self.change_set(number),
            Command::Level(level) => play.set_level(level),
            Command::Classic => {
                if let Some(orbit) = &mut self.orbit {
                    orbit.classic();
                }
            }
            Command::Flip => {
                if let Some(orbit) = &mut self.orbit {
                    orbit.flip();
                }
            }
            Command::Promote(kind) => {
                ui.close();
                let Some((from, to)) = self.promotion.take() else {
                    return;
                };
                let mv = play
                    .moves_from(from)
                    .find(|m| m.to == to && m.promotion() == Some(kind));
                if let Some(mv) = mv {
                    self.make(mv);
                }
            }
            Command::Cancel => {
                ui.close();
                let press = self.press;
                self.let_go();
                // The button is still down, but it must not turn the view now.
                self.press = press.filter(|p| p.piece.is_some()).map(|p| Press {
                    piece: None,
                    moved: true,
                    over: true,
                    ..p
                });
            }
        }
    }

    fn key(&mut self, e: &Gd<InputEventKey>) {
        let Some(ui) = &mut self.ui else { return };
        let chord = e.is_ctrl_pressed() || e.is_meta_pressed();
        // The sign, because its key is not the same on all keyboards.
        let is_help_key = e.get_unicode() == '?' as u32;
        match e.get_keycode() {
            Key::ESCAPE => {
                // With an open window, Esc only closes the window.
                if !ui.is_asking() && self.play.as_ref().is_some_and(Play::is_auto) {
                    ui.send(Command::StopAuto);
                }
                ui.send(Command::Cancel);
            }
            _ if is_help_key && (ui.is_help() || !ui.is_asking()) => ui.send(Command::Help),
            _ if ui.is_asking() => {}
            Key::Z if chord && e.is_shift_pressed() => ui.send(Command::Forward),
            Key::Z if chord => ui.send(Command::Undo),
            _ if chord => {}
            Key::LEFT => ui.send(Command::Undo),
            Key::RIGHT => ui.send(Command::Forward),
            Key::SPACE => ui.send(Command::Hurry),
            Key::A => ui.send(Command::StartAuto),
            Key::C => ui.send(Command::Classic),
            Key::F => ui.send(Command::Flip),
            Key::N => ui.send(Command::AskNew),
            Key::H => ui.toggle_panel(),
            Key::T => {
                let show = self.thoughts.as_ref().map_or(Show::Off, |t| t.show);
                ui.send(Command::Thinking(show.next()));
            }
            Key::P if !self.sets.is_empty() => {
                ui.send(Command::Pieces((self.set_now + 1) % self.sets.len()));
            }
            _ => {}
        }
    }

    /// The move of a human.
    pub fn make(&mut self, mv: Move) {
        if let Some(play) = &mut self.play {
            play.play(mv);
        }
        self.let_go();
        self.show_position(true);
    }

    /// Moves a piece to a square, if that is legal.
    fn try_move(&mut self, from: Sq, to: Sq) -> bool {
        let Some(play) = &self.play else { return false };
        let Some(mv) = play.moves_from(from).find(|m| m.to == to) else {
            return false;
        };
        if mv.promotion().is_none() {
            self.make(mv);
        } else if let (Some(ui), Some(set)) = (&mut self.ui, &self.set) {
            self.promotion = Some((from, to));
            ui.ask_promotion(set, play.position().side());
        }
        true
    }

    fn put_back(&mut self, sq: Sq) {
        if let (Some(figures), Some(play)) = (&mut self.figures, &self.play) {
            figures.put_back(play.position(), sq);
        }
    }

    /// The ray from the eye through a pixel.
    fn ray(&self, pixel: Vector2) -> Option<(Vector3, Vector3)> {
        let camera = self.camera.as_ref()?;
        Some((
            camera.project_ray_origin(pixel),
            camera.project_ray_normal(pixel),
        ))
    }

    /// The place on a level at height `y` that is under the pixel.
    fn level_at(&self, pixel: Vector2, y: f32) -> Option<Vector3> {
        let (eye, way) = self.ray(pixel)?;
        (way.y < -0.01).then(|| eye + way * ((y - eye.y) / way.y))
    }

    fn square_under(&self, pixel: Vector2) -> Option<Sq> {
        self.square_of(self.level_at(pixel, 0.0)?)
    }

    fn square_of(&self, place: Vector3) -> Option<Sq> {
        let position = self.play.as_ref()?.position();
        let (file, rank) = square_at(position.size(), place)?;
        Some(position.geometry().sq(file, rank))
    }

    fn piece_under(&self, pixel: Vector2) -> Option<Sq> {
        let (eye, way) = self.ray(pixel)?;
        Some(self.figures.as_ref()?.pick(eye, way)?.0)
    }

    /// The hand takes a piece at this pixel.
    fn grab(&self, sq: Sq, pixel: Vector2) -> Option<Grab> {
        let (eye, way) = self.ray(pixel)?;
        let figures = self.figures.as_ref()?;
        let hit = figures.pick(eye, way).filter(|hit| hit.0 == sq);
        // Or the pointer is on the square, beside the piece.
        let mut at = hit.map(|hit| hit.1).or_else(|| self.level_at(pixel, 0.0))?;
        let mut pixels = Vector2::ZERO;
        // A low eye sees a high level from the side, or from below. So go down from the point.
        let highest = eye.y * HAND_LEVEL;
        if at.y > highest {
            at.y = highest;
            pixels = self.camera.as_ref()?.unproject_position(at) - pixel;
        }
        let foot = figures.foot(sq)?;
        Some(Grab {
            from_foot: Vector3::new(at.x - foot.x, 0.0, at.z - foot.z),
            level: at.y,
            pixels,
        })
    }

    /// The place on the board for the foot of a piece in the hand. The hand moves at the height
    /// where it took the piece, so the piece does not jump to the board far behind the pointer.
    fn below(&self, grab: Grab, pixel: Vector2) -> Option<Vector3> {
        Some(self.level_at(pixel + grab.pixels, grab.level)? - grab.from_foot)
    }

    /// What a click at this pixel means: the piece that is seen there, if it can be taken in
    /// the hand or captured. Else the square of the board.
    fn aim(&self, pixel: Vector2) -> Option<Sq> {
        let play = self.play.as_ref()?;
        let useful = |sq: &Sq| {
            let target = |from| play.moves_from(from).any(|m| m.to == *sq);
            play.is_mine(*sq) || self.chosen.is_some_and(target)
        };
        self.piece_under(pixel)
            .filter(useful)
            .or_else(|| self.square_under(pixel))
    }

    fn mouse_button(&mut self, e: &Gd<InputEventMouseButton>) {
        let at = e.get_position();
        self.pointer = at;
        let keys = e.is_shift_pressed()
            || e.is_ctrl_pressed()
            || e.is_meta_pressed()
            || e.is_alt_pressed();
        match (e.get_button_index(), e.is_pressed()) {
            (MouseButton::WHEEL_UP, true) => self.act(Act::Zoom(WHEEL_ZOOM), at),
            (MouseButton::WHEEL_DOWN, true) => self.act(Act::Zoom(1.0 / WHEEL_ZOOM), at),
            // With a key the mouse is for the camera.
            (MouseButton::LEFT, true) => {
                let mine = |sq: &Sq| self.play.as_ref().is_some_and(|p| p.is_mine(*sq));
                let piece = self.aim(at).filter(mine).filter(|_| !keys);
                let grab = piece.and_then(|sq| self.grab(sq, at));
                self.press = Some(Press {
                    piece,
                    grab: grab.unwrap_or_default(),
                    again: piece.is_some() && piece == self.chosen,
                    way: Vector2::ZERO,
                    moved: keys,
                    over: false,
                });
                if piece.is_some() {
                    self.chosen = piece;
                }
            }
            (MouseButton::LEFT, false) => self.release(at),
            _ => {}
        }
    }

    fn release(&mut self, at: Vector2) {
        let Some(press) = self.press else { return };
        if press.moved {
            // The square below the piece, not the one behind the pointer.
            let place = press.piece.and_then(|_| self.below(press.grab, at));
            let to = place.and_then(|place| self.square_of(place));
            self.drop_piece(to);
            return;
        }
        self.press = None;
        if press.piece.is_some() {
            if press.again {
                self.chosen = None;
            }
            return;
        }
        let from = self.chosen.take();
        if let (Some(from), Some(to)) = (from, self.aim_with(from, at)) {
            self.try_move(from, to);
        }
    }

    fn aim_with(&mut self, chosen: Option<Sq>, at: Vector2) -> Option<Sq> {
        self.chosen = chosen;
        let to = self.aim(at);
        self.chosen = None;
        to
    }

    /// The end of a drag. None: the piece goes back.
    fn drop_piece(&mut self, to: Option<Sq>) {
        let Some(press) = self.press.take() else {
            return;
        };
        let Some(from) = press.piece.filter(|_| press.moved) else {
            return;
        };
        self.chosen = None;
        if !to.is_some_and(|to| self.try_move(from, to)) {
            self.put_back(from);
        }
    }

    fn mouse_moved(&mut self, e: &Gd<InputEventMouseMotion>) {
        self.pointer = e.get_position();
        let held = |b: MouseButtonMask| e.get_button_mask().ord() & b.ord() != 0;
        let right = held(MouseButtonMask::RIGHT);
        if let Some(press) = &mut self.press {
            if press.over {
                return;
            }
            press.way += e.get_relative();
            press.moved |= press.way.length() > CLICK;
            if !press.moved {
                return;
            }
            if let Some(sq) = press.piece {
                let grab = press.grab;
                if let (Some(over), Some(figures)) =
                    (self.below(grab, self.pointer), &mut self.figures)
                {
                    figures.hold(sq, over);
                }
                return;
            }
        }
        if right || held(MouseButtonMask::LEFT) || held(MouseButtonMask::MIDDLE) {
            let keys = Keys {
                shift: e.is_shift_pressed(),
                ctrl: e.is_ctrl_pressed() || e.is_meta_pressed(),
            };
            let act = drag(e.get_relative(), mouse_scale(), right, keys);
            self.act(act, e.get_position());
        }
    }

    /// Moves the camera.
    pub fn act(&mut self, act: Act, at: Vector2) {
        let window = self.window_size();
        let Some(orbit) = &mut self.orbit else { return };
        match act {
            Act::Turn(pixels) => orbit.turn(pixels),
            Act::Pan(pixels) => orbit.pan(pixels, window.y),
            Act::Zoom(factor) => {
                let from_middle = (at - window / 2.0) * 2.0 / window.y;
                orbit.zoom(factor, Vector2::new(from_middle.x, -from_middle.y));
            }
        }
    }

    fn show_marks(&mut self) {
        let Some(play) = &self.play else { return };
        let position = play.position();
        let geo = position.geometry();
        let files = position.size().files() as usize;
        let mut marks = vec![0; files * position.size().ranks() as usize];
        let mut add = |sq: Sq, m: u8| {
            marks[geo.rank(sq) as usize * files + geo.file(sq) as usize] |= m;
        };
        if let Some(mv) = play.last_move() {
            add(mv.from, mark::LAST);
            add(mv.to, mark::LAST);
        }
        if let Some(sq) = play.in_check() {
            add(sq, mark::CHECK);
        }
        if let Some(from) = self.chosen {
            add(from, mark::CHOSEN);
            for mv in play.moves_from(from) {
                let taken = position.at(mv.to).is_some();
                add(mv.to, if taken { mark::CAPTURE } else { mark::TARGET });
            }
        }
        if let Some((from, to)) = self.promotion {
            add(from, mark::CHOSEN);
            add(to, mark::CHOSEN);
        }
        let asks = self.ui.as_ref().is_some_and(Ui::is_asking);
        let dragging = self.press.is_some_and(|p| p.moved);
        if !asks {
            // In the hand: the square where the piece would go. Else a piece that can move.
            let hover = match self.press {
                Some(p) if p.moved => p.piece.and_then(|from| {
                    let to = self.square_of(self.below(p.grab, self.pointer)?)?;
                    play.moves_from(from).any(|m| m.to == to).then_some(to)
                }),
                _ => self.aim(self.pointer),
            };
            let useful = |sq: &Sq| dragging || play.moves_from(*sq).next().is_some();
            if let Some(sq) = hover.filter(useful) {
                add(sq, mark::HOVER);
            }
        }
        if let Some(board) = &mut self.board {
            board.mark(marks);
        }
    }

    /// The state that the command line asks for.
    fn pose_for_picture(&mut self) {
        let Args {
            moves, choose, ask, ..
        } = self.args.clone();
        self.pointer = Vector2::new(-1.0, -1.0);
        let find = |p: &Position, name: &str| p.clone().parse_move(name);
        let count = moves.len();
        for (i, name) in moves.into_iter().enumerate() {
            if i + 1 == count && self.args.after.is_some() {
                self.show_position(false);
            }
            let play = self.play.as_mut().expect("made before");
            match find(play.position(), &name) {
                Some(mv) if play.is_open() => play.play(mv),
                _ => godot_error!("--moves: {name} is not legal"),
            }
        }
        if self.args.thinking.is_some() && self.args.shot.is_some() {
            self.play
                .as_mut()
                .expect("made before")
                .hand_over(Level::new(6));
        }
        self.show_position(self.args.after.is_some());
        if let (Some(after), Some(figures)) = (self.args.after, &mut self.figures) {
            figures.update(after);
        }
        if let (Some(name), Some(play)) = (choose, &self.play) {
            self.chosen = play.position().parse_sq(&name);
        }
        let (Some(ui), Some(play), Some(set)) = (&mut self.ui, &self.play, &self.set) else {
            return;
        };
        match ask.as_deref() {
            Some("new") => ui.ask_new(play.config()),
            Some("help") => ui.show_help(),
            Some(_) => ui.ask_promotion(set, play.position().side()),
            None => {}
        }
    }

    fn place_camera(&mut self) {
        if let (Some(orbit), Some(camera)) = (&self.orbit, &mut self.camera) {
            camera.look_at_from_position(orbit.eye(), orbit.target());
        }
        let window = self.window_size();
        if let (Some(mirror), Some(camera)) = (&mut self.mirror, &self.camera) {
            mirror.follow(camera, window);
        }
    }

    fn save_picture(&self, file: &str) {
        let image = self
            .base()
            .get_viewport()
            .and_then(|v| v.get_texture())
            .and_then(|t| t.get_image());
        let ok = image.is_some_and(|i| i.save_png(file) == godot::global::Error::OK);
        if !ok {
            godot_error!("no picture saved to {file}");
        }
        let code = if ok { 0 } else { 1 };
        self.base().get_tree().quit_ex().exit_code(code).done();
    }
}
