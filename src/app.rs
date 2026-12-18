//! Window, GPU, eye tracking, input and the per-frame loop.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use crossbeam_channel::{Receiver, unbounded};
use glam::{Vec2, Vec3};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Fullscreen, Window, WindowId};

use crate::audio::{Audio, Sfx};
use crate::display::{DisplayGeom, MmRect};
use crate::game::draw::{Static, build_statics, draw, scene_params};
use crate::game::{Event, Game, GameState, Input};
use crate::head::{self, HeadTracker, Observation, Source};
use crate::hud::{Hud, Status, UiAction};
use crate::models::Lib;
use crate::render::{DrawList, PostParams, Renderer};
use crate::settings::Settings;
use crate::view::{Rig, View};

pub async fn gpu(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'_>>) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue)> {
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: surface,
            apply_limit_buckets: false,
        })
        .await?;
    let mut limits = wgpu::Limits::default();
    let al = adapter.limits();
    limits.max_texture_dimension_2d = al.max_texture_dimension_2d;
    limits.max_buffer_size = al.max_buffer_size;
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("depthcrawl"),
            required_features: wgpu::Features::empty(),
            required_limits: limits,
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        })
        .await?;
    device.on_uncaptured_error(Arc::new(|e| log::error!("wgpu error: {e}")));
    log::info!("gpu: {}", adapter.get_info().name);
    Ok((adapter, device, queue))
}

pub fn run() -> Result<()> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App { state: None };
    event_loop.run_app(&mut app)?;
    Ok(())
}

struct App {
    state: Option<State>,
}

enum Tracker {
    Starting(Receiver<Result<facetrack::FaceTracker, String>>),
    Running(facetrack::FaceTracker),
    Failed(String),
    Off,
}

#[derive(Default)]
struct Buttons {
    lmb: bool,
    rmb: bool,
    lmb_pressed: bool,
    rmb_pressed: bool,
    skill: [bool; 5],
    potion_hp: bool,
    potion_mana: bool,
}

struct State {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
    camera_tex: Option<egui::TextureHandle>,
    camera_tex_at: Instant,

    lib: Lib,
    game: Game,
    statics: Vec<Static>,
    statics_key: usize,
    list: DrawList,
    hud: Hud,
    audio: Option<Audio>,
    ambience: Option<crate::audio::Ambience>,

    display: DisplayGeom,
    head: HeadTracker,
    tracker: Tracker,
    camera: Option<facetrack::CameraInfo>,
    seat_samples: Vec<Vec3>,
    seat_calibrated: bool,
    last_raw_eye: Option<Vec3>,

