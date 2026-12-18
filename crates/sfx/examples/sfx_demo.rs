//! Plays every Sfx in turn with a label, then each Ambience for ~8 s.
//!
//! Run: cargo run --release --example sfx_demo [-- --quick]
//! `--quick` shortens the ambience section to 1.5 s per theme.

use std::thread::sleep;
use std::time::Duration;

use sfx::{Ambience, Audio, Sfx};

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let quick = std::env::args().any(|a| a == "--quick");
    let Some(audio) = Audio::new() else {
        eprintln!("no audio device available");
        std::process::exit(1);
    };
    println!("audio open: {} Hz, {} channels", audio.sample_rate(), audio.channels());

    for (i, s) in Sfx::ALL.iter().enumerate() {
        let pan = [-0.6, 0.0, 0.6][i % 3];
        println!("{:>2}/{}  {s:?}  (pan {pan:+.1})", i + 1, Sfx::ALL.len());
        audio.play(*s, 1.0, pan);
        let wait: f32 = match s {
            Sfx::Meteor | Sfx::BossRoar | Sfx::Stairs | Sfx::Death => 2.6,
            Sfx::Victory => 3.6,
            Sfx::LevelUp | Sfx::Explosion => 1.8,
            Sfx::Footstep => {
                // a short walk
                for k in 0..5 {
                    sleep(Duration::from_millis(330));
                    audio.play(Sfx::Footstep, 1.0, if k % 2 == 0 { -0.2 } else { 0.2 });
                }
                0.5
            }
            _ => 1.1,
        };
        sleep(Duration::from_secs_f32(if quick { wait.min(0.6) } else { wait }));
    }

    println!("stress: 20 simultaneous hits (should merge, not clip)");
    for _ in 0..20 {
        audio.play(Sfx::Hit, 1.0, 0.0);
    }
    sleep(Duration::from_millis(800));

    let secs = if quick { 1.5 } else { 8.0 };
    for a in Ambience::ALL.iter().skip(1) {
        println!("ambience: {a:?}");
        audio.set_ambience(*a);
        sleep(Duration::from_secs_f32(secs));
    }
    println!("ambience: None (fade out)");
    audio.set_ambience(Ambience::None);
    sleep(Duration::from_secs_f32(2.5));
}
