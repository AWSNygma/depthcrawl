//! Small, allocation-free DSP building blocks shared by the SFX voices and the
//! ambience engine. Everything here runs on the audio thread.

use std::f32::consts::PI;

/// Control block size in frames. Envelopes, pitch and filter coefficients are
/// updated once per block; amplitude is interpolated per sample.
pub const BLOCK: usize = 32;

pub const TAU: f32 = 2.0 * PI;

// ---------------------------------------------------------------------------
// Random numbers
// ---------------------------------------------------------------------------

/// xorshift32. Tiny, fast and good enough for audio noise.
#[derive(Clone, Copy, Debug)]
pub struct Rng(u32);

/// Integer hash (lowbias32) used to derive well-mixed seeds.
pub fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

impl Rng {
    pub fn new(seed: u32) -> Self {
        let s = hash32(seed ^ 0x9E37_79B9);
        Rng(if s == 0 { 0x1234_5678 } else { s })
    }
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// Uniform in [0, 1).
    #[inline]
    pub fn f(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
    /// Uniform in [-1, 1).
    #[inline]
    pub fn bi(&mut self) -> f32 {
        self.f() * 2.0 - 1.0
    }
    #[inline]
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    #[inline]
    pub fn chance(&mut self, p: f32) -> bool {
        self.f() < p
    }
    /// Uniform integer in 0..n (n > 0).
    #[inline]
    pub fn below(&mut self, n: usize) -> usize {
        ((self.f() * n as f32) as usize).min(n.saturating_sub(1))
    }
}

// ---------------------------------------------------------------------------
// Math helpers
// ---------------------------------------------------------------------------

/// Rational tanh approximation, exact at 0, saturates to +-1.
#[inline]
pub fn tanh_fast(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    let x2 = x * x;
    x * (27.0 + x2) / (27.0 + 9.0 * x2)
}

/// Equal-power pan law. `pan` in -1..1. Returns (left, right).
#[inline]
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * (PI / 4.0);
    (a.cos(), a.sin())
}

/// Semitones to frequency ratio.
#[inline]
pub fn semi(s: f32) -> f32 {
    (s / 12.0).exp2()
}

/// PolyBLEP residual for band-limited saw/square.
#[inline]
pub fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

// ---------------------------------------------------------------------------
// Glides: parameter trajectories over time
// ---------------------------------------------------------------------------

/// A parameter trajectory from `a` to `b`.
#[derive(Clone, Copy, Debug)]
pub enum G {
    /// Constant.
    C(f32),
    /// Exponential approach to `b` with time constant `t`.
    Asym(f32, f32, f32),
    /// Reaches `b` after exactly `t` seconds, then stays.
    Ramp(f32, f32, f32),
    /// Goes a -> b at `t`, back to a at `2t` (half-sine bump).
    Arc(f32, f32, f32),
}

impl G {
    #[inline]
    fn progress(&self, t: f32) -> (f32, f32, f32) {
        match *self {
            G::C(v) => (v, v, 0.0),
            G::Asym(a, b, tc) => (a, b, 1.0 - (-t / tc.max(1e-4)).exp()),
            G::Ramp(a, b, tc) => (a, b, (t / tc.max(1e-4)).min(1.0)),
            G::Arc(a, b, tc) => {
                let x = (t / (2.0 * tc.max(1e-4))).min(1.0);
                (a, b, (PI * x).sin())
            }
        }
    }
    /// Geometric interpolation (for frequencies / multipliers, both > 0).
    #[inline]
    pub fn exp(&self, t: f32) -> f32 {
        let (a, b, p) = self.progress(t);
        if p <= 0.0 {
            a
        } else {
            a * (b / a).powf(p)
        }
    }
    /// Linear interpolation.
    #[inline]
    pub fn lin(&self, t: f32) -> f32 {
        let (a, b, p) = self.progress(t);
        a + (b - a) * p
    }
    pub fn is_const(&self) -> bool {
        matches!(self, G::C(_))
    }
}

