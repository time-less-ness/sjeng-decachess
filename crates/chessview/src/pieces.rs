//! One piece set as Godot nodes. It comes from the files that `sets.rs` finds.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chesscore::{Color as Side, Piece};
use godot::classes::base_material_3d::{Flags, TextureParam};
use godot::classes::environment::AmbientSource;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, BaseMaterial3D, DirectionalLight3D, Environment, GltfDocument, GltfState, Json,
    Material, MeshInstance3D, Shader, ShaderMaterial, TriangleMesh,
};
use godot::prelude::*;

use crate::mirror;
use piecemaker::manifest::{HELP, TABLES};
use piecemaker::sets::{self, Look, Place, MANIFEST};

/// A material with this name in a file: the game paints it with `piece.gdshader`.
const GAME_PAINT: &str = "classic";
/// A Godot flag for reading glTF: keep all numbers exact.
const DO_NOT_COMPRESS: u32 = 64;

/// For `Surface::calm_colors`: a part of the height of the piece. One or two pixels.
const THIN: f32 = 0.015;

/// For the shape and for the line around it.
type Paints = [Gd<ShaderMaterial>; 2];

/// What is on one surface of a mesh.
enum Paint {
    /// The paint of the game.
    Game,
    /// The line around a surface with the paint of the game.
    Line,
    /// From the file. And for the reflection: see `mirror::LAYER` and `mirror::TINT`.
    Own(Gd<Material>, [Gd<ShaderMaterial>; 2]),
}

/// The mesh of one file.
struct Shape {
    mesh: Gd<ArrayMesh>,
    paints: Vec<Paint>,
    /// All of it as one surface. For a ghost.
    ghost: Gd<ArrayMesh>,
    touch: Gd<TriangleMesh>,
    height: f32,
}

/// A shape, and how a placeholder changes it.
struct Model {
    shape: Rc<Shape>,
    change: Transform3D,
}

pub struct PieceSet {
    /// For each piece, for each look.
    models: Vec<[Rc<Model>; 3]>,
    /// The turn and the move from the manifest, for each piece: on the board, and captured.
    /// They come after the change of the model.
    poses: Vec<[Transform3D; 2]>,
    /// For each side.
    paints: [Paints; 2],
    mirrored: [Paints; 2],
    lift: f32,
}

/// One look of a piece, as nodes. The nodes are freed with their parent, or with `free`.
pub struct Body {
    root: Gd<Node3D>,
    nodes: Vec<Gd<MeshInstance3D>>,
    veils: Vec<Gd<MeshInstance3D>>,
    model: Rc<Model>,
    /// 0: not seen, 1: solid.
    strength: f32,
}

impl PieceSet {
    /// `lift`: the pieces stand this far above the board.
    pub fn load(place: &Place, lift: f32) -> Result<Self, String> {
        let set = &place.path;
        let manifest = read_json(&set.join(MANIFEST))?;
        let numbers = Numbers::new(&manifest)?;
        let mut poses = vec![];
        let mut models = vec![];
        let mut shapes = HashMap::new();
        for piece in sets::all_pieces() {
            // A piece looks along -z: from white to black.
            let default = if piece.color == Side::White {
                0.0
            } else {
                180.0
            };
            poses.push([
                numbers.pose(piece, "turn", "move", default)?,
                numbers.pose(piece, "turn-captured", "move-captured", 0.0)?,
            ]);
            let size = numbers.size(piece, "size")?;
            let mut looks = vec![];
            for look in Look::ALL {
                let file = sets::file(set, look, piece)?;
                let mut model = load_model(set, &file, piece, &mut shapes)
                    .map_err(|e| format!("{}: {e}", file.display()))?;
                let size = match look {
                    Look::Normal => size,
                    Look::Capturing => size * numbers.size(piece, "size-capturing")?,
                    Look::Captured => size * numbers.size(piece, "size-captured")?,
                };
                // From the floor, so the piece stays on it.
                let larger = Basis::from_scale(Vector3::ONE * size);
                model.change = Transform3D::new(larger, Vector3::ZERO) * model.change;
                looks.push(Rc::new(model));
            }
            models.push(looks.try_into().ok().expect("one for each look"));
        }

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
        Ok(Self {
            models,
            poses,
            paints: paints(""),
            mirrored: paints("_mirror"),
            lift,
        })
    }

