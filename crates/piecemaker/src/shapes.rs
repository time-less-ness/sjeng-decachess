//! The shapes of the pieces, as formulas. Here: the set Round, measured from the pictures of the
//! old pieces, and the parts that all sets use. The set Sharp is in sharp.rs.
//!
//! The floor is y = 0, up is y. A piece looks along -z.

use chesscore::Kind;
use godot::builtin::{Vector2, Vector3};

use crate::mesher::{Field, Shape, Triangles};
use crate::sharp;

/// From the units below to squares.
pub const SCALE: f32 = 1.0 / 1.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    Round,
    Sharp,
}

impl Set {
    pub const ALL: [Set; 2] = [Set::Round, Set::Sharp];
}

/// The numbers that all pieces have.
struct Body {
    /// The ball at the foot, cut by the floor.
    foot: f32,
    neck: f32,
    head: f32,
    /// The middle of the head.
    head_y: f32,
}

fn body(kind: Kind) -> Body {
    let (foot, neck, head, head_y) = match kind {
        Kind::Pawn => (0.262, 0.090, 0.232, 0.76),
        Kind::Rook => (0.302, 0.130, 0.268, 0.885),
        Kind::Knight => (0.320, 0.100, 0.300, 0.90),
        Kind::Bishop => (0.319, 0.120, 0.285, 0.925),
        Kind::Queen => (0.370, 0.134, 0.330, 0.96),
        Kind::King => (0.413, 0.180, 0.425, 1.25),
    };
    Body {
        foot,
        neck,
        head,
        head_y,
    }
}

/// The top of the piece, in squares.
pub fn height(set: Set, kind: Kind) -> f32 {
    SCALE
        * match set {
            Set::Round => round_height(kind),
            Set::Sharp => sharp::height(kind),
        }
}

fn round_height(kind: Kind) -> f32 {
    match kind {
        Kind::Pawn => 0.992,
        Kind::Rook => 1.075,
        Kind::Knight => 1.39,
        Kind::Bishop => 1.415,
        Kind::Queen => 1.40,
        Kind::King => 1.77,
    }
}

pub fn mesh(set: Set, kind: Kind) -> Triangles {
    // Sharp has thinner parts.
    let cell = match set {
        Set::Round => 0.017,
        Set::Sharp => 0.013,
    };
    let b = body(kind);
    let field = move |p: Vector3| match set {
        Set::Round => piece(kind, &b, p),
        Set::Sharp => sharp::piece(kind, p),
    };
    let mut out = Shape {
        field: &field,
        low: Vector3::new(-0.52, -0.05, -0.56),
        high: Vector3::new(0.52, height(set, kind) / SCALE + 0.06, 0.52),
    }
    .mesh(cell);
    for p in &mut out.points {
        *p *= SCALE;
    }
    for ink in &mut out.ink {
        *ink *= SCALE;
    }
    out
}

fn piece(kind: Kind, b: &Body, p: Vector3) -> Field {
    let r = Vector2::new(p.x, p.z).length();
    let foot = ball(p, Vector3::UP * 0.03, b.foot);
    let neck = (r - b.neck).max(p.y - b.head_y);
    // The neck grows softly out of the foot.
    let stand = soft_min(foot, neck, 0.10).max(-p.y);
    let from_head = p - Vector3::UP * b.head_y;
    let head = match kind {
        Kind::Pawn => plain(from_head.length() - b.head),
        Kind::Rook => rook_head(b, from_head, r),
        Kind::Knight => knight_head(b, from_head),
        Kind::Bishop => bishop_head(b, from_head),
        Kind::Queen => queen_head(b, from_head),
        Kind::King => king_head(b, from_head, r),
    };
    join(plain(stand), head)
}

