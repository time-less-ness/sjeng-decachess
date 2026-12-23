//! The pieces on the board: they slide, jump, shrink when taken, and follow the hand.
//! A piece that takes another one has its capturing look for some seconds. The captured
//! pieces lie beside the board.

use std::collections::HashMap;

use chesscore::{Color as Side, Kind, Piece, Position, Sq};
use godot::classes::Node3D;
use godot::prelude::*;

use crate::board::square_centre;
use crate::pieces::{Body, PieceSet};
use crate::tray;
use piecemaker::sets::Look;

/// A piece in the hand is this far above the board.
const HAND: f32 = 0.35;
/// A piece can stand this far from the centre of its square, and still be inside it.
const SLACK: f32 = 0.15;
/// Nearly nothing. A scale of 0 is an error in Godot.
const GONE: f32 = 0.001;
/// Seconds with the capturing look. Then it goes slowly back to normal.
const STAY: f32 = 5.0;
const FADE: f32 = 3.5;

type Node = Gd<Node3D>;

struct Motion {
    node: Node,
    from: Vector3,
    to: Vector3,
    /// Start and end size.
    size: (f32, f32),
    /// Seconds. Below 0: waits.
    age: f32,
    time: f32,
    /// The top of a jump.
    jump: f32,
    /// Free the node at the end.
    last: bool,
}

/// One piece. Its looks are children of the node, which moves.
struct Figure {
    piece: Piece,
    node: Node,
    body: Body,
    capture: Option<Capture>,
}

/// The capturing look, over the normal one.
struct Capture {
    body: Body,
    /// Seconds since it took a piece. Below 0: it is still on its way.
    age: f32,
}

pub struct Figures {
    root: Node,
    nodes: HashMap<Sq, Figure>,
    /// The captured pieces, by the number of the move that took them.
    tray: HashMap<usize, Figure>,
    motions: Vec<Motion>,
    /// The number of moves in the position on the screen.
    moves: usize,
    lift: f32,
}

