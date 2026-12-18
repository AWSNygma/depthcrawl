//! Offline render checks for every sound and ambience.

use sfx::{Ambience, Sfx};

const SR: u32 = 48_000;

fn stats(buf: &[f32]) -> (f32, f32, bool) {
    let finite = buf.iter().all(|x| x.is_finite());
    let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let rms = (buf.iter().map(|x| x * x).sum::<f32>() / buf.len().max(1) as f32).sqrt();
    (peak, rms, finite)
}

fn max_secs(s: Sfx) -> f32 {
    match s {
        Sfx::Footstep | Sfx::UiClick => 0.3,
        Sfx::Swing | Sfx::Hit | Sfx::Leap | Sfx::Pickup | Sfx::Error | Sfx::EnemyHurt | Sfx::PlayerHurt | Sfx::EnemyShoot => 0.6,
        Sfx::Meteor | Sfx::BossRoar | Sfx::Victory => 4.0,
        _ => 3.0,
    }
}

#[test]
fn every_sfx_renders_audible_finite_and_limited() {
    for s in Sfx::ALL {
        let buf = sfx::render_offline(s, SR);
        assert_eq!(buf.len() % 2, 0, "{s:?}: interleaved stereo");
        let secs = buf.len() as f32 / 2.0 / SR as f32;
        let (peak, rms, finite) = stats(&buf);
        assert!(finite, "{s:?}: non-finite samples");
        assert!(peak <= 1.0, "{s:?}: peak {peak}");
        assert!(peak > 0.01, "{s:?}: silent (peak {peak})");
        assert!(rms > 1e-3, "{s:?}: too quiet (rms {rms})");
        assert!(secs > 0.02 && secs < max_secs(s), "{s:?}: duration {secs:.3}s");
    }
}

#[test]
fn durations_match_the_design() {
    let secs = |s| sfx::render_offline(s, SR).len() as f32 / 2.0 / SR as f32;
    assert!(secs(Sfx::Footstep) < 0.3);
    let meteor = secs(Sfx::Meteor);
    assert!((1.2..4.0).contains(&meteor), "meteor {meteor}");
    let roar = secs(Sfx::BossRoar);
    assert!((1.5..4.0).contains(&roar), "roar {roar}");
    let victory = secs(Sfx::Victory);
    assert!((2.5..4.0).contains(&victory), "victory {victory}");
    let death = secs(Sfx::Death);
    assert!((1.5..3.0).contains(&death), "death {death}");
}

#[test]
fn quiet_sounds_are_quieter() {
    let peak = |s| stats(&sfx::render_offline(s, SR)).0;
    assert!(peak(Sfx::Footstep) < 0.5 * peak(Sfx::Hit));
    assert!(peak(Sfx::UiClick) < peak(Sfx::Hit));
}

#[test]
fn wet_renders_are_finite_and_limited() {
    for s in Sfx::ALL {
        let buf = sfx::render_offline_wet(s, SR);
        let (peak, _, finite) = stats(&buf);
        assert!(finite && peak <= 1.0, "{s:?}: peak {peak}");
    }
}

#[test]
fn offline_render_is_deterministic_and_rate_independent() {
    assert_eq!(sfx::render_offline(Sfx::Gold, SR), sfx::render_offline(Sfx::Gold, SR));
    for sr in [22_050, 44_100, 96_000] {
        let buf = sfx::render_offline(Sfx::Explosion, sr);
        let (peak, _, finite) = stats(&buf);
        assert!(finite && peak <= 1.0 && peak > 0.01, "{sr} Hz: peak {peak}");
        let secs = buf.len() as f32 / 2.0 / sr as f32;
        assert!((1.2..2.0).contains(&secs), "{sr} Hz: {secs}");
    }
}

#[test]
fn every_ambience_renders_audible_and_finite_for_10s() {
    for a in Ambience::ALL {
        let buf = sfx::render_ambience_offline(a, SR, 10.0, 42);
        assert_eq!(buf.len(), SR as usize * 10 * 2);
        let (peak, rms, finite) = stats(&buf);
        assert!(finite, "{a:?}: non-finite");
        assert!(peak <= 1.0, "{a:?}: peak {peak}");
        if a == Ambience::None {
            assert!(peak < 1e-6, "None should be silent (peak {peak})");
        } else {
            // Ignore the 2 s fade-in when checking it is audible.
            let (_, rms_tail, _) = stats(&buf[SR as usize * 4..]);
            assert!(rms_tail > 1e-3, "{a:?}: too quiet (rms {rms}, tail {rms_tail})");
            // and well below a typical sound effect
            assert!(rms_tail < 0.2, "{a:?}: too loud (rms {rms_tail})");
        }
    }
}

#[test]
fn ambiences_are_distinct() {
    // Crude spectral fingerprint: energy in low / mid / high bands via one-pole splits.
    let fp = |a| {
        let buf = sfx::render_ambience_offline(a, SR, 10.0, 7);
        let (mut lp1, mut lp2) = (0.0f32, 0.0f32);
        let (mut lo, mut mid, mut hi) = (0.0f64, 0.0f64, 0.0f64);
        for f in buf.chunks(2).skip(SR as usize * 3) {
            let x = 0.5 * (f[0] + f[1]);
            lp1 += (x - lp1) * 0.02; // ~150 Hz
            lp2 += (x - lp2) * 0.25; // ~2 kHz
            lo += (lp1 * lp1) as f64;
            mid += ((lp2 - lp1) * (lp2 - lp1)) as f64;
            hi += ((x - lp2) * (x - lp2)) as f64;
        }
        let t = lo + mid + hi;
        [lo / t, mid / t, hi / t]
    };
    let themes = [Ambience::Title, Ambience::Crypt, Ambience::Caverns, Ambience::Hellforge, Ambience::Abyss, Ambience::Boss];
    let fps: Vec<[f64; 3]> = themes.iter().map(|&a| fp(a)).collect();
    for i in 0..fps.len() {
        for j in i + 1..fps.len() {
            let d: f64 = (0..3).map(|k| (fps[i][k] - fps[j][k]).abs()).sum();
            assert!(d > 0.01, "{:?} and {:?} look identical: {:?} {:?}", themes[i], themes[j], fps[i], fps[j]);
        }
    }
}
