//! `--self-test`: a robot mouse plays in the real window, and checks the game after each step.

use chesscore::{Kind, Level, Sq};
use godot::classes::{InputEventKey, InputEventMouseButton, InputEventMouseMotion, OptionButton};
use godot::global::{Key, MouseButton, MouseButtonMask};
use godot::prelude::*;

use crate::board::square_centre;
use crate::game::ChessGame;
use crate::play::{Config, Player};
use crate::thoughts::Show;
use crate::ui::Command;

/// All must be done after this many seconds.
const LIMIT: f32 = 45.0;

#[derive(Default)]
pub struct SelfTest {
    step: usize,
    wait: u32,
    seconds: f32,
    /// To do in the coming frames, last one first.
    mouse: Vec<Mouse>,
    yaw: f32,
}

#[derive(Clone, Copy)]
enum Mouse {
    /// Press or release at a place on the board.
    Button(Vector2, bool),
    Move(Vector2, Vector2),
    Key(char),
}

impl SelfTest {
    pub fn step(&mut self, game: &mut ChessGame, seconds: f32) {
        self.seconds += seconds;
        if self.seconds > LIMIT {
            return self.end(game, Err("too slow".into()));
        }
        if let Some(mouse) = self.mouse.pop() {
            return push(game, mouse);
        }
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        match self.next(game) {
            // Not ready yet: the same step again.
            Ok(false) => {}
            Ok(true) => {
                self.step += 1;
                self.wait = self.wait.max(3);
            }
            Err(e) => {
                let e = format!("step {}: {e}", self.step);
                self.end(game, Err(e));
            }
        }
    }

