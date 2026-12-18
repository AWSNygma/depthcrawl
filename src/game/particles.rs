//! CPU particle system: sparks, embers, magic, blood, dust. Rendered as GPU billboards.

use glam::Vec3;

use super::rng::Rng;
use crate::render::Particle;

#[derive(Clone, Copy, Debug)]
pub struct P {
    pub pos: Vec3,
    pub vel: Vec3,
    pub age: f32,
    pub life: f32,
    pub size0: f32,
    pub size1: f32,
    pub color0: [f32; 4],
    pub color1: [f32; 4],
    pub gravity: f32,
    pub drag: f32,
    pub kind: f32,
    /// Bounces off the floor when > 0.
    pub bounce: f32,
}

#[derive(Default)]
pub struct Particles {
    pub list: Vec<P>,
}

pub struct Burst {
    pub n: usize,
    pub speed: (f32, f32),
    pub up: f32,
    pub spread: f32,
    pub life: (f32, f32),
    pub size: (f32, f32),
    pub color0: [f32; 4],
    pub color1: [f32; 4],
    pub gravity: f32,
    pub drag: f32,
    pub kind: f32,
    pub bounce: f32,
    pub jitter: f32,
}

impl Default for Burst {
    fn default() -> Self {
        Burst {
            n: 10,
            speed: (1.0, 3.0),
            up: 0.5,
            spread: 1.0,
            life: (0.4, 0.9),
            size: (0.12, 0.0),
            color0: [1.0, 0.6, 0.2, 1.0],
            color1: [1.0, 0.2, 0.05, 0.0],
            gravity: 0.0,
            drag: 1.5,
            kind: 0.0,
            bounce: 0.0,
            jitter: 0.0,
        }
    }
}

impl Particles {
    pub fn burst(&mut self, rng: &mut Rng, at: Vec3, dir: Vec3, b: &Burst) {
        if self.list.len() > 12000 {
            return;
        }
        for _ in 0..b.n {
            let mut d = rng.unit3() * b.spread + dir;
            d.y += b.up;
            let d = d.normalize_or_zero();
            let speed = rng.range(b.speed.0, b.speed.1);
            let life = rng.range(b.life.0, b.life.1);
            let j = rng.unit3() * b.jitter;
            self.list.push(P {
                pos: at + j,
                vel: d * speed,
                age: 0.0,
                life,
                size0: b.size.0 * rng.range(0.7, 1.3),
                size1: b.size.1,
                color0: b.color0,
                color1: b.color1,
                gravity: b.gravity,
                drag: b.drag,
                kind: b.kind,
                bounce: b.bounce,
            });
        }
    }

    pub fn one(&mut self, p: P) {
        if self.list.len() < 14000 {
            self.list.push(p);
        }
    }

    pub fn update(&mut self, dt: f32) {
        for p in &mut self.list {
            p.age += dt;
            p.vel.y -= p.gravity * dt;
            p.vel *= (-p.drag * dt).exp();
            p.pos += p.vel * dt;
            if p.bounce > 0.0 && p.pos.y < 0.02 && p.vel.y < 0.0 {
                p.pos.y = 0.02;
                p.vel.y = -p.vel.y * p.bounce;
                p.vel.x *= 0.6;
                p.vel.z *= 0.6;
            }
        }
        self.list.retain(|p| p.age < p.life);
    }

    pub fn emit(&self, out: &mut Vec<Particle>, focus: Vec3, radius: f32) {
        let r2 = radius * radius;
        for p in &self.list {
            let dx = p.pos.x - focus.x;
            let dz = p.pos.z - focus.z;
            if dx * dx + dz * dz > r2 {
                continue;
            }
            let t = (p.age / p.life).clamp(0.0, 1.0);
            let lerp = |a: f32, b: f32| a + (b - a) * t;
            let c = [lerp(p.color0[0], p.color1[0]), lerp(p.color0[1], p.color1[1]), lerp(p.color0[2], p.color1[2]), lerp(p.color0[3], p.color1[3])];
            // Fade in quickly so nothing pops.
            let fade_in = (p.age / 0.05).min(1.0);
            out.push(Particle {
                pos: p.pos.into(),
                size: lerp(p.size0, p.size1).max(0.0),
                color: [c[0], c[1], c[2], c[3] * fade_in],
                vel: p.vel.into(),
                kind: p.kind,
            });
        }
    }
}
