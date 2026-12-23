//! What the computer thinks, shown on the board: ribbons of light from a piece to its target.
//! A wide ribbon had much search work. The best line goes on for some moves of both sides,
//! and at each of them a ghost of the piece goes along the ribbon. Later moves are weaker.

use chesscore::{Candidate, Color as Side, Kind, Move, MoveKind, Piece, Position, Sq};
use godot::classes::{MeshInstance3D, PlaneMesh, Shader, ShaderMaterial};
use godot::prelude::*;

use crate::board::square_centre;
use crate::pieces::PieceSet;
use crate::play::Play;

/// The low levels find a move in a moment. Show it for this many seconds before they play it.
const LOOK: f32 = 0.9;
/// At most this many ribbons for the next move.
const MOST: usize = 3;
/// This many half moves of the best line: three moves of each side.
const AHEAD: usize = 6;
/// Each half move is this much weaker than the one before it.
const FADE: f32 = 0.82;
/// The width of the ribbons after the first move.
const LATER: f32 = 0.6;
/// Seconds for a ribbon to grow, and for its ghost to go along it.
const GROW: f32 = 0.4;
/// The next half move starts when this part of the one before it has grown.
const OVERLAP: f32 = 0.6;
/// How far to the side the ribbon of a knight goes.
const BEND: f32 = 0.32;
/// A ghost is this high above a piece that it takes: two pieces in one place look bad.
const OVER: f32 = 0.62;
/// Above the labels, and below the feet of the pieces.
const HEIGHT: f32 = 0.006;
/// Room around a ribbon for its soft edge and the light at the target.
const ROOM: f32 = 0.55;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Show {
    #[default]
    Off,
    /// Only the ribbons, and weaker.
    Subtle,
    /// Also the ghost, and words in the panel.
    Full,
}

impl Show {
    pub const ALL: [Show; 3] = [Show::Off, Show::Subtle, Show::Full];

    pub fn name(self) -> &'static str {
        match self {
            Show::Off => "off",
            Show::Subtle => "subtle",
            Show::Full => "full",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % 3]
    }

    fn strength(self) -> f32 {
        match self {
            Show::Off => 0.0,
            Show::Subtle => 0.5,
            Show::Full => 0.9,
        }
    }
}

/// A value that goes softly to another one.
#[derive(Clone, Copy, Default)]
struct Soft {
    now: f32,
    want: f32,
}

impl Soft {
    fn step(&mut self, seconds: f32, speed: f32) -> f32 {
        self.now += (self.want - self.now) * (1.0 - (-speed * seconds).exp());
        self.now
    }

    fn is_gone(&self) -> bool {
        self.want == 0.0 && self.now < 0.01
    }
}

/// One half move of the best line.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    mv: Move,
    piece: Piece,
    takes: bool,
    /// No earlier step has a ghost on this square.
    free: bool,
}

/// The side, from, to, and if it takes a piece.
type Way = (Side, Sq, Sq, bool);

/// Something that starts after a time and then grows from 0 to 1.
#[derive(Clone, Copy, Default)]
struct Growth {
    wait: f32,
    done: f32,
}

impl Growth {
    fn step(&mut self, seconds: f32) -> f32 {
        let over = (seconds - self.wait).max(0.0);
        self.wait = (self.wait - seconds).max(0.0);
        self.done = (self.done + over / GROW).min(1.0);
        self.done * (2.0 - self.done)
    }

    /// Seconds until the next half move can start.
    fn left(&self) -> f32 {
        self.wait + (OVERLAP - self.done).max(0.0) * GROW
    }
}

struct Ribbon {
    way: Way,
    node: Gd<MeshInstance3D>,
    paint: Gd<ShaderMaterial>,
    weight: Soft,
    fade: f32,
    growth: Growth,
}

struct Ghost {
    piece: Piece,
    way: Way,
    /// Where it starts and ends, with the height of the node.
    from: Vector3,
    to: Vector3,
    node: Gd<MeshInstance3D>,
    paint: Gd<ShaderMaterial>,
    strength: Soft,
    growth: Growth,
}

pub struct Thoughts {
    root: Gd<Node3D>,
    pub show: Show,
    ribbons: Vec<Ribbon>,
    ghosts: Vec<Ghost>,
    /// The player sees the thoughts about this move for so many seconds.
    seen: f32,
}

