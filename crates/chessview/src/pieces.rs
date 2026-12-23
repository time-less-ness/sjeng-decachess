//! The pieces as Godot nodes. `shapes.rs` has the shapes, `piece.gdshader` the paint.

use std::collections::HashMap;

use chesscore::{Color as Side, Kind, Piece};
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{ArrayMesh, MeshInstance3D, Shader, ShaderMaterial};
use godot::prelude::*;

use crate::mesher::Triangles;
use crate::mirror;
use crate::shapes;

/// For the shape and for the line around it.
type Paints = [Gd<ShaderMaterial>; 2];

pub struct PieceSet {
    /// For each kind.
    meshes: Vec<Gd<ArrayMesh>>,
    /// For each side.
    paints: [Paints; 2],
    mirrored: [Paints; 2],
    lift: f32,
}

impl PieceSet {
    /// `lift`: the pieces stand this far above the board.
    pub fn new(lift: f32) -> Self {
        let shapes: Vec<Triangles> = std::thread::scope(|s| {
            let all = Kind::ALL.map(|kind| s.spawn(move || shapes::mesh(kind)));
            all.map(|t| t.join().expect("a shape")).into()
        });
        let paint = |file: &str, set: &[(&str, Variant)]| {
            let mut paint = ShaderMaterial::new_gd();
            paint.set_shader(&load::<Shader>(&format!("res://shaders/{file}.gdshader")));
            for (name, value) in set {
                paint.set_shader_parameter(*name, value);
            }
            paint
        };
        let paints = |suffix: &str| {
            [(false, 0.2f32), (true, 0.0)].map(|(black, ink)| {
                [
                    paint(&format!("piece{suffix}"), &[("black", black.to_variant())]),
                    paint(
                        &format!("outline{suffix}"),
                        &[("ink", ink.to_variant()), ("lift", lift.to_variant())],
                    ),
                ]
            })
        };
        let meshes = Kind::ALL
            .iter()
            .zip(&shapes)
            .map(|(kind, shape)| new_mesh(shape, shapes::height(*kind)))
            .collect();
        Self {
            meshes,
            paints: paints(""),
            mirrored: paints("_mirror"),
            lift,
        }
    }

    pub fn lift(&self) -> f32 {
        self.lift
    }

    /// For another board size.
    pub fn set_lift(&mut self, lift: f32) {
        self.lift = lift;
        for paints in self.paints.iter_mut().chain(&mut self.mirrored) {
            paints[1].set_shader_parameter("lift", &lift.to_variant());
        }
    }

    /// A piece in another paint, with no line around it and no reflection.
    pub fn new_ghost(
        &self,
        piece: Piece,
        place: Vector3,
        paint: &Gd<ShaderMaterial>,
    ) -> Gd<MeshInstance3D> {
        let mesh = &self.meshes[piece.kind as usize];
        let mut only = ArrayMesh::new_gd();
        only.add_surface_from_arrays(PrimitiveType::TRIANGLES, &mesh.surface_get_arrays(0));
        only.surface_set_material(0, paint);
        let mut node = MeshInstance3D::new_alloc();
        node.set_mesh(&only);
        node.set_rotation_degrees(Vector3::UP * looks_at(piece));
        node.set_position(place + Vector3::UP * self.lift);
        node
    }

    /// A piece that stands at `place` on the board.
    pub fn new_piece(&self, piece: Piece, place: Vector3) -> Gd<MeshInstance3D> {
        let new = |paints: &Paints| {
            let mut node = MeshInstance3D::new_alloc();
            node.set_mesh(&self.meshes[piece.kind as usize]);
            for (i, paint) in paints.iter().enumerate() {
                node.set_surface_override_material(i as i32, paint);
            }
            node
        };
        let mut node = new(&self.paints[piece.color as usize]);
        node.set_rotation_degrees(Vector3::UP * looks_at(piece));
        node.set_position(place + Vector3::UP * self.lift);
        let mut reflection = new(&self.mirrored[piece.color as usize]);
        reflection.set_layer_mask(mirror::LAYER);
        node.add_child(&reflection);
        node
    }
}

/// Degrees around the up axis. As in the old pictures: in the classic view a white knight
/// looks to the left and a black one to the viewer.
fn looks_at(piece: Piece) -> f32 {
    match (piece.kind, piece.color) {
        // These have the same shape on all four sides, along the files and ranks.
        (Kind::King | Kind::Rook, _) => 0.0,
        (Kind::Queen, _) | (_, Side::Black) => 143.0,
        (_, Side::White) => 53.0,
    }
}

fn new_mesh(shape: &Triangles, height: f32) -> Gd<ArrayMesh> {
    let mut mesh = ArrayMesh::new_gd();
    // The distance to the nearest ink line, and how high the point is on the piece.
    let uv: Vec<Vector2> = shape
        .ink
        .iter()
        .zip(&shape.points)
        .map(|(ink, p)| Vector2::new(*ink, p.y / height))
        .collect();
    add_surface(&mut mesh, &shape.points, &shape.normals, &uv, &shape.index);
    let (points, normals, index) = welded(shape);
    let uv: Vec<Vector2> = points
        .iter()
        .map(|p| Vector2::new(0.0, p.y / height))
        .collect();
    add_surface(&mut mesh, &points, &normals, &uv, &index);
    mesh
}

/// One vertex at each place, with the mean normal: the outline must not open at the edges.
fn welded(shape: &Triangles) -> (Vec<Vector3>, Vec<Vector3>, Vec<i32>) {
    let mut known = HashMap::new();
    let (mut points, mut normals) = (vec![], vec![]);
    let new_id: Vec<i32> = shape
        .points
        .iter()
        .zip(&shape.normals)
        .map(|(p, n)| {
            let key = [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
            let id = *known.entry(key).or_insert_with(|| {
                points.push(*p);
                normals.push(Vector3::ZERO);
                points.len() - 1
            });
            normals[id] += *n;
            id as i32
        })
        .collect();
    for n in &mut normals {
        *n = n.try_normalized().unwrap_or(Vector3::UP);
    }
    let index = shape.index.iter().map(|i| new_id[*i as usize]).collect();
    (points, normals, index)
}

fn add_surface(
    mesh: &mut Gd<ArrayMesh>,
    points: &[Vector3],
    normals: &[Vector3],
    uv: &[Vector2],
    index: &[i32],
) {
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    let mut set = |kind: ArrayType, v: Variant| arrays.set(kind.ord() as usize, &v);
    set(
        ArrayType::VERTEX,
        PackedVector3Array::from(points).to_variant(),
    );
    set(
        ArrayType::NORMAL,
        PackedVector3Array::from(normals).to_variant(),
    );
    set(ArrayType::TEX_UV, PackedVector2Array::from(uv).to_variant());
    set(ArrayType::INDEX, PackedInt32Array::from(index).to_variant());
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
}
