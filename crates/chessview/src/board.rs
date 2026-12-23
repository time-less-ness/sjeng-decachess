//! The board: a thin slab with round corners. The shader `board.gdshader` paints its top.

use chesscore::BoardSize;
use godot::classes::base_material_3d::ShadingMode;
use godot::classes::image::Format;
use godot::classes::label_3d::AlphaCutMode;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, Image, ImageTexture, Label3D, MeshInstance3D, Shader, ShaderMaterial,
    StandardMaterial3D, SystemFont, ViewportTexture,
};
use godot::prelude::*;

/// From the squares to the edge of the board, in squares.
pub const FRAME: f32 = 0.86;
/// From the squares to the inner line of the frame.
const LINE: f32 = 0.11;
const CORNER: f32 = 0.25;
pub const THICKNESS: f32 = 0.07;
const INK: Color = Color::from_rgb(0.02, 0.02, 0.02);
const LABEL_SIZE: f32 = 0.4;

/// The centre of a square on top of the board. File and rank start at 0.
pub fn square_centre(size: BoardSize, file: u8, rank: u8) -> Vector3 {
    let from_middle = |i: u8, n: u8| i as f32 - (n - 1) as f32 / 2.0;
    Vector3::new(
        from_middle(file, size.files()),
        0.0,
        -from_middle(rank, size.ranks()),
    )
}

/// Marks on a square, for `Board::mark`. The same numbers are in the shader.
pub mod mark {
    pub const LAST: u8 = 1;
    pub const CHOSEN: u8 = 2;
    pub const TARGET: u8 = 4;
    pub const CAPTURE: u8 = 8;
    pub const CHECK: u8 = 16;
    pub const HOVER: u8 = 32;
}

pub struct Board {
    node: Gd<Node3D>,
    /// The paint of the top.
    top: Gd<ShaderMaterial>,
    size: BoardSize,
    marks: Vec<u8>,
    texture: Gd<ImageTexture>,
}

impl Board {
    /// `mirror`: the pictures for the reflections, `Mirror::textures`.
    pub fn new(
        parent: &mut Gd<Node3D>,
        size: BoardSize,
        mirror: [Option<Gd<ViewportTexture>>; 2],
    ) -> Self {
        let marks = vec![0; size.files() as usize * size.ranks() as usize];
        let mut texture = ImageTexture::new_gd();
        if let Some(image) = marks_image(size, &marks) {
            texture.set_image(&image);
        }
        let (node, top) = new_board(size, mirror, &texture);
        parent.add_child(&node);
        Self {
            node,
            top,
            size,
            marks,
            texture,
        }
    }

    pub fn free(mut self) {
        self.node.queue_free();
    }

    /// Some pieces have colours: use both pictures of the reflections.
    pub fn set_colors(&mut self, on: bool) {
        self.top.set_shader_parameter("has_tint", &on.to_variant());
    }

    /// The marks of all squares: a1, b1, ... then rank 2.
    pub fn mark(&mut self, marks: Vec<u8>) {
        if marks != self.marks {
            if let Some(image) = marks_image(self.size, &marks) {
                self.texture.update(&image);
            }
            self.marks = marks;
        }
    }
}

fn marks_image(size: BoardSize, marks: &[u8]) -> Option<Gd<Image>> {
    let bytes = PackedByteArray::from(marks);
    let (w, h) = (size.files() as i32, size.ranks() as i32);
    Image::create_from_data(w, h, false, Format::R8, &bytes)
}

/// The square at a place on the board. File and rank start at 0.
pub fn square_at(size: BoardSize, place: Vector3) -> Option<(u8, u8)> {
    let file = (place.x + size.files() as f32 / 2.0).floor();
    let rank = (size.ranks() as f32 / 2.0 - place.z).floor();
    let ok = |v: f32, n: u8| (0.0..n as f32).contains(&v);
    (ok(file, size.files()) && ok(rank, size.ranks())).then_some((file as u8, rank as u8))
}