// ---------------------------------------------------------------------------
// Filters
// ---------------------------------------------------------------------------

/// Topology-preserving state-variable filter (Simper / Cytomic).
#[derive(Clone, Copy, Debug, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FMode {
    None,
    Lp,
    /// Band-pass normalised to unity gain at the centre frequency.
    Bp,
    Hp,
}

impl Svf {
    pub fn new(fc: f32, q: f32, inv_sr: f32) -> Self {
        let mut s = Svf::default();
        s.set(fc, q, inv_sr);
        s
    }
    #[inline]
    pub fn set(&mut self, fc: f32, q: f32, inv_sr: f32) {
        let fc = fc.clamp(15.0, 0.45 / inv_sr);
        let g = (PI * fc * inv_sr).tan();
        let k = 1.0 / q.max(0.3);
        self.k = k;
        self.a1 = 1.0 / (1.0 + g * (g + k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }
    #[inline]
    fn tick(&mut self, v0: f32) -> (f32, f32) {
        let v3 = v0 - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v1, v2)
    }
    #[inline]
    pub fn lp(&mut self, x: f32) -> f32 {
        self.tick(x).1
    }
    #[inline]
    pub fn bp(&mut self, x: f32) -> f32 {
        let k = self.k;
        self.tick(x).0 * k
    }
    #[inline]
    pub fn hp(&mut self, x: f32) -> f32 {
        let k = self.k;
        let (v1, v2) = self.tick(x);
        x - k * v1 - v2
    }
    #[inline]
    pub fn run(&mut self, mode: FMode, x: f32) -> f32 {
        match mode {
            FMode::None => x,
            FMode::Lp => self.lp(x),
            FMode::Bp => self.bp(x),
            FMode::Hp => self.hp(x),
        }
    }
}

/// One-pole coefficient for a given time constant.
#[inline]
pub fn coef(time_s: f32, dt: f32) -> f32 {
    1.0 - (-dt / time_s.max(1e-5)).exp()
}

// ---------------------------------------------------------------------------
// Noise
// ---------------------------------------------------------------------------

/// White, pink (Kellet economy) and brown noise from one generator.
#[derive(Clone, Copy, Debug, Default)]
pub struct Noise {
    b0: f32,
    b1: f32,
    b2: f32,
    brown: f32,
}

impl Noise {
    #[inline]
    pub fn pink(&mut self, w: f32) -> f32 {
        self.b0 = 0.99765 * self.b0 + w * 0.099_046;
        self.b1 = 0.963 * self.b1 + w * 0.296_516_4;
        self.b2 = 0.57 * self.b2 + w * 1.052_691_3;
        (self.b0 + self.b1 + self.b2 + w * 0.1848) * 0.3
    }
    #[inline]
    pub fn brown(&mut self, w: f32) -> f32 {
        self.brown = (self.brown + 0.02 * w) / 1.02;
        self.brown * 3.5
    }
}

// ---------------------------------------------------------------------------
// Smoothed random modulation
// ---------------------------------------------------------------------------

/// A smoothed random walk in -1..1 that picks a new target on average `rate`
/// times per second. Used for organic, never-repeating modulation.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wander {
    pub v: f32,
    target: f32,
}

impl Wander {
    pub fn with(v: f32) -> Self {
        Wander { v, target: v }
    }
    #[inline]
    pub fn step(&mut self, rng: &mut Rng, rate: f32, dt: f32) -> f32 {
        if rng.f() < rate * dt {
            self.target = rng.bi();
        }
        self.v += (self.target - self.v) * coef(1.0 / (rate * 2.5).max(1e-3), dt);
        self.v
    }
}

// ---------------------------------------------------------------------------
// Reverb: 8-line feedback delay network with input diffusion and damping
// ---------------------------------------------------------------------------

