//! The pieces on the board: they slide, jump, shrink when taken, and follow the hand.

use std::collections::HashMap;

use chesscore::{Kind, Piece, Position, Sq};
use godot::classes::{MeshInstance3D, Node3D};
use godot::prelude::*;

use crate::board::square_centre;
use crate::pieces::PieceSet;
use crate::shapes;

/// A piece in the hand is this far above the board.
const HAND: f32 = 0.35;
/// Nearly nothing. A scale of 0 is an error in Godot.
const GONE: f32 = 0.001;

type Node = Gd<MeshInstance3D>;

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

pub struct Figures {
    root: Gd<Node3D>,
    nodes: HashMap<Sq, (Piece, Node)>,
    motions: Vec<Motion>,
    lift: f32,
}

impl Figures {
    pub fn new(parent: &mut Gd<Node3D>, lift: f32) -> Self {
        let mut root = Node3D::new_alloc();
        root.set_name("Pieces");
        parent.add_child(&root);
        Self {
            root,
            nodes: HashMap::new(),
            motions: vec![],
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
            .filter(|(sq, (piece, _))| is(**sq) != Some(*piece))
            .map(|(sq, (piece, _))| (*sq, *piece))
            .collect();
        gone.sort_by_key(|g| g.0);
        let mut old: HashMap<Sq, Node> = HashMap::new();
        for (sq, _) in &gone {
            old.extend(self.nodes.remove(sq).map(|(_, node)| (*sq, node)));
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
            let node = match same.or(changed) {
                Some(i) => {
                    let (from_sq, was) = gone.remove(i);
                    let mut node = old.remove(&from_sq).expect("taken from the board above");
                    if was != piece {
                        let place = node.get_position();
                        node.queue_free();
                        node = set.new_piece(piece, place);
                        self.root.add_child(&node);
                    }
                    let from = node.get_position();
                    let way = from.distance_to(to);
                    let time = (0.2 + 0.03 * way).min(0.5);
                    longest = longest.max(time);
                    let jump = if piece.kind == Kind::Knight { 0.5 } else { 0.0 };
                    self.add(Motion {
                        node: node.clone(),
                        from,
                        to,
                        size: (1.0, 1.0),
                        age: 0.0,
                        time,
                        jump,
                        last: false,
                    });
                    node
                }
                None => {
                    let node = set.new_piece(piece, to);
                    self.root.add_child(&node);
                    self.add(Motion {
                        node: node.clone(),
                        from: to,
                        to,
                        size: (GONE, 1.0),
                        age: 0.0,
                        time: 0.2,
                        jump: 0.0,
                        last: false,
                    });
                    node
                }
            };
            self.nodes.insert(sq, (piece, node));
        }
        // Taken: shrinks when the other piece arrives.
        for (_, node) in old {
            let at = node.get_position();
            self.add(Motion {
                node,
                from: at,
                to: at,
                size: (1.0, GONE),
                age: 0.12 - longest,
                time: 0.12,
                jump: 0.0,
                last: true,
            });
        }
        if !moving {
            self.update(100.0);
        }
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
    }

    pub fn is_moving(&self) -> bool {
        !self.motions.is_empty()
    }

    /// The piece in the hand goes to a place over the board.
    pub fn hold(&mut self, sq: Sq, over: Vector3) {
        if let Some((_, node)) = self.nodes.get_mut(&sq) {
            self.motions.retain(|m| m.node != *node);
            node.set_position(Vector3::new(over.x, HAND, over.z));
        }
    }

    /// The piece goes from the hand back to its square.
    pub fn put_back(&mut self, pos: &Position, sq: Sq) {
        let to = self.place(pos, sq);
        if let Some((_, node)) = self.nodes.get(&sq) {
            let node = node.clone();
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

    /// The first piece on a ray from the eye.
    pub fn pick(&self, eye: Vector3, way: Vector3) -> Option<Sq> {
        self.nodes
            .iter()
            .filter_map(|(sq, (piece, node))| {
                let far = shapes::hit(piece.kind, eye - node.get_position(), way)?;
                Some((*sq, far))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(sq, _)| sq)
    }
}
