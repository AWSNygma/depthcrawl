//! Turns the game state into instanced draw lists, lights and particles.

use glam::{Mat4, Quat, Vec3};

use super::items::Rarity;
use super::level::{Level, PropKind, TILE, Theme, Tile, world_of};
use super::monsters::{MonsterKind, ProjKind};
use super::{EffectKind, Game, GameState, Loot, MState};
use crate::anim::{self, MAX_JOINTS};
use crate::models::{Lib, SkinId};
use crate::render::mesh::hashf;
use crate::render::{DrawList, GpuLight, Instance, MeshId, Particle, SceneParams};

pub struct Static {
    pub pos: Vec3,
    pub mesh: MeshId,
    pub inst: Instance,
    pub shadow: bool,
}

/// Level geometry that never changes: floors, walls, cliffs, liquids, stairs.
pub fn build_statics(level: &Level, lib: &Lib) -> Vec<Static> {
    let tm = &lib.themes[level.theme.index()];
    let mut out = Vec::new();
    let abyss = level.theme == Theme::Abyss;
    for y in 0..level.h {
        for x in 0..level.w {
            let t = level.tile(x, y);
            let p = world_of(x, y);
            let v = level.variant[level.idx(x, y)] as usize;
            let rot = Mat4::from_rotation_y((v / 3 % 4) as f32 * std::f32::consts::FRAC_PI_2);
            match t {
                Tile::Floor => {
                    let mesh = tm.floors[v % tm.floors.len()];
                    let mut inst = Instance::new(Mat4::from_translation(p) * rot);
                    if abyss {
                        inst = inst.mode(4);
                    }
                    out.push(Static { pos: p, mesh, inst, shadow: false });
                    // Cliff faces under floor next to an opening.
                    let edge = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| matches!(level.tile(x + dx, y + dy), Tile::Pit | Tile::Lava | Tile::Water) || (abyss && level.tile(x + dx, y + dy) == Tile::Void));
                    if edge {
                        let s = 0.72;
                        out.push(Static { pos: p, mesh: tm.cliff, inst: Instance::new(Mat4::from_translation(p) * rot * Mat4::from_scale(Vec3::new(s, 1.0 + (v % 5) as f32 * 0.08, s))), shadow: false });
                    }
                }
                Tile::StairsDown => {
                    out.push(Static { pos: p, mesh: tm.stairs_down, inst: Instance::new(Mat4::from_translation(p)), shadow: false });
                }
                Tile::Wall => {
                    let mesh = tm.walls[v % tm.walls.len()];
                    let mut inst = Instance::new(Mat4::from_translation(p) * rot).cutaway();
                    if level.theme == Theme::Hellforge {
                        inst = inst.mode(5);
                    }
                    out.push(Static { pos: p, mesh, inst, shadow: true });
                }
                Tile::Lava => {
                    out.push(Static { pos: p, mesh: lib.quad, inst: Instance::new(Mat4::from_translation(p - Vec3::Y * 0.42)).mode(1), shadow: false });
                }
                Tile::Water => {
                    out.push(Static { pos: p, mesh: lib.quad, inst: Instance::new(Mat4::from_translation(p - Vec3::Y * 0.3)).mode(2), shadow: false });
                }
                _ => {}
            }
        }
    }
    out
}

pub fn void_depth(theme: Theme) -> f32 {
    match theme {
        Theme::Crypt => -9.0,
        Theme::Caverns => -7.0,
        Theme::Hellforge => -6.0,
        Theme::Abyss => -26.0,
    }
}