fn rook_head(b: &Body, p: Vector3, r: f32) -> Field {
    // The upper half is a little higher than a ball.
    let tall = if p.y > 0.0 { 1.35 } else { 1.0 };
    let cup = Vector3::new(p.x, p.y / tall, p.z).length() - b.head;
    // Four teeth along the files and ranks, with soft gaps between them.
    let round = (4.0 * p.z.atan2(p.x)).cos();
    let rim = p.y - (0.105 + 0.085 * smooth(-1.0, 0.7, round));
    let outside = soft_max(cup, rim, 0.05);
    // The hole, with a floor of four leaves.
    let cross = p.x.abs().min(p.z.abs());
    let floor = 0.03 - 0.15 * r + 0.03 * smooth(0.0, 0.05, cross) - p.y;
    let side = r - 0.165 - 0.25 * (p.y - 0.03).max(0.0);
    let mut f = plain(soft_max(outside, -side.max(floor), 0.045));
    // Ink around the floor and between the leaves.
    if side.max(floor) > -0.03 && r < 0.2 {
        f.ink = (side - floor).abs();
        if floor > side {
            f.ink = f.ink.min(cross + 0.004 * smooth(0.10, 0.15, r));
        }
    }
    f
}

fn knight_head(b: &Body, p: Vector3) -> Field {
    // Flat from side to side, thick at the back and thin at the nose.
    const FLAT: f32 = 0.68;
    let q = Vector3::new(p.x / FLAT, p.y, p.z);
    let nose = Vector3::new(0.0, -0.05, -0.41);
    let head = drop(q, Vector3::ZERO, nose, b.head, 0.045) * FLAT;
    // The mouth: a wedge that opens to the front.
    let into = -p.z - 0.24;
    let middle = -0.035 - 0.12 * into;
    let mouth = (p.y - middle).abs() - 0.5 * into;
    let mut f = cut(plain(head), mouth * 0.9);
    // The mane.
    for (y, z, size) in [
        (0.37, 0.0, 0.122),
        (0.207, 0.235, 0.115),
        (-0.12, 0.30, 0.125),
    ] {
        f = join(f, plain(ball(p, Vector3::new(0.0, y, z), size)));
    }
    f
}

fn bishop_head(b: &Body, p: Vector3) -> Field {
    // The mouth: a wedge that opens to the front, a little upward. Seen from above, it smiles.
    let into = -p.z - 0.12 - 2.6 * p.x * p.x;
    let middle = 0.06 + 0.25 * into + 1.6 * p.x * p.x;
    let mouth = (p.y - middle).abs() - 0.6 * into;
    let mut f = cut(plain(p.length() - b.head), mouth * 0.9);
    f = join(f, plain(ball(p, Vector3::UP * 0.375, 0.115)));
    f
}

fn queen_head(b: &Body, p: Vector3) -> Field {
    let mut f = plain(p.length() - b.head);
    for i in 0..6 {
        let a = i as f32 * std::f32::consts::TAU / 6.0;
        let at = Vector3::new(0.265 * a.sin(), 0.325, -0.265 * a.cos());
        f = join(f, plain(ball(p, at, 0.112)));
    }
    f
}

fn king_head(b: &Body, p: Vector3, r: f32) -> Field {
    // A ball with a low roof.
    let roof = (p.y - 0.315 + 0.28 * r) / 1.04;
    let head = soft_max(p.length() - b.head, roof, 0.03);
    // Four thin cuts between the balls, from the middle to the side.
    let line = (p.x.abs() - p.z.abs()).abs() * std::f32::consts::FRAC_1_SQRT_2;
    let depth = 0.03 * smooth(0.20, 0.34, r) * smooth(0.06, 0.18, p.y);
    let mut f = plain(head + depth * (1.0 - line / 0.04).max(0.0));
    if p.y > 0.05 && r > 0.1 {
        f.ink = line + 0.03 * smooth(0.19, 0.12, p.y);
    }
    // The point in the middle.
    f = join(f, plain(((r - 0.35 * (0.47 - p.y)) * 0.94).max(0.2 - p.y)));
    for (x, z) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        f = join(
            f,
            plain(ball(p, Vector3::new(0.205 * x, 0.375, 0.205 * z), 0.135)),
        );
    }
    f
}

