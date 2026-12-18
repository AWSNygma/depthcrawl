//! Patches used by the ambience engine: distant events and music instruments.
//! Musical patches are tuned to a reference pitch (noted per patch) and played
//! at a pitch ratio by the scheduler.

use crate::dsp::FMode as F;
use crate::dsp::G::{Arc, Asym, C, Ramp};
use crate::patch::{B, Bell, Fmt, L, Patch, Src};

const fn p(layers: &'static [L], gain: f32, send: f32, pitch_rand: f32) -> Patch {
    Patch { layers, gain, send, pitch_rand, max_same: 64 }
}

// ---------------------------------------------------------------- environment

/// Water drip "plink" (resonant bubble chirp) plus a faint ripple.
pub static DRIP: Patch = p(
    &[
        L { src: Src::Sine, freq: Ramp(1100.0, 2600.0, 0.025), att: 0.0005, dec: 0.07, gain: 0.5, ..B },
        L { src: Src::Sine, freq: Ramp(1500.0, 3200.0, 0.02), delay: 0.05, delay_rand: 0.04, att: 0.0005, dec: 0.05, gain: 0.18, ..B },
        L { src: Src::White, filt: F::Hp, cut: C(5000.0), att: 0.0003, dec: 0.004, gain: 0.15, ..B },
    ],
    1.0,
    0.85,
    0.3,
);

/// A few bubbles rising in a pool.
pub static BUBBLE: Patch = p(
    &[L {
        src: Src::Sine,
        freq: Ramp(280.0, 800.0, 0.04),
        att: 0.002,
        dec: 0.06,
        gain: 0.4,
        repeat: 4,
        interval: 0.2,
        interval_rand: 0.8,
        rep_pitch: 0.4,
        rep_gain: 0.9,
        pan_rand: 0.3,
        ..B
    }],
    1.0,
    0.8,
    0.2,
);

/// Distant bell, reference A4 (440 Hz). Slightly detuned pair for a slow beat.
pub static CHIME: Patch = p(
    &[
        L { src: Src::Bell(Bell::Chime), freq: C(440.0), att: 0.003, dec: 4.0, gain: 0.5, ..B },
        L { src: Src::Bell(Bell::Chime), freq: C(441.6), att: 0.003, dec: 3.5, gain: 0.25, pan: 0.3, ..B },
    ],
    1.0,
    0.95,
    0.0,
);

/// Very distant tolling bell, reference 110 Hz hum.
pub static GONG_FAR: Patch = p(
    &[L { src: Src::Bell(Bell::Gong), freq: C(110.0), filt: F::Lp, cut: C(1400.0), ftrack: 0.0, att: 0.004, dec: 5.0, gain: 0.6, ..B }],
    1.0,
    1.0,
    0.0,
);

/// Breathy, two-syllable whisper.
pub static WHISPER: Patch = p(
    &[
        L {
            src: Src::White,
            formants: [Fmt(5200.0, 3.0, 0.6), Fmt(700.0, 6.0, 0.8), Fmt(1500.0, 7.0, 0.6)],
            fshift: Ramp(1.0, 1.3, 1.5),
            am_rate: 9.0,
            am_depth: 0.85,
            am_rand: true,
            att: 0.4,
            hold: 0.7,
            dec: 0.9,
            gain: 1.0,
            ..B
        },
        L {
            src: Src::White,
            formants: [Fmt(4300.0, 3.0, 0.5), Fmt(500.0, 6.0, 0.8), Fmt(1900.0, 7.0, 0.6)],
            fshift: Ramp(1.2, 0.9, 1.0),
            am_rate: 11.0,
            am_depth: 0.85,
            am_rand: true,
            delay: 0.9,
            att: 0.3,
            hold: 0.4,
            dec: 0.8,
            gain: 0.8,
            ..B
        },
    ],
    1.0,
    0.75,
    0.2,
);

/// Ghostly wail sliding down, reference 440 Hz.
pub static GHOST: Patch = p(
    &[
        L {
            src: Src::Tri,
            freq: Ramp(440.0, 360.0, 3.5),
            vib: 0.012,
            vib_rate: 5.5,
            jitter: 0.01,
            jitter_rate: 4.0,
            filt: F::Lp,
            cut: C(1200.0),
            att: 1.2,
            att_curve: 1.5,
            hold: 0.8,
            dec: 2.0,
            gain: 0.4,
            ..B
        },
        L { src: Src::Pink, filt: F::Bp, cut: C(1500.0), q: 2.0, am_rate: 4.0, am_depth: 0.6, am_rand: true, att: 1.0, hold: 0.8, dec: 1.5, gain: 0.15, ..B },
    ],
    1.0,
    1.0,
    0.15,
);