    /// For another board size.
    pub fn set_lift(&mut self, lift: f32) {
        self.lift = lift;
        for paints in self.paints.iter_mut().chain(&mut self.mirrored) {
            paints[1].set_shader_parameter("lift", &lift.to_variant());
        }
    }

    /// Some pieces have their own colours, so the reflections need `mirror::TINT`.
    pub fn has_colors(&self) -> bool {
        let mut models = self.models.iter().flat_map(|m| &m[..2]);
        models.any(|m| m.shape.has_own())
    }

    /// The top of a piece on the board, in squares.
    pub fn height(&self, piece: Piece) -> f32 {
        let model = &self.models[piece.index()][Look::Normal as usize];
        let up = self.poses[piece.index()][0].origin.y;
        model.shape.height * model.change.basis.col_b().length() + up
    }

    /// A piece in another paint, with no line around it and no reflection.
    pub fn new_ghost(
        &self,
        piece: Piece,
        place: Vector3,
        paint: &Gd<ShaderMaterial>,
    ) -> Gd<MeshInstance3D> {
        let model = &self.models[piece.index()][Look::Normal as usize];
        let mut node = MeshInstance3D::new_alloc();
        node.set_mesh(&model.shape.ghost);
        node.set_surface_override_material(0, paint);
        node.set_transform(self.poses[piece.index()][0] * model.change);
        let at = node.get_position();
        node.set_position(at + place + Vector3::UP * self.lift);
        node
    }

    /// One look of a piece, as a child of `parent`, turned as the set wants it. On the board it
    /// has a reflection. A captured piece has none.
    pub fn new_body(&self, piece: Piece, look: Look, parent: &mut Gd<Node3D>) -> Body {
        let model = self.models[piece.index()][look as usize].clone();
        let shape = &model.shape;
        let side = piece.color as usize;
        let mut root = Node3D::new_alloc();
        let pose = self.poses[piece.index()][(look == Look::Captured) as usize];
        root.set_transform(pose * model.change);
        // The layer, the paints of the game, and which mirror paint of an own material.
        let mut layers = vec![(1, &self.paints[side], None)];
        if look != Look::Captured {
            let mirrored = &self.mirrored[side];
            if shape.has_own() {
                layers.push((mirror::LAYER, mirrored, Some(0)));
                layers.push((mirror::TINT, mirrored, Some(1)));
            } else {
                // It is grey: red tells enough about green.
                layers.push((mirror::LAYER | mirror::TINT, mirrored, Some(0)));
            }
        }
        let nodes = layers
            .into_iter()
            .map(|(layer, paints, reflection)| {
                let mut node = MeshInstance3D::new_alloc();
                node.set_mesh(&shape.mesh);
                node.set_layer_mask(layer);
                for (i, paint) in shape.paints.iter().enumerate() {
                    let material: Gd<Material> = match (paint, reflection) {
                        (Paint::Game, _) => paints[0].clone().upcast(),
                        (Paint::Line, _) => paints[1].clone().upcast(),
                        (Paint::Own(material, _), None) => material.clone(),
                        (Paint::Own(_, mirrors), Some(i)) => mirrors[i].clone().upcast(),
                    };
                    node.set_surface_override_material(i as i32, &material);
                }
                root.add_child(&node);
                node
            })
            .collect();
        parent.add_child(&root);
        Body {
            root,
            nodes,
            veils: vec![],
            model,
            strength: 1.0,
        }
    }
}

