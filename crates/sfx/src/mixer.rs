//! The audio-thread mixer: voice pools, ambience slots, reverb send bus and
//! master limiter. Everything is pre-allocated in [`Mixer::new`]; rendering
//! never allocates.

use crate::ambience::{Slot, Spawns};
use crate::dsp::{BLOCK, Master, Reverb, Rng};
use crate::patch::Patch;
use crate::sfx_patches::sfx_patch;
use crate::voice::{StartArgs, Voice};
use crate::{Ambience, Sfx};

/// Logical SFX polyphony. A few extra slots let stolen voices fade out.
pub const SFX_POLY: usize = 48;
const SFX_SLOTS: usize = SFX_POLY + 16;
const MUSIC_SLOTS: usize = 48;
const N_SLOTS: usize = 3;
/// Identical sounds triggered within this window are merged.
const RATE_LIMIT_S: f32 = 0.025;
/// Overall ambience level relative to SFX (before the user music volume).
const MUSIC_LEVEL: f32 = 0.4;
/// Crossfade time between ambiences.
const XFADE_S: f32 = 2.0;

#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    Play { sfx: Sfx, volume: f32, pan: f32 },
    Ambience(Ambience),
    Master(f32),
    Music(f32),
}

pub struct Mixer {
    sr: f32,
    rng: Rng,
    sfx: Vec<Voice>,
    music: Vec<Voice>,
    slots: [Slot; N_SLOTS],
    current: Option<usize>,
    spawns: Spawns,
    reverb: Reverb,
    master: Master,
    master_vol: f32,
    master_target: f32,
    music_vol: f32,
    music_target: f32,
    clock: u64,
    last_trig: [u64; Sfx::ALL.len()],
    out: [[f32; 2]; BLOCK],
    pos: usize,
    /// When false, SFX do not feed the reverb (dry offline renders).
    pub sfx_reverb: bool,
    pub music_enabled: bool,
}

impl Mixer {
    pub fn new(sample_rate: u32, seed: u32) -> Self {
        let sr = sample_rate.max(8000) as f32;
        let mut reverb = Reverb::new(sr);
        reverb.set_target(2.0, 0.5);
        reverb.snap();
        Mixer {
            sr,
            rng: Rng::new(seed),
            sfx: (0..SFX_SLOTS).map(|_| Voice::idle()).collect(),
            music: (0..MUSIC_SLOTS).map(|_| Voice::idle()).collect(),
            slots: [Slot::empty(), Slot::empty(), Slot::empty()],
            current: None,
            spawns: Spawns::new(),
            reverb,
            master: Master::new(sr),
            master_vol: 0.8,
            master_target: 0.8,
            music_vol: 0.6,
            music_target: 0.6,
            clock: 0,
            last_trig: [0; Sfx::ALL.len()],
            out: [[0.0; 2]; BLOCK],
            pos: BLOCK,
            sfx_reverb: true,
            music_enabled: true,
        }
    }

    pub fn set_volumes_immediate(&mut self, master: f32, music: f32) {
        self.master_vol = master;
        self.master_target = master;
        self.music_vol = music;
        self.music_target = music;
    }

