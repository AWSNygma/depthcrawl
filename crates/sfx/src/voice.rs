//! A voice renders one triggered [`Patch`]: up to [`MAX_LAYERS`] layers, each
//! processed at control-block rate for envelopes/filters and per sample for
//! oscillators and filters. No allocation; voices live in a fixed pool.

use crate::dsp::{BLOCK, FMode, Noise, Rng, Svf, TAU, Wander, blep, pan_gains, tanh_fast};
use crate::patch::{B, L, Patch, Src, bell_table};

pub const MAX_LAYERS: usize = 16;

static IDLE_PATCH: Patch = Patch { layers: &[B], gain: 0.0, send: 0.0, pitch_rand: 0.0, max_same: 1 };

#[derive(Clone, Copy)]
struct Layer {
    waiting: bool,
    done: bool,
    /// Time since (re)trigger; negative while waiting for the start delay.
    t: f32,
    rep_left: u8,
    next_rep: f32,
    gain: f32,
    pitch: f32,
    ftrack_mul: f32,
    gl: f32,
    gr: f32,
    base_pan: f32,
    env: f32,
    hold: f32,
    end: f32,
    phase: f32,
    mphase: f32,
    bph: [f32; 4],
    bamp: [f32; 4],
    svf: Svf,
    fsvf: [Svf; 3],
    noise: Noise,
    jit: Wander,
    amw: Wander,
    vib_ph: f32,
    am_ph: f32,
    drive_norm: f32,
    rng: Rng,
}

impl Layer {
    fn blank() -> Self {
        Layer {
            waiting: false,
            done: true,
            t: 0.0,
            rep_left: 0,
            next_rep: 0.0,
            gain: 0.0,
            pitch: 1.0,
            ftrack_mul: 1.0,
            gl: 0.0,
            gr: 0.0,
            base_pan: 0.0,
            env: 0.0,
            hold: 0.0,
            end: 0.0,
            phase: 0.0,
            mphase: 0.0,
            bph: [0.0; 4],
            bamp: [0.0; 4],
            svf: Svf::default(),
            fsvf: [Svf::default(); 3],
            noise: Noise::default(),
            jit: Wander::default(),
            amw: Wander::default(),
            vib_ph: 0.0,
            am_ph: 0.0,
            drive_norm: 1.0,
            rng: Rng::new(1),
        }
    }
}

#[inline]
fn envelope(d: &L, hold: f32, t: f32) -> f32 {
    let att = d.att.max(1e-4);
    if t < att {
        let x = (t / att).max(0.0);
        if d.att_curve == 1.0 { x } else { x.powf(d.att_curve) }
    } else if t < att + hold {
        1.0
    } else {
        let td = t - att - hold;
        if td >= d.dec { 0.0 } else { (-6.9 * td / d.dec.max(1e-4)).exp() }
    }
}

pub struct Voice {
    pub active: bool,
    pub patch: &'static Patch,
    /// Sfx index for rate limiting / max_same bookkeeping (u16::MAX = none).
    pub tag: u16,
    /// Mix group: 0 = SFX, 1.. = ambience slot index + 1.
    pub group: u8,
    /// Sample clock at trigger.
    pub born: u64,
    pub gain_target: f32,
    gain: f32,
    pub fading: bool,
    pub t: f32,
    pub len: f32,
    pitch: f32,
    pan: f32,
    layers: [Layer; MAX_LAYERS],
    n: usize,
}

pub struct StartArgs {
    pub tag: u16,
    pub group: u8,
    pub volume: f32,
    pub pan: f32,
    /// Pitch multiplier relative to the patch (before random variation).
    pub pitch: f32,
    /// Multiplies every layer's hold time (note length for music patches).
    pub len_scale: f32,
    pub seed: u32,
    pub now: u64,
}