/// Earth rumble with falling grit.
pub static RUMBLE: Patch = p(
    &[
        L { src: Src::Brown, filt: F::Lp, cut: Ramp(80.0, 160.0, 2.0), am_rate: 3.0, am_depth: 0.5, am_rand: true, att: 1.8, att_curve: 1.5, hold: 1.0, dec: 3.0, gain: 1.0, ..B },
        L { src: Src::Sine, freq: C(32.0), att: 2.0, hold: 1.0, dec: 3.0, gain: 0.4, ..B },
        L { src: Src::Crackle, freq: C(15.0), filt: F::Bp, cut: C(800.0), att: 1.5, hold: 1.0, dec: 2.0, gain: 0.3, ..B },
    ],
    1.0,
    0.5,
    0.1,
);

/// Small stones clattering down a rock face.
pub static PEBBLES: Patch = p(
    &[L {
        src: Src::Bell(Bell::Wood),
        freq: C(700.0),
        filt: F::Lp,
        cut: C(2000.0),
        att: 0.0005,
        dec: 0.08,
        gain: 0.5,
        repeat: 6,
        interval: 0.09,
        interval_rand: 0.8,
        rep_pitch: 0.4,
        rep_gain: 0.8,
        pan_rand: 0.3,
        ..B
    }],
    1.0,
    0.8,
    0.2,
);

/// Distant smith hammering (4 blows).
pub static HAMMER: Patch = p(
    &[
        L { src: Src::Bell(Bell::Anvil), freq: C(700.0), filt: F::Lp, cut: C(1800.0), ftrack: 0.0, att: 0.0005, dec: 0.6, gain: 0.6, repeat: 3, interval: 0.62, rep_gain: 0.95, ..B },
        L { src: Src::Brown, filt: F::Lp, cut: C(400.0), att: 0.0005, dec: 0.08, gain: 0.6, repeat: 3, interval: 0.62, rep_gain: 0.95, ..B },
    ],
    1.0,
    0.9,
    0.08,
);

/// Big anvil ring.
pub static CLANG: Patch = p(
    &[L { src: Src::Bell(Bell::Anvil), freq: C(330.0), filt: F::Lp, cut: C(2500.0), att: 0.0005, dec: 2.5, gain: 0.5, ..B }],
    1.0,
    0.9,
    0.15,
);

/// A gout of flame from a forge.
pub static FIRE_WHOOSH: Patch = p(
    &[
        L { src: Src::Brown, filt: F::Lp, cut: Arc(200.0, 1200.0, 1.0), att: 0.8, att_curve: 1.5, hold: 0.3, dec: 1.2, drive: 1.5, gain: 1.0, ..B },
        L { src: Src::Crackle, freq: C(60.0), filt: F::Bp, cut: C(2500.0), att: 0.8, hold: 0.3, dec: 1.2, gain: 0.4, ..B },
    ],
    1.0,
    0.6,
    0.1,
);

/// Ominous low brass swell, reference F2 (87.31 Hz).
pub static OMEN: Patch = p(
    &[
        L { src: Src::Saw, freq: C(87.31), filt: F::Lp, cut: Arc(200.0, 900.0, 2.5), q: 1.5, ftrack: 0.3, att: 2.0, hold: 2.0, dec: 3.0, drive: 1.5, gain: 0.5, pan: -0.3, ..B },
        L { src: Src::Saw, freq: C(87.6), filt: F::Lp, cut: Arc(200.0, 900.0, 2.5), q: 1.5, ftrack: 0.3, att: 2.0, hold: 2.0, dec: 3.0, drive: 1.5, gain: 0.5, pan: 0.3, ..B },
    ],
    1.0,
    0.6,
    0.0,
);

/// Eerie glassy FM tone pair, reference A5 (880 Hz).
pub static SHIMMER: Patch = p(
    &[
        L { src: Src::Sine, freq: C(880.0), fm_ratio: 2.76, fm_idx: Arc(0.2, 1.4, 2.0), vib: 0.006, vib_rate: 6.3, att: 1.5, att_curve: 1.5, hold: 1.0, dec: 3.0, gain: 0.35, pan: -0.5, ..B },
        L { src: Src::Sine, freq: C(885.3), fm_ratio: 2.76, fm_idx: Arc(0.2, 1.2, 2.2), vib: 0.006, vib_rate: 5.1, att: 1.7, att_curve: 1.5, hold: 1.0, dec: 3.0, gain: 0.35, pan: 0.5, ..B },
    ],
    1.0,
    1.0,
    0.0,
);