/// The tables of the manifest.
struct Numbers(HashMap<&'static str, VarDictionary>);

impl Numbers {
    fn new(manifest: &VarDictionary) -> Result<Self, String> {
        // A wrong name does nothing, so tell the person.
        for key in manifest.keys_array().iter_shared().map(|k| k.to_string()) {
            if key != HELP && !TABLES.iter().any(|(name, _)| *name == key) {
                godot_warn!("{MANIFEST}: unknown name \"{key}\"");
            }
        }
        let mut tables = HashMap::new();
        for (name, _) in TABLES {
            let Some(v) = manifest.get(name) else {
                continue;
            };
            let table = v
                .try_to::<VarDictionary>()
                .map_err(|_| format!("{MANIFEST}: \"{name}\" must be a table"))?;
            for key in table.keys_array().iter_shared().map(|k| k.to_string()) {
                if !sets::all_pieces().any(|p| sets::names(p).contains(&key)) {
                    godot_warn!("{MANIFEST}: \"{name}\" has an unknown piece \"{key}\"");
                }
            }
            tables.insert(name, table);
        }
        Ok(Self(tables))
    }

    fn get(&self, table: &str, piece: Piece) -> Option<Variant> {
        let table = self.0.get(table)?;
        sets::names(piece)
            .iter()
            .find_map(|n| table.get(n.as_str()))
    }

    fn size(&self, piece: Piece, table: &str) -> Result<f32, String> {
        let Some(v) = self.get(table, piece) else {
            return Ok(1.0);
        };
        number(&v).filter(|s| *s > 0.0).ok_or_else(|| {
            let name = &sets::names(piece)[0];
            format!("{MANIFEST}: \"{table}\" of {name} must be a number above 0")
        })
    }

    /// `default`: degrees around the up axis. One number for a turn is also around this axis.
    fn pose(
        &self,
        piece: Piece,
        turn: &str,
        shift: &str,
        default: f32,
    ) -> Result<Transform3D, String> {
        let bad = |table: &str| {
            let name = &sets::names(piece)[0];
            format!("{MANIFEST}: \"{table}\" of {name} must be [x, y, z]")
        };
        let degrees = match self.get(turn, piece) {
            Some(v) => number(&v)
                .map(|y| Vector3::UP * y)
                .or_else(|| vector(&v))
                .ok_or_else(|| bad(turn))?,
            None => Vector3::UP * default,
        };
        let shift = match self.get(shift, piece) {
            Some(v) => vector(&v).ok_or_else(|| bad(shift))?,
            None => Vector3::ZERO,
        };
        let radians = degrees * (std::f32::consts::PI / 180.0);
        Ok(Transform3D::new(
            Basis::from_euler(EulerOrder::YXZ, radians),
            shift,
        ))
    }
}

impl Shape {
    fn has_own(&self) -> bool {
        self.paints.iter().any(|p| matches!(p, Paint::Own(..)))
    }
}

impl Body {
    pub fn free(self) {
        self.root.free();
    }

    pub fn is_seen(&self) -> bool {
        self.strength > 0.0
    }

    /// 0: not seen, 1: solid.
    pub fn set_strength(&mut self, strength: f32) {
        let strength = strength.clamp(0.0, 1.0);
        if strength == self.strength {
            return;
        }
        self.strength = strength;
        self.root.set_visible(strength > 0.0);
        for node in &mut self.nodes {
            node.set_transparency(1.0 - strength);
        }
        if strength == 0.0 || strength == 1.0 {
            for veil in self.veils.drain(..) {
                veil.free();
            }
        } else if self.veils.is_empty() {
            // Without it, one sees the back of the piece through its front.
            let mut paint = paint("veil", &[]);
            // Before the piece, or the dark back faces of its line cover its front.
            paint.set_render_priority(-1);
            for node in &mut self.nodes {
                let mut veil = MeshInstance3D::new_alloc();
                veil.set_mesh(&self.model.shape.mesh);
                veil.set_layer_mask(node.get_layer_mask());
                veil.set_material_override(&paint);
                node.add_child(&veil);
                self.veils.push(veil);
            }
        }
    }

    /// How far a ray goes until it hits the piece. The length of `way` is 1.
    pub fn hit(&self, from: Vector3, way: Vector3) -> Option<f32> {
        let inside = self.root.get_global_transform().affine_inverse();
        let start = inside * from;
        let found = self
            .model
            .shape
            .touch
            .intersect_ray(start, (inside.basis * way).normalized());
        let at = found.get("position")?.try_to::<Vector3>().ok()?;
        Some((self.root.get_global_transform() * at).distance_to(from))
    }
}

/// Light for pieces with their own materials. The paint of the game does not use it.
pub fn add_lights(parent: &mut Gd<Node>, env: &mut Gd<Environment>) {
    env.set_ambient_source(AmbientSource::COLOR);
    env.set_ambient_light_color(Color::WHITE);
    // All the lights together are about 1 at most, or light colours become plain white.
    env.set_ambient_light_energy(0.35);
    // From the left and behind the viewer of the classic view, and weaker from the right.
    for (energy, turn) in [
        (0.6, Vector3::new(-52.0, -80.0, 0.0)),
        (0.2, Vector3::new(-35.0, 40.0, 0.0)),
    ] {
        let mut light = DirectionalLight3D::new_alloc();
        light.set_param(godot::classes::light_3d::Param::ENERGY, energy);
        light.set_rotation_degrees(turn);
        parent.add_child(&light);
    }
}

fn paint(file: &str, set: &[(&str, Variant)]) -> Gd<ShaderMaterial> {
    let mut paint = ShaderMaterial::new_gd();
    paint.set_shader(&load::<Shader>(&format!("res://shaders/{file}.gdshader")));
    for (name, value) in set {
        paint.set_shader_parameter(*name, value);
    }
    paint
}

fn read_json(file: &Path) -> Result<VarDictionary, String> {
    let bad = |why: &str| format!("{}: {why}", file.display());
    let text = std::fs::read_to_string(file).map_err(|e| bad(&e.to_string()))?;
    let mut json = Json::new_gd();
    if json.parse(&text) != godot::global::Error::OK {
        let why = format!(
            "line {}: {}",
            json.get_error_line() + 1,
            json.get_error_message()
        );
        return Err(bad(&why));
    }
    let data = json.get_data().try_to::<VarDictionary>();
    data.map_err(|_| bad("must be a table: { ... }"))
}

fn number(v: &Variant) -> Option<f32> {
    let v = v.try_to_relaxed::<f64>().ok()? as f32;
    v.is_finite().then_some(v)
}

/// Three numbers.
fn vector(v: &Variant) -> Option<Vector3> {
    let list = v.try_to::<VarArray>().ok()?;
    let all: Vec<f32> = list.iter_shared().map_while(|v| number(&v)).collect();
    match all[..] {
        [x, y, z] if list.len() == 3 => Some(Vector3::new(x, y, z)),
        _ => None,
    }
}

fn load_model(
    set: &Path,
    file: &Path,
    piece: Piece,
    shapes: &mut HashMap<PathBuf, Rc<Shape>>,
) -> Result<Model, String> {
    let mut change = Transform3D::IDENTITY;
    let mut mesh = file.to_path_buf();
    if file.extension().is_some_and(|e| e == "json") {
        let json = read_json(file)?;
        for key in json.keys_array().iter_shared() {
            let key = key.to_string();
            if !["mesh", "scale", "rotate", "move"].contains(&key.as_str()) {
                return Err(format!("unknown name \"{key}\""));
            }
        }
        let three = |name: &str| match json.get(name) {
            Some(v) => vector(&v)
                .map(Some)
                .ok_or(format!("\"{name}\" must be three numbers: [x, y, z]")),
            None => Ok(None),
        };
        let scale = match json.get("scale") {
            Some(v) => number(&v)
                .map(|s| Vector3::ONE * s)
                .or_else(|| vector(&v))
                .filter(|s| s.x > 0.0 && s.y > 0.0 && s.z > 0.0)
                .ok_or("\"scale\" must be one number or [x, y, z], above 0")?,
            None => Vector3::ONE,
        };
        let degrees = three("rotate")?.unwrap_or(Vector3::ZERO);
        let radians = degrees * (std::f32::consts::PI / 180.0);
        change = Transform3D::new(
            Basis::from_euler(EulerOrder::YXZ, radians) * Basis::from_scale(scale),
            three("move")?.unwrap_or(Vector3::ZERO),
        );
        mesh = match json.get("mesh") {
            Some(v) => set.join(
                v.try_to::<GString>()
                    .map_err(|_| "\"mesh\" must be a file")?
                    .to_string(),
            ),
            None => sets::file(set, Look::Normal, piece)?,
        };
        if mesh.extension().is_none_or(|e| e != "glb") {
            return Err(format!(
                "\"mesh\" must be a .glb file, not {}",
                mesh.display()
            ));
        }
    }
    let shape = match shapes.get(&mesh) {
        Some(shape) => shape.clone(),
        None => {
            let shape = load_shape(&mesh).map_err(|e| format!("{}: {e}", mesh.display()))?;
            let shape = Rc::new(shape);
            shapes.insert(mesh, shape.clone());
            shape
        }
    };
    Ok(Model { shape, change })
}

/// The triangles of one surface.
struct Surface {
    arrays: VarArray,
    points: Vec<Vector3>,
    normals: Vec<Vector3>,
    index: Vec<i32>,
}

impl Surface {
    /// `at`: where the node of the mesh is in the file.
    fn new(mut arrays: VarArray, at: Transform3D) -> Result<Self, String> {
        fn get<T: FromGodot>(arrays: &VarArray, kind: ArrayType) -> Option<T> {
            arrays.get(kind.ord() as usize)?.try_to().ok()
        }
        let points = get::<PackedVector3Array>(&arrays, ArrayType::VERTEX).ok_or("no points")?;
        let normals = get::<PackedVector3Array>(&arrays, ArrayType::NORMAL)
            .filter(|n| n.len() == points.len())
            .ok_or("the mesh has no normals")?;
        let mut points = points.to_vec();
        let mut normals = normals.to_vec();
        let mut index = match get::<PackedInt32Array>(&arrays, ArrayType::INDEX) {
            Some(index) if !index.is_empty() => index.to_vec(),
            _ => (0..points.len() as i32).collect(),
        };
        if at != Transform3D::IDENTITY {
            let turn = at.basis.inverse().transposed();
            points.iter_mut().for_each(|p| *p = at * *p);
            for n in &mut normals {
                *n = (turn * *n).try_normalized().unwrap_or(Vector3::UP);
            }
            let mirrored = at.basis.determinant() < 0.0;
            if mirrored {
                index.chunks_exact_mut(3).for_each(|t| t.swap(1, 2));
            }
            let tangents = get::<PackedFloat32Array>(&arrays, ArrayType::TANGENT);
            if let Some(tangents) = tangents.filter(|t| !t.is_empty()) {
                let mut tangents = tangents.to_vec();
                for t in tangents.chunks_exact_mut(4) {
                    let way = at.basis * Vector3::new(t[0], t[1], t[2]);
                    let way = way.try_normalized().unwrap_or(Vector3::RIGHT);
                    let hand = if mirrored { -t[3] } else { t[3] };
                    t.copy_from_slice(&[way.x, way.y, way.z, hand]);
                }
                let tangents = PackedFloat32Array::from(tangents);
                arrays.set(ArrayType::TANGENT.ord() as usize, &tangents.to_variant());
            }
        }
        let mut set = |kind: ArrayType, v: Variant| arrays.set(kind.ord() as usize, &v);
        set(
            ArrayType::VERTEX,
            PackedVector3Array::from(&points[..]).to_variant(),
        );
        set(
            ArrayType::NORMAL,
            PackedVector3Array::from(&normals[..]).to_variant(),
        );
        set(
            ArrayType::INDEX,
            PackedInt32Array::from(&index[..]).to_variant(),
        );
        Ok(Self {
            arrays,
            points,
            normals,
            index,
        })
    }

    /// Its points have colours.
    fn has_colors(&self) -> bool {
        let colors = self.arrays.get(ArrayType::COLOR.ord() as usize);
        let colors = colors.and_then(|c| c.try_to::<PackedColorArray>().ok());
        colors.is_some_and(|c| !c.is_empty())
    }

    /// Gives each triangle that is thinner than `thin` one colour. MSAA can take the colour from
    /// a little outside a triangle: where it changes fast, that makes dots of wrong colours.
    fn calm_colors(&mut self, thin: f32) {
        let slot = ArrayType::COLOR.ord() as usize;
        let colors = self.arrays.get(slot);
        let Some(colors) = colors.and_then(|c| c.try_to::<PackedColorArray>().ok()) else {
            return;
        };
        let old = colors.as_slice();
        if old.is_empty() {
            return;
        }
        // The triangles with new points: which old points, and the colour.
        let mut copied = vec![];
        let mut calm = vec![];
        for t in self.index.chunks_exact_mut(3) {
            let ids = [t[0], t[1], t[2]].map(|i| i as usize);
            let [a, b, c] = ids.map(|i| old[i]);
            if a == b && b == c || !is_thin(ids.map(|i| self.points[i]), thin) {
                continue;
            }
            let mean = |part: fn(&Color) -> f32| (part(&a) + part(&b) + part(&c)) / 3.0;
            let mean = Color::from_rgba(mean(|c| c.r), mean(|c| c.g), mean(|c| c.b), mean(|c| c.a));
            for (corner, id) in t.iter_mut().zip(ids) {
                *corner = (old.len() + copied.len()) as i32;
                copied.push(id);
                calm.push(mean);
            }
        }
        if copied.is_empty() {
            return;
        }
        let count = old.len();
        for i in 0..self.arrays.len() {
            if i != ArrayType::INDEX.ord() as usize {
                let longer = with_copies(&self.arrays.at(i), count, &copied);
                self.arrays.set(i, &longer);
            }
        }
        let colors: Vec<Color> = old.iter().chain(&calm).copied().collect();
        self.arrays
            .set(slot, &PackedColorArray::from(colors).to_variant());
        let index = PackedInt32Array::from(&self.index[..]);
        self.arrays
            .set(ArrayType::INDEX.ord() as usize, &index.to_variant());
        for id in copied {
            self.points.push(self.points[id]);
            self.normals.push(self.normals[id]);
        }
    }
}

/// The smallest height of the triangle is less than `thin`.
fn is_thin([a, b, c]: [Vector3; 3], thin: f32) -> bool {
    let longest = (b - a).length().max((c - b).length()).max((a - c).length());
    (b - a).cross(c - a).length() < thin * longest
}

/// One array of a surface with `count` points, and at its end the values of `copied` again.
fn with_copies(array: &Variant, count: usize, copied: &[usize]) -> Variant {
    fn longer<T: Clone>(old: &[T], count: usize, copied: &[usize]) -> Vec<T> {
        // Some arrays have more than one value for each point.
        let each = old.len() / count;
        let mut all = old.to_vec();
        for id in copied {
            all.extend_from_slice(&old[id * each..(id + 1) * each]);
        }
        all
    }
    // `try_to` alone also makes an empty array of nothing.
    macro_rules! same {
        ($kind:ty) => {
            <$kind>::from(longer(array.to::<$kind>().as_slice(), count, copied)).to_variant()
        };
    }
    match array.get_type() {
        VariantType::PACKED_VECTOR3_ARRAY => same!(PackedVector3Array),
        VariantType::PACKED_VECTOR2_ARRAY => same!(PackedVector2Array),
        VariantType::PACKED_COLOR_ARRAY => same!(PackedColorArray),
        VariantType::PACKED_FLOAT32_ARRAY => same!(PackedFloat32Array),
        VariantType::PACKED_FLOAT64_ARRAY => same!(PackedFloat64Array),
        VariantType::PACKED_INT32_ARRAY => same!(PackedInt32Array),
        VariantType::PACKED_BYTE_ARRAY => same!(PackedByteArray),
        _ => array.clone(),
    }
}

fn load_shape(file: &Path) -> Result<Shape, String> {
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let state = GltfState::new_gd();
    let error = GltfDocument::new_gd()
        .append_from_buffer_ex(&PackedByteArray::from(bytes), "", &state)
        .flags(DO_NOT_COMPRESS)
        .done();
    if error != godot::global::Error::OK {
        return Err(format!("not a good GLB file ({error:?})"));
    }
    let nodes = state.get_nodes();
    let meshes = state.get_meshes();
    let mut surfaces: Vec<(Surface, Option<Gd<Material>>)> = vec![];
    for node in nodes.iter_shared() {
        // A node with no mesh has -1.
        let number = usize::try_from(node.get_mesh()).ok();
        let Some(mesh) = number.and_then(|i| meshes.get(i)?.get_mesh()) else {
            continue;
        };
        let mut at = node.get_xform();
        let mut parent = node.get_parent();
        while let Some(up) = usize::try_from(parent).ok().and_then(|p| nodes.get(p)) {
            at = up.get_xform() * at;
            parent = up.get_parent();
        }
        for i in 0..mesh.get_surface_count() {
            if mesh.get_surface_primitive_type(i) == PrimitiveType::TRIANGLES {
                let surface = Surface::new(mesh.get_surface_arrays(i), at)?;
                surfaces.push((surface, mesh.get_surface_material(i)));
            }
        }
    }
    let all_points = || surfaces.iter().flat_map(|(s, _)| &s.points);
    let height = all_points().map(|p| p.y).fold(0.0, f32::max);
    if height <= 0.0 {
        return Err("no triangles above the floor (y = 0)".into());
    }

    for (surface, _) in &mut surfaces {
        surface.calm_colors(THIN * height);
    }

    let mut mesh = ArrayMesh::new_gd();
    let mut paints = vec![];
    let mut faces = vec![];
    let (mut points, mut normals, mut index) = (vec![], vec![], vec![]);
    for (s, material) in &surfaces {
        faces.extend(s.index.iter().map(|i| s.points[*i as usize]));
        let first = points.len() as i32;
        points.extend(&s.points);
        normals.extend(&s.normals);
        index.extend(s.index.iter().map(|i| first + i));
        mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &s.arrays);
        match material {
            Some(m) if m.get_name().to_string() != GAME_PAINT => {
                if let Ok(mut m) = m.clone().try_cast::<BaseMaterial3D>() {
                    // In glTF these colours always count, but Godot uses them for only some
                    // materials. A surface without them is white, so a shared material is safe.
                    if s.has_colors() {
                        m.set_flag(Flags::ALBEDO_FROM_VERTEX_COLOR, true);
                    }
                }
                let mirrors = [false, true].map(|tint| own_mirror(m, height, tint));
                paints.push(Paint::Own(m.clone(), mirrors));
            }
            _ => {
                paints.push(Paint::Game);
                let (points, normals, index) = welded(s);
                let uv = heights(&points, 0.0, height);
                add_surface(&mut mesh, &points, &normals, &uv, &index);
                paints.push(Paint::Line);
            }
        }
    }
    let mut ghost = ArrayMesh::new_gd();
    let uv = heights(&points, 1.0, height);
    add_surface(&mut ghost, &points, &normals, &uv, &index);
    let mut touch = TriangleMesh::new_gd();
    if !touch.create_from_faces(&PackedVector3Array::from(faces)) {
        return Err("bad triangles".into());
    }
    Ok(Shape {
        mesh,
        paints,
        ghost,
        touch,
        height,
    })
}

/// The reflection of a material from a file: its colour with a simple light.
fn own_mirror(material: &Gd<Material>, height: f32, tint: bool) -> Gd<ShaderMaterial> {
    let mut paint = paint(
        "own_mirror",
        &[("height", height.to_variant()), ("tint", tint.to_variant())],
    );
    if let Ok(m) = material.clone().try_cast::<BaseMaterial3D>() {
        paint.set_shader_parameter("color", &m.get_albedo().to_variant());
        let by_points = m.get_flag(Flags::ALBEDO_FROM_VERTEX_COLOR);
        paint.set_shader_parameter("by_points", &by_points.to_variant());
        if let Some(texture) = m.get_texture(TextureParam::ALBEDO) {
            paint.set_shader_parameter("picture", &texture.to_variant());
        }
    }
    paint
}

/// u: the same for all, v: how high the point is on the piece.
fn heights(points: &[Vector3], u: f32, height: f32) -> Vec<Vector2> {
    let uv = points.iter().map(|p| Vector2::new(u, p.y / height));
    uv.collect()
}

/// One vertex at each place, with the mean normal: the outline must not open at the edges.
fn welded(shape: &Surface) -> (Vec<Vector3>, Vec<Vector3>, Vec<i32>) {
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
