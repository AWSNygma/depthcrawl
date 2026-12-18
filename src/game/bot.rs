//! A scripted player used to verify that all four levels can be played through.

use glam::Vec3;

use super::level::{tile_of, world_of};
use super::{Game, GameState, Input, Loot, MState, Order, SKILLS, Skill};
use crate::models::Lib;

#[derive(Default, Debug, Clone)]
pub struct BotReport {
    pub level_times: Vec<f32>,
    pub deaths: u32,
    pub victory: bool,
    pub time: f32,
    pub player_level: u32,
    pub kills: u32,
    pub items: usize,
    pub gold: u32,
    pub log: Vec<String>,
    pub min_hp: [f32; 4],
    pub potions_used: u32,
}

impl Game {
    fn bot_decide(&mut self, lib: &Lib) {
        let p = self.player.pos;
        // Potions.
        let st = self.player.stats;
        if self.player.hp < st.max_life * 0.45 {
            self.drink(true);
        }
        if self.player.mana < st.max_mana * 0.25 {
            self.drink(false);
        }
        // Nearest visible enemy.
        let mut best: Option<(f32, usize)> = None;
        for (i, m) in self.monsters.iter().enumerate() {
            if !m.alive() || matches!(m.state, MState::Rise { .. }) {
                continue;
            }
            let d = (m.pos - p).length();
            if d < 13.0 && (m.aggro || d < 9.0) && self.level.line_of_sight(p, m.pos) && best.is_none_or(|b| d < b.0) {
                best = Some((d, i));
            }
        }
        if let Some((d, i)) = best {
            let (id, mp, unique) = (self.monsters[i].id, self.monsters[i].pos, self.monsters[i].def.unique);
            let crowd = self.monsters.iter().filter(|m| m.alive() && (m.pos - p).length() < 5.0).count();
            let mana = self.player.mana;
            let try_skill = |g: &mut Game, s: Skill, at: Vec3| {
                let si = SKILLS.iter().position(|x| *x == s).unwrap();
                if g.player.level >= s.unlock() && g.player.cooldowns[si] <= 0.0 && g.player.mana >= s.mana() {
                    g.try_cast(s, at, Some(id), false);
                    true
                } else {
                    false
                }
            };
            let cast = (unique && try_skill(self, Skill::Meteor, mp))
                || (crowd >= 3 && try_skill(self, Skill::FrostNova, mp))
                || (d > 4.0 && mana > 40.0 && try_skill(self, Skill::ChainLightning, mp))
                || (d > 5.0 && mana > 25.0 && try_skill(self, Skill::Fireball, mp));
            if !cast {
                self.player.order = Order::Attack(id);
            }
            return;
        }
        // Loot within reach.
        if self.player.inventory.len() < super::INVENTORY_SIZE {
            let near_on_foot = |g: &Game, to: Vec3| {
                g.level.path(p, to, 3000).is_some_and(|pts| {
                    let mut len = 0.0;
                    let mut c = p;
                    for q in pts {
                        len += (q - c).length();
                        c = q;
                    }
                    len < 14.0
                })
            };
            if let Some(l) = self.loot.iter().filter(|l| (l.pos - p).length() < 10.0 && l.t > 0.6 && near_on_foot(self, l.pos)).min_by(|a, b| (a.pos - p).length().total_cmp(&(b.pos - p).length())) {
                self.player.order = match l.loot {
                    Loot::Item(_) => Order::Pickup(l.id),
                    _ => Order::Move(l.pos),
                };
                return;
            }
        } else {
            // Salvage the worst thing in the bag.
            self.salvage(0);
        }
        // Equip upgrades.
        for i in (0..self.player.inventory.len()).rev() {
            let it = &self.player.inventory[i];
            if self.player.equip[it.slot.index()].as_ref().is_none_or(|e| it.score() > e.score() * 1.05) {
                self.equip_from_inventory(i);
                break;
            }
        }
        // Head for the exit (or the boss).
        let goal = if let Some((sx, sy)) = self.level.stairs {
            world_of(sx, sy)
        } else if let Some(r) = self.level.boss_room {
            let (cx, cy) = r.centre();
            world_of(cx, cy)
        } else {
            p
        };
        if let Some((sx, sy)) = self.level.stairs
            && (world_of(sx, sy) - p).length() < 6.0 {
                self.player.order = Order::Stairs;
                return;
            }
        self.player.order = Order::Move(goal);
        let _ = (lib, tile_of(p));
    }

