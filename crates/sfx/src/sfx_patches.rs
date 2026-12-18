//! Sound-effect patch definitions. All sounds are synthesised from these layer
//! descriptions; there are no samples. Gains were balanced with
//! `examples/render_wav.rs` (see README).

use crate::Sfx;
use crate::dsp::FMode as F;
use crate::dsp::G::{Arc, Asym, C, Ramp};
use crate::patch::{B, Bell, Fmt, L, Patch, Src};

// Vowel formant sets (Hz, Q, gain).
const UH: [Fmt; 3] = [Fmt(560.0, 8.0, 1.0), Fmt(1150.0, 9.0, 0.6), Fmt(2450.0, 10.0, 0.25)];
const OH: [Fmt; 3] = [Fmt(470.0, 8.0, 1.0), Fmt(820.0, 9.0, 0.6), Fmt(2400.0, 10.0, 0.2)];
const MONSTER_AH: [Fmt; 3] = [Fmt(620.0, 6.0, 1.0), Fmt(1050.0, 7.0, 0.7), Fmt(2300.0, 8.0, 0.3)];

pub fn sfx_patch(s: Sfx) -> &'static Patch {
    match s {
        Sfx::Swing => &SWING,
        Sfx::Hit => &HIT,
        Sfx::EnemyHurt => &ENEMY_HURT,
        Sfx::PlayerHurt => &PLAYER_HURT,
        Sfx::Fireball => &FIREBALL,
        Sfx::Explosion => &EXPLOSION,
        Sfx::Frost => &FROST,
        Sfx::Lightning => &LIGHTNING,
        Sfx::Leap => &LEAP,
        Sfx::Land => &LAND,
        Sfx::Meteor => &METEOR,
        Sfx::Gold => &GOLD,
        Sfx::Pickup => &PICKUP,
        Sfx::Potion => &POTION,
        Sfx::LevelUp => &LEVEL_UP,
        Sfx::EnemyDeath => &ENEMY_DEATH,
        Sfx::BoneBreak => &BONE_BREAK,
        Sfx::EnemyShoot => &ENEMY_SHOOT,
        Sfx::Stairs => &STAIRS,
        Sfx::BossRoar => &BOSS_ROAR,
        Sfx::Chest => &CHEST,
        Sfx::Break => &BREAK,
        Sfx::Footstep => &FOOTSTEP,
        Sfx::UiClick => &UI_CLICK,
        Sfx::Error => &ERROR,
        Sfx::Victory => &VICTORY,
        Sfx::Death => &DEATH,
    }
}

// ---------------------------------------------------------------- combat

static SWING: Patch = Patch {
    layers: &[
        // main whoosh: band-passed pink noise sweeping up and back down
        L { src: Src::Pink, filt: F::Bp, cut: Arc(450.0, 2400.0, 0.11), q: 2.2, att: 0.09, att_curve: 2.0, dec: 0.22, gain: 1.6, ..B },
        // airy edge
        L { src: Src::White, filt: F::Bp, cut: Arc(2200.0, 6500.0, 0.1), q: 1.3, att: 0.085, att_curve: 2.0, dec: 0.14, gain: 0.35, ..B },
        // faint doppler body
        L { src: Src::Tri, freq: Ramp(150.0, 95.0, 0.25), filt: F::Lp, cut: C(500.0), att: 0.07, att_curve: 1.5, dec: 0.2, gain: 0.06, ..B },
    ],
    gain: 1.15,
    send: 0.12,
    pitch_rand: 0.07,
    max_same: 6,
};

static HIT: Patch = Patch {
    layers: &[
        // sub thump
        L { src: Src::Sine, freq: Asym(170.0, 52.0, 0.035), att: 0.0008, dec: 0.28, drive: 2.0, gain: 0.9, ..B },
        // meaty body
        L { src: Src::Brown, filt: F::Lp, cut: Asym(1200.0, 220.0, 0.06), q: 1.0, att: 0.0008, dec: 0.2, gain: 0.9, ..B },
        // crunch
        L { src: Src::Crackle, freq: C(1800.0), filt: F::Bp, cut: C(2600.0), q: 1.2, delay: 0.003, att: 0.0008, dec: 0.1, drive: 2.5, gain: 0.6, ..B },
        // transient click
        L { src: Src::White, filt: F::Hp, cut: C(2500.0), att: 0.0005, dec: 0.025, gain: 0.5, ..B },
        // slap
        L { src: Src::Pink, filt: F::Bp, cut: Asym(1400.0, 700.0, 0.03), q: 2.5, att: 0.0008, dec: 0.07, drive: 1.5, gain: 0.8, ..B },
    ],
    gain: 0.74,
    send: 0.15,
    pitch_rand: 0.07,
    max_same: 6,
};

static ENEMY_HURT: Patch = Patch {
    layers: &[
        // growly voiced grunt through monster formants
        L {
            src: Src::Saw,
            freq: Ramp(150.0, 92.0, 0.3),
            jitter: 0.06,
            jitter_rate: 30.0,
            formants: MONSTER_AH,
            fshift: Ramp(1.1, 0.8, 0.3),
            att: 0.015,
            hold: 0.07,
            dec: 0.25,
            drive: 2.5,
            am_rate: 35.0,
            am_depth: 0.45,
            am_rand: true,
            gain: 1.0,
            ..B
        },
        // breath
        L { src: Src::Pink, filt: F::Bp, cut: C(1300.0), q: 1.5, att: 0.01, hold: 0.05, dec: 0.18, gain: 0.25, ..B },
        // chest
        L { src: Src::Sine, freq: Ramp(75.0, 60.0, 0.2), att: 0.005, dec: 0.18, gain: 0.25, ..B },
    ],
    gain: 1.26,
    send: 0.18,
    pitch_rand: 0.15,
    max_same: 5,
};

