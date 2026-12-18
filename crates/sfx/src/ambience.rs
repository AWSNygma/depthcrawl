//! Generative ambience: a continuous bed (drone, wind, fire crackle) plus
//! randomly scheduled events and, for Title and Boss, a generative sequencer.
//! Each [`Slot`] runs one theme; the mixer crossfades between slots.

use crate::Ambience;
use crate::amb_patches as ap;
use crate::dsp::{BLOCK, Noise, Rng, Svf, TAU, Wander, blep, coef, semi};
use crate::patch::Patch;

// ---------------------------------------------------------------- spawn queue

/// A request from the ambience engine to start a music voice.
#[derive(Clone, Copy)]
pub struct Spawn {
    pub patch: &'static Patch,
    pub vol: f32,
    pub pan: f32,
    pub pitch: f32,
    pub len: f32,
}

pub struct Spawns {
    items: [Spawn; 32],
    pub n: usize,
}

impl Spawns {
    pub fn new() -> Self {
        Spawns { items: [Spawn { patch: &ap::DRIP, vol: 0.0, pan: 0.0, pitch: 1.0, len: 1.0 }; 32], n: 0 }
    }
    fn push(&mut self, patch: &'static Patch, vol: f32, pan: f32, pitch: f32, len: f32) {
        if self.n < self.items.len() {
            self.items[self.n] = Spawn { patch, vol, pan, pitch, len };
            self.n += 1;
        }
    }
    pub fn get(&self, i: usize) -> Spawn {
        self.items[i]
    }
}

// ---------------------------------------------------------------- theme data

/// A randomly scheduled event type.
pub struct Ev {
    pub patch: &'static Patch,
    /// Mean interval between events (s).
    pub mean: f32,
    /// Mean delay before the first event (s).
    pub first: f32,
    pub gain: (f32, f32),
    /// Semitone choices relative to `base`; empty = random pitch around `base`.
    pub notes: &'static [f32],
    /// Pitch ratio relative to the patch's reference pitch.
    pub base: f32,
    pub spread: f32,
    pub pan: f32,
    /// (probability of a burst, max extra events, gap between them in s)
    pub burst: (f32, u8, f32),
    /// Range of hold-time scaling.
    pub len: (f32, f32),
}