const FDN_LEN_48K: [usize; 8] = [1423, 1559, 1693, 1811, 1949, 2053, 2203, 2357];
const AP_LEN_48K: [usize; 4] = [241, 163, 347, 113];

struct DelayLine {
    buf: Vec<f32>,
    idx: usize,
}

impl DelayLine {
    fn new(len: usize) -> Self {
        DelayLine { buf: vec![0.0; len.max(1)], idx: 0 }
    }
    #[inline]
    fn read(&self) -> f32 {
        self.buf[self.idx]
    }
    #[inline]
    fn write_advance(&mut self, x: f32) {
        self.buf[self.idx] = x;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
    }
}

pub struct Reverb {
    lines: Vec<DelayLine>,
    lens: [f32; 8],
    lp: [f32; 8],
    g: [f32; 8],
    ap: Vec<DelayLine>,
    pre_l: DelayLine,
    pre_r: DelayLine,
    sr: f32,
    rt60: f32,
    damp: f32,
    target_rt60: f32,
    target_damp: f32,
    hp_l: Svf,
    hp_r: Svf,
}

impl Reverb {
    pub fn new(sr: f32) -> Self {
        let scale = sr / 48_000.0;
        let lines: Vec<DelayLine> =
            FDN_LEN_48K.iter().map(|&l| DelayLine::new((l as f32 * scale) as usize)).collect();
        let mut lens = [0.0; 8];
        for (i, l) in lines.iter().enumerate() {
            lens[i] = l.buf.len() as f32;
        }
        let ap = AP_LEN_48K.iter().map(|&l| DelayLine::new((l as f32 * scale) as usize)).collect();
        let pre = (0.018 * sr) as usize;
        let mut r = Reverb {
            lines,
            lens,
            lp: [0.0; 8],
            g: [0.0; 8],
            ap,
            pre_l: DelayLine::new(pre),
            pre_r: DelayLine::new(pre + (0.004 * sr) as usize),
            sr,
            rt60: 2.2,
            damp: 0.45,
            target_rt60: 2.2,
            target_damp: 0.45,
            hp_l: Svf::new(120.0, 0.7, 1.0 / sr),
            hp_r: Svf::new(120.0, 0.7, 1.0 / sr),
        };
        r.update_gains();
        r
    }

    /// Sets the decay time (s) and damping (0 bright .. 0.9 very dark); glides there.
    pub fn set_target(&mut self, rt60: f32, damp: f32) {
        self.target_rt60 = rt60.clamp(0.3, 8.0);
        self.target_damp = damp.clamp(0.0, 0.92);
    }

    pub fn snap(&mut self) {
        self.rt60 = self.target_rt60;
        self.damp = self.target_damp;
        self.update_gains();
    }

    fn update_gains(&mut self) {
        for i in 0..8 {
            self.g[i] = 10f32.powf(-3.0 * self.lens[i] / (self.rt60 * self.sr));
        }
    }

    /// Call once per control block.
    pub fn control(&mut self, dt: f32) {
        let c = coef(1.5, dt);
        let d_rt = (self.target_rt60 - self.rt60) * c;
        if d_rt.abs() > 1e-5 {
            self.rt60 += d_rt;
            self.update_gains();
        }
        self.damp += (self.target_damp - self.damp) * c;
    }

    #[inline]
    fn allpass(line: &mut DelayLine, x: f32) -> f32 {
        let b = line.read();
        let y = b - 0.6 * x;
        line.write_advance(x + 0.6 * b);
        y
    }