static PLAYER_HURT: Patch = Patch {
    layers: &[
        // "uhh" grunt
        L {
            src: Src::Saw,
            freq: Asym(135.0, 98.0, 0.08),
            jitter: 0.025,
            jitter_rate: 25.0,
            formants: UH,
            fshift: Ramp(1.05, 0.9, 0.2),
            att: 0.008,
            hold: 0.05,
            dec: 0.17,
            drive: 1.6,
            gain: 1.0,
            ..B
        },
        L { src: Src::Pink, filt: F::Bp, cut: C(1000.0), q: 1.2, att: 0.005, hold: 0.03, dec: 0.15, gain: 0.25, ..B },
        // armour clank
        L { src: Src::Bell(Bell::Armor), freq: C(440.0), filt: F::Hp, cut: C(300.0), att: 0.0005, dec: 0.35, gain: 0.45, ..B },
        L { src: Src::Bell(Bell::Armor), freq: C(690.0), delay: 0.025, delay_rand: 0.02, att: 0.0005, dec: 0.25, gain: 0.3, pan_rand: 0.3, ..B },
        // chainmail rattle
        L { src: Src::Crackle, freq: C(900.0), filt: F::Hp, cut: C(4500.0), dec: 0.12, gain: 0.35, ..B },
        L { src: Src::White, filt: F::Hp, cut: C(3500.0), att: 0.0005, dec: 0.02, gain: 0.4, ..B },
        L { src: Src::Sine, freq: Asym(140.0, 70.0, 0.04), att: 0.001, dec: 0.12, gain: 0.5, ..B },
    ],
    gain: 1.0,
    send: 0.15,
    pitch_rand: 0.06,
    max_same: 3,
};

static ENEMY_DEATH: Patch = Patch {
    layers: &[
        // long descending gurgling growl
        L {
            src: Src::Saw,
            freq: Ramp(165.0, 52.0, 0.85),
            jitter: 0.08,
            jitter_rate: 22.0,
            formants: [Fmt(650.0, 5.0, 1.0), Fmt(1000.0, 6.0, 0.6), Fmt(2200.0, 7.0, 0.25)],
            fshift: Ramp(1.0, 0.65, 0.8),
            am_rate: 28.0,
            am_depth: 0.5,
            am_rand: true,
            att: 0.02,
            hold: 0.25,
            dec: 0.55,
            drive: 3.0,
            gain: 1.0,
            ..B
        },
        // gurgle
        L { src: Src::Pink, filt: F::Bp, cut: C(520.0), q: 5.0, am_rate: 16.0, am_depth: 0.9, am_rand: true, delay: 0.15, att: 0.05, hold: 0.2, dec: 0.4, gain: 0.35, ..B },
        // body hits the floor
        L { src: Src::Sine, freq: Asym(125.0, 42.0, 0.05), delay: 0.62, att: 0.001, dec: 0.32, drive: 1.5, gain: 0.8, ..B },
        L { src: Src::Brown, filt: F::Lp, cut: C(700.0), delay: 0.62, att: 0.001, dec: 0.28, gain: 0.7, ..B },
        L { src: Src::Crackle, freq: C(600.0), filt: F::Bp, cut: C(1800.0), delay: 0.63, dec: 0.2, gain: 0.3, ..B },
    ],
    gain: 0.75,
    send: 0.22,
    pitch_rand: 0.12,
    max_same: 4,
};

static BONE_BREAK: Patch = Patch {
    layers: &[
        L { src: Src::White, filt: F::Bp, cut: C(2400.0), q: 1.8, att: 0.0005, dec: 0.045, drive: 3.0, gain: 0.5, ..B },
        // clattering bones
        L {
            src: Src::Bell(Bell::Bone),
            freq: C(950.0),
            att: 0.0004,
            dec: 0.08,
            gain: 0.5,
            repeat: 9,
            interval: 0.045,
            interval_rand: 0.9,
            rep_pitch: 0.35,
            rep_gain: 0.86,
            pan_rand: 0.7,
            ..B
        },
        L {
            src: Src::Bell(Bell::Bone),
            freq: C(620.0),
            delay: 0.07,
            att: 0.0004,
            dec: 0.1,
            gain: 0.45,
            repeat: 6,
            interval: 0.07,
            interval_rand: 0.8,
            rep_pitch: 0.3,
            rep_gain: 0.85,
            pan_rand: 0.7,
            ..B
        },
        L { src: Src::Crackle, freq: Asym(1500.0, 200.0, 0.12), filt: F::Bp, cut: C(3200.0), q: 1.0, dec: 0.2, gain: 0.45, ..B },
        L { src: Src::Sine, freq: Asym(160.0, 85.0, 0.03), dec: 0.12, gain: 0.4, ..B },
        // skull / ribcage hitting stone
        L {
            src: Src::Bell(Bell::Wood),
            freq: C(380.0),
            delay: 0.15,
            dec: 0.12,
            gain: 0.3,
            repeat: 3,
            interval: 0.12,
            interval_rand: 0.5,
            rep_pitch: 0.2,
            pan_rand: 0.5,
            ..B
        },
    ],
    gain: 1.395,
    send: 0.2,
    pitch_rand: 0.07,
    max_same: 4,
};