/// How strong the normal and the capturing look are, so many seconds after the capture.
/// First the normal look comes, and then the other one goes, equally fast. So one of them is
/// always solid, and the board does not shine through.
fn blend(age: f32) -> (f32, f32) {
    let t = (age - STAY) / FADE;
    let soft = |from: f32, to: f32| {
        let t = ((t - from) / (to - from)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    if age < 0.0 {
        (1.0, 0.0)
    } else {
        (soft(0.0, 0.5), 1.0 - soft(0.5, 1.0))
    }
}

/// How far from the centre of its square a piece stands, when the hand lets go of it this far
/// from the centre.
fn nudge(way: Vector3) -> Vector3 {
    if way.x.abs() > 0.5 || way.z.abs() > 0.5 {
        return Vector3::ZERO;
    }
    let near = |v: f32| v.clamp(-SLACK, SLACK);
    Vector3::new(near(way.x), 0.0, near(way.z))
}

impl Figure {
    /// `root`: the parent of the node.
    fn new(set: &PieceSet, piece: Piece, look: Look, place: Vector3, root: &mut Node) -> Self {
        let mut node = Node3D::new_alloc();
        node.set_position(place);
        root.add_child(&node);
        let body = set.new_body(piece, look, &mut node);
        Self {
            piece,
            node,
            body,
            capture: None,
        }
    }

    /// It takes a piece after so many seconds.
    fn capture(&mut self, set: &PieceSet, wait: f32) {
        // It can still have the look from its last capture.
        let age = match self.capture.take() {
            Some(old) => {
                old.body.free();
                if old.age >= 0.0 {
                    0.0
                } else {
                    -wait
                }
            }
            None => -wait,
        };
        let body = set.new_body(self.piece, Look::Capturing, &mut self.node);
        self.capture = Some(Capture { body, age });
        self.update(0.0);
    }

    fn calm(&mut self) {
        if let Some(old) = self.capture.take() {
            old.body.free();
        }
        self.body.set_strength(1.0);
    }

    fn update(&mut self, seconds: f32) {
        let Some(c) = &mut self.capture else { return };
        c.age += seconds;
        if c.age >= STAY + FADE {
            return self.calm();
        }
        let (normal, capturing) = blend(c.age);
        self.body.set_strength(normal);
        c.body.set_strength(capturing);
    }

    fn change_set(&mut self, set: &PieceSet, look: Look) {
        let new = set.new_body(self.piece, look, &mut self.node);
        std::mem::replace(&mut self.body, new).free();
        if let Some(c) = &mut self.capture {
            let new = set.new_body(self.piece, Look::Capturing, &mut self.node);
            std::mem::replace(&mut c.body, new).free();
        }
        self.update(0.0);
    }

    fn hit(&self, eye: Vector3, way: Vector3) -> Option<f32> {
        let capturing = self.capture.as_ref().map(|c| &c.body);
        let bodies = [Some(&self.body), capturing].into_iter().flatten();
        bodies
            .filter(|b| b.is_seen())
            .filter_map(|b| b.hit(eye, way))
            .min_by(f32::total_cmp)
    }
}

impl Figures {
    pub fn new(parent: &mut Gd<Node3D>, lift: f32) -> Self {
        let mut root = Node3D::new_alloc();
        root.set_name("Pieces");
        parent.add_child(&root);
        Self {
            root,
            nodes: HashMap::new(),
            tray: HashMap::new(),
            motions: vec![],
            moves: 0,
            lift,
        }
    }

    pub fn free(mut self) {
        self.root.queue_free();
    }

    fn place(&self, pos: &Position, sq: Sq) -> Vector3 {
        let geo = pos.geometry();
        square_centre(pos.size(), geo.file(sq), geo.rank(sq)) + Vector3::UP * self.lift
    }

    /// Makes the pieces the same as in the position. The changes move, or are there at once.
    pub fn show(&mut self, set: &PieceSet, pos: &Position, moving: bool) {
        let is = |sq: Sq| pos.at(sq);
        let mut gone: Vec<(Sq, Piece)> = self
            .nodes
            .iter()
            .filter(|(sq, figure)| is(**sq) != Some(figure.piece))
            .map(|(sq, figure)| (*sq, figure.piece))
            .collect();
        gone.sort_by_key(|g| g.0);
        let mut old: HashMap<Sq, Figure> = HashMap::new();
        for (sq, _) in &gone {
            old.extend(self.nodes.remove(sq).map(|figure| (*sq, figure)));
        }
        let new: Vec<(Sq, Piece)> = pos
            .geometry()
            .squares()
            .filter(|sq| !self.nodes.contains_key(sq))
            .filter_map(|sq| Some((sq, is(sq)?)))
            .collect();
        let mut longest: f32 = 0.0;
        for (sq, piece) in new {
            let to = self.place(pos, sq);
            let same = gone.iter().position(|g| g.1 == piece);
            // A pawn that becomes a queen, or a queen that is a pawn again.
            let changed = gone.iter().position(|g| {
                g.1.color == piece.color && (g.1.kind == Kind::Pawn || piece.kind == Kind::Pawn)
            });
            let figure = match same.or(changed) {
                Some(i) => {
                    let (from_sq, was) = gone.remove(i);
                    let mut figure = old.remove(&from_sq).expect("taken from the board above");
                    let from = figure.node.get_position();
                    if was != piece {
                        figure.node.queue_free();
                        figure = Figure::new(set, piece, Look::Normal, from, &mut self.root);
                    }
                    let way = from.distance_to(to);
                    let time = (0.2 + 0.03 * way).min(0.5);
                    longest = longest.max(time);
                    let jump = if piece.kind == Kind::Knight { 0.5 } else { 0.0 };
                    self.add(Motion {
                        node: figure.node.clone(),
                        from,
                        to,
                        size: (1.0, 1.0),
                        age: 0.0,
                        time,
                        jump,
                        last: false,
                    });
                    figure
                }
                None => {
                    let figure = Figure::new(set, piece, Look::Normal, to, &mut self.root);
                    self.resize(&figure.node, (GONE, 1.0), 0.0, false);
                    figure
                }
            };
            self.nodes.insert(sq, figure);
        }
        // Taken: shrinks when the other piece arrives.
        for figure in old.into_values() {
            self.resize(&figure.node, (1.0, GONE), longest - 0.12, true);
        }
        self.show_captures(set, pos, longest);
        if !moving {
            self.update(100.0);
        }
    }

    /// The captured pieces, and the looks of those that took them. `arrival`: the moves on the
    /// board end after so many seconds.
    fn show_captures(&mut self, set: &PieceSet, pos: &Position, arrival: f32) {
        let moves = pos.history().count();
        // A move was taken back.
        if moves < self.moves {
            self.nodes.values_mut().for_each(Figure::calm);
        }
        let mut old = std::mem::take(&mut self.tray);
        let mut slots = [0, 0];
        for (i, mv, piece) in pos.captures() {
            let slot = &mut slots[piece.color as usize];
            let figure = match old.remove(&i).filter(|f| f.piece == piece) {
                Some(figure) => figure,
                None => {
                    let seed = i as u64 * 1024 + mv.to as u64;
                    let (at, turn) = tray::place(pos.size(), piece, *slot, seed);
                    let mut figure = Figure::new(set, piece, Look::Captured, at, &mut self.root);
                    figure.node.set_rotation_degrees(Vector3::UP * turn);
                    self.resize(&figure.node, (GONE, 1.0), arrival, false);
                    figure
                }
            };
            *slot += 1;
            self.tray.insert(i, figure);
            if i >= self.moves {
                if let Some(taker) = self.nodes.get_mut(&mv.to) {
                    taker.capture(set, arrival);
                }
            }
        }
        for figure in old.into_values() {
            self.resize(&figure.node, (1.0, GONE), 0.0, true);
        }
        self.moves = moves;
    }

    /// The same pieces from another set. All else stays.
    pub fn change_set(&mut self, set: &PieceSet) {
        for figure in self.nodes.values_mut() {
            figure.change_set(set, Look::Normal);
        }
        for figure in self.tray.values_mut() {
            figure.change_set(set, Look::Captured);
        }
    }

    /// The node grows or shrinks at its place, after `wait` seconds.
    fn resize(&mut self, node: &Node, size: (f32, f32), wait: f32, last: bool) {
        let at = node.get_position();
        node.clone().set_scale(Vector3::ONE * size.0);
        self.add(Motion {
            node: node.clone(),
            from: at,
            to: at,
            size,
            age: -wait,
            time: if last { 0.12 } else { 0.2 },
            jump: 0.0,
            last,
        });
    }

    fn add(&mut self, motion: Motion) {
        self.motions.retain(|m| m.node != motion.node);
        self.motions.push(motion);
    }

    /// Moves all for one frame.
    pub fn update(&mut self, seconds: f32) {
        for m in &mut self.motions {
            m.age += seconds;
            let t = (m.age / m.time).clamp(0.0, 1.0);
            let soft = t * t * (3.0 - 2.0 * t);
            let up = m.jump * 4.0 * t * (1.0 - t);
            m.node
                .set_position(m.from.lerp(m.to, soft) + Vector3::UP * up);
            let size = m.size.0 + (m.size.1 - m.size.0) * soft;
            m.node.set_scale(Vector3::ONE * size);
            if t >= 1.0 && m.last {
                m.node.queue_free();
            }
        }
        self.motions.retain(|m| m.age < m.time);
        for figure in self.nodes.values_mut() {
            figure.update(seconds);
        }
    }

    pub fn is_moving(&self) -> bool {
        !self.motions.is_empty()
    }

    /// The pieces with the capturing look, and the captured pieces of white and of black.
    pub fn count(&self) -> (usize, usize, usize) {
        let capturing = self.nodes.values().filter_map(|f| f.capture.as_ref());
        let lying = |side: Side| self.tray.values().filter(|f| f.piece.color == side).count();
        (
            capturing.filter(|c| c.body.is_seen()).count(),
            lying(Side::White),
            lying(Side::Black),
        )
    }

    /// The piece in the hand goes to a place over the board.
    pub fn hold(&mut self, sq: Sq, over: Vector3) {
        if let Some(figure) = self.nodes.get_mut(&sq) {
            self.motions.retain(|m| m.node != figure.node);
            let at = Vector3::new(over.x, HAND, over.z);
            figure.node.set_position(at);
        }
    }

    /// The piece goes from the hand back to its square. If it is over that square, it goes down
    /// where it is. Else it goes to the centre.
    pub fn put_back(&mut self, pos: &Position, sq: Sq) {
        if let Some(figure) = self.nodes.get(&sq) {
            let node = figure.node.clone();
            let to = self.place(pos, sq) + nudge(node.get_position() - self.place(pos, sq));
            self.add(Motion {
                from: node.get_position(),
                node,
                to,
                size: (1.0, 1.0),
                age: 0.0,
                time: 0.2,
                jump: 0.0,
                last: false,
            });
        }
    }

    /// Where the piece of this square is, from the centre of the square.
    pub fn offset(&self, pos: &Position, sq: Sq) -> Option<Vector3> {
        Some(self.foot(sq)? - self.place(pos, sq))
    }

    /// Where the foot of the piece of this square is now.
    pub fn foot(&self, sq: Sq) -> Option<Vector3> {
        Some(self.nodes.get(&sq)?.node.get_position())
    }

    /// The first piece on a ray from the eye, and the point where the ray hits it.
    /// The length of `way` is 1.
    pub fn pick(&self, eye: Vector3, way: Vector3) -> Option<(Sq, Vector3)> {
        self.nodes
            .iter()
            .filter_map(|(sq, figure)| Some((*sq, figure.hit(eye, way)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(sq, far)| (sq, eye + way * far))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_stays_in_its_square() {
        let at = |x, z| nudge(Vector3::new(x, HAND, z));
        assert_eq!(at(0.1, -0.05), Vector3::new(0.1, 0.0, -0.05));
        assert_eq!(at(0.4, -0.4), Vector3::new(SLACK, 0.0, -SLACK));
        assert_eq!(at(0.6, 0.0), Vector3::ZERO);
        assert_eq!(at(0.1, -3.0), Vector3::ZERO);
    }

    #[test]
    fn capturing_look_stays_and_then_fades() {
        assert_eq!(blend(-0.1), (1.0, 0.0));
        assert_eq!(blend(0.0), (0.0, 1.0));
        assert_eq!(blend(STAY), (0.0, 1.0));
        let (normal, capturing) = blend(STAY + FADE * 0.75);
        assert!(normal == 1.0 && (0.3..0.7).contains(&capturing));
        assert_eq!(blend(STAY + FADE), (1.0, 0.0));
        let mut before = 1.0;
        for i in 0..=100 {
            let (normal, capturing) = blend(STAY + FADE * i as f32 / 100.0);
            // One of them is always solid.
            assert!(normal == 1.0 || capturing == 1.0);
            assert!(capturing <= before);
            // One goes as fast as the other one came.
            let (_, later) = blend(STAY + FADE * (0.5 + i as f32 / 200.0));
            let (earlier, _) = blend(STAY + FADE * i as f32 / 200.0);
            assert!((earlier + later - 1.0).abs() < 1e-3);
            before = capturing;
        }
    }
}
