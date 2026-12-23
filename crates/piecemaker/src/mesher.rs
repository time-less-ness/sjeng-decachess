//! Makes a triangle mesh from a shape formula (dual contouring). Sharp edges stay sharp.

use std::collections::HashMap;

use godot::builtin::Vector3;

/// A shape at one point.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    /// The distance to the surface. Below 0: inside.
    pub d: f32,
    /// The distance to the nearest ink line: where two parts meet, or an edge.
    /// Below 0: in a mouth.
    pub ink: f32,
}

pub struct Shape<'a> {
    pub field: &'a (dyn Fn(Vector3) -> Field + Sync),
    /// The shape is inside this box.
    pub low: Vector3,
    pub high: Vector3,
}

#[derive(Default)]
pub struct Triangles {
    pub points: Vec<Vector3>,
    pub normals: Vec<Vector3>,
    pub ink: Vec<f32>,
    /// Clockwise as seen from outside, as Godot wants it.
    pub index: Vec<i32>,
}

impl Shape<'_> {
    fn d(&self, p: Vector3) -> f32 {
        (self.field)(p).d
    }

    fn normal(&self, p: Vector3) -> Vector3 {
        const E: f32 = 1e-3;
        let (x, y, z) = (
            Vector3::new(E, 0.0, 0.0),
            Vector3::new(0.0, E, 0.0),
            Vector3::new(0.0, 0.0, E),
        );
        let g = Vector3::new(
            self.d(p + x) - self.d(p - x),
            self.d(p + y) - self.d(p - y),
            self.d(p + z) - self.d(p - z),
        );
        g.try_normalized().unwrap_or(Vector3::UP)
    }

    /// The place between `a` and `b` where the surface is.
    fn cross(&self, mut a: Vector3, mut b: Vector3) -> Vector3 {
        let a_inside = self.d(a) < 0.0;
        for _ in 0..12 {
            let middle = (a + b) / 2.0;
            if (self.d(middle) < 0.0) == a_inside {
                a = middle;
            } else {
                b = middle;
            }
        }
        (a + b) / 2.0
    }

    pub fn mesh(&self, cell: f32) -> Triangles {
        let size = self.high - self.low;
        let count = |v: f32| (v / cell).ceil() as usize + 1;
        let n = [count(size.x), count(size.y), count(size.z)];
        let at =
            |c: [usize; 3]| self.low + Vector3::new(c[0] as f32, c[1] as f32, c[2] as f32) * cell;
        let id = |c: [usize; 3]| (c[2] * n[1] + c[1]) * n[0] + c[0];

        let mut inside = vec![false; n[0] * n[1] * n[2]];
        for z in 0..n[2] {
            for y in 0..n[1] {
                for x in 0..n[0] {
                    inside[id([x, y, z])] = self.d(at([x, y, z])) < 0.0;
                }
            }
        }

        // One point in each cell that the surface goes through.
        let mut edges: HashMap<(usize, usize), (Vector3, Vector3)> = HashMap::new();
        let mut cells: HashMap<usize, usize> = HashMap::new();
        let mut points: Vec<Vector3> = vec![];
        for z in 0..n[2] - 1 {
            for y in 0..n[1] - 1 {
                for x in 0..n[0] - 1 {
                    let mut hits = vec![];
                    for axis in 0..3 {
                        for k in 0..4 {
                            let mut a = [x, y, z];
                            a[(axis + 1) % 3] += k & 1;
                            a[(axis + 2) % 3] += k >> 1;
                            let mut b = a;
                            b[axis] += 1;
                            if inside[id(a)] != inside[id(b)] {
                                hits.push(*edges.entry((id(a), axis)).or_insert_with(|| {
                                    let p = self.cross(at(a), at(b));
                                    (p, self.normal(p))
                                }));
                            }
                        }
                    }
                    if !hits.is_empty() {
                        let low = at([x, y, z]);
                        cells.insert(id([x, y, z]), points.len());
                        points.push(best_point(&hits, low, low + Vector3::ONE * cell));
                    }
                }
            }
        }

        // Two triangles around each edge that the surface crosses.
        let mut out = Triangles::default();
        let mut known: HashMap<(usize, [i32; 3]), i32> = HashMap::new();
        let mut crossed: Vec<_> = edges.keys().copied().collect();
        crossed.sort_unstable();
        for (corner, axis) in crossed {
            let c = [corner % n[0], corner / n[0] % n[1], corner / (n[0] * n[1])];
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            assert!(c[u] > 0 && c[v] > 0, "the shape is larger than its box");
            let quad = [(1, 1), (0, 1), (0, 0), (1, 0)].map(|(du, dv)| {
                let mut c = c;
                c[u] -= du;
                c[v] -= dv;
                cells[&id(c)]
            });
            let order = if inside[corner] {
                [0, 2, 1, 0, 3, 2]
            } else {
                [0, 1, 2, 0, 2, 3]
            };
            // Cut the quad along the better diagonal: the one nearer to the surface.
            let middle =
                |a: usize, b: usize| self.d((points[quad[a]] + points[quad[b]]) / 2.0).abs();
            let turn = usize::from(middle(1, 3) < middle(0, 2));
            for t in order.chunks(3) {
                let ids = [t[0], t[1], t[2]].map(|i| quad[(i + turn) % 4]);
                let p = ids.map(|i| points[i]);
                if (p[1] - p[0]).cross(p[2] - p[0]).length() < 1e-9 {
                    continue;
                }
                let centre = (p[0] + p[1] + p[2]) / 3.0;
                for i in ids {
                    // A little inside the triangle: at an edge, each side has its own normal.
                    let normal = self.normal(points[i].lerp(centre, 0.2));
                    let key = [normal.x, normal.y, normal.z].map(|v| (v * 40.0).round() as i32);
                    let next = out.points.len() as i32;
                    let vertex = *known.entry((i, key)).or_insert(next);
                    if vertex == next {
                        out.points.push(points[i]);
                        out.normals.push(normal);
                        out.ink.push((self.field)(points[i]).ink);
                    }
                    out.index.push(vertex);
                }
            }
        }
        out
    }
}