impl Thoughts {
    pub fn new(parent: &mut Gd<Node3D>) -> Self {
        let mut root = Node3D::new_alloc();
        root.set_name("Thoughts");
        parent.add_child(&root);
        Self {
            root,
            show: Show::default(),
            ribbons: vec![],
            ghosts: vec![],
            seen: 0.0,
        }
    }

    /// For another board: nothing stays.
    pub fn clear(&mut self) {
        for r in self.ribbons.drain(..) {
            r.node.free();
        }
        for g in self.ghosts.drain(..) {
            g.node.free();
        }
        self.seen = 0.0;
    }

    /// The computer can play now.
    pub fn is_seen(&self) -> bool {
        self.show == Show::Off || self.seen >= LOOK
    }

    /// Ribbons and ghosts on the board now.
    pub fn count(&self) -> (usize, usize) {
        (self.ribbons.len(), self.ghosts.len())
    }

    /// The player does not want to wait.
    pub fn hurry(&mut self) {
        self.seen = LOOK;
    }

    /// `still`: no piece moves now. While one moves, old thoughts go away and none come.
    pub fn update(&mut self, seconds: f32, set: &PieceSet, play: &Play, still: bool) {
        for r in &mut self.ribbons {
            r.weight.want = 0.0;
        }
        for g in &mut self.ghosts {
            g.strength.want = 0.0;
        }
        let news = play.thinking().filter(|_| still && self.show != Show::Off);
        match news {
            Some(news) => {
                let pos = play.position();
                let main = main_moves(&news.candidates);
                let steps = steps_ahead(pos, &news.line);
                let mut fade = 1.0;
                let mut wait = 0.0;
                for (i, step) in steps.iter().enumerate() {
                    let weight = match i {
                        0 => main.first().map_or(1.0, |m| m.1),
                        _ => LATER,
                    };
                    let growth = self.want_ribbon(pos, *step, weight, fade, wait);
                    if step.free && self.show == Show::Full {
                        self.want_ghost(pos, set, *step, fade, growth);
                    }
                    wait = growth.left();
                    fade *= FADE;
                }
                // The other moves that it looks at.
                for (mv, weight) in main.iter().skip(1) {
                    if let Some(step) = steps_ahead(pos, &[*mv]).first() {
                        self.want_ribbon(pos, *step, *weight, 1.0, 0.0);
                    }
                }
                // The time to look starts when all the line is there.
                if wait == 0.0 || self.seen > 0.0 {
                    self.seen += seconds;
                }
            }
            None => self.seen = 0.0,
        }

        let strength = self.show.strength();
        for r in &mut self.ribbons {
            // They go away faster than they come.
            let speed = if r.weight.want == 0.0 { 14.0 } else { 5.0 };
            let weight = r.weight.step(seconds, speed);
            let soft = r.growth.step(seconds);
            let mut set = |name: &str, v: f32| r.paint.set_shader_parameter(name, &v.to_variant());
            set("width", 0.05 + 0.13 * weight);
            set(
                "strength",
                r.fade * strength.max(0.4) * (0.25 + 0.75 * weight) * (weight * 6.0).min(1.0),
            );
            set("grown", soft);
        }
        for g in &mut self.ghosts {
            let speed = if g.strength.want == 0.0 { 14.0 } else { 7.0 };
            let soft = g.growth.step(seconds);
            // It is not there before it starts.
            let now = match g.growth.wait > 0.0 {
                true if g.strength.want > 0.0 => 0.0,
                _ => g.strength.step(seconds, speed),
            };
            g.paint.set_shader_parameter("strength", &now.to_variant());
            let d = g.to - g.from;
            let side = Vector3::new(-d.z, 0.0, d.x).normalized_or_zero();
            let bend = if g.piece.kind == Kind::Knight {
                BEND
            } else {
                0.0
            };
            let place = g.from + d * soft + side * bend * 4.0 * soft * (1.0 - soft);
            g.node.set_position(place);
        }
        self.ribbons.retain_mut(|r| {
            let gone = r.weight.is_gone();
            if gone {
                r.node.queue_free();
            }
            !gone
        });
        self.ghosts.retain_mut(|g| {
            let gone = g.strength.is_gone();
            if gone {
                g.node.queue_free();
            }
            !gone
        });
    }

