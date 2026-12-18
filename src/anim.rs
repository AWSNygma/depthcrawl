//! Rigid-part skeletons and procedural animation (walk cycles, attacks, deaths).
//!
//! Conventions: models face +Z, +Y is up. For limbs hanging down, a negative
//! rotation about X swings them forward; for parts pointing up (chest, head), a
//! positive rotation about X leans them forward.

use glam::{Mat4, Quat, Vec3};

pub const MAX_JOINTS: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Humanoid,
    Spider,
    Flyer,
    Hound,
    Blob,
}

/// Humanoid joint indices.
pub mod hj {
    pub const HIPS: u8 = 0;
    pub const CHEST: u8 = 1;
    pub const HEAD: u8 = 2;
    pub const L_SHOULDER: u8 = 3;
    pub const L_ELBOW: u8 = 4;
    pub const R_SHOULDER: u8 = 5;
    pub const R_ELBOW: u8 = 6;
    pub const R_HAND: u8 = 7;
    pub const L_HAND: u8 = 8;
    pub const L_HIP: u8 = 9;
    pub const L_KNEE: u8 = 10;
    pub const R_HIP: u8 = 11;
    pub const R_KNEE: u8 = 12;
    pub const BACK: u8 = 13;
    pub const TAIL: u8 = 14;
}

pub mod sj {
    pub const BODY: u8 = 0;
    pub const ABDOMEN: u8 = 1;
    pub const HEAD: u8 = 2;
    /// Legs 0..3 are on the left (+X), 4..7 on the right.
    pub const LEG0: u8 = 3;
    pub const KNEE0: u8 = 11;
}

pub mod fj {
    pub const BODY: u8 = 0;
    pub const HEAD: u8 = 1;
    pub const L_WING: u8 = 2;
    pub const R_WING: u8 = 3;
    pub const L_TIP: u8 = 4;
    pub const R_TIP: u8 = 5;
    pub const TAIL: u8 = 6;
}

pub mod qj {
    pub const BODY: u8 = 0;
    pub const HEAD: u8 = 1;
    pub const FL: u8 = 2;
    pub const FR: u8 = 3;
    pub const BL: u8 = 4;
    pub const BR: u8 = 5;
    pub const TAIL: u8 = 6;
    pub const JAW: u8 = 7;
}

pub mod bj {
    pub const BODY: u8 = 0;
    pub const CORE: u8 = 1;
}

#[derive(Clone, Copy)]
struct J(i8, [f32; 3]);

const HUMANOID: &[J] = &[
    J(-1, [0.0, 0.95, 0.0]),
    J(0, [0.0, 0.08, 0.0]),
    J(1, [0.0, 0.52, 0.0]),
    J(1, [0.25, 0.44, 0.0]),
    J(3, [0.0, -0.30, 0.0]),
    J(1, [-0.25, 0.44, 0.0]),
    J(5, [0.0, -0.30, 0.0]),
    J(6, [0.0, -0.28, 0.0]),
    J(4, [0.0, -0.28, 0.0]),
    J(0, [0.12, -0.02, 0.0]),
    J(9, [0.0, -0.45, 0.0]),
    J(0, [-0.12, -0.02, 0.0]),
    J(11, [0.0, -0.45, 0.0]),
    J(1, [0.0, 0.42, -0.15]),
    J(0, [0.0, 0.02, -0.14]),
];

const SPIDER: &[J] = &[
    J(-1, [0.0, 0.42, 0.0]),
    J(0, [0.0, 0.06, -0.26]),
    J(0, [0.0, -0.02, 0.24]),
    J(0, [0.14, 0.0, 0.16]),
    J(0, [0.15, 0.0, 0.05]),
    J(0, [0.15, 0.0, -0.06]),
    J(0, [0.14, 0.0, -0.16]),
    J(0, [-0.14, 0.0, 0.16]),
    J(0, [-0.15, 0.0, 0.05]),
    J(0, [-0.15, 0.0, -0.06]),
    J(0, [-0.14, 0.0, -0.16]),
    J(3, [0.36, 0.22, 0.0]),
    J(4, [0.36, 0.22, 0.0]),
    J(5, [0.36, 0.22, 0.0]),
    J(6, [0.36, 0.22, 0.0]),
    J(7, [-0.36, 0.22, 0.0]),
    J(8, [-0.36, 0.22, 0.0]),
    J(9, [-0.36, 0.22, 0.0]),
    J(10, [-0.36, 0.22, 0.0]),
];