pub fn scene_params(game: &Game, time: f32, shadows: bool) -> SceneParams {
    let p = &game.player;
    let lantern = p.pos + Vec3::new(0.0, 3.7 + p.height * 0.6, 0.0);
    let flick = 1.0 + 0.03 * (time * 11.0).sin() + 0.02 * (time * 23.0).sin();
    let (lc, li, amb, ground, fog, fs, fe, key, kc) = match game.level.theme {
        Theme::Crypt => ([1.0, 0.8, 0.58], 7.5, [0.03, 0.035, 0.055], 0.35, [0.003, 0.003, 0.005], 10.0, 21.0, Vec3::new(-0.4, 0.8, 0.3), [0.05, 0.06, 0.09]),
        Theme::Caverns => ([0.95, 0.85, 0.7], 7.0, [0.015, 0.04, 0.04], 0.4, [0.002, 0.005, 0.005], 10.0, 21.0, Vec3::new(0.3, 0.8, -0.4), [0.03, 0.07, 0.07]),
        Theme::Hellforge => ([1.0, 0.72, 0.5], 6.5, [0.06, 0.02, 0.012], 0.6, [0.012, 0.002, 0.001], 11.0, 23.0, Vec3::new(0.2, 0.5, 0.6), [0.12, 0.04, 0.02]),
        Theme::Abyss => ([0.85, 0.85, 1.0], 7.0, [0.03, 0.025, 0.06], 0.5, [0.004, 0.003, 0.01], 13.0, 30.0, Vec3::new(-0.3, 0.9, -0.2), [0.07, 0.05, 0.12]),
    };
    let fury = if p.fury > 0.0 { 1.15 } else { 1.0 };
    let i = li * flick * fury;
    SceneParams {
        time,
        lantern,
        lantern_radius: 15.0,
        lantern_color: [lc[0] * i, lc[1] * i, lc[2] * i],
        ambient: amb,
        ambient_ground: ground,
        fog,
        fog_start: fs,
        fog_end: fe,
        focus: game.hero_chest(),
        cutaway_radius: 2.6,
        key_dir: key.normalize(),
        key_color: kc,
        rim: 0.35,
        shadows,
    }
}

fn add_skin(list: &mut DrawList, lib: &Lib, id: SkinId, base: Mat4, a: &anim::Anim, tint: [f32; 3], glow: f32, flash: f32, dissolve: f32) {
    let skin = lib.skin(id);
    let pose = anim::pose(skin.body, a);
    let mut mats = [Mat4::IDENTITY; MAX_JOINTS];
    anim::joint_matrices(skin.body, &pose, base, &mut mats);
    for part in &skin.parts {
        let m = mats[part.joint as usize] * part.local;
        list.add(part.mesh, Instance::new(m).tint(tint).glow(glow).flash(flash).dissolve(dissolve));
    }
}

fn flicker(t: f32, seed: u32, amount: f32) -> f32 {
    let s = (seed % 1000) as f32;
    1.0 + amount * (0.12 * (t * 9.0 + s).sin() + 0.08 * (t * 17.3 + s * 1.7).sin() + 0.05 * (t * 31.0 + s * 0.3).sin())
}

