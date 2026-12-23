//! The shapes of the pieces of the set Sharp. As Round, but harder: straight lines, firm edges
//! and spikes in place of balls.
//!
//! The units and the directions are those of shapes.rs.

use chesscore::Kind;
use godot::builtin::{Vector2, Vector3};

use crate::mesher::Field;
use crate::shapes::{ball, cut, drop, join, plain, soft_max};

/// The top of the piece.
pub fn height(kind: Kind) -> f32 {
    match kind {
        Kind::Pawn => 1.16,
        Kind::Rook => 1.21,
        Kind::Knight => 1.42,
        Kind::Bishop => 1.53,
        Kind::Queen => 1.55,
        Kind::King => 1.95,
    }
}

pub fn piece(kind: Kind, p: Vector3) -> Field {
    let side = Vector2::new(Vector2::new(p.x, p.z).length(), p.y);
    match kind {
        Kind::Pawn => pawn(p, side),
        Kind::Rook => rook(p, side),
        Kind::Knight => knight(p, side),
        Kind::Bishop => bishop(p, side),
        Kind::Queen => queen(p, side),
        Kind::King => king(p, side),
    }
}

/// The foot, a ball cut into straight sides, and the neck up to `top`.
/// `side`: the distance from the middle line, and the height.
fn stand(side: Vector2, foot: f32, neck: f32, top: f32) -> Field {
    let base = [
        (-1.0, -0.2),
        (0.72 * foot, -0.2),
        (foot, 0.09),
        (0.95 * foot, 0.15),
        (0.70 * foot, 0.172),
        (-1.0, 0.172),
    ];
    let cone = [
        (-1.0, 0.05),
        (0.86 * foot, 0.05),
        (0.80 * foot, 0.17),
        (neck + 0.035, 0.37),
        (neck, 0.45),
        (0.88 * neck, top),
        (-1.0, top),
    ];
    let mut f = join(
        plain(turned(side, &base, 0.008)),
        plain(turned(side, &cone, 0.008)),
    );
    f.d = f.d.max(-side.y);
    f
}

/// A thin ring with a sharp edge.
fn collar(side: Vector2, y: f32, r: f32) -> Field {
    let line = [
        (-1.0, y - 0.028),
        (r - 0.035, y - 0.028),
        (r, y),
        (r - 0.035, y + 0.028),
        (-1.0, y + 0.028),
    ];
    plain(turned(side, &line, 0.005))
}

fn pawn(p: Vector3, side: Vector2) -> Field {
    let f = join(stand(side, 0.220, 0.066, 0.86), collar(side, 0.785, 0.128));
    join(f, plain(ball(p, Vector3::UP * 0.968, 0.192)))
}

fn rook(p: Vector3, side: Vector2) -> Field {
    // The tower: the edge at its bottom is firm, but a little round.
    let line = [
        (-1.0, 0.74),
        (0.10, 0.74),
        (0.215, 0.84),
        (0.235, 1.18),
        (-1.0, 1.18),
    ];
    let tower = turned(side, &line, 0.03);
    let hole = (side.x - 0.170).max(1.04 - p.y);
    // Four teeth along the files and ranks, with gaps between them.
    let across = (p.x.abs() - p.z.abs()).abs() * std::f32::consts::FRAC_1_SQRT_2;
    let gap = (across - 0.055).max(1.095 - p.y);
    let mut head = plain(soft_max(tower, -hole.min(gap), 0.012));
    // Ink around the floor.
    if p.y < 1.07 && side.x < 0.2 && p.y > 0.99 {
        head.ink = (side.x - 0.170).abs();
    }
    let f = join(stand(side, 0.300, 0.125, 0.89), collar(side, 0.70, 0.185));
    join(f, head)
}

