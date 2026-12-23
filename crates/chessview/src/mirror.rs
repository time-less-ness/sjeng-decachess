//! The picture for the reflections: the pieces as a camera under the board sees them.
//! `board.gdshader` puts it on the tiles.

use godot::classes::environment::BgMode;
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::viewport::Msaa;
use godot::classes::{Camera3D, Environment, SubViewport, ViewportTexture};
use godot::prelude::*;

/// Things that only the mirror camera sees.
pub const LAYER: u32 = 1 << 1;

/// The same for the second picture. It has the green of pieces with colours.
pub const TINT: u32 = 1 << 2;

pub struct Mirror {
    /// For `LAYER` and `TINT`.
    views: [(Gd<SubViewport>, Gd<Camera3D>); 2],
}

impl Mirror {
    pub fn new(parent: &mut Gd<Node3D>) -> Self {
        let views = [("Mirror", LAYER), ("MirrorTint", TINT)].map(|(name, layer)| {
            let mut view = SubViewport::new_alloc();
            view.set_name(name);
            view.set_msaa_3d(Msaa::MSAA_4X);
            view.set_update_mode(UpdateMode::ALWAYS);
            let mut env = Environment::new_gd();
            env.set_background(BgMode::COLOR);
            env.set_bg_color(Color::BLACK);
            let mut camera = Camera3D::new_alloc();
            camera.set_environment(&env);
            camera.set_cull_mask(layer);
            view.add_child(&camera);
            parent.add_child(&view);
            camera.make_current();
            (view, camera)
        });
        let mut mirror = Self { views };
        mirror.set_colors(false);
        mirror
    }

    pub fn textures(&self) -> [Option<Gd<ViewportTexture>>; 2] {
        [0, 1].map(|i| self.views[i].0.get_texture())
    }

    /// The second picture costs time, so it is only made for pieces with colours.
    pub fn set_colors(&mut self, on: bool) {
        let mode = if on {
            UpdateMode::ALWAYS
        } else {
            UpdateMode::DISABLED
        };
        self.views[1].0.set_update_mode(mode);
    }

    /// Sees what `eye` sees in the top of the board, which is at height 0.
    pub fn follow(&mut self, eye: &Gd<Camera3D>, window: Vector2) {
        let size = Vector2i::new(window.x.max(2.0) as i32, window.y.max(2.0) as i32);
        for (view, camera) in &mut self.views {
            if view.get_size() != size {
                view.set_size(size);
            }
            camera.set_projection(eye.get_projection());
            camera.set_fov(eye.get_fov());
            camera.set_size(eye.get_size());
            camera.set_global_transform(mirrored(eye.get_global_transform()));
        }
    }
}

/// The picture of this camera is upside down: the right side stays right.
fn mirrored(eye: Transform3D) -> Transform3D {
    let flip = |v: Vector3| Vector3::new(v.x, -v.y, v.z);
    let b = eye.basis;
    Transform3D::new(
        Basis::from_cols(flip(b.col_a()), -flip(b.col_b()), flip(b.col_c())),
        flip(eye.origin),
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
        let p = Vector3::new(1.0, 0.8, -2.0);
        let below = Vector3::new(p.x, -p.y, p.z);
        let direct = eye.affine_inverse() * below;
        let m = mirrored(eye);
        let seen = m.affine_inverse() * p;
        assert!(seen.distance_to(Vector3::new(direct.x, -direct.y, direct.z)) < 1e-4);
        // A real camera: not turned inside out.
        assert!(m.basis.determinant() > 0.99);
    }
}
