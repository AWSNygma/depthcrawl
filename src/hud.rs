//! The egui HUD: life and mana orbs, skill bar, minimap, item labels, floating
//! combat text, inventory and character panels, menus and the title screen.

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2};
use glam::Vec3;

use crate::game::items::{Item, Rarity, SLOTS};
use crate::game::level::{TILE, Tile, tile_of};
use crate::game::{Game, GameState, INVENTORY_SIZE, Loot, SKILLS, Skill, xp_for};
use crate::models::Lib;
use crate::settings::Settings;
use crate::view::View;

#[derive(Clone, Debug, PartialEq)]
pub enum UiAction {
    Begin,
    Equip(usize),
    Unequip(usize),
    Salvage(usize),
    Recenter,
    CycleSource,
    ToggleFullscreen,
    NewGame,
    Quit,
    SettingsChanged,
}

pub struct Status {
    pub fps: f32,
    pub tracking: bool,
    pub source: String,
    pub eye: Vec3,
    pub camera_fps: f32,
    pub vision_ms: f32,
    pub latency_ms: f32,
    pub camera_name: String,
    pub tracker_error: Option<String>,
    pub preview: Option<egui::TextureId>,
    pub preview_size: Vec2,
    pub popout_hero_mm: f32,
    pub draws: u32,
    pub tris: u64,
    pub lights: u32,
    pub particles: u32,
}

pub struct Hud {
    messages: Vec<(String, Color32, f32)>,
    banner: Option<(String, String, f32)>,
    pub show_inventory: bool,
    pub show_character: bool,
    pub show_map: bool,
    pub show_menu: bool,
    pub show_help: bool,
    pub show_debug: bool,
    pub label_hover: Option<u32>,
    pub over_ui: bool,
    pub bar_top: f32,
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn rgba(c: [u8; 3], a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0) as u8)
}

const GOLD: Color32 = Color32::from_rgb(200, 160, 80);
const PANEL: Color32 = Color32::from_rgba_premultiplied(12, 10, 9, 235);

impl Hud {
    pub fn new() -> Self {
        Hud {
            messages: Vec::new(),
            banner: None,
            show_inventory: false,
            show_character: false,
            show_map: false,
            show_menu: false,
            show_help: false,
            show_debug: false,
            label_hover: None,
            over_ui: false,
            bar_top: f32::MAX,
        }
    }

    pub fn message(&mut self, s: String, c: [u8; 3]) {
        self.messages.retain(|m| m.0 != s);
        self.messages.push((s, rgb(c), 0.0));
        if self.messages.len() > 5 {
            self.messages.remove(0);
        }
    }

    pub fn banner(&mut self, title: String, sub: String) {
        self.banner = Some((title, sub, 0.0));
    }

    pub fn any_panel(&self) -> bool {
        self.show_inventory || self.show_character || self.show_menu || self.show_help || self.show_map
    }

