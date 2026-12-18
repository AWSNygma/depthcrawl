//! Procedural mesh construction: every model in the game is built here from
//! primitives (boxes, lathes, extrusions, displaced rocks) with per-vertex colour.

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec2, Vec3, Vec4};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    /// rgb albedo (linear), a = emissive strength (0 = not emissive).
    pub color: [f32; 4],
}

#[derive(Default, Clone)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// Small deterministic hash used for procedural variation.
pub fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

pub fn hashf(x: u32) -> f32 {
    (hash(x) & 0xff_ffff) as f32 / 16_777_215.0
}

pub fn hash3(p: Vec3, seed: u32) -> f32 {
    let q = (p * 97.0).round();
    hashf((q.x as i32 as u32).wrapping_mul(73_856_093) ^ (q.y as i32 as u32).wrapping_mul(19_349_663) ^ (q.z as i32 as u32).wrapping_mul(83_492_791) ^ seed)
}

pub struct MeshBuilder {
    pub data: MeshData,
    color: Vec4,
    stack: Vec<Mat4>,
    xf: Mat4,
    mirrored: bool,
}

impl Default for MeshBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl MeshBuilder {
    pub fn new() -> Self {
        Self { data: MeshData::default(), color: Vec4::new(0.8, 0.8, 0.8, 0.0), stack: Vec::new(), xf: Mat4::IDENTITY, mirrored: false }
    }

    pub fn finish(self) -> MeshData {
        self.data
    }

    /// Sets the albedo for following geometry.
    pub fn color(&mut self, rgb: [f32; 3]) -> &mut Self {
        self.color = Vec4::new(rgb[0], rgb[1], rgb[2], 0.0);
        self
    }

    /// Sets an emissive colour: `rgb` glows at `strength`.
    pub fn glow(&mut self, rgb: [f32; 3], strength: f32) -> &mut Self {
        self.color = Vec4::new(rgb[0], rgb[1], rgb[2], strength);
        self
    }

    pub fn push(&mut self, m: Mat4) {
        self.stack.push(self.xf);
        self.xf *= m;
        self.mirrored = self.xf.determinant() < 0.0;
    }

    pub fn pop(&mut self) {
        self.xf = self.stack.pop().unwrap_or(Mat4::IDENTITY);
        self.mirrored = self.xf.determinant() < 0.0;
    }

    /// Pushes a triangle's indices, keeping outward winding under mirroring transforms.
    fn idx(&mut self, a: u32, b: u32, c: u32) {
        if self.mirrored {
            self.data.indices.extend_from_slice(&[a, c, b]);
        } else {
            self.data.indices.extend_from_slice(&[a, b, c]);
        }
    }

    pub fn with(&mut self, m: Mat4, f: impl FnOnce(&mut Self)) {
        self.push(m);
        f(self);
        self.pop();
    }

    fn emit(&mut self, p: Vec3, n: Vec3) -> u32 {
        let wp = self.xf.transform_point3(p);
        let nm = Mat3::from_mat4(self.xf).inverse().transpose();
        let wn = (nm * n).normalize_or_zero();
        let i = self.data.vertices.len() as u32;
        self.data.vertices.push(Vertex { pos: wp.into(), normal: wn.into(), color: self.color.into() });
        i
    }

    fn emit_c(&mut self, p: Vec3, n: Vec3, c: Vec4) -> u32 {
        let old = self.color;
        self.color = c;
        let i = self.emit(p, n);
        self.color = old;
        i
    }