    /// `wait`: seconds until a new ribbon starts to grow.
    fn want_ribbon(
        &mut self,
        pos: &Position,
        step: Step,
        weight: f32,
        fade: f32,
        wait: f32,
    ) -> Growth {
        let way = step.way();
        if let Some(r) = self.ribbons.iter_mut().find(|r| r.way == way) {
            // The best line comes first: another move does not make it weaker.
            r.weight.want = r.weight.want.max(weight);
            r.fade = fade;
            return r.growth;
        }
        let (from, to) = (place(pos, step.mv.from), place(pos, step.mv.to));
        let far = from.distance_to(to);

        let mut paint = ShaderMaterial::new_gd();
        paint.set_shader(&load::<Shader>("res://shaders/ribbon.gdshader"));
        paint.set_shader_parameter("way", &far.to_variant());
        let jumps = step.piece.kind == Kind::Knight;
        let bend: f32 = if jumps { BEND } else { 0.0 };
        paint.set_shader_parameter("bend", &bend.to_variant());
        paint.set_shader_parameter("takes", &step.takes.to_variant());
        let theirs = step.piece.color != pos.side();
        paint.set_shader_parameter("theirs", &theirs.to_variant());
        let mut mesh = PlaneMesh::new_gd();
        mesh.set_size(Vector2::new(far + 2.0 * ROOM, 2.0 * (ROOM + bend)));
        mesh.set_material(&paint);
        let mut node = MeshInstance3D::new_alloc();
        node.set_mesh(&mesh);
        node.set_position((from + to) / 2.0 + Vector3::UP * HEIGHT);
        let d = to - from;
        node.rotate_y((-d.z).atan2(d.x));
        self.root.add_child(&node);
        let growth = Growth { wait, done: 0.0 };
        self.ribbons.push(Ribbon {
            way,
            node,
            paint,
            weight: Soft {
                now: 0.0,
                want: weight,
            },
            fade,
            growth,
        });
        growth
    }

    fn want_ghost(
        &mut self,
        pos: &Position,
        set: &PieceSet,
        step: Step,
        fade: f32,
        growth: Growth,
    ) {
        let way = step.way();
        let same = |g: &&mut Ghost| g.piece == step.piece && g.way == way;
        if let Some(g) = self.ghosts.iter_mut().find(same) {
            g.strength.want = fade;
            return;
        }
        let mut paint = ShaderMaterial::new_gd();
        paint.set_shader(&load::<Shader>("res://shaders/ghost.gdshader"));
        // After the ribbons, which are under it.
        paint.set_render_priority(1);
        paint.set_shader_parameter("strength", &0.0f32.to_variant());
        let theirs = step.piece.color != pos.side();
        paint.set_shader_parameter("theirs", &theirs.to_variant());
        let node = set.new_ghost(step.piece, place(pos, step.mv.from), &paint);
        let from = node.get_position();
        let mut to = from + place(pos, step.mv.to) - place(pos, step.mv.from);
        if pos.at(step.mv.to).is_some() {
            to += Vector3::UP * OVER;
        }
        self.root.add_child(&node);
        self.ghosts.push(Ghost {
            piece: step.piece,
            way,
            from,
            to,
            node,
            paint,
            strength: Soft {
                now: 0.0,
                want: fade,
            },
            growth,
        });
    }
}

impl Step {
    fn way(&self) -> Way {
        (self.piece.color, self.mv.from, self.mv.to, self.takes)
    }
}

fn place(pos: &Position, sq: Sq) -> Vector3 {
    let geo = pos.geometry();
    square_centre(pos.size(), geo.file(sq), geo.rank(sq))
}

/// The first half moves of a line, with the piece that makes each one.
fn steps_ahead(pos: &Position, line: &[Move]) -> Vec<Step> {
    let mut pos = pos.clone();
    let mut steps: Vec<Step> = vec![];
    for &mv in line.iter().take(AHEAD) {
        let Some(piece) = pos.at(mv.from) else {
            break;
        };
        steps.push(Step {
            mv,
            piece: Piece {
                kind: mv.promotion().unwrap_or(piece.kind),
                ..piece
            },
            takes: pos.at(mv.to).is_some() || mv.kind == MoveKind::EnPassant,
            free: steps.iter().all(|s| s.mv.to != mv.to),
        });
        pos.make(mv);
    }
    steps
}