static ENEMY_SHOOT: Patch = Patch {
    layers: &[
        // wet spit
        L { src: Src::Pink, filt: F::Bp, cut: Asym(1700.0, 600.0, 0.08), q: 3.0, am_rate: 50.0, am_depth: 0.5, am_rand: true, att: 0.004, hold: 0.02, dec: 0.18, gain: 0.8, ..B },
        // warbling magic bolt
        L {
            src: Src::Sine,
            freq: Ramp(640.0, 240.0, 0.3),
            fm_ratio: 2.01,
            fm_idx: Ramp(5.0, 1.0, 0.3),
            vib: 0.03,
            vib_rate: 28.0,
            att: 0.005,
            hold: 0.05,
            dec: 0.28,
            drive: 1.6,
            gain: 0.4,
            ..B
        },
        L { src: Src::Sine, freq: Ramp(380.0, 1300.0, 0.03), att: 0.002, dec: 0.05, gain: 0.3, ..B },
        L { src: Src::White, filt: F::Bp, cut: C(4000.0), q: 1.0, dec: 0.04, gain: 0.3, ..B },
    ],
    gain: 0.8,
    send: 0.2,
    pitch_rand: 0.08,
    max_same: 5,
};

static BOSS_ROAR: Patch = Patch {
    layers: &[
        // vocal cords through a huge throat
        L {
            src: Src::Saw,
            freq: Arc(72.0, 108.0, 0.55),
            jitter: 0.05,
            jitter_rate: 40.0,
            formants: [Fmt(480.0, 4.0, 1.0), Fmt(880.0, 5.0, 0.7), Fmt(2100.0, 6.0, 0.35)],
            fshift: Ramp(1.15, 0.8, 1.8),
            am_rate: 42.0,
            am_depth: 0.5,
            am_rand: true,
            att: 0.14,
            att_curve: 1.5,
            hold: 0.85,
            dec: 0.95,
            drive: 4.0,
            gain: 1.0,
            ..B
        },
        // sub-octave
        L {
            src: Src::Saw,
            freq: Arc(36.0, 54.0, 0.55),
            jitter: 0.05,
            jitter_rate: 40.0,
            filt: F::Lp,
            cut: C(320.0),
            q: 1.2,
            am_rate: 42.0,
            am_depth: 0.4,
            am_rand: true,
            att: 0.14,
            hold: 0.85,
            dec: 0.95,
            drive: 2.5,
            gain: 0.8,
            ..B
        },
        // rasp
        L { src: Src::Pink, filt: F::Bp, cut: C(1700.0), q: 1.0, am_rate: 45.0, am_depth: 0.75, am_rand: true, att: 0.12, hold: 0.85, dec: 0.9, drive: 2.0, gain: 0.5, ..B },
        // demonic screech overtone
        L {
            src: Src::Saw,
            freq: Arc(290.0, 460.0, 0.6),
            jitter: 0.08,
            jitter_rate: 30.0,
            formants: [Fmt(2900.0, 7.0, 1.0), Fmt(3600.0, 8.0, 0.5), Fmt(0.0, 1.0, 0.0)],
            att: 0.3,
            hold: 0.5,
            dec: 0.8,
            drive: 2.0,
            gain: 0.18,
            ..B
        },
        L { src: Src::Sine, freq: C(38.0), att: 0.2, hold: 0.7, dec: 1.0, gain: 0.5, ..B },
        L { src: Src::Brown, filt: F::Lp, cut: C(180.0), att: 0.25, hold: 0.6, dec: 1.0, gain: 0.5, ..B },
    ],
    gain: 0.473,
    send: 0.35,
    pitch_rand: 0.07,
    max_same: 2,
};

// ---------------------------------------------------------------- spells & movement

static FIREBALL: Patch = Patch {
    layers: &[
        // flame roar
        L { src: Src::Brown, filt: F::Lp, cut: Arc(350.0, 3200.0, 0.22), q: 0.9, att: 0.04, hold: 0.12, dec: 0.45, drive: 2.0, gain: 1.0, ..B },
        // crackling fire
        L { src: Src::Crackle, freq: C(160.0), filt: F::Bp, cut: C(3000.0), q: 0.9, att: 0.05, hold: 0.1, dec: 0.5, gain: 0.5, ..B },
        // "fwoom"
        L {
            src: Src::Sine,
            freq: Ramp(220.0, 85.0, 0.45),
            fm_ratio: 1.41,
            fm_idx: Ramp(4.0, 0.5, 0.4),
            att: 0.03,
            hold: 0.05,
            dec: 0.4,
            gain: 0.3,
            ..B
        },
        // ignition hiss
        L { src: Src::White, filt: F::Bp, cut: Asym(6000.0, 2500.0, 0.05), q: 1.0, dec: 0.09, gain: 0.35, ..B },
        // whoosh
        L { src: Src::Pink, filt: F::Bp, cut: Ramp(600.0, 1800.0, 0.3), q: 3.0, att: 0.1, att_curve: 2.0, dec: 0.3, gain: 0.4, ..B },
    ],
    gain: 0.77,
    send: 0.22,
    pitch_rand: 0.07,
    max_same: 5,
};

static EXPLOSION: Patch = Patch {
    layers: &[
        L { src: Src::Sine, freq: Asym(95.0, 32.0, 0.14), att: 0.001, hold: 0.02, dec: 0.95, drive: 3.0, gain: 1.0, ..B },
        L { src: Src::Brown, filt: F::Lp, cut: Asym(3500.0, 180.0, 0.22), q: 0.8, att: 0.001, hold: 0.04, dec: 1.15, drive: 2.0, gain: 1.1, ..B },
        L { src: Src::Crackle, freq: Asym(500.0, 60.0, 0.4), filt: F::Bp, cut: C(2200.0), q: 0.8, delay: 0.015, att: 0.005, dec: 0.9, gain: 0.55, ..B },
        L { src: Src::White, filt: F::Hp, cut: C(1200.0), att: 0.0005, dec: 0.06, drive: 2.0, gain: 0.7, ..B },
        L { src: Src::Brown, filt: F::Lp, cut: C(140.0), att: 0.06, hold: 0.1, dec: 1.3, gain: 0.6, ..B },
        L { src: Src::Pink, filt: F::Bp, cut: Asym(900.0, 300.0, 0.2), q: 1.5, att: 0.001, dec: 0.5, gain: 0.5, ..B },
    ],
    gain: 0.423,
    send: 0.3,
    pitch_rand: 0.07,
    max_same: 4,
};