impl Voice {
    pub fn idle() -> Self {
        Voice {
            active: false,
            patch: &IDLE_PATCH,
            tag: u16::MAX,
            group: 0,
            born: 0,
            gain_target: 0.0,
            gain: 0.0,
            fading: false,
            t: 0.0,
            len: 0.0,
            pitch: 1.0,
            pan: 0.0,
            layers: [Layer::blank(); MAX_LAYERS],
            n: 0,
        }
    }

    pub fn start(&mut self, patch: &'static Patch, a: &StartArgs, sr: f32) {
        let mut rng = Rng::new(a.seed);
        self.active = true;
        self.patch = patch;
        self.tag = a.tag;
        self.group = a.group;
        self.born = a.now;
        self.gain_target = a.volume * patch.gain;
        self.gain = self.gain_target;
        self.fading = false;
        self.t = 0.0;
        self.pitch = a.pitch * (1.0 + rng.bi() * patch.pitch_rand);
        self.pan = a.pan.clamp(-1.0, 1.0);
        self.n = patch.layers.len().min(MAX_LAYERS);
        let mut len: f32 = 0.0;
        for i in 0..self.n {
            let d = &patch.layers[i];
            let l = &mut self.layers[i];
            *l = Layer::blank();
            l.rng = Rng::new(rng.next_u32());
            l.done = false;
            l.waiting = true;
            let delay = d.delay + rng.f() * d.delay_rand;
            l.t = -delay;
            l.rep_left = d.repeat;
            l.hold = d.hold * a.len_scale.max(0.0);
            l.end = d.att.max(1e-4) + l.hold + d.dec;
            l.gain = d.gain;
            l.pitch = self.pitch * (1.0 + rng.bi() * d.pitch_rand);
            l.ftrack_mul = l.pitch.powf(d.ftrack);
            l.base_pan = d.pan;
            l.drive_norm = if d.drive > 0.0 { 1.0 / tanh_fast(d.drive) } else { 1.0 };
            l.phase = rng.f();
            l.mphase = rng.f();
            for p in l.bph.iter_mut() {
                *p = rng.f();
            }
            l.vib_ph = rng.f();
            l.am_ph = rng.f();
            Self::set_pan(l, d, self.pan);
            l.next_rep = Self::rand_interval(d, &mut l.rng);
            let mut total = delay + l.end;
            if d.repeat > 0 {
                total += d.repeat as f32 * d.interval * (1.0 + d.interval_rand);
            }
            len = len.max(total);
            if d.filt != FMode::None {
                l.svf.set(d.cut.exp(0.0) * l.ftrack_mul, d.q, 1.0 / sr);
            }
        }
        self.len = len;
    }

    fn set_pan(l: &mut Layer, d: &L, voice_pan: f32) {
        let p = voice_pan + l.base_pan + l.rng.bi() * d.pan_rand;
        let (gl, gr) = pan_gains(p);
        l.gl = gl;
        l.gr = gr;
    }

    fn rand_interval(d: &L, rng: &mut Rng) -> f32 {
        (d.interval * (1.0 + d.interval_rand * rng.bi())).max(0.004)
    }

    /// Fades the voice out over roughly `BLOCK * 8` samples (voice stealing).
    pub fn fade_out(&mut self) {
        self.fading = true;
        self.gain_target = 0.0;
    }

    /// Raises the voice level (used when identical triggers are merged).
    pub fn boost(&mut self, volume: f32) {
        if self.fading {
            return;
        }
        let v = volume * self.patch.gain;
        self.gain_target = (self.gain_target.max(v) + 0.12 * v).min(self.patch.gain * 1.8);
    }

    /// Rough loudness estimate used to choose a victim for stealing.
    pub fn priority(&self) -> f32 {
        let remaining = (1.0 - self.t / self.len.max(1e-3)).clamp(0.02, 1.0);
        self.gain_target * remaining
    }