    fn next(&mut self, game: &mut ChessGame) -> Result<bool, String> {
        let check = |ok: bool, what: &str| if ok { Ok(true) } else { Err(what.to_string()) };
        let count = |g: &ChessGame| g.play.as_ref().map_or(0, |p| p.names().len());
        let send = |g: &ChessGame, c: Command| g.ui.as_ref().unwrap().send(c);
        // The computer has moved, and all pieces stand.
        let calm =
            |g: &ChessGame, n: usize| count(g) == n && !g.figures.as_ref().unwrap().is_moving();
        match self.step {
            0 => {
                // With no screen, the window is very small.
                let mut window = game.base_tree().get_root();
                window.set_size(Vector2i::new(1600, 1000));
                send(game, Command::Level(Level::new(1)));
                self.wait = 20;
                Ok(true)
            }
            // Click a pawn, then click its target.
            1 => self.click(game, 4, 1),
            2 => check(
                game.chosen == Some(sq(game, 4, 1)),
                "the pawn is not chosen",
            ),
            3 => self.click(game, 4, 3),
            4 => check(count(game) >= 1 && game.chosen.is_none(), "no pawn move"),
            5 => Ok(calm(game, 2)),
            // Drag a knight.
            6 => self.drag(game, (2, 0), (3, 2)),
            7 => check(count(game) >= 3, "no knight move"),
            8 => Ok(calm(game, 4)),
            // Drag to a square that is not legal.
            9 => self.drag(game, (1, 0), (5, 5)),
            10 => check(count(game) == 4, "an illegal move was made"),
            11 => {
                send(game, Command::Undo);
                Ok(true)
            }
            12 => Ok(calm(game, 2)),
            13 => {
                send(game, Command::Forward);
                Ok(true)
            }
            14 => Ok(calm(game, 4)),
            // A drag from an empty square turns the view.
            15 => {
                self.yaw = game.orbit.as_ref().unwrap().eye().x;
                self.drag(game, (4, 5), (8, 5))
            }
            16 => {
                let x = game.orbit.as_ref().unwrap().eye().x;
                check((x - self.yaw).abs() > 0.1, "the view did not turn")?;
                check(count(game) == 4, "a drag of the view made a move")
            }
            // Another size, and the computer has white.
            17 => {
                let mut config = Config::for_size("12x14".parse().unwrap());
                config.players = [Player::Computer, Player::Human];
                config.level = Level::new(1);
                send(game, Command::New(config));
                Ok(true)
            }
            18 => Ok(calm(game, 1)),
            // On this board a pawn can go four squares.
            19 => self.drag(game, (5, 12), (5, 8)),
            20 => check(count(game) >= 2, "black has no pawn move"),
            21 => Ok(calm(game, 3)),
            // Two humans: a white pawn goes to d9, and takes the knight on c10.
            22 => {
                let mut config = Config::for_size("10x10".parse().unwrap());
                config.players = [Player::Human; 2];
                send(game, Command::New(config));
                Ok(true)
            }
            23 => {
                let moves = "b2b4 i9i8 b4b5 i8i7 b5b6 i7i6 b6b7 c9c8 b7c8 i6i5 c8d9 i5i4";
                for name in moves.split(' ') {
                    let mut position = game.play.as_ref().unwrap().position().clone();
                    let mv = position.parse_move(name).ok_or(name)?;
                    game.make(mv);
                }
                Ok(true)
            }
            24 => Ok(calm(game, 12)),
            25 => self.click(game, 3, 8),
            26 => self.click(game, 2, 9),
            27 => {
                check(game.ui.as_ref().unwrap().is_asking(), "no question")?;
                check(count(game) == 12, "it did not wait for the answer")?;
                send(game, Command::Promote(Kind::Rook));
                Ok(true)
            }
            28 => Ok(calm(game, 13)),
            29 => {
                let play = game.play.as_ref().unwrap();
                check(play.names()[12].starts_with("dxc10=R"), "not a rook")
            }
            // The table of keys opens and closes.
            30 | 32 => {
                self.mouse = vec![Mouse::Key('?')];
                Ok(true)
            }
            31 => check(game.ui.as_ref().unwrap().is_help(), "no table of keys"),
            33 => check(
                !game.ui.as_ref().unwrap().is_asking(),
                "the table is still open",
            ),
            // On the last move, forward gives the turn to the computer. Then we are black.
            34 => {
                let mut config = Config::for_size("10x10".parse().unwrap());
                config.level = Level::new(1);
                send(game, Command::New(config));
                Ok(true)
            }
            35 => {
                self.yaw = game.orbit.as_ref().unwrap().eye().x;
                send(game, Command::Forward);
                self.wait = 60;
                Ok(true)
            }
            36 => Ok(calm(game, 1)),
            37 => {
                let x = game.orbit.as_ref().unwrap().eye().x;
                check((x - self.yaw).abs() < 0.01, "the board turned by itself")?;
                self.mouse = vec![Mouse::Key('f')];
                self.wait = 60;
                Ok(true)
            }
            38 => {
                let x = game.orbit.as_ref().unwrap().eye().x;
                check((x + self.yaw).abs() < 0.2, "the board is not flipped")?;
                self.drag(game, (4, 8), (4, 6))
            }
            39 => check(count(game) >= 2, "black cannot move"),
            40 => Ok(calm(game, 3)),
            // The thoughts are seen before the move, and go away after it.
            41 => {
                send(game, Command::Thinking(Show::Subtle));
                self.drag(game, (3, 8), (3, 7))
            }
            42 => {
                let t = game.thoughts.as_ref().unwrap();
                Ok(t.count() == (1, 0) || t.count().0 > 1 && t.count().1 == 0)
            }
            43 => {
                check(count(game) == 4, "the move came before the thoughts")?;
                send(game, Command::Thinking(Show::Full));
                Ok(true)
            }
            44 => Ok(calm(game, 5) && game.thoughts.as_ref().unwrap().count() == (0, 0)),
            // With no thoughts it only plays.
            45 => {
                send(game, Command::Thinking(Show::Off));
                self.drag(game, (6, 8), (6, 7))
            }
            46 => {
                let t = game.thoughts.as_ref().unwrap();
                check(t.count() == (0, 0), "thoughts, but they are off")?;
                Ok(calm(game, 7))
            }
            // Another width selects its usual setup, but keeps a special one.
            47 => {
                send(game, Command::AskNew);
                Ok(true)
            }
            48 => {
                let lists = game.ui.as_ref().unwrap().lists();
                let [files, _, sides, ..] = &lists[..] else {
                    return Err("no lists for a new game".into());
                };
                let pick = |list: &Gd<OptionButton>, item: &str| {
                    let mut list = list.clone();
                    let mut all = 0..list.get_item_count();
                    let i = all
                        .find(|&i| list.get_item_text(i).to_string() == item)
                        .ok_or(format!("no {item}"))?;
                    list.select(i);
                    list.signals().item_selected().emit(i as i64);
                    Ok::<(), String>(())
                };
                let see = |chosen: &str| {
                    let now = sides.get_text().to_string();
                    check(now == chosen, &format!("setup: {now}, not {chosen}"))
                };
                see("Empty")?;
                pick(files, "14")?;
                see("Normal pieces")?;
                pick(sides, "Queens")?;
                pick(files, "16")?;
                see("Queens")?;
                send(game, Command::Cancel);
                Ok(true)
            }
            // A capture: the taker changes its look, and the taken piece lies beside the board.
            49 => {
                let mut config = Config::for_size("10x10".parse().unwrap());
                config.players = [Player::Human; 2];
                send(game, Command::New(config));
                Ok(true)
            }
            50 => {
                check(looks(game) == (0, 0, 0), "captured pieces in a new game")?;
                for name in ["e2e4", "d9d7", "e4e5", "d7d6", "e5d6"] {
                    let mut position = game.play.as_ref().unwrap().position().clone();
                    let mv = position.parse_move(name).ok_or(name)?;
                    game.make(mv);
                }
                Ok(true)
            }
            51 => Ok(calm(game, 5)),
            52 => {
                check(looks(game) == (1, 0, 1), "the capture is not shown")?;
                // Another set, if there is one. All else stays.
                self.mouse = vec![Mouse::Key('p')];
                Ok(true)
            }
            53 => {
                check(
                    game.set_now != 0 || game.sets.len() == 1,
                    "not another piece set",
                )?;
                check(looks(game) == (1, 0, 1), "a new set changed the captures")?;
                send(game, Command::Pieces(0));
                send(game, Command::Undo);
                Ok(true)
            }
            54 => Ok(calm(game, 4)),
            55 => check(looks(game) == (0, 0, 0), "undo keeps the capture"),
            56 => {
                send(game, Command::Forward);
                Ok(true)
            }
            57 => Ok(calm(game, 5)),
            58 => check(looks(game) == (1, 0, 1), "redo does not show the capture"),
            // After some seconds the taker is normal again.
            59 => Ok(looks(game) == (0, 0, 1)),
            _ => {
                self.end(game, Ok(()));
                Ok(false)
            }
        }
    }

