//! Renders every Sfx (with reverb tail, as heard in game) and 20 s of every
//! ambience to WAV files in /tmp/sfx/, then reads the files back and prints a
//! level table.
//!
//! Run: cargo run --release --example render_wav [-- --dry]

use std::path::{Path, PathBuf};

use sfx::{Ambience, Sfx};

const SR: u32 = 48_000;
const AMB_SECONDS: f32 = 20.0;

fn write_wav(path: &Path, data: &[f32]) {
    let spec = hound::WavSpec { channels: 2, sample_rate: SR, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec).expect("create wav");
    for &x in data {
        w.write_sample((x.clamp(-1.0, 1.0) * 32767.0).round() as i16).expect("write sample");
    }
    w.finalize().expect("finalize wav");
}

struct Levels {
    secs: f32,
    peak: f32,
    rms: f32,
    /// Loudest 50 ms window (RMS), a rough "how loud does it hit" measure.
    st_rms: f32,
}

fn read_levels(path: &Path) -> Levels {
    let mut r = hound::WavReader::open(path).expect("open wav");
    let ch = r.spec().channels as usize;
    let s: Vec<f32> = r.samples::<i16>().map(|x| x.expect("sample") as f32 / 32768.0).collect();
    let frames = s.len() / ch;
    let mono: Vec<f32> = s.chunks(ch).map(|f| f.iter().map(|x| x * x).sum::<f32>() / ch as f32).collect();
    let peak = s.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let rms = (mono.iter().sum::<f32>() / frames.max(1) as f32).sqrt();
    let win = (SR as usize / 20).min(frames.max(1));
    let mut acc: f32 = mono[..win].iter().sum();
    let mut best = acc;
    for i in win..frames {
        acc += mono[i] - mono[i - win];
        best = best.max(acc);
    }
    Levels { secs: frames as f32 / SR as f32, peak, rms, st_rms: (best.max(0.0) / win as f32).sqrt() }
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

fn main() {
    let dry = std::env::args().any(|a| a == "--dry");
    let dir = PathBuf::from("/tmp/sfx");
    std::fs::create_dir_all(&dir).expect("create /tmp/sfx");

    println!("{:<12} {:>7} {:>7} {:>9} {:>9} {:>10}", "sound", "dry s", "file s", "peak dB", "rms dB", "50ms dB");
    println!("{}", "-".repeat(60));
    let mut st = Vec::new();
    for s in Sfx::ALL {
        let dry_len = sfx::render_offline(s, SR).len() as f32 / 2.0 / SR as f32;
        let data = if dry { sfx::render_offline(s, SR) } else { sfx::render_offline_wet(s, SR) };
        let path = dir.join(format!("sfx_{s:?}.wav"));
        write_wav(&path, &data);
        let l = read_levels(&path);
        if !matches!(s, Sfx::Footstep | Sfx::UiClick) {
            st.push(db(l.st_rms));
        }
        println!("{:<12} {:>7.2} {:>7.2} {:>9.1} {:>9.1} {:>10.1}", format!("{s:?}"), dry_len, l.secs, db(l.peak), db(l.rms), db(l.st_rms));
    }
    let (lo, hi) = st.iter().fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
    println!("{}", "-".repeat(60));
    println!("50 ms loudness spread (excluding Footstep/UiClick): {lo:.1} .. {hi:.1} dB ({:.1} dB)", hi - lo);
    println!();
    println!("{:<12} {:>7} {:>9} {:>9} {:>10}", "ambience", "secs", "peak dB", "rms dB", "50ms dB");
    println!("{}", "-".repeat(52));
    for a in Ambience::ALL {
        if a == Ambience::None {
            continue;
        }
        let data = sfx::render_ambience_offline(a, SR, AMB_SECONDS, 1);
        let path = dir.join(format!("amb_{a:?}.wav"));
        write_wav(&path, &data);
        let l = read_levels(&path);
        println!("{:<12} {:>7.1} {:>9.1} {:>9.1} {:>10.1}", format!("{a:?}"), l.secs, db(l.peak), db(l.rms), db(l.st_rms));
    }
    println!("\nWrote WAVs to {}", dir.display());
}
