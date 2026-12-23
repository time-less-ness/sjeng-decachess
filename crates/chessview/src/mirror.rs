//! The picture for the reflections: the pieces as a camera under the board sees them.
//! `board.gdshader` puts it on the tiles.

use godot::classes::environment::BgMode;
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::viewport::Msaa;
use godot::classes::{Camera3D, Environment, SubViewport, ViewportTexture};
use godot::prelude::*;

/// Things that only the mirror camera sees.
pub const LAYER: u32 = 1 << 1;

pub struct Mirror {
    view: Gd<SubViewport>,
    camera: Gd<Camera3D>,
}

impl Mirror {
    pub fn new(parent: &mut Gd<Node3D>) -> Self {
        let mut view = SubViewport::new_alloc();
        view.set_name("Mirror");
        view.set_msaa_3d(Msaa::MSAA_4X);
        view.set_update_mode(UpdateMode::ALWAYS);
        let mut env = Environment::new_gd();
        env.set_background(BgMode::COLOR);
        env.set_bg_color(Color::BLACK);
        let mut camera = Camera3D::new_alloc();
        camera.set_environment(&env);
        camera.set_cull_mask(LAYER);
        view.add_child(&camera);
        parent.add_child(&view);
        camera.make_current();
        Self { view, camera }
    }

    pub fn texture(&self) -> Option<Gd<ViewportTexture>> {
        self.view.get_texture()
    }

    /// Sees what `eye` sees in a mirror at height `y`.
    pub fn follow(&mut self, eye: &Gd<Camera3D>, window: Vector2, y: f32) {
        let size = Vector2i::new(window.x.max(2.0) as i32, window.y.max(2.0) as i32);
        if self.view.get_size() != size {
            self.view.set_size(size);
        }
        self.camera.set_projection(eye.get_projection());
        self.camera.set_fov(eye.get_fov());
        self.camera.set_size(eye.get_size());
        self.camera
            .set_global_transform(mirrored(eye.get_global_transform(), y));
    }
}

/// The picture of this camera is upside down: the right side stays right.
fn mirrored(eye: Transform3D, y: f32) -> Transform3D {
    let flip = |v: Vector3| Vector3::new(v.x, -v.y, v.z);
    let b = eye.basis;
    let mut origin = flip(eye.origin);
    origin.y += 2.0 * y;
    Transform3D::new(
        Basis::from_cols(flip(b.col_a()), -flip(b.col_b()), flip(b.col_c())),
        origin,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_the_mirrored_point_upside_down() {
        let eye = Transform3D::new(
            Basis::from_euler(EulerOrder::YXZ, Vector3::new(-0.9, -0.7, 0.0)),
            Vector3::new(-6.0, 12.0, 6.5),
        );
        let (y, p) = (0.02, Vector3::new(1.0, 0.8, -2.0));
        let below = Vector3::new(p.x, 2.0 * y - p.y, p.z);
        let direct = eye.affine_inverse() * below;
        let m = mirrored(eye, y);
        let seen = m.affine_inverse() * p;
        assert!(seen.distance_to(Vector3::new(direct.x, -direct.y, direct.z)) < 1e-4);
        // A real camera: not turned inside out.
        assert!(m.basis.determinant() > 0.99);
    }
}
