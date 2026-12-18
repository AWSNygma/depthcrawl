//! Headless rendering for verification: renders a level from given eye positions to PNGs.

use std::path::PathBuf;

use anyhow::Result;
use glam::{Vec2, Vec3};

use crate::display::MmRect;
use crate::game::draw::{build_statics, draw, scene_params};
use crate::game::{Game, Input};
use crate::models::Lib;
use crate::render::{DrawList, PostParams, Renderer};
use crate::settings::Settings;
use crate::view::{Rig, View};

pub struct ShotOptions {
    pub out: PathBuf,
    pub eyes: Vec<Vec3>,
    pub depth: usize,
    pub seed: u64,
    pub size: (u32, u32),
    pub frames: u32,
    pub showcase: bool,
}

pub fn snapshot(o: ShotOptions) -> Result<()> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let (_adapter, device, queue) = pollster::block_on(crate::app::gpu(&instance, None))?;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let t0 = std::time::Instant::now();
    let lib = Lib::build();
    let tris: usize = lib.meshes.iter().map(|m| m.indices.len() / 3).sum();
    println!("model library: {} meshes, {} triangles, {} characters, built in {:.0} ms", lib.meshes.len(), tris, lib.skins.len(), t0.elapsed().as_secs_f32() * 1000.0);
    let mut renderer = Renderer::new(&device, &queue, format, &lib.meshes);
    let mut game = Game::new(o.seed);
    game.begin();
    if o.depth > 0 {
        game.goto_level(o.depth);
    }
    if o.showcase {
        game.showcase();
    }
    let input = Input { toward_viewer: Vec3::new(0.0, 0.85, 0.5), ..Default::default() };
    let t1 = std::time::Instant::now();
    for _ in 0..o.frames {
        game.update(1.0 / 60.0, &input, &lib);
    }
    println!("simulated {} frames in {:.1} ms ({} monsters, {} particles)", o.frames, t1.elapsed().as_secs_f32() * 1000.0, game.monsters.len(), game.particles.list.len());
    let statics = build_statics(&game.level, &lib);
    let s = Settings::default();
    let geom = crate::display::builtin_display();
    let win = MmRect { x0: -geom.width_mm / 2.0, y0: -geom.height_mm / 2.0, x1: geom.width_mm / 2.0, y1: geom.height_mm / 2.0 };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shot"),
        size: wgpu::Extent3d { width: o.size.0, height: o.size.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let tview = tex.create_view(&Default::default());
    let mut list = DrawList::default();
    for (k, eye) in o.eyes.iter().enumerate() {
        let rig = Rig {
            yaw: s.yaw_deg.to_radians(),
            pitch: s.pitch_deg.to_radians(),
            mm_per_m: s.zoom,
            depth_scale: s.depth,
            plane_height: s.plane_height,
            focus: game.player.pos,
            screen_offset: Vec2::new(0.0, -win.height() * 0.04),
        };
        let view = View::new(rig, win, *eye, o.size);
        let time = game.time;
        list.clear();
        draw(&game, &lib, &statics, &mut list, game.player.pos, time);
        let scene = scene_params(&game, time, s.shadows);
        let post = PostParams { bloom: s.bloom, exposure: s.exposure, edge_fade: s.edge_fade, flash: [0.0; 4], fade: 0.0, desaturate: 0.0, threshold: 1.0, vignette: 0.55 };
        let t2 = std::time::Instant::now();
        let mut enc = device.create_command_encoder(&Default::default());
        renderer.render(&mut enc, &tview, o.size, &view, &mut list, &scene, &post);
        queue.submit([enc.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely()).ok();
        let gpu_ms = t2.elapsed().as_secs_f32() * 1000.0;
        let px = read(&device, &queue, &tex, o.size.0, o.size.1);
        let path = if o.eyes.len() == 1 { o.out.clone() } else { o.out.with_file_name(format!("{}_{k}.png", o.out.file_stem().unwrap().to_string_lossy())) };
        save_png(&path, o.size.0, o.size.1, &px)?;
        let st = renderer.stats;
        let feet = view.project(game.player.pos).unwrap_or_default();
        let head = view.project(game.player.pos + Vec3::Y * 1.85).unwrap_or_default();
        println!("  feet at px {:.0},{:.0}  head at px {:.0},{:.0}", feet.x, feet.y, head.x, head.y);
        println!(
            "eye ({:+.0}, {:+.0}, {:.0}) mm -> {} · {} draws, {:.2}M tris, {} lights, {} particles, {:.1} ms · hero head {:+.0} mm from glass",
            eye.x,
            eye.y,
            eye.z,
            path.display(),
            st.draws,
            st.triangles as f64 / 1e6,
            st.lights,
            st.particles,
            gpu_ms,
            view.popout_mm(game.player.pos + Vec3::Y * 1.85)
        );
    }
    Ok(())
}

fn read(device: &wgpu::Device, queue: &wgpu::Queue, tex: &wgpu::Texture, w: u32, h: u32) -> Vec<u8> {
    let row = (w * 4).div_ceil(256) * 256;
    let buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("readback"), size: (row * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut enc = device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    queue.submit([enc.finish()]);
    let slice = buf.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).ok();
    let data = slice.get_mapped_range().expect("mapped range");
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        out.extend_from_slice(&data[(y * row) as usize..(y * row + w * 4) as usize]);
    }
    drop(data);
    buf.unmap();
    out
}

fn save_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) -> Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let f = std::fs::File::create(path)?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut wr = enc.write_header()?;
    wr.write_image_data(rgba)?;
    Ok(())
}