/// The moves to show, and how much work each had: 1 is the most. The best move is the first.
fn main_moves(candidates: &[Candidate]) -> Vec<(Move, f32)> {
    let mut all: Vec<(Move, f32)> = vec![];
    for c in candidates {
        // The four promotions of a pawn are one ribbon.
        match all
            .iter_mut()
            .find(|(m, _)| (m.from, m.to) == (c.mv.from, c.mv.to))
        {
            Some((_, share)) => *share += c.share,
            None => all.push((c.mv, c.share)),
        }
    }
    if all.is_empty() {
        return all;
    }
    all[1..].sort_by(|a, b| b.1.total_cmp(&a.1));
    all.truncate(MOST);
    let most = all.iter().map(|a| a.1).fold(1e-6, f32::max);
    for (i, (_, share)) in all.iter_mut().enumerate() {
        *share = (*share / most).sqrt();
        if i == 0 {
            // The best move can have had little work.
            *share = share.max(0.6);
        }
    }
    all.retain(|a| a.1 > 0.2);
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use chesscore::Position;

    fn candidates(names: &[(&str, f32)]) -> Vec<Candidate> {
        let mut pos = Position::new("10x10".parse().unwrap());
        let one = |(name, share): &(&str, f32)| Candidate {
            mv: pos.parse_move(name).unwrap(),
            score: 0,
            share: *share,
        };
        names.iter().map(one).collect()
    }

    #[test]
    fn three_moves_with_the_most_work() {
        let all = candidates(&[
            ("e2e4", 0.04),
            ("d2d4", 0.1),
            ("f2f4", 0.64),
            ("c2c3", 0.001),
            ("g2g4", 0.16),
        ]);
        let main = main_moves(&all);
        let moves: Vec<Move> = main.iter().map(|m| m.0).collect();
        // The best one stays first.
        assert_eq!(moves, [all[0].mv, all[2].mv, all[4].mv]);
        assert_eq!(main[0].1, 0.6);
        assert_eq!(main[1].1, 1.0);
        assert!((main[2].1 - 0.5).abs() < 1e-5);
    }

    #[test]
    fn no_ribbon_for_almost_no_work() {
        let all = candidates(&[("e2e4", 0.98), ("d2d4", 0.01), ("f2f4", 0.01)]);
        assert_eq!(main_moves(&all), [(all[0].mv, 1.0)]);
        assert!(main_moves(&[]).is_empty());
    }

    #[test]
    fn steps_know_the_piece_after_earlier_steps() {
        let pos = Position::new("10x10".parse().unwrap());
        let line = |text: &str| {
            let mut p = pos.clone();
            let mut moves = vec![];
            for name in text.split(' ') {
                let mv = p.parse_move(name).unwrap();
                p.make(mv);
                moves.push(mv);
            }
            moves
        };
        // Only the first six. The pawn moves again, and is taken on the square where it took.
        let moves = line("e2e4 f9f7 e4e5 f7f6 e5f6 g9g8 b2b3");
        let moves = &moves[..];
        let steps = steps_ahead(&pos, moves);
        assert_eq!(steps.len(), 6);
        let sides: Vec<Side> = steps.iter().map(|s| s.piece.color).collect();
        assert_eq!(sides[..3], [Side::White, Side::Black, Side::White]);
        assert!(steps.iter().all(|s| s.piece.kind == Kind::Pawn));
        let takes: Vec<bool> = steps.iter().map(|s| s.takes).collect();
        assert_eq!(takes, [false, false, false, false, true, false]);
        // Black already has a ghost on f6.
        assert!(steps[3].free && !steps[4].free && steps[5].free);
        assert!(steps_ahead(&pos, &[]).is_empty());
    }

    #[test]
    fn growth_waits_first() {
        let mut g = Growth {
            wait: 0.2,
            done: 0.0,
        };
        assert_eq!(g.step(0.1), 0.0);
        assert!(g.left() > 0.1);
        assert!(g.step(0.1 + GROW / 2.0) > 0.5);
        assert_eq!(g.step(1.0), 1.0);
        assert_eq!(g.left(), 0.0);
    }

    #[test]
    fn next_goes_round() {
        let all: Vec<Show> = std::iter::successors(Some(Show::Off), |s| Some(s.next()))
            .take(4)
            .collect();
        assert_eq!(all, [Show::Off, Show::Subtle, Show::Full, Show::Off]);
    }
}