static FROST: Patch = Patch {
    layers: &[
        // ice crackling, thinning out
        L { src: Src::Crackle, freq: Asym(3000.0, 300.0, 0.25), filt: F::Bp, cut: C(6500.0), q: 1.1, att: 0.003, hold: 0.05, dec: 0.65, gain: 0.55, ..B },
        // shattering shards
        L {
            src: Src::Bell(Bell::Glass),
            freq: C(2300.0),
            att: 0.0005,
            dec: 0.45,
            gain: 0.3,
            repeat: 7,
            interval: 0.045,
            interval_rand: 0.9,
            rep_pitch: 0.3,
            rep_gain: 0.88,
            pan_rand: 0.8,
            ..B
        },
        L {
            src: Src::Bell(Bell::Glass),
            freq: C(3400.0),
            delay: 0.02,
            att: 0.0005,
            dec: 0.35,
            gain: 0.2,
            repeat: 5,
            interval: 0.06,
            interval_rand: 0.9,
            rep_pitch: 0.3,
            pan_rand: 0.8,
            ..B
        },
        // freezing wind
        L { src: Src::White, filt: F::Bp, cut: Ramp(9000.0, 2500.0, 0.6), q: 2.0, att: 0.015, hold: 0.05, dec: 0.75, gain: 0.35, ..B },
        // crystalline shimmer
        L {
            src: Src::Sine,
            freq: C(1760.0),
            fm_ratio: 3.5,
            fm_idx: Ramp(3.0, 0.0, 0.8),
            vib: 0.004,
            vib_rate: 7.0,
            att: 0.01,
            dec: 0.9,
            gain: 0.1,
            ..B
        },
        L { src: Src::Sine, freq: Asym(130.0, 60.0, 0.05), dec: 0.25, gain: 0.45, ..B },
        L { src: Src::White, filt: F::Hp, cut: C(2000.0), att: 0.0005, dec: 0.03, gain: 0.4, ..B },
    ],
    gain: 1.0,
    send: 0.3,
    pitch_rand: 0.06,
    max_same: 4,
};

static LIGHTNING: Patch = Patch {
    layers: &[
        // chaotic electric buzz
        L { src: Src::Square, freq: C(220.0), jitter: 2.2, jitter_rate: 220.0, filt: F::Hp, cut: C(400.0), att: 0.0005, hold: 0.05, dec: 0.3, drive: 3.0, gain: 0.35, ..B },
        // crackling arc
        L { src: Src::White, filt: F::Bp, cut: C(3200.0), q: 0.7, am_rate: 70.0, am_depth: 0.95, am_rand: true, drive: 3.0, att: 0.0005, hold: 0.04, dec: 0.4, gain: 0.8, ..B },
        // thunder snap
        L { src: Src::Brown, filt: F::Lp, cut: C(700.0), delay: 0.015, att: 0.002, hold: 0.02, dec: 0.55, drive: 2.0, gain: 0.6, ..B },
        // sizzle
        L { src: Src::White, filt: F::Hp, cut: C(7000.0), am_rate: 130.0, am_depth: 0.9, am_rand: true, att: 0.0005, hold: 0.1, dec: 0.35, gain: 0.25, ..B },
        // zap tone
        L { src: Src::Sine, freq: Asym(1400.0, 250.0, 0.05), fm_ratio: 1.5, fm_idx: C(6.0), dec: 0.18, gain: 0.3, ..B },
        // initial crack
        L { src: Src::White, filt: F::Hp, cut: C(1500.0), att: 0.0005, dec: 0.015, drive: 3.0, gain: 0.8, ..B },
    ],
    gain: 0.74,
    send: 0.25,
    pitch_rand: 0.07,
    max_same: 4,
};

static LEAP: Patch = Patch {
    layers: &[
        L { src: Src::Pink, filt: F::Bp, cut: Ramp(380.0, 1900.0, 0.3), q: 2.0, att: 0.13, att_curve: 2.0, dec: 0.18, gain: 1.0, ..B },
        // cloth flutter
        L { src: Src::White, filt: F::Bp, cut: C(2600.0), q: 1.5, am_rate: 40.0, am_depth: 0.7, am_rand: true, att: 0.04, hold: 0.08, dec: 0.15, gain: 0.3, ..B },
        // "hup"
        L { src: Src::Saw, freq: Asym(175.0, 150.0, 0.05), formants: UH, att: 0.008, hold: 0.03, dec: 0.08, drive: 1.3, gain: 0.35, ..B },
        // push-off
        L { src: Src::Sine, freq: Asym(120.0, 70.0, 0.03), dec: 0.06, gain: 0.3, ..B },
    ],
    gain: 1.62,
    send: 0.12,
    pitch_rand: 0.07,
    max_same: 3,
};