    /// Flat-shaded triangle (counter-clockwise seen from outside).
    pub fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3) {
        let n = (b - a).cross(c - a).normalize_or_zero();
        let i0 = self.emit(a, n);
        let i1 = self.emit(b, n);
        let i2 = self.emit(c, n);
        self.idx(i0, i1, i2);
    }

    pub fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3) {
        let n = (b - a).cross(c - a).normalize_or_zero();
        let i0 = self.emit(a, n);
        let i1 = self.emit(b, n);
        let i2 = self.emit(c, n);
        let i3 = self.emit(d, n);
        self.idx(i0, i1, i2);
        self.idx(i0, i2, i3);
    }

    /// Axis-aligned box given its centre and half extents.
    pub fn cuboid(&mut self, c: Vec3, h: Vec3) {
        let p = |x: f32, y: f32, z: f32| c + Vec3::new(x * h.x, y * h.y, z * h.z);
        // +x
        self.quad(p(1., -1., 1.), p(1., -1., -1.), p(1., 1., -1.), p(1., 1., 1.));
        // -x
        self.quad(p(-1., -1., -1.), p(-1., -1., 1.), p(-1., 1., 1.), p(-1., 1., -1.));
        // +y
        self.quad(p(-1., 1., 1.), p(1., 1., 1.), p(1., 1., -1.), p(-1., 1., -1.));
        // -y
        self.quad(p(-1., -1., -1.), p(1., -1., -1.), p(1., -1., 1.), p(-1., -1., 1.));
        // +z
        self.quad(p(-1., -1., 1.), p(1., -1., 1.), p(1., 1., 1.), p(-1., 1., 1.));
        // -z
        self.quad(p(1., -1., -1.), p(-1., -1., -1.), p(-1., 1., -1.), p(1., 1., -1.));
    }

    /// Box with chamfered vertical edges and a bevelled top, which reads much
    /// better under lighting than a plain cuboid.
    pub fn bevel_box(&mut self, c: Vec3, h: Vec3, b: f32) {
        let b = b.min(h.x * 0.9).min(h.z * 0.9).min(h.y * 0.9);
        // Octagonal prism for the body, top inset by b.
        let ring = |hx: f32, hz: f32, b: f32| -> [Vec2; 8] {
            [
                Vec2::new(hx - b, hz),
                Vec2::new(hx, hz - b),
                Vec2::new(hx, -hz + b),
                Vec2::new(hx - b, -hz),
                Vec2::new(-hx + b, -hz),
                Vec2::new(-hx, -hz + b),
                Vec2::new(-hx, hz - b),
                Vec2::new(-hx + b, hz),
            ]
        };
        let lo = ring(h.x, h.z, b);
        let mid = lo;
        let top = ring(h.x - b, h.z - b, b * 0.6);
        let y0 = c.y - h.y;
        let y1 = c.y + h.y - b;
        let y2 = c.y + h.y;
        let v = |r: &[Vec2; 8], i: usize, y: f32| Vec3::new(c.x + r[i % 8].x, y, c.z + r[i % 8].y);
        for i in 0..8 {
            let j = (i + 1) % 8;
            self.quad(v(&lo, i, y0), v(&lo, j, y0), v(&mid, j, y1), v(&mid, i, y1));
            self.quad(v(&mid, i, y1), v(&mid, j, y1), v(&top, j, y2), v(&top, i, y2));
        }
        // Caps.
        let ct = Vec3::new(c.x, y2, c.z);
        let cb = Vec3::new(c.x, y0, c.z);
        for i in 0..8 {
            let j = (i + 1) % 8;
            self.tri(ct, v(&top, i, y2), v(&top, j, y2));
            self.tri(cb, v(&lo, j, y0), v(&lo, i, y0));
        }
    }

    /// Surface of revolution around +Y. `profile` is (radius, y) from bottom to top.
    /// Smooth normals around the axis; flat between profile rings when `smooth` is false.
    pub fn lathe(&mut self, profile: &[(f32, f32)], segments: usize, smooth: bool) {
        let seg = segments.max(3);
        let n = profile.len();
        if n < 2 {
            return;
        }
        for k in 0..n - 1 {
            let (r0, y0) = profile[k];
            let (r1, y1) = profile[k + 1];
            for s in 0..seg {
                let a0 = s as f32 / seg as f32 * std::f32::consts::TAU;
                let a1 = (s + 1) as f32 / seg as f32 * std::f32::consts::TAU;
                let d0 = Vec3::new(a0.cos(), 0.0, -a0.sin());
                let d1 = Vec3::new(a1.cos(), 0.0, -a1.sin());
                let p00 = d0 * r0 + Vec3::Y * y0;
                let p01 = d1 * r0 + Vec3::Y * y0;
                let p10 = d0 * r1 + Vec3::Y * y1;
                let p11 = d1 * r1 + Vec3::Y * y1;
                if smooth {
                    let slope = Vec2::new(y1 - y0, -(r1 - r0)).normalize_or_zero();
                    let n0 = (d0 * slope.x + Vec3::Y * slope.y).normalize_or_zero();
                    let n1 = (d1 * slope.x + Vec3::Y * slope.y).normalize_or_zero();
                    let c = self.color;
                    let i0 = self.emit_c(p00, n0, c);
                    let i1 = self.emit_c(p01, n1, c);
                    let i2 = self.emit_c(p11, n1, c);
                    let i3 = self.emit_c(p10, n0, c);
                    self.idx(i0, i1, i2);
                    self.idx(i0, i2, i3);
                } else if r1 < 1e-5 {
                    self.tri(p00, p01, p10);
                } else if r0 < 1e-5 {
                    self.tri(p00, p11, p10);
                } else {
                    self.quad(p00, p01, p11, p10);
                }
            }
        }
        // Caps where the profile does not close.
        let (rb, yb) = profile[0];
        let (rt, yt) = profile[n - 1];
        for s in 0..seg {
            let a0 = s as f32 / seg as f32 * std::f32::consts::TAU;
            let a1 = (s + 1) as f32 / seg as f32 * std::f32::consts::TAU;
            let d0 = Vec3::new(a0.cos(), 0.0, -a0.sin());
            let d1 = Vec3::new(a1.cos(), 0.0, -a1.sin());
            if rb > 1e-5 {
                self.tri(Vec3::Y * yb, d1 * rb + Vec3::Y * yb, d0 * rb + Vec3::Y * yb);
            }
            if rt > 1e-5 {
                self.tri(Vec3::Y * yt, d0 * rt + Vec3::Y * yt, d1 * rt + Vec3::Y * yt);
            }
        }
    }

    /// Cylinder / frustum along +Y from `y0` to `y1` centred on `c` (xz).
    pub fn cylinder(&mut self, c: Vec3, r0: f32, r1: f32, h: f32, seg: usize) {
        self.with(Mat4::from_translation(c), |m| m.lathe(&[(r0, 0.0), (r1, h)], seg, false));
    }

    pub fn smooth_cylinder(&mut self, c: Vec3, r0: f32, r1: f32, h: f32, seg: usize) {
        self.with(Mat4::from_translation(c), |m| m.lathe(&[(r0, 0.0), (r1, h)], seg, true));
    }

    /// A limb: a tapered cylinder between two points.
    pub fn limb(&mut self, a: Vec3, b: Vec3, ra: f32, rb: f32, seg: usize) {
        let d = b - a;
        let len = d.length();
        if len < 1e-5 {
            return;
        }
        let rot = glam::Quat::from_rotation_arc(Vec3::Y, d / len);
        self.with(Mat4::from_rotation_translation(rot, a), |m| m.lathe(&[(ra, 0.0), (rb, len)], seg, false));
    }

    /// UV sphere with smooth normals; scaled by `s` per axis.
    pub fn ellipsoid(&mut self, c: Vec3, s: Vec3, seg_u: usize, seg_v: usize) {
        let base = self.data.vertices.len() as u32;
        let (su, sv) = (seg_u.max(3), seg_v.max(2));
        for j in 0..=sv {
            let v = j as f32 / sv as f32;
            let th = v * std::f32::consts::PI;
            for i in 0..=su {
                let u = i as f32 / su as f32;
                let ph = u * std::f32::consts::TAU;
                let n = Vec3::new(th.sin() * ph.cos(), th.cos(), -th.sin() * ph.sin());
                let p = c + n * s;
                let nn = (n / s).normalize_or_zero();
                self.emit(p, nn);
            }
        }
        for j in 0..sv {
            for i in 0..su {
                let a = base + (j * (su + 1) + i) as u32;
                let b = a + (su + 1) as u32;
                self.idx(a, b, a + 1);
                self.idx(a + 1, b, b + 1);
            }
        }
    }

    pub fn sphere(&mut self, c: Vec3, r: f32, seg: usize) {
        self.ellipsoid(c, Vec3::splat(r), seg, seg / 2 + 1);
    }

    /// Faceted low-poly sphere (flat normals), optionally jittered into a rock.
    pub fn rock(&mut self, c: Vec3, s: Vec3, jitter: f32, seed: u32, seg: usize) {
        let su = seg.max(4);
        let sv = (seg / 2).max(3);
        let mut grid = vec![Vec3::ZERO; (su + 1) * (sv + 1)];
        for j in 0..=sv {
            let th = j as f32 / sv as f32 * std::f32::consts::PI;
            for i in 0..=su {
                let ph = (i % su) as f32 / su as f32 * std::f32::consts::TAU;
                let n = Vec3::new(th.sin() * ph.cos(), th.cos(), -th.sin() * ph.sin());
                let key = if j == 0 || j == sv { (j * 1000) as u32 } else { (j * 1000 + (i % su)) as u32 };
                let k = 1.0 + (hashf(key ^ seed.wrapping_mul(2_654_435_761)) - 0.5) * 2.0 * jitter;
                grid[j * (su + 1) + i] = c + n * s * k;
            }
        }
        for j in 0..sv {
            for i in 0..su {
                let a = grid[j * (su + 1) + i];
                let b = grid[(j + 1) * (su + 1) + i];
                let cc = grid[(j + 1) * (su + 1) + i + 1];
                let d = grid[j * (su + 1) + i + 1];
                if j != 0 {
                    self.tri(a, b, d);
                }
                if j != sv - 1 {
                    self.tri(d, b, cc);
                }
            }
        }
    }

    /// Extrudes a 2D polygon (in the XY plane, counter-clockwise) along Z by `depth`, centred.
    /// Fan triangulation, so the polygon must be star-shaped around its first vertex's centroid.
    pub fn extrude(&mut self, pts: &[Vec2], depth: f32) {
        let n = pts.len();
        if n < 3 {
            return;
        }
        let hz = depth / 2.0;
        let centroid = pts.iter().copied().sum::<Vec2>() / n as f32;
        let f = |p: Vec2, z: f32| Vec3::new(p.x, p.y, z);
        for i in 0..n {
            let a = pts[i];
            let b = pts[(i + 1) % n];
            self.tri(f(centroid, hz), f(a, hz), f(b, hz));
            self.tri(f(centroid, -hz), f(b, -hz), f(a, -hz));
            self.quad(f(a, -hz), f(b, -hz), f(b, hz), f(a, hz));
        }
    }

    /// A blade: diamond cross-section extrusion tapering to a point along +Y.
    pub fn blade(&mut self, base: Vec3, len: f32, width: f32, thick: f32) {
        let tip = base + Vec3::Y * len;
        let w = width / 2.0;
        let t = thick / 2.0;
        let shoulder = base + Vec3::Y * (len * 0.82);
        let l0 = base + Vec3::new(-w, 0.0, 0.0);
        let r0 = base + Vec3::new(w, 0.0, 0.0);
        let f0 = base + Vec3::new(0.0, 0.0, t);
        let b0 = base + Vec3::new(0.0, 0.0, -t);
        let l1 = shoulder + Vec3::new(-w, 0.0, 0.0);
        let r1 = shoulder + Vec3::new(w, 0.0, 0.0);
        let f1 = shoulder + Vec3::new(0.0, 0.0, t);
        let b1 = shoulder + Vec3::new(0.0, 0.0, -t);
        self.quad(l0, f0, f1, l1);
        self.quad(f0, r0, r1, f1);
        self.quad(r0, b0, b1, r1);
        self.quad(b0, l0, l1, b1);
        self.tri(l1, f1, tip);
        self.tri(f1, r1, tip);
        self.tri(r1, b1, tip);
        self.tri(b1, l1, tip);
        self.quad(l0, b0, r0, f0);
    }

    /// Flat horizontal ring (annulus) in the XZ plane at height y, facing +Y.
    pub fn ring(&mut self, c: Vec3, r0: f32, r1: f32, seg: usize) {
        for s in 0..seg {
            let a0 = s as f32 / seg as f32 * std::f32::consts::TAU;
            let a1 = (s + 1) as f32 / seg as f32 * std::f32::consts::TAU;
            let d0 = Vec3::new(a0.cos(), 0.0, -a0.sin());
            let d1 = Vec3::new(a1.cos(), 0.0, -a1.sin());
            self.quad(c + d0 * r0, c + d0 * r1, c + d1 * r1, c + d1 * r0);
        }
    }

    /// Flat disc facing +Y.
    pub fn disc(&mut self, c: Vec3, r: f32, seg: usize) {
        for s in 0..seg {
            let a0 = s as f32 / seg as f32 * std::f32::consts::TAU;
            let a1 = (s + 1) as f32 / seg as f32 * std::f32::consts::TAU;
            self.tri(c, c + Vec3::new(a0.cos(), 0.0, -a0.sin()) * r, c + Vec3::new(a1.cos(), 0.0, -a1.sin()) * r);
        }
    }

    pub fn torus(&mut self, c: Vec3, big_r: f32, r: f32, seg: usize, side: usize) {
        let base = self.data.vertices.len() as u32;
        for i in 0..=seg {
            let a = i as f32 / seg as f32 * std::f32::consts::TAU;
            let d = Vec3::new(a.cos(), 0.0, -a.sin());
            for j in 0..=side {
                let b = j as f32 / side as f32 * std::f32::consts::TAU;
                let n = d * b.cos() + Vec3::Y * b.sin();
                self.emit(c + d * big_r + n * r, n);
            }
        }
        for i in 0..seg {
            for j in 0..side {
                let a = base + (i * (side + 1) + j) as u32;
                let b = a + (side + 1) as u32;
                self.idx(a, b, a + 1);
                self.idx(a + 1, b, b + 1);
            }
        }
    }

    /// Spikes radiating from a point in a cone pattern (crowns, horns, crystals).
    pub fn spike(&mut self, base: Vec3, dir: Vec3, len: f32, r: f32, seg: usize) {
        let d = dir.normalize_or_zero();
        let rot = glam::Quat::from_rotation_arc(Vec3::Y, d);
        self.with(Mat4::from_rotation_translation(rot, base), |m| m.lathe(&[(r, 0.0), (0.0, len)], seg, false));
    }

    /// Curved horn made of tapering segments bending around `bend` axis.
    pub fn horn(&mut self, base: Vec3, dir: Vec3, bend: Vec3, len: f32, r: f32, segs: usize) {
        let mut p = base;
        let mut d = dir.normalize_or_zero();
        let step = len / segs as f32;
        let q = glam::Quat::from_axis_angle(bend.normalize_or_zero(), 1.2 / segs as f32);
        for i in 0..segs {
            let ra = r * (1.0 - i as f32 / segs as f32);
            let rb = r * (1.0 - (i + 1) as f32 / segs as f32);
            let np = p + d * step;
            self.limb(p, np, ra, rb.max(0.002), 6);
            p = np;
            d = q * d;
        }
    }

    /// Multiplies vertex colours in a range by per-vertex noise for a hand-painted look.
    pub fn mottle(&mut self, from: usize, amount: f32, seed: u32) {
        for v in &mut self.data.vertices[from..] {
            let p = Vec3::from(v.pos);
            let k = 1.0 + (hash3(p, seed) - 0.5) * 2.0 * amount;
            v.color[0] *= k;
            v.color[1] *= k;
            v.color[2] *= k;
        }
    }

    pub fn vertex_count(&self) -> usize {
        self.data.vertices.len()
    }
}