    /// Renders one block and adds it into `out_l` / `out_r` (gain already applied).
    pub fn render(&mut self, sr: f32, out_l: &mut [f32; BLOCK], out_r: &mut [f32; BLOCK]) {
        if !self.active {
            return;
        }
        let inv_sr = 1.0 / sr;
        let dtb = BLOCK as f32 * inv_sr;
        let mut tl = [0.0f32; BLOCK];
        let mut tr = [0.0f32; BLOCK];
        let mut any = false;
        let patch = self.patch;
        for i in 0..self.n {
            let d = &patch.layers[i];
            let l = &mut self.layers[i];
            if l.done {
                continue;
            }
            any = true;
            if l.waiting {
                l.t += dtb;
                if l.t < 0.0 {
                    continue;
                }
                l.t = 0.0;
                l.waiting = false;
            }
            if l.rep_left > 0 && l.t >= l.next_rep {
                l.t = 0.0;
                l.rep_left -= 1;
                l.gain *= d.rep_gain;
                l.pitch = self.pitch * (1.0 + l.rng.bi() * d.pitch_rand) * (1.0 + l.rng.bi() * d.rep_pitch);
                l.ftrack_mul = l.pitch.powf(d.ftrack);
                l.next_rep = Self::rand_interval(d, &mut l.rng);
                if d.pan_rand > 0.0 {
                    Self::set_pan(l, d, self.pan);
                }
            }
            Self::render_layer(d, l, sr, inv_sr, dtb, &mut tl, &mut tr);
        }
        self.t += dtb;

        // Voice gain ramp (fades, boosts).
        let g0 = self.gain;
        let step = if self.fading { 0.12 } else { 0.25 };
        let g1 = g0 + (self.gain_target - g0) * step;
        self.gain = g1;
        let inc = (g1 - g0) / BLOCK as f32;
        let mut g = g0;
        for k in 0..BLOCK {
            g += inc;
            out_l[k] += tl[k] * g;
            out_r[k] += tr[k] * g;
        }
        if !any || (self.fading && self.gain < 1e-4) {
            self.active = false;
        }
    }

