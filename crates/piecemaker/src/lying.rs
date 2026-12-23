//! How a piece lies on its side: on its foot and its head, so it is not level.

use godot::builtin::Vector3;

/// What a placeholder file says. First the turn, then the move.
pub struct Lying {
    /// Degrees around x, y, z. In Godot's order: z first, then x, then y.
    pub rotate: Vector3,
    pub shift: Vector3,
}

/// The piece falls to its right side (+x). Then its top points along -z, and its middle is
/// over the origin.
pub fn lying(points: &[Vector3]) -> Lying {
    // Seen from the front: y along the piece, x is the way down.
    let mut side: Vec<(f32, f32)> = points.iter().map(|p| (p.y, p.x)).collect();
    side.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let middle = side.iter().map(|p| p.0).sum::<f32>() / side.len() as f32;
    // The outer line of the side that goes down.
    let mut hull: Vec<(f32, f32)> = vec![];
    for p in side {
        while let [.., a, b] = hull[..] {
            if (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0) < 0.0 {
                break;
            }
            hull.pop();
        }
        hull.push(p);
    }
    // It rests on the straight part that is under its middle.
    let rest = hull.windows(2).find(|w| w[1].0 > middle);
    // None: all points are at one height.
    let slope = rest.map_or(0.0, |r| (r[1].1 - r[0].1) / (r[1].0 - r[0].0));
    let angle = std::f32::consts::FRAC_PI_2 - slope.atan();

    let (sin, cos) = angle.sin_cos();
    let up = points.iter().map(|p| p.y * cos - p.x * sin);
    let along = points.iter().map(|p| p.x * cos + p.y * sin);
    let low = along.clone().fold(f32::MAX, f32::min);
    let high = along.fold(f32::MIN, f32::max);
    Lying {
        rotate: Vector3::new(0.0, 90.0, -angle.to_degrees()),
        shift: Vector3::new(0.0, -up.fold(f32::MAX, f32::min), (low + high) / 2.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::{self, Set};
    use chesscore::Kind;
    use godot::builtin::{Basis, EulerOrder};

    #[test]
    fn rests_on_the_foot_and_the_head() {
        for (set, kind) in Set::ALL
            .into_iter()
            .flat_map(|set| Kind::ALL.map(|kind| (set, kind)))
        {
            let points = shapes::mesh(set, kind).points;
            let l = lying(&points);
            let turn =
                Basis::from_euler(EulerOrder::YXZ, l.rotate * (std::f32::consts::PI / 180.0));
            let laid: Vec<Vector3> = points.iter().map(|p| turn * *p + l.shift).collect();
            let low = laid.iter().map(|p| p.y).fold(f32::MAX, f32::min);
            assert!(low.abs() < 1e-3, "{set:?} {kind:?} {low}");
            // The top goes down, because the foot is wider than the head. Only the king has a
            // wider head.
            let down = -90.0 - l.rotate.z;
            assert!(
                down.abs() < 25.0 && (down > 0.0) == (kind != Kind::King),
                "{set:?} {kind:?} {down}"
            );
            // It touches the floor on both sides of its middle.
            let floor = || laid.iter().filter(|p| p.y < 2e-3).map(|p| p.z);
            assert!(
                floor().any(|z| z > 0.05) && floor().any(|z| z < -0.05),
                "{set:?} {kind:?}"
            );
            // The top points along -z.
            assert!((turn * Vector3::UP).z < -0.8);
            let far = |f: fn(&Vector3) -> f32| laid.iter().map(f).fold(f32::MIN, f32::max);
            assert!((far(|p| p.z) - far(|p| -p.z)).abs() < 1e-3);
        }
    }
}