fn bishop(p: Vector3, side: Vector2) -> Field {
    // The head: a pointed arch, and lower down a shorter one.
    let up = p.y - 0.90;
    let up = if up < 0.0 { up * 1.7 } else { up };
    let head = Vector2::new(side.x + 0.215, up).length() - 0.465;
    // The cut of a bishop's hat, from the front to the top.
    let (sin, cos) = 0.95f32.sin_cos();
    let (front, up) = (-p.z, p.y - 0.94);
    let along = front * cos + up * sin;
    let slot = (up * cos - front * sin).abs() - 0.026;
    let head = cut(plain(head), slot.max(0.03 - along));
    let f = join(stand(side, 0.310, 0.110, 0.80), collar(side, 0.60, 0.170));
    let f = join(f, collar(side, 0.68, 0.215));
    let f = join(f, head);
    join(f, spike(p, Vector3::UP * 1.325, Vector3::UP * 1.53, 0.080))
}

fn queen(p: Vector3, side: Vector2) -> Field {
    // A cup that opens to the top, with a low roof.
    let line = [
        (-1.0, 0.70),
        (0.12, 0.70),
        (0.265, 0.93),
        (0.305, 1.13),
        (0.265, 1.17),
        (-0.4, 1.36),
    ];
    let mut f = join(stand(side, 0.360, 0.125, 0.85), collar(side, 0.62, 0.190));
    f = join(f, collar(side, 0.70, 0.230));
    f = join(f, plain(turned(side, &line, 0.012)));
    for i in 0..6 {
        let a = i as f32 * std::f32::consts::TAU / 6.0;
        let out = Vector3::new(a.sin(), 0.0, -a.cos());
        // They lean out a little.
        let (from, to) = (
            out * 0.215 + Vector3::UP * 1.22,
            out * 0.31 + Vector3::UP * 1.50,
        );
        f = join(f, spike(p, from, to, 0.088));
    }
    join(f, spike(p, Vector3::UP * 1.28, Vector3::UP * 1.55, 0.085))
}

fn king(p: Vector3, side: Vector2) -> Field {
    let line = [
        (-1.0, 0.84),
        (0.16, 0.84),
        (0.36, 1.10),
        (0.405, 1.30),
        (0.350, 1.43),
        (-0.35, 1.63),
    ];
    let mut head = plain(turned(side, &line, 0.015));
    // Four thin cuts between the spikes, from the middle to the side.
    let across = (p.x.abs() - p.z.abs()).abs() * std::f32::consts::FRAC_1_SQRT_2;
    if p.y > 1.30 {
        head.d += 0.03 * (1.0 - across / 0.035).max(0.0) * ((p.y - 1.30) / 0.1).min(1.0);
        head.ink = across;
    }
    let mut f = join(stand(side, 0.405, 0.165, 1.00), collar(side, 0.74, 0.240));
    f = join(f, collar(side, 0.83, 0.290));
    f = join(f, head);
    for out in [
        Vector3::RIGHT,
        Vector3::LEFT,
        Vector3::FORWARD,
        Vector3::BACK,
    ] {
        let (from, to) = (
            out * 0.215 + Vector3::UP * 1.53,
            out * 0.25 + Vector3::UP * 1.88,
        );
        f = join(f, spike(p, from, to, 0.130));
    }
    join(f, spike(p, Vector3::UP * 1.60, Vector3::UP * 1.95, 0.090))
}