static LAND: Patch = Patch {
    layers: &[
        L { src: Src::Sine, freq: Asym(115.0, 38.0, 0.06), att: 0.0008, hold: 0.01, dec: 0.5, drive: 2.5, gain: 1.0, ..B },
        L { src: Src::Brown, filt: F::Lp, cut: Asym(1600.0, 260.0, 0.1), q: 0.9, att: 0.0008, dec: 0.55, gain: 1.0, ..B },
        // debris
        L { src: Src::Crackle, freq: Asym(800.0, 100.0, 0.2), filt: F::Bp, cut: C(1900.0), q: 1.0, delay: 0.01, dec: 0.35, gain: 0.4, ..B },
        L { src: Src::Bell(Bell::Armor), freq: C(310.0), delay: 0.008, att: 0.0005, dec: 0.3, gain: 0.25, ..B },
        L { src: Src::White, filt: F::Hp, cut: C(2000.0), att: 0.0005, dec: 0.03, gain: 0.4, ..B },
        L { src: Src::Pink, filt: F::Bp, cut: Asym(700.0, 350.0, 0.1), q: 1.5, att: 0.0008, dec: 0.3, gain: 0.5, ..B },
    ],
    gain: 0.495,
    send: 0.25,
    pitch_rand: 0.06,
    max_same: 3,
};

static METEOR: Patch = Patch {
    layers: &[
        // incoming: whistle, roar, rumble and fire trail all swell for 1 s
        L { src: Src::Sine, freq: Ramp(2600.0, 650.0, 1.0), vib: 0.008, vib_rate: 9.0, att: 0.9, att_curve: 2.5, hold: 0.08, dec: 0.04, gain: 0.2, ..B },
        L { src: Src::Pink, filt: F::Bp, cut: Ramp(3200.0, 550.0, 1.0), q: 1.4, att: 0.95, att_curve: 2.2, hold: 0.04, dec: 0.05, drive: 1.5, gain: 0.9, ..B },
        L { src: Src::Brown, filt: F::Lp, cut: Ramp(100.0, 300.0, 1.0), att: 1.0, att_curve: 1.6, dec: 0.08, gain: 0.6, ..B },
        L { src: Src::Crackle, freq: Ramp(20.0, 300.0, 1.0), filt: F::Bp, cut: C(2000.0), att: 0.95, att_curve: 2.0, dec: 0.05, gain: 0.4, ..B },
        // impact at 1.0 s
        L { src: Src::Sine, freq: Asym(90.0, 28.0, 0.14), delay: 1.0, att: 0.001, hold: 0.02, dec: 0.5, drive: 3.0, gain: 1.0, ..B },
        L { src: Src::Brown, filt: F::Lp, cut: Asym(4500.0, 200.0, 0.18), q: 0.8, delay: 1.0, att: 0.001, hold: 0.03, dec: 0.5, drive: 2.0, gain: 1.1, ..B },
        L { src: Src::White, filt: F::Hp, cut: C(1200.0), delay: 1.0, att: 0.0005, dec: 0.07, drive: 2.0, gain: 0.8, ..B },
        L { src: Src::Crackle, freq: Asym(600.0, 80.0, 0.3), filt: F::Bp, cut: C(2300.0), q: 0.8, delay: 1.01, dec: 0.48, gain: 0.6, ..B },
        L { src: Src::Pink, filt: F::Bp, cut: Asym(1000.0, 300.0, 0.15), q: 1.3, delay: 1.0, att: 0.001, dec: 0.45, gain: 0.6, ..B },
    ],
    gain: 0.398,
    send: 0.3,
    pitch_rand: 0.06,
    max_same: 3,
};

// ---------------------------------------------------------------- items & world

static GOLD: Patch = Patch {
    layers: &[
        L {
            src: Src::Bell(Bell::Coin),
            freq: C(3300.0),
            att: 0.0004,
            dec: 0.22,
            gain: 0.4,
            repeat: 4,
            interval: 0.055,
            interval_rand: 0.7,
            rep_pitch: 0.12,
            rep_gain: 0.82,
            pan_rand: 0.45,
            ..B
        },
        L {
            src: Src::Bell(Bell::Coin),
            freq: C(4300.0),
            delay: 0.025,
            delay_rand: 0.02,
            att: 0.0004,
            dec: 0.18,
            gain: 0.3,
            repeat: 3,
            interval: 0.07,
            interval_rand: 0.7,
            rep_pitch: 0.15,
            rep_gain: 0.8,
            pan_rand: 0.45,
            ..B
        },
        L {
            src: Src::Bell(Bell::Coin),
            freq: C(2600.0),
            delay: 0.012,
            att: 0.0004,
            dec: 0.3,
            gain: 0.25,
            repeat: 2,
            interval: 0.09,
            interval_rand: 0.5,
            rep_pitch: 0.1,
            pan_rand: 0.3,
            ..B
        },
        L { src: Src::White, filt: F::Hp, cut: C(6000.0), att: 0.0004, dec: 0.012, gain: 0.25, repeat: 5, interval: 0.05, interval_rand: 0.8, ..B },
    ],
    gain: 1.26,
    send: 0.2,
    pitch_rand: 0.06,
    max_same: 4,
};

static PICKUP: Patch = Patch {
    layers: &[
        L { src: Src::Sine, freq: Asym(220.0, 120.0, 0.03), att: 0.001, dec: 0.1, gain: 0.6, ..B },
        // leather / cloth
        L { src: Src::Pink, filt: F::Bp, cut: C(1600.0), q: 1.2, am_rate: 30.0, am_depth: 0.6, am_rand: true, att: 0.005, hold: 0.02, dec: 0.08, gain: 0.5, ..B },
        // soft two-note blip
        L { src: Src::Sine, freq: C(660.0), fm_ratio: 2.0, fm_idx: Asym(1.5, 0.0, 0.05), delay: 0.02, att: 0.002, dec: 0.16, gain: 0.18, ..B },
        L { src: Src::Sine, freq: C(990.0), fm_ratio: 2.0, fm_idx: Asym(1.2, 0.0, 0.05), delay: 0.075, att: 0.002, dec: 0.22, gain: 0.16, ..B },
        L { src: Src::White, filt: F::Hp, cut: C(4000.0), att: 0.0005, dec: 0.012, gain: 0.25, ..B },
    ],
    gain: 1.1,
    send: 0.12,
    pitch_rand: 0.05,
    max_same: 3,
};

