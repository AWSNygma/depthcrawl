//! The head-coupled camera.
//!
//! The physical screen is the plane z = 0 in millimetres (origin at the panel
//! centre, +x right, +y up, +z toward the viewer). The dungeon is placed in that
//! space like a diorama: a rigid map from world metres to screen millimetres puts
//! the hero's surroundings around the glass, with tall things (characters,
//! walls, spells, the meteor) standing out in front of it and the floor and the
//! chasms receding behind it. Each frame the scene is drawn with a true
//! off-axis frustum from the tracked eye through the window rectangle, so the
//! picture is geometrically what you would see through a real window.

use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::display::MmRect;

#[derive(Clone, Copy, Debug)]
pub struct Rig {
    /// Horizontal viewing direction (radians around +Y). 45° gives the classic diamond view.
    pub yaw: f32,
    /// Camera pitch below the horizon (radians). Steeper = more "looking into a box".
    pub pitch: f32,
    /// Millimetres on the glass per world metre at the focus.
    pub mm_per_m: f32,
    /// Extra scale on the axis toward the viewer (>1 exaggerates pop-out and depth).
    pub depth_scale: f32,
    /// World height (m) at the focus that coincides with the glass.
    pub plane_height: f32,
    /// World point the view is centred on (the hero, smoothed).
    pub focus: Vec3,
    /// Where on the window the focus sits, in mm from the window centre.
    pub screen_offset: Vec2,
}

impl Rig {
    /// (right, up, toward-viewer) unit vectors of the glass expressed in world space.
    pub fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let fh = Vec3::new(self.yaw.sin(), 0.0, -self.yaw.cos());
        let look = fh * self.pitch.cos() - Vec3::Y * self.pitch.sin();
        let right = look.cross(Vec3::Y).normalize();
        let up = right.cross(look).normalize();
        (right, up, -look)
    }

    /// Affine map from world metres to screen millimetres.
    pub fn world_to_mm(&self, window_centre: Vec2) -> Mat4 {
        let (r, u, n) = self.basis();
        let rot = Mat4::from_cols(
            Vec4::new(r.x, u.x, n.x, 0.0),
            Vec4::new(r.y, u.y, n.y, 0.0),
            Vec4::new(r.z, u.z, n.z, 0.0),
            Vec4::W,
        );
        let k = self.mm_per_m;
        let anchor = Vec3::new(self.focus.x, self.plane_height, self.focus.z);
        let c = window_centre + self.screen_offset;
        Mat4::from_translation(Vec3::new(c.x, c.y, 0.0))
            * Mat4::from_scale(Vec3::new(k, k, k * self.depth_scale))
            * rot
            * Mat4::from_translation(-anchor)
    }
}

/// Right-handed off-axis perspective with depth in 0..1 (wgpu), looking down -z.
pub fn frustum(l: f32, r: f32, b: f32, t: f32, n: f32, f: f32) -> Mat4 {
    Mat4::from_cols(
        Vec4::new(2.0 * n / (r - l), 0.0, 0.0, 0.0),
        Vec4::new(0.0, 2.0 * n / (t - b), 0.0, 0.0),
        Vec4::new((r + l) / (r - l), (t + b) / (t - b), f / (n - f), -1.0),
        Vec4::new(0.0, 0.0, n * f / (n - f), 0.0),
    )
}

/// Generalised perspective projection (Kooima) for a screen-aligned window at z = 0.
pub fn off_axis(win: MmRect, eye: Vec3, near: f32, far: f32) -> Mat4 {
    let d = eye.z.max(1.0);
    let s = near / d;
    let p = frustum((win.x0 - eye.x) * s, (win.x1 - eye.x) * s, (win.y0 - eye.y) * s, (win.y1 - eye.y) * s, near, far);
    p * Mat4::from_translation(-eye)
}

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub rig: Rig,
    pub win: MmRect,
    pub eye_mm: Vec3,
    pub eye_world: Vec3,
    pub world_to_mm: Mat4,
    pub mm_to_world: Mat4,
    pub view_proj: Mat4,
    pub px: (u32, u32),
}

impl View {
    pub fn new(rig: Rig, win: MmRect, eye_mm: Vec3, px: (u32, u32)) -> Self {
        let centre = Vec2::new((win.x0 + win.x1) * 0.5, (win.y0 + win.y1) * 0.5);
        let world_to_mm = rig.world_to_mm(centre);
        let mm_to_world = world_to_mm.inverse();
        let near = 12.0;
        let far = eye_mm.z + 6000.0;
        let view_proj = off_axis(win, eye_mm, near, far) * world_to_mm;
        View { rig, win, eye_mm, eye_world: mm_to_world.transform_point3(eye_mm), world_to_mm, mm_to_world, view_proj, px }
    }

    /// World-space ray from the eye through a window pixel (the cursor is on the glass).
    pub fn ray(&self, px: f32, py: f32) -> (Vec3, Vec3) {
        let u = px / self.px.0.max(1) as f32;
        let v = py / self.px.1.max(1) as f32;
        let on_glass = Vec3::new(self.win.x0 + u * self.win.width(), self.win.y1 - v * self.win.height(), 0.0);
        let a = self.eye_world;
        let b = self.mm_to_world.transform_point3(on_glass);
        (a, (b - a).normalize())
    }