    pub fn close_panels(&mut self) -> bool {
        let was = self.any_panel();
        self.show_inventory = false;
        self.show_character = false;
        self.show_menu = false;
        self.show_help = false;
        self.show_map = false;
        was
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ui(&mut self, ctx: &egui::Context, game: &Game, view: &View, _lib: &Lib, settings: &mut Settings, st: &Status, ppp: f32, dt: f32) -> Vec<UiAction> {
        let mut actions = Vec::new();
        let screen = ctx.content_rect();
        let to_pt = |p: glam::Vec2| pos2(p.x / ppp, p.y / ppp);
        for m in &mut self.messages {
            m.2 += dt;
        }
        self.messages.retain(|m| m.2 < 6.0);
        if let Some(b) = &mut self.banner {
            b.2 += dt;
            if b.2 > 5.0 {
                self.banner = None;
            }
        }
        let bg = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::unique("hud-bg")));
        let fg = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("hud-fg")));
        // Bars, orbs and the minimap sit below windows; banners and overlays above.
        let mid = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::unique("hud-mid")));

        if game.state == GameState::Title {
            self.title(ctx, &fg, screen, settings, st, &mut actions);
            self.over_ui = true;
            self.label_hover = None;
            if self.show_menu {
                self.menu(ctx, settings, st, &mut actions);
            }
            return actions;
        }

        // Floating combat text.
        for f in &game.floats {
            if let Some(p) = view.project(f.pos) {
                let a = (1.0 - (f.t - 0.6).max(0.0) / 0.6).clamp(0.0, 1.0);
                let size = 17.0 * f.size * (1.0 + (0.15 - f.t).max(0.0) * 3.0);
                let pt = to_pt(p);
                bg.text(pt + vec2(1.5, 1.5), Align2::CENTER_CENTER, &f.text, FontId::proportional(size), Color32::from_black_alpha((a * 200.0) as u8));
                bg.text(pt, Align2::CENTER_CENTER, &f.text, FontId::proportional(size), rgba(f.color, a));
            }
        }

        // Item labels on the ground.
        let pointer = ctx.pointer_hover_pos();
        let mut hover = None;
        let mut placed: Vec<Rect> = Vec::new();
        let mut labels: Vec<(f32, usize)> = game.loot.iter().enumerate().filter(|(_, l)| l.t > 0.5 && (l.pos - game.player.pos).length() < 18.0).map(|(i, l)| ((l.pos - game.player.pos).length(), i)).collect();
        labels.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, i) in labels.into_iter().take(40) {
            let l = &game.loot[i];
            let Some(p) = view.project(l.pos + Vec3::Y * 0.35) else { continue };
            let (text, col) = l.label();
            let font = FontId::proportional(13.0);
            let galley = ctx.fonts_mut(|f| f.layout_no_wrap(text.clone(), font.clone(), rgb(col)));
            let size = galley.size() + vec2(10.0, 4.0);
            let mut r = Rect::from_center_size(to_pt(p), size);
            for _ in 0..8 {
                if placed.iter().any(|o| o.intersects(r)) {
                    r = r.translate(vec2(0.0, -size.y - 2.0));
                } else {
                    break;
                }
            }
            placed.push(r);
            let hovered = pointer.is_some_and(|pp| r.contains(pp)) || game.hover.item == Some(l.id);
            if pointer.is_some_and(|pp| r.contains(pp)) {
                hover = Some(l.id);
            }
            let fill = if hovered { Color32::from_rgba_unmultiplied(60, 50, 40, 235) } else { Color32::from_rgba_unmultiplied(0, 0, 0, 175) };
            bg.rect_filled(r, CornerRadius::same(3), fill);
            if hovered {
                bg.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, rgb(col)), StrokeKind::Inside);
            }
            bg.galley(r.min + vec2(5.0, 2.0), galley, rgb(col));
            if hovered
                && let Loot::Item(it) = &l.loot {
                    self.tooltip_at(&fg, r.right_top() + vec2(8.0, 0.0), it, game.player.equip[it.slot.index()].as_ref(), screen, ctx);
                }
        }
        self.label_hover = hover;

        // Monster name + life bar (Diablo-style, top centre).
        let shown = game.hover.monster.and_then(|id| game.monster_index(id)).filter(|&i| !game.monsters[i].def.unique || Some(game.monsters[i].id) != game.boss);
        let boss = game.boss.and_then(|id| game.monster_index(id)).filter(|_| game.boss_awake);
        let unique_engaged = game.monsters.iter().position(|m| m.def.unique && m.aggro && m.alive() && Some(m.id) != game.boss && (m.pos - game.player.pos).length() < 22.0);
        let top_y = screen.top() + 16.0;
        if let Some(bi) = boss.or(unique_engaged) {
            let m = &game.monsters[bi];
            let w = (screen.width() * 0.42).min(620.0);
            let r = Rect::from_center_size(pos2(screen.center().x, top_y + 30.0), vec2(w, 20.0));
            fg.text(r.center_top() - vec2(0.0, 6.0), Align2::CENTER_BOTTOM, &m.name, FontId::proportional(20.0), Color32::from_rgb(235, 150, 90));
            fg.rect_filled(r.expand(3.0), CornerRadius::same(3), Color32::from_rgba_unmultiplied(0, 0, 0, 200));
            let frac = (m.hp / m.max_hp).clamp(0.0, 1.0);
            fg.rect_filled(Rect::from_min_size(r.min, vec2(w * frac, r.height())), CornerRadius::same(2), Color32::from_rgb(150, 20, 15));
            fg.rect_filled(Rect::from_min_size(r.min, vec2(w * frac, r.height() * 0.35)), CornerRadius::same(2), Color32::from_rgba_unmultiplied(255, 120, 100, 60));
            fg.rect_stroke(r.expand(3.0), CornerRadius::same(3), Stroke::new(1.5, GOLD), StrokeKind::Outside);
        } else if let Some(i) = shown {
            let m = &game.monsters[i];
            let w = 280.0;
            let r = Rect::from_center_size(pos2(screen.center().x, top_y + 22.0), vec2(w, 14.0));
            let name_col = if m.champion { Color32::from_rgb(120, 150, 255) } else if m.def.unique { Color32::from_rgb(235, 170, 90) } else { Color32::from_rgb(230, 225, 215) };
            fg.text(r.center_top() - vec2(0.0, 4.0), Align2::CENTER_BOTTOM, &m.name, FontId::proportional(17.0), name_col);
            fg.rect_filled(r.expand(2.0), CornerRadius::same(2), Color32::from_rgba_unmultiplied(0, 0, 0, 200));
            fg.rect_filled(Rect::from_min_size(r.min, vec2(w * (m.hp / m.max_hp).clamp(0.0, 1.0), r.height())), CornerRadius::same(2), Color32::from_rgb(140, 20, 15));
        }

        // Banner.
        if let Some((t, s, age)) = &self.banner {
            let a = (age / 0.6).min(1.0) * (1.0 - ((age - 3.8) / 1.2).max(0.0)).clamp(0.0, 1.0);
            let c = pos2(screen.center().x, screen.top() + screen.height() * 0.24);
            fg.text(c + vec2(2.0, 3.0), Align2::CENTER_CENTER, t, FontId::proportional(46.0), Color32::from_black_alpha((a * 220.0) as u8));
            fg.text(c, Align2::CENTER_CENTER, t, FontId::proportional(46.0), Color32::from_rgba_unmultiplied(230, 190, 120, (a * 255.0) as u8));
            if !s.is_empty() {
                fg.text(c + vec2(0.0, 40.0), Align2::CENTER_CENTER, s, FontId::proportional(18.0), Color32::from_rgba_unmultiplied(200, 190, 170, (a * 230.0) as u8));
            }
        }

        // Messages.
        for (k, (s, c, t)) in self.messages.iter().enumerate() {
            let a = (1.0 - (t - 4.5).max(0.0) / 1.5).clamp(0.0, 1.0);
            let y = screen.bottom() - 175.0 - (self.messages.len() - 1 - k) as f32 * 22.0;
            let p = pos2(screen.center().x, y);
            fg.text(p + vec2(1.0, 1.0), Align2::CENTER_CENTER, s, FontId::proportional(16.0), Color32::from_black_alpha((a * 220.0) as u8));
            fg.text(p, Align2::CENTER_CENTER, s, FontId::proportional(16.0), c.gamma_multiply(a));
        }

        self.top_left(&mid, screen, game, st, settings);
        self.minimap(&mid, screen, game, false);
        self.bottom_bar(&mid, screen, game, pointer);
        if self.show_map {
            self.minimap(&fg, screen, game, true);
        }

        if self.show_inventory {
            self.inventory(ctx, game, &mut actions);
        }
        if self.show_character {
            self.character(ctx, game);
        }
        if self.show_help {
            help(ctx, &mut self.show_help);
        }
        if self.show_menu {
            self.menu(ctx, settings, st, &mut actions);
        }
        if self.show_debug {
            self.debug(ctx, st, view);
        }
        match game.state {
            GameState::Dead { t } => {
                let a = (t / 1.5).min(1.0);
                let c = screen.center();
                fg.rect_filled(screen, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(30, 0, 0, (a * 90.0) as u8));
                fg.text(c - vec2(0.0, 40.0), Align2::CENTER_CENTER, "YOU HAVE DIED", FontId::proportional(56.0), Color32::from_rgba_unmultiplied(200, 30, 20, (a * 255.0) as u8));
                if t > 2.5 {
                    fg.text(c + vec2(0.0, 20.0), Align2::CENTER_CENTER, "Click to rise again at the entrance (you drop 10% of your gold)", FontId::proportional(18.0), Color32::from_rgb(220, 200, 180));
                }
            }
            GameState::Victory { t } => {
                let a = ((t - 2.0) / 2.0).clamp(0.0, 1.0);
                if a > 0.0 {
                    let c = screen.center();
                    fg.text(c - vec2(0.0, 80.0), Align2::CENTER_CENTER, "THE HOLLOW KING HAS FALLEN", FontId::proportional(48.0), Color32::from_rgba_unmultiplied(240, 200, 110, (a * 255.0) as u8));
                    let stats = format!("Level {} hero  ·  {} monsters slain  ·  {} gold  ·  {}", game.player.level, game.player.kills, game.player.gold, fmt_time(game.time));
                    fg.text(c - vec2(0.0, 30.0), Align2::CENTER_CENTER, stats, FontId::proportional(18.0), Color32::from_rgba_unmultiplied(220, 210, 190, (a * 255.0) as u8));
                    if t > 5.0 {
                        egui::Area::new(egui::Id::unique("victory-buttons")).fixed_pos(c + vec2(-90.0, 10.0)).show(ctx, |ui| {
                            if ui.add_sized([180.0, 34.0], egui::Button::new(egui::RichText::new("Play again").size(18.0))).clicked() {
                                actions.push(UiAction::NewGame);
                            }
                        });
                    }
                }
            }
            _ => {}
        }
        self.over_ui = ctx.is_pointer_over_egui() || pointer.is_some_and(|p| p.y > self.bar_top && (p.x - screen.center().x).abs() < 430.0);
        actions
    }

    fn title(&mut self, ctx: &egui::Context, fg: &egui::Painter, screen: Rect, settings: &Settings, st: &Status, actions: &mut Vec<UiAction>) {
        let c = screen.center();
        let t = ctx.input(|i| i.time) as f32;
        let ty = screen.top() + screen.height() * 0.22;
        // Scrims keep the text readable over the lit floor while leaving the hero, centre stage, uncovered.
        let scrim = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::unique("title-scrim")));
        let band = |y0: f32, a0: u8, y1: f32, a1: u8| {
            let mut m = egui::Mesh::default();
            let (c0, c1) = (Color32::from_black_alpha(a0), Color32::from_black_alpha(a1));
            m.colored_vertex(pos2(screen.left(), y0), c0);
            m.colored_vertex(pos2(screen.right(), y0), c0);
            m.colored_vertex(pos2(screen.right(), y1), c1);
            m.colored_vertex(pos2(screen.left(), y1), c1);
            m.add_triangle(0, 1, 2);
            m.add_triangle(0, 2, 3);
            scrim.add(egui::Shape::mesh(m));
        };
        band(screen.top(), 200, ty + 110.0, 0);
        band(screen.bottom() - 300.0, 0, screen.bottom(), 215);
        for (k, a) in [(6.0, 40u8), (3.0, 80u8)] {
            fg.text(pos2(c.x + k, ty + k), Align2::CENTER_CENTER, "DEPTHCRAWL", FontId::proportional(92.0), Color32::from_rgba_unmultiplied(0, 0, 0, a));
        }
        let glow = 0.85 + 0.15 * (t * 1.3).sin();
        fg.text(pos2(c.x, ty), Align2::CENTER_CENTER, "DEPTHCRAWL", FontId::proportional(92.0), Color32::from_rgb((225.0 * glow) as u8, (160.0 * glow) as u8, (80.0 * glow) as u8));
        fg.text(pos2(c.x, ty + 62.0), Align2::CENTER_CENTER, "Four levels down to the throne of the Hollow King", FontId::proportional(20.0), Color32::from_rgb(200, 185, 160));
        let (msg, col) = if st.tracking {
            (format!("Tracking your eyes at {:.0} cm — move your head: the dungeon is a diorama behind and in front of the glass", st.eye.z / 10.0), Color32::from_rgb(120, 230, 140))
        } else if let Some(e) = &st.tracker_error {
            (format!("Camera unavailable ({e}) — 3D follows the mouse in the menu instead"), Color32::from_rgb(240, 160, 120))
        } else if settings.source == crate::head::Source::Camera {
            ("Looking for your face…  (sit about an arm's length away, face lit)".into(), Color32::from_rgb(230, 210, 140))
        } else {
            (format!("Head tracking: {}", st.source), Color32::from_rgb(200, 200, 200))
        };
        fg.text(pos2(c.x, screen.bottom() - 112.0), Align2::CENTER_CENTER, msg, FontId::proportional(17.0), col);
        fg.text(pos2(c.x, screen.bottom() - 84.0), Align2::CENTER_CENTER, "For the strongest 3D: one eye works too — close one and lean side to side.", FontId::proportional(15.0), Color32::from_rgb(190, 180, 165));
        let row_w = 240.0 + 3.0 * 150.0 + 3.0 * 12.0;
        egui::Area::new(egui::Id::unique("title-buttons")).fade_in(false).fixed_pos(pos2(c.x - row_w * 0.5, screen.bottom() - 200.0)).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let solid = |text: egui::RichText, fill: Color32| egui::Button::new(text).fill(fill).stroke(egui::Stroke::new(1.0, Color32::from_rgb(120, 90, 55)));
            ui.horizontal(|ui| {
                let start = solid(egui::RichText::new("Enter the Crypt").size(21.0).color(Color32::from_rgb(245, 215, 160)), Color32::from_rgb(70, 38, 22));
                if ui.add_sized([240.0, 44.0], start).clicked() {
                    actions.push(UiAction::Begin);
                }
                let dark = Color32::from_rgb(26, 21, 17);
                let small = |s: &str| egui::RichText::new(s).size(16.0).color(Color32::from_rgb(215, 200, 180));
                if ui.add_sized([150.0, 44.0], solid(small("Settings"), dark)).clicked() {
                    self.show_menu = !self.show_menu;
                }
                if ui.add_sized([150.0, 44.0], solid(small("Controls"), dark)).clicked() {
                    self.show_help = !self.show_help;
                }
                if ui.add_sized([150.0, 44.0], solid(small("Quit"), dark)).clicked() {
                    actions.push(UiAction::Quit);
                }
            });
        });
        if self.show_help {
            help(ctx, &mut self.show_help);
        }
    }

    fn top_left(&self, fg: &egui::Painter, screen: Rect, game: &Game, st: &Status, settings: &Settings) {
        let p = screen.left_top() + vec2(18.0, 16.0);
        fg.rect_filled(Rect::from_min_size(p - vec2(10.0, 8.0), vec2(250.0, 76.0 + if game.player.fury > 0.0 { 20.0 } else { 0.0 })), CornerRadius::same(5), Color32::from_black_alpha(150));
        fg.text(p, Align2::LEFT_TOP, game.level.theme.name(), FontId::proportional(20.0), Color32::from_rgb(220, 180, 120));
        fg.text(p + vec2(0.0, 24.0), Align2::LEFT_TOP, format!("Dungeon level {} of 4", game.depth + 1), FontId::proportional(13.0), Color32::from_rgb(170, 160, 150));
        let (s, c) = if !settings.head_coupled {
            ("3D off (T)".to_string(), Color32::from_rgb(160, 160, 160))
        } else if st.tracking {
            (format!("3D on · eyes at {:.0} cm", st.eye.z / 10.0), Color32::from_rgb(110, 220, 130))
        } else {
            (format!("3D · {}", st.source), Color32::from_rgb(220, 190, 120))
        };
        fg.circle_filled(p + vec2(5.0, 52.0), 4.5, c);
        fg.text(p + vec2(14.0, 44.0), Align2::LEFT_TOP, s, FontId::proportional(13.0), c);
        let mut y = 66.0;
        if game.player.fury > 0.0 {
            fg.text(p + vec2(0.0, y), Align2::LEFT_TOP, format!("Fury {:.0}s", game.player.fury), FontId::proportional(14.0), Color32::from_rgb(120, 220, 255));
            y += 20.0;
        }
        if settings.show_fps {
            fg.text(p + vec2(0.0, y), Align2::LEFT_TOP, format!("{:.0} fps", st.fps), FontId::monospace(12.0), Color32::from_rgb(150, 150, 150));
        }
    }

    fn minimap(&self, fg: &egui::Painter, screen: Rect, game: &Game, full: bool) {
        let lv = &game.level;
        let (cell, area) = if full {
            let s = (screen.height() * 0.8 / lv.h as f32).min(screen.width() * 0.8 / lv.w as f32);
            (s, Rect::from_center_size(screen.center(), vec2(lv.w as f32 * s, lv.h as f32 * s)))
        } else {
            (3.4, Rect::from_min_size(screen.right_top() + vec2(-228.0, 14.0), vec2(214.0, 214.0)))
        };
        if !full {
            fg.rect_filled(area, CornerRadius::same(4), Color32::from_rgba_unmultiplied(0, 0, 0, 120));
            fg.rect_stroke(area, CornerRadius::same(4), Stroke::new(1.0, GOLD.gamma_multiply(0.6)), StrokeKind::Outside);
        } else {
            fg.rect_filled(area.expand(10.0), CornerRadius::same(6), Color32::from_rgba_unmultiplied(0, 0, 0, 150));
        }
        let (px, py) = (game.player.pos.x / TILE, game.player.pos.z / TILE);
        // The map is drawn rotated so "up" matches the camera's view direction.
        let yaw = std::f32::consts::FRAC_PI_4 * 3.0;
        let (cs, sn) = (yaw.cos(), yaw.sin());
        let centre = if full { pos2(area.center().x - (px - lv.w as f32 / 2.0) * 0.0, area.center().y) } else { area.center() };
        let map = |x: f32, y: f32| -> Pos2 {
            let (dx, dy) = if full { (x - lv.w as f32 / 2.0, y - lv.h as f32 / 2.0) } else { (x - px, y - py) };
            let rx = dx * cs - dy * sn;
            let ry = dx * sn + dy * cs;
            centre + vec2(rx, ry) * cell * if full { 0.72 } else { 1.0 }
        };
        let clip = if full { area.expand(40.0) } else { area.shrink(2.0) };
        let painter = fg.with_clip_rect(clip);
        let mut mesh = egui::Mesh::default();
        for y in 0..lv.h {
            for x in 0..lv.w {
                if lv.explored[lv.idx(x, y)] <= 0.0 {
                    continue;
                }
                let col = match lv.tile(x, y) {
                    Tile::Floor => Color32::from_rgba_unmultiplied(120, 110, 95, 150),
                    Tile::Wall => Color32::from_rgba_unmultiplied(200, 180, 140, 210),
                    Tile::Lava => Color32::from_rgba_unmultiplied(230, 90, 20, 200),
                    Tile::Water => Color32::from_rgba_unmultiplied(40, 90, 150, 200),
                    Tile::StairsDown => Color32::from_rgb(255, 220, 90),
                    Tile::Pit => Color32::from_rgba_unmultiplied(20, 15, 30, 120),
                    Tile::Void => continue,
                };
                let (fx, fy) = (x as f32, y as f32);
                let pts = [map(fx, fy), map(fx + 1.0, fy), map(fx + 1.0, fy + 1.0), map(fx, fy + 1.0)];
                if !full && !pts.iter().any(|p| area.contains(*p)) {
                    continue;
                }
                let i = mesh.vertices.len() as u32;
                for p in pts {
                    mesh.colored_vertex(p, col);
                }
                mesh.add_triangle(i, i + 1, i + 2);
                mesh.add_triangle(i, i + 2, i + 3);
            }
        }
        painter.add(egui::Shape::mesh(mesh));
        for m in &game.monsters {
            if !m.alive() {
                continue;
            }
            let (tx, ty) = tile_of(m.pos);
            if lv.explored.get(lv.idx(tx.clamp(0, lv.w - 1), ty.clamp(0, lv.h - 1))).copied().unwrap_or(0.0) <= 0.0 || (m.pos - game.player.pos).length() > 24.0 {
                continue;
            }
            let p = map(m.pos.x / TILE, m.pos.z / TILE);
            let col = if m.def.unique { Color32::from_rgb(255, 170, 60) } else if m.champion { Color32::from_rgb(110, 140, 255) } else { Color32::from_rgb(230, 50, 40) };
            painter.circle_filled(p, if m.def.unique { 3.5 } else { 2.0 }, col);
        }
        let pp = map(px, py);
        let f = Vec2::new(game.player.yaw.sin(), game.player.yaw.cos());
        let fr = vec2(f.x * cs - f.y * sn, f.x * sn + f.y * cs);
        painter.add(egui::Shape::convex_polygon(vec![pp + fr * 6.0, pp + vec2(-fr.y, fr.x) * 3.5 - fr * 3.0, pp + vec2(fr.y, -fr.x) * 3.5 - fr * 3.0], Color32::WHITE, Stroke::NONE));
        if full {
            fg.text(area.center_top() - vec2(0.0, 22.0), Align2::CENTER_BOTTOM, format!("{} — map (Tab to close)", lv.theme.name()), FontId::proportional(18.0), Color32::from_rgb(220, 190, 130));
        }
    }

    fn bottom_bar(&mut self, fg: &egui::Painter, screen: Rect, game: &Game, pointer: Option<Pos2>) {
        let p = &game.player;
        let cx = screen.center().x;
        let bottom = screen.bottom() - 12.0;
        let orb_r = 52.0;
        let slot = 54.0;
        let gap = 8.0;
        let n_slots = 6;
        let bar_w = n_slots as f32 * slot + (n_slots - 1) as f32 * gap;
        let bar_rect = Rect::from_min_max(pos2(cx - bar_w / 2.0 - 16.0, bottom - slot - 46.0), pos2(cx + bar_w / 2.0 + 16.0, bottom));
        self.bar_top = bar_rect.top() - 20.0;
        fg.rect_filled(bar_rect, CornerRadius::same(6), Color32::from_rgba_unmultiplied(10, 8, 7, 215));
        fg.rect_stroke(bar_rect, CornerRadius::same(6), Stroke::new(1.5, GOLD.gamma_multiply(0.7)), StrokeKind::Outside);
        // XP bar.
        let xp_r = Rect::from_min_size(pos2(bar_rect.left() + 12.0, bar_rect.bottom() - 14.0), vec2(bar_rect.width() - 24.0, 6.0));
        fg.rect_filled(xp_r, CornerRadius::same(2), Color32::from_rgb(30, 26, 20));
        let frac = p.xp as f32 / xp_for(p.level) as f32;
        fg.rect_filled(Rect::from_min_size(xp_r.min, vec2(xp_r.width() * frac.clamp(0.0, 1.0), xp_r.height())), CornerRadius::same(2), Color32::from_rgb(200, 170, 70));
        fg.text(xp_r.center_top() - vec2(0.0, 2.0), Align2::CENTER_BOTTOM, format!("Level {}  ·  {} / {} XP", p.level, p.xp, xp_for(p.level)), FontId::proportional(11.0), Color32::from_rgb(190, 180, 160));
        // Skill slots: attack, then the five spells.
        let y0 = bar_rect.top() + 16.0;
        let mut tooltip: Option<(Rect, String, String)> = None;
        for k in 0..n_slots {
            let r = Rect::from_min_size(pos2(cx - bar_w / 2.0 + k as f32 * (slot + gap), y0), vec2(slot, slot));
            fg.rect_filled(r, CornerRadius::same(4), Color32::from_rgb(24, 20, 17));
            if k == 0 {
                draw_icon(fg, r, None);
                fg.text(r.left_top() + vec2(4.0, 2.0), Align2::LEFT_TOP, "LMB", FontId::proportional(10.0), Color32::from_rgb(220, 210, 190));
                if pointer.is_some_and(|pp| r.contains(pp)) {
                    let st = &p.stats;
                    tooltip = Some((r, "Attack".into(), format!("Click a monster to swing ({:.0}–{:.0} damage, {:.2}/s). Hits everything in front of you. Shift+click attacks in place.", st.dmg_min, st.dmg_max, st.attack_speed)));
                }
            } else {
                let s = SKILLS[k - 1];
                let locked = p.level < s.unlock();
                draw_icon(fg, r, Some(s));
                let cd = p.cooldowns[k - 1] / s.cooldown();
                if locked {
                    fg.rect_filled(r, CornerRadius::same(4), Color32::from_black_alpha(190));
                    fg.text(r.center(), Align2::CENTER_CENTER, format!("Lv {}", s.unlock()), FontId::proportional(13.0), Color32::from_rgb(160, 150, 140));
                } else {
                    if cd > 0.0 {
                        fg.rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - r.height() * cd), r.max), CornerRadius::same(4), Color32::from_black_alpha(170));
                    }
                    if p.mana < s.mana() {
                        fg.rect_filled(r, CornerRadius::same(4), Color32::from_rgba_unmultiplied(10, 20, 90, 120));
                    }
                }
                fg.text(r.left_top() + vec2(4.0, 2.0), Align2::LEFT_TOP, s.key(), FontId::proportional(10.0), Color32::from_rgb(220, 210, 190));
                fg.text(r.right_bottom() - vec2(3.0, 1.0), Align2::RIGHT_BOTTOM, format!("{:.0}", s.mana()), FontId::proportional(9.0), Color32::from_rgb(130, 150, 255));
                if pointer.is_some_and(|pp| r.contains(pp)) {
                    tooltip = Some((r, format!("{}  [{}]", s.name(), s.key()), format!("{}\n{:.0} mana · {:.1}s cooldown{}", s.describe(), s.mana(), s.cooldown(), if locked { format!(" · unlocks at level {}", s.unlock()) } else { String::new() })));
                }
            }
            fg.rect_stroke(r, CornerRadius::same(4), Stroke::new(1.0, GOLD.gamma_multiply(0.5)), StrokeKind::Outside);
        }
        // Orbs.
        let orb = |c: Pos2, frac: f32, col: Color32, hi: Color32, label: String, potions: u32, key: &str| {
            fg.circle_filled(c, orb_r + 5.0, Color32::from_rgb(14, 11, 9));
            fg.circle_filled(c, orb_r, Color32::from_rgb(20, 14, 14));
            let top = c.y + orb_r - 2.0 * orb_r * frac.clamp(0.0, 1.0);
            let clip = fg.with_clip_rect(Rect::from_min_max(pos2(c.x - orb_r, top), pos2(c.x + orb_r, c.y + orb_r)));
            clip.circle_filled(c, orb_r, col);
            clip.circle_filled(c + vec2(-orb_r * 0.15, orb_r * 0.25), orb_r * 0.75, hi.gamma_multiply(0.25));
            fg.circle_filled(c + vec2(-orb_r * 0.35, -orb_r * 0.4), orb_r * 0.22, Color32::from_white_alpha(28));
            fg.circle_stroke(c, orb_r + 2.0, Stroke::new(3.0, GOLD));
            fg.text(c, Align2::CENTER_CENTER, label, FontId::proportional(14.0), Color32::WHITE);
            fg.text(c + vec2(0.0, orb_r + 4.0), Align2::CENTER_TOP, format!("{key}: {potions}"), FontId::proportional(12.0), Color32::from_rgb(210, 200, 180));
        };
        let st = &p.stats;
        orb(pos2(bar_rect.left() - orb_r - 20.0, bottom - orb_r - 18.0), p.hp / st.max_life, Color32::from_rgb(150, 15, 12), Color32::from_rgb(255, 90, 70), format!("{:.0}/{:.0}", p.hp.max(0.0), st.max_life), p.potions_hp, "Q");
        orb(pos2(bar_rect.right() + orb_r + 20.0, bottom - orb_r - 18.0), p.mana / st.max_mana, Color32::from_rgb(20, 40, 170), Color32::from_rgb(110, 150, 255), format!("{:.0}/{:.0}", p.mana, st.max_mana), p.potions_mana, "E");
        // Low-life pulse.
        if p.hp / st.max_life < 0.3 && !p.dead {
            let t = game.time;
            let a = 0.3 + 0.3 * (t * 6.0).sin().abs();
            fg.circle_stroke(pos2(bar_rect.left() - orb_r - 20.0, bottom - orb_r - 18.0), orb_r + 8.0, Stroke::new(3.0, Color32::from_rgba_unmultiplied(255, 40, 30, (a * 255.0) as u8)));
        }
        let gr = Rect::from_min_size(bar_rect.right_top() + vec2(-110.0, -24.0), vec2(110.0, 20.0));
        fg.rect_filled(gr, CornerRadius::same(4), Color32::from_black_alpha(160));
        fg.text(gr.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, format!("{} gold", p.gold), FontId::proportional(13.0), Color32::from_rgb(230, 200, 90));
        fg.text(bar_rect.left_bottom() + vec2(0.0, 2.0), Align2::LEFT_TOP, "", FontId::proportional(1.0), Color32::TRANSPARENT);
        fg.text(pos2(bar_rect.center().x, bar_rect.top() + 2.0), Align2::CENTER_TOP, "I inventory · C character · Tab map · H help · Esc menu", FontId::proportional(9.5), Color32::from_rgb(140, 130, 120));
        if let Some((r, title, body)) = tooltip {
            let pos = pos2(r.center().x - 150.0, r.top() - 12.0);
            let galley = fg.layout(body, FontId::proportional(13.0), Color32::from_rgb(210, 200, 185), 300.0);
            let h = galley.size().y + 34.0;
            let tr = Rect::from_min_size(pos - vec2(0.0, h), vec2(310.0, h));
            fg.rect_filled(tr, CornerRadius::same(4), PANEL);
            fg.rect_stroke(tr, CornerRadius::same(4), Stroke::new(1.0, GOLD), StrokeKind::Outside);
            fg.text(tr.left_top() + vec2(8.0, 6.0), Align2::LEFT_TOP, title, FontId::proportional(16.0), Color32::from_rgb(235, 200, 130));
            fg.galley(tr.left_top() + vec2(8.0, 28.0), galley, Color32::WHITE);
        }
    }

    fn tooltip_at(&self, fg: &egui::Painter, at: Pos2, it: &Item, equipped: Option<&Item>, screen: Rect, _ctx: &egui::Context) {
        let mut lines: Vec<(String, Color32, f32)> = vec![(it.name.clone(), rgb(it.rarity.color()), 17.0)];
        if it.rarity != Rarity::Normal && it.base != it.name {
            lines.push((it.base.to_string(), Color32::from_rgb(170, 160, 150), 13.0));
        }
        for l in it.lines() {
            lines.push((l, Color32::from_rgb(215, 210, 200), 13.0));
        }
        if let Some(f) = it.flavor {
            lines.push((f.to_string(), Color32::from_rgb(200, 150, 80), 13.0));
        }
        if let Some(e) = equipped {
            let d = it.score() - e.score();
            let (s, c) = if d > 0.5 { (format!("Better than your {}", e.name), Color32::from_rgb(110, 230, 120)) } else if d < -0.5 { (format!("Worse than your {}", e.name), Color32::from_rgb(230, 110, 100)) } else { ("Similar to what you wear".into(), Color32::from_rgb(200, 200, 200)) };
            lines.push((s, c, 13.0));
        } else {
            lines.push(("Empty slot — will be equipped on pickup".into(), Color32::from_rgb(110, 230, 120), 13.0));
        }
        let w = 300.0;
        let h: f32 = lines.iter().map(|l| l.2 + 5.0).sum::<f32>() + 12.0;
        let mut r = Rect::from_min_size(at, vec2(w, h));
        if r.right() > screen.right() - 8.0 {
            r = r.translate(vec2(-(w + 30.0 + 200.0).min(r.left() - 8.0), 0.0));
        }
        if r.bottom() > screen.bottom() - 8.0 {
            r = r.translate(vec2(0.0, screen.bottom() - 8.0 - r.bottom()));
        }
        fg.rect_filled(r, CornerRadius::same(4), PANEL);
        fg.rect_stroke(r, CornerRadius::same(4), Stroke::new(1.0, rgb(it.rarity.color()).gamma_multiply(0.8)), StrokeKind::Outside);
        let mut y = r.top() + 6.0;
        for (s, c, size) in lines {
            fg.text(pos2(r.center().x, y), Align2::CENTER_TOP, s, FontId::proportional(size), c);
            y += size + 5.0;
        }
    }

    fn inventory(&mut self, ctx: &egui::Context, game: &Game, actions: &mut Vec<UiAction>) {
        let mut open = self.show_inventory;
        egui::Window::new("Inventory").open(&mut open).resizable(false).collapsible(false).anchor(Align2::RIGHT_TOP, vec2(-20.0, 250.0)).show(ctx, |ui| {
            ui.label(egui::RichText::new("Equipped").color(GOLD));
            egui::Grid::new("equip").spacing([6.0, 6.0]).show(ui, |ui| {
                for (k, slot) in SLOTS.iter().enumerate() {
                    let it = game.player.equip[slot.index()].as_ref();
                    let resp = item_cell(ui, it, slot.name(), 88.0);
                    if let Some(it) = it {
                        let resp = resp.on_hover_ui(|ui| item_tooltip(ui, it, None));
                        if resp.clicked() {
                            actions.push(UiAction::Unequip(slot.index()));
                        }
                    }
                    if k % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
            ui.add_space(8.0);
            ui.label(egui::RichText::new(format!("Backpack ({}/{})  ·  click to equip, right-click to salvage for gold", game.player.inventory.len(), INVENTORY_SIZE)).color(GOLD));
            egui::Grid::new("bag").spacing([4.0, 4.0]).show(ui, |ui| {
                for k in 0..INVENTORY_SIZE {
                    let it = game.player.inventory.get(k);
                    let resp = item_cell(ui, it, "", 58.0);
                    if let Some(it) = it {
                        let eq = game.player.equip[it.slot.index()].as_ref();
                        let resp = resp.on_hover_ui(|ui| item_tooltip(ui, it, eq));
                        if resp.clicked() {
                            actions.push(UiAction::Equip(k));
                        }
                        if resp.secondary_clicked() {
                            actions.push(UiAction::Salvage(k));
                        }
                    }
                    if k % 6 == 5 {
                        ui.end_row();
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(format!("Gold: {}   ·   Healing potions: {}   ·   Mana potions: {}", game.player.gold, game.player.potions_hp, game.player.potions_mana));
        });
        self.show_inventory = open;
    }

    fn character(&mut self, ctx: &egui::Context, game: &Game) {
        let mut open = self.show_character;
        let p = &game.player;
        let s = &p.stats;
        egui::Window::new("Character").open(&mut open).resizable(false).collapsible(false).anchor(Align2::LEFT_TOP, vec2(20.0, 110.0)).show(ctx, |ui| {
            ui.label(egui::RichText::new(format!("Knight of the Lantern — level {}", p.level)).size(17.0).color(GOLD));
            ui.label(format!("Experience {} / {}", p.xp, xp_for(p.level)));
            ui.separator();
            egui::Grid::new("stats").num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
                let row = |ui: &mut egui::Ui, a: &str, b: String| {
                    ui.label(a);
                    ui.label(egui::RichText::new(b).color(Color32::from_rgb(230, 220, 200)));
                    ui.end_row();
                };
                row(ui, "Life", format!("{:.0} / {:.0}", p.hp, s.max_life));
                row(ui, "Mana", format!("{:.0} / {:.0}", p.mana, s.max_mana));
                row(ui, "Damage", format!("{:.0} – {:.0}", s.dmg_min, s.dmg_max));
                row(ui, "Attacks per second", format!("{:.2}", s.attack_speed));
                row(ui, "Armour", format!("{:.0}", s.armor));
                row(ui, "Spell damage", format!("+{:.0}%", s.spell_power * 100.0));
                row(ui, "Critical chance", format!("{:.0}%", s.crit * 100.0));
                row(ui, "Life steal", format!("{:.1}%", s.life_steal * 100.0));
                row(ui, "Life regeneration", format!("{:.1}/s", s.life_regen));
                row(ui, "Mana regeneration", format!("{:.1}/s", s.mana_regen));
                row(ui, "Movement speed", format!("+{:.0}%", s.move_speed * 100.0));
                row(ui, "Monsters slain", format!("{}", p.kills));
            });
            ui.separator();
            for sk in SKILLS {
                let unlocked = p.level >= sk.unlock();
                let txt = format!("{} [{}] — {}", sk.name(), sk.key(), if unlocked { sk.describe().to_string() } else { format!("unlocks at level {}", sk.unlock()) });
                ui.label(egui::RichText::new(txt).color(if unlocked { rgb(sk.color()) } else { Color32::GRAY }));
            }
        });
        self.show_character = open;
    }

    fn menu(&mut self, ctx: &egui::Context, s: &mut Settings, st: &Status, actions: &mut Vec<UiAction>) {
        let mut open = self.show_menu;
        egui::Window::new("Settings").open(&mut open).resizable(false).collapsible(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
            let mut changed = false;
            ui.label(egui::RichText::new("3D (head-coupled perspective)").color(GOLD).size(15.0));
            changed |= ui.checkbox(&mut s.head_coupled, "Head tracking on  (T toggles, to compare with flat)").changed();
            ui.horizontal(|ui| {
                ui.label(format!("Source: {}", st.source));
                if ui.button("Change (F2)").clicked() {
                    actions.push(UiAction::CycleSource);
                }
                if ui.button("Re-centre (R)").clicked() {
                    actions.push(UiAction::Recenter);
                }
            });
            changed |= ui.add(egui::Slider::new(&mut s.depth, 0.5..=3.0).text("Depth / pop-out")).on_hover_text("Stretches the dungeon toward you and away from you. Higher = things come further out of the screen.").changed();
            changed |= ui.add(egui::Slider::new(&mut s.plane_height, -0.5..=2.5).suffix(" m").text("Screen plane height")).on_hover_text("Which height at your hero sits exactly on the glass. Lower = more of the scene in front of the screen.").changed();
            changed |= ui.add(egui::Slider::new(&mut s.parallax_gain, 0.5..=2.5).text("Parallax gain")).on_hover_text("1.0 is physically correct. Higher exaggerates how the view shifts as you move.").changed();
            changed |= ui.add(egui::Slider::new(&mut s.zoom, 14.0..=40.0).suffix(" mm/m").text("Zoom (mouse wheel)")).changed();
            changed |= ui.add(egui::Slider::new(&mut s.pitch_deg, 35.0..=80.0).suffix("°").text("Camera pitch")).changed();
            changed |= ui.add(egui::Slider::new(&mut s.edge_fade, 0.0..=0.2).text("Edge fade")).on_hover_text("Darkens the window border so things in front of the glass aren't cut by a hard edge.").changed();
            changed |= ui.add(egui::Slider::new(&mut s.smoothing, 0.0..=1.0).text("Tracking smoothing")).changed();
            changed |= ui.add(egui::Slider::new(&mut s.ipd_mm, 54.0..=72.0).suffix(" mm").text("Your eye spacing (IPD)")).changed();
            changed |= ui.checkbox(&mut s.flip_x, "Flip head left/right").changed();
            ui.separator();
            ui.label(egui::RichText::new("Graphics & sound").color(GOLD).size(15.0));
            changed |= ui.checkbox(&mut s.shadows, "Lantern shadows").changed();
            changed |= ui.add(egui::Slider::new(&mut s.bloom, 0.0..=1.5).text("Bloom")).changed();
            changed |= ui.add(egui::Slider::new(&mut s.exposure, 0.5..=2.0).text("Brightness")).changed();
            changed |= ui.add(egui::Slider::new(&mut s.render_scale, 0.5..=1.0).text("Render scale")).changed();
            changed |= ui.add(egui::Slider::new(&mut s.master_volume, 0.0..=1.0).text("Volume")).changed();
            changed |= ui.add(egui::Slider::new(&mut s.music_volume, 0.0..=1.0).text("Ambience")).changed();
            changed |= ui.checkbox(&mut s.show_fps, "Show frame rate").changed();
            ui.horizontal(|ui| {
                if ui.button("Fullscreen (F)").clicked() {
                    actions.push(UiAction::ToggleFullscreen);
                }
                if ui.button("Defaults").clicked() {
                    let keep = (s.seat, s.seen_help, s.source);
                    *s = Settings::default();
                    s.seat = keep.0;
                    s.seen_help = keep.1;
                    s.source = keep.2;
                    changed = true;
                }
                if ui.button("New game").clicked() {
                    actions.push(UiAction::NewGame);
                }
                if ui.button("Quit").clicked() {
                    actions.push(UiAction::Quit);
                }
            });
            if changed {
                actions.push(UiAction::SettingsChanged);
            }
        });
        self.show_menu = open;
    }

    fn debug(&self, ctx: &egui::Context, st: &Status, view: &View) {
        egui::Window::new("Tracking & render stats").anchor(Align2::LEFT_BOTTOM, vec2(14.0, -14.0)).resizable(false).show(ctx, |ui| {
            ui.monospace(format!("render      {:.0} fps", st.fps));
            ui.monospace(format!("camera      {} · {:.0} fps · vision {:.1} ms", st.camera_name, st.camera_fps, st.vision_ms));
            ui.monospace(format!("prediction  {:.0} ms ahead", st.latency_ms));
            ui.monospace(format!("eye (mm)    x {:+.0}  y {:+.0}  z {:.0}", st.eye.x, st.eye.y, st.eye.z));
            ui.monospace(format!("window (mm) {:.0} × {:.0}", view.win.width(), view.win.height()));
            ui.monospace(format!("hero head   {:+.0} mm from the glass", st.popout_hero_mm));
            ui.monospace(format!("draws {} · tris {:.1}M · lights {} · particles {}", st.draws, st.tris as f64 / 1e6, st.lights, st.particles));
            if let Some(tex) = st.preview {
                ui.image((tex, st.preview_size));
            }
        });
    }
}

fn fmt_time(t: f32) -> String {
    let s = t as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

fn item_cell(ui: &mut egui::Ui, it: Option<&Item>, placeholder: &str, w: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 46.0), egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(3), Color32::from_rgb(22, 18, 15));
    match it {
        Some(it) => {
            let c = rgb(it.rarity.color());
            p.rect_stroke(r, CornerRadius::same(3), Stroke::new(if resp.hovered() { 2.0 } else { 1.0 }, c), StrokeKind::Inside);
            let short: String = it.base.chars().take(14).collect();
            p.text(r.center() - vec2(0.0, 7.0), Align2::CENTER_CENTER, slot_glyph(it), FontId::proportional(15.0), c);
            p.text(r.center() + vec2(0.0, 11.0), Align2::CENTER_CENTER, short, FontId::proportional(9.5), c.gamma_multiply(0.85));
        }
        None => {
            p.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, Color32::from_rgb(60, 52, 44)), StrokeKind::Inside);
            p.text(r.center(), Align2::CENTER_CENTER, placeholder, FontId::proportional(10.0), Color32::from_rgb(90, 80, 70));
        }
    }
    resp
}