fn new_board(
    size: BoardSize,
    mirror: [Option<Gd<ViewportTexture>>; 2],
    marks: &Gd<ImageTexture>,
) -> (Gd<Node3D>, Gd<ShaderMaterial>) {
    let mut board = Node3D::new_alloc();
    board.set_name("Board");
    let (slab, top) = slab(size, mirror, marks);
    board.add_child(&slab);
    for file in 0..size.files() {
        let name = ((b'a' + file) as char).to_string();
        let x = square_centre(size, file, 0).x;
        let z = size.ranks() as f32 / 2.0 + (LINE + FRAME) / 2.0;
        label_pair(&mut board, &name, Vector3::new(x, 0.0, z));
    }
    for rank in 0..size.ranks() {
        let z = square_centre(size, 0, rank).z;
        let x = -(size.files() as f32 / 2.0 + (LINE + FRAME) / 2.0);
        // The label turns with its place, so the other side has the same rank at -z.
        let name = (rank + 1).to_string();
        let mut near = label(&name);
        near.set_position(Vector3::new(x, LIFT, z));
        board.add_child(&near);
        let mut far = label(&name);
        far.set_position(Vector3::new(-x, LIFT, z));
        far.rotate_y(std::f32::consts::PI);
        board.add_child(&far);
    }
    (board, top)
}

/// Labels are this far above the board.
const LIFT: f32 = 0.003;

/// A label on white's side, and the same on black's side for the other player.
fn label_pair(board: &mut Gd<Node3D>, text: &str, at: Vector3) {
    let mut near = label(text);
    near.set_position(at + Vector3::UP * LIFT);
    board.add_child(&near);
    let mut far = label(text);
    far.set_position(Vector3::new(at.x, LIFT, -at.z));
    far.rotate_y(std::f32::consts::PI);
    board.add_child(&far);
}

/// A font of the system. Georgia has old style numbers, as on the old board.
pub fn font() -> Gd<SystemFont> {
    let mut font = SystemFont::new_gd();
    font.set_font_names(&PackedStringArray::from(&[
        GString::from("Georgia"),
        GString::from("Baskerville"),
        GString::from("serif"),
    ]));
    font.set_generate_mipmaps(true);
    font
}

fn label(text: &str) -> Gd<Label3D> {
    const PIXELS: i32 = 96;
    let font = font();
    let mut label = Label3D::new_alloc();
    label.set_text(text);
    label.set_font(&font);
    label.set_font_size(PIXELS);
    // A thin outline in the same colour makes the letters bolder.
    label.set_outline_size(5);
    label.set_outline_modulate(INK);
    label.set_pixel_size(LABEL_SIZE / PIXELS as f32);
    label.set_modulate(INK);
    label.set_alpha_cut_mode(AlphaCutMode::DISABLED);
    label.set_texture_filter(
        godot::classes::base_material_3d::TextureFilter::LINEAR_WITH_MIPMAPS_ANISOTROPIC,
    );
    label.set_draw_flag(godot::classes::label_3d::DrawFlags::DOUBLE_SIDED, false);
    label.rotate_x(-std::f32::consts::FRAC_PI_2);
    label
}