/// Reverse-sounding swell.
pub static SWELL: Patch = p(
    &[
        L { src: Src::Pink, filt: F::Bp, cut: Ramp(300.0, 3000.0, 2.5), q: 3.0, att: 2.4, att_curve: 3.0, dec: 0.15, gain: 0.8, ..B },
        L { src: Src::Sine, freq: Ramp(110.0, 220.0, 2.5), att: 2.4, att_curve: 3.0, dec: 0.2, gain: 0.2, ..B },
    ],
    1.0,
    0.9,
    0.1,
);

/// Wordless choir "aah", reference A3 (220 Hz). Formants fixed (do not track pitch).
pub static CHOIR: Patch = p(
    &[
        L {
            src: Src::Saw,
            freq: C(220.0),
            vib: 0.004,
            vib_rate: 4.8,
            jitter: 0.004,
            jitter_rate: 3.0,
            formants: [Fmt(700.0, 6.0, 1.0), Fmt(1100.0, 7.0, 0.5), Fmt(2600.0, 9.0, 0.25)],
            ftrack: 0.0,
            att: 2.5,
            att_curve: 1.5,
            hold: 3.0,
            dec: 4.0,
            gain: 0.5,
            pan: -0.4,
            ..B
        },
        L {
            src: Src::Saw,
            freq: C(220.7),
            vib: 0.004,
            vib_rate: 5.3,
            jitter: 0.004,
            jitter_rate: 3.0,
            formants: [Fmt(650.0, 6.0, 1.0), Fmt(1050.0, 7.0, 0.5), Fmt(2500.0, 9.0, 0.25)],
            ftrack: 0.0,
            att: 2.7,
            att_curve: 1.5,
            hold: 3.0,
            dec: 4.0,
            gain: 0.5,
            pan: 0.4,
            ..B
        },
        L { src: Src::Tri, freq: C(219.6), filt: F::Lp, cut: C(700.0), ftrack: 0.0, att: 2.5, hold: 3.0, dec: 4.0, gain: 0.25, ..B },
    ],
    1.0,
    0.85,
    0.0,
);

/// Deep soft pad, reference A2 (110 Hz).
pub static DEEP_PAD: Patch = p(
    &[
        L { src: Src::Tri, freq: C(110.0), vib: 0.002, vib_rate: 3.0, att: 3.0, hold: 3.0, dec: 5.0, gain: 0.5, pan: -0.3, ..B },
        L { src: Src::Saw, freq: C(110.4), filt: F::Lp, cut: C(400.0), q: 1.2, ftrack: 0.3, att: 3.0, hold: 3.0, dec: 5.0, gain: 0.3, pan: 0.3, ..B },
    ],
    1.0,
    0.7,
    0.0,
);

// ---------------------------------------------------------------- boss percussion & instruments

pub static KICK: Patch = p(
    &[
        L { src: Src::Sine, freq: Asym(140.0, 46.0, 0.03), att: 0.0008, dec: 0.38, drive: 2.2, gain: 1.0, ..B },
        L { src: Src::White, filt: F::Hp, cut: C(3000.0), att: 0.0003, dec: 0.006, gain: 0.3, ..B },
    ],
    1.0,
    0.15,
    0.0,
);

pub static TAIKO: Patch = p(
    &[
        L { src: Src::Sine, freq: Asym(120.0, 78.0, 0.06), att: 0.001, dec: 0.5, drive: 1.5, gain: 0.9, ..B },
        L { src: Src::Pink, filt: F::Bp, cut: C(250.0), q: 1.3, att: 0.001, dec: 0.25, gain: 0.8, ..B },
        L { src: Src::White, filt: F::Bp, cut: C(1800.0), q: 1.0, att: 0.0005, dec: 0.05, gain: 0.3, ..B },
    ],
    1.0,
    0.4,
    0.03,
);

/// Tom, reference pitch 180 Hz falling to 120 Hz.
pub static TOM: Patch = p(
    &[
        L { src: Src::Sine, freq: Asym(180.0, 120.0, 0.05), att: 0.001, dec: 0.3, drive: 1.3, gain: 0.9, ..B },
        L { src: Src::Pink, filt: F::Bp, cut: C(400.0), q: 1.5, att: 0.001, dec: 0.12, gain: 0.6, ..B },
    ],
    1.0,
    0.3,
    0.02,
);

pub static HAT: Patch = p(
    &[
        L { src: Src::White, filt: F::Hp, cut: C(7500.0), q: 0.8, att: 0.0005, dec: 0.04, gain: 0.5, ..B },
        L { src: Src::Bell(Bell::Anvil), freq: C(6200.0), att: 0.0005, dec: 0.03, gain: 0.1, ..B },
    ],
    1.0,
    0.15,
    0.03,
);