    #[allow(clippy::needless_range_loop)] // parallel per-channel/partial arrays read clearer indexed
    #[inline(always)]
    fn render_layer(d: &L, l: &mut Layer, sr: f32, inv_sr: f32, dtb: f32, tl: &mut [f32; BLOCK], tr: &mut [f32; BLOCK]) {
        let t0 = l.t;
        let t1 = t0 + dtb;

        // --- control rate ---
        let mut fmul = l.pitch;
        if d.jitter > 0.0 {
            l.jit.step(&mut l.rng, d.jitter_rate, dtb);
            fmul *= (d.jitter * l.jit.v).exp2();
        }
        if d.vib > 0.0 {
            l.vib_ph = (l.vib_ph + d.vib_rate * dtb).fract();
            fmul *= 1.0 + d.vib * (TAU * l.vib_ph).sin();
        }
        let freq = d.freq.exp(t0) * fmul;
        let dph = (freq * inv_sr).min(0.49);
        let fm_on = d.fm_ratio > 0.0;
        let fm_idx = if fm_on { d.fm_idx.lin(t0) / TAU } else { 0.0 };
        let fm_dph = dph * d.fm_ratio;

        if d.filt != FMode::None && !(d.cut.is_const() && t0 > 0.0) {
            l.svf.set(d.cut.exp(t0) * l.ftrack_mul, d.q, inv_sr);
        }
        let has_fmt = d.formants[0].2 != 0.0;
        if has_fmt {
            let shift = d.fshift.exp(t0) * l.ftrack_mul;
            for k in 0..3 {
                let f = d.formants[k];
                if f.2 != 0.0 {
                    l.fsvf[k].set(f.0 * shift, f.1, inv_sr);
                }
            }
        }
        let mut bratio = [0.0f32; 4];
        if let Src::Bell(b) = d.src {
            let (r, a, dm) = bell_table(b);
            bratio = r;
            let nyq = 0.45 * sr;
            let k60 = 6.9 / d.dec.max(1e-3);
            for k in 0..4 {
                l.bamp[k] = if freq * r[k] < nyq { a[k] * (-t0 * (dm[k] - 1.0) * k60).exp() } else { 0.0 };
            }
        }

        let mut am = 1.0;
        if d.am_depth > 0.0 {
            let m = if d.am_rand {
                l.amw.step(&mut l.rng, d.am_rate, dtb)
            } else {
                l.am_ph = (l.am_ph + d.am_rate * dtb).fract();
                (TAU * l.am_ph).sin()
            };
            am = 1.0 - d.am_depth * (0.5 + 0.5 * m);
        }
        let env1 = envelope(d, l.hold, t1) * l.gain * am;
        let env0 = l.env;
        let inc = (env1 - env0) / BLOCK as f32;
        let crackle_p = if d.src == Src::Crackle { freq * inv_sr } else { 0.0 };

        // --- audio rate ---
        let mut amp = env0;
        for k in 0..BLOCK {
            amp += inc;
            let mut s = match d.src {
                Src::Sine => {
                    let pm = if fm_on {
                        l.mphase += fm_dph;
                        if l.mphase >= 1.0 {
                            l.mphase -= 1.0;
                        }
                        (TAU * l.mphase).sin() * fm_idx
                    } else {
                        0.0
                    };
                    l.phase += dph;
                    if l.phase >= 1.0 {
                        l.phase -= 1.0;
                    }
                    (TAU * (l.phase + pm)).sin()
                }
                Src::Tri => {
                    l.phase += dph;
                    if l.phase >= 1.0 {
                        l.phase -= 1.0;
                    }
                    4.0 * (l.phase - 0.5).abs() - 1.0
                }
                Src::Saw => {
                    l.phase += dph;
                    if l.phase >= 1.0 {
                        l.phase -= 1.0;
                    }
                    2.0 * l.phase - 1.0 - blep(l.phase, dph)
                }
                Src::Square => {
                    l.phase += dph;
                    if l.phase >= 1.0 {
                        l.phase -= 1.0;
                    }
                    let mut p2 = l.phase + 0.5;
                    if p2 >= 1.0 {
                        p2 -= 1.0;
                    }
                    let sq = if l.phase < 0.5 { 1.0 } else { -1.0 };
                    sq + blep(l.phase, dph) - blep(p2, dph)
                }
                Src::Pulse => {
                    l.phase += dph;
                    if l.phase >= 1.0 {
                        l.phase -= 1.0;
                        3.0
                    } else {
                        0.0
                    }
                }
                Src::White => l.rng.bi(),
                Src::Pink => {
                    let w = l.rng.bi();
                    l.noise.pink(w)
                }
                Src::Brown => {
                    let w = l.rng.bi();
                    l.noise.brown(w)
                }
                Src::Crackle => {
                    if l.rng.f() < crackle_p {
                        let r = l.rng.f();
                        let a = 0.6 + 3.4 * r * r;
                        if l.rng.f() < 0.5 { a } else { -a }
                    } else {
                        0.0
                    }
                }
                Src::Bell(_) => {
                    let mut acc = 0.0;
                    for p in 0..4 {
                        l.bph[p] += dph * bratio[p];
                        if l.bph[p] >= 1.0 {
                            l.bph[p] -= l.bph[p].floor();
                        }
                        acc += l.bamp[p] * (TAU * l.bph[p]).sin();
                    }
                    acc * 0.6
                }
            };
            s = l.svf.run(d.filt, s);
            if has_fmt {
                let x = s;
                s = 0.0;
                for p in 0..3 {
                    let f = d.formants[p];
                    if f.2 != 0.0 {
                        s += l.fsvf[p].bp(x) * f.2;
                    }
                }
            }
            if d.drive > 0.0 {
                s = tanh_fast(s * d.drive) * l.drive_norm;
            }
            let o = s * amp;
            tl[k] += o * l.gl;
            tr[k] += o * l.gr;
        }
        l.env = env1;
        l.t = t1;
        if l.rep_left == 0 && t1 >= l.end {
            l.done = true;
        }
        // Keep oscillator/filter state sane if something blew up.
        if !l.env.is_finite() {
            l.done = true;
        }
    }
}