/// The point that is best on all the planes (place, normal), in the box.
fn best_point(planes: &[(Vector3, Vector3)], low: Vector3, high: Vector3) -> Vector3 {
    let mean = planes.iter().fold(Vector3::ZERO, |s, p| s + p.0) / planes.len() as f32;
    // Least squares, with a weak pull to the mean.
    const PULL: f32 = 0.02;
    let mut rows = [Vector3::ZERO; 3];
    let mut right = Vector3::ZERO;
    for (p, n) in planes {
        let away = n.dot(*p - mean);
        rows[0] += *n * n.x;
        rows[1] += *n * n.y;
        rows[2] += *n * n.z;
        right += *n * away;
    }
    rows[0].x += PULL;
    rows[1].y += PULL;
    rows[2].z += PULL;
    let [a, b, c] = rows;
    let det = a.dot(b.cross(c));
    let step = (b.cross(c) * right.x + c.cross(a) * right.y + a.cross(b) * right.z) / det;
    (mean + step).coord_max(low).coord_min(high)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mesh(field: &(dyn Fn(Vector3) -> f32 + Sync)) -> Triangles {
        Shape {
            field: &|p| Field {
                d: field(p),
                ink: 1.0,
            },
            low: Vector3::ONE * -1.2,
            high: Vector3::ONE * 1.2,
        }
        .mesh(0.11)
    }

    #[test]
    fn ball_is_round_and_faces_out() {
        let m = mesh(&|p| p.length() - 1.0);
        for (p, n) in m.points.iter().zip(&m.normals) {
            assert!((p.length() - 1.0).abs() < 0.01);
            assert!(p.dot(*n) > 0.98);
        }
        for t in m.index.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.points[i as usize]);
            // Clockwise from outside.
            assert!((b - a).cross(c - a).dot(a) < 0.0);
        }
    }

    #[test]
    fn box_has_sharp_edges() {
        let half = Vector3::new(0.93, 0.71, 0.5);
        let m = mesh(&|p| {
            let q = p.abs() - half;
            q.x.max(q.y).max(q.z)
        });
        let corner = m.points.iter().map(|p| p.abs().distance_to(half));
        assert!(corner.fold(1.0, f32::min) < 0.01);
        // Flat sides: each normal is along one axis.
        for n in &m.normals {
            assert!(n.abs().x.max(n.abs().y).max(n.abs().z) > 0.99, "{n}");
        }
    }
}