const fn ev(patch: &'static Patch, mean: f32) -> Ev {
    Ev { patch, mean, first: mean * 0.5, gain: (0.3, 0.6), notes: &[], base: 1.0, spread: 0.1, pan: 0.8, burst: (0.0, 0, 0.5), len: (1.0, 1.0) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Seq {
    None,
    Title,
    Boss,
}

pub struct Theme {
    /// Drone root (Hz).
    pub root: f32,
    /// Alternative drone voicings (semitones from root), slowly glided between.
    pub chords: &'static [[f32; 4]],
    pub drone_mix: [f32; 4],
    pub drone_saw: f32,
    pub drone_cut: (f32, f32),
    pub drone_q: f32,
    pub drone_level: f32,
    pub drone_detune: f32,
    pub chord_every: (f32, f32),
    pub wind_level: f32,
    pub wind_brown: f32,
    pub wind_cut: (f32, f32),
    pub wind_q: f32,
    pub gust_rate: f32,
    /// (impulses per second, band centre Hz, level)
    pub crackle: (f32, f32, f32),
    pub events: &'static [Ev],
    /// (RT60 s, damping 0..1)
    pub reverb: (f32, f32),
    pub seq: Seq,
    pub bed_send: f32,
}

const MAX_EV: usize = 8;

const fn hz(target: f32, reference: f32) -> f32 {
    target / reference
}

static TITLE: Theme = Theme {
    root: 73.42,
    chords: &[[0.0, 7.0, 12.0, 19.0]],
    drone_mix: [1.0, 0.6, 0.35, 0.08],
    drone_saw: 0.25,
    drone_cut: (250.0, 700.0),
    drone_q: 0.8,
    drone_level: 0.07,
    drone_detune: 0.0025,
    chord_every: (60.0, 90.0),
    wind_level: 0.05,
    wind_brown: 0.5,
    wind_cut: (300.0, 900.0),
    wind_q: 1.2,
    gust_rate: 0.15,
    crackle: (0.0, 1000.0, 0.0),
    events: &[
        Ev { gain: (0.1, 0.2), notes: &[0.0, 3.0, 7.0, 12.0], base: hz(587.33, 440.0), first: 20.0, ..ev(&ap::CHIME, 35.0) },
        Ev { gain: (0.15, 0.3), first: 40.0, ..ev(&ap::GONG_FAR, 70.0) },
    ],
    reverb: (2.6, 0.4),
    seq: Seq::Title,
    bed_send: 0.3,
};

static CRYPT: Theme = Theme {
    root: 65.41,
    chords: &[[0.0, 7.0, 12.0, 15.0], [-4.0, 3.0, 8.0, 12.0], [-7.0, 0.0, 5.0, 8.0], [-5.0, 2.0, 7.0, 11.0], [0.0, 7.0, 10.0, 15.0]],
    drone_mix: [1.0, 0.55, 0.3, 0.12],
    drone_saw: 0.15,
    drone_cut: (200.0, 650.0),
    drone_q: 1.0,
    drone_level: 0.1,
    drone_detune: 0.003,
    chord_every: (25.0, 60.0),
    wind_level: 0.09,
    wind_brown: 0.2,
    wind_cut: (500.0, 2000.0),
    wind_q: 3.5,
    gust_rate: 0.12,
    crackle: (0.0, 1000.0, 0.0),
    events: &[
        Ev {
            gain: (0.25, 0.5),
            notes: &[0.0, 3.0, 7.0, 10.0, 12.0, 15.0, 7.0, 0.0],
            base: hz(130.81, 220.0),
            first: 3.0,
            burst: (0.35, 2, 1.2),
            len: (0.8, 1.6),
            pan: 0.5,
            ..ev(&ap::CHOIR, 9.0)
        },
        Ev { gain: (0.15, 0.45), spread: 0.35, pan: 0.9, burst: (0.4, 3, 0.35), first: 1.0, ..ev(&ap::DRIP, 2.8) },
        Ev { gain: (0.2, 0.4), pan: 1.0, spread: 0.2, first: 8.0, ..ev(&ap::WHISPER, 24.0) },
        Ev { gain: (0.1, 0.2), notes: &[0.0, 3.0, 7.0], base: hz(523.25, 440.0), first: 12.0, ..ev(&ap::CHIME, 22.0) },
        Ev { gain: (0.15, 0.3), first: 15.0, spread: 0.15, ..ev(&ap::GHOST, 40.0) },
        Ev { gain: (0.3, 0.5), first: 20.0, ..ev(&ap::RUMBLE, 45.0) },
        Ev { gain: (0.2, 0.35), base: hz(65.41, 110.0), spread: 0.0, first: 30.0, ..ev(&ap::GONG_FAR, 60.0) },
    ],
    reverb: (3.2, 0.35),
    seq: Seq::None,
    bed_send: 0.35,
};

static CAVERNS: Theme = Theme {
    root: 55.0,
    chords: &[[0.0, 7.0, -12.0, 12.0], [-4.0, 3.0, -16.0, 8.0], [-2.0, 5.0, -14.0, 10.0], [-5.0, 2.0, -17.0, 7.0]],
    drone_mix: [1.0, 0.5, 0.6, 0.15],
    drone_saw: 0.08,
    drone_cut: (120.0, 380.0),
    drone_q: 1.4,
    drone_level: 0.13,
    drone_detune: 0.002,
    chord_every: (30.0, 70.0),
    wind_level: 0.1,
    wind_brown: 0.8,
    wind_cut: (150.0, 500.0),
    wind_q: 1.5,
    gust_rate: 0.08,
    crackle: (0.0, 1000.0, 0.0),
    events: &[
        Ev { gain: (0.12, 0.5), spread: 0.45, pan: 0.9, burst: (0.5, 4, 0.25), first: 0.5, ..ev(&ap::DRIP, 1.1) },
        Ev { gain: (0.2, 0.4), pan: 0.8, first: 5.0, ..ev(&ap::BUBBLE, 9.0) },
        Ev { gain: (0.4, 0.8), first: 6.0, ..ev(&ap::RUMBLE, 16.0) },
        Ev { gain: (0.25, 0.45), notes: &[0.0, 3.0, 7.0, -5.0, 12.0, 10.0], base: hz(110.0, 110.0), len: (0.8, 1.5), pan: 0.4, first: 3.0, ..ev(&ap::DEEP_PAD, 11.0) },
        Ev { gain: (0.2, 0.4), first: 12.0, ..ev(&ap::PEBBLES, 25.0) },
    ],
    reverb: (4.5, 0.55),
    seq: Seq::None,
    bed_send: 0.35,
};

static HELLFORGE: Theme = Theme {
    root: 43.65,
    chords: &[[0.0, 7.0, 6.0, 12.0], [1.0, 8.0, 7.0, 13.0], [0.0, 7.0, 12.0, 15.0], [-2.0, 5.0, 10.0, 13.0]],
    drone_mix: [1.0, 0.5, 0.18, 0.25],
    drone_saw: 0.6,
    drone_cut: (180.0, 600.0),
    drone_q: 2.0,
    drone_level: 0.09,
    drone_detune: 0.004,
    chord_every: (25.0, 50.0),
    wind_level: 0.1,
    wind_brown: 1.0,
    wind_cut: (200.0, 700.0),
    wind_q: 0.9,
    gust_rate: 0.5,
    crackle: (22.0, 2600.0, 0.16),
    events: &[
        Ev { gain: (0.3, 0.6), spread: 0.08, pan: 0.8, first: 2.0, ..ev(&ap::HAMMER, 7.0) },
        Ev { gain: (0.2, 0.4), spread: 0.15, first: 9.0, ..ev(&ap::CLANG, 18.0) },
        Ev { gain: (0.3, 0.6), first: 5.0, ..ev(&ap::FIRE_WHOOSH, 14.0) },
        Ev { gain: (0.3, 0.5), notes: &[0.0, 1.0, 7.0, 6.0], base: 1.0, len: (0.8, 1.5), pan: 0.3, first: 6.0, ..ev(&ap::OMEN, 16.0) },
        Ev { gain: (0.3, 0.5), first: 15.0, ..ev(&ap::RUMBLE, 30.0) },
        Ev { gain: (0.2, 0.3), base: hz(87.31, 110.0), spread: 0.0, first: 25.0, ..ev(&ap::GONG_FAR, 50.0) },
    ],
    reverb: (2.4, 0.65),
    seq: Seq::None,
    bed_send: 0.3,
};

static ABYSS: Theme = Theme {
    root: 61.74,
    chords: &[[0.0, 6.0, 12.0, 19.0], [0.0, 5.0, 11.0, 18.0], [-1.0, 6.0, 11.0, 18.0], [1.0, 7.0, 13.0, 20.0]],
    drone_mix: [1.0, 0.35, 0.3, 0.15],
    drone_saw: 0.1,
    drone_cut: (250.0, 1200.0),
    drone_q: 2.5,
    drone_level: 0.1,
    drone_detune: 0.008,
    chord_every: (20.0, 45.0),
    wind_level: 0.06,
    wind_brown: 0.0,
    wind_cut: (1500.0, 5000.0),
    wind_q: 6.0,
    gust_rate: 0.2,
    crackle: (0.0, 1000.0, 0.0),
    events: &[
        Ev {
            gain: (0.15, 0.35),
            notes: &[0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0],
            base: hz(493.88, 880.0),
            burst: (0.3, 2, 0.7),
            first: 1.0,
            ..ev(&ap::SHIMMER, 4.5)
        },
        Ev { gain: (0.15, 0.3), spread: 0.2, first: 5.0, ..ev(&ap::GHOST, 14.0) },
        Ev { gain: (0.2, 0.4), pan: 1.0, first: 4.0, ..ev(&ap::WHISPER, 12.0) },
        Ev { gain: (0.25, 0.45), first: 10.0, ..ev(&ap::SWELL, 22.0) },
        Ev { gain: (0.1, 0.22), notes: &[0.0, 1.0, 6.0, 11.0, 13.0], base: hz(987.77, 440.0), first: 6.0, ..ev(&ap::CHIME, 9.0) },
        Ev { gain: (0.3, 0.5), first: 18.0, ..ev(&ap::RUMBLE, 35.0) },
    ],
    reverb: (5.5, 0.25),
    seq: Seq::None,
    bed_send: 0.5,
};

static BOSS: Theme = Theme {
    root: 41.2,
    chords: &[[0.0, 12.0, 7.0, 13.0]],
    drone_mix: [1.0, 0.4, 0.3, 0.0],
    drone_saw: 0.7,
    drone_cut: (150.0, 450.0),
    drone_q: 1.5,
    drone_level: 0.07,
    drone_detune: 0.003,
    chord_every: (60.0, 90.0),
    wind_level: 0.04,
    wind_brown: 1.0,
    wind_cut: (200.0, 500.0),
    wind_q: 1.0,
    gust_rate: 0.2,
    crackle: (0.0, 1000.0, 0.0),
    events: &[
        Ev { gain: (0.3, 0.5), first: 12.0, ..ev(&ap::RUMBLE, 25.0) },
        Ev { gain: (0.2, 0.3), base: hz(82.41, 110.0), spread: 0.0, first: 20.0, ..ev(&ap::GONG_FAR, 40.0) },
    ],
    reverb: (1.8, 0.5),
    seq: Seq::Boss,
    bed_send: 0.25,
};

pub fn theme(a: Ambience) -> Option<&'static Theme> {
    match a {
        Ambience::None => None,
        Ambience::Title => Some(&TITLE),
        Ambience::Crypt => Some(&CRYPT),
        Ambience::Caverns => Some(&CAVERNS),
        Ambience::Hellforge => Some(&HELLFORGE),
        Ambience::Abyss => Some(&ABYSS),
        Ambience::Boss => Some(&BOSS),
    }
}

// ---------------------------------------------------------------- sequencer data

const MINOR: [i32; 7] = [0, 2, 3, 5, 7, 8, 10];

/// Title chords as semitones from D3.
const DM: [i32; 3] = [0, 3, 7];
const GM: [i32; 3] = [5, 8, 12];
const BB: [i32; 3] = [8, 12, 15];
const FM: [i32; 3] = [3, 7, 10];
const CM: [i32; 3] = [10, 14, 17];
const AMAJ: [i32; 3] = [7, 11, 14];
const AM: [i32; 3] = [7, 10, 14];

const PROGS: [[[i32; 3]; 4]; 6] = [
    [DM, BB, FM, CM],
    [DM, GM, BB, AMAJ],
    [DM, CM, BB, AMAJ],
    [BB, CM, DM, DM],
    [DM, AM, BB, GM],
    [GM, DM, AMAJ, DM],
];

const ARP_PATS: [[u8; 8]; 4] = [[0, 1, 2, 3, 2, 1, 0, 1], [0, 2, 1, 3, 0, 2, 1, 2], [3, 2, 1, 0, 1, 2, 3, 2], [0, 1, 2, 1, 3, 2, 1, 0]];

const TITLE_BPM: f32 = 56.0;
const BOSS_BPM: f32 = 138.0;

/// Boss root progressions over a 4-bar section (semitones from E).
const BOSS_ROOTS: [[i32; 4]; 5] = [[0, 0, -4, -2], [0, 1, 0, 1], [0, 0, 3, 1], [0, -2, -4, -5], [0, 0, 0, 1]];
const BASS_PATS: [u16; 5] = [
    0b1011_1011_1011_1011, // gallop
    0b1010_1010_1010_1010, // 8ths
    0b1111_1111_1111_1111, // 16ths
    0b1001_0010_1001_0101, // syncopated
    0b1000_1010_1000_1011,
];
const KICK_PATS: [u16; 4] = [0b1000_1000_1000_1000, 0b1000_0010_1000_0000, 0b1001_0010_0010_0100, 0b1000_0000_1010_0000];

#[inline]
fn bit(p: u16, step: u32) -> bool {
    (p >> (15 - (step & 15))) & 1 == 1
}

#[derive(Clone, Copy)]
struct SeqState {
    timer: f32,
    step: u32,
    // title
    prog: usize,
    chord_i: usize,
    texture: u8,
    arp: usize,
    mel_wait: i32,
    mel_deg: i32,
    phrase: i32,
    // boss
    roots: usize,
    intensity: u8,
    bass_pat: usize,
    kick_pat: usize,
    fill: bool,
}

impl SeqState {
    fn new() -> Self {
        SeqState {
            timer: 0.5,
            step: 0,
            prog: 0,
            chord_i: 3,
            texture: 2,
            arp: 0,
            mel_wait: 2,
            mel_deg: 9,
            phrase: 0,
            roots: 0,
            intensity: 0,
            bass_pat: 1,
            kick_pat: 0,
            fill: false,
        }
    }
}

// ---------------------------------------------------------------- slot

pub struct Slot {
    pub amb: Ambience,
    th: Option<&'static Theme>,
    pub gain: f32,
    pub target: f32,
    rng: Rng,
    ph: [[f32; 2]; 4],
    ratio: [f32; 4],
    ratio_target: [f32; 4],
    note_w: [Wander; 4],
    level: [f32; 4],
    cut_w: Wander,
    dlp: [Svf; 2],
    chord_timer: f32,
    chord: usize,
    wn: [Noise; 2],
    wsvf: [Svf; 2],
    wcut: [Wander; 2],
    gust: Wander,
    gust_lr: [Wander; 2],
    wamp: [f32; 2],
    csvf: [Svf; 2],
    timers: [f32; MAX_EV],
    burst: [u8; MAX_EV],
    seq: SeqState,
}

impl Slot {
    pub fn empty() -> Self {
        Slot {
            amb: Ambience::None,
            th: None,
            gain: 0.0,
            target: 0.0,
            rng: Rng::new(7),
            ph: [[0.0; 2]; 4],
            ratio: [1.0; 4],
            ratio_target: [1.0; 4],
            note_w: [Wander::default(); 4],
            level: [0.0; 4],
            cut_w: Wander::default(),
            dlp: [Svf::default(); 2],
            chord_timer: 0.0,
            chord: 0,
            wn: [Noise::default(); 2],
            wsvf: [Svf::default(); 2],
            wcut: [Wander::default(); 2],
            gust: Wander::default(),
            gust_lr: [Wander::default(); 2],
            wamp: [0.0; 2],
            csvf: [Svf::default(); 2],
            timers: [0.0; MAX_EV],
            burst: [0; MAX_EV],
            seq: SeqState::new(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.th.is_some()
    }

    pub fn theme(&self) -> Option<&'static Theme> {
        self.th
    }

    /// (Re)starts this slot with a theme, silent, fading in toward `target`.
    pub fn start(&mut self, a: Ambience, seed: u32, sr: f32) {
        *self = Slot::empty();
        self.amb = a;
        self.th = theme(a);
        self.rng = Rng::new(seed);
        let Some(th) = self.th else { return };
        let inv = 1.0 / sr;
        for n in 0..4 {
            self.ratio[n] = semi(th.chords[0][n]);
            self.ratio_target[n] = self.ratio[n];
            self.ph[n] = [self.rng.f(), self.rng.f()];
            self.note_w[n] = Wander::with(self.rng.bi());
        }
        self.cut_w = Wander::with(self.rng.bi());
        self.dlp = [Svf::new(th.drone_cut.0, th.drone_q, inv); 2];
        self.wsvf = [Svf::new(th.wind_cut.0, th.wind_q, inv); 2];
        self.csvf = [Svf::new(th.crackle.1.max(100.0), 1.0, inv); 2];
        self.chord_timer = self.rng.range(th.chord_every.0, th.chord_every.1);
        for (i, e) in th.events.iter().enumerate().take(MAX_EV) {
            self.timers[i] = e.first * self.rng.range(0.3, 1.7);
        }
        self.seq = SeqState::new();
        self.seq.prog = self.rng.below(PROGS.len());
        if self.seq.prog == 3 || self.seq.prog == 5 {
            self.seq.prog = 0; // open on the tonic
        }
    }

    pub fn stop(&mut self) {
        *self = Slot::empty();
    }

    /// Control-rate update: modulation, event scheduling, sequencer.
    pub fn control(&mut self, dt: f32, sr: f32, spawns: &mut Spawns) {
        let Some(th) = self.th else { return };
        let inv = 1.0 / sr;
        let rng = &mut self.rng;

        // chord changes
        self.chord_timer -= dt;
        if self.chord_timer <= 0.0 {
            self.chord_timer = rng.range(th.chord_every.0, th.chord_every.1);
            if th.chords.len() > 1 {
                let mut c = rng.below(th.chords.len());
                if c == self.chord {
                    c = (c + 1) % th.chords.len();
                }
                self.chord = c;
                for n in 0..4 {
                    self.ratio_target[n] = semi(th.chords[c][n]);
                }
            }
        }
        let gc = coef(5.0, dt);
        for n in 0..4 {
            self.ratio[n] += (self.ratio_target[n] - self.ratio[n]) * gc;
            let w = self.note_w[n].step(rng, 0.1, dt);
            self.level[n] = th.drone_mix[n] * th.drone_level * (0.55 + 0.45 * w);
        }
        let cw = self.cut_w.step(rng, 0.08, dt);
        let (lo, hi) = th.drone_cut;
        let cut = lo * (hi / lo).powf(0.5 + 0.5 * cw);
        for f in self.dlp.iter_mut() {
            f.set(cut, th.drone_q, inv);
        }

        // wind
        let g = self.gust.step(rng, th.gust_rate, dt);
        for c in 0..2 {
            let w = self.wcut[c].step(rng, th.gust_rate * 1.3, dt);
            let (lo, hi) = th.wind_cut;
            let f = lo * (hi / lo).powf(0.5 + 0.5 * (0.6 * g + 0.4 * w));
            self.wsvf[c].set(f, th.wind_q, inv);
            let lr = self.gust_lr[c].step(rng, th.gust_rate * 2.0, dt);
            let a = 0.3 + 0.7 * (0.5 + 0.5 * (0.7 * g + 0.3 * lr));
            self.wamp[c] = th.wind_level * a * a * th.wind_q.sqrt();
        }

        // events
        for (i, e) in th.events.iter().enumerate().take(MAX_EV) {
            self.timers[i] -= dt;
            if self.timers[i] > 0.0 {
                continue;
            }
            let pitch = if e.notes.is_empty() {
                e.base * (1.0 + e.spread * rng.bi())
            } else {
                e.base * semi(e.notes[rng.below(e.notes.len())])
            };
            let vol = rng.range(e.gain.0, e.gain.1);
            let pan = rng.bi() * e.pan;
            let len = rng.range(e.len.0, e.len.1);
            spawns.push(e.patch, vol, pan, pitch, len);
            if self.burst[i] > 0 {
                self.burst[i] -= 1;
                self.timers[i] = e.burst.2 * rng.range(0.5, 1.5);
            } else if e.burst.1 > 0 && rng.chance(e.burst.0) {
                self.burst[i] = rng.below(e.burst.1 as usize) as u8;
                self.timers[i] = e.burst.2 * rng.range(0.5, 1.5);
            } else {
                self.timers[i] = e.mean * rng.range(0.35, 1.65);
            }
        }

        match th.seq {
            Seq::None => {}
            Seq::Title => {
                self.seq.timer -= dt;
                while self.seq.timer <= 0.0 {
                    self.seq.timer += 30.0 / TITLE_BPM;
                    Self::title_step(&mut self.seq, rng, spawns);
                }
            }
            Seq::Boss => {
                self.seq.timer -= dt;
                while self.seq.timer <= 0.0 {
                    self.seq.timer += 15.0 / BOSS_BPM;
                    Self::boss_step(&mut self.seq, rng, spawns);
                }
            }
        }
    }

    /// One eighth-note step of the title theme (D minor, 56 BPM).
    fn title_step(s: &mut SeqState, rng: &mut Rng, sp: &mut Spawns) {
        const D3: f32 = 146.83;
        let step_s = 30.0 / TITLE_BPM;
        let pos = s.step % 8;
        if pos == 0 {
            s.chord_i += 1;
            if s.chord_i >= 4 {
                s.chord_i = 0;
                if s.step > 0 {
                    // new progression and texture for variety
                    if !rng.chance(0.25) {
                        s.prog = rng.below(PROGS.len());
                    }
                    let r = rng.f();
                    s.texture = if r < 0.15 {
                        0
                    } else if r < 0.4 {
                        1
                    } else if r < 0.75 {
                        2
                    } else {
                        3
                    };
                    s.arp = rng.below(ARP_PATS.len());
                }
            }
        }
        let chord = PROGS[s.prog][s.chord_i];
        let raised = chord.iter().any(|&t| t.rem_euclid(12) == 11);
        let wrap = |t: i32, lo: i32| (t - lo).rem_euclid(12) + lo;

        if pos == 0 {
            let pans = [-0.5, 0.0, 0.5];
            for (k, &t) in chord.iter().enumerate() {
                let f = D3 * semi(wrap(t, -5) as f32);
                sp.push(&ap::PAD, 0.3, pans[k], f / 220.0, 1.0);
            }
            let root = wrap(chord[0], -5) - 12;
            sp.push(&ap::HARP, 0.5, 0.0, D3 * semi(root as f32) / 440.0, 1.0);
            if rng.chance(0.12) {
                let t = chord[rng.below(3)];
                sp.push(&ap::CHIME, 0.12, rng.bi() * 0.6, D3 * semi(wrap(t, 12) as f32 + 12.0) / 440.0, 1.0);
            }
        } else if pos == 4 && rng.chance(0.4) {
            let fifth = wrap(chord[0], -5) - 12 + 7;
            sp.push(&ap::HARP, 0.35, 0.0, D3 * semi(fifth as f32) / 440.0, 1.0);
        }

        if s.texture & 1 == 1 {
            let idx = ARP_PATS[s.arp][pos as usize] as usize;
            let t = wrap(chord[idx % 3], 7) + if idx == 3 { 12 } else { 0 };
            let v = if pos.is_multiple_of(2) { 0.2 } else { 0.14 };
            sp.push(&ap::HARP, v, -0.3 + 0.6 * (idx as f32 / 3.0), D3 * semi(t as f32) / 440.0, 1.0);
        }

        if s.texture & 2 == 2 {
            s.mel_wait -= 1;
            if s.mel_wait <= 0 {
                if s.phrase > 14 + rng.below(8) as i32 {
                    // breathe between phrases
                    s.phrase = 0;
                    s.mel_wait = 4 + rng.below(5) as i32;
                } else if rng.chance(0.12) {
                    s.mel_wait = 1 + rng.below(2) as i32;
                } else {
                    const STEPS: [i32; 11] = [-2, -1, -1, -1, 0, 1, 1, 1, 2, 3, -3];
                    let mut d = s.mel_deg + STEPS[rng.below(STEPS.len())];
                    if d < 7 {
                        d = 8;
                    }
                    if d > 18 {
                        d = 16;
                    }
                    let to_semi = |d: i32| {
                        let mut st = MINOR[d.rem_euclid(7) as usize] + 12 * d.div_euclid(7);
                        if raised && st.rem_euclid(12) == 10 {
                            st += 1;
                        }
                        st
                    };
                    if (pos == 0 || pos == 4) && rng.chance(0.65) {
                        // snap to the nearest chord tone
                        let st = to_semi(d);
                        let mut best = d;
                        let mut best_dist = 99;
                        for dd in d - 2..=d + 2 {
                            let s2 = to_semi(dd).rem_euclid(12);
                            if chord.iter().any(|&c| c.rem_euclid(12) == s2) {
                                let dist = (to_semi(dd) - st).abs();
                                if dist < best_dist {
                                    best_dist = dist;
                                    best = dd;
                                }
                            }
                        }
                        d = best;
                    }
                    s.mel_deg = d;
                    const LENS: [i32; 8] = [1, 2, 2, 2, 3, 4, 4, 6];
                    let mut n = LENS[rng.below(LENS.len())];
                    if pos % 2 == 1 && n > 2 {
                        n = 1;
                    }
                    s.mel_wait = n;
                    s.phrase += n;
                    let dur = n as f32 * step_s;
                    let len = ((dur - 0.18) / 0.4).max(0.15);
                    let f = D3 * semi(to_semi(d) as f32);
                    sp.push(&ap::LEAD, rng.range(0.3, 0.4), rng.bi() * 0.15, f / 440.0, len);
                }
            }
        }
        s.step += 1;
    }

    /// One sixteenth-note step of the boss battle groove (E minor/phrygian, 138 BPM).
    fn boss_step(s: &mut SeqState, rng: &mut Rng, sp: &mut Spawns) {
        const E2: f32 = 82.41;
        let pos = s.step % 16;
        let bar = s.step / 16;
        let bar_in = bar % 4;
        if pos == 0 && bar_in == 0 {
            s.roots = rng.below(BOSS_ROOTS.len());
            if bar > 0 {
                let r = rng.f();
                s.intensity = if r < 0.25 {
                    s.intensity.saturating_sub(1)
                } else if r < 0.6 {
                    s.intensity
                } else {
                    (s.intensity + 1).min(2)
                };
            }
            s.bass_pat = rng.below(BASS_PATS.len());
            s.kick_pat = rng.below(KICK_PATS.len());
            s.fill = rng.chance(0.45);
            if s.intensity >= 1 && rng.chance(0.6) {
                sp.push(&ap::STAB, 0.4, 0.0, semi(BOSS_ROOTS[s.roots][0] as f32), 1.0);
            }
            if rng.chance(0.35) {
                let e3 = 164.81 / 220.0;
                sp.push(&ap::CHOIR, 0.28, -0.3, e3, 0.6);
                let other = if rng.chance(0.5) { 1.0 } else { 7.0 };
                sp.push(&ap::CHOIR, 0.22, 0.3, e3 * semi(other), 0.6);
            }
        }
        let root = BOSS_ROOTS[s.roots][bar_in as usize];
        let filling = s.fill && bar_in == 3 && pos >= 12 && s.intensity >= 1;

        // bass
        if bit(BASS_PATS[s.bass_pat], pos) {
            let mut n = root;
            if rng.chance(0.12) {
                n += 12;
            } else if pos % 2 == 1 && rng.chance(0.05) {
                n += 1;
            }
            let v = if pos.is_multiple_of(4) { 0.6 } else { 0.42 };
            sp.push(&ap::BASS, v, 0.0, E2 * semi(n as f32) / 82.41, 1.0);
        }
        // kick
        let kick = if s.intensity == 0 { pos == 0 || pos == 8 } else { bit(KICK_PATS[s.kick_pat], pos) };
        if kick && !filling {
            sp.push(&ap::KICK, 0.8, 0.0, 1.0, 1.0);
        }
        // taiko backbeat
        if s.intensity >= 1 && (pos == 4 || pos == 12) && !filling {
            sp.push(&ap::TAIKO, 0.6, rng.bi() * 0.1, 1.0, 1.0);
        } else if s.intensity == 2 && pos.is_multiple_of(2) && rng.chance(0.1) {
            sp.push(&ap::TAIKO, 0.25, rng.bi() * 0.4, 1.0, 1.0);
        }
        // hats & ticks
        if s.intensity >= 1 && !filling {
            if pos.is_multiple_of(2) {
                let v = if pos % 4 == 2 { 0.5 } else { 0.3 };
                sp.push(&ap::HAT, v, 0.25, 1.0, 1.0);
            } else if s.intensity == 2 && rng.chance(0.6) {
                sp.push(&ap::HAT, 0.2, 0.3, 1.0, 1.0);
            }
        }
        if s.intensity == 2 && pos % 4 == 3 && rng.chance(0.3) {
            sp.push(&ap::TICK, 0.3, -0.4, 1.0 + rng.bi() * 0.05, 1.0);
        }
        // tom fill
        if filling {
            const TOMS: [f32; 4] = [1.4, 1.2, 1.0, 0.85];
            let k = (pos - 12) as usize;
            sp.push(&ap::TOM, 0.6, -0.4 + 0.27 * k as f32, TOMS[k], 1.0);
        }
        // occasional stab mid-section, riser into the next section
        if pos == 0 && bar_in == 2 && s.intensity >= 1 && rng.chance(0.25) {
            sp.push(&ap::STAB, 0.3, 0.0, semi(root as f32), 1.0);
        }
        if pos == 0 && bar_in == 3 && rng.chance(0.25) {
            sp.push(&ap::RISER, 0.35, 0.0, 1.0, 1.0);
        }
        s.step += 1;
    }

    /// Renders the continuous bed (drone, wind, crackle) for one block, adding to `l`/`r`.
    #[allow(clippy::needless_range_loop)] // parallel per-channel/partial arrays read clearer indexed
    pub fn render_bed(&mut self, sr: f32, l: &mut [f32; BLOCK], r: &mut [f32; BLOCK]) {
        let Some(th) = self.th else { return };
        let inv = 1.0 / sr;
        let mut dph = [[0.0f32; 2]; 4];
        for n in 0..4 {
            let f = th.root * self.ratio[n] * inv;
            dph[n] = [f * (1.0 - th.drone_detune * 0.5), f * (1.0 + th.drone_detune * 0.5)];
        }
        let saw = th.drone_saw;
        let cp = th.crackle.0 * inv;
        let wb = th.wind_brown;
        for k in 0..BLOCK {
            let mut dl = 0.0;
            let mut dr = 0.0;
            for n in 0..4 {
                let lev = self.level[n];
                if lev <= 0.0 {
                    continue;
                }
                let mut out = [0.0f32; 2];
                for (c, o) in out.iter_mut().enumerate() {
                    let p = &mut self.ph[n][c];
                    *p += dph[n][c];
                    if *p >= 1.0 {
                        *p -= 1.0;
                    }
                    let sine = (TAU * *p).sin();
                    let sw = if saw > 0.0 { 2.0 * *p - 1.0 - blep(*p, dph[n][c]) } else { 0.0 };
                    *o = sine * (1.0 - saw) + sw * saw;
                }
                dl += out[0] * lev;
                dr += out[1] * lev;
            }
            let mut ol = self.dlp[0].lp(dl);
            let mut or = self.dlp[1].lp(dr);

            if th.wind_level > 0.0 {
                for c in 0..2 {
                    let w = self.rng.bi();
                    let pk = self.wn[c].pink(w);
                    let br = self.wn[c].brown(w);
                    let x = pk * (1.0 - wb) + br * wb;
                    let y = self.wsvf[c].bp(x) * self.wamp[c];
                    if c == 0 {
                        ol += y;
                    } else {
                        or += y;
                    }
                }
            }
            if cp > 0.0 && self.rng.f() < cp {
                let a = (0.3 + self.rng.f().powi(2) * 2.0) * th.crackle.2 * 4.0;
                let a = if self.rng.f() < 0.5 { a } else { -a };
                let p = self.rng.f();
                ol += self.csvf[0].bp(a * (1.0 - p));
                or += self.csvf[1].bp(a * p);
            } else if cp > 0.0 {
                ol += self.csvf[0].bp(0.0);
                or += self.csvf[1].bp(0.0);
            }
            l[k] += ol;
            r[k] += or;
        }
    }
}