static POTION: Patch = Patch {
    layers: &[
        // bubbles: sines with a fast upward chirp
        L {
            src: Src::Sine,
            freq: Ramp(320.0, 950.0, 0.035),
            att: 0.002,
            dec: 0.05,
            gain: 0.45,
            repeat: 8,
            interval: 0.06,
            interval_rand: 0.7,
            rep_pitch: 0.35,
            rep_gain: 0.95,
            pan_rand: 0.3,
            ..B
        },
        // gulps
        L { src: Src::Sine, freq: Asym(190.0, 120.0, 0.04), att: 0.004, dec: 0.09, gain: 0.55, repeat: 2, interval: 0.22, interval_rand: 0.2, ..B },
        L { src: Src::Pink, filt: F::Bp, cut: C(450.0), q: 4.0, att: 0.004, dec: 0.07, gain: 0.5, repeat: 2, interval: 0.22, interval_rand: 0.2, ..B },
        // sloshing liquid
        L { src: Src::Pink, filt: F::Bp, cut: C(900.0), q: 1.2, am_rate: 14.0, am_depth: 0.75, am_rand: true, att: 0.05, hold: 0.2, dec: 0.3, gain: 0.2, ..B },
        // restorative shimmer
        L { src: Src::Bell(Bell::Chime), freq: C(1046.5), delay: 0.42, att: 0.002, dec: 0.7, gain: 0.14, ..B },
        L { src: Src::Bell(Bell::Chime), freq: C(1568.0), delay: 0.47, att: 0.002, dec: 0.6, gain: 0.1, ..B },
    ],
    gain: 1.06,
    send: 0.2,
    pitch_rand: 0.06,
    max_same: 2,
};

static LEVEL_UP: Patch = Patch {
    layers: &[
        // rising C-major arpeggio of bells
        L { src: Src::Bell(Bell::Chime), freq: C(523.25), att: 0.002, dec: 1.3, gain: 0.35, pan: -0.2, ..B },
        L { src: Src::Bell(Bell::Chime), freq: C(659.25), delay: 0.09, att: 0.002, dec: 1.25, gain: 0.32, pan: 0.2, ..B },
        L { src: Src::Bell(Bell::Chime), freq: C(783.99), delay: 0.18, att: 0.002, dec: 1.2, gain: 0.3, pan: -0.1, ..B },
        L { src: Src::Bell(Bell::Chime), freq: C(1046.5), delay: 0.27, att: 0.002, dec: 1.25, gain: 0.32, pan: 0.1, ..B },
        L { src: Src::Bell(Bell::Chime), freq: C(1318.5), delay: 0.36, att: 0.002, dec: 1.1, gain: 0.18, ..B },
        // warm swell underneath
        L { src: Src::Saw, freq: C(261.63), filt: F::Lp, cut: Asym(600.0, 2400.0, 0.15), q: 1.0, vib: 0.004, att: 0.04, hold: 0.25, dec: 1.1, gain: 0.14, pan: -0.3, ..B },
        L { src: Src::Saw, freq: C(393.2), filt: F::Lp, cut: Asym(600.0, 2400.0, 0.15), q: 1.0, vib: 0.004, att: 0.04, hold: 0.25, dec: 1.1, gain: 0.12, pan: 0.3, ..B },
        L { src: Src::Saw, freq: C(130.81), filt: F::Lp, cut: C(900.0), att: 0.04, hold: 0.25, dec: 1.1, gain: 0.14, ..B },
        // glitter
        L { src: Src::White, filt: F::Hp, cut: C(7000.0), am_rate: 25.0, am_depth: 0.8, am_rand: true, att: 0.25, att_curve: 1.5, dec: 0.9, gain: 0.08, ..B },
        L { src: Src::Sine, freq: C(65.41), att: 0.004, dec: 0.7, gain: 0.35, ..B },
    ],
    gain: 1.26,
    send: 0.35,
    pitch_rand: 0.05,
    max_same: 1,
};

static STAIRS: Patch = Patch {
    layers: &[
        // deep rumble
        L { src: Src::Brown, filt: F::Lp, cut: Ramp(260.0, 90.0, 2.0), q: 1.0, am_rate: 6.0, am_depth: 0.4, am_rand: true, att: 0.35, att_curve: 1.5, hold: 0.5, dec: 1.5, gain: 1.0, ..B },
        L { src: Src::Sine, freq: Ramp(68.0, 34.0, 1.8), att: 0.25, hold: 0.5, dec: 1.4, drive: 1.5, gain: 0.6, ..B },
        // stone grinding
        L { src: Src::Pink, filt: F::Bp, cut: C(380.0), q: 2.2, am_rate: 11.0, am_depth: 0.65, am_rand: true, att: 0.25, hold: 0.3, dec: 1.0, gain: 0.45, ..B },
        L { src: Src::Crackle, freq: C(40.0), filt: F::Bp, cut: C(1500.0), att: 0.2, hold: 0.6, dec: 0.8, gain: 0.3, ..B },
        // ominous bells
        L { src: Src::Bell(Bell::Gong), freq: C(110.0), delay: 0.35, att: 0.003, dec: 2.1, gain: 0.35, ..B },
        L { src: Src::Bell(Bell::Chime), freq: C(587.33), delay: 0.5, att: 0.002, dec: 1.9, gain: 0.22, pan: -0.25, ..B },
        L { src: Src::Bell(Bell::Chime), freq: C(880.0), delay: 0.68, att: 0.002, dec: 1.8, gain: 0.2, pan: 0.25, ..B },
        L { src: Src::Bell(Bell::Chime), freq: C(1174.66), delay: 0.86, att: 0.002, dec: 1.6, gain: 0.12, ..B },
    ],
    gain: 0.578,
    send: 0.4,
    pitch_rand: 0.05,
    max_same: 1,
};