pub static TICK: Patch = p(
    &[L { src: Src::Bell(Bell::Anvil), freq: C(1500.0), filt: F::Lp, cut: C(5000.0), att: 0.0005, dec: 0.12, gain: 0.5, ..B }],
    1.0,
    0.3,
    0.03,
);

/// Driving bass, reference E2 (82.41 Hz).
pub static BASS: Patch = p(
    &[
        L { src: Src::Saw, freq: C(82.41), filt: F::Lp, cut: Asym(900.0, 180.0, 0.08), q: 2.0, att: 0.003, hold: 0.06, dec: 0.22, drive: 2.2, gain: 0.7, ..B },
        L { src: Src::Sine, freq: C(41.2), att: 0.003, hold: 0.06, dec: 0.25, gain: 0.5, ..B },
    ],
    1.0,
    0.05,
    0.0,
);

const fn stab_note(f: f32, pan: f32) -> L {
    L { src: Src::Saw, freq: C(f), filt: F::Lp, cut: Asym(3000.0, 700.0, 0.15), q: 1.2, ftrack: 0.5, att: 0.01, hold: 0.15, dec: 0.6, drive: 1.5, gain: 0.3, pan, ..B }
}

/// Minor brass stab, reference E minor (E2 root).
pub static STAB: Patch = p(&[stab_note(82.41, 0.0), stab_note(164.81, -0.3), stab_note(196.0, 0.3), stab_note(246.94, 0.0)], 1.0, 0.5, 0.0);

pub static RISER: Patch = p(
    &[
        L { src: Src::White, filt: F::Bp, cut: Ramp(400.0, 5000.0, 1.8), q: 2.5, att: 1.8, att_curve: 2.5, dec: 0.08, gain: 0.6, ..B },
        L { src: Src::Saw, freq: Ramp(82.0, 330.0, 1.8), filt: F::Lp, cut: C(2000.0), att: 1.8, att_curve: 2.5, dec: 0.1, gain: 0.15, ..B },
    ],
    1.0,
    0.5,
    0.0,
);

// ---------------------------------------------------------------- title theme instruments

/// Soft harp / lute pluck, reference A4 (440 Hz).
pub static HARP: Patch = p(
    &[
        L { src: Src::Saw, freq: C(440.0), filt: F::Lp, cut: Asym(3500.0, 500.0, 0.15), q: 1.0, ftrack: 0.6, att: 0.002, dec: 2.2, gain: 0.3, ..B },
        L { src: Src::Tri, freq: C(440.0), att: 0.002, dec: 2.8, gain: 0.35, ..B },
        L { src: Src::Sine, freq: C(880.0), att: 0.002, dec: 1.0, gain: 0.1, ..B },
    ],
    1.0,
    0.6,
    0.0,
);

/// Breathy flute-like lead, reference A4 (440 Hz). Hold time scales with note length.
pub static LEAD: Patch = p(
    &[
        L { src: Src::Tri, freq: C(440.0), vib: 0.007, vib_rate: 5.0, jitter: 0.002, jitter_rate: 3.0, att: 0.18, att_curve: 1.5, hold: 0.4, dec: 1.2, gain: 0.45, ..B },
        L { src: Src::Sine, freq: C(880.0), vib: 0.007, vib_rate: 5.0, att: 0.2, hold: 0.4, dec: 1.0, gain: 0.08, ..B },
        L { src: Src::Pink, filt: F::Bp, cut: C(1800.0), q: 3.0, am_rate: 6.0, am_depth: 0.5, am_rand: true, att: 0.1, hold: 0.4, dec: 0.6, gain: 0.1, ..B },
    ],
    1.0,
    0.65,
    0.0,
);

/// Warm string-like pad, reference A3 (220 Hz).
pub static PAD: Patch = p(
    &[
        L { src: Src::Saw, freq: C(220.0), filt: F::Lp, cut: Arc(500.0, 1300.0, 2.5), q: 0.9, ftrack: 0.3, att: 1.6, att_curve: 1.3, hold: 2.0, dec: 2.5, gain: 0.28, pan: -0.4, ..B },
        L { src: Src::Saw, freq: C(220.55), filt: F::Lp, cut: Arc(500.0, 1300.0, 2.5), q: 0.9, ftrack: 0.3, att: 1.6, att_curve: 1.3, hold: 2.0, dec: 2.5, gain: 0.28, pan: 0.4, ..B },
        L { src: Src::Sine, freq: C(220.0), att: 1.6, hold: 2.0, dec: 2.5, gain: 0.2, ..B },
    ],
    1.0,
    0.7,
    0.0,
);
