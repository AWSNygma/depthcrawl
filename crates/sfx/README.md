# sfx: procedural audio for Depthcrawl

Every sound effect and all ambient music is synthesised at runtime. The crate ships no audio files.

```rust
use sfx::{Ambience, Audio, Sfx};

let audio = Audio::new();            // None (and a log::warn!) if there is no output device
if let Some(a) = &audio {
    a.set_ambience(Ambience::Crypt); // ~2 s crossfade
    a.play(Sfx::Swing, 1.0, -0.3);   // volume 0..1 (a little over 1 is fine), pan -1..1
    a.set_master_volume(0.8);        // default 0.8
    a.set_music_volume(0.6);         // default 0.6, scales ambience only
}
```

`Audio` is meant to live on the main thread. Every method pushes a command onto a bounded
crossbeam channel (`try_send`, never blocks). If the queue is full the command is dropped and a
warning is logged.

Extra public items beyond the game-facing API: `Sfx::ALL`, `Ambience::ALL`,
`Audio::sample_rate()`, `Audio::channels()`, `render_offline_wet` and `render_ambience_offline`.

## Offline rendering

* `render_offline(sfx, sample_rate) -> Vec<f32>` returns **interleaved stereo** (`L R L R ...`).
  The sound plays at volume 1, centre pan and master volume 1, through the master limiter, with
  **no reverb**. The buffer ends when the sound ends, so `len() / 2 / sample_rate` is the sound's
  duration. The output is deterministic.
* `render_offline_wet(sfx, sample_rate)` is the same render with the reverb send and a 1.5 s tail.
* `render_ambience_offline(ambience, sample_rate, seconds, seed)` returns interleaved stereo at
  music volume 1 and master volume 1, including the 2 s fade-in.

## How it works

* **Patches** (`src/sfx_patches.rs`, `src/amb_patches.rs`) are static lists of layers. A layer
  is one of these sources: sine (with FM), triangle, PolyBLEP saw or square, impulse train,
  white/pink/brown noise, random crackle, or a 4-partial inharmonic "bell" (coin, glass, armour,
  bone, wood, anvil, gong). Each layer has its own exponential pitch glide, vibrato and random
  jitter, a state-variable filter sweep, a 3-band formant bank (used for grunts, roars, choir
  and wood), tanh saturation, tremolo (sine or random), an attack/hold/exponential-decay
  envelope, a start delay, a pan, and optional re-triggering with random timing, pitch and pan
  (used for coins, shards, bones, bubbles and hammering).
* **Variation.** Each trigger gets a new seed, a random pitch offset (±4–8 %, ±15 % for monster
  grunts, ±12 % for footsteps), per-layer random delays and pans, and fresh noise.
* **Voices** (`src/voice.rs`) are pre-allocated. Envelopes, glides and filter coefficients update
  once per 32-sample block. Amplitude is interpolated per sample, so nothing zippers or clicks.
* **Mixer** (`src/mixer.rs`):
  * 48 SFX voices plus 16 spare slots so stolen voices can fade out instead of clicking. The
    quietest or most-finished voice is stolen first.
  * Each patch has a per-sound cap (`max_same`); when it is reached, the oldest instance of that
    sound fades out.
  * Identical sounds triggered within 25 ms merge into the existing voice, which gets a small
    level boost. Twenty hits on the same frame become one hit.
  * The ambience has its own 48-voice pool.
  * An 8-line FDN reverb (pre-delay, input diffusion, damping) runs on a send bus. Each
    ambience glides it to its own decay and damping, for example a long, bright tail in the
    Abyss and a short, dark one in the Hellforge.
  * The master bus runs a DC blocker, then a peak limiter (−1.5 dB), then a soft clipper. The
    output never exceeds ±1.0.
* **Ambience** (`src/ambience.rs`). A continuous bed (detuned drone chord with a wandering
  low-pass, stereo wind with gusts, fire crackle) runs under randomly scheduled events. Events
  fire at random intervals around a mean and sometimes in bursts. The drone glides to a new
  voicing every 20–90 s.
  * **Title:** a generative D-minor piece at 56 BPM. Pads, a harp bass and an arpeggio play
    under a breathy lead melody that random-walks and resolves to chord tones. The chord
    progression and texture change every 4 chords.
  * **Boss:** a 138 BPM groove in E phrygian. Every 4-bar section picks new bass, kick and root
    patterns and moves the intensity up or down. It adds tom fills, brass stabs, risers and
    choir.
  * **Other themes:**
    * Crypt: a cold whistling wind, choir pads, drips, whispers, a ghostly wail and a distant
      bell.
    * Caverns: a deep sine drone, dense echoing drips, bubbles, rumbles and falling pebbles.
    * Hellforge: a saw drone built on a tritone, fire roar and crackle, distant hammering, anvil
      clangs and ominous low brass.
    * Abyss: a heavily detuned drone, a whistling high wind, whole-tone FM shimmers, whispers
      and reversed swells.
* **Device** (`src/device.rs`). The crate opens cpal's default output and uses the device's own
  rate and channel count. Mono devices get the average of L and R; channels beyond 2 get
  silence. F32, F64, I16, I32, U16, I8 and U8 sample formats are handled. The audio callback
  never allocates or locks.

## Levels

These numbers come from `cargo run --release --example render_wav` (dry, 48 kHz), where
`50ms` is the loudest 50 ms RMS window. Most sounds land between −17 and −10 dB. Impacts are
louder. Footstep (−32 dB) and UiClick (−27 dB) are quiet on purpose. At music volume 1.0 the
ambiences sit at −22 to −26 dB RMS, about 10 dB under the SFX hits, and the 0.6 default drops
them another 4.4 dB.

## Development

The root workspace may not build while the game is being written. In that case, build this
crate from a copy:

```sh
rsync -a --exclude target crates/sfx/ /tmp/sfxbuild/sfx/ && cd /tmp/sfxbuild/sfx
cargo build --release
cargo test --release
cargo clippy --all-targets
cargo run --release --example render_wav    # WAVs + level table in /tmp/sfx/
cargo run --release --example sfx_demo      # plays everything (add -- --quick)
```

Otherwise use `cargo <cmd> --manifest-path crates/sfx/Cargo.toml` from the repo root.

`Cargo.toml` has no `[workspace]` table, so the root workspace can list `crates/sfx` as a member.

The worst case (48 SFX voices saturated plus the boss music) renders at about 10× real time on
one core of an M5 Max. Typical load is far lower.