    #[allow(clippy::needless_range_loop)] // parallel per-channel/partial arrays read clearer indexed
    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        // Pre-delay, high-pass (keeps the tail from getting muddy), diffusion.
        let l = if l.is_finite() { l } else { 0.0 };
        let r = if r.is_finite() { r } else { 0.0 };
        let pl = self.pre_l.read();
        self.pre_l.write_advance(l);
        let pr = self.pre_r.read();
        self.pre_r.write_advance(r);
        let mut il = self.hp_l.hp(pl);
        let mut ir = self.hp_r.hp(pr);
        il = Self::allpass(&mut self.ap[0], il);
        il = Self::allpass(&mut self.ap[1], il);
        ir = Self::allpass(&mut self.ap[2], ir);
        ir = Self::allpass(&mut self.ap[3], ir);

        let mut o = [0.0f32; 8];
        let mut sum = 0.0;
        for (i, oi) in o.iter_mut().enumerate() {
            let x = self.lines[i].read();
            *oi = x;
            sum += x;
        }
        // Householder feedback matrix: y = x - 2/N * sum(x)
        let h = sum * (2.0 / 8.0);
        let damp = self.damp;
        let mut out_l = 0.0;
        let mut out_r = 0.0;
        for i in 0..8 {
            let fb = (o[i] - h) * self.g[i];
            self.lp[i] += (fb - self.lp[i]) * (1.0 - damp);
            let inj = if i & 1 == 0 { il } else { ir };
            let sign = if i & 2 == 0 { 1.0 } else { -1.0 };
            self.lines[i].write_advance(self.lp[i] + inj * sign + 1e-20);
            if i & 1 == 0 {
                out_l += o[i] * sign;
            } else {
                out_r += o[i] * sign;
            }
        }
        (out_l * 0.35, out_r * 0.35)
    }
}

// ---------------------------------------------------------------------------
// Master bus: DC blocker, peak limiter, soft clipper
// ---------------------------------------------------------------------------

pub struct Master {
    dc_xl: f32,
    dc_yl: f32,
    dc_xr: f32,
    dc_yr: f32,
    env: f32,
    gain: f32,
    rel_env: f32,
    att_gain: f32,
    rel_gain: f32,
}

const LIMIT_THRESHOLD: f32 = 0.84;
const CLIP_KNEE: f32 = 0.86;

impl Master {
    pub fn new(sr: f32) -> Self {
        let dt = 1.0 / sr;
        Master {
            dc_xl: 0.0,
            dc_yl: 0.0,
            dc_xr: 0.0,
            dc_yr: 0.0,
            env: 0.0,
            gain: 1.0,
            rel_env: 1.0 - coef(0.12, dt),
            att_gain: coef(0.0008, dt),
            rel_gain: coef(0.15, dt),
        }
    }

    /// Soft clipper: linear below the knee, smoothly saturates to exactly +-1.
    #[inline]
    pub fn soft_clip(x: f32) -> f32 {
        let a = x.abs();
        if a <= CLIP_KNEE {
            x
        } else {
            let k = CLIP_KNEE;
            let y = k + (1.0 - k) * ((a - k) / (1.0 - k)).tanh();
            y.min(1.0).copysign(x)
        }
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        // Never let a non-finite sample poison the filter states.
        let l = if l.is_finite() { l } else { 0.0 };
        let r = if r.is_finite() { r } else { 0.0 };
        // DC blocker
        let yl = l - self.dc_xl + 0.9995 * self.dc_yl;
        self.dc_xl = l;
        self.dc_yl = yl;
        let yr = r - self.dc_xr + 0.9995 * self.dc_yr;
        self.dc_xr = r;
        self.dc_yr = yr;
        // Peak limiter: instant envelope attack, smooth gain.
        let peak = yl.abs().max(yr.abs());
        self.env = if peak > self.env { peak } else { self.env * self.rel_env + peak * (1.0 - self.rel_env) };
        let target = if self.env > LIMIT_THRESHOLD { LIMIT_THRESHOLD / self.env } else { 1.0 };
        let c = if target < self.gain { self.att_gain } else { self.rel_gain };
        self.gain += (target - self.gain) * c;
        (Self::soft_clip(yl * self.gain), Self::soft_clip(yr * self.gain))
    }
}