static CHEST: Patch = Patch {
    layers: &[
        // stick-slip hinge creak through wooden body resonances
        L {
            src: Src::Pulse,
            freq: Ramp(38.0, 95.0, 0.55),
            jitter: 0.18,
            jitter_rate: 18.0,
            formants: [Fmt(620.0, 12.0, 1.0), Fmt(1350.0, 14.0, 0.8), Fmt(2700.0, 10.0, 0.5)],
            ftrack: 0.0,
            att: 0.06,
            hold: 0.38,
            dec: 0.22,
            gain: 3.0,
            ..B
        },
        L {
            src: Src::Pulse,
            freq: Ramp(55.0, 120.0, 0.5),
            jitter: 0.2,
            jitter_rate: 25.0,
            formants: [Fmt(900.0, 15.0, 1.0), Fmt(1900.0, 15.0, 0.6), Fmt(3300.0, 12.0, 0.3)],
            ftrack: 0.0,
            delay: 0.08,
            att: 0.05,
            hold: 0.25,
            dec: 0.2,
            gain: 1.5,
            ..B
        },
        // latch
        L { src: Src::Bell(Bell::Armor), freq: C(1700.0), att: 0.0005, dec: 0.09, gain: 0.35, ..B },
        L { src: Src::White, filt: F::Bp, cut: C(3500.0), q: 2.0, att: 0.0005, dec: 0.02, gain: 0.5, ..B },
        // lid comes to rest
        L { src: Src::Sine, freq: Asym(150.0, 75.0, 0.03), delay: 0.72, att: 0.001, dec: 0.16, gain: 0.55, ..B },
        L { src: Src::Brown, filt: F::Lp, cut: C(800.0), delay: 0.72, att: 0.001, dec: 0.14, gain: 0.55, ..B },
        L { src: Src::Bell(Bell::Wood), freq: C(240.0), delay: 0.72, att: 0.0005, dec: 0.15, gain: 0.3, ..B },
    ],
    gain: 1.0,
    send: 0.2,
    pitch_rand: 0.07,
    max_same: 2,
};

static BREAK: Patch = Patch {
    layers: &[
        L { src: Src::White, filt: F::Bp, cut: C(1900.0), q: 1.0, att: 0.0005, dec: 0.06, drive: 3.0, gain: 0.6, ..B },
        // wood body resonance
        L { src: Src::Pink, formants: [Fmt(330.0, 6.0, 1.0), Fmt(780.0, 8.0, 0.8), Fmt(1650.0, 8.0, 0.5)], att: 0.0008, dec: 0.17, drive: 1.5, gain: 1.2, ..B },
        // splinters
        L {
            src: Src::Bell(Bell::Wood),
            freq: C(520.0),
            delay: 0.02,
            att: 0.0004,
            dec: 0.07,
            gain: 0.45,
            repeat: 8,
            interval: 0.05,
            interval_rand: 0.9,
            rep_pitch: 0.4,
            rep_gain: 0.85,
            pan_rand: 0.7,
            ..B
        },
        // staves landing
        L {
            src: Src::Bell(Bell::Wood),
            freq: C(260.0),
            delay: 0.05,
            att: 0.0005,
            dec: 0.12,
            gain: 0.35,
            repeat: 3,
            interval: 0.11,
            interval_rand: 0.6,
            rep_pitch: 0.25,
            rep_gain: 0.8,
            pan_rand: 0.5,
            ..B
        },
        L { src: Src::Sine, freq: Asym(140.0, 60.0, 0.04), att: 0.001, dec: 0.17, gain: 0.6, ..B },
        L { src: Src::Crackle, freq: Asym(1200.0, 150.0, 0.15), filt: F::Bp, cut: C(2600.0), q: 1.0, dec: 0.3, gain: 0.4, ..B },
    ],
    gain: 0.952,
    send: 0.2,
    pitch_rand: 0.07,
    max_same: 4,
};

static FOOTSTEP: Patch = Patch {
    layers: &[
        L { src: Src::Brown, filt: F::Lp, cut: Asym(700.0, 300.0, 0.03), att: 0.003, dec: 0.08, gain: 1.0, ..B },
        L { src: Src::Sine, freq: Asym(95.0, 60.0, 0.02), att: 0.002, dec: 0.06, gain: 0.3, ..B },
        // grit under the boot
        L { src: Src::Crackle, freq: C(2600.0), filt: F::Bp, cut: C(3400.0), q: 1.0, delay: 0.012, att: 0.004, dec: 0.07, gain: 0.25, ..B },
        // scuff
        L { src: Src::Pink, filt: F::Bp, cut: C(1100.0), q: 1.5, delay: 0.01, att: 0.008, dec: 0.06, gain: 0.25, ..B },
    ],
    gain: 0.375,
    send: 0.08,
    pitch_rand: 0.12,
    max_same: 4,
};

// ---------------------------------------------------------------- UI & stingers

static UI_CLICK: Patch = Patch {
    layers: &[
        L { src: Src::Sine, freq: Asym(2000.0, 1300.0, 0.004), att: 0.0005, dec: 0.035, gain: 0.35, ..B },
        L { src: Src::White, filt: F::Hp, cut: C(3500.0), att: 0.0005, dec: 0.008, gain: 0.25, ..B },
        L { src: Src::Sine, freq: C(420.0), att: 0.0005, dec: 0.03, gain: 0.25, ..B },
    ],
    gain: 0.82,
    send: 0.02,
    pitch_rand: 0.04,
    max_same: 3,
};