    /// Plays the whole game with a scripted hero. Returns what happened.
    pub fn autoplay(&mut self, lib: &Lib, max_minutes: f32) -> BotReport {
        let mut rep = BotReport::default();
        self.begin();
        let dt = 1.0 / 60.0;
        let mut level_start = 0.0;
        let mut depth = self.depth;
        let mut stuck_t = 0.0;
        let mut last_pos = self.player.pos;
        let input = Input { lmb: true, toward_viewer: Vec3::new(0.0, 0.85, 0.5), ..Default::default() };
        let mut t = 0.0;
        rep.min_hp = [1.0; 4];
        let mut potions = self.player.potions_hp;
        while t < max_minutes * 60.0 {
            t += dt;
            match self.state {
                GameState::Playing => {
                    if ((t * 60.0) as u32).is_multiple_of(6) {
                        self.bot_decide(lib);
                    }
                }
                GameState::Dead { t: dt_dead } => {
                    if dt_dead < 1.0 / 59.0 {
                        rep.deaths += 1;
                        rep.log.push(format!("{:.0}s: died on level {} at hero level {}", t, self.depth + 1, self.player.level));
                    }
                    if dt_dead > 3.0 {
                        self.respawn();
                    }
                }
                GameState::Victory { .. } => {
                    rep.victory = true;
                    break;
                }
                _ => {}
            }
            self.update(dt, &input, lib);
            let f = self.player.hp / self.player.stats.max_life;
            let d = self.depth.min(3);
            rep.min_hp[d] = rep.min_hp[d].min(f);
            if self.player.potions_hp < potions {
                rep.potions_used += 1;
            }
            potions = self.player.potions_hp;
            self.events.clear();
            if self.depth != depth {
                rep.level_times.push(t - level_start);
                rep.log.push(format!("{:.0}s: reached level {} (hero level {}, {} kills)", t, self.depth + 1, self.player.level, self.player.kills));
                level_start = t;
                depth = self.depth;
            }
            // Unstick: if the hero hasn't moved for a while, wander.
            if (self.player.pos - last_pos).length() < 0.01 && self.player.swing.is_none() && self.player.cast.is_none() {
                stuck_t += dt;
                if stuck_t > 1.0
                    && let Some(i) = self.level.props.iter().position(|o| o.alive && o.kind.breakable() && (o.pos - self.player.pos).length() < 1.8) {
                        self.break_prop(i);
                    }
                if stuck_t > 3.0 {
                    let a = self.rng.range(0.0, std::f32::consts::TAU);
                    self.player.order = Order::Move(self.player.pos + Vec3::new(a.cos(), 0.0, a.sin()) * 6.0);
                    stuck_t = 0.0;
                }
            } else {
                stuck_t = 0.0;
            }
            last_pos = self.player.pos;
        }
        if rep.victory {
            rep.level_times.push(t - level_start);
        }
        if !rep.victory {
            let p = self.player.pos;
            rep.log.push(format!("END: depth {} pos {:?} tile {:?} order {:?} path {} state {:?}", self.depth, p, self.level.tile_at(p), self.player.order, self.player.path.len(), self.state));
            if let Order::Attack(id) = self.player.order
                && let Some(i) = self.monster_index(id) {
                    let m = &self.monsters[i];
                    rep.log.push(format!("  target {} at {:?} tile {:?} reachable {}", m.name, m.pos, self.level.tile_at(m.pos), self.level.reachable(m.pos)));
                }
            for o in &self.level.props {
                if (o.pos - p).length() < 4.0 {
                    rep.log.push(format!("  prop {:?} at {:?} r {:.2} alive {}", o.kind, o.pos, o.kind.solid_radius() * o.scale, o.alive));
                }
            }
            rep.log.push(format!("  path {:?}", self.player.path));
            let (tx, ty) = tile_of(p);
            for dy in -2..=2 {
                rep.log.push((-2..=2).map(|dx| format!("{:?}", self.level.tile(tx + dx, ty + dy)).chars().take(5).collect::<String>()).collect::<Vec<_>>().join(" "));
            }
            let alive = self.monsters.iter().filter(|m| m.alive()).count();
            rep.log.push(format!("  {} alive monsters; boss awake {}", alive, self.boss_awake));
        }
        rep.time = t;
        rep.player_level = self.player.level;
        rep.kills = self.player.kills;
        rep.items = self.player.inventory.len() + self.player.equip.iter().flatten().count();
        rep.gold = self.player.gold;
        rep
    }
}