/// No ink line is near.
const FAR: f32 = 1.0;

pub fn plain(d: f32) -> Field {
    Field { d, ink: FAR }
}

/// Both parts, with an ink line where they meet.
pub fn join(a: Field, b: Field) -> Field {
    let near = if a.d < b.d { a } else { b };
    Field {
        d: near.d,
        ink: near.ink.min((a.d - b.d).abs()),
    }
}

/// Without the part inside `hole`, with an ink line at the edge. In the hole, ink is below 0.
pub fn cut(a: Field, hole: f32) -> Field {
    Field {
        d: a.d.max(-hole),
        ink: if -hole > a.d {
            -(a.d + hole).abs()
        } else {
            a.ink.min((a.d + hole).abs())
        },
    }
}

pub fn ball(p: Vector3, at: Vector3, r: f32) -> f32 {
    p.distance_to(at) - r
}

/// A ball at `a` and a ball at `b`, and all between them.
pub fn drop(p: Vector3, a: Vector3, b: Vector3, r_a: f32, r_b: f32) -> f32 {
    let way = b - a;
    let length = way.length();
    let along = (p - a).dot(way) / length;
    let out = (p - a - way * (along / length)).length();
    let slope = (r_a - r_b) / length;
    let steep = (1.0 - slope * slope).sqrt();
    let k = along * steep - out * slope;
    if k < 0.0 {
        Vector2::new(out, along).length() - r_a
    } else if k > steep * length {
        Vector2::new(out, along - length).length() - r_b
    } else {
        out * steep + along * slope - r_a
    }
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn soft_min(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k / 4.0
}

pub fn soft_max(a: f32, b: f32, k: f32) -> f32 {
    -soft_min(-a, -b, k)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> impl Iterator<Item = (Set, Kind)> {
        Set::ALL
            .into_iter()
            .flat_map(|set| Kind::ALL.map(|kind| (set, kind)))
    }

    #[test]
    fn stand_on_the_floor_and_fit_a_square() {
        for (set, kind) in all() {
            let m = mesh(set, kind);
            let ys = || m.points.iter().map(|p| p.y);
            assert!(ys().fold(1.0, f32::min).abs() < 0.002, "{set:?} {kind:?}");
            let top = ys().fold(0.0, f32::max);
            assert!(
                (top - height(set, kind)).abs() < 0.03,
                "{set:?} {kind:?} {top}"
            );
            let side = m.points.iter().map(|p| p.x.abs().max(p.z.abs()));
            assert!(side.fold(0.0, f32::max) < 0.5, "{set:?} {kind:?}");
        }
    }

    #[test]
    fn have_no_holes() {
        for (set, kind) in all() {
            let m = mesh(set, kind);
            // Each side of a triangle has a neighbour that uses it the other way.
            let key = |i: i32| {
                let p = m.points[i as usize];
                [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()]
            };
            let mut sides = std::collections::HashMap::new();
            for t in m.index.chunks(3) {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    *sides.entry((key(a), key(b))).or_insert(0) += 1;
                    *sides.entry((key(b), key(a))).or_insert(0) -= 1;
                }
            }
            let open = sides.values().filter(|n| **n != 0).count();
            assert!(
                open * 500 < sides.len(),
                "{set:?} {kind:?}: {open} of {}",
                sides.len()
            );
        }
    }

    #[test]
    fn grow_with_their_rank() {
        for set in Set::ALL {
            let height = |kind| height(set, kind);
            assert!(height(Kind::Pawn) < height(Kind::Rook));
            assert!(height(Kind::Rook) < height(Kind::Knight));
            assert!(height(Kind::Queen) < height(Kind::King));
        }
    }
}