fn slot_glyph(it: &Item) -> &'static str {
    use crate::game::items::Slot;
    match it.slot {
        Slot::Weapon => "WPN",
        Slot::Armor => "ARM",
        Slot::Helm => "HLM",
        Slot::Boots => "BTS",
        Slot::Ring => "RNG",
        Slot::Amulet => "AMU",
    }
}

fn item_tooltip(ui: &mut egui::Ui, it: &Item, eq: Option<&Item>) {
    ui.label(egui::RichText::new(&it.name).size(16.0).color(rgb(it.rarity.color())));
    for l in it.lines() {
        ui.label(l);
    }
    if let Some(f) = it.flavor {
        ui.label(egui::RichText::new(f).italics().color(Color32::from_rgb(200, 150, 80)));
    }
    if let Some(e) = eq {
        let d = it.score() - e.score();
        let (s, c) = if d > 0.5 { ("Upgrade", Color32::from_rgb(110, 230, 120)) } else if d < -0.5 { ("Downgrade", Color32::from_rgb(230, 110, 100)) } else { ("Similar", Color32::GRAY) };
        ui.label(egui::RichText::new(format!("{s} over {}", e.name)).color(c));
    }
}

fn draw_icon(p: &egui::Painter, r: Rect, s: Option<Skill>) {
    let c = r.center();
    let k = r.width() / 54.0;
    match s {
        None => {
            let st = Stroke::new(3.0 * k, Color32::from_rgb(210, 215, 225));
            p.line_segment([c + vec2(-14.0, 14.0) * k, c + vec2(14.0, -14.0) * k], st);
            p.line_segment([c + vec2(-6.0, 2.0) * k, c + vec2(-2.0, 6.0) * k], Stroke::new(4.0 * k, Color32::from_rgb(200, 160, 70)));
        }
        Some(Skill::Fireball) => {
            p.circle_filled(c + vec2(3.0, -3.0) * k, 11.0 * k, Color32::from_rgb(255, 120, 30));
            p.circle_filled(c + vec2(4.0, -4.0) * k, 6.0 * k, Color32::from_rgb(255, 230, 140));
            for i in 0..3 {
                let o = vec2(-6.0 - i as f32 * 4.0, 6.0 + i as f32 * 4.0) * k;
                p.circle_filled(c + o, (5.0 - i as f32) * k, Color32::from_rgba_unmultiplied(255, 90, 20, 180 - i * 50));
            }
        }
        Some(Skill::FrostNova) => {
            p.circle_stroke(c, 15.0 * k, Stroke::new(3.0 * k, Color32::from_rgb(140, 210, 255)));
            for i in 0..6 {
                let a = i as f32 / 6.0 * std::f32::consts::TAU;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * 4.0 * k, c + d * 11.0 * k], Stroke::new(2.0 * k, Color32::from_rgb(200, 240, 255)));
            }
        }
        Some(Skill::Leap) => {
            let pts: Vec<Pos2> = (0..=10).map(|i| {
                let t = i as f32 / 10.0;
                c + vec2(-16.0 + 32.0 * t, 10.0 - 26.0 * t * (1.0 - t) * 2.0) * k
            }).collect();
            p.add(egui::Shape::line(pts, Stroke::new(3.0 * k, Color32::from_rgb(230, 210, 170))));
            p.circle_filled(c + vec2(16.0, 10.0) * k, 3.5 * k, Color32::from_rgb(230, 210, 170));
        }
        Some(Skill::ChainLightning) => {
            let pts = [vec2(-14.0, -14.0), vec2(-2.0, -4.0), vec2(-8.0, 0.0), vec2(6.0, 8.0), vec2(0.0, 10.0), vec2(14.0, 16.0)];
            p.add(egui::Shape::line(pts.iter().map(|v| c + *v * k).collect(), Stroke::new(3.0 * k, Color32::from_rgb(180, 180, 255))));
        }
        Some(Skill::Meteor) => {
            p.line_segment([c + vec2(-14.0, -14.0) * k, c + vec2(2.0, 2.0) * k], Stroke::new(6.0 * k, Color32::from_rgba_unmultiplied(255, 100, 20, 140)));
            p.circle_filled(c + vec2(5.0, 5.0) * k, 9.0 * k, Color32::from_rgb(110, 60, 40));
            p.circle_stroke(c + vec2(5.0, 5.0) * k, 9.0 * k, Stroke::new(2.0 * k, Color32::from_rgb(255, 140, 40)));
        }
    }
}