const FLYER: &[J] = &[
    J(-1, [0.0, 1.6, 0.0]),
    J(0, [0.0, 0.08, 0.22]),
    J(0, [0.12, 0.05, 0.0]),
    J(0, [-0.12, 0.05, 0.0]),
    J(2, [0.45, 0.0, 0.0]),
    J(3, [-0.45, 0.0, 0.0]),
    J(0, [0.0, -0.05, -0.22]),
];

const HOUND: &[J] = &[
    J(-1, [0.0, 0.62, 0.0]),
    J(0, [0.0, 0.14, 0.46]),
    J(0, [0.17, -0.06, 0.32]),
    J(0, [-0.17, -0.06, 0.32]),
    J(0, [0.17, -0.06, -0.32]),
    J(0, [-0.17, -0.06, -0.32]),
    J(0, [0.0, 0.1, -0.46]),
    J(1, [0.0, -0.06, 0.12]),
];

const BLOB: &[J] = &[J(-1, [0.0, 0.0, 0.0]), J(0, [0.0, 0.42, 0.0])];

fn joints(body: Body) -> &'static [J] {
    match body {
        Body::Humanoid => HUMANOID,
        Body::Spider => SPIDER,
        Body::Flyer => FLYER,
        Body::Hound => HOUND,
        Body::Blob => BLOB,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Act {
    #[default]
    None,
    Swing,
    Cast,
    Slam,
    Bite,
    Shoot,
    Roar,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Anim {
    pub time: f32,
    /// Walk cycle phase in radians.
    pub walk: f32,
    /// 0..1 how much the walk cycle shows.
    pub speed: f32,
    pub act: Act,
    /// 0..1 progress of `act`.
    pub act_t: f32,
    /// 1 → 0 recoil after being hit.
    pub hurt: f32,
    /// 0..1 death progress.
    pub dead: f32,
    /// 0 normal, 1 hunched (zombie), 2 floating (no legs), 3 heavy.
    pub style: u8,
    /// Leap tuck 0..1.
    pub tuck: f32,
}

impl Anim {
    pub fn advance(&mut self, dt: f32, moving_speed: f32, stride: f32) {
        self.time += dt;
        let target = (moving_speed / 2.0).clamp(0.0, 1.0);
        self.speed += (target - self.speed) * (1.0 - (-dt * 12.0).exp());
        if moving_speed > 0.05 {
            self.walk += moving_speed / stride * dt * std::f32::consts::TAU;
        }
        self.hurt = (self.hurt - dt * 4.0).max(0.0);
    }

    pub fn start(&mut self, act: Act) {
        self.act = act;
        self.act_t = 0.0;
    }
}

pub struct Pose {
    pub rot: [Quat; MAX_JOINTS],
    pub root_pos: Vec3,
    pub root_rot: Quat,
    pub root_scale: Vec3,
}

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn rx(a: f32) -> Quat {
    Quat::from_rotation_x(a)
}
fn ry(a: f32) -> Quat {
    Quat::from_rotation_y(a)
}
fn rz(a: f32) -> Quat {
    Quat::from_rotation_z(a)
}

/// Piecewise attack curve: windup to `a`, strike until `b`, then recover. Returns (windup, strike, recover) weights.
fn phases(t: f32, a: f32, b: f32) -> (f32, f32, f32) {
    if t < a {
        (ease(t / a), 0.0, 0.0)
    } else if t < b {
        (1.0, ease((t - a) / (b - a)), 0.0)
    } else {
        (1.0, 1.0, ease((t - b) / (1.0 - b)))
    }
}

pub fn pose(body: Body, a: &Anim) -> Pose {
    let mut p = Pose { rot: [Quat::IDENTITY; MAX_JOINTS], root_pos: Vec3::ZERO, root_rot: Quat::IDENTITY, root_scale: Vec3::ONE };
    match body {
        Body::Humanoid => humanoid(&mut p, a),
        Body::Spider => spider(&mut p, a),
        Body::Flyer => flyer(&mut p, a),
        Body::Hound => hound(&mut p, a),
        Body::Blob => blob(&mut p, a),
    }
    p
}

fn humanoid(p: &mut Pose, a: &Anim) {
    use hj::*;
    let w = a.walk;
    let s = a.speed;
    let breathe = (a.time * 1.9).sin();
    let mut sh_l = Vec3::new(w.sin() * 0.5 * s + breathe * 0.02, 0.0, 0.1);
    let mut sh_r = Vec3::new(-w.sin() * 0.5 * s - breathe * 0.02, 0.0, -0.1);
    let mut el_l = -0.25 - 0.2 * s;
    let mut el_r = -0.25 - 0.2 * s;
    let mut chest = Vec3::new(0.06 * s + breathe * 0.015, w.sin() * 0.14 * s, 0.0);
    let mut head = Vec3::new(-0.03 * s, -w.sin() * 0.1 * s, 0.0);
    let hip_l = -w.sin() * 0.6 * s;
    let hip_r = w.sin() * 0.6 * s;
    let knee_l = w.cos().max(0.0) * 1.0 * s + 0.06;
    let knee_r = (-w.cos()).max(0.0) * 1.0 * s + 0.06;
    let mut crouch = 0.0f32;
    p.root_pos.y = -(w.sin().abs()) * 0.045 * s + 0.02 * s;

    match a.style {
        1 => {
            chest.x += 0.35;
            head.x -= 0.25;
            sh_l.x = -1.35 + (a.time * 2.3).sin() * 0.12;
            sh_r.x = -1.25 + (a.time * 2.1).cos() * 0.12;
            el_l = -0.15;
            el_r = -0.2;
        }
        2 => {
            p.root_pos.y = 0.28 + (a.time * 2.2).sin() * 0.08;
            chest.x += 0.12;
            sh_l.x = -0.4 + (a.time * 1.7).sin() * 0.1;
            sh_r.x = -0.5 + (a.time * 1.9).cos() * 0.1;
        }
        3 => {
            chest.x += 0.18;
            sh_l.z += 0.25;
            sh_r.z -= 0.25;
        }
        _ => {}
    }

    let t = a.act_t;
    match a.act {
        Act::Swing => {
            let (wu, st, rc) = phases(t, 0.38, 0.58);
            let k = 1.0 - rc;
            let arm_x = (-2.5 * wu + 2.1 * st) * k + sh_r.x * (1.0 - k);
            sh_r.x = arm_x;
            sh_r.z = (-0.35 * wu + 0.95 * st) * k - 0.1;
            el_r = (-0.6 * wu + 0.45 * st) * k - 0.25 * (1.0 - k);
            chest.y += (-0.45 * wu + 0.95 * st) * k;
            chest.x += 0.18 * st * k;
            sh_l.x = (-0.5 * wu) * k + sh_l.x * (1.0 - k);
            crouch = 0.06 * st * k;
        }
        Act::Cast => {
            let (wu, st, rc) = phases(t, 0.35, 0.55);
            let k = 1.0 - rc;
            let raise = (-1.0 * wu - 0.55 * st) * k;
            sh_l.x = raise + sh_l.x * (1.0 - k);
            sh_r.x = raise + sh_r.x * (1.0 - k);
            sh_l.z = 0.1 - 0.25 * wu * k;
            sh_r.z = -0.1 + 0.25 * wu * k;
            el_l = -0.6 * wu * k + 0.4 * st * k - 0.25;
            el_r = el_l;
            chest.x += (-0.12 * wu + 0.2 * st) * k;
        }
        Act::Slam => {
            let (wu, st, rc) = phases(t, 0.5, 0.65);
            let k = 1.0 - rc;
            let arm = (-2.9 * wu + 2.3 * st) * k;
            sh_l.x = arm;
            sh_r.x = arm;
            sh_l.z = 0.15;
            sh_r.z = -0.15;
            el_l = -0.3 * wu * k;
            el_r = el_l;
            chest.x += (-0.25 * wu + 0.75 * st) * k;
            head.x -= 0.2 * wu * k;
            crouch = (0.05 * wu + 0.22 * st) * k;
        }
        Act::Shoot => {
            let (wu, st, rc) = phases(t, 0.55, 0.65);
            let k = 1.0 - rc;
            sh_l.x = -1.5 * wu.max(st) * k + sh_l.x * (1.0 - k);
            sh_l.z = 0.0;
            el_l = -0.05;
            sh_r.x = -1.45 * wu * k + sh_r.x * (1.0 - k);
            el_r = -1.9 * wu * (1.0 - st) * k - 0.2;
            chest.y -= 0.5 * wu * k;
        }
        Act::Roar => {
            let k = ease(t / 0.25) * (1.0 - ease((t - 0.8) / 0.2));
            sh_l.x = -0.6 * k;
            sh_r.x = -0.6 * k;
            sh_l.z = 1.3 * k + 0.1;
            sh_r.z = -1.3 * k - 0.1;
            el_l = -0.7 * k;
            el_r = -0.7 * k;
            chest.x -= 0.35 * k;
            head.x -= 0.45 * k;
        }
        Act::Bite => {
            let k = (t * std::f32::consts::PI).sin();
            chest.x += 0.4 * k;
            head.x += 0.3 * k;
            sh_l.x = -1.2 * k;
            sh_r.x = -1.2 * k;
        }
        Act::None => {}
    }
    chest.x -= 0.4 * a.hurt;
    head.x -= 0.25 * a.hurt;

    // Leap: tuck legs and raise arms.
    if a.tuck > 0.0 {
        let k = a.tuck;
        sh_l.x = sh_l.x * (1.0 - k) - 2.2 * k;
        sh_r.x = sh_r.x * (1.0 - k) - 2.4 * k;
    }
    let tuck_leg = a.tuck * 1.1;

    p.rot[CHEST as usize] = rx(chest.x) * ry(chest.y);
    p.rot[HEAD as usize] = rx(head.x) * ry(head.y);
    p.rot[L_SHOULDER as usize] = rz(sh_l.z) * rx(sh_l.x);
    p.rot[R_SHOULDER as usize] = rz(sh_r.z) * rx(sh_r.x);
    p.rot[L_ELBOW as usize] = rx(el_l);
    p.rot[R_ELBOW as usize] = rx(el_r);
    p.rot[L_HIP as usize] = rx(hip_l - crouch * 2.0 - tuck_leg);
    p.rot[R_HIP as usize] = rx(hip_r - crouch * 2.0 - tuck_leg * 0.7);
    p.rot[L_KNEE as usize] = rx(knee_l + crouch * 4.0 + tuck_leg * 1.8);
    p.rot[R_KNEE as usize] = rx(knee_r + crouch * 4.0 + tuck_leg * 1.6);
    p.rot[BACK as usize] = rx(0.12 + 0.35 * s + 0.05 * (a.time * 1.3).sin());
    p.rot[TAIL as usize] = ry((a.time * 2.0).sin() * 0.4) * rx(-0.3);
    p.root_pos.y -= crouch;

    if a.dead > 0.0 {
        let d = ease(a.dead);
        p.root_rot = rx(-1.45 * d);
        p.root_pos.y -= 0.78 * d;
        p.root_pos.z -= 0.35 * d;
        p.rot[L_KNEE as usize] = rx(0.6 * d + knee_l * (1.0 - d));
        p.rot[R_SHOULDER as usize] = p.rot[R_SHOULDER as usize].slerp(rz(-1.2) * rx(-0.4), d);
        p.rot[L_SHOULDER as usize] = p.rot[L_SHOULDER as usize].slerp(rz(1.1) * rx(-0.2), d);
    }
}

fn spider(p: &mut Pose, a: &Anim) {
    use sj::*;
    let s = a.speed;
    let w = a.walk * 1.4;
    for i in 0..8u8 {
        let left = i < 4;
        let k = (i % 4) as f32;
        let group = (i % 2 == 0) == left;
        let ph = w + if group { 0.0 } else { std::f32::consts::PI };
        let spread = (1.5 - k) * 0.42;
        let swing = ph.cos() * 0.32 * s;
        let lift = ph.sin().max(0.0) * 0.4 * s + (a.time * 3.0 + k).sin() * 0.03;
        let (yaw, roll) = if left { (spread + swing, lift) } else { (-spread - swing, -lift) };
        p.rot[(LEG0 + i) as usize] = ry(yaw) * rz(roll);
        p.rot[(KNEE0 + i) as usize] = Quat::IDENTITY;
        if a.dead > 0.0 {
            let d = ease(a.dead);
            let curl = if left { -1.3 } else { 1.3 };
            p.rot[(LEG0 + i) as usize] = p.rot[(LEG0 + i) as usize].slerp(ry(yaw * 0.4) * rz(curl * 0.6), d);
            p.rot[(KNEE0 + i) as usize] = rz(curl * 0.9 * d);
        }
    }
    p.root_pos.y = ((w * 2.0).sin() * 0.03) * s;
    p.rot[ABDOMEN as usize] = rx(-0.15 + (a.time * 2.0).sin() * 0.05);
    if a.act == Act::Bite || a.act == Act::Swing || a.act == Act::Shoot {
        let k = (a.act_t * std::f32::consts::PI).sin();
        p.root_pos.z += 0.25 * k;
        p.root_rot = rx(0.25 * k);
        p.rot[HEAD as usize] = rx(0.4 * k);
    }
    p.root_rot *= rx(-0.25 * a.hurt);
    if a.dead > 0.0 {
        let d = ease(a.dead);
        p.root_pos.y -= 0.3 * d;
        p.root_rot = Quat::from_rotation_z(std::f32::consts::PI * d * 0.95);
        p.root_pos.y += (d * std::f32::consts::PI).sin() * 0.4;
    }
}

fn flyer(p: &mut Pose, a: &Anim) {
    use fj::*;
    let f = (a.time * 13.0).sin();
    p.rot[L_WING as usize] = rz(f * 0.75 + 0.1);
    p.rot[R_WING as usize] = rz(-f * 0.75 - 0.1);
    p.rot[L_TIP as usize] = rz(f * 0.4);
    p.rot[R_TIP as usize] = rz(-f * 0.4);
    p.rot[TAIL as usize] = rx((a.time * 3.0).sin() * 0.3);
    p.root_pos.y = (a.time * 3.1).sin() * 0.12 - f * 0.04;
    p.root_rot = rx(0.15 * a.speed);
    if a.act != Act::None {
        let k = (a.act_t * std::f32::consts::PI).sin();
        p.root_pos.z += 0.5 * k;
        p.root_pos.y -= 0.35 * k;
        p.root_rot = rx(0.5 * k);
        p.rot[HEAD as usize] = rx(0.4 * k);
    }
    p.root_rot *= rx(-0.4 * a.hurt);
    if a.dead > 0.0 {
        let d = ease(a.dead);
        p.root_pos.y -= 1.45 * d * d;
        p.root_rot = rx(2.2 * d) * rz(1.2 * d);
        p.rot[L_WING as usize] = rz(1.1 * d);
        p.rot[R_WING as usize] = rz(-1.1 * d);
    }
}

fn hound(p: &mut Pose, a: &Anim) {
    use qj::*;
    let s = a.speed;
    let w = a.walk;
    p.rot[FL as usize] = rx(-w.sin() * 0.7 * s);
    p.rot[BR as usize] = rx(-w.sin() * 0.7 * s);
    p.rot[FR as usize] = rx(w.sin() * 0.7 * s);
    p.rot[BL as usize] = rx(w.sin() * 0.7 * s);
    p.root_pos.y = (w * 2.0).sin().abs() * 0.05 * s;
    p.root_rot = rx((w * 2.0).cos() * 0.05 * s);
    let idle = (a.time * 2.5).sin();
    p.rot[HEAD as usize] = rx(0.1 + idle * 0.04 - 0.15 * s);
    p.rot[TAIL as usize] = ry((a.time * 6.0).sin() * 0.3) * rx(-0.4);
    if a.act != Act::None {
        let k = (a.act_t * std::f32::consts::PI).sin();
        p.root_pos.z += 0.45 * k;
        p.rot[HEAD as usize] = rx(0.35 * k);
        p.rot[JAW as usize] = rx(0.7 * k);
        p.rot[FL as usize] = rx(-0.9 * k);
        p.rot[FR as usize] = rx(-0.8 * k);
    }
    p.root_rot *= rx(-0.25 * a.hurt);
    if a.dead > 0.0 {
        let d = ease(a.dead);
        p.root_rot = rz(1.5 * d);
        p.root_pos.y -= 0.32 * d;
        p.root_pos.x += 0.2 * d;
    }
}

fn blob(p: &mut Pose, a: &Anim) {
    let wob = (a.time * 4.5).sin();
    let hop = (a.walk * 1.2).sin().abs() * a.speed;
    let mut sy = 1.0 + 0.08 * wob + 0.25 * hop;
    let mut sxz = 1.0 - 0.06 * wob - 0.12 * hop;
    p.root_pos.y = hop * 0.25;
    if a.act != Act::None {
        let t = a.act_t;
        let k = (t * std::f32::consts::PI).sin();
        sy *= 1.0 - 0.35 * k;
        sxz *= 1.0 + 0.3 * k;
        p.root_pos.z += 0.3 * k;
    }
    sy *= 1.0 - 0.2 * a.hurt;
    if a.dead > 0.0 {
        let d = ease(a.dead);
        sy *= 1.0 - 0.85 * d;
        sxz *= 1.0 + 0.6 * d;
    }
    p.root_scale = Vec3::new(sxz, sy, sxz);
    p.rot[bj::CORE as usize] = ry(a.time * 1.3);
}

/// World matrices of every joint, given the model's base transform.
pub fn joint_matrices(body: Body, pose: &Pose, base: Mat4, out: &mut [Mat4; MAX_JOINTS]) -> usize {
    let js = joints(body);
    for (i, j) in js.iter().enumerate() {
        let off = Vec3::from(j.1);
        out[i] = if j.0 < 0 {
            base * Mat4::from_translation(off + pose.root_pos) * Mat4::from_quat(pose.root_rot) * Mat4::from_scale(pose.root_scale) * Mat4::from_quat(pose.rot[i])
        } else {
            out[j.0 as usize] * Mat4::from_translation(off) * Mat4::from_quat(pose.rot[i])
        };
    }
    js.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parents_precede_children() {
        for b in [Body::Humanoid, Body::Spider, Body::Flyer, Body::Hound, Body::Blob] {
            for (i, j) in joints(b).iter().enumerate() {
                assert!((j.0 as i32) < i as i32, "{b:?} joint {i}");
                assert!(joints(b).len() <= MAX_JOINTS);
            }
        }
    }

    #[test]
    fn humanoid_feet_touch_the_ground_at_rest() {
        let a = Anim::default();
        let p = pose(Body::Humanoid, &a);
        let mut m = [Mat4::IDENTITY; MAX_JOINTS];
        joint_matrices(Body::Humanoid, &p, Mat4::IDENTITY, &mut m);
        let knee = m[hj::L_KNEE as usize].transform_point3(Vec3::new(0.0, -0.45, 0.0));
        assert!(knee.y.abs() < 0.06, "{knee}");
    }

    #[test]
    fn negative_x_swings_arm_forward() {
        let mut a = Anim::default();
        a.act = Act::Cast;
        a.act_t = 0.4;
        let p = pose(Body::Humanoid, &a);
        let mut m = [Mat4::IDENTITY; MAX_JOINTS];
        joint_matrices(Body::Humanoid, &p, Mat4::IDENTITY, &mut m);
        let hand = m[hj::R_HAND as usize].transform_point3(Vec3::ZERO);
        assert!(hand.z > 0.3, "{hand}");
    }
}