fn slab(
    size: BoardSize,
    [mirror, tint]: [Option<Gd<ViewportTexture>>; 2],
    marks: &Gd<ImageTexture>,
) -> (Gd<MeshInstance3D>, Gd<ShaderMaterial>) {
    let half =
        Vector2::new(size.files() as f32, size.ranks() as f32) / 2.0 + Vector2::new(FRAME, FRAME);
    let outline = round_rect(half, CORNER);
    let n = outline.len();

    let mut mesh = ArrayMesh::new_gd();
    let mut top = vec![Vector3::ZERO];
    top.extend(outline.iter().map(|p| Vector3::new(p.x, 0.0, p.y)));
    let index = (0..n).flat_map(|i| [0, i + 1, (i + 1) % n + 1]);
    add_surface(&mut mesh, &top, index.map(|i| i as i32).collect());

    let side: Vec<Vector3> = outline
        .iter()
        .flat_map(|p| [0.0, -THICKNESS].map(|y| Vector3::new(p.x, y, p.y)))
        .collect();
    let index = (0..n).flat_map(|i| {
        let (a, b) = (2 * i, 2 * ((i + 1) % n));
        [a, a + 1, b, b, a + 1, b + 1]
    });
    add_surface(&mut mesh, &side, index.map(|i| i as i32).collect());

    let mut paint = ShaderMaterial::new_gd();
    paint.set_shader(&load::<Shader>("res://shaders/board.gdshader"));
    let squares = Vector2::new(size.files() as f32, size.ranks() as f32);
    paint.set_shader_parameter("marks", &marks.to_variant());
    paint.set_shader_parameter("mirror", &mirror.to_variant());
    paint.set_shader_parameter("mirror_tint", &tint.to_variant());
    paint.set_shader_parameter("squares", &squares.to_variant());
    paint.set_shader_parameter("line_at", &LINE.to_variant());
    paint.set_shader_parameter("edge_at", &FRAME.to_variant());
    paint.set_shader_parameter("edge_radius", &CORNER.to_variant());
    mesh.surface_set_material(0, &paint);
    let mut ink = StandardMaterial3D::new_gd();
    ink.set_shading_mode(ShadingMode::UNSHADED);
    ink.set_albedo(INK);
    mesh.surface_set_material(1, &ink);

    let mut node = MeshInstance3D::new_alloc();
    node.set_name("Slab");
    node.set_mesh(&mesh);
    (node, paint)
}

fn add_surface(mesh: &mut Gd<ArrayMesh>, points: &[Vector3], index: Vec<i32>) {
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    arrays.set(
        ArrayType::VERTEX.ord() as usize,
        &PackedVector3Array::from(points).to_variant(),
    );
    arrays.set(
        ArrayType::INDEX.ord() as usize,
        &PackedInt32Array::from(index).to_variant(),
    );
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
}

/// The points of a rectangle with round corners, clockwise as seen from above
/// (x to the right, y toward the viewer).
fn round_rect(half: Vector2, radius: f32) -> Vec<Vector2> {
    const STEPS: usize = 12;
    let quarter = std::f32::consts::FRAC_PI_2;
    let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
    corners
        .into_iter()
        .enumerate()
        .flat_map(|(i, (sx, sy))| {
            let centre = Vector2::new(sx * (half.x - radius), sy * (half.y - radius));
            (0..=STEPS).map(move |k| {
                let a = quarter * (i as f32 + k as f32 / STEPS as f32);
                centre + Vector2::new(a.cos(), a.sin()) * radius
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_are_around_the_centre() {
        let size = "12x10".parse().unwrap();
        assert_eq!(square_centre(size, 0, 0), Vector3::new(-5.5, 0.0, 4.5));
        assert_eq!(square_centre(size, 11, 9), Vector3::new(5.5, 0.0, -4.5));
    }

    #[test]
    fn finds_the_square_at_a_place() {
        let size = "12x10".parse().unwrap();
        for (file, rank) in [(0, 0), (11, 9), (4, 1)] {
            let at = square_centre(size, file, rank) + Vector3::new(0.4, 0.0, -0.4);
            assert_eq!(square_at(size, at), Some((file, rank)));
        }
        assert_eq!(square_at(size, Vector3::new(6.1, 0.0, 0.0)), None);
        assert_eq!(square_at(size, Vector3::new(0.0, 0.0, 5.1)), None);
    }

    #[test]
    fn outline_stays_in_the_rectangle() {
        let half = Vector2::new(6.0, 5.0);
        let points = round_rect(half, 0.25);
        let most = |f: fn(&Vector2) -> f32| points.iter().map(f).fold(f32::MIN, f32::max);
        assert!((most(|p| p.x) - 6.0).abs() < 1e-5 && (most(|p| -p.x) - 6.0).abs() < 1e-5);
        assert!((most(|p| p.y) - 5.0).abs() < 1e-5 && (most(|p| -p.y) - 5.0).abs() < 1e-5);
        // All turns go the same way.
        let n = points.len();
        for i in 0..n {
            let (a, b, c) = (points[i], points[(i + 1) % n], points[(i + 2) % n]);
            assert!((b - a).cross(c - b) > -1e-4);
        }
    }
}
