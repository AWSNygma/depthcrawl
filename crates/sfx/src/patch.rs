//! Data model for layered one-shot synth patches.
//!
//! A [`Patch`] is a static list of [`L`] layers. Each layer is one sound source
//! (oscillator, noise, crackle or inharmonic bell) with its own pitch glide,
//! filter sweep, formant bank, saturation, tremolo, amplitude envelope, start
//! delay and optional re-triggering. Randomisation ranges live in the patch, so
//! every trigger sounds a bit different.

use crate::dsp::{FMode, G};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Src {
    Sine,
    Tri,
    Saw,
    Square,
    /// Narrow impulse train at `freq` (stick-slip creaks, buzzes).
    Pulse,
    White,
    Pink,
    Brown,
    /// Sparse random impulses; `freq` is the density in impulses per second.
    Crackle,
    /// Four inharmonic partials with their own decay rates.
    Bell(Bell),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bell {
    Coin,
    Chime,
    Glass,
    Armor,
    Bone,
    Wood,
    Anvil,
    Gong,
}

/// (ratios, amplitudes, decay-rate multipliers) for each bell model.
pub fn bell_table(b: Bell) -> ([f32; 4], [f32; 4], [f32; 4]) {
    match b {
        Bell::Coin => ([1.0, 2.318, 3.51, 5.12], [1.0, 0.7, 0.5, 0.35], [1.0, 1.4, 2.0, 2.8]),
        Bell::Chime => ([1.0, 2.0, 3.01, 4.95], [1.0, 0.32, 0.16, 0.09], [1.0, 1.6, 2.4, 3.5]),
        Bell::Glass => ([1.0, 2.76, 5.40, 8.93], [1.0, 0.6, 0.45, 0.3], [1.0, 1.5, 2.2, 3.0]),
        Bell::Armor => ([1.0, 1.73, 2.91, 4.47], [1.0, 0.8, 0.6, 0.4], [1.0, 1.3, 1.9, 2.6]),
        Bell::Bone => ([1.0, 2.57, 4.1, 6.3], [1.0, 0.5, 0.3, 0.2], [1.0, 2.0, 3.0, 4.0]),
        Bell::Wood => ([1.0, 2.41, 3.93, 5.6], [1.0, 0.45, 0.25, 0.12], [1.0, 2.0, 3.0, 4.0]),
        Bell::Anvil => ([1.0, 2.63, 4.17, 6.93], [1.0, 0.8, 0.6, 0.45], [1.0, 1.2, 1.5, 2.0]),
        Bell::Gong => ([1.0, 2.0, 2.4, 3.0], [1.0, 0.7, 0.45, 0.35], [1.0, 1.3, 1.6, 2.0]),
    }
}

/// Optional parallel band-pass formant (centre Hz, Q, gain).
#[derive(Clone, Copy, Debug)]
pub struct Fmt(pub f32, pub f32, pub f32);

pub const NO_FMT: [Fmt; 3] = [Fmt(0.0, 1.0, 0.0), Fmt(0.0, 1.0, 0.0), Fmt(0.0, 1.0, 0.0)];

/// One synthesis layer. Times in seconds, frequencies in Hz.
#[derive(Clone, Copy, Debug)]
pub struct L {
    pub src: Src,
    pub gain: f32,
    pub delay: f32,
    pub delay_rand: f32,
    // amplitude envelope: attack (with curve exponent), hold, exponential decay to -60 dB
    pub att: f32,
    pub att_curve: f32,
    pub hold: f32,
    pub dec: f32,
    // pitch
    pub freq: G,
    pub pitch_rand: f32,
    pub jitter: f32,
    pub jitter_rate: f32,
    pub vib: f32,
    pub vib_rate: f32,
    pub fm_ratio: f32,
    pub fm_idx: G,
    // filter
    pub filt: FMode,
    pub cut: G,
    pub q: f32,
    /// How much filter / formant frequencies follow the voice pitch (0..1).
    pub ftrack: f32,
    pub formants: [Fmt; 3],
    pub fshift: G,
    pub drive: f32,
    // tremolo
    pub am_rate: f32,
    pub am_depth: f32,
    pub am_rand: bool,
    // stereo
    pub pan: f32,
    pub pan_rand: f32,
    // re-triggering
    pub repeat: u8,
    pub interval: f32,
    pub interval_rand: f32,
    pub rep_gain: f32,
    pub rep_pitch: f32,
}

/// Defaults every layer starts from.
pub const B: L = L {
    src: Src::Sine,
    gain: 1.0,
    delay: 0.0,
    delay_rand: 0.0,
    att: 0.002,
    att_curve: 1.0,
    hold: 0.0,
    dec: 0.3,
    freq: G::C(440.0),
    pitch_rand: 0.0,
    jitter: 0.0,
    jitter_rate: 20.0,
    vib: 0.0,
    vib_rate: 5.0,
    fm_ratio: 0.0,
    fm_idx: G::C(0.0),
    filt: FMode::None,
    cut: G::C(1000.0),
    q: 0.707,
    ftrack: 1.0,
    formants: NO_FMT,
    fshift: G::C(1.0),
    drive: 0.0,
    am_rate: 0.0,
    am_depth: 0.0,
    am_rand: false,
    pan: 0.0,
    pan_rand: 0.0,
    repeat: 0,
    interval: 0.1,
    interval_rand: 0.0,
    rep_gain: 1.0,
    rep_pitch: 0.0,
};

pub struct Patch {
    pub layers: &'static [L],
    /// Overall gain (used to balance loudness between patches).
    pub gain: f32,
    /// Reverb send level.
    pub send: f32,
    /// Random pitch variation per trigger (fraction, e.g. 0.06 = +-6 %).
    pub pitch_rand: f32,
    /// Maximum simultaneous voices of this patch (older ones are faded out).
    pub max_same: u8,
}
