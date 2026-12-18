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
    pub hud: bool,
    pub panels: bool,
    pub title: bool,
}

fn raw_ppp(ctx: &egui::Context, ppp: f32) {
    ctx.set_pixels_per_point(ppp);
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
    if !o.title {
        game.begin();
    }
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
    let egui_ctx = egui::Context::default();
    crate::hud::style(&egui_ctx);
    let mut egui_r = egui_wgpu::Renderer::new(&device, format, egui_wgpu::RendererOptions::default());
    let mut hud = crate::hud::Hud::new();
    hud.show_inventory = o.panels;
    hud.show_character = o.panels;
    if o.hud {
        hud.message("Picked up Grimbite Runeblade  (upgrade, press I to equip)".into(), [255, 225, 90]);
        hud.banner(game.level.theme.name().into(), game.level.theme.subtitle().into());
        // Two frames so egui has fonts and layout.
        for _ in 0..2 {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(o.size.0 as f32 / 2.0, o.size.1 as f32 / 2.0))), ..Default::default() };
            raw_ppp(&egui_ctx, 2.0);
            let warm = egui_ctx.run_ui(raw, |_| {});
            for (id, deltas) in &warm.textures_delta.set {
                for delta in deltas.iter() {
                    egui_r.update_texture(&device, &queue, *id, delta);
                }
            }
        }
    }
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
        if o.hud {
            let ppp = 2.0;
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(o.size.0 as f32 / ppp, o.size.1 as f32 / ppp))),
                ..Default::default()
            };
            raw_ppp(&egui_ctx, ppp);
            let status = crate::hud::Status {
                fps: 120.0,
                tracking: true,
                source: "camera".into(),
                eye: *eye,
                camera_fps: 30.0,
                vision_ms: 5.0,
                latency_ms: 60.0,
                camera_name: "MacBook Pro Camera".into(),
                tracker_error: None,
                preview: None,
                preview_size: egui::Vec2::ZERO,
                popout_hero_mm: 0.0,
                draws: 0,
                tris: 0,
                lights: 0,
                particles: 0,
            };
            let mut settings = s.clone();
            for _ in 0..3 {
                let warm = egui_ctx.run_ui(raw.clone(), |ui| {
                    let _ = hud.ui(ui.ctx(), &game, &view, &lib, &mut settings, &status, ppp, 0.0);
                });
                for (id, deltas) in &warm.textures_delta.set {
                    for delta in deltas.iter() {
                        egui_r.update_texture(&device, &queue, *id, delta);
                    }
                }
            }
            let full = egui_ctx.run_ui(raw, |ui| {
                let _ = hud.ui(ui.ctx(), &game, &view, &lib, &mut settings, &status, ppp, 1.0 / 60.0);
            });
            let prims = egui_ctx.tessellate(full.shapes, full.pixels_per_point);
            for (id, deltas) in &full.textures_delta.set {
                for delta in deltas.iter() {
                    egui_r.update_texture(&device, &queue, *id, delta);
                }
            }
            let sd = egui_wgpu::ScreenDescriptor { size_in_pixels: [o.size.0, o.size.1], pixels_per_point: full.pixels_per_point };
            let extra = egui_r.update_buffers(&device, &queue, &mut enc, &prims, &sd);
            {
                let pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("egui"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &tview, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                let mut pass = pass.forget_lifetime();
                egui_r.render(&mut pass, &prims, &sd);
            }
            queue.submit(extra);
        }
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

pub fn autoplay(seeds: u64) -> Result<()> {
    let lib = Lib::build();
    for seed in 0..seeds {
        let t = std::time::Instant::now();
        let mut game = Game::new(seed * 7919 + 13);
        let rep = game.autoplay(&lib, 40.0);
        println!(
            "seed {seed}: min life per level {:?} · {} potions · victory={} deaths={} game time {:.1} min (sim {:.1}s) · hero level {} · {} kills · {} items · {} gold · per level {:?}",
            rep.min_hp.map(|x| (x * 100.0).round()),
            rep.potions_used,
            rep.victory,
            rep.deaths,
            rep.time / 60.0,
            t.elapsed().as_secs_f32(),
            rep.player_level,
            rep.kills,
            rep.items,
            rep.gold,
            rep.level_times.iter().map(|x| (x / 60.0 * 10.0).round() / 10.0).collect::<Vec<_>>()
        );
        for l in rep.log.iter().take(14) {
            println!("    {l}");
        }
    }
    Ok(())
}