    /// Projects a world point to window pixels; None if behind the eye.
    pub fn project(&self, p: Vec3) -> Option<Vec2> {
        let c = self.view_proj * p.extend(1.0);
        if c.w <= 1e-4 {
            return None;
        }
        let ndc = c.truncate() / c.w;
        Some(Vec2::new((ndc.x * 0.5 + 0.5) * self.px.0 as f32, (0.5 - ndc.y * 0.5) * self.px.1 as f32))
    }

    /// Distance (mm) a world point sits in front of the glass (negative = behind).
    pub fn popout_mm(&self, p: Vec3) -> f32 {
        self.world_to_mm.transform_point3(p).z
    }

    /// World direction pointing out of the screen toward the viewer.
    pub fn toward_viewer(&self) -> Vec3 {
        self.rig.basis().2
    }
}

/// Intersects a ray with the horizontal plane y = h.
pub fn ray_plane_y(o: Vec3, d: Vec3, h: f32) -> Option<Vec3> {
    if d.y.abs() < 1e-5 {
        return None;
    }
    let t = (h - o.y) / d.y;
    (t > 0.0).then(|| o + d * t)
}

/// Closest distance between a ray and a vertical segment (a capsule axis) and the ray parameter.
pub fn ray_capsule(o: Vec3, d: Vec3, base: Vec3, height: f32, radius: f32) -> Option<f32> {
    // Sample along the segment; cheap and robust enough for picking.
    let mut best: Option<f32> = None;
    for i in 0..=6 {
        let p = base + Vec3::Y * (height * i as f32 / 6.0);
        let t = (p - o).dot(d);
        if t <= 0.0 {
            continue;
        }
        let dist = (o + d * t - p).length();
        if dist < radius {
            best = Some(best.map_or(t, |b: f32| b.min(t)));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig() -> Rig {
        Rig {
            yaw: 0.7,
            pitch: 1.0,
            mm_per_m: 30.0,
            depth_scale: 1.0,
            plane_height: 0.5,
            focus: Vec3::new(10.0, 0.0, 4.0),
            screen_offset: Vec2::ZERO,
        }
    }

    fn win() -> MmRect {
        MmRect { x0: -150.0, y0: -97.0, x1: 150.0, y1: 97.0 }
    }

    #[test]
    fn anchor_is_on_the_glass_at_window_centre() {
        let v = View::new(rig(), win(), Vec3::new(0.0, 0.0, 500.0), (1000, 650));
        let p = v.world_to_mm.transform_point3(Vec3::new(10.0, 0.5, 4.0));
        assert!(p.length() < 1e-3, "{p:?}");
        // Points above the anchor stand out of the screen.
        assert!(v.popout_mm(Vec3::new(10.0, 2.0, 4.0)) > 0.0);
        assert!(v.popout_mm(Vec3::new(10.0, 0.0, 4.0)) < 0.0);
    }

    #[test]
    fn points_on_the_glass_do_not_move_with_the_eye() {
        let r = rig();
        let glass = Vec3::new(40.0, -20.0, 0.0);
        let w = r.world_to_mm(Vec2::ZERO).inverse().transform_point3(glass);
        let a = View::new(r, win(), Vec3::new(0.0, 0.0, 500.0), (1000, 650)).project(w).unwrap();
        let b = View::new(r, win(), Vec3::new(120.0, 40.0, 420.0), (1000, 650)).project(w).unwrap();
        assert!((a - b).length() < 0.05, "{a} {b}");
    }

    #[test]
    fn popped_out_points_move_against_the_eye_and_deep_points_with_it() {
        let r = rig();
        let inv = r.world_to_mm(Vec2::ZERO).inverse();
        let near = inv.transform_point3(Vec3::new(0.0, 0.0, 80.0));
        let deep = inv.transform_point3(Vec3::new(0.0, 0.0, -200.0));
        let e0 = View::new(r, win(), Vec3::new(0.0, 0.0, 500.0), (1000, 650));
        let e1 = View::new(r, win(), Vec3::new(100.0, 0.0, 500.0), (1000, 650));
        let dn = e1.project(near).unwrap().x - e0.project(near).unwrap().x;
        let dd = e1.project(deep).unwrap().x - e0.project(deep).unwrap().x;
        // Things in front of the glass slide against your head motion, deep things with it.
        assert!(dn < -1.0, "near moved {dn}");
        assert!(dd > 1.0, "deep moved {dd}");
    }

    #[test]
    fn cursor_ray_hits_what_is_under_it() {
        let v = View::new(rig(), win(), Vec3::new(60.0, 30.0, 450.0), (1000, 650));
        let target = Vec3::new(12.0, 0.0, 6.0);
        let px = v.project(target).unwrap();
        let (o, d) = v.ray(px.x, px.y);
        let hit = ray_plane_y(o, d, 0.0).unwrap();
        assert!((hit - target).length() < 1e-2, "{hit} vs {target}");
    }
}
