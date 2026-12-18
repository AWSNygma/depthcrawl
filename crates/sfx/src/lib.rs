//! Procedural sound effects and generative ambient music for Depthcrawl.
//!
//! Nothing is loaded from disk: every sound is synthesised in real time from
//! layered oscillators, filtered noise, FM, resonant filters, formants and
//! saturation, mixed through a reverb send and a master limiter.
//!
//! ```no_run
//! use sfx::{Ambience, Audio, Sfx};
//! if let Some(audio) = Audio::new() {
//!     audio.set_ambience(Ambience::Crypt);
//!     audio.play(Sfx::Swing, 1.0, -0.3);
//! }
//! ```

mod amb_patches;
mod ambience;
mod device;
mod dsp;
mod mixer;
mod patch;
mod sfx_patches;
#[cfg(test)]
mod tests;
mod voice;

use std::cell::Cell;

use crossbeam_channel::Sender;

use crate::mixer::{Cmd, Mixer};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sfx {
    Swing,      // sword whoosh
    Hit,        // player's melee connects (meaty thud + crunch)
    EnemyHurt,  // generic monster pain grunt (vary pitch randomly)
    PlayerHurt, // hero grunt / armour clank
    Fireball,   // cast whoosh
    Explosion,  // fireball impact
    Frost,      // frost nova crackle/shatter
    Lightning,  // electric zap
    Leap,       // jump whoosh
    Land,       // heavy landing slam
    Meteor,     // incoming meteor rumble/whistle then impact (single sound ~1.5 s)
    Gold,       // coin jingle
    Pickup,     // item pickup
    Potion,     // drinking/bubble
    LevelUp,    // triumphant chime
    EnemyDeath, // monster death
    BoneBreak,  // skeleton shattering
    EnemyShoot, // monster spit/bolt cast
    Stairs,     // descending to next level, deep rumble + chime
    BossRoar,   // huge demonic roar ~2 s
    Chest,      // chest opening creak
    Break,      // barrel smashing (wood)
    Footstep,   // soft step (very quiet, game plays it often)
    UiClick,
    Error,   // "not enough mana" buzz
    Victory, // short fanfare, ~3 s
    Death,   // player death, low and sad, ~2 s
}

impl Sfx {
    /// Every sound effect, in declaration order.
    pub const ALL: [Sfx; 27] = [
        Sfx::Swing,
        Sfx::Hit,
        Sfx::EnemyHurt,
        Sfx::PlayerHurt,
        Sfx::Fireball,
        Sfx::Explosion,
        Sfx::Frost,
        Sfx::Lightning,
        Sfx::Leap,
        Sfx::Land,
        Sfx::Meteor,
        Sfx::Gold,
        Sfx::Pickup,
        Sfx::Potion,
        Sfx::LevelUp,
        Sfx::EnemyDeath,
        Sfx::BoneBreak,
        Sfx::EnemyShoot,
        Sfx::Stairs,
        Sfx::BossRoar,
        Sfx::Chest,
        Sfx::Break,
        Sfx::Footstep,
        Sfx::UiClick,
        Sfx::Error,
        Sfx::Victory,
        Sfx::Death,
    ];

    pub(crate) fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ambience {
    None,
    Title,
    Crypt,
    Caverns,
    Hellforge,
    Abyss,
    Boss,
}

impl Ambience {
    /// Every ambience, in declaration order (including `None`).
    pub const ALL: [Ambience; 7] =
        [Ambience::None, Ambience::Title, Ambience::Crypt, Ambience::Caverns, Ambience::Hellforge, Ambience::Abyss, Ambience::Boss];
}

/// Handle to the audio output. Dropping it stops the stream.
///
/// Meant to be owned and called from the main thread. All methods are cheap,
/// non-blocking queue pushes to the audio thread.
pub struct Audio {
    _stream: cpal::Stream,
    tx: Sender<Cmd>,
    sample_rate: u32,
    channels: u16,
    dropped: Cell<u32>,
}

impl Audio {
    /// Opens the default output device. Returns None (and logs a warning via the `log` crate) if there is no device or it fails.
    pub fn new() -> Option<Audio> {
        match device::open() {
            Ok(d) => Some(Audio {
                _stream: d.stream,
                tx: d.tx,
                sample_rate: d.sample_rate,
                channels: d.channels,
                dropped: Cell::new(0),
            }),
            Err(e) => {
                log::warn!("sfx: audio disabled: {e}");
                None
            }
        }
    }

