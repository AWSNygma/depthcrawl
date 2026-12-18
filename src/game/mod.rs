//! Game simulation: the hero, monsters, combat, skills, loot and the four levels.

pub mod bot;
pub mod draw;
pub mod items;
pub mod level;
pub mod monsters;
pub mod particles;
pub mod rng;

use glam::{Quat, Vec3};

use crate::anim::{Act, Anim};
use crate::audio::{Ambience, Sfx};
use crate::models::Lib;
use crate::render::MeshId;
use crate::view::{ray_capsule, ray_plane_y};
use items::{Item, Rarity, Slot, Stats, compute_stats, roll_item};
use level::{Level, PropKind, Theme, Tile, tile_of, world_of};
use monsters::{MonsterDef, MonsterKind, ProjKind, Style};
use particles::{Burst, P, Particles};
use rng::Rng;

pub const INVENTORY_SIZE: usize = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skill {
    Fireball,
    FrostNova,
    Leap,
    ChainLightning,
    Meteor,
}

pub const SKILLS: [Skill; 5] = [Skill::Fireball, Skill::FrostNova, Skill::Leap, Skill::ChainLightning, Skill::Meteor];

impl Skill {
    pub fn name(self) -> &'static str {
        match self {
            Skill::Fireball => "Fireball",
            Skill::FrostNova => "Frost Nova",
            Skill::Leap => "Leap",
            Skill::ChainLightning => "Chain Lightning",
            Skill::Meteor => "Meteor",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Skill::Fireball => "RMB",
            Skill::FrostNova => "1",
            Skill::Leap => "2",
            Skill::ChainLightning => "3",
            Skill::Meteor => "4",
        }
    }
    pub fn mana(self) -> f32 {
        match self {
            Skill::Fireball => 8.0,
            Skill::FrostNova => 16.0,
            Skill::Leap => 12.0,
            Skill::ChainLightning => 18.0,
            Skill::Meteor => 35.0,
        }
    }
    pub fn cooldown(self) -> f32 {
        match self {
            Skill::Fireball => 0.35,
            Skill::FrostNova => 4.0,
            Skill::Leap => 3.5,
            Skill::ChainLightning => 1.2,
            Skill::Meteor => 7.0,
        }
    }
    pub fn unlock(self) -> u32 {
        match self {
            Skill::Fireball => 1,
            Skill::FrostNova => 2,
            Skill::Leap => 3,
            Skill::ChainLightning => 4,
            Skill::Meteor => 6,
        }
    }
    pub fn describe(self) -> &'static str {
        match self {
            Skill::Fireball => "Hurl an exploding ball of fire.",
            Skill::FrostNova => "A ring of ice that damages and freezes everything around you.",
            Skill::Leap => "Leap toward the cursor and crash down on your enemies.",
            Skill::ChainLightning => "Lightning that arcs between up to six enemies.",
            Skill::Meteor => "Call a burning star down from the sky — right past your face.",
        }
    }
    pub fn color(self) -> [u8; 3] {
        match self {
            Skill::Fireball => [255, 120, 40],
            Skill::FrostNova => [120, 200, 255],
            Skill::Leap => [220, 200, 160],
            Skill::ChainLightning => [170, 170, 255],
            Skill::Meteor => [255, 80, 20],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    None,
    Move(Vec3),
    Attack(u32),
    Pickup(u32),
    Interact(usize),
    Stairs,
}

#[derive(Clone, Copy, Debug)]
pub struct Swing {
    pub t: f32,
    pub dur: f32,
    pub hit: bool,
    pub dir: Vec3,
    pub target: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
pub struct Cast {
    pub skill: Skill,
    pub t: f32,
    pub dur: f32,
    pub at: Vec3,
    pub target: Option<u32>,
    pub fired: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Leap {
    pub from: Vec3,
    pub to: Vec3,
    pub t: f32,
    pub dur: f32,
}

pub struct Player {
    pub pos: Vec3,
    pub yaw: f32,
    pub height: f32,
    pub hp: f32,
    pub mana: f32,
    pub level: u32,
    pub xp: u32,
    pub gold: u32,
    pub equip: [Option<Item>; 6],
    pub inventory: Vec<Item>,
    pub potions_hp: u32,
    pub potions_mana: u32,
    pub anim: Anim,
    pub order: Order,
    pub path: Vec<Vec3>,
    pub path_goal: Vec3,
    pub repath: f32,
    pub swing: Option<Swing>,
    pub cast: Option<Cast>,
    pub leap: Option<Leap>,
    pub cooldowns: [f32; 5],
    pub flash: f32,
    pub dead: bool,
    pub fury: f32,
    pub stats: Stats,
    pub step_t: f32,
    pub speed_now: f32,
    pub potion_cd: f32,
    pub kills: u32,
    pub hurt_flash: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MState {
    Idle,
    Chase,
    Attack { t: f32, hit: bool, aim: Vec3 },
    Rise { t: f32 },
    Dead { t: f32 },
}

pub struct Monster {
    pub id: u32,
    pub kind: MonsterKind,
    pub def: MonsterDef,
    pub name: String,
    pub pos: Vec3,
    pub yaw: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub dmg: f32,
    pub champion: bool,
    pub state: MState,
    pub anim: Anim,
    pub aggro: bool,
    pub flash: f32,
    pub frozen: f32,
    pub chill: f32,
    pub knock: Vec3,
    pub cd: f32,
    pub think: f32,
    pub strafe: f32,
    pub summon_t: f32,
    pub special_t: f32,
    pub special2_t: f32,
    pub phase: u8,
    pub hover_bob: f32,
    pub xp_given: bool,
    pub level: u32,
    pub burn: f32,
}

impl Monster {
    pub fn alive(&self) -> bool {
        !matches!(self.state, MState::Dead { .. })
    }
    pub fn radius(&self, lib: &Lib) -> f32 {
        lib.skin(self.def.skin).radius * self.def.scale
    }
    pub fn height(&self, lib: &Lib) -> f32 {
        lib.skin(self.def.skin).height * self.def.scale
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Projectile {
    pub pos: Vec3,
    pub vel: Vec3,
    pub kind: ProjKind,
    pub from_player: bool,
    pub dmg: f32,
    pub life: f32,
    pub radius: f32,
    pub aoe: f32,
    pub alive: bool,
    pub age: f32,
}

#[derive(Clone, Debug)]
pub enum EffectKind {
    /// Expanding ring on the floor.
    Shock { radius: f32, color: [f32; 3] },
    Nova { radius: f32, hit: Vec<u32> },
    /// Slam warning circle (monster attack) that fills up before impact.
    Telegraph { radius: f32 },
    Meteor { from: Vec3, radius: f32, dmg: f32, player: bool },
    Burning { radius: f32, dps: f32, player: bool },
    Lightning { points: Vec<Vec3> },
    Flash { color: [f32; 3], radius: f32, intensity: f32 },
    LevelUp,
    Portal,
}

#[derive(Clone, Debug)]
pub struct Effect {
    pub kind: EffectKind,
    pub pos: Vec3,
    pub t: f32,
    pub dur: f32,
}

#[derive(Clone, Debug)]
pub enum Loot {
    Gold(u32),
    PotionHp,
    PotionMana,
    Item(Item),
}

pub struct GroundItem {
    pub id: u32,
    pub pos: Vec3,
    pub from: Vec3,
    pub t: f32,
    pub loot: Loot,
    pub yaw: f32,
}

impl GroundItem {
    pub fn label(&self) -> (String, [u8; 3]) {
        match &self.loot {
            Loot::Gold(n) => (format!("{n} Gold"), [230, 200, 90]),
            Loot::PotionHp => ("Healing Potion".into(), [255, 110, 100]),
            Loot::PotionMana => ("Mana Potion".into(), [120, 150, 255]),
            Loot::Item(it) => (it.name.clone(), it.rarity.color()),
        }
    }
    /// Position along the toss arc.
    pub fn render_pos(&self) -> Vec3 {
        let k = (self.t / 0.6).min(1.0);
        let p = self.from.lerp(self.pos, k);
        p + Vec3::Y * (4.0 * k * (1.0 - k) * 1.6)
    }
}

pub struct Debris {
    pub mesh: MeshId,
    pub pos: Vec3,
    pub vel: Vec3,
    pub rot: Quat,
    pub spin: Vec3,
    pub scale: Vec3,
    pub local: glam::Mat4,
    pub life: f32,
    pub age: f32,
    pub tint: [f32; 3],
}

pub struct FloatText {
    pub pos: Vec3,
    pub text: String,
    pub color: [u8; 3],
    pub t: f32,
    pub size: f32,
    pub drift: Vec3,
}

#[derive(Clone, Debug)]
pub enum Event {
    Sound(Sfx, Vec3, f32),
    Ambience(Ambience),
    Message(String, [u8; 3]),
    Banner(String, String),
    Shake(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GameState {
    Title,
    Playing,
    Dead { t: f32 },
    Transition { t: f32, to: usize, done: bool },
    Victory { t: f32 },
}

#[derive(Default, Clone, Debug)]
pub struct Input {
    pub ray: Option<(Vec3, Vec3)>,
    pub lmb: bool,
    pub lmb_pressed: bool,
    pub rmb: bool,
    pub rmb_pressed: bool,
    pub shift: bool,
    pub skill: [bool; 5],
    pub potion_hp: bool,
    pub potion_mana: bool,
    pub over_ui: bool,
    pub label_hover: Option<u32>,
    /// World direction out of the screen toward the viewer.
    pub toward_viewer: Vec3,
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Hover {
    pub monster: Option<u32>,
    pub item: Option<u32>,
    pub prop: Option<usize>,
    pub stairs: bool,
    pub ground: Option<Vec3>,
}

pub struct Game {
    pub level: Level,
    pub depth: usize,
    pub player: Player,
    pub monsters: Vec<Monster>,
    pub projectiles: Vec<Projectile>,
    pub effects: Vec<Effect>,
    pub loot: Vec<GroundItem>,
    pub debris: Vec<Debris>,
    pub particles: Particles,
    pub floats: Vec<FloatText>,
    pub events: Vec<Event>,
    pub rng: Rng,
    pub time: f32,
    pub state: GameState,
    pub hover: Hover,
    pub flow: Vec<u16>,
    flow_t: f32,
    next_id: u32,
    pub boss: Option<u32>,
    pub boss_awake: bool,
    pub seed: u64,
    pub shake: f32,
    pub screen_flash: [f32; 4],
    pending: Vec<Monster>,
    pub ambient_t: f32,
    pub toward_viewer: Vec3,
}

fn yaw_of(d: Vec3) -> f32 {
    d.x.atan2(d.z)
}

fn angle_diff(a: f32, b: f32) -> f32 {
    let mut d = b - a;
    while d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    while d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d
}

fn turn_toward(yaw: &mut f32, target: f32, rate: f32) {
    let d = angle_diff(*yaw, target);
    *yaw += d.clamp(-rate, rate);
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

pub fn xp_for(level: u32) -> u32 {
    (100.0 * (level as f32).powf(1.5)) as u32
}

impl Game {
    pub fn new(seed: u64) -> Game {
        let level = Level::generate(0, seed);
        let mut equip: [Option<Item>; 6] = Default::default();
        equip[Slot::Weapon.index()] = Some(Item::starter_sword());
        equip[Slot::Armor.index()] = Some(Item::starter_armor());
        let stats = compute_stats(1, &equip);
        let player = Player {
            pos: level.start,
            yaw: 0.6,
            height: 0.0,
            hp: stats.max_life,
            mana: stats.max_mana,
            level: 1,
            xp: 0,
            gold: 0,
            equip,
            inventory: Vec::new(),
            potions_hp: 3,
            potions_mana: 2,
            anim: Anim::default(),
            order: Order::None,
            path: Vec::new(),
            path_goal: Vec3::ZERO,
            repath: 0.0,
            swing: None,
            cast: None,
            leap: None,
            cooldowns: [0.0; 5],
            flash: 0.0,
            dead: false,
            fury: 0.0,
            stats,
            step_t: 0.0,
            speed_now: 0.0,
            potion_cd: 0.0,
            kills: 0,
            hurt_flash: 0.0,
        };
        let mut g = Game {
            level,
            depth: 0,
            player,
            monsters: Vec::new(),
            projectiles: Vec::new(),
            effects: Vec::new(),
            loot: Vec::new(),
            debris: Vec::new(),
            particles: Particles::default(),
            floats: Vec::new(),
            events: Vec::new(),
            rng: Rng::new(seed ^ 0xabcdef),
            time: 0.0,
            state: GameState::Title,
            hover: Hover::default(),
            flow: Vec::new(),
            flow_t: 0.0,
            next_id: 1,
            boss: None,
            boss_awake: false,
            seed,
            shake: 0.0,
            screen_flash: [0.0; 4],
            pending: Vec::new(),
            ambient_t: 0.0,
            toward_viewer: Vec3::new(0.0, 0.85, 0.5),
        };
        g.spawn_level_monsters();
        g
    }

    pub fn ambience(&self) -> Ambience {
        match self.state {
            GameState::Title => Ambience::Title,
            _ if self.boss_awake => Ambience::Boss,
            _ => match self.level.theme {
                Theme::Crypt => Ambience::Crypt,
                Theme::Caverns => Ambience::Caverns,
                Theme::Hellforge => Ambience::Hellforge,
                Theme::Abyss => Ambience::Abyss,
            },
        }
    }

    pub fn begin(&mut self) {
        if self.state == GameState::Title {
            self.state = GameState::Playing;
            self.events.push(Event::Ambience(self.ambience()));
            self.events.push(Event::Banner(self.level.theme.name().into(), self.level.theme.subtitle().into()));
        }
    }

    fn new_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    fn spawn_level_monsters(&mut self) {
        self.monsters.clear();
        self.boss = None;
        self.boss_awake = false;
        let spawns = self.level.spawns.clone();
        for s in spawns {
            let m = self.make_monster(s.kind, s.pos, s.champion);
            self.monsters.push(m);
        }
        if let Some(r) = self.level.boss_room {
            let (cx, cy) = r.centre();
            let m = self.make_monster(MonsterKind::Malgrath, world_of(cx, cy) + Vec3::new(0.0, 0.0, 3.0), false);
            self.boss = Some(m.id);
            self.monsters.push(m);
        }
    }

    pub fn make_monster(&mut self, kind: MonsterKind, pos: Vec3, champion: bool) -> Monster {
        let def = kind.def();
        let lvl = 1 + self.depth as u32 * 3 + if def.unique { 2 } else { 0 };
        let depth_k = 1.0 + self.depth as f32 * 0.12;
        let hp_k = if champion { 2.6 } else { 1.0 } * 1.3 * depth_k;
        let dmg_k = if champion { 1.35 } else { 1.0 } * 1.55 * depth_k;
        let id = self.new_id();
        let name = if champion { format!("{} Champion", def.name) } else { def.name.to_string() };
        let mut anim = Anim { style: def.anim_style, ..Default::default() };
        anim.time = self.rng.range(0.0, 10.0);
        Monster {
            id,
            kind,
            def,
            name,
            pos,
            yaw: self.rng.range(0.0, std::f32::consts::TAU),
            hp: def.hp * hp_k,
            max_hp: def.hp * hp_k,
            dmg: def.dmg * dmg_k,
            champion,
            state: MState::Idle,
            anim,
            aggro: false,
            flash: 0.0,
            frozen: 0.0,
            chill: 0.0,
            knock: Vec3::ZERO,
            cd: self.rng.range(0.2, 1.0),
            think: self.rng.range(0.0, 0.3),
            strafe: if self.rng.chance(0.5) { 1.0 } else { -1.0 },
            summon_t: 6.0,
            special_t: 5.0,
            special2_t: 9.0,
            phase: 0,
            hover_bob: self.rng.range(0.0, std::f32::consts::TAU),
            xp_given: false,
            level: lvl,
            burn: 0.0,
        }
    }

    fn start_level(&mut self, depth: usize) {
        self.depth = depth;
        self.level = Level::generate(depth, self.seed.wrapping_add(depth as u64 * 1013));
        self.projectiles.clear();
        self.effects.clear();
        self.loot.clear();
        self.debris.clear();
        self.particles.list.clear();
        self.floats.clear();
        self.player.pos = self.level.start;
        self.player.order = Order::None;
        self.player.path.clear();
        self.player.leap = None;
        self.player.swing = None;
        self.player.cast = None;
        self.spawn_level_monsters();
        self.events.push(Event::Ambience(self.ambience()));
        self.events.push(Event::Banner(self.level.theme.name().into(), self.level.theme.subtitle().into()));
    }

    fn sound(&mut self, s: Sfx, at: Vec3, vol: f32) {
        self.events.push(Event::Sound(s, at, vol));
    }

    fn float(&mut self, pos: Vec3, text: String, color: [u8; 3], size: f32) {
        let drift = Vec3::new(self.rng.range(-0.4, 0.4), 0.0, self.rng.range(-0.4, 0.4));
        self.floats.push(FloatText { pos, text, color, t: 0.0, size, drift });
    }

    fn message(&mut self, s: impl Into<String>, color: [u8; 3]) {
        self.events.push(Event::Message(s.into(), color));
    }

    pub fn monster_index(&self, id: u32) -> Option<usize> {
        self.monsters.iter().position(|m| m.id == id)
    }

    pub fn refresh_stats(&mut self) {
        let mut s = compute_stats(self.player.level, &self.player.equip);
        if self.player.fury > 0.0 {
            s.dmg_min *= 1.3;
            s.dmg_max *= 1.3;
            s.spell_power += 0.3;
        }
        self.player.stats = s;
        self.player.hp = self.player.hp.min(s.max_life);
        self.player.mana = self.player.mana.min(s.max_mana);
    }

    // ------------------------------------------------------------------ input & hover

    fn compute_hover(&mut self, input: &Input, lib: &Lib) {
        let mut h = Hover::default();
        let Some((o, d)) = input.ray else {
            self.hover = h;
            return;
        };
        if input.over_ui {
            self.hover = h;
            return;
        }
        h.ground = ray_plane_y(o, d, 0.0);
        let mut best = f32::MAX;
        for m in &self.monsters {
            if !m.alive() || matches!(m.state, MState::Rise { .. }) {
                continue;
            }
            let lift = if m.def.skin == crate::models::SkinId::Bat || m.def.skin == crate::models::SkinId::Gazer { 0.6 } else { 0.0 };
            if let Some(t) = ray_capsule(o, d, m.pos + Vec3::Y * lift, m.height(lib), m.radius(lib) + 0.25)
                && t < best {
                    best = t;
                    h.monster = Some(m.id);
                }
        }
        if let Some(id) = input.label_hover {
            h.item = Some(id);
        } else {
            let mut best_i = 0.7f32;
            for it in &self.loot {
                let p = it.pos + Vec3::Y * 0.15;
                let t = (p - o).dot(d);
                let dist = (o + d * t - p).length();
                if dist < best_i && it.t > 0.6 {
                    best_i = dist;
                    h.item = Some(it.id);
                }
            }
        }
        for (i, p) in self.level.props.iter().enumerate() {
            let interactive = matches!(p.kind, PropKind::Chest | PropKind::Shrine) && !p.used || p.kind.breakable() && p.alive;
            if !interactive {
                continue;
            }
            let c = p.pos + Vec3::Y * 0.5;
            let t = (c - o).dot(d);
            if (o + d * t - c).length() < 0.75 {
                h.prop = Some(i);
            }
        }
        if let Some(g) = h.ground
            && self.level.tile_at(g) == Tile::StairsDown {
                h.stairs = true;
            }
        if h.monster.is_some() {
            h.item = None;
            h.prop = None;
        }
        self.hover = h;
    }

    fn handle_input(&mut self, input: &Input) {
        let p = &mut self.player;
        if p.dead {
            return;
        }
        if input.potion_hp {
            self.drink(true);
        }
        if input.potion_mana {
            self.drink(false);
        }
        let ground = self.hover.ground;
        // Skills.
        for (i, &pressed) in input.skill.iter().enumerate() {
            let held = i == 0 && input.rmb;
            if pressed || held {
                let target = self.hover.monster.and_then(|id| self.monster_index(id)).map(|mi| self.monsters[mi].pos);
                let at = target.or(ground);
                if let Some(at) = at {
                    self.try_cast(SKILLS[i], at, self.hover.monster, pressed);
                }
            }
        }
        if input.over_ui && input.lmb_pressed {
            return;
        }
        if input.lmb_pressed {
            if input.shift {
                if let Some(g) = ground {
                    self.attack_in_place(g);
                }
            } else if let Some(id) = self.hover.monster {
                self.player.order = Order::Attack(id);
            } else if let Some(id) = self.hover.item {
                self.player.order = Order::Pickup(id);
            } else if let Some(pi) = self.hover.prop {
                self.player.order = Order::Interact(pi);
            } else if self.hover.stairs {
                self.player.order = Order::Stairs;
            } else if let Some(g) = ground {
                self.player.order = Order::Move(g);
            }
        } else if input.lmb {
            match self.player.order {
                Order::Attack(_) | Order::Pickup(_) | Order::Interact(_) | Order::Stairs => {}
                _ => {
                    if input.shift {
                        if let Some(g) = ground {
                            self.attack_in_place(g);
                        }
                    } else if let Some(g) = ground {
                        self.player.order = Order::Move(g);
                    }
                }
            }
        } else if let Order::Attack(_) = self.player.order {
            // Released: finish the current swing, then stop.
            if self.player.swing.is_none() {
                self.player.order = Order::None;
            }
        }
    }

    fn attack_in_place(&mut self, at: Vec3) {
        let p = &mut self.player;
        p.order = Order::None;
        p.path.clear();
        if p.swing.is_none() && p.cast.is_none() && p.leap.is_none() {
            let dir = flat(at - p.pos).normalize_or(Vec3::Z);
            self.start_swing(dir, None);
        }
    }

    fn start_swing(&mut self, dir: Vec3, target: Option<u32>) {
        let p = &mut self.player;
        let dur = 1.0 / p.stats.attack_speed.max(0.3);
        p.swing = Some(Swing { t: 0.0, dur, hit: false, dir, target });
        p.anim.start(Act::Swing);
        let pos = p.pos;
        self.sound(Sfx::Swing, pos, 0.6);
    }

    fn drink(&mut self, hp: bool) {
        let p = &mut self.player;
        if p.potion_cd > 0.0 {
            return;
        }
        let pos = p.pos;
        if hp {
            if p.potions_hp == 0 || p.hp >= p.stats.max_life {
                return;
            }
            p.potions_hp -= 1;
            p.hp = (p.hp + p.stats.max_life * 0.5).min(p.stats.max_life);
        } else {
            if p.potions_mana == 0 || p.mana >= p.stats.max_mana {
                return;
            }
            p.potions_mana -= 1;
            p.mana = (p.mana + p.stats.max_mana * 0.6).min(p.stats.max_mana);
        }
        p.potion_cd = 0.6;
        self.sound(Sfx::Potion, pos, 0.8);
        let col = if hp { [1.0, 0.2, 0.15, 1.0] } else { [0.2, 0.4, 1.0, 1.0] };
        self.particles.burst(&mut self.rng, pos + Vec3::Y * 0.3, Vec3::Y, &Burst { n: 30, speed: (0.5, 2.0), up: 2.0, spread: 0.6, life: (0.6, 1.2), size: (0.09, 0.0), color0: col, color1: [col[0], col[1], col[2], 0.0], gravity: -1.0, drag: 1.0, kind: 2.0, jitter: 0.4, ..Default::default() });
    }

    fn try_cast(&mut self, skill: Skill, at: Vec3, target: Option<u32>, pressed: bool) {
        let si = SKILLS.iter().position(|s| *s == skill).unwrap();
        let p = &self.player;
        if p.leap.is_some() || p.cast.is_some() {
            return;
        }
        if p.level < skill.unlock() {
            if pressed {
                self.message(format!("{} unlocks at level {}", skill.name(), skill.unlock()), [200, 180, 160]);
                self.sound(Sfx::Error, self.player.pos, 0.5);
            }
            return;
        }
        if p.cooldowns[si] > 0.0 {
            return;
        }
        if p.mana < skill.mana() {
            if pressed {
                self.message("Not enough mana", [120, 150, 255]);
                self.sound(Sfx::Error, self.player.pos, 0.5);
            }
            return;
        }
        let p = &mut self.player;
        p.mana -= skill.mana();
        p.cooldowns[si] = skill.cooldown();
        p.swing = None;
        p.path.clear();
        if let Order::Move(_) = p.order {
            p.order = Order::None;
        }
        let dir = flat(at - p.pos).normalize_or(Vec3::Z);
        p.yaw = yaw_of(dir);
        match skill {
            Skill::Leap => {
                let mut to = at;
                let d = flat(to - p.pos);
                if d.length() > 9.0 {
                    to = p.pos + d.normalize() * 9.0;
                }
                // Back off along the line until we find somewhere to land.
                let from = p.pos;
                let mut k = 1.0;
                while k > 0.0 && !self.level.walkable_at(from.lerp(to, k)) {
                    k -= 0.05;
                }
                let to = from.lerp(to, k.max(0.0));
                let p = &mut self.player;
                p.leap = Some(Leap { from, to, t: 0.0, dur: 0.75 });
                p.anim.start(Act::Cast);
                self.sound(Sfx::Leap, from, 0.9);
            }
            _ => {
                let dur = match skill {
                    Skill::Meteor => 0.55,
                    Skill::FrostNova => 0.4,
                    _ => 0.32,
                };
                p.cast = Some(Cast { skill, t: 0.0, dur, at, target, fired: false });
                p.anim.start(Act::Cast);
            }
        }
    }

    fn spell_mult(&self) -> f32 {
        1.0 + self.player.stats.spell_power
    }

    fn fire_skill(&mut self, c: Cast) {
        let lvl = self.player.level as f32;
        let sp = self.spell_mult();
        let hand = self.player.pos + Vec3::Y * 1.25 + Vec3::new(self.player.yaw.sin(), 0.0, self.player.yaw.cos()) * 0.5;
        match c.skill {
            Skill::Fireball => {
                let aim = c.at + Vec3::Y * 1.1;
                let mut d = aim - hand;
                d.y *= 0.3;
                let vel = d.normalize_or(Vec3::Z) * 17.0;
                self.projectiles.push(Projectile { pos: hand, vel, kind: ProjKind::Fireball, from_player: true, dmg: (13.0 + 5.0 * lvl) * sp, life: 1.3, radius: 0.35, aoe: 2.4, alive: true, age: 0.0 });
                self.sound(Sfx::Fireball, hand, 0.8);
            }
            Skill::FrostNova => {
                let pos = self.player.pos;
                self.effects.push(Effect { kind: EffectKind::Nova { radius: 7.5, hit: Vec::new() }, pos, t: 0.0, dur: 0.55 });
                self.sound(Sfx::Frost, pos, 1.0);
                for i in 0..48 {
                    let a = i as f32 / 48.0 * std::f32::consts::TAU;
                    let d = Vec3::new(a.cos(), 0.0, a.sin());
                    self.particles.burst(&mut self.rng, pos + Vec3::Y * 0.4 + d * 0.6, d, &Burst { n: 3, speed: (9.0, 14.0), up: 0.15, spread: 0.12, life: (0.4, 0.7), size: (0.16, 0.02), color0: [0.6, 0.85, 1.5, 1.0], color1: [0.2, 0.4, 1.0, 0.0], drag: 3.0, kind: 1.0, ..Default::default() });
                }
            }
            Skill::ChainLightning => {
                let mut pts = vec![hand];
                let mut hit: Vec<u32> = Vec::new();
                let mut from = self.player.pos;
                let first = c.target.and_then(|id| self.monster_index(id)).filter(|&i| self.monsters[i].alive()).or_else(|| {
                    let mut best = None;
                    let mut bd = 14.0;
                    for (i, m) in self.monsters.iter().enumerate() {
                        if !m.alive() {
                            continue;
                        }
                        let d = (m.pos - c.at).length();
                        if d < 6.0 && (m.pos - self.player.pos).length() < 16.0 && d < bd {
                            bd = d;
                            best = Some(i);
                        }
                    }
                    best
                });
                let dmg = (17.0 + 5.5 * lvl) * sp;
                let mut cur = first;
                while let Some(i) = cur {
                    if hit.len() >= 6 {
                        break;
                    }
                    let m = &self.monsters[i];
                    let mp = m.pos + Vec3::Y * 1.0 * m.def.scale;
                    if !self.level.line_of_sight(from, m.pos) {
                        break;
                    }
                    pts.push(mp);
                    hit.push(m.id);
                    from = m.pos;
                    let dir = flat(m.pos - self.player.pos).normalize_or_zero();
                    self.damage_monster(i, dmg * (1.0 - hit.len() as f32 * 0.08), dir, false, 1);
                    let mut best = None;
                    let mut bd = 7.5;
                    for (j, o) in self.monsters.iter().enumerate() {
                        if !o.alive() || hit.contains(&o.id) {
                            continue;
                        }
                        let d = (o.pos - from).length();
                        if d < bd {
                            bd = d;
                            best = Some(j);
                        }
                    }
                    cur = best;
                }
                if pts.len() == 1 {
                    // Nothing to hit: crackle toward the cursor.
                    let d = flat(c.at - self.player.pos).normalize_or(Vec3::Z);
                    pts.push(hand + d * 6.0);
                }
                let mid = pts[pts.len() / 2];
                self.effects.push(Effect { kind: EffectKind::Lightning { points: pts }, pos: mid, t: 0.0, dur: 0.32 });
                self.sound(Sfx::Lightning, hand, 1.0);
            }
            Skill::Meteor => {
                let target = c.at;
                let toward = self.toward_viewer;
                let from = target + toward * 26.0 + Vec3::Y * 6.0 + Vec3::new(1.5, 0.0, -1.5);
                self.effects.push(Effect { kind: EffectKind::Meteor { from, radius: 4.2, dmg: (65.0 + 15.0 * lvl) * sp, player: true }, pos: target, t: 0.0, dur: 1.15 });
                self.effects.push(Effect { kind: EffectKind::Telegraph { radius: 4.2 }, pos: target, t: 0.0, dur: 1.15 });
                self.sound(Sfx::Meteor, target, 1.0);
            }
            Skill::Leap => {}
        }
    }

    // ------------------------------------------------------------------ update

    pub fn update(&mut self, dt: f32, input: &Input, lib: &Lib) {
        let dt = dt.min(1.0 / 20.0);
        self.time += dt;
        self.toward_viewer = input.toward_viewer;
        self.shake = (self.shake - dt * 3.0).max(0.0);
        for k in 0..4 {
            self.screen_flash[k] *= (-dt * 4.0).exp();
        }
        match self.state {
            GameState::Title => {
                self.player.anim.advance(dt, 0.0, 1.6);
                self.update_world(dt, lib, false);
                return;
            }
            GameState::Transition { t, to, done } => {
                let nt = t + dt;
                if nt > 0.9 && !done {
                    self.start_level(to);
                    self.state = GameState::Transition { t: nt, to, done: true };
                } else {
                    self.state = GameState::Transition { t: nt, to, done };
                }
                if nt > 1.8 {
                    self.state = GameState::Playing;
                }
                self.player.anim.advance(dt, 0.0, 1.6);
                return;
            }
            GameState::Dead { t } => {
                self.state = GameState::Dead { t: t + dt };
                self.player.anim.dead = (self.player.anim.dead + dt * 1.5).min(1.0);
                self.player.anim.advance(dt, 0.0, 1.6);
                self.update_world(dt, lib, true);
                if t > 2.5 && input.lmb_pressed {
                    self.respawn();
                }
                return;
            }
            GameState::Victory { t } => {
                self.state = GameState::Victory { t: t + dt };
                self.player.anim.advance(dt, 0.0, 1.6);
                self.update_world(dt, lib, true);
                if t > 1.0 && (t * 3.0) as i32 % 2 == 0 && self.rng.chance(0.08) {
                    let p = self.player.pos + Vec3::new(self.rng.range(-8.0, 8.0), self.rng.range(4.0, 8.0), self.rng.range(-8.0, 8.0));
                    self.firework(p);
                }
                return;
            }
            GameState::Playing => {}
        }
        self.compute_hover(input, lib);
        self.handle_input(input);
        self.update_player(dt, input, lib);
        self.update_world(dt, lib, true);
        self.level.reveal(self.player.pos, 13.0);
        if self.player.hp <= 0.0 && !self.player.dead {
            self.player.dead = true;
            self.player.hp = 0.0;
            self.player.swing = None;
            self.player.cast = None;
            self.player.leap = None;
            self.state = GameState::Dead { t: 0.0 };
            let pos = self.player.pos;
            self.sound(Sfx::Death, pos, 1.0);
            self.events.push(Event::Shake(0.6));
        }
    }

    fn respawn(&mut self) {
        let p = &mut self.player;
        p.dead = false;
        p.anim.dead = 0.0;
        p.hp = p.stats.max_life;
        p.mana = p.stats.max_mana;
        p.pos = self.level.start;
        p.order = Order::None;
        p.path.clear();
        let lost = p.gold / 10;
        p.gold -= lost;
        self.state = GameState::Playing;
        for m in &mut self.monsters {
            if m.alive() {
                m.aggro = false;
                m.hp = (m.hp + m.max_hp * if m.def.unique { 0.15 } else { 0.5 }).min(m.max_hp);
            }
        }
        self.boss_awake = false;
        self.events.push(Event::Ambience(self.ambience()));
        if lost > 0 {
            self.message(format!("You lost {lost} gold"), [230, 200, 90]);
        }
    }

    fn update_player(&mut self, dt: f32, input: &Input, lib: &Lib) {
        let st = self.player.stats;
        {
            let p = &mut self.player;
            p.hp = (p.hp + st.life_regen * dt).min(st.max_life);
            p.mana = (p.mana + st.mana_regen * dt).min(st.max_mana);
            for c in &mut p.cooldowns {
                *c = (*c - dt).max(0.0);
            }
            p.potion_cd = (p.potion_cd - dt).max(0.0);
            p.flash = (p.flash - dt * 5.0).max(0.0);
            p.hurt_flash = (p.hurt_flash - dt * 2.0).max(0.0);
            if p.fury > 0.0 {
                p.fury -= dt;
                if p.fury <= 0.0 {
                    self.refresh_stats();
                }
            }
        }

        // Leap in progress.
        if let Some(mut lp) = self.player.leap {
            lp.t += dt;
            let k = (lp.t / lp.dur).min(1.0);
            let pos = lp.from.lerp(lp.to, k);
            self.player.pos = pos;
            self.player.height = 4.0 * k * (1.0 - k) * 3.4;
            self.player.anim.tuck = (k * std::f32::consts::PI).sin();
            self.player.yaw = yaw_of(flat(lp.to - lp.from).normalize_or(Vec3::Z));
            self.player.anim.advance(dt, 0.0, 1.6);
            if k >= 1.0 {
                self.player.leap = None;
                self.player.height = 0.0;
                self.player.anim.tuck = 0.0;
                self.land(lp.to);
            } else {
                self.player.leap = Some(lp);
                if self.rng.chance(0.6) {
                    let at = self.player.pos + Vec3::Y * (self.player.height + 0.8);
                    self.particles.burst(&mut self.rng, at, Vec3::ZERO, &Burst { n: 2, speed: (0.2, 0.6), life: (0.3, 0.6), size: (0.18, 0.0), color0: [0.9, 0.8, 0.6, 0.5], color1: [0.5, 0.4, 0.3, 0.0], ..Default::default() });
                }
            }
            return;
        }

        // Casting.
        if let Some(mut c) = self.player.cast {
            c.t += dt;
            self.player.anim.act_t = (c.t / c.dur).min(1.0);
            let dir = flat(c.at - self.player.pos).normalize_or_zero();
            if dir.length() > 0.0 {
                turn_toward(&mut self.player.yaw, yaw_of(dir), dt * 20.0);
            }
            if !c.fired && c.t >= c.dur * 0.45 {
                c.fired = true;
                self.fire_skill(c);
            }
            if c.t >= c.dur {
                self.player.cast = None;
                self.player.anim.act = Act::None;
            } else {
                self.player.cast = Some(c);
            }
            self.player.anim.advance(dt, 0.0, 1.6);
            return;
        }

        // Swinging.
        if let Some(mut s) = self.player.swing {
            s.t += dt;
            self.player.anim.act_t = (s.t / s.dur).min(1.0);
            turn_toward(&mut self.player.yaw, yaw_of(s.dir), dt * 25.0);
            if !s.hit && s.t >= s.dur * 0.48 {
                s.hit = true;
                self.resolve_swing(s, lib);
            }
            if s.t >= s.dur {
                self.player.swing = None;
                self.player.anim.act = Act::None;
                if !input.lmb
                    && let Order::Attack(_) = self.player.order {
                        self.player.order = Order::None;
                    }
            } else {
                self.player.swing = Some(s);
            }
            self.player.anim.advance(dt, 0.0, 1.6);
            return;
        }

        // Orders.
        let speed = 5.2 * (1.0 + st.move_speed);
        let mut goal: Option<Vec3> = None;
        let mut arrive = 0.15;
        match self.player.order.clone() {
            Order::None => {}
            Order::Move(g) => goal = Some(g),
            Order::Attack(id) => match self.monster_index(id) {
                Some(i) if self.monsters[i].alive() => {
                    let m = &self.monsters[i];
                    let reach = 1.45 + m.radius(lib);
                    let d = flat(m.pos - self.player.pos);
                    if d.length() <= reach {
                        let dir = d.normalize_or(Vec3::Z);
                        self.player.path.clear();
                        self.start_swing(dir, Some(id));
                    } else {
                        goal = Some(m.pos);
                        arrive = reach * 0.9;
                    }
                }
                _ => self.player.order = Order::None,
            },
            Order::Pickup(id) => match self.loot.iter().position(|l| l.id == id) {
                Some(li) => {
                    let lp = self.loot[li].pos;
                    if flat(lp - self.player.pos).length() < 1.3 {
                        self.pick_up(li);
                        self.player.order = Order::None;
                    } else {
                        goal = Some(lp);
                        arrive = 1.0;
                    }
                }
                None => self.player.order = Order::None,
            },
            Order::Interact(pi) => {
                let pp = self.level.props[pi].pos;
                if flat(pp - self.player.pos).length() < 1.6 + self.level.props[pi].kind.solid_radius() {
                    self.interact(pi);
                    self.player.order = Order::None;
                } else {
                    goal = Some(pp);
                    arrive = 1.4;
                }
            }
            Order::Stairs => {
                if let Some((sx, sy)) = self.level.stairs {
                    let sp = world_of(sx, sy);
                    if flat(sp - self.player.pos).length() < 1.2 {
                        self.descend();
                        return;
                    }
                    goal = Some(sp);
                    arrive = 0.5;
                }
            }
        }
        let mut moved = 0.0;
        if let Some(g) = goal {
            let p = &mut self.player;
            p.repath -= dt;
            if p.path.is_empty() || (g - p.path_goal).length() > 0.6 || p.repath <= 0.0 {
                p.path = self.level.path(p.pos, g, 6000).unwrap_or_default();
                p.path_goal = g;
                p.repath = 0.35;
            }
            let p = &mut self.player;
            if flat(g - p.pos).length() <= arrive {
                p.path.clear();
                if let Order::Move(_) = p.order
                    && !input.lmb {
                        p.order = Order::None;
                    }
            } else if let Some(&wp) = p.path.first() {
                let d = flat(wp - p.pos);
                let dist = d.length();
                if dist < 0.12 {
                    p.path.remove(0);
                } else {
                    let step = (speed * dt).min(dist);
                    let dir = d / dist;
                    // Slide around anything in the way: try the direct step, then angled ones.
                    let mut best = (f32::MIN, p.pos, dir);
                    for a in [0.0f32, 0.6, -0.6, 1.2, -1.2] {
                        let sd = Quat::from_rotation_y(a) * dir;
                        let np = self.level.collide(p.pos + sd * step, 0.38, false);
                        let progress = (np - p.pos).dot(dir) - a.abs() * 0.001;
                        if progress > best.0 {
                            best = (progress, np, sd);
                        }
                        if a == 0.0 && progress > step * 0.7 {
                            break;
                        }
                    }
                    let travelled = (best.1 - p.pos).length();
                    p.pos = best.1;
                    moved = travelled / dt;
                    turn_toward(&mut p.yaw, yaw_of(best.2), dt * 14.0);
                    if travelled < step * 0.1 {
                        p.repath = 0.0;
                    }
                }
            }
        }
        let p = &mut self.player;
        p.pos = self.level.collide(p.pos, 0.38, false);
        p.speed_now = moved;
        p.anim.advance(dt, moved, 1.7);
        if moved > 0.5 {
            p.step_t += dt * moved / 1.7 * 2.0;
            if p.step_t > 1.0 {
                p.step_t -= 1.0;
                let pos = p.pos;
                self.sound(Sfx::Footstep, pos, 0.25);
                if self.level.theme == Theme::Caverns || self.rng.chance(0.4) {
                    self.particles.burst(&mut self.rng, pos + Vec3::Y * 0.05, Vec3::ZERO, &Burst { n: 3, speed: (0.2, 0.7), up: 0.6, life: (0.4, 0.8), size: (0.1, 0.25), color0: [0.25, 0.22, 0.2, 0.25], color1: [0.15, 0.13, 0.12, 0.0], ..Default::default() });
                }
            }
        }
        // Walking onto the stairs descends.
        if self.level.tile_at(self.player.pos) == Tile::StairsDown && matches!(self.player.order, Order::Move(_) | Order::Stairs) {
            self.descend();
        }
        // Gold and potions are picked up just by walking over them.
        let mut i = 0;
        while i < self.loot.len() {
            let l = &self.loot[i];
            let auto = matches!(l.loot, Loot::Gold(_) | Loot::PotionHp | Loot::PotionMana);
            if auto && l.t > 0.6 && flat(l.pos - self.player.pos).length() < 1.1 {
                self.pick_up(i);
            } else {
                i += 1;
            }
        }
    }

    fn descend(&mut self) {
        if self.depth >= 3 {
            return;
        }
        let to = self.depth + 1;
        self.state = GameState::Transition { t: 0.0, to, done: false };
        let pos = self.player.pos;
        self.sound(Sfx::Stairs, pos, 1.0);
        self.player.order = Order::None;
        self.player.path.clear();
    }

    fn land(&mut self, at: Vec3) {
        let dmg = (self.player.stats.dmg_min + self.player.stats.dmg_max) * 0.75 + 6.0 * self.player.level as f32;
        self.sound(Sfx::Land, at, 1.0);
        self.events.push(Event::Shake(0.35));
        self.effects.push(Effect { kind: EffectKind::Shock { radius: 3.6, color: [1.0, 0.8, 0.5] }, pos: at, t: 0.0, dur: 0.45 });
        self.particles.burst(&mut self.rng, at + Vec3::Y * 0.1, Vec3::ZERO, &Burst { n: 40, speed: (2.0, 6.0), up: 0.4, spread: 1.0, life: (0.5, 1.1), size: (0.2, 0.45), color0: [0.5, 0.45, 0.4, 0.35], color1: [0.3, 0.28, 0.25, 0.0], drag: 3.0, ..Default::default() });
        self.particles.burst(&mut self.rng, at + Vec3::Y * 0.2, Vec3::ZERO, &Burst { n: 30, speed: (4.0, 9.0), up: 1.0, spread: 1.0, life: (0.4, 0.8), size: (0.06, 0.0), color0: [1.5, 1.1, 0.6, 1.0], color1: [1.0, 0.4, 0.1, 0.0], gravity: 9.0, kind: 1.0, bounce: 0.4, ..Default::default() });
        for i in 0..self.monsters.len() {
            let m = &self.monsters[i];
            if !m.alive() {
                continue;
            }
            let d = flat(m.pos - at);
            if d.length() < 3.2 + m.def.scale * 0.3 {
                let dir = d.normalize_or(Vec3::X);
                let crit = self.rng.chance(self.player.stats.crit);
                self.damage_monster(i, dmg * if crit { 2.0 } else { 1.0 }, dir, crit, 0);
                let k = if self.monsters[i].def.unique { 0.5 } else { 7.0 };
                self.monsters[i].knock += dir * k;
            }
        }
    }

    fn resolve_swing(&mut self, s: Swing, lib: &Lib) {
        let st = self.player.stats;
        let ppos = self.player.pos;
        let mut hit_any = false;
        for i in 0..self.monsters.len() {
            let m = &self.monsters[i];
            if !m.alive() || matches!(m.state, MState::Rise { .. }) {
                continue;
            }
            let d = flat(m.pos - ppos);
            let reach = 1.7 + m.radius(lib);
            let dist = d.length();
            let main = s.target == Some(m.id);
            let in_arc = dist < reach && d.normalize_or_zero().dot(s.dir) > 0.35;
            if !(main && dist < reach + 0.6) && !in_arc {
                continue;
            }
            let mut dmg = self.rng.range(st.dmg_min, st.dmg_max);
            let crit = self.rng.chance(st.crit);
            if crit {
                dmg *= 2.0;
            }
            if !main && s.target.is_some() {
                dmg *= 0.6;
            }
            let dir = d.normalize_or(s.dir);
            self.damage_monster(i, dmg, dir, crit, 0);
            let k = if self.monsters[i].def.unique { 0.3 } else { 2.5 };
            self.monsters[i].knock += dir * k;
            if st.life_steal > 0.0 {
                self.player.hp = (self.player.hp + dmg * st.life_steal).min(st.max_life);
            }
            hit_any = true;
        }
        // Barrels in the arc break too.
        for i in 0..self.level.props.len() {
            let p = &self.level.props[i];
            if p.alive && p.kind.breakable() && flat(p.pos - ppos).length() < 1.9 && flat(p.pos - ppos).normalize_or_zero().dot(s.dir) > 0.3 {
                self.break_prop(i);
                hit_any = true;
            }
        }
        if hit_any {
            self.sound(Sfx::Hit, ppos, 0.9);
            self.events.push(Event::Shake(0.08));
        }
    }

    /// `kind`: 0 physical, 1 lightning, 2 fire, 3 cold.
    pub fn damage_monster(&mut self, i: usize, amount: f32, dir: Vec3, crit: bool, kind: u8) {
        let m = &mut self.monsters[i];
        if !m.alive() {
            return;
        }
        let armor = if kind == 0 { m.def.armor } else { m.def.armor * 0.3 };
        let dmg = amount * 100.0 / (100.0 + armor * 2.0);
        m.hp -= dmg;
        m.flash = 1.0;
        m.anim.hurt = if m.def.unique { 0.4 } else { 1.0 };
        let was_idle = !m.aggro;
        m.aggro = true;
        let pos = m.pos;
        let h = m.def.scale * 1.2;
        let shatter = m.def.shatter;
        let color = if crit { [255, 220, 80] } else { [255, 255, 255] };
        let size = if crit { 1.5 } else { 1.0 };
        let killed = m.hp <= 0.0;
        let kind_m = m.kind;
        self.float(pos + Vec3::Y * (h + 0.6), format!("{:.0}", dmg.max(1.0)), color, size);
        // Hit sparks / blood.
        let col = if shatter { [0.9, 0.85, 0.7, 1.0] } else if matches!(kind_m, MonsterKind::Wraith | MonsterKind::Gazer | MonsterKind::VoidKnight | MonsterKind::Malgrath) { [0.6, 0.4, 1.4, 1.0] } else if matches!(kind_m, MonsterKind::Slime) { [0.3, 1.0, 0.2, 1.0] } else { [0.6, 0.02, 0.02, 1.0] };
        self.particles.burst(&mut self.rng, pos + Vec3::Y * h * 0.8, dir, &Burst { n: if crit { 22 } else { 12 }, speed: (2.0, 5.5), up: 0.7, spread: 0.7, life: (0.3, 0.7), size: (0.07, 0.02), color0: col, color1: [col[0] * 0.5, col[1] * 0.5, col[2] * 0.5, 0.0], gravity: 9.0, drag: 0.8, kind: if shatter { 2.0 } else { 0.0 }, bounce: 0.3, ..Default::default() });
        if crit {
            self.particles.burst(&mut self.rng, pos + Vec3::Y * h * 0.8, dir, &Burst { n: 10, speed: (4.0, 9.0), up: 0.3, spread: 0.8, life: (0.15, 0.3), size: (0.08, 0.0), color0: [2.0, 1.8, 1.2, 1.0], color1: [1.0, 0.6, 0.2, 0.0], kind: 1.0, ..Default::default() });
        }
        if was_idle {
            self.alert_pack(pos);
        }
        if killed {
            self.kill_monster(i);
        } else if self.rng.chance(0.35) {
            self.sound(Sfx::EnemyHurt, pos, 0.5);
        }
    }

    fn alert_pack(&mut self, at: Vec3) {
        for m in &mut self.monsters {
            if m.alive() && !m.aggro && (m.pos - at).length() < 9.0 {
                m.aggro = true;
            }
        }
    }

    fn kill_monster(&mut self, i: usize) {
        let (pos, kind, def, champion, level, id) = {
            let m = &mut self.monsters[i];
            m.state = MState::Dead { t: 0.0 };
            m.anim.act = Act::None;
            (m.pos, m.kind, m.def, m.champion, m.level, m.id)
        };
        self.player.kills += 1;
        let xp = (def.xp as f32 * if champion { 2.5 } else { 1.0 } * 0.85) as u32;
        self.gain_xp(xp);
        let s = if def.shatter { Sfx::BoneBreak } else { Sfx::EnemyDeath };
        self.sound(s, pos, if def.unique { 1.0 } else { 0.7 });
        if def.shatter {
            self.monsters[i].xp_given = true;
        }
        // Loot.
        let (n_items, bonus) = if kind == MonsterKind::Malgrath {
            (7, 0.5)
        } else if def.unique {
            (3, 0.3)
        } else if champion {
            (if self.rng.chance(0.7) { 1 } else { 2 }, 0.12)
        } else {
            (if self.rng.chance(0.16) { 1 } else { 0 }, 0.0)
        };
        for _ in 0..n_items {
            let extra = self.rng.int(0, 2) as u32;
            let it = roll_item(&mut self.rng, level + extra, bonus);
            self.drop_loot(pos, Loot::Item(it));
        }
        if kind == MonsterKind::Malgrath {
            let mut it = roll_item(&mut self.rng, level + 2, 1.0);
            it.rarity = Rarity::Unique;
            self.drop_loot(pos, Loot::Item(it));
        }
        let gold_chance = if def.unique { 1.0 } else if champion { 0.8 } else { 0.35 };
        if self.rng.chance(gold_chance) {
            let amt = ((self.rng.range(4.0, 14.0)) * (self.depth as f32 + 1.0) * if def.unique { 8.0 } else { 1.0 }) as u32;
            self.drop_loot(pos, Loot::Gold(amt.max(1)));
        }
        if self.rng.chance(if def.unique { 1.0 } else { 0.13 }) {
            let l = if self.rng.chance(0.65) { Loot::PotionHp } else { Loot::PotionMana };
            self.drop_loot(pos, l);
        }
        if def.unique {
            self.events.push(Event::Shake(0.5));
            self.message(format!("{} has been slain!", def.name), [255, 200, 120]);
        }
        if Some(id) == self.boss {
            self.boss_awake = false;
            self.state = GameState::Victory { t: 0.0 };
            self.sound(Sfx::Victory, pos, 1.0);
            self.events.push(Event::Ambience(Ambience::Title));
            self.events.push(Event::Banner("Victory".into(), "Malgrath, the Hollow King, is no more.".into()));
            for _ in 0..6 {
                let p = pos + Vec3::new(self.rng.range(-3.0, 3.0), self.rng.range(1.0, 6.0), self.rng.range(-3.0, 3.0));
                self.explosion(p, [1.0, 0.4, 0.1], 1.5);
            }
            self.effects.push(Effect { kind: EffectKind::Portal, pos, t: 0.0, dur: 1e9 });
        }
    }

    fn gain_xp(&mut self, xp: u32) {
        let p = &mut self.player;
        p.xp += xp;
        let mut leveled = false;
        while p.xp >= xp_for(p.level) {
            p.xp -= xp_for(p.level);
            p.level += 1;
            leveled = true;
        }
        if leveled {
            let lvl = self.player.level;
            self.refresh_stats();
            let p = &mut self.player;
            p.hp = p.stats.max_life;
            p.mana = p.stats.max_mana;
            let pos = p.pos;
            self.sound(Sfx::LevelUp, pos, 1.0);
            self.effects.push(Effect { kind: EffectKind::LevelUp, pos, t: 0.0, dur: 1.6 });
            self.float(pos + Vec3::Y * 2.6, "LEVEL UP!".into(), [255, 215, 90], 2.2);
            self.screen_flash = [1.0, 0.85, 0.4, 0.6];
            for s in SKILLS {
                if s.unlock() == lvl {
                    self.message(format!("New skill: {} [{}] — {}", s.name(), s.key(), s.describe()), s.color());
                }
            }
        }
    }

    pub fn drop_loot(&mut self, from: Vec3, loot: Loot) {
        let mut to = from;
        for _ in 0..12 {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            let r = self.rng.range(0.6, 2.2);
            let c = from + Vec3::new(a.cos() * r, 0.0, a.sin() * r);
            if self.level.reachable(c) && (self.level.collide(c, 0.3, false) - c).length() < 0.01 && self.loot.iter().all(|l| (l.pos - c).length() > 0.5) {
                to = c;
                break;
            }
        }
        if !self.level.reachable(to) {
            to = self.player.pos;
        }
        let id = self.new_id();
        let yaw = self.rng.range(0.0, std::f32::consts::TAU);
        let rare = matches!(&loot, Loot::Item(it) if it.rarity >= Rarity::Rare);
        self.loot.push(GroundItem { id, pos: Vec3::new(to.x, 0.0, to.z), from: from + Vec3::Y * 0.8, t: 0.0, loot, yaw });
        if rare {
            self.sound(Sfx::Pickup, to, 0.4);
        }
    }

    fn pick_up(&mut self, li: usize) {
        let pos = self.loot[li].pos;
        match self.loot[li].loot.clone() {
            Loot::Gold(n) => {
                self.player.gold += n;
                self.float(pos + Vec3::Y * 0.8, format!("+{n} gold"), [230, 200, 90], 0.9);
                self.sound(Sfx::Gold, pos, 0.7);
            }
            Loot::PotionHp => {
                self.player.potions_hp += 1;
                self.sound(Sfx::Pickup, pos, 0.6);
            }
            Loot::PotionMana => {
                self.player.potions_mana += 1;
                self.sound(Sfx::Pickup, pos, 0.6);
            }
            Loot::Item(it) => {
                let slot = it.slot.index();
                if self.player.equip[slot].is_none() {
                    self.message(format!("Equipped {}", it.name), it.rarity.color());
                    self.player.equip[slot] = Some(it);
                    self.refresh_stats();
                } else if self.player.inventory.len() < INVENTORY_SIZE {
                    let better = self.player.equip[slot].as_ref().is_some_and(|e| it.score() > e.score() * 1.05);
                    let hint = if better { "  (upgrade, press I to equip)" } else { "" };
                    self.message(format!("Picked up {}{hint}", it.name), it.rarity.color());
                    self.player.inventory.push(it);
                } else {
                    self.message("Your inventory is full", [255, 120, 100]);
                    self.sound(Sfx::Error, pos, 0.5);
                    return;
                }
                self.sound(Sfx::Pickup, pos, 0.8);
            }
        }
        self.loot.remove(li);
    }

    pub fn equip_from_inventory(&mut self, idx: usize) {
        if idx >= self.player.inventory.len() {
            return;
        }
        let it = self.player.inventory.remove(idx);
        let slot = it.slot.index();
        if let Some(old) = self.player.equip[slot].take() {
            self.player.inventory.insert(idx.min(self.player.inventory.len()), old);
        }
        self.player.equip[slot] = Some(it);
        self.refresh_stats();
        let pos = self.player.pos;
        self.sound(Sfx::Pickup, pos, 0.6);
    }

    pub fn unequip(&mut self, slot: usize) {
        if self.player.inventory.len() >= INVENTORY_SIZE {
            return;
        }
        if let Some(it) = self.player.equip[slot].take() {
            self.player.inventory.push(it);
            self.refresh_stats();
        }
    }

    /// Sells an inventory item for gold (there is no town; the shrines buy).
    pub fn salvage(&mut self, idx: usize) {
        if idx >= self.player.inventory.len() {
            return;
        }
        let it = self.player.inventory.remove(idx);
        let value = (it.score() * 0.6 + it.ilvl as f32 * 3.0) as u32 * match it.rarity {
            Rarity::Normal => 1,
            Rarity::Magic => 2,
            Rarity::Rare => 4,
            Rarity::Unique => 8,
        };
        self.player.gold += value.max(1);
        let pos = self.player.pos;
        self.sound(Sfx::Gold, pos, 0.6);
        self.message(format!("Salvaged {} for {} gold", it.name, value.max(1)), [230, 200, 90]);
    }

    fn interact(&mut self, pi: usize) {
        let p = &self.level.props[pi];
        let pos = p.pos;
        match p.kind {
            PropKind::Chest if !p.used => {
                self.level.props[pi].used = true;
                self.sound(Sfx::Chest, pos, 1.0);
                let n = self.rng.int(1, 4);
                let ilvl = 2 + self.depth as u32 * 3;
                for _ in 0..n {
                    let it = roll_item(&mut self.rng, ilvl, 0.1);
                    self.drop_loot(pos, Loot::Item(it));
                }
                let amt = (self.rng.range(20.0, 60.0) * (self.depth as f32 + 1.0)) as u32;
                self.drop_loot(pos, Loot::Gold(amt));
                if self.rng.chance(0.6) {
                    self.drop_loot(pos, Loot::PotionHp);
                }
                self.particles.burst(&mut self.rng, pos + Vec3::Y * 0.6, Vec3::Y, &Burst { n: 40, speed: (1.0, 4.0), up: 2.0, spread: 0.5, life: (0.6, 1.3), size: (0.07, 0.0), color0: [2.0, 1.6, 0.6, 1.0], color1: [1.0, 0.6, 0.1, 0.0], gravity: 4.0, kind: 2.0, ..Default::default() });
            }
            PropKind::Shrine if !p.used => {
                self.level.props[pi].used = true;
                self.player.fury = 60.0;
                self.refresh_stats();
                let pl = &mut self.player;
                pl.hp = pl.stats.max_life;
                pl.mana = pl.stats.max_mana;
                self.sound(Sfx::LevelUp, pos, 0.8);
                self.message("Shrine of Fury: +30% damage for 60 seconds. Life and mana restored.", [120, 220, 255]);
                self.effects.push(Effect { kind: EffectKind::Shock { radius: 5.0, color: [0.4, 0.9, 1.0] }, pos, t: 0.0, dur: 0.8 });
                self.particles.burst(&mut self.rng, pos + Vec3::Y * 1.5, Vec3::Y, &Burst { n: 80, speed: (1.0, 5.0), up: 1.5, spread: 1.0, life: (0.8, 1.6), size: (0.08, 0.0), color0: [0.6, 1.4, 2.0, 1.0], color1: [0.2, 0.5, 1.0, 0.0], gravity: -1.0, kind: 2.0, ..Default::default() });
            }
            k if k.breakable() && p.alive => self.break_prop(pi),
            _ => {}
        }
    }

    fn break_prop(&mut self, pi: usize) {
        let pos = self.level.props[pi].pos;
        self.level.props[pi].alive = false;
        self.sound(Sfx::Break, pos, 0.9);
        let col = [0.35, 0.22, 0.12, 1.0];
        self.particles.burst(&mut self.rng, pos + Vec3::Y * 0.5, Vec3::ZERO, &Burst { n: 25, speed: (2.0, 5.0), up: 1.2, life: (0.6, 1.2), size: (0.08, 0.04), color0: col, color1: [0.2, 0.12, 0.06, 0.0], gravity: 12.0, bounce: 0.3, kind: 2.0, ..Default::default() });
        for k in 0..6 {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            let vel = Vec3::new(a.cos() * self.rng.range(1.5, 4.0), self.rng.range(3.0, 7.0), a.sin() * self.rng.range(1.5, 4.0));
            let spin = self.rng.unit3() * self.rng.range(4.0, 12.0);
            self.debris.push(Debris {
                mesh: 0,
                pos: pos + Vec3::Y * 0.5,
                vel,
                rot: Quat::from_rotation_y(a),
                spin,
                scale: Vec3::ONE,
                local: glam::Mat4::IDENTITY,
                life: 3.0,
                age: 0.0,
                tint: [1.0, 1.0, 1.0],
            });
            // Barrel staves are resolved by the renderer (mesh 0 = stave k).
            self.debris.last_mut().unwrap().mesh = u32::MAX - (k % 4) as u32;
        }
        let r = self.rng.f32();
        if r < 0.35 {
            let amt = (self.rng.range(3.0, 10.0) * (self.depth as f32 + 1.0)) as u32;
            self.drop_loot(pos, Loot::Gold(amt));
        } else if r < 0.5 {
            self.drop_loot(pos, Loot::PotionHp);
        } else if r < 0.57 {
            let it = roll_item(&mut self.rng, 1 + self.depth as u32 * 3, 0.0);
            self.drop_loot(pos, Loot::Item(it));
        }
    }

    // ------------------------------------------------------------------ world

    fn update_world(&mut self, dt: f32, lib: &Lib, active: bool) {
        self.flow_t -= dt;
        if self.flow_t <= 0.0 && active {
            self.flow_t = 0.25;
            let mut f = std::mem::take(&mut self.flow);
            self.level.flow_field(self.player.pos, 40, &mut f);
            self.flow = f;
        }
        if active {
            self.update_monsters(dt, lib);
            self.update_projectiles(dt, lib);
        } else {
            for m in &mut self.monsters {
                m.anim.advance(dt, 0.0, m.def.stride);
            }
        }
        self.update_effects(dt, lib);
        for l in &mut self.loot {
            l.t += dt;
        }
        // Debris.
        for d in &mut self.debris {
            d.age += dt;
            d.vel.y -= 14.0 * dt;
            d.pos += d.vel * dt;
            d.rot = Quat::from_scaled_axis(d.spin * dt) * d.rot;
            let floor = if self.level.walkable_at(d.pos) { 0.05 } else { -30.0 };
            if d.pos.y < floor {
                d.pos.y = floor;
                d.vel.y = -d.vel.y * 0.3;
                d.vel.x *= 0.6;
                d.vel.z *= 0.6;
                d.spin *= 0.5;
            }
        }
        self.debris.retain(|d| d.age < d.life);
        // Chest lids.
        for p in &mut self.level.props {
            if p.used && p.kind == PropKind::Chest {
                p.state = (p.state + dt * 2.5).min(1.0);
            }
        }
        for f in &mut self.floats {
            f.t += dt;
            f.pos += (Vec3::Y * 1.4 + f.drift) * dt * (1.0 - f.t).max(0.2);
        }
        self.floats.retain(|f| f.t < 1.2);
        self.particles.update(dt);
        self.ambient(dt);
        self.monsters.append(&mut self.pending);
        // Remove long-dead monsters.
        self.monsters.retain(|m| !matches!(m.state, MState::Dead { t } if t > if m.def.shatter { 0.1 } else { 3.2 }));
    }

    fn ambient(&mut self, dt: f32) {
        self.ambient_t += dt;
        // Torch and brazier flames.
        let focus = self.player.pos;
        let mut flames: Vec<(Vec3, f32)> = Vec::new();
        for p in &self.level.props {
            if (p.pos - focus).length() > 26.0 {
                continue;
            }
            match p.kind {
                PropKind::Torch => {
                    let f = Vec3::new(p.yaw.sin(), 0.0, p.yaw.cos());
                    flames.push((p.pos + f * 0.27 + Vec3::Y * 2.0, 0.6));
                }
                PropKind::Brazier => flames.push((p.pos + Vec3::Y * 1.1, 1.3)),
                _ => {}
            }
        }
        for (at, k) in flames {
            if self.rng.chance(dt * 30.0 * k) {
                self.particles.one(P {
                    pos: at + self.rng.unit3() * 0.05 * k,
                    vel: Vec3::new(self.rng.signed() * 0.15, self.rng.range(0.8, 1.6), self.rng.signed() * 0.15),
                    age: 0.0,
                    life: self.rng.range(0.25, 0.55),
                    size0: 0.13 * k.sqrt(),
                    size1: 0.02,
                    color0: [2.4, 1.0, 0.3, 1.0],
                    color1: [1.2, 0.2, 0.02, 0.0],
                    gravity: -0.5,
                    drag: 1.0,
                    kind: 0.0,
                    bounce: 0.0,
                });
            }
            if self.rng.chance(dt * 2.5 * k) {
                self.particles.one(P {
                    pos: at,
                    vel: Vec3::new(self.rng.signed() * 0.4, self.rng.range(1.0, 2.5), self.rng.signed() * 0.4),
                    age: 0.0,
                    life: self.rng.range(1.0, 2.0),
                    size0: 0.03,
                    size1: 0.0,
                    color0: [3.0, 1.4, 0.4, 1.0],
                    color1: [1.5, 0.3, 0.05, 0.0],
                    gravity: -0.2,
                    drag: 0.5,
                    kind: 2.0,
                    bounce: 0.0,
                });
            }
        }
        // Motes floating in the air between the floor and your face: the main depth cue.
        let theme = self.level.theme;
        let rate = match theme {
            Theme::Hellforge => 40.0,
            Theme::Abyss => 30.0,
            _ => 22.0,
        };
        if self.rng.chance(dt * rate) {
            let at = focus + Vec3::new(self.rng.range(-11.0, 11.0), self.rng.range(0.3, 7.0), self.rng.range(-11.0, 11.0));
            let (vel, col, life, kind, size) = match theme {
                Theme::Crypt => (Vec3::new(self.rng.signed() * 0.1, self.rng.signed() * 0.05, self.rng.signed() * 0.1), [0.5, 0.45, 0.38, 0.5], 6.0, 0.0, 0.045),
                Theme::Caverns => (Vec3::new(self.rng.signed() * 0.15, 0.08, self.rng.signed() * 0.15), [0.2, 0.9, 0.6, 0.8], 6.0, 2.0, 0.035),
                Theme::Hellforge => (Vec3::new(self.rng.signed() * 0.3, self.rng.range(0.4, 1.2), self.rng.signed() * 0.3), [2.5, 0.8, 0.2, 1.0], 4.0, 2.0, 0.035),
                Theme::Abyss => (Vec3::new(self.rng.signed() * 0.1, self.rng.range(-0.1, 0.2), self.rng.signed() * 0.1), [0.6, 0.5, 1.6, 0.9], 7.0, 2.0, 0.04),
            };
            self.particles.one(P { pos: at, vel, age: 0.0, life, size0: size, size1: size * 0.8, color0: [col[0], col[1], col[2], 0.0], color1: col, gravity: 0.0, drag: 0.0, kind, bounce: 0.0 });
            // Fade both ways: emit a mirrored copy that fades out (cheap trick: second half of life).
        }
        if theme == Theme::Abyss && self.rng.chance(dt * 6.0) {
            // Sparks rising out of the void.
            let at = focus + Vec3::new(self.rng.range(-14.0, 14.0), self.rng.range(-14.0, -4.0), self.rng.range(-14.0, 14.0));
            if !self.level.walkable_at(Vec3::new(at.x, 0.0, at.z)) {
                self.particles.one(P { pos: at, vel: Vec3::new(0.0, self.rng.range(1.0, 2.5), 0.0), age: 0.0, life: 6.0, size0: 0.08, size1: 0.03, color0: [0.7, 0.5, 2.0, 1.0], color1: [0.3, 0.2, 1.0, 0.0], gravity: 0.0, drag: 0.0, kind: 2.0, bounce: 0.0 });
            }
        }
        // Lava bubbles.
        if !self.level.lava_lights.is_empty() && self.rng.chance(dt * 12.0) {
            let i = self.rng.int(0, self.level.lava_lights.len() as i32) as usize;
            let l = self.level.lava_lights[i];
            if (l - focus).length() < 20.0 {
                let off = Vec3::new(self.rng.signed(), 0.0, self.rng.signed());
                self.particles.burst(&mut self.rng, l - Vec3::Y * 0.8 + off, Vec3::Y, &Burst { n: 6, speed: (1.0, 3.0), up: 2.0, spread: 0.3, life: (0.4, 0.9), size: (0.06, 0.0), color0: [3.0, 1.0, 0.2, 1.0], color1: [1.5, 0.2, 0.0, 0.0], gravity: 8.0, kind: 2.0, ..Default::default() });
            }
        }
    }

    fn update_monsters(&mut self, dt: f32, lib: &Lib) {
        let ppos = self.player.pos;
        let player_alive = !self.player.dead;
        let n = self.monsters.len();
        // Boss room trigger.
        if let (Some(bid), Some(room)) = (self.boss, self.level.boss_room) {
            let (tx, ty) = tile_of(ppos);
            if !self.boss_awake && tx >= room.x && ty >= room.y && tx < room.x + room.w && ty < room.y + room.h
                && let Some(bi) = self.monster_index(bid) {
                    self.boss_awake = true;
                    self.monsters[bi].aggro = true;
                    self.monsters[bi].anim.start(Act::Roar);
                    self.monsters[bi].state = MState::Attack { t: -2.0, hit: true, aim: ppos };
                    let bp = self.monsters[bi].pos;
                    self.sound(Sfx::BossRoar, bp, 1.0);
                    self.events.push(Event::Shake(0.8));
                    self.events.push(Event::Ambience(Ambience::Boss));
                    self.events.push(Event::Banner("Malgrath, the Hollow King".into(), "\"You crawled all this way to die at my feet?\"".into()));
                }
        }
        for i in 0..n {
            let def = self.monsters[i].def;
            let radius = self.monsters[i].radius(lib);
            // Timers.
            {
                let m = &mut self.monsters[i];
                m.flash = (m.flash - dt * 6.0).max(0.0);
                m.frozen = (m.frozen - dt).max(0.0);
                m.chill = (m.chill - dt).max(0.0);
                m.cd -= dt;
                m.think -= dt;
                m.hover_bob += dt;
            }
            let slow: f32 = if self.monsters[i].frozen > 0.0 { 0.0 } else if self.monsters[i].chill > 0.0 { 0.5 } else { 1.0 };
            let mdt = dt * slow.max(0.0001);
            if let MState::Dead { t } = self.monsters[i].state {
                let m = &mut self.monsters[i];
                m.state = MState::Dead { t: t + dt };
                m.anim.dead = (m.anim.dead + dt * 1.8).min(1.0);
                m.anim.advance(dt, 0.0, def.stride);
                let (mkind, mpos) = (m.kind, m.pos);
                if def.shatter && t == 0.0 {
                    self.shatter(i, lib);
                }
                if mkind == MonsterKind::Malgrath && self.rng.chance(dt * 8.0) && t < 3.0 {
                    let p = mpos + Vec3::new(self.rng.range(-2.0, 2.0), self.rng.range(1.0, 5.0), self.rng.range(-2.0, 2.0));
                    self.explosion(p, [1.0, 0.35, 0.1], 1.0);
                }
                continue;
            }
            if let MState::Rise { t } = self.monsters[i].state {
                let m = &mut self.monsters[i];
                m.state = if t > 1.0 { MState::Chase } else { MState::Rise { t: t + dt } };
                m.anim.advance(dt, 0.0, def.stride);
                continue;
            }
            // Burning ground and other DoTs.
            if self.monsters[i].burn > 0.0 {
                let b = self.monsters[i].burn.min(dt * 1e9);
                self.monsters[i].burn = 0.0;
                if b > 0.0 {
                    let m = &mut self.monsters[i];
                    m.hp -= b;
                    if m.hp <= 0.0 {
                        self.kill_monster(i);
                        continue;
                    }
                }
            }
            let m = &self.monsters[i];
            let to_p = flat(ppos - m.pos);
            let dist = to_p.length();
            // Aggro.
            if !m.aggro && player_alive && m.think <= 0.0 {
                let sees = dist < def.aggro && self.level.line_of_sight(m.pos, ppos);
                self.monsters[i].think = 0.25;
                if sees && Some(self.monsters[i].id) != self.boss {
                    self.monsters[i].aggro = true;
                    let p = self.monsters[i].pos;
                    if def.unique {
                        self.monsters[i].anim.start(Act::Roar);
                        self.monsters[i].state = MState::Attack { t: -1.2, hit: true, aim: ppos };
                        self.sound(Sfx::BossRoar, p, 0.8);
                        self.events.push(Event::Banner(def.name.into(), String::new()));
                    }
                    self.alert_pack(p);
                }
            }
            let m = &self.monsters[i];
            let mut move_dir = Vec3::ZERO;
            let mut speed = def.speed * if m.champion { 1.15 } else { 1.0 };
            if self.monsters[i].kind == MonsterKind::Malgrath && self.monsters[i].phase >= 2 {
                speed *= 1.25;
            }
            match m.state {
                MState::Attack { t, hit, aim } => {
                    let nt = t + mdt;
                    let total = def.attack_time;
                    let mut new_hit = hit;
                    if t >= 0.0 {
                        self.monsters[i].anim.act_t = (nt / total).clamp(0.0, 1.0);
                    } else {
                        // Roar wind-up (negative time).
                        self.monsters[i].anim.act_t = ((nt + 2.0) / 2.0).clamp(0.0, 1.0);
                    }
                    if !hit && nt >= total * def.hit_at {
                        new_hit = true;
                        self.monster_strike(i, aim, lib);
                    }
                    if t < 0.0 && nt >= 0.0 {
                        self.monsters[i].state = MState::Chase;
                        self.monsters[i].anim.act = Act::None;
                    } else if nt >= total {
                        self.monsters[i].state = MState::Chase;
                        self.monsters[i].anim.act = Act::None;
                        self.monsters[i].cd = def.cooldown * self.rng.range(0.8, 1.3);
                    } else {
                        self.monsters[i].state = MState::Attack { t: nt, hit: new_hit, aim };
                        // Track the player during the wind-up.
                        if !new_hit && dist > 0.1 && t >= 0.0 {
                            turn_toward(&mut self.monsters[i].yaw, yaw_of(to_p), mdt * 6.0);
                        }
                    }
                }
                _ if m.aggro && player_alive => {
                    self.monster_specials(i, dt, lib);
                    let m = &self.monsters[i];
                    if !matches!(m.state, MState::Attack { .. }) {
                        let ranged = matches!(def.style, Style::Ranged { .. });
                        let keep = if let Style::Ranged { keep, .. } = def.style { keep } else { 0.0 };
                        let reach = def.range + if ranged { 0.0 } else { 0.38 + radius * 0.3 };
                        let los = dist < 18.0 && self.level.line_of_sight(m.pos, ppos);
                        if dist <= reach && m.cd <= 0.0 && (los || dist < 2.0) {
                            self.monsters[i].state = MState::Attack { t: 0.0, hit: false, aim: ppos };
                            self.monsters[i].anim.start(def.act);
                            if let Style::Slam { radius } = def.style {
                                let at = self.monsters[i].pos + to_p.normalize_or_zero() * (radius * 0.5);
                                self.effects.push(Effect { kind: EffectKind::Telegraph { radius }, pos: at, t: 0.0, dur: def.attack_time * def.hit_at });
                                self.monsters[i].state = MState::Attack { t: 0.0, hit: false, aim: at };
                            }
                        } else if ranged && los && dist < keep {
                            move_dir = -to_p.normalize_or_zero() + Vec3::new(-to_p.z, 0.0, to_p.x).normalize_or_zero() * m.strafe * 0.6;
                            speed *= 0.8;
                        } else if ranged && los && dist <= def.range {
                            // In range, waiting for cooldown: strafe.
                            move_dir = Vec3::new(-to_p.z, 0.0, to_p.x).normalize_or_zero() * m.strafe * 0.5;
                            speed *= 0.6;
                        } else if dist > reach * 0.85 {
                            move_dir = if los && dist < 7.0 && self.level.walk_line(m.pos, ppos, radius * 0.6) {
                                to_p.normalize_or_zero()
                            } else {
                                self.level.flow_dir(&self.flow, m.pos).unwrap_or(to_p.normalize_or_zero())
                            };
                        }
                        if dist > 0.05 && move_dir.length() < 0.01 {
                            turn_toward(&mut self.monsters[i].yaw, yaw_of(to_p), mdt * 8.0);
                        }
                    }
                }
                _ => {
                    // Idle wander.
                    if self.rng.chance(dt * 0.15) {
                        self.monsters[i].strafe = -self.monsters[i].strafe;
                    }
                }
            }
            // Separation from other monsters.
            let mut sep = Vec3::ZERO;
            let mpos = self.monsters[i].pos;
            for j in 0..n {
                if j == i || !self.monsters[j].alive() {
                    continue;
                }
                let o = &self.monsters[j];
                let d = flat(mpos - o.pos);
                let rr = radius + o.radius(lib);
                let l = d.length();
                if l < rr && l > 1e-4 {
                    sep += d / l * (rr - l);
                }
            }
            // Keep out of the player too.
            let dp = flat(mpos - ppos);
            if dp.length() < radius + 0.4 && dp.length() > 1e-4 {
                sep += dp.normalize() * (radius + 0.4 - dp.length());
            }
            let m = &mut self.monsters[i];
            let mut vel = move_dir.normalize_or_zero() * speed * slow;
            if vel.length() > 0.01 {
                turn_toward(&mut m.yaw, yaw_of(vel), dt * 9.0 * slow.max(0.2));
            }
            vel += m.knock;
            m.knock *= (-dt * 8.0).exp();
            let flying = matches!(m.def.skin, crate::models::SkinId::Bat | crate::models::SkinId::Gazer) || m.def.anim_style == 2;
            let np = m.pos + vel * dt + sep * (dt * 8.0).min(1.0);
            m.pos = self.level.collide(np, radius * 0.8, flying);
            if flying && !self.level.walkable_at(m.pos) {
                // Flyers may cross pits but not settle over them for long.
                m.pos = self.level.collide(m.pos, radius * 0.8, false);
            }
            let moving = (move_dir.length() * speed * slow).min(speed);
            m.anim.advance(mdt, moving, def.stride);
        }
    }

    /// Phase-specific behaviour for uniques.
    fn monster_specials(&mut self, i: usize, dt: f32, lib: &Lib) {
        let kind = self.monsters[i].kind;
        let ppos = self.player.pos;
        let mpos = self.monsters[i].pos;
        let hp_frac = self.monsters[i].hp / self.monsters[i].max_hp;
        {
            let m = &mut self.monsters[i];
            m.summon_t -= dt;
            m.special_t -= dt;
            m.special2_t -= dt;
        }
        match kind {
            MonsterKind::SkeletonKing => {
                if self.monsters[i].summon_t <= 0.0 {
                    self.monsters[i].summon_t = 11.0;
                    self.summon(mpos, MonsterKind::Skeleton, 3, 3.0);
                    self.message("Bonelord Varric raises the dead!", [200, 255, 180]);
                }
            }
            MonsterKind::Broodmother => {
                if self.monsters[i].summon_t <= 0.0 {
                    self.monsters[i].summon_t = 8.0;
                    self.summon(mpos, MonsterKind::Spiderling, 4, 2.0);
                }
                if self.monsters[i].special_t <= 0.0 && (ppos - mpos).length() > 4.0 {
                    self.monsters[i].special_t = 3.5;
                    for k in -2..=2 {
                        let d = flat(ppos - mpos).normalize_or(Vec3::Z);
                        let d = Quat::from_rotation_y(k as f32 * 0.18) * d;
                        self.projectiles.push(Projectile { pos: mpos + Vec3::Y * 1.0, vel: d * 10.0, kind: ProjKind::Acid, from_player: false, dmg: self.monsters[i].dmg * 0.6, life: 2.0, radius: 0.35, aoe: 0.0, alive: true, age: 0.0 });
                    }
                    self.sound(Sfx::EnemyShoot, mpos, 0.9);
                }
            }
            MonsterKind::Forgemaster => {
                if self.monsters[i].special_t <= 0.0 {
                    self.monsters[i].special_t = 8.0;
                    self.fire_ring(mpos, 18, self.monsters[i].dmg * 0.5, 9.0);
                }
            }
            MonsterKind::Malgrath => {
                let phase = if hp_frac > 0.65 { 0 } else if hp_frac > 0.3 { 1 } else { 2 };
                if phase != self.monsters[i].phase {
                    self.monsters[i].phase = phase;
                    self.monsters[i].anim.start(Act::Roar);
                    self.monsters[i].state = MState::Attack { t: -1.6, hit: true, aim: ppos };
                    self.sound(Sfx::BossRoar, mpos, 1.0);
                    self.events.push(Event::Shake(0.7));
                    let line = if phase == 1 { "\"Rise, my hollow servants!\"" } else { "\"Then let the sky itself fall on you!\"" };
                    self.events.push(Event::Banner("Malgrath".into(), line.into()));
                    self.fire_ring(mpos, 24, self.monsters[i].dmg * 0.45, 10.0);
                    return;
                }
                let dmg = self.monsters[i].dmg;
                if self.monsters[i].special_t <= 0.0 {
                    self.monsters[i].special_t = if phase == 2 { 4.0 } else { 5.5 };
                    let d = flat(ppos - mpos).normalize_or(Vec3::Z);
                    let n = if phase == 0 { 5 } else { 7 };
                    for k in 0..n {
                        let a = (k as f32 - (n - 1) as f32 / 2.0) * 0.16;
                        let dir = Quat::from_rotation_y(a) * d;
                        self.projectiles.push(Projectile { pos: mpos + Vec3::Y * 3.0 + dir * 1.2, vel: dir * 12.0, kind: ProjKind::FireBolt, from_player: false, dmg: dmg * 0.5, life: 2.5, radius: 0.45, aoe: 0.0, alive: true, age: 0.0 });
                    }
                    self.sound(Sfx::Fireball, mpos, 1.0);
                }
                if phase >= 1 && self.monsters[i].summon_t <= 0.0 {
                    self.monsters[i].summon_t = 14.0;
                    self.summon(mpos, MonsterKind::Wraith, 2, 4.0);
                    self.summon(mpos, MonsterKind::VoidKnight, 1, 4.0);
                }
                if phase >= 1 && self.monsters[i].special2_t <= 0.0 {
                    self.monsters[i].special2_t = 8.0;
                    self.fire_ring(mpos, 20, dmg * 0.4, 9.0);
                }
                if phase == 2 && self.monsters[i].special_t > 2.0 && self.monsters[i].special_t - dt <= 2.0 {
                    // Meteor rain, falling from in front of the screen.
                    for _ in 0..3 {
                        let at = ppos + Vec3::new(self.rng.range(-3.5, 3.5), 0.0, self.rng.range(-3.5, 3.5));
                        let from = at + self.toward_viewer * 24.0 + Vec3::Y * 5.0;
                        let dur = self.rng.range(1.2, 1.6);
                        self.effects.push(Effect { kind: EffectKind::Meteor { from, radius: 3.0, dmg: dmg * 0.8, player: false }, pos: at, t: 0.0, dur });
                        self.effects.push(Effect { kind: EffectKind::Telegraph { radius: 3.0 }, pos: at, t: 0.0, dur });
                    }
                    self.sound(Sfx::Meteor, ppos, 0.9);
                }
            }
            _ => {}
        }
        let _ = lib;
    }

    fn summon(&mut self, at: Vec3, kind: MonsterKind, n: usize, r: f32) {
        for _ in 0..n {
            for _ in 0..10 {
                let a = self.rng.range(0.0, std::f32::consts::TAU);
                let p = at + Vec3::new(a.cos(), 0.0, a.sin()) * self.rng.range(1.5, r + 1.5);
                if self.level.walkable_at(p) {
                    let mut m = self.make_monster(kind, p, false);
                    m.aggro = true;
                    m.state = MState::Rise { t: 0.0 };
                    self.particles.burst(&mut self.rng, p + Vec3::Y * 0.1, Vec3::Y, &Burst { n: 25, speed: (0.5, 2.0), up: 2.0, spread: 0.6, life: (0.5, 1.0), size: (0.15, 0.3), color0: [0.3, 0.6, 0.4, 0.5], color1: [0.1, 0.2, 0.15, 0.0], ..Default::default() });
                    self.pending.push(m);
                    break;
                }
            }
        }
        self.sound(Sfx::EnemyShoot, at, 0.8);
    }

    fn fire_ring(&mut self, at: Vec3, n: usize, dmg: f32, speed: f32) {
        for k in 0..n {
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            let d = Vec3::new(a.cos(), 0.0, a.sin());
            self.projectiles.push(Projectile { pos: at + Vec3::Y * 1.0 + d * 1.0, vel: d * speed, kind: ProjKind::FireBolt, from_player: false, dmg, life: 2.2, radius: 0.4, aoe: 0.0, alive: true, age: 0.0 });
        }
        self.effects.push(Effect { kind: EffectKind::Shock { radius: 4.0, color: [1.0, 0.4, 0.1] }, pos: at, t: 0.0, dur: 0.5 });
        self.sound(Sfx::Explosion, at, 0.8);
    }

    fn monster_strike(&mut self, i: usize, aim: Vec3, lib: &Lib) {
        let def = self.monsters[i].def;
        let mpos = self.monsters[i].pos;
        let dmg = self.monsters[i].dmg;
        let ppos = self.player.pos;
        match def.style {
            Style::Melee => {
                let reach = def.range + 0.9 + self.monsters[i].radius(lib) * 0.3;
                let to_p = flat(ppos - mpos);
                let facing = Vec3::new(self.monsters[i].yaw.sin(), 0.0, self.monsters[i].yaw.cos());
                if to_p.length() < reach && to_p.normalize_or_zero().dot(facing) > -0.2 && self.player.leap.is_none() {
                    let k = self.rng.range(0.85, 1.15);
                    self.hurt_player(dmg * k, mpos);
                }
                if def.unique {
                    self.events.push(Event::Shake(0.2));
                }
            }
            Style::Ranged { proj, speed, .. } => {
                let mut from = mpos + Vec3::Y * 1.2 * def.scale;
                if matches!(def.skin, crate::models::SkinId::Gazer) {
                    from = mpos + Vec3::Y * 1.6;
                }
                // Lead the target slightly.
                let target = ppos + Vec3::Y * 1.0;
                let d = (target - from).normalize_or(Vec3::Z);
                let spread = if matches!(proj, ProjKind::VoidBolt) && def.skin == crate::models::SkinId::Gazer { 2 } else { 0 };
                for k in -spread..=spread {
                    let dir = Quat::from_rotation_y(k as f32 * 0.12) * d;
                    self.projectiles.push(Projectile { pos: from, vel: dir * speed, kind: proj, from_player: false, dmg, life: 2.5, radius: 0.3, aoe: 0.0, alive: true, age: 0.0 });
                }
                let s = if proj == ProjKind::Arrow { Sfx::Swing } else { Sfx::EnemyShoot };
                self.sound(s, from, 0.6);
            }
            Style::Slam { radius } => {
                let at = aim;
                if flat(ppos - at).length() < radius + 0.3 && self.player.leap.is_none() {
                    let k = self.rng.range(0.9, 1.1);
                    self.hurt_player(dmg * k, mpos);
                }
                self.effects.push(Effect { kind: EffectKind::Shock { radius: radius * 1.1, color: [1.0, 0.6, 0.3] }, pos: at, t: 0.0, dur: 0.4 });
                self.particles.burst(&mut self.rng, at + Vec3::Y * 0.1, Vec3::ZERO, &Burst { n: 40, speed: (2.0, 6.0), up: 0.6, life: (0.4, 1.0), size: (0.2, 0.5), color0: [0.45, 0.4, 0.35, 0.4], color1: [0.3, 0.25, 0.2, 0.0], drag: 3.0, ..Default::default() });
                self.particles.burst(&mut self.rng, at + Vec3::Y * 0.2, Vec3::ZERO, &Burst { n: 25, speed: (3.0, 8.0), up: 1.2, life: (0.4, 0.8), size: (0.07, 0.0), color0: [2.0, 0.9, 0.3, 1.0], color1: [1.0, 0.3, 0.05, 0.0], gravity: 10.0, kind: 1.0, bounce: 0.4, ..Default::default() });
                self.sound(Sfx::Land, at, 0.9);
                self.events.push(Event::Shake(if def.unique { 0.45 } else { 0.25 }));
            }
        }
    }

    fn hurt_player(&mut self, raw: f32, from: Vec3) {
        if self.player.dead {
            return;
        }
        let armor = self.player.stats.armor;
        let mlvl = 2.0 + self.depth as f32 * 3.0;
        let dmg = raw * (1.0 - armor / (armor + 50.0 + 12.0 * mlvl));
        self.player.hp -= dmg;
        self.player.flash = 0.6;
        self.player.anim.hurt = 0.6;
        self.player.hurt_flash = (self.player.hurt_flash + dmg / self.player.stats.max_life * 3.0).min(1.0);
        self.screen_flash = [1.0, 0.1, 0.05, (dmg / self.player.stats.max_life * 4.0).clamp(0.2, 1.0)];
        let pos = self.player.pos;
        self.float(pos + Vec3::Y * 2.2, format!("{:.0}", dmg), [255, 80, 70], 1.1);
        if self.rng.chance(0.6) {
            self.sound(Sfx::PlayerHurt, pos, 0.8);
        }
        let dir = flat(pos - from).normalize_or_zero();
        self.particles.burst(&mut self.rng, pos + Vec3::Y * 1.2, dir, &Burst { n: 10, speed: (1.5, 4.0), up: 0.6, spread: 0.7, life: (0.3, 0.6), size: (0.06, 0.02), color0: [0.6, 0.02, 0.02, 1.0], color1: [0.3, 0.0, 0.0, 0.0], gravity: 9.0, bounce: 0.3, ..Default::default() });
    }

    fn shatter(&mut self, i: usize, lib: &Lib) {
        let m = &self.monsters[i];
        let skin = lib.skin(m.def.skin);
        let base = glam::Mat4::from_rotation_translation(Quat::from_rotation_y(m.yaw), m.pos) * glam::Mat4::from_scale(Vec3::splat(m.def.scale));
        let pose = crate::anim::pose(skin.body, &m.anim);
        let mut mats = [glam::Mat4::IDENTITY; crate::anim::MAX_JOINTS];
        crate::anim::joint_matrices(skin.body, &pose, base, &mut mats);
        let centre = m.pos + Vec3::Y * 1.0 * m.def.scale;
        let tint = if m.champion { [0.7, 0.8, 1.3] } else { [1.0, 1.0, 1.0] };
        let parts: Vec<(MeshId, glam::Mat4)> = skin.parts.iter().map(|p| (p.mesh, mats[p.joint as usize] * p.local)).collect();
        for (mesh, w) in parts {
            let (scale, rot, pos) = w.to_scale_rotation_translation();
            let out = (pos - centre).normalize_or(Vec3::Y);
            let vel = out * self.rng.range(2.0, 5.0) + Vec3::Y * self.rng.range(2.0, 6.0) + self.rng.unit3();
            let spin = self.rng.unit3() * self.rng.range(3.0, 10.0);
            self.debris.push(Debris { mesh, pos, vel, rot, spin, scale, local: glam::Mat4::IDENTITY, life: 3.5, age: 0.0, tint });
        }
        let pos = m.pos;
        self.particles.burst(&mut self.rng, pos + Vec3::Y * 1.0, Vec3::Y, &Burst { n: 30, speed: (1.0, 4.0), up: 0.5, life: (0.4, 1.0), size: (0.2, 0.5), color0: [0.6, 0.58, 0.5, 0.3], color1: [0.4, 0.38, 0.35, 0.0], drag: 2.0, ..Default::default() });
    }

    fn explosion(&mut self, at: Vec3, color: [f32; 3], scale: f32) {
        let c0 = [color[0] * 3.0, color[1] * 3.0, color[2] * 3.0, 1.0];
        self.particles.burst(&mut self.rng, at, Vec3::ZERO, &Burst { n: (50.0 * scale) as usize, speed: (3.0 * scale, 9.0 * scale), up: 0.4, spread: 1.0, life: (0.3, 0.7), size: (0.35 * scale, 0.05), color0: c0, color1: [color[0], color[1] * 0.3, color[2] * 0.2, 0.0], drag: 3.5, ..Default::default() });
        self.particles.burst(&mut self.rng, at, Vec3::ZERO, &Burst { n: (35.0 * scale) as usize, speed: (5.0, 13.0 * scale), up: 0.8, spread: 1.0, life: (0.5, 1.2), size: (0.06, 0.0), color0: [3.0, 2.0, 0.8, 1.0], color1: [1.5, 0.4, 0.05, 0.0], gravity: 9.0, drag: 0.6, kind: 1.0, bounce: 0.35, ..Default::default() });
        self.particles.burst(&mut self.rng, at, Vec3::Y, &Burst { n: (14.0 * scale) as usize, speed: (0.5, 2.0), up: 1.5, life: (1.0, 2.0), size: (0.4 * scale, 1.0 * scale), color0: [0.15, 0.12, 0.1, 0.35], color1: [0.08, 0.07, 0.06, 0.0], drag: 1.5, ..Default::default() });
        self.effects.push(Effect { kind: EffectKind::Flash { color, radius: 9.0 * scale, intensity: 9.0 }, pos: at, t: 0.0, dur: 0.35 });
    }

    fn firework(&mut self, at: Vec3) {
        let hue = self.rng.f32();
        let col = [1.0 + hue * 2.0, 0.6 + (1.0 - hue) * 1.5, 0.3 + hue, 1.0];
        self.particles.burst(&mut self.rng, at, Vec3::ZERO, &Burst { n: 70, speed: (4.0, 7.0), up: 0.0, spread: 1.0, life: (0.9, 1.6), size: (0.07, 0.0), color0: col, color1: [col[0] * 0.4, col[1] * 0.2, col[2] * 0.2, 0.0], gravity: 3.0, drag: 1.2, kind: 2.0, ..Default::default() });
        self.sound(Sfx::Explosion, at, 0.4);
    }

    fn update_projectiles(&mut self, dt: f32, lib: &Lib) {
        let n = self.projectiles.len();
        for k in 0..n {
            let mut pr = self.projectiles[k];
            if !pr.alive {
                continue;
            }
            pr.age += dt;
            pr.life -= dt;
            let np = pr.pos + pr.vel * dt;
            let mut hit: Option<Option<usize>> = None;
            // Walls.
            if self.level.tile_at(np).blocks_projectiles() || pr.life <= 0.0 {
                hit = Some(None);
            }
            if hit.is_none() {
                if pr.from_player {
                    for (i, m) in self.monsters.iter().enumerate() {
                        if !m.alive() || matches!(m.state, MState::Rise { .. }) {
                            continue;
                        }
                        let r = m.radius(lib) + pr.radius;
                        let c = m.pos + Vec3::Y * (m.height(lib) * 0.5).min(1.2);
                        let d = np - c;
                        if Vec3::new(d.x, d.y * 0.5, d.z).length() < r + 0.2 {
                            hit = Some(Some(i));
                            break;
                        }
                    }
                } else if !self.player.dead && self.player.leap.is_none() {
                    let c = self.player.pos + Vec3::Y * 1.0;
                    let d = np - c;
                    if Vec3::new(d.x, d.y * 0.5, d.z).length() < 0.45 + pr.radius {
                        hit = Some(None);
                        self.hurt_player(pr.dmg, pr.pos);
                    }
                }
            }
            // Trails.
            let (c0, c1, size) = match pr.kind {
                ProjKind::Fireball => ([3.0, 1.2, 0.3, 1.0], [1.0, 0.2, 0.02, 0.0], 0.35),
                ProjKind::FireBolt => ([3.0, 1.0, 0.2, 1.0], [1.0, 0.15, 0.02, 0.0], 0.25),
                ProjKind::VoidBolt => ([1.2, 0.5, 3.0, 1.0], [0.3, 0.1, 1.0, 0.0], 0.25),
                ProjKind::Acid => ([0.6, 2.0, 0.3, 1.0], [0.1, 0.5, 0.05, 0.0], 0.2),
                ProjKind::Arrow => ([0.4, 0.4, 0.4, 0.2], [0.2, 0.2, 0.2, 0.0], 0.03),
            };
            if pr.kind != ProjKind::Arrow || self.rng.chance(0.3) {
                let cnt = if pr.kind == ProjKind::Fireball { 3 } else { 1 };
                for _ in 0..cnt {
                    let pos = pr.pos + self.rng.unit3() * size * 0.3;
                    let life = self.rng.range(0.2, 0.45);
                    let vel = -pr.vel * 0.05 + self.rng.unit3() * 0.4 + Vec3::Y * 0.5;
                    let s0 = size * self.rng.range(0.6, 1.0);
                    self.particles.one(P { pos, vel, age: 0.0, life, size0: s0, size1: 0.02, color0: c0, color1: c1, gravity: -1.0, drag: 1.0, kind: 0.0, bounce: 0.0 });
                }
            }
            pr.pos = np;
            if let Some(target) = hit {
                pr.alive = false;
                self.projectiles[k] = pr;
                self.projectile_impact(pr, target);
            } else {
                self.projectiles[k] = pr;
            }
        }
        self.projectiles.retain(|p| p.alive);
    }

    fn projectile_impact(&mut self, pr: Projectile, target: Option<usize>) {
        let at = pr.pos;
        match pr.kind {
            ProjKind::Fireball => {
                self.explosion(at, [1.0, 0.45, 0.1], 1.0);
                self.sound(Sfx::Explosion, at, 0.9);
                self.events.push(Event::Shake(0.12));
                for i in 0..self.monsters.len() {
                    let m = &self.monsters[i];
                    if !m.alive() {
                        continue;
                    }
                    let d = flat(m.pos - at).length();
                    if d < pr.aoe + m.def.scale * 0.3 || Some(i) == target {
                        let fall = if Some(i) == target { 1.0 } else { 1.0 - 0.5 * (d / pr.aoe).min(1.0) };
                        let crit = self.rng.chance(self.player.stats.crit);
                        let dir = flat(m.pos - at).normalize_or_zero();
                        self.damage_monster(i, pr.dmg * fall * if crit { 2.0 } else { 1.0 }, dir, crit, 2);
                        if self.monsters[i].alive() && !self.monsters[i].def.unique {
                            self.monsters[i].knock += dir * 3.0;
                        }
                    }
                }
                for i in 0..self.level.props.len() {
                    let p = &self.level.props[i];
                    if p.alive && p.kind.breakable() && flat(p.pos - at).length() < pr.aoe {
                        self.break_prop(i);
                    }
                }
            }
            ProjKind::Arrow => {
                self.particles.burst(&mut self.rng, at, -pr.vel.normalize_or_zero(), &Burst { n: 6, speed: (1.0, 3.0), life: (0.2, 0.4), size: (0.04, 0.0), color0: [1.0, 0.9, 0.7, 1.0], color1: [0.5, 0.4, 0.3, 0.0], kind: 1.0, gravity: 5.0, ..Default::default() });
            }
            ProjKind::FireBolt => {
                self.explosion(at, [1.0, 0.4, 0.1], 0.45);
            }
            ProjKind::VoidBolt => {
                self.explosion(at, [0.5, 0.25, 1.0], 0.45);
            }
            ProjKind::Acid => {
                self.particles.burst(&mut self.rng, at, Vec3::Y, &Burst { n: 18, speed: (1.0, 3.0), up: 1.0, life: (0.3, 0.7), size: (0.12, 0.02), color0: [0.5, 1.8, 0.3, 1.0], color1: [0.1, 0.4, 0.05, 0.0], gravity: 8.0, bounce: 0.2, ..Default::default() });
            }
        }
    }

    fn update_effects(&mut self, dt: f32, lib: &Lib) {
        let n = self.effects.len();
        for k in 0..n {
            let mut e = self.effects[k].clone();
            let prev_t = e.t;
            e.t += dt;
            let frac = (e.t / e.dur).min(1.0);
            match &mut e.kind {
                EffectKind::Nova { radius, hit } => {
                    let r = *radius * (1.0 - (1.0 - frac).powi(2));
                    let lvl = self.player.level as f32;
                    let dmg = (9.0 + 3.5 * lvl) * self.spell_mult();
                    let mut new_hits = Vec::new();
                    for (i, m) in self.monsters.iter().enumerate() {
                        if m.alive() && !hit.contains(&m.id) && flat(m.pos - e.pos).length() < r + m.radius(lib) {
                            new_hits.push((i, m.id));
                        }
                    }
                    for (i, id) in new_hits {
                        hit.push(id);
                        let dir = flat(self.monsters[i].pos - e.pos).normalize_or_zero();
                        self.damage_monster(i, dmg, dir, false, 3);
                        let m = &mut self.monsters[i];
                        if m.def.unique {
                            m.chill = 3.0;
                        } else {
                            m.frozen = 1.6;
                            m.chill = 4.0;
                        }
                    }
                }
                EffectKind::Meteor { from: _, radius, dmg, player } => {
                    if e.t >= e.dur && prev_t < e.dur {
                        let (radius, dmg, player) = (*radius, *dmg, *player);
                        self.meteor_impact(e.pos, radius, dmg, player);
                    } else if e.t < e.dur {
                        // Flaming trail along the fall path.
                        if let EffectKind::Meteor { from, .. } = e.kind {
                            let p = from.lerp(e.pos, frac * frac);
                            for _ in 0..4 {
                                let pos = p + self.rng.unit3() * 0.6;
                                let life = self.rng.range(0.3, 0.8);
                                let vel = self.rng.unit3() * 0.8;
                                self.particles.one(P { pos, vel, age: 0.0, life, size0: self.rng.range(0.4, 0.8), size1: 0.05, color0: [3.0, 1.2, 0.3, 1.0], color1: [0.8, 0.1, 0.02, 0.0], gravity: 0.0, drag: 1.0, kind: 0.0, bounce: 0.0 });
                            }
                            let pos = p + self.rng.unit3() * 0.5;
                            self.particles.one(P { pos, vel: Vec3::Y * 0.3, age: 0.0, life: 1.5, size0: 0.6, size1: 1.4, color0: [0.12, 0.1, 0.09, 0.4], color1: [0.06, 0.05, 0.05, 0.0], gravity: 0.0, drag: 0.5, kind: 0.0, bounce: 0.0 });
                        }
                    }
                }
                EffectKind::Burning { radius, dps, player } => {
                    if self.rng.chance(dt * 25.0) {
                        let a = self.rng.range(0.0, std::f32::consts::TAU);
                        let r = self.rng.range(0.0, *radius);
                        let pos = e.pos + Vec3::new(a.cos() * r, 0.1, a.sin() * r);
                        let life = self.rng.range(0.3, 0.7);
                        self.particles.one(P { pos, vel: Vec3::Y * self.rng.range(1.0, 2.5), age: 0.0, life, size0: 0.3, size1: 0.05, color0: [2.5, 0.9, 0.2, 1.0], color1: [0.8, 0.1, 0.0, 0.0], gravity: 0.0, drag: 0.5, kind: 0.0, bounce: 0.0 });
                    }
                    if *player {
                        for m in &mut self.monsters {
                            if m.alive() && flat(m.pos - e.pos).length() < *radius {
                                m.burn += *dps * dt;
                            }
                        }
                    } else if flat(self.player.pos - e.pos).length() < *radius {
                        let d = *dps * dt;
                        self.player.hp -= d;
                    }
                }
                _ => {}
            }
            self.effects[k] = e;
        }
        self.effects.retain(|e| e.t < e.dur);
    }

    fn meteor_impact(&mut self, at: Vec3, radius: f32, dmg: f32, player: bool) {
        self.explosion(at + Vec3::Y * 0.5, [1.0, 0.4, 0.08], 2.0);
        self.sound(Sfx::Explosion, at, 1.0);
        self.events.push(Event::Shake(0.6));
        self.effects.push(Effect { kind: EffectKind::Shock { radius: radius * 1.3, color: [1.0, 0.5, 0.15] }, pos: at, t: 0.0, dur: 0.5 });
        self.effects.push(Effect { kind: EffectKind::Burning { radius: radius * 0.7, dps: dmg * 0.12, player }, pos: at, t: 0.0, dur: 4.0 });
        // Chunks of rock flung up at the viewer.
        for _ in 0..10 {
            let vel = Vec3::new(self.rng.signed() * 5.0, self.rng.range(6.0, 12.0), self.rng.signed() * 5.0);
            let spin = self.rng.unit3() * 8.0;
            let s = self.rng.range(0.12, 0.3);
            self.debris.push(Debris { mesh: u32::MAX - 10, pos: at + Vec3::Y * 0.5, vel, rot: Quat::IDENTITY, spin, scale: Vec3::splat(s), local: glam::Mat4::IDENTITY, life: 2.5, age: 0.0, tint: [1.0, 1.0, 1.0] });
        }
        if player {
            for i in 0..self.monsters.len() {
                let m = &self.monsters[i];
                if m.alive() && flat(m.pos - at).length() < radius + m.def.scale * 0.3 {
                    let dir = flat(m.pos - at).normalize_or(Vec3::X);
                    let crit = self.rng.chance(self.player.stats.crit);
                    self.damage_monster(i, dmg * if crit { 2.0 } else { 1.0 }, dir, crit, 2);
                    if self.monsters[i].alive() && !self.monsters[i].def.unique {
                        self.monsters[i].knock += dir * 8.0;
                    }
                }
            }
            for i in 0..self.level.props.len() {
                let p = &self.level.props[i];
                if p.alive && p.kind.breakable() && flat(p.pos - at).length() < radius {
                    self.break_prop(i);
                }
            }
        } else if flat(self.player.pos - at).length() < radius && self.player.leap.is_none() {
            self.hurt_player(dmg, at);
        }
    }

    pub fn goto_level(&mut self, depth: usize) {
        self.start_level(depth.min(3));
        self.player.level = 1 + depth as u32 * 3;
        self.refresh_stats();
        self.player.hp = self.player.stats.max_life;
        self.player.mana = self.player.stats.max_mana;
    }

    /// Stages a busy scene around the hero (for screenshots and tests).
    pub fn showcase(&mut self) {
        let p = self.player.pos;
        let fwd = Vec3::new(0.7, 0.0, 0.7);
        let side = Vec3::new(0.7, 0.0, -0.7);
        let kinds: &[MonsterKind] = match self.level.theme {
            Theme::Crypt => &[MonsterKind::Skeleton, MonsterKind::Zombie, MonsterKind::SkeletonArcher, MonsterKind::SkeletonKing],
            Theme::Caverns => &[MonsterKind::Spider, MonsterKind::Ghoul, MonsterKind::Slime, MonsterKind::Bat],
            Theme::Hellforge => &[MonsterKind::Imp, MonsterKind::Demon, MonsterKind::Hellhound, MonsterKind::Forgemaster],
            Theme::Abyss => &[MonsterKind::Wraith, MonsterKind::VoidKnight, MonsterKind::Gazer, MonsterKind::Malgrath],
        };
        for (i, k) in kinds.iter().enumerate() {
            let at = p + fwd * (3.0 + (i % 2) as f32 * 2.5) + side * ((i as f32 - 1.5) * 2.2);
            let at = if self.level.walkable_at(at) { at } else { p + side * (i as f32 - 1.5) };
            let mut m = self.make_monster(*k, at, i == 0);
            m.yaw = yaw_of(p - at);
            m.cd = 99.0;
            self.monsters.push(m);
        }
        for (i, r) in [Rarity::Unique, Rarity::Rare, Rarity::Magic].iter().enumerate() {
            let mut it = roll_item(&mut self.rng, 5, 0.0);
            it.rarity = *r;
            let at = p - fwd * 2.0 + side * (i as f32 - 1.0) * 1.3;
            let id = self.new_id();
            self.loot.push(GroundItem { id, pos: at, from: at, t: 5.0, loot: Loot::Item(it), yaw: i as f32 });
        }
        let target = p + fwd * 4.0;
        let from = target + self.toward_viewer * 26.0 + Vec3::Y * 6.0;
        self.effects.push(Effect { kind: EffectKind::Meteor { from, radius: 4.2, dmg: 0.0, player: true }, pos: target, t: 0.2, dur: 1.15 });
        self.effects.push(Effect { kind: EffectKind::Telegraph { radius: 4.2 }, pos: target, t: 0.2, dur: 1.15 });
        self.projectiles.push(Projectile { pos: p + Vec3::Y * 1.3 + side * 1.0, vel: fwd * 3.0, kind: ProjKind::Fireball, from_player: true, dmg: 0.0, life: 30.0, radius: 0.35, aoe: 2.4, alive: true, age: 0.0 });
    }

    /// Lantern-light focus point: the hero's chest.
    pub fn hero_chest(&self) -> Vec3 {
        self.player.pos + Vec3::Y * (1.2 + self.player.height)
    }
}