/// The game's egui look: dark leather and brass.
pub fn style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = Color32::from_rgb(16, 13, 11);
    visuals.panel_fill = visuals.window_fill;
    visuals.window_stroke = Stroke::new(1.0, Color32::from_rgb(140, 110, 60));
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(40, 32, 26);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(70, 52, 34);
    visuals.selection.bg_fill = Color32::from_rgb(140, 90, 40);
    ctx.set_visuals(visuals);
}

pub fn help(ctx: &egui::Context, open: &mut bool) {
    egui::Window::new("Controls").open(open).resizable(false).collapsible(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
        egui::Grid::new("keys").num_columns(2).spacing([28.0, 5.0]).show(ui, |ui| {
            let row = |ui: &mut egui::Ui, a: &str, b: &str| {
                ui.label(egui::RichText::new(a).color(GOLD));
                ui.label(b);
                ui.end_row();
            };
            row(ui, "Left click", "Move · attack · pick up · open chests · use shrines and stairs");
            row(ui, "Hold left click", "Keep walking toward the cursor / keep attacking");
            row(ui, "Shift + left click", "Attack in place");
            row(ui, "Right click", "Fireball");
            row(ui, "1 2 3 4", "Frost Nova · Leap · Chain Lightning · Meteor (unlock as you level)");
            row(ui, "Q / E", "Healing / mana potion");
            row(ui, "I / C / Tab", "Inventory · character · map");
            row(ui, "Mouse wheel", "Zoom");
            row(ui, "T", "Head-coupled 3D on/off (compare with flat)");
            row(ui, "R", "Re-centre: tell the game where you normally sit");
            row(ui, "F2 / F3", "Head source (camera / mouse demo / fixed) · tracking stats");
            row(ui, "[ and ]", "Less / more depth");
            row(ui, "F", "Fullscreen");
            row(ui, "Esc", "Close panels · settings");
        });
        ui.separator();
        ui.label("The 3D comes from your head position: the screen is a window into the dungeon. Tall things — your hero, monsters, spells, loot beams, the meteor — stand out in front of the glass; the floor and the chasms sink behind it. Lean left and right and look around them.");
    });
}