    fn send(&self, cmd: Cmd) {
        if self.tx.try_send(cmd).is_err() {
            let n = self.dropped.get() + 1;
            self.dropped.set(n);
            if n.is_power_of_two() {
                log::warn!("sfx: command queue full, dropped {n} commands so far");
            }
        }
    }

    /// Fire-and-forget. volume 0..1 (may exceed 1 slightly), pan -1 (left) .. 1 (right).
    /// Each call sounds slightly different (random pitch and noise seed). Polyphony is
    /// limited to 48 voices and identical sounds within 25 ms are merged.
    pub fn play(&self, sfx: Sfx, volume: f32, pan: f32) {
        self.send(Cmd::Play { sfx, volume, pan });
    }

    /// Crossfades (~2 s) to a looping, generative ambient bed for the area.
    pub fn set_ambience(&self, a: Ambience) {
        self.send(Cmd::Ambience(a));
    }

    /// 0..1, default 0.8.
    pub fn set_master_volume(&self, v: f32) {
        self.send(Cmd::Master(if v.is_finite() { v } else { 0.8 }));
    }

    /// 0..1, default 0.6 (scales ambience only).
    pub fn set_music_volume(&self, v: f32) {
        self.send(Cmd::Music(if v.is_finite() { v } else { 0.6 }));
    }

    /// Output sample rate of the opened device.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Channel count of the opened device.
    pub fn channels(&self) -> u16 {
        self.channels
    }
}

/// Offline renders keep running this long after the last voice ends for the reverb tail.
const WET_TAIL_S: f32 = 1.5;

fn offline_mixer(sample_rate: u32, seed: u32, reverb: bool) -> Mixer {
    let mut m = Mixer::new(sample_rate, seed);
    m.set_volumes_immediate(1.0, 1.0);
    m.sfx_reverb = reverb;
    m.music_enabled = false;
    m
}

fn render_sfx(sfx: Sfx, sample_rate: u32, wet: bool) -> Vec<f32> {
    let mut m = offline_mixer(sample_rate, 0x5eed_0000 ^ sfx.index() as u32, wet);
    m.play(sfx, 1.0, 0.0);
    let sr = sample_rate.max(8000) as f32;
    let max_frames = (sr * 10.0) as usize;
    let mut out = Vec::with_capacity((sr * 3.0) as usize * 2);
    let mut frames = 0;
    // Render whole blocks until the voice finishes.
    while frames < max_frames {
        for _ in 0..dsp::BLOCK {
            let f = m.next_frame();
            out.extend_from_slice(&f);
        }
        frames += dsp::BLOCK;
        if !m.any_sfx_active() {
            break;
        }
    }
    if wet {
        let tail = (WET_TAIL_S * sr) as usize;
        for _ in 0..tail {
            let f = m.next_frame();
            out.extend_from_slice(&f);
        }
    }
    out
}

/// Renders one sound effect offline with the same synthesis code used live.
///
/// Returns **interleaved stereo** (`[L, R, L, R, ...]`, so `len() / 2` frames) at
/// `sample_rate`, played at volume 1.0, centre pan, master volume 1.0, through the
/// master limiter. The render is *dry* (no reverb send) and ends when the sound
/// ends, so its length is the sound's real duration. Output is deterministic.
pub fn render_offline(sfx: Sfx, sample_rate: u32) -> Vec<f32> {
    render_sfx(sfx, sample_rate, false)
}

/// Like [`render_offline`] but including the reverb send and a 1.5 s reverb tail,
/// i.e. how the sound is heard in game. Interleaved stereo.
pub fn render_offline_wet(sfx: Sfx, sample_rate: u32) -> Vec<f32> {
    render_sfx(sfx, sample_rate, true)
}

/// Renders `seconds` of an ambience offline (interleaved stereo), at music volume
/// 1.0 and master volume 1.0, starting from silence with the normal 2 s fade-in.
/// `Ambience::None` renders silence. Deterministic for a given `seed`.
pub fn render_ambience_offline(a: Ambience, sample_rate: u32, seconds: f32, seed: u32) -> Vec<f32> {
    let mut m = Mixer::new(sample_rate, seed);
    m.set_volumes_immediate(1.0, 1.0);
    m.set_ambience(a);
    let frames = (sample_rate as f32 * seconds.max(0.0)) as usize;
    let mut out = Vec::with_capacity(frames * 2);
    for _ in 0..frames {
        let f = m.next_frame();
        out.extend_from_slice(&f);
    }
    out
}