    settings: Settings,
    modifiers: ModifiersState,
    cursor: Option<(f32, f32)>,
    buttons: Buttons,
    last: Instant,
    start: Instant,
    frame_times: std::collections::VecDeque<Instant>,
    focus: Vec3,
    shake: f32,
    quit: bool,
    last_view: Option<View>,
    last_log: Instant,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        match State::new(event_loop) {
            Ok(s) => self.state = Some(s),
            Err(e) => {
                log::error!("startup failed: {e:#}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(s) = self.state.as_mut() else { return };
        let resp = s.egui_state.on_window_event(&s.window, &event);
        match &event {
            WindowEvent::CloseRequested => {
                s.settings.save();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => s.resize(size.width, size.height),
            WindowEvent::ScaleFactorChanged { .. } => {
                let size = s.window.inner_size();
                s.resize(size.width, size.height);
            }
            WindowEvent::ModifiersChanged(m) => s.modifiers = m.state(),
            WindowEvent::CursorMoved { position, .. } => s.cursor = Some((position.x as f32, position.y as f32)),
            WindowEvent::CursorLeft { .. } => s.cursor = None,
            WindowEvent::MouseInput { state, button, .. } => {
                let down = *state == ElementState::Pressed;
                let ui = s.egui_ctx.is_pointer_over_egui() || s.hud.over_ui;
                match button {
                    MouseButton::Left => {
                        if down && !ui {
                            s.buttons.lmb_pressed = true;
                        }
                        s.buttons.lmb = down && (!ui || s.buttons.lmb);
                        if !down {
                            s.buttons.lmb = false;
                        }
                    }
                    MouseButton::Right => {
                        if down && !ui {
                            s.buttons.rmb_pressed = true;
                            s.buttons.skill[0] = true;
                        }
                        s.buttons.rmb = down && !ui;
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } if !resp.consumed => {
                let d = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                s.settings.zoom = (s.settings.zoom * (1.0 + d * 0.06)).clamp(14.0, 40.0);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !event.repeat => {
                if !s.egui_ctx.egui_wants_keyboard_input() {
                    s.on_key(&event.logical_key);
                }
            }
            WindowEvent::RedrawRequested => {
                s.frame();
                if s.quit {
                    s.settings.save();
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(s) = &self.state {
            s.window.request_redraw();
        }
    }
}

fn start_tracker() -> Tracker {
    let (tx, rx) = unbounded();
    std::thread::Builder::new()
        .name("tracker-start".into())
        .spawn(move || {
            let r = facetrack::FaceTracker::start().map_err(|e| format!("{e:#}"));
            let _ = tx.send(r);
        })
        .expect("spawn");
    Tracker::Starting(rx)
}

impl State {
    fn new(event_loop: &ActiveEventLoop) -> Result<Self> {
        let settings = Settings::load();
        let display = crate::display::builtin_display();
        log::info!(
            "display: {} {:.1}x{:.1} mm, {}x{} pt, notch {:.1} mm, camera at y={:.1} mm ({})",
            display.name,
            display.width_mm,
            display.height_mm,
            display.width_pt,
            display.height_pt,
            display.notch_mm,
            display.camera.y,
            display.source
        );
        let mut attrs = Window::default_attributes().with_title("Depthcrawl").with_inner_size(winit::dpi::LogicalSize::new(1400.0, 860.0)).with_min_inner_size(winit::dpi::LogicalSize::new(800.0, 500.0));
        if settings.fullscreen {
            attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        let window = Arc::new(event_loop.create_window(attrs)?);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window.clone())?;
        let (adapter, device, queue) = pollster::block_on(gpu(&instance, Some(&surface)))?;
        let caps = surface.get_capabilities(&adapter);
        let format = [wgpu::TextureFormat::Bgra8Unorm, wgpu::TextureFormat::Rgba8Unorm].into_iter().find(|f| caps.formats.contains(f)).ok_or_else(|| anyhow!("no 8-bit surface format"))?;
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&device, &config);

        let t0 = Instant::now();
        let lib = Lib::build();
        log::info!("built {} meshes and {} characters in {:.0} ms", lib.meshes.len(), lib.skins.len(), t0.elapsed().as_secs_f32() * 1000.0);
        let renderer = Renderer::new(&device, &queue, format, &lib.meshes);

        let egui_ctx = egui::Context::default();
        let mut visuals = egui::Visuals::dark();
        visuals.window_fill = egui::Color32::from_rgba_premultiplied(14, 11, 10, 240);
        visuals.panel_fill = visuals.window_fill;
        visuals.window_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(140, 110, 60));
        visuals.widgets.inactive.weak_bg_fill = egui::Color32::from_rgb(40, 32, 26);
        visuals.widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(70, 52, 34);
        visuals.selection.bg_fill = egui::Color32::from_rgb(140, 90, 40);
        egui_ctx.set_visuals(visuals);
        let egui_state = egui_winit::State::new(egui_ctx.clone(), egui::ViewportId::ROOT, &window, Some(window.scale_factor() as f32), None, Some(device.limits().max_texture_dimension_2d as usize));
        let egui_renderer = egui_wgpu::Renderer::new(&device, format, egui_wgpu::RendererOptions::default());

        let rest = settings.seat.unwrap_or(Vec3::new(0.0, display.camera.y * 0.4, settings.reference_distance));
        let mut head = HeadTracker::new(rest);
        head.ipd_mm = settings.ipd_mm;
        head.smoothing = settings.smoothing;
        head.prediction = settings.prediction;
        head.flip_x = settings.flip_x;
        head.source = settings.source;
        head.apply_smoothing();
        let tracker = if settings.source == Source::Camera { start_tracker() } else { Tracker::Off };

        let audio = Audio::new();
        if let Some(a) = &audio {
            a.set_master_volume(settings.master_volume);
            a.set_music_volume(settings.music_volume);
        }
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(7);
        let game = Game::new(seed);
        let statics = build_statics(&game.level, &lib);
        let focus = game.player.pos;
        let mut hud = Hud::new();
        if !settings.seen_help {
            hud.show_help = false;
        }
        let seat_calibrated = settings.seat.is_some();
        Ok(Self {
            window,
            surface,
            config,
            device,
            queue,
            renderer,
            egui_ctx,
            egui_state,
            egui_renderer,
            camera_tex: None,
            camera_tex_at: Instant::now(),
            statics_key: game.level.tiles.as_ptr() as usize,
            lib,
            game,
            statics,
            list: DrawList::default(),
            hud,
            audio,
            ambience: None,
            display,
            head,
            tracker,
            camera: None,
            seat_samples: Vec::new(),
            seat_calibrated,
            last_raw_eye: None,
            settings,
            modifiers: ModifiersState::empty(),
            cursor: None,
            buttons: Buttons::default(),
            last: Instant::now(),
            start: Instant::now(),
            frame_times: Default::default(),
            focus,
            shake: 0.0,
            quit: false,
            last_view: None,
            last_log: Instant::now(),
        })
    }

    fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 {
            return;
        }
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(&self.device, &self.config);
    }

    fn on_key(&mut self, key: &Key) {
        let title = self.game.state == GameState::Title;
        match key {
            Key::Named(NamedKey::Escape) => {
                if !self.hud.close_panels() {
                    self.hud.show_menu = true;
                }
            }
            Key::Named(NamedKey::Tab) => self.hud.show_map = !self.hud.show_map,
            Key::Named(NamedKey::F1) => self.hud.show_help = !self.hud.show_help,
            Key::Named(NamedKey::F2) => self.cycle_source(),
            Key::Named(NamedKey::F3) => {
                self.hud.show_debug = !self.hud.show_debug;
                self.settings.show_camera = self.hud.show_debug;
            }
            Key::Named(NamedKey::Enter) | Key::Named(NamedKey::Space) if title => self.begin(),
            Key::Character(c) => match c.to_lowercase().as_str() {
                "i" | "b" => self.hud.show_inventory = !self.hud.show_inventory,
                "c" => self.hud.show_character = !self.hud.show_character,
                "m" => self.hud.show_map = !self.hud.show_map,
                "h" => self.hud.show_help = !self.hud.show_help,
                "t" => {
                    self.settings.head_coupled = !self.settings.head_coupled;
                    let s = if self.settings.head_coupled { "Head-coupled 3D on" } else { "Head-coupled 3D off (flat perspective)" };
                    self.hud.message(s.into(), [200, 220, 255]);
                }
                "r" => self.recenter(),
                "f" => self.toggle_fullscreen(),
                "q" => self.buttons.potion_hp = true,
                "e" => self.buttons.potion_mana = true,
                "1" => self.buttons.skill[1] = true,
                "2" => self.buttons.skill[2] = true,
                "3" => self.buttons.skill[3] = true,
                "4" => self.buttons.skill[4] = true,
                "[" => {
                    self.settings.depth = (self.settings.depth - 0.15).max(0.5);
                    self.hud.message(format!("Depth {:.2}", self.settings.depth), [200, 220, 255]);
                }
                "]" => {
                    self.settings.depth = (self.settings.depth + 0.15).min(3.0);
                    self.hud.message(format!("Depth {:.2}", self.settings.depth), [200, 220, 255]);
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn begin(&mut self) {
        self.game.begin();
        if !self.settings.seen_help {
            self.settings.seen_help = true;
            self.hud.message("Left-click to move and attack · right-click: Fireball · Q/E potions · H for all controls".into(), [230, 210, 170]);
        }
    }

    fn toggle_fullscreen(&mut self) {
        let fs = self.window.fullscreen().is_some();
        self.window.set_fullscreen(if fs { None } else { Some(Fullscreen::Borderless(None)) });
        self.settings.fullscreen = !fs;
    }

    fn cycle_source(&mut self) {
        let next = match self.head.source {
            Source::Camera => Source::Mouse,
            Source::Mouse => Source::Fixed,
            Source::Fixed => Source::Camera,
        };
        self.head.source = next;
        self.settings.source = next;
        if next == Source::Camera && matches!(self.tracker, Tracker::Off | Tracker::Failed(_)) {
            self.tracker = start_tracker();
        }
        self.hud.message(format!("Head source: {}", source_name(next)), [200, 220, 255]);
    }

    fn recenter(&mut self) {
        if let Some(e) = self.last_raw_eye {
            self.head.rest = e;
            self.settings.seat = Some(e);
            self.settings.reference_distance = e.z;
            self.seat_calibrated = true;
            self.hud.message(format!("Re-centred: you sit {:.0} cm from the screen", e.z / 10.0), [120, 230, 140]);
        } else {
            self.settings.seat = None;
            self.seat_calibrated = false;
            self.hud.message("No face tracked yet — will learn your position automatically".into(), [230, 210, 140]);
        }
    }

    fn poll_tracker(&mut self) {
        if let Tracker::Starting(rx) = &self.tracker {
            if let Ok(r) = rx.try_recv() {
                self.tracker = match r {
                    Ok(t) => {
                        let info = t.camera_info();
                        log::info!("camera: {} {}x{} @ {:.0} fps, hfov {:.1}°, center stage disabled: {}", info.name, info.width, info.height, info.fps, info.hfov_deg, info.center_stage_disabled);
                        self.camera = Some(info);
                        Tracker::Running(t)
                    }
                    Err(e) => {
                        log::warn!("tracker: {e}");
                        self.hud.message(format!("Camera unavailable: {e}. Using demo sway (F2 to change)."), [240, 160, 120]);
                        self.head.source = Source::Mouse;
                        Tracker::Failed(e)
                    }
                };
            }
        }
        let Tracker::Running(t) = &self.tracker else { return };
        let Some(cam) = self.camera.clone() else { return };
        let rx = t.receiver();
        while let Ok(msg) = rx.try_recv() {
            match msg {
                Some(sample) => {
                    let eye = head::eyes_to_position(sample.eyes, sample.yaw, cam.width, cam.height, cam.hfov_deg, self.settings.ipd_mm, self.display.camera);
                    self.last_raw_eye = Some(eye);
                    if self.head.source == Source::Camera {
                        self.head.observe(Observation { eye, capture_time: sample.capture_time });
                    }
                    if !self.seat_calibrated {
                        self.seat_samples.push(eye);
                        if self.seat_samples.len() >= 45 {
                            let n = self.seat_samples.len() as f32;
                            let mean = self.seat_samples.iter().copied().sum::<Vec3>() / n;
                            let spread = self.seat_samples.iter().map(|p| (*p - mean).length()).sum::<f32>() / n;
                            if spread < 25.0 {
                                self.head.rest = mean;
                                self.seat_calibrated = true;
                                self.settings.reference_distance = mean.z;
                                log::info!("learned viewing position {mean:?} (spread {spread:.1} mm)");
                            }
                            self.seat_samples.clear();
                        }
                    }
                }
                None => self.head.lost(),
            }
        }
    }

    /// The window's drawable area on the physical panel, in mm.
    fn window_rect_mm(&self) -> MmRect {
        let size = self.window.inner_size();
        let pos = self.window.inner_position().unwrap_or_default();
        let full = MmRect { x0: -self.display.width_mm / 2.0, y0: -self.display.height_mm / 2.0, x1: self.display.width_mm / 2.0, y1: self.display.height_mm / 2.0 };
        let Some(monitor) = self.window.current_monitor() else { return full };
        let mpos = monitor.position();
        let msize = monitor.size();
        let k = self.display.width_mm / msize.width.max(1) as f32;
        let left = (pos.x - mpos.x) as f32 * k - self.display.width_mm / 2.0;
        let top = self.display.height_mm / 2.0 - (pos.y - mpos.y) as f32 * k;
        MmRect { x0: left, y0: top - size.height as f32 * k, x1: left + size.width as f32 * k, y1: top }
    }

    fn eye(&mut self, now: Instant) -> Vec3 {
        self.head.ipd_mm = self.settings.ipd_mm;
        self.head.flip_x = self.settings.flip_x;
        if (self.head.smoothing - self.settings.smoothing).abs() > 1e-4 {
            self.head.smoothing = self.settings.smoothing;
            self.head.apply_smoothing();
        }
        if self.head.source == Source::Mouse {
            // No camera: a slow automatic sway so the depth is still visible.
            let t = self.start.elapsed().as_secs_f32();
            let r = self.head.rest;
            self.head.set_mouse(Vec3::new(r.x + (t * 0.55).sin() * 130.0, r.y + (t * 0.8).sin() * 45.0, r.z + (t * 0.3).sin() * 60.0));
        }
        let raw = self.head.update(now + Duration::from_millis(14));
        let rest = self.head.rest;
        if !self.settings.head_coupled {
            return rest;
        }
        let mut e = rest + (raw - rest) * self.settings.parallax_gain;
        e.z = e.z.max(180.0);
        e
    }

    fn frame(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.1);
        self.last = now;
        self.frame_times.push_back(now);
        while self.frame_times.len() > 120 {
            self.frame_times.pop_front();
        }
        self.poll_tracker();
        let eye = self.eye(now);
        let win = self.window_rect_mm();
        let surf = (self.config.width, self.config.height);
        let scale = self.settings.render_scale.clamp(0.5, 1.0);
        let rsize = (((surf.0 as f32) * scale) as u32, ((surf.1 as f32) * scale) as u32);

        // Camera rig follows the hero.
        let target = self.game.player.pos;
        let k = 1.0 - (-dt * 7.0).exp();
        self.focus += (target - self.focus) * k;
        let mut focus = self.focus;
        if self.shake > 0.0 {
            let t = self.start.elapsed().as_secs_f32();
            focus += Vec3::new((t * 61.0).sin(), 0.0, (t * 53.0).cos()) * self.shake * 0.25;
            self.shake = (self.shake - dt * 2.5).max(0.0);
        }
        let rig = Rig {
            yaw: self.settings.yaw_deg.to_radians(),
            pitch: self.settings.pitch_deg.to_radians(),
            mm_per_m: self.settings.zoom,
            depth_scale: self.settings.depth,
            plane_height: self.settings.plane_height,
            focus,
            screen_offset: Vec2::new(0.0, -win.height() * 0.04),
        };
        let view = View::new(rig, win, eye, surf);

        // Input.
        let mut input = Input {
            ray: self.cursor.map(|(x, y)| view.ray(x, y)),
            lmb: self.buttons.lmb,
            lmb_pressed: self.buttons.lmb_pressed,
            rmb: self.buttons.rmb,
            rmb_pressed: self.buttons.rmb_pressed,
            shift: self.modifiers.shift_key(),
            skill: self.buttons.skill,
            potion_hp: self.buttons.potion_hp,
            potion_mana: self.buttons.potion_mana,
            over_ui: self.hud.over_ui,
            label_hover: self.hud.label_hover,
            toward_viewer: view.toward_viewer(),
        };
        if self.game.state == GameState::Title || self.hud.show_menu {
            input.lmb_pressed = false;
            input.rmb_pressed = false;
            input.lmb = false;
            input.rmb = false;
            input.skill = [false; 5];
        }
        self.buttons.lmb_pressed = false;
        self.buttons.rmb_pressed = false;
        self.buttons.skill = [false; 5];
        self.buttons.potion_hp = false;
        self.buttons.potion_mana = false;
        let paused = self.hud.show_menu && self.game.state != GameState::Title;
        if !paused {
            self.game.update(dt, &input, &self.lib);
        }
        self.handle_events(&view);

        let key = self.game.level.tiles.as_ptr() as usize;
        if key != self.statics_key {
            self.statics = build_statics(&self.game.level, &self.lib);
            self.statics_key = key;
            self.focus = self.game.player.pos;
        }
        let want_amb = self.game.ambience();
        if self.ambience != Some(want_amb) {
            if let Some(a) = &self.audio {
                a.set_ambience(want_amb);
            }
            self.ambience = Some(want_amb);
        }

        // Scene.
        let time = self.start.elapsed().as_secs_f32();
        self.list.clear();
        draw(&self.game, &self.lib, &self.statics, &mut self.list, focus, time);
        let scene = scene_params(&self.game, time, self.settings.shadows);
        let (fade, desat) = match self.game.state {
            GameState::Transition { t, .. } => (if t < 0.9 { t / 0.9 } else { (1.0 - (t - 0.9) / 0.9).max(0.0) }, 0.0),
            GameState::Dead { t } => (0.0, (t / 2.0).min(0.85)),
            _ => (0.0, 0.0),
        };
        let post = PostParams {
            bloom: self.settings.bloom,
            exposure: self.settings.exposure,
            edge_fade: self.settings.edge_fade,
            flash: self.game.screen_flash,
            fade,
            desaturate: desat,
            threshold: 1.0,
            vignette: 0.55,
        };

        // UI.
        let status = self.status(&view);
        let raw = self.egui_state.take_egui_input(&self.window);
        let ctx = self.egui_ctx.clone();
        self.update_camera_texture(&ctx);
        let mut actions = Vec::new();
        let ppp = self.window.scale_factor() as f32;
        let full = ctx.run_ui(raw, |ui| {
            actions = self.hud.ui(ui.ctx(), &self.game, &view, &self.lib, &mut self.settings, &status, ppp, dt);
        });
        self.egui_state.handle_platform_output(&self.window, full.platform_output);
        for a in actions {
            self.apply(a);
        }
        let prims = ctx.tessellate(full.shapes, full.pixels_per_point);
        for (id, deltas) in &full.textures_delta.set {
            for delta in deltas.iter() {
                self.egui_renderer.update_texture(&self.device, &self.queue, *id, delta);
            }
        }

        let surface_tex = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            _ => return,
        };
        let target = surface_tex.texture.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        self.renderer.render(&mut enc, &target, rsize, &view, &mut self.list, &scene, &post);
        let sd = egui_wgpu::ScreenDescriptor { size_in_pixels: [surf.0, surf.1], pixels_per_point: full.pixels_per_point };
        let extra = self.egui_renderer.update_buffers(&self.device, &self.queue, &mut enc, &prims, &sd);
        {
            let pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let mut pass = pass.forget_lifetime();
            self.egui_renderer.render(&mut pass, &prims, &sd);
        }
        self.queue.submit(extra.into_iter().chain([enc.finish()]));
        self.window.pre_present_notify();
        self.queue.present(surface_tex);
        for id in &full.textures_delta.free {
            self.egui_renderer.free_texture(id);
        }
        if self.last_log.elapsed() > Duration::from_secs(5) {
            self.last_log = now;
            let s = self.renderer.stats;
            log::debug!("{:.0} fps · eye {:?} · tracking {} · {} draws {:.2}M tris {} lights {} particles", self.render_fps(), eye, self.head.tracking, s.draws, s.triangles as f64 / 1e6, s.lights, s.particles);
        }
        self.last_view = Some(view);
    }

    fn handle_events(&mut self, view: &View) {
        let events = std::mem::take(&mut self.game.events);
        for e in events {
            match e {
                Event::Sound(sfx, at, vol) => {
                    if let Some(a) = &self.audio {
                        let (pan, att) = match view.project(at) {
                            Some(p) => {
                                let x = p.x / view.px.0 as f32 * 2.0 - 1.0;
                                let d = (at - self.game.player.pos).length();
                                (x.clamp(-1.0, 1.0) * 0.8, (1.0 - d / 35.0).clamp(0.15, 1.0))
                            }
                            None => (0.0, 0.5),
                        };
                        a.play(sfx, vol * att, pan);
                    }
                }
                Event::Ambience(a) => {
                    if let Some(au) = &self.audio {
                        au.set_ambience(a);
                    }
                    self.ambience = Some(a);
                }
                Event::Message(s, c) => self.hud.message(s, c),
                Event::Banner(t, s) => self.hud.banner(t, s),
                Event::Shake(k) => self.shake = (self.shake + k).min(1.2),
            }
        }
    }

    fn apply(&mut self, a: UiAction) {
        match a {
            UiAction::Begin => self.begin(),
            UiAction::Equip(i) => self.game.equip_from_inventory(i),
            UiAction::Unequip(s) => self.game.unequip(s),
            UiAction::Salvage(i) => self.game.salvage(i),
            UiAction::Recenter => self.recenter(),
            UiAction::CycleSource => self.cycle_source(),
            UiAction::ToggleFullscreen => self.toggle_fullscreen(),
            UiAction::NewGame => {
                let seed = self.game.seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                self.game = Game::new(seed);
                self.game.begin();
                self.hud.close_panels();
            }
            UiAction::Quit => self.quit = true,
            UiAction::SettingsChanged => {
                if let Some(au) = &self.audio {
                    au.set_master_volume(self.settings.master_volume);
                    au.set_music_volume(self.settings.music_volume);
                }
            }
        }
        if let Some(au) = &self.audio {
            if !matches!(a, UiAction::SettingsChanged) {
                au.play(Sfx::UiClick, 0.5, 0.0);
            }
        }
    }

    fn update_camera_texture(&mut self, ctx: &egui::Context) {
        if !self.hud.show_debug {
            return;
        }
        if let Tracker::Running(t) = &self.tracker {
            if self.camera_tex_at.elapsed() > Duration::from_millis(60) {
                if let Some(pf) = t.preview() {
                    let img = egui::ColorImage::from_rgba_unmultiplied([pf.width as usize, pf.height as usize], &pf.rgba);
                    match &mut self.camera_tex {
                        Some(h) => h.set(img, egui::TextureOptions::LINEAR),
                        None => self.camera_tex = Some(ctx.load_texture("camera", img, egui::TextureOptions::LINEAR)),
                    }
                    self.camera_tex_at = Instant::now();
                }
            }
        }
    }

    fn status(&self, view: &View) -> Status {
        let (camera_fps, vision_ms, camera_name) = match &self.tracker {
            Tracker::Running(t) => {
                let s = t.stats();
                (s.fps, s.vision_ms, self.camera.as_ref().map(|c| c.name.clone()).unwrap_or_default())
            }
            _ => (0.0, 0.0, "—".into()),
        };
        let tracker_error = match &self.tracker {
            Tracker::Failed(e) => Some(e.clone()),
            _ => None,
        };
        let r = self.renderer.stats;
        let (preview, preview_size) = match &self.camera_tex {
            Some(t) => {
                let sz = t.resolution_vec2();
                (Some(t.id()), egui::vec2(260.0, 260.0 * sz.y / sz.x.max(1.0)))
            }
            None => (None, egui::Vec2::ZERO),
        };
        Status {
            fps: self.render_fps(),
            tracking: self.head.tracking && self.head.source == Source::Camera,
            source: source_name(self.head.source).into(),
            eye: view.eye_mm,
            camera_fps,
            vision_ms,
            latency_ms: self.head.latency_ms,
            camera_name,
            tracker_error,
            preview,
            preview_size,
            popout_hero_mm: view.popout_mm(self.game.player.pos + Vec3::Y * 1.85),
            draws: r.draws,
            tris: r.triangles,
            lights: r.lights,
            particles: r.particles,
        }
    }

    fn render_fps(&self) -> f32 {
        if self.frame_times.len() < 2 {
            return 0.0;
        }
        let span = self.frame_times.back().unwrap().duration_since(*self.frame_times.front().unwrap()).as_secs_f32();
        (self.frame_times.len() - 1) as f32 / span.max(1e-3)
    }
}

fn source_name(s: Source) -> &'static str {
    match s {
        Source::Camera => "camera",
        Source::Mouse => "demo sway",
        Source::Fixed => "fixed (flat)",
    }
}