    fn click(&mut self, game: &ChessGame, file: u8, rank: u8) -> Result<bool, String> {
        let at = pixel(game, file, rank)?;
        self.mouse = vec![Mouse::Button(at, false), Mouse::Button(at, true)];
        Ok(true)
    }

    fn drag(&mut self, game: &ChessGame, from: (u8, u8), to: (u8, u8)) -> Result<bool, String> {
        let from = pixel(game, from.0, from.1)?;
        let to = pixel(game, to.0, to.1)?;
        const STEPS: i32 = 5;
        let part = (to - from) / STEPS as f32;
        self.mouse = vec![Mouse::Button(to, false)];
        let moves = (1..=STEPS).rev();
        self.mouse
            .extend(moves.map(|i| Mouse::Move(from + part * i as f32, part)));
        self.mouse.push(Mouse::Button(from, true));
        Ok(true)
    }

    fn end(&mut self, game: &mut ChessGame, result: Result<(), String>) {
        let code = match result {
            Ok(()) => {
                godot_print!("self-test: ok");
                0
            }
            Err(e) => {
                godot_error!("self-test: {e}");
                1
            }
        };
        self.wait = u32::MAX;
        game.base_tree().quit_ex().exit_code(code).done();
    }
}

/// `Figures::count`.
fn looks(game: &ChessGame) -> (usize, usize, usize) {
    game.figures.as_ref().unwrap().count()
}

fn sq(game: &ChessGame, file: u8, rank: u8) -> Sq {
    game.play
        .as_ref()
        .unwrap()
        .position()
        .geometry()
        .sq(file, rank)
}

/// A little above the middle of the square: on the foot of a piece.
fn pixel(game: &ChessGame, file: u8, rank: u8) -> Result<Vector2, String> {
    let size = game.play.as_ref().unwrap().position().size();
    let at = square_centre(size, file, rank);
    let pixel = game.camera.as_ref().unwrap().unproject_position(at);
    let window = game.window_size();
    let seen = pixel.x > 0.0 && pixel.y > 0.0 && pixel.x < window.x && pixel.y < window.y;
    seen.then_some(pixel)
        .ok_or(format!("{file},{rank} is not in the window"))
}

fn push(game: &mut ChessGame, mouse: Mouse) {
    let event: Gd<godot::classes::InputEvent> = match mouse {
        Mouse::Button(at, down) => {
            let mut e = InputEventMouseButton::new_gd();
            e.set_button_index(MouseButton::LEFT);
            e.set_pressed(down);
            e.set_position(at);
            e.upcast()
        }
        Mouse::Key(c) => {
            let mut e = InputEventKey::new_gd();
            e.set_unicode(c as u32);
            if c.is_ascii_alphabetic() {
                e.set_keycode(Key::from_ord(c.to_ascii_uppercase() as i32));
            }
            e.set_pressed(true);
            e.upcast()
        }
        Mouse::Move(at, by) => {
            let mut e = InputEventMouseMotion::new_gd();
            e.set_button_mask(MouseButtonMask::LEFT);
            e.set_position(at);
            e.set_relative(by);
            e.upcast()
        }
    };
    // After this frame: the game node is in use now.
    let mut view = game.base_viewport();
    view.call_deferred("push_input", &[event.to_variant(), true.to_variant()]);
}