static ERROR: Patch = Patch {
    layers: &[
        // two dissonant buzzes, "bzzt-bzzt"
        L { src: Src::Square, freq: C(110.0), filt: F::Lp, cut: C(1300.0), q: 1.0, att: 0.004, hold: 0.09, dec: 0.05, drive: 1.5, gain: 0.35, repeat: 1, interval: 0.15, ..B },
        L { src: Src::Square, freq: C(116.5), filt: F::Lp, cut: C(1300.0), q: 1.0, att: 0.004, hold: 0.09, dec: 0.05, drive: 1.5, gain: 0.35, repeat: 1, interval: 0.15, ..B },
        L { src: Src::Saw, freq: C(55.0), filt: F::Lp, cut: C(400.0), att: 0.004, hold: 0.09, dec: 0.05, gain: 0.3, repeat: 1, interval: 0.15, ..B },
    ],
    gain: 0.36,
    send: 0.05,
    pitch_rand: 0.04,
    max_same: 2,
};

/// Brass-like note for the fanfare.
const fn brass(freq: f32, delay: f32, hold: f32, dec: f32, gain: f32, pan: f32) -> L {
    L {
        src: Src::Saw,
        freq: C(freq),
        filt: F::Lp,
        cut: Asym(4000.0, 1300.0, 0.2),
        q: 1.3,
        ftrack: 0.5,
        vib: 0.006,
        vib_rate: 5.5,
        delay,
        att: 0.025,
        hold,
        dec,
        drive: 1.4,
        gain,
        pan,
        ..B
    }
}

static VICTORY: Patch = Patch {
    layers: &[
        brass(392.0, 0.0, 0.08, 0.1, 0.3, 0.0),
        brass(392.0, 0.16, 0.08, 0.1, 0.3, 0.0),
        brass(392.0, 0.32, 0.08, 0.1, 0.3, 0.0),
        brass(523.25, 0.48, 0.55, 0.35, 0.34, 0.0),
        brass(466.16, 1.15, 0.12, 0.12, 0.3, 0.0),
        brass(587.33, 1.35, 0.12, 0.15, 0.3, 0.0),
        // final C major chord
        brass(130.81, 1.6, 0.65, 0.8, 0.22, 0.0),
        brass(392.0, 1.6, 0.65, 0.8, 0.2, -0.35),
        brass(523.25, 1.6, 0.65, 0.8, 0.22, 0.35),
        brass(659.25, 1.6, 0.65, 0.8, 0.2, 0.0),
        // timpani
        L { src: Src::Sine, freq: Asym(110.0, 98.0, 0.05), delay: 0.48, att: 0.001, dec: 0.6, gain: 0.5, ..B },
        L { src: Src::Brown, filt: F::Lp, cut: C(400.0), delay: 0.48, att: 0.001, dec: 0.2, gain: 0.3, ..B },
        L { src: Src::Sine, freq: Asym(75.0, 65.4, 0.04), delay: 1.3, att: 0.002, dec: 0.5, gain: 0.35, repeat: 6, interval: 0.05, rep_gain: 1.05, ..B },
        // cymbal
        L { src: Src::White, filt: F::Hp, cut: C(4500.0), q: 0.7, delay: 1.6, att: 0.002, dec: 1.4, gain: 0.18, ..B },
    ],
    gain: 0.79,
    send: 0.35,
    pitch_rand: 0.05,
    max_same: 1,
};

static DEATH: Patch = Patch {
    layers: &[
        // dying groan
        L {
            src: Src::Saw,
            freq: Ramp(118.0, 72.0, 1.3),
            jitter: 0.03,
            jitter_rate: 14.0,
            formants: OH,
            fshift: Ramp(1.0, 0.85, 1.0),
            am_rate: 7.0,
            am_depth: 0.3,
            am_rand: true,
            att: 0.06,
            hold: 0.35,
            dec: 0.9,
            drive: 1.4,
            gain: 0.55,
            ..B
        },
        // sagging D minor chord
        L { src: Src::Saw, freq: Ramp(146.83, 141.0, 1.9), filt: F::Lp, cut: C(650.0), q: 0.9, att: 0.35, att_curve: 1.5, hold: 0.4, dec: 1.25, gain: 0.16, pan: -0.3, ..B },
        L { src: Src::Saw, freq: Ramp(174.61, 167.8, 1.9), filt: F::Lp, cut: C(650.0), q: 0.9, att: 0.35, att_curve: 1.5, hold: 0.4, dec: 1.25, gain: 0.14, pan: 0.3, ..B },
        L { src: Src::Saw, freq: Ramp(220.0, 211.4, 1.9), filt: F::Lp, cut: C(650.0), q: 0.9, att: 0.35, att_curve: 1.5, hold: 0.4, dec: 1.25, gain: 0.12, ..B },
        // body falls
        L { src: Src::Sine, freq: Asym(105.0, 40.0, 0.06), delay: 0.62, att: 0.001, dec: 0.42, drive: 1.5, gain: 0.7, ..B },
        L { src: Src::Brown, filt: F::Lp, cut: C(550.0), delay: 0.62, att: 0.001, dec: 0.32, gain: 0.6, ..B },
        L { src: Src::Bell(Bell::Armor), freq: C(360.0), delay: 0.64, att: 0.0005, dec: 0.35, gain: 0.25, ..B },
        // funeral toll
        L { src: Src::Bell(Bell::Gong), freq: C(73.4), delay: 0.7, att: 0.003, dec: 1.3, gain: 0.35, ..B },
    ],
    gain: 0.75,
    send: 0.35,
    pitch_rand: 0.05,
    max_same: 1,
};
