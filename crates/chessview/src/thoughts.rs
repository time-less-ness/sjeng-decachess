//! What the computer thinks, shown on the board: ribbons of light from a piece to its target.
//! A wide ribbon had much search work. The best move also has a ghost of the piece.

use chesscore::{Candidate, Kind, Move, Piece, Sq};
use godot::classes::{MeshInstance3D, PlaneMesh, Shader, ShaderMaterial};
use godot::prelude::*;

use crate::board::square_centre;
use crate::pieces::PieceSet;
use crate::play::Play;

/// The low levels find a move in a moment. Show it for this many seconds before they play it.
const LOOK: f32 = 0.9;
/// At most this many ribbons.
const MOST: usize = 3;
/// Above the labels, and below the feet of the pieces.
const HEIGHT: f32 = 0.006;
/// Room around a ribbon for its soft edge and the light at the target.
const ROOM: f32 = 0.55;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Show {
    Off,
    /// Only the ribbons, and weaker.
    Subtle,
    /// Also the ghost, and words in the panel.
    #[default]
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

struct Ribbon {
    way: (Sq, Sq),
    node: Gd<MeshInstance3D>,
    paint: Gd<ShaderMaterial>,
    weight: Soft,
    grown: f32,
}

struct Ghost {
    piece: Piece,
    at: Sq,
    node: Gd<MeshInstance3D>,
    paint: Gd<ShaderMaterial>,
    strength: Soft,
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

    pub fn update(&mut self, seconds: f32, set: &PieceSet, play: &Play) {
        for r in &mut self.ribbons {
            r.weight.want = 0.0;
        }
        for g in &mut self.ghosts {
            g.strength.want = 0.0;
        }
        let news = play.thinking().filter(|_| self.show != Show::Off);
        match news {
            Some(news) => {
                self.seen += seconds;
                let main = main_moves(&news.candidates);
                for (mv, weight) in &main {
                    self.want_ribbon(play, *mv, *weight);
                }
                if let (Some((mv, _)), Show::Full) = (main.first(), self.show) {
                    self.want_ghost(play, set, *mv);
                }
            }
            None => self.seen = 0.0,
        }

        let strength = self.show.strength();
        for r in &mut self.ribbons {
            // They go away faster than they come.
            let speed = if r.weight.want == 0.0 { 9.0 } else { 5.0 };
            let weight = r.weight.step(seconds, speed);
            r.grown = (r.grown + seconds / 0.4).min(1.0);
            let soft = r.grown * (2.0 - r.grown);
            let mut set = |name: &str, v: f32| r.paint.set_shader_parameter(name, &v.to_variant());
            set("width", 0.05 + 0.13 * weight);
            set(
                "strength",
                strength.max(0.4) * (0.25 + 0.75 * weight) * (weight * 6.0).min(1.0),
            );
            set("grown", soft);
        }
        for g in &mut self.ghosts {
            let now = g.strength.step(seconds, 7.0);
            g.paint.set_shader_parameter("strength", &now.to_variant());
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

    fn want_ribbon(&mut self, play: &Play, mv: Move, weight: f32) {
        let way = (mv.from, mv.to);
        if let Some(r) = self.ribbons.iter_mut().find(|r| r.way == way) {
            r.weight.want = weight;
            return;
        }
        let pos = play.position();
        let place = |sq| {
            let geo = pos.geometry();
            square_centre(pos.size(), geo.file(sq), geo.rank(sq))
        };
        let (from, to) = (place(mv.from), place(mv.to));
        let far = from.distance_to(to);
        let jumps = pos.at(mv.from).is_some_and(|p| p.kind == Kind::Knight);

        let mut paint = ShaderMaterial::new_gd();
        paint.set_shader(&load::<Shader>("res://shaders/ribbon.gdshader"));
        paint.set_shader_parameter("way", &far.to_variant());
        let bend: f32 = if jumps { 0.32 } else { 0.0 };
        paint.set_shader_parameter("bend", &bend.to_variant());
        paint.set_shader_parameter("takes", &pos.at(mv.to).is_some().to_variant());
        let mut mesh = PlaneMesh::new_gd();
        mesh.set_size(Vector2::new(far + 2.0 * ROOM, 2.0 * (ROOM + bend)));
        mesh.set_material(&paint);
        let mut node = MeshInstance3D::new_alloc();
        node.set_mesh(&mesh);
        node.set_position((from + to) / 2.0 + Vector3::UP * HEIGHT);
        let d = to - from;
        node.rotate_y((-d.z).atan2(d.x));
        self.root.add_child(&node);
        self.ribbons.push(Ribbon {
            way,
            node,
            paint,
            weight: Soft {
                now: 0.0,
                want: weight,
            },
            grown: 0.0,
        });
    }

    fn want_ghost(&mut self, play: &Play, set: &PieceSet, mv: Move) {
        let pos = play.position();
        // Two pieces in one place look bad. The ring shows a capture.
        let (Some(piece), None) = (pos.at(mv.from), pos.at(mv.to)) else {
            return;
        };
        let piece = Piece {
            kind: mv.promotion().unwrap_or(piece.kind),
            ..piece
        };
        let same = |g: &&mut Ghost| g.piece == piece && g.at == mv.to;
        if let Some(g) = self.ghosts.iter_mut().find(same) {
            g.strength.want = 1.0;
            return;
        }
        let mut paint = ShaderMaterial::new_gd();
        paint.set_shader(&load::<Shader>("res://shaders/ghost.gdshader"));
        // After the ribbons, which are under it.
        paint.set_render_priority(1);
        paint.set_shader_parameter("strength", &0.0f32.to_variant());
        let geo = pos.geometry();
        let place = square_centre(pos.size(), geo.file(mv.to), geo.rank(mv.to));
        let node = set.new_ghost(piece, place, &paint);
        self.root.add_child(&node);
        self.ghosts.push(Ghost {
            piece,
            at: mv.to,
            node,
            paint,
            strength: Soft {
                now: 0.0,
                want: 1.0,
            },
        });
    }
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
    fn next_goes_round() {
        let all: Vec<Show> = std::iter::successors(Some(Show::Off), |s| Some(s.next()))
            .take(4)
            .collect();
        assert_eq!(all, [Show::Off, Show::Subtle, Show::Full, Show::Off]);
    }
}