fn knight(p: Vector3, side: Vector2) -> Field {
    // Seen from its right side: x to the front, y up.
    let q = Vector2::new(-p.z, p.y);
    let x = p.x.abs();
    let head = [
        // The chest and the throat.
        (0.15, 0.30),
        (0.20, 0.46),
        (0.15, 0.64),
        (0.09, 0.77),
        // The cheek, the chin and the nose.
        (0.17, 0.80),
        (0.29, 0.765),
        (0.37, 0.71),
        (0.44, 0.73),
        (0.475, 0.80),
        (0.455, 0.88),
        // The forehead and the nape.
        (0.30, 1.03),
        (0.17, 1.18),
        (0.05, 1.23),
        (-0.09, 1.17),
        (-0.19, 1.02),
        (-0.235, 0.80),
        (-0.22, 0.55),
        (-0.17, 0.30),
    ];
    let outline = polygon(q, &head);
    // Thick at the chest, thin at the nose.
    let low = ((0.80 - q.y) / 0.45).clamp(0.0, 1.0);
    let nose = ((q.x - 0.08) / 0.34).clamp(0.0, 1.0);
    let half = 0.135 + 0.045 * low - 0.055 * nose;
    // The sides slope to the edge, as if cut with a knife.
    let slope = (x + 0.75 * outline - half + 0.065) * 0.8;
    let head = soft_max(soft_max(outline, x - half, 0.02), slope, 0.02);
    // The mouth: a wedge that opens to the front.
    let into = q.x - 0.31;
    let mouth = (q.y - (0.80 - 0.10 * into)).abs() - 0.22 * into;
    let mut f = cut(plain(head), mouth * 0.95);
    // The eye and the nostril: only ink. They are leaves that slope to the nose.
    for (at, long, thin) in [
        ((0.195, 1.035), 0.042, 0.020),
        ((0.415, 0.865), 0.022, 0.011),
    ] {
        if x > 0.03 {
            let away = (q - Vector2::new(at.0, at.1)).rotated(0.75);
            let leaf = Vector2::new(away.x / long, away.y / thin).length() - 1.0;
            if leaf * thin < f.ink.abs() {
                f.ink = leaf * thin;
            }
        }
    }
    // The mane: a thin comb with five teeth that point back and up.
    let mane = [
        (0.10, 1.10),
        (0.09, 1.29),
        (-0.02, 1.235),
        (-0.08, 1.29),
        (-0.135, 1.165),
        (-0.225, 1.18),
        (-0.225, 1.03),
        (-0.315, 1.00),
        (-0.275, 0.86),
        (-0.350, 0.79),
        (-0.275, 0.68),
        (-0.310, 0.56),
        (-0.15, 0.45),
    ];
    f = join(f, plain(soft_max(polygon(q, &mane), x - 0.045, 0.02)));
    // The ears.
    let ear = Vector3::new(x, p.y, p.z);
    let (from, to) = (
        Vector3::new(0.070, 1.19, -0.06),
        Vector3::new(0.100, 1.42, -0.09),
    );
    f = join(f, spike(ear, from, to, 0.055));
    let f = join(f, collar(side, 0.36, 0.235));
    join(stand(side, 0.320, 0.110, 0.45), f)
}

/// Round at `from`, with a sharp point at `to`.
fn spike(p: Vector3, from: Vector3, to: Vector3, r: f32) -> Field {
    plain(drop(p, from, to, r, 0.0))
}

/// A line turned around the middle, with edges as round as `round`. Its ends must be over the
/// middle, at a distance below 0: else the middle line is a surface.
fn turned(side: Vector2, line: &[(f32, f32)], round: f32) -> f32 {
    polygon(side, line) - round
}

/// The distance to a polygon. Below 0: inside.
fn polygon(p: Vector2, corners: &[(f32, f32)]) -> f32 {
    let mut near = f32::MAX;
    let mut inside = false;
    let mut a = corners[corners.len() - 1];
    for &b in corners {
        let start = Vector2::new(a.0, a.1);
        let way = Vector2::new(b.0, b.1) - start;
        let t = ((p - start).dot(way) / way.length_squared()).clamp(0.0, 1.0);
        near = near.min(p.distance_to(start + way * t));
        if (a.1 > p.y) != (b.1 > p.y) && p.x < a.0 + (p.y - a.1) / (b.1 - a.1) * (b.0 - a.0) {
            inside = !inside;
        }
        a = b;
    }
    if inside {
        -near
    } else {
        near
    }
}