pub fn draw(game: &Game, lib: &Lib, statics: &[Static], list: &mut DrawList, focus: Vec3, time: f32) {
    let r2 = 36.0f32 * 36.0;
    let near = |p: Vec3| {
        let dx = p.x - focus.x;
        let dz = p.z - focus.z;
        dx * dx + dz * dz < r2
    };
    for s in statics {
        if near(s.pos) {
            list.opaque.push(crate::render::DrawItem { mesh: s.mesh, inst: s.inst, shadow: s.shadow });
        }
    }
    let theme = game.level.theme;
    let tm = &lib.themes[theme.index()];
    // The bottom of every pit.
    let lc = Vec3::new(game.level.w as f32 * TILE * 0.5, super::draw::void_depth(theme), game.level.h as f32 * TILE * 0.5);
    let void_mode = match theme {
        Theme::Abyss => 3,
        Theme::Hellforge => 1,
        Theme::Caverns => 2,
        Theme::Crypt => 0,
    };
    list.add_noshadow(lib.void_plane, Instance::new(Mat4::from_translation(lc)).mode(void_mode).tint([0.2, 0.2, 0.22]));

    // Props.
    for p in &game.level.props {
        if !near(p.pos) {
            continue;
        }
        let base = Mat4::from_translation(p.pos) * Mat4::from_rotation_y(p.yaw) * Mat4::from_scale(Vec3::splat(p.scale));
        let hovered = game.hover.prop.is_some_and(|i| std::ptr::eq(&game.level.props[i], p));
        let hl = if hovered { 0.35 } else { 0.0 };
        if !p.alive {
            continue;
        }
        let mesh = match p.kind {
            PropKind::Torch => lib.torch,
            PropKind::Brazier => lib.brazier,
            PropKind::Pillar => tm.pillar,
            PropKind::Barrel => lib.barrel,
            PropKind::Crate => lib.crate_,
            PropKind::Chest => lib.chest_base,
            PropKind::Urn => lib.urn,
            PropKind::Bones => lib.bones,
            PropKind::Candles => lib.candles,
            PropKind::Sarcophagus => lib.sarcophagus,
            PropKind::Banner => lib.banner,
            PropKind::Mushrooms => lib.mushrooms,
            PropKind::Crystal => lib.crystal,
            PropKind::Anvil => lib.anvil,
            PropKind::Cage => lib.cage,
            PropKind::Shrine => lib.shrine,
            PropKind::Statue => lib.statue,
            PropKind::Rubble => lib.rubble,
            PropKind::Stalagmite => lib.stalagmite,
            PropKind::Spire => lib.spire,
            PropKind::ChainPost => lib.chain_post,
            PropKind::Arch => tm.arch,
        };
        let shadow = !matches!(p.kind, PropKind::Bones | PropKind::Candles | PropKind::Rubble | PropKind::Banner | PropKind::Torch);
        let mut inst = Instance::new(base).glow(hl);
        if matches!(p.kind, PropKind::Pillar) && theme == Theme::Hellforge {
            inst = inst.mode(4);
        }
        if matches!(p.kind, PropKind::Pillar | PropKind::Arch | PropKind::Statue | PropKind::Spire | PropKind::Stalagmite | PropKind::Cage) {
            inst = inst.cutaway();
        }
        if shadow {
            list.add(mesh, inst);
        } else {
            list.add_noshadow(mesh, inst);
        }
        if p.kind == PropKind::Chest {
            let lid = base * Mat4::from_translation(Vec3::new(0.0, 0.5, -0.32)) * Mat4::from_rotation_x(-p.state * 1.9);
            list.add(lib.chest_lid, Instance::new(lid).glow(hl));
            if !p.used {
                let k = 0.5 + 0.5 * (time * 2.5 + p.seed as f32).sin();
                list.lights.push(GpuLight::new(p.pos + Vec3::Y * 1.0, 3.0, [1.0, 0.8, 0.3], 0.5 + 0.4 * k));
            }
        }
        if p.kind == PropKind::Shrine && !p.used {
            let y = 1.85 + 0.12 * (time * 1.6).sin();
            let m = Mat4::from_translation(p.pos + Vec3::Y * y) * Mat4::from_scale(Vec3::splat(0.22));
            list.glow(lib.fx_sphere, Instance::new(m).tint([0.4, 0.9, 1.0]).glow(2.5).fresnel(-0.6, 0.0));
            list.glow(lib.fx_sphere, Instance::new(m * Mat4::from_scale(Vec3::splat(1.8))).tint([0.2, 0.5, 1.0]).glow(0.6).fresnel(0.9, 0.0));
        }
        if let Some(l) = p.light {
            if p.kind == PropKind::Shrine && p.used {
                continue;
            }
            let pos = p.pos + Quat::from_rotation_y(p.yaw) * l.offset * p.scale;
            let k = flicker(time, p.seed, l.flicker);
            list.lights.push(GpuLight::new(pos, l.radius, l.color, l.intensity * k));
        }
    }
    for &(pos, scale, phase) in &game.level.floaters {
        if !near(pos) {
            continue;
        }
        let bob = (time * 0.4 + phase).sin() * 0.5;
        let m = Mat4::from_translation(pos + Vec3::Y * bob) * Mat4::from_rotation_y(phase + time * 0.05) * Mat4::from_scale(Vec3::splat(scale));
        list.add_noshadow(lib.floating_rock, Instance::new(m));
    }
    for &l in &game.level.lava_lights {
        if near(l) {
            let k = 1.0 + 0.15 * (time * 1.3 + l.x).sin();
            list.lights.push(GpuLight::new(l, 6.0, [1.0, 0.35, 0.08], 2.4 * k));
        }
    }
    if let Some((sx, sy)) = game.level.stairs {
        let p = world_of(sx, sy);
        let col = match theme {
            Theme::Crypt => [1.0, 0.4, 0.15],
            Theme::Caverns => [0.3, 1.0, 0.7],
            Theme::Hellforge => [1.0, 0.3, 0.05],
            Theme::Abyss => [0.4, 0.5, 1.0],
        };
        list.lights.push(GpuLight::new(p + Vec3::new(0.0, -1.8, 0.6), 5.0, col, 4.0));
        if game.hover.stairs {
            list.glow(lib.fx_ring, Instance::new(Mat4::from_translation(p + Vec3::Y * 0.05) * Mat4::from_scale(Vec3::splat(1.1))).tint(col).glow(1.5));
        }
    }

    // Hero.
    let pl = &game.player;
    let base = Mat4::from_translation(pl.pos + Vec3::Y * pl.height) * Mat4::from_rotation_y(pl.yaw);
    let glow = if pl.fury > 0.0 { 0.12 } else { 0.0 };
    let tint = if pl.fury > 0.0 { [1.2, 0.85, 0.8] } else { [1.0, 1.0, 1.0] };
    if !matches!(game.state, GameState::Transition { t, .. } if t > 0.9 && t < 1.0) {
        add_skin(list, lib, SkinId::Hero, base, &pl.anim, tint, glow, pl.flash * 0.6, 0.0);
    }
    if let Some(c) = pl.cast {
        let k = (c.t / c.dur * std::f32::consts::PI).sin();
        let col = c.skill.color();
        let col = [col[0] as f32 / 255.0, col[1] as f32 / 255.0, col[2] as f32 / 255.0];
        let hand = pl.pos + Vec3::Y * 1.3 + Vec3::new(pl.yaw.sin(), 0.0, pl.yaw.cos()) * 0.45;
        list.lights.push(GpuLight::new(hand, 5.0, col, 4.0 * k));
        list.glow(lib.fx_sphere, Instance::new(Mat4::from_translation(hand) * Mat4::from_scale(Vec3::splat(0.18 * k + 0.02))).tint(col).glow(3.0).fresnel(-0.5, 0.0));
    }

    // Monsters.
    for m in &game.monsters {
        if !near(m.pos) {
            continue;
        }
        let mut dissolve = 0.0;
        match m.state {
            MState::Dead { t } => {
                if m.def.shatter {
                    continue;
                }
                if t > 1.4 {
                    dissolve = ((t - 1.4) / 1.6).min(1.0);
                }
            }
            MState::Rise { t } => dissolve = (1.0 - t).clamp(0.0, 1.0) * 0.95,
            _ => {}
        }
        let mut tint = [1.0, 1.0, 1.0];
        let mut glow = 0.0;
        if m.champion {
            tint = [0.8, 0.9, 1.35];
            glow = 0.08;
        }
        if m.frozen > 0.0 {
            tint = [0.55, 0.85, 1.6];
            glow = 0.3;
        } else if m.chill > 0.0 {
            tint = [0.8, 0.95, 1.25];
        }
        if game.hover.monster == Some(m.id) {
            glow += 0.25;
            tint = [tint[0] * 1.25, tint[1] * 0.9, tint[2] * 0.9];
        }
        let base = Mat4::from_translation(m.pos) * Mat4::from_rotation_y(m.yaw) * Mat4::from_scale(Vec3::splat(m.def.scale));
        add_skin(list, lib, m.def.skin, base, &m.anim, tint, glow, m.flash * 0.7, dissolve);
        // Signature lights.
        let light = match m.kind {
            MonsterKind::Imp => Some(([1.0, 0.4, 0.1], 4.0, 1.5)),
            MonsterKind::Hellhound => Some(([1.0, 0.35, 0.05], 4.0, 1.5)),
            MonsterKind::Wraith => Some(([0.4, 0.8, 1.0], 4.5, 1.5)),
            MonsterKind::Gazer => Some(([0.8, 0.3, 1.0], 5.0, 1.6)),
            MonsterKind::Forgemaster => Some(([1.0, 0.4, 0.08], 7.0, 3.0)),
            MonsterKind::Malgrath => Some(([1.0, 0.35, 0.1], 10.0, 4.5)),
            MonsterKind::SkeletonKing => Some(([0.4, 1.0, 0.5], 5.0, 2.0)),
            MonsterKind::Broodmother => Some(([0.5, 1.0, 0.4], 5.0, 1.6)),
            MonsterKind::Slime => Some(([0.4, 1.0, 0.3], 3.0, 0.8)),
            _ => None,
        };
        if let Some((col, r, i)) = light {
            if m.alive() {
                list.lights.push(GpuLight::new(m.pos + Vec3::Y * 1.3 * m.def.scale, r, col, i));
            }
        }
        if game.hover.monster == Some(m.id) {
            let s = m.radius(lib) * 1.4 + 0.2;
            list.glow(lib.cursor_ring, Instance::new(Mat4::from_translation(m.pos + Vec3::Y * 0.04) * Mat4::from_rotation_y(time * 1.5) * Mat4::from_scale(Vec3::splat(s))).tint([1.0, 0.15, 0.1]).glow(1.6));
        }
    }

    // Projectiles.
    for pr in &game.projectiles {
        let (col, size, li) = match pr.kind {
            ProjKind::Fireball => ([1.0, 0.45, 0.1], 0.42, 5.0),
            ProjKind::FireBolt => ([1.0, 0.35, 0.08], 0.3, 2.5),
            ProjKind::VoidBolt => ([0.55, 0.3, 1.0], 0.3, 2.5),
            ProjKind::Acid => ([0.4, 1.0, 0.25], 0.26, 1.5),
            ProjKind::Arrow => ([0.0, 0.0, 0.0], 0.0, 0.0),
        };
        if pr.kind == ProjKind::Arrow {
            let q = Quat::from_rotation_arc(Vec3::Z, pr.vel.normalize_or(Vec3::Z));
            list.add(lib.arrow, Instance::new(Mat4::from_rotation_translation(q, pr.pos)));
            continue;
        }
        let m = Mat4::from_translation(pr.pos);
        list.glow(lib.fx_sphere, Instance::new(m * Mat4::from_scale(Vec3::splat(size))).tint(col).glow(4.0).fresnel(-0.7, 0.0));
        list.glow(lib.fx_sphere, Instance::new(m * Mat4::from_scale(Vec3::splat(size * 0.45))).tint([1.0, 0.95, 0.85]).glow(6.0));
        list.lights.push(GpuLight::new(pr.pos, 6.0, col, li));
    }

    // Effects.
    for e in &game.effects {
        let f = (e.t / e.dur).min(1.0);
        match &e.kind {
            EffectKind::Shock { radius, color } => {
                let r = radius * (1.0 - (1.0 - f).powi(3));
                let m = Mat4::from_translation(e.pos + Vec3::Y * 0.06) * Mat4::from_scale(Vec3::new(r, 1.0, r));
                list.glow(lib.fx_ring, Instance::new(m).tint(*color).glow(3.0 * (1.0 - f)));
                list.glow(lib.fx_tube, Instance::new(Mat4::from_translation(e.pos) * Mat4::from_scale(Vec3::new(r, 0.6 * (1.0 - f), r))).tint(*color).glow(0.8 * (1.0 - f)).fresnel(0.8, 0.0));
            }
            EffectKind::Nova { radius, .. } => {
                let r = radius * (1.0 - (1.0 - f).powi(2));
                let fade = 1.0 - f;
                list.glow(lib.fx_ring, Instance::new(Mat4::from_translation(e.pos + Vec3::Y * 0.06) * Mat4::from_scale(Vec3::new(r, 1.0, r))).tint([0.5, 0.8, 1.0]).glow(3.0 * fade));
                list.glow(lib.fx_tube, Instance::new(Mat4::from_translation(e.pos) * Mat4::from_scale(Vec3::new(r, 1.4 * fade, r))).tint([0.4, 0.7, 1.0]).glow(1.2 * fade).fresnel(0.6, 0.0));
                list.lights.push(GpuLight::new(e.pos + Vec3::Y * 1.0, r + 3.0, [0.5, 0.75, 1.0], 4.0 * fade));
            }
            EffectKind::Telegraph { radius } => {
                let m = Mat4::from_translation(e.pos + Vec3::Y * 0.035);
                list.glow(lib.fx_disc, Instance::new(m * Mat4::from_scale(Vec3::new(*radius, 1.0, *radius))).tint([1.0, 0.12, 0.05]).glow(0.05 + 0.04 * (time * 12.0).sin().abs()));
                list.glow(lib.fx_disc, Instance::new(m * Mat4::from_scale(Vec3::new(radius * f, 1.0, radius * f))).tint([1.0, 0.25, 0.05]).glow(0.1));
                list.glow(lib.fx_ring, Instance::new(m * Mat4::from_scale(Vec3::new(*radius, 1.0, *radius))).tint([1.0, 0.2, 0.05]).glow(0.6));
            }
            EffectKind::Meteor { from, .. } => {
                let p = from.lerp(e.pos, f * f);
                let rot = Mat4::from_rotation_y(time * 3.0) * Mat4::from_rotation_x(time * 2.2);
                list.add_noshadow(lib.meteor, Instance::new(Mat4::from_translation(p) * rot * Mat4::from_scale(Vec3::splat(1.1))));
                list.glow(lib.fx_sphere, Instance::new(Mat4::from_translation(p) * Mat4::from_scale(Vec3::splat(1.9))).tint([1.0, 0.35, 0.06]).glow(0.45).fresnel(-0.9, 0.0));
                list.lights.push(GpuLight::new(p, 14.0, [1.0, 0.45, 0.12], 6.0));
            }
            EffectKind::Burning { radius, .. } => {
                let fade = (1.0 - f).min(1.0) * (e.t * 4.0).min(1.0);
                list.glow(lib.fx_disc, Instance::new(Mat4::from_translation(e.pos + Vec3::Y * 0.04) * Mat4::from_scale(Vec3::new(*radius, 1.0, *radius))).tint([1.0, 0.3, 0.05]).glow(0.5 * fade));
                list.lights.push(GpuLight::new(e.pos + Vec3::Y * 0.8, radius * 2.2, [1.0, 0.4, 0.1], 4.0 * fade * flicker(time, 7, 1.5)));
            }
            EffectKind::Lightning { points } => {
                let fade = 1.0 - f;
                let seed = (time * 30.0) as u32;
                for (si, w) in points.windows(2).enumerate() {
                    let (a, b) = (w[0], w[1]);
                    let n = 10;
                    let mut prev = a;
                    for k in 1..=n {
                        let t = k as f32 / n as f32;
                        let jitter = if k == n { Vec3::ZERO } else { Vec3::new(hashf(seed + (si * 31 + k) as u32) - 0.5, hashf(seed + (si * 31 + k) as u32 + 7) - 0.5, hashf(seed + (si * 31 + k) as u32 + 13) - 0.5) * 0.9 };
                        let p = a.lerp(b, t) + jitter;
                        let mid = (prev + p) * 0.5;
                        let d = p - prev;
                        list.particles.push(Particle { pos: mid.into(), size: d.length() * 0.5, color: [1.6, 1.6, 3.0, fade], vel: (d * 28.0).into(), kind: 1.0 });
                        list.particles.push(Particle { pos: mid.into(), size: 0.35, color: [0.4, 0.4, 1.2, fade * 0.5], vel: [0.0; 3], kind: 0.0 });
                        prev = p;
                    }
                    list.lights.push(GpuLight::new(b, 7.0, [0.6, 0.6, 1.0], 6.0 * fade));
                }
            }
            EffectKind::Flash { color, radius, intensity } => {
                list.lights.push(GpuLight::new(e.pos, *radius, *color, intensity * (1.0 - f)));
            }
            EffectKind::LevelUp => {
                let fade = 1.0 - f;
                let m = Mat4::from_translation(game.player.pos) * Mat4::from_scale(Vec3::new(1.1, 6.0 * (f * 3.0).min(1.0), 1.1));
                list.glow(lib.fx_tube, Instance::new(m).tint([1.0, 0.8, 0.3]).glow(1.6 * fade).fresnel(0.7, 12.0));
                list.glow(lib.fx_ring, Instance::new(Mat4::from_translation(game.player.pos + Vec3::Y * 0.05) * Mat4::from_scale(Vec3::new(1.4 + f * 2.0, 1.0, 1.4 + f * 2.0))).tint([1.0, 0.8, 0.3]).glow(2.0 * fade));
                list.lights.push(GpuLight::new(game.player.pos + Vec3::Y * 2.0, 8.0, [1.0, 0.8, 0.4], 6.0 * fade));
            }
            EffectKind::Portal => {
                list.glow(lib.rune_circle, Instance::new(Mat4::from_translation(e.pos) * Mat4::from_rotation_y(time * 0.2)).tint([1.0, 0.6, 0.3]).glow(1.5));
                list.glow(lib.fx_tube, Instance::new(Mat4::from_translation(e.pos) * Mat4::from_scale(Vec3::new(1.6, 14.0, 1.6))).tint([1.0, 0.75, 0.4]).glow(1.2).fresnel(0.6, 8.0));
                list.lights.push(GpuLight::new(e.pos + Vec3::Y * 2.0, 14.0, [1.0, 0.75, 0.45], 6.0));
            }
        }
    }

    // Boss arena runes.
    if let Some(r) = game.level.boss_room {
        let (cx, cy) = r.centre();
        let p = world_of(cx, cy);
        if near(p) {
            let k = if game.boss_awake { 1.6 } else { 0.7 };
            list.glow(lib.rune_circle, Instance::new(Mat4::from_translation(p + Vec3::Y * 0.02) * Mat4::from_rotation_y(time * 0.05)).tint([1.0, 0.3, 0.1]).glow(k));
        }
    }

    // Loot on the ground.
    for it in &game.loot {
        if !near(it.pos) {
            continue;
        }
        let p = it.render_pos();
        let spin = if it.t < 0.6 { it.t * 14.0 } else { 0.0 };
        let (mesh, lay, beam) = match &it.loot {
            Loot::Gold(_) => (lib.gold, false, None),
            Loot::PotionHp => (lib.potion_red, false, None),
            Loot::PotionMana => (lib.potion_blue, false, None),
            Loot::Item(item) => {
                let mesh = match item.slot {
                    super::items::Slot::Weapon => match item.weapon {
                        Some(super::items::WeaponKind::Axe) => lib.item_axe,
                        Some(super::items::WeaponKind::Mace) => lib.item_mace,
                        _ => lib.item_sword,
                    },
                    super::items::Slot::Armor => lib.item_armor,
                    super::items::Slot::Helm => lib.item_helm,
                    super::items::Slot::Boots => lib.item_boots,
                    super::items::Slot::Ring => lib.item_ring,
                    super::items::Slot::Amulet => lib.item_amulet,
                };
                let lay = matches!(item.slot, super::items::Slot::Weapon);
                (mesh, lay, Some(item.rarity))
            }
        };
        let mut m = Mat4::from_translation(p + Vec3::Y * 0.03) * Mat4::from_rotation_y(it.yaw + spin);
        if lay {
            m *= Mat4::from_translation(Vec3::new(0.0, 0.04, -0.4)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
        }
        let hovered = game.hover.item == Some(it.id);
        list.add(mesh, Instance::new(m).glow(if hovered { 0.6 } else { 0.0 }));
        if let Some(r) = beam {
            if r >= Rarity::Magic {
                let col = r.beam();
                let h = match r {
                    Rarity::Magic => 2.2,
                    Rarity::Rare => 3.5,
                    _ => 6.0,
                };
                let w = if r == Rarity::Unique { 0.07 } else { 0.05 };
                let pulse = 0.8 + 0.2 * (time * 3.0 + it.id as f32).sin();
                list.glow(lib.fx_tube, Instance::new(Mat4::from_translation(it.pos) * Mat4::from_scale(Vec3::new(w, h, w))).tint(col).glow(0.9 * pulse).fresnel(-0.8, 6.0));
                list.glow(lib.fx_ring, Instance::new(Mat4::from_translation(it.pos + Vec3::Y * 0.03) * Mat4::from_scale(Vec3::splat(0.35))).tint(col).glow(0.5 * pulse));
                list.lights.push(GpuLight::new(it.pos + Vec3::Y * 0.8, 3.5, col, 1.2));
            }
        }
    }

    // Debris.
    for d in &game.debris {
        let mesh = if d.mesh >= u32::MAX - 3 {
            lib.barrel_staves[(u32::MAX - d.mesh) as usize % lib.barrel_staves.len()]
        } else if d.mesh == u32::MAX - 10 {
            lib.meteor
        } else {
            d.mesh
        };
        let fade = ((d.age - (d.life - 0.8)) / 0.8).clamp(0.0, 1.0);
        let m = Mat4::from_scale_rotation_translation(d.scale, d.rot, d.pos) * d.local;
        list.add(mesh, Instance::new(m).tint(d.tint).dissolve(fade * 0.95));
    }

    // Cursor on the floor.
    if let Some(g) = game.hover.ground {
        if game.hover.monster.is_none() && game.state == GameState::Playing {
            list.glow(lib.fx_ring, Instance::new(Mat4::from_translation(g + Vec3::Y * 0.04) * Mat4::from_scale(Vec3::splat(0.28))).tint([1.0, 0.9, 0.7]).glow(0.6));
        }
    }
    game.particles.emit(&mut list.particles, focus, 32.0);
}