    pub fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Play { sfx, volume, pan } => self.play(sfx, volume, pan),
            Cmd::Ambience(a) => self.set_ambience(a),
            Cmd::Master(v) => self.master_target = v.clamp(0.0, 1.0),
            Cmd::Music(v) => self.music_target = v.clamp(0.0, 1.0),
        }
    }

    /// Number of SFX voices currently sounding (not counting fade-outs).
    pub fn active_sfx(&self) -> usize {
        self.sfx.iter().filter(|v| v.active && !v.fading).count()
    }

    pub fn any_sfx_active(&self) -> bool {
        self.sfx.iter().any(|v| v.active)
    }

    pub fn play(&mut self, sfx: Sfx, volume: f32, pan: f32) {
        let volume = if volume.is_finite() { volume.clamp(0.0, 2.0) } else { return };
        let pan = if pan.is_finite() { pan.clamp(-1.0, 1.0) } else { 0.0 };
        if volume <= 0.0 {
            return;
        }
        let idx = sfx.index();
        let tag = idx as u16;
        let patch = sfx_patch(sfx);
        let window = (RATE_LIMIT_S * self.sr) as u64;

        // Rate limit: merge into the newest voice of the same sound.
        if self.last_trig[idx] > 0 && self.clock.saturating_sub(self.last_trig[idx]) < window
            && let Some(v) = self.sfx.iter_mut().filter(|v| v.active && !v.fading && v.tag == tag).max_by_key(|v| v.born) {
                v.boost(volume);
                return;
            }
        self.last_trig[idx] = self.clock.max(1);

        // Per-sound cap: fade the oldest instance.
        let same = self.sfx.iter().filter(|v| v.active && !v.fading && v.tag == tag).count();
        if same >= patch.max_same as usize
            && let Some(v) = self.sfx.iter_mut().filter(|v| v.active && !v.fading && v.tag == tag).min_by_key(|v| v.born) {
                v.fade_out();
            }
        // Global polyphony: fade the least important voice.
        if self.active_sfx() >= SFX_POLY
            && let Some(v) = self
                .sfx
                .iter_mut()
                .filter(|v| v.active && !v.fading)
                .min_by(|a, b| a.priority().total_cmp(&b.priority()))
            {
                v.fade_out();
            }
        let slot = match self.sfx.iter().position(|v| !v.active) {
            Some(i) => i,
            None => {
                // Everything busy (many fade-outs): hard-reuse the quietest.
                let mut best = 0;
                let mut best_p = f32::MAX;
                for (i, v) in self.sfx.iter().enumerate() {
                    let p = v.priority() + if v.fading { 0.0 } else { 10.0 };
                    if p < best_p {
                        best_p = p;
                        best = i;
                    }
                }
                best
            }
        };
        let seed = self.rng.next_u32();
        let args = StartArgs { tag, group: 0, volume, pan, pitch: 1.0, len_scale: 1.0, seed, now: self.clock };
        self.sfx[slot].start(patch, &args, self.sr);
    }

    pub fn set_ambience(&mut self, a: Ambience) {
        if let Some(c) = self.current {
            if self.slots[c].amb == a {
                return;
            }
            self.slots[c].target = 0.0;
        } else if a == Ambience::None {
            return;
        }
        self.current = None;
        if a == Ambience::None {
            self.reverb.set_target(2.0, 0.5);
            return;
        }
        // Reuse the quietest slot.
        let mut best = 0;
        for i in 0..N_SLOTS {
            if !self.slots[i].is_active() {
                best = i;
                break;
            }
            if self.slots[i].gain < self.slots[best].gain {
                best = i;
            }
        }
        // Kill any music voices still owned by that slot.
        for v in self.music.iter_mut() {
            if v.group as usize == best + 1 {
                v.active = false;
            }
        }
        let seed = self.rng.next_u32();
        self.slots[best].start(a, seed, self.sr);
        self.slots[best].target = 1.0;
        if let Some(th) = self.slots[best].theme() {
            self.reverb.set_target(th.reverb.0, th.reverb.1);
        }
        self.current = Some(best);
    }

    fn spawn_music(&mut self, patch: &'static Patch, group: u8, vol: f32, pan: f32, pitch: f32, len: f32) {
        let slot = match self.music.iter().position(|v| !v.active) {
            Some(i) => i,
            None => {
                let mut best = 0;
                let mut best_p = f32::MAX;
                for (i, v) in self.music.iter().enumerate() {
                    let p = v.priority();
                    if p < best_p {
                        best_p = p;
                        best = i;
                    }
                }
                best
            }
        };
        let seed = self.rng.next_u32();
        let args = StartArgs { tag: u16::MAX, group, volume: vol, pan, pitch, len_scale: len, seed, now: self.clock };
        self.music[slot].start(patch, &args, self.sr);
    }

    #[allow(clippy::needless_range_loop)] // parallel per-channel/partial arrays read clearer indexed
    fn render_block(&mut self) {
        let sr = self.sr;
        let dt = BLOCK as f32 / sr;
        let mut dry_l = [0.0f32; BLOCK];
        let mut dry_r = [0.0f32; BLOCK];
        let mut send_l = [0.0f32; BLOCK];
        let mut send_r = [0.0f32; BLOCK];

        // ---- SFX
        for v in self.sfx.iter_mut() {
            if !v.active {
                continue;
            }
            let mut tl = [0.0f32; BLOCK];
            let mut tr = [0.0f32; BLOCK];
            v.render(sr, &mut tl, &mut tr);
            let s = if self.sfx_reverb { v.patch.send } else { 0.0 };
            for k in 0..BLOCK {
                dry_l[k] += tl[k];
                dry_r[k] += tr[k];
                send_l[k] += tl[k] * s;
                send_r[k] += tr[k] * s;
            }
        }

        // ---- Ambience
        let m0 = self.music_vol;
        self.music_vol += (self.music_target - self.music_vol) * 0.02;
        let master0 = self.master_vol;
        self.master_vol += (self.master_target - self.master_vol) * 0.02;
        if self.music_enabled {
            let step = dt / XFADE_S;
            let mut slot_gain = [0.0f32; N_SLOTS];
            for (i, s) in self.slots.iter_mut().enumerate() {
                if !s.is_active() {
                    continue;
                }
                if s.gain < s.target {
                    s.gain = (s.gain + step).min(s.target);
                } else if s.gain > s.target {
                    s.gain = (s.gain - step).max(s.target);
                }
                if s.gain <= 0.0 && s.target <= 0.0 {
                    s.stop();
                    continue;
                }
                // equal-power-ish crossfade curve
                slot_gain[i] = s.gain * s.gain * (3.0 - 2.0 * s.gain);
            }
            let ms = MUSIC_LEVEL * 0.5 * (m0 + self.music_vol);
            let mut mus_l = [0.0f32; BLOCK];
            let mut mus_r = [0.0f32; BLOCK];
            let mut msend_l = [0.0f32; BLOCK];
            let mut msend_r = [0.0f32; BLOCK];
            for i in 0..N_SLOTS {
                if !self.slots[i].is_active() {
                    continue;
                }
                self.spawns.n = 0;
                self.slots[i].control(dt, sr, &mut self.spawns);
                for k in 0..self.spawns.n {
                    let s = self.spawns.get(k);
                    self.spawn_music(s.patch, i as u8 + 1, s.vol, s.pan, s.pitch, s.len);
                }
                let mut bl = [0.0f32; BLOCK];
                let mut br = [0.0f32; BLOCK];
                self.slots[i].render_bed(sr, &mut bl, &mut br);
                let g = slot_gain[i];
                let bs = self.slots[i].theme().map(|t| t.bed_send).unwrap_or(0.0);
                for k in 0..BLOCK {
                    mus_l[k] += bl[k] * g;
                    mus_r[k] += br[k] * g;
                    msend_l[k] += bl[k] * g * bs;
                    msend_r[k] += br[k] * g * bs;
                }
            }
            for v in self.music.iter_mut() {
                if !v.active {
                    continue;
                }
                let gi = v.group as usize;
                if gi == 0 || gi > N_SLOTS || !self.slots[gi - 1].is_active() {
                    v.active = false;
                    continue;
                }
                let g = slot_gain[gi - 1];
                let mut tl = [0.0f32; BLOCK];
                let mut tr = [0.0f32; BLOCK];
                v.render(sr, &mut tl, &mut tr);
                let s = v.patch.send;
                for k in 0..BLOCK {
                    mus_l[k] += tl[k] * g;
                    mus_r[k] += tr[k] * g;
                    msend_l[k] += tl[k] * g * s;
                    msend_r[k] += tr[k] * g * s;
                }
            }
            for k in 0..BLOCK {
                dry_l[k] += mus_l[k] * ms;
                dry_r[k] += mus_r[k] * ms;
                send_l[k] += msend_l[k] * ms;
                send_r[k] += msend_r[k] * ms;
            }
        }

        // ---- Reverb + master
        self.reverb.control(dt);
        let minc = (self.master_vol - master0) / BLOCK as f32;
        let mut mv = master0;
        for k in 0..BLOCK {
            mv += minc;
            let (wl, wr) = self.reverb.process(send_l[k], send_r[k]);
            let l = (dry_l[k] + wl) * mv;
            let r = (dry_r[k] + wr) * mv;
            let (l, r) = self.master.process(l, r);
            self.out[k] = [l, r];
        }
        self.clock += BLOCK as u64;
    }

    /// Next stereo frame.
    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        if self.pos >= BLOCK {
            self.render_block();
            self.pos = 0;
        }
        let f = self.out[self.pos];
        self.pos += 1;
        f
    }
}
