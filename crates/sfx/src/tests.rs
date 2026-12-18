//! Internal tests that need access to the mixer (polyphony, rate limiting,
//! variation, long-run stability).

use crate::mixer::{Cmd, Mixer, SFX_POLY};
use crate::{Ambience, Sfx};

const SR: u32 = 48_000;

fn run(m: &mut Mixer, seconds: f32) -> (f32, bool) {
    let mut peak = 0.0f32;
    let mut finite = true;
    for _ in 0..(seconds * SR as f32) as usize {
        let [l, r] = m.next_frame();
        finite &= l.is_finite() && r.is_finite();
        peak = peak.max(l.abs()).max(r.abs());
    }
    (peak, finite)
}

#[test]
fn polyphony_is_capped_and_master_never_clips() {
    let mut m = Mixer::new(SR, 1);
    m.set_volumes_immediate(1.0, 1.0);
    // 200 triggers spread over 100 ms of the loudest sounds at full volume.
    for i in 0..200 {
        let s = Sfx::ALL[i % Sfx::ALL.len()];
        m.handle(Cmd::Play { sfx: s, volume: 1.5, pan: (i as f32 * 0.37).sin() });
        if i % 20 == 0 {
            run(&mut m, 0.01);
        }
        assert!(m.active_sfx() <= SFX_POLY, "active {}", m.active_sfx());
    }
    let (peak, finite) = run(&mut m, 4.0);
    assert!(finite);
    assert!(peak <= 1.0, "peak {peak}");
}

#[test]
fn identical_triggers_within_25ms_are_merged() {
    let mut m = Mixer::new(SR, 2);
    for _ in 0..20 {
        m.play(Sfx::Hit, 1.0, 0.0);
    }
    assert_eq!(m.active_sfx(), 1, "20 simultaneous hits should merge into one voice");
    run(&mut m, 0.03);
    m.play(Sfx::Hit, 1.0, 0.0);
    assert_eq!(m.active_sfx(), 2, "a hit 30 ms later is a new voice");
    // Per-sound cap (max_same) keeps rapid repeats bounded.
    for _ in 0..30 {
        run(&mut m, 0.03);
        m.play(Sfx::Hit, 1.0, 0.0);
    }
    assert!(m.active_sfx() <= 6, "active {}", m.active_sfx());
}

#[test]
fn each_trigger_sounds_different() {
    let render = |seed| {
        let mut m = Mixer::new(SR, seed);
        m.set_volumes_immediate(1.0, 1.0);
        m.play(Sfx::Swing, 1.0, 0.0);
        (0..SR as usize / 4).map(|_| m.next_frame()[0]).collect::<Vec<f32>>()
    };
    let a = render(10);
    let b = render(11);
    let diff: f32 = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum();
    assert!(diff > 1.0, "renders with different seeds should differ (diff {diff})");
}

#[test]
fn ambience_crossfades_and_runs_stably() {
    let mut m = Mixer::new(SR, 3);
    m.set_volumes_immediate(1.0, 1.0);
    for a in Ambience::ALL.iter().chain([Ambience::Boss, Ambience::Title, Ambience::Crypt].iter()) {
        m.set_ambience(*a);
        // Change again mid-crossfade sometimes.
        let (p, f) = run(&mut m, 1.0);
        assert!(f && p <= 1.0);
        m.play(Sfx::Explosion, 1.0, 0.0);
        let (p, f) = run(&mut m, 6.0);
        assert!(f && p <= 1.0, "{a:?}: peak {p}");
    }
    // Long run of the busiest theme with combat on top.
    m.set_ambience(Ambience::Boss);
    for i in 0..120 {
        m.play(Sfx::ALL[i % Sfx::ALL.len()], 0.8, 0.0);
        let (p, f) = run(&mut m, 0.5);
        assert!(f && p <= 1.0);
    }
    // Fading to None ends in silence.
    m.set_ambience(Ambience::None);
    run(&mut m, 8.0);
    let (p, f) = run(&mut m, 0.5);
    assert!(f && p < 1e-3, "after Ambience::None and sfx tails: peak {p}");
}

#[test]
fn master_and_music_volume_apply() {
    let level = |master: f32, music: f32| {
        let mut m = Mixer::new(SR, 4);
        m.set_volumes_immediate(master, music);
        m.set_ambience(Ambience::Crypt);
        let mut acc = 0.0f64;
        for _ in 0..SR as usize * 6 {
            let [l, r] = m.next_frame();
            acc += (l * l + r * r) as f64;
        }
        acc
    };
    let full = level(1.0, 1.0);
    assert!(level(1.0, 0.0) < full * 1e-6);
    assert!(level(0.0, 1.0) < full * 1e-6);
    let half = level(1.0, 0.5);
    assert!(half < full * 0.5 && half > full * 0.1);
}

#[test]
fn worst_case_renders_much_faster_than_realtime() {
    let mut m = Mixer::new(SR, 5);
    m.set_ambience(Ambience::Boss);
    let start = std::time::Instant::now();
    let secs = 10.0;
    let mut t = 0.0;
    while t < secs {
        // keep the pool saturated
        for s in Sfx::ALL {
            m.handle(Cmd::Play { sfx: s, volume: 0.5, pan: 0.0 });
        }
        assert!(m.active_sfx() <= SFX_POLY);
        run(&mut m, 0.05);
        t += 0.05;
    }
    let el = start.elapsed().as_secs_f32();
    let factor = secs / el;
    println!("worst case: {factor:.1}x realtime ({} sfx voices)", m.active_sfx());
    if !cfg!(debug_assertions) {
        assert!(factor > 4.0, "only {factor:.1}x realtime");
    }
}
