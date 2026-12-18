mod anim;
mod app;
mod audio;
mod display;
mod game;
mod head;
mod hud;
mod models;
mod render;
mod settings;
mod testmode;
mod view;

use std::path::PathBuf;

use glam::Vec3;

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn,naga=warn")).init();
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    if args.iter().any(|a| a == "--autoplay") {
        let seeds: u64 = flag("--seeds").and_then(|s| s.parse().ok()).unwrap_or(3);
        return testmode::autoplay(seeds);
    }
    if let Some(out) = flag("--shot") {
        let eyes = flag("--eyes")
            .unwrap_or_else(|| "0,40,550".into())
            .split(';')
            .filter_map(|e| {
                let v: Vec<f32> = e.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                (v.len() == 3).then(|| Vec3::new(v[0], v[1], v[2]))
            })
            .collect();
        let size = flag("--size")
            .and_then(|s| {
                let (a, b) = s.split_once('x')?;
                Some((a.parse().ok()?, b.parse().ok()?))
            })
            .unwrap_or((2048, 1330));
        return testmode::snapshot(testmode::ShotOptions {
            out: PathBuf::from(out),
            eyes,
            depth: flag("--level").and_then(|s| s.parse::<usize>().ok()).unwrap_or(1).saturating_sub(1),
            seed: flag("--seed").and_then(|s| s.parse().ok()).unwrap_or(7),
            size,
            frames: flag("--frames").and_then(|s| s.parse().ok()).unwrap_or(30),
            showcase: args.iter().any(|a| a == "--showcase"),
            hud: args.iter().any(|a| a == "--hud"),
            panels: args.iter().any(|a| a == "--panels"),
            title: args.iter().any(|a| a == "--title"),
        });
    }
    app::run()
}
