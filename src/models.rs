//! Every 3D model in the game, built procedurally at startup: dungeon tiles for
//! four themes, props, loot, spell effects and seventeen rigged characters.

use glam::{Mat4, Quat, Vec2, Vec3};

use crate::anim::{Body, bj, fj, hj, qj, sj};
use crate::render::MeshId;
use crate::render::mesh::{MeshBuilder, MeshData, hashf};

/// sRGB hex colour to linear rgb.
pub fn c(hex: u32) -> [f32; 3] {
    let f = |v: u32| ((v & 0xff) as f32 / 255.0).powf(2.2);
    [f(hex >> 16), f(hex >> 8), f(hex)]
}

fn scale3(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn v3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn tr(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::from_translation(v3(x, y, z))
}

pub struct Part {
    pub joint: u8,
    pub mesh: MeshId,
    pub local: Mat4,
}

pub struct Skin {
    pub body: Body,
    pub parts: Vec<Part>,
    /// Unscaled height and radius (for picking, health bars, collisions).
    pub height: f32,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkinId {
    Hero,
    Skeleton,
    SkeletonArcher,
    SkeletonKing,
    Zombie,
    Spider,
    Broodmother,
    Ghoul,
    Slime,
    Bat,
    Imp,
    Demon,
    Hellhound,
    Forgemaster,
    Wraith,
    VoidKnight,
    Gazer,
    Boss,
}

pub const SKIN_COUNT: usize = 18;

pub struct ThemeMeshes {
    pub floors: Vec<MeshId>,
    pub walls: Vec<MeshId>,
    pub cliff: MeshId,
    pub pillar: MeshId,
    pub stairs_down: MeshId,
    pub arch: MeshId,
}

pub struct Lib {
    pub meshes: Vec<MeshData>,
    pub themes: Vec<ThemeMeshes>,
    pub quad: MeshId,
    pub void_plane: MeshId,
    // Props.
    pub torch: MeshId,
    pub brazier: MeshId,
    pub barrel: MeshId,
    pub barrel_staves: Vec<MeshId>,
    pub crate_: MeshId,
    pub chest_base: MeshId,
    pub chest_lid: MeshId,
    pub urn: MeshId,
    pub bones: MeshId,
    pub candles: MeshId,
    pub sarcophagus: MeshId,
    pub banner: MeshId,
    pub mushrooms: MeshId,
    pub crystal: MeshId,
    pub anvil: MeshId,
    pub cage: MeshId,
    pub shrine: MeshId,
    pub statue: MeshId,
    pub rubble: MeshId,
    pub stalagmite: MeshId,
    pub spire: MeshId,
    pub chain_post: MeshId,
    pub floating_rock: MeshId,
    pub rune_circle: MeshId,
    // Loot.
    pub item_sword: MeshId,
    pub item_axe: MeshId,
    pub item_mace: MeshId,
    pub item_armor: MeshId,
    pub item_helm: MeshId,
    pub item_ring: MeshId,
    pub item_amulet: MeshId,
    pub item_boots: MeshId,
    pub potion_red: MeshId,
    pub potion_blue: MeshId,
    pub gold: MeshId,
    // Effects.
    pub fx_sphere: MeshId,
    pub fx_ring: MeshId,
    pub fx_tube: MeshId,
    pub fx_disc: MeshId,
    pub fx_cone: MeshId,
    pub meteor: MeshId,
    pub arrow: MeshId,
    pub shard: MeshId,
    pub cursor_ring: MeshId,
    pub skins: Vec<Skin>,
}

impl Lib {
    pub fn skin(&self, id: SkinId) -> &Skin {
        &self.skins[id as usize]
    }

    fn add(&mut self, f: impl FnOnce(&mut MeshBuilder)) -> MeshId {
        let mut b = MeshBuilder::new();
        f(&mut b);
        self.meshes.push(b.finish());
        (self.meshes.len() - 1) as MeshId
    }

    pub fn build() -> Lib {
        let mut lib = Lib {
            meshes: Vec::new(),
            themes: Vec::new(),
            quad: 0,
            void_plane: 0,
            torch: 0,
            brazier: 0,
            barrel: 0,
            barrel_staves: Vec::new(),
            crate_: 0,
            chest_base: 0,
            chest_lid: 0,
            urn: 0,
            bones: 0,
            candles: 0,
            sarcophagus: 0,
            banner: 0,
            mushrooms: 0,
            crystal: 0,
            anvil: 0,
            cage: 0,
            shrine: 0,
            statue: 0,
            rubble: 0,
            stalagmite: 0,
            spire: 0,
            chain_post: 0,
            floating_rock: 0,
            rune_circle: 0,
            item_sword: 0,
            item_axe: 0,
            item_mace: 0,
            item_armor: 0,
            item_helm: 0,
            item_ring: 0,
            item_amulet: 0,
            item_boots: 0,
            potion_red: 0,
            potion_blue: 0,
            gold: 0,
            fx_sphere: 0,
            fx_ring: 0,
            fx_tube: 0,
            fx_disc: 0,
            fx_cone: 0,
            meteor: 0,
            arrow: 0,
            shard: 0,
            cursor_ring: 0,
            skins: Vec::new(),
        };
        lib.build_env();
        lib.build_props();
        lib.build_items();
        lib.build_fx();
        lib.build_characters();
        lib
    }

    // ------------------------------------------------------------------ dungeon

    fn build_env(&mut self) {
        self.quad = self.add(|b| {
            b.color([1.0, 1.0, 1.0]);
            b.quad(v3(-1.0, 0.0, 1.0), v3(1.0, 0.0, 1.0), v3(1.0, 0.0, -1.0), v3(-1.0, 0.0, -1.0));
        });
        self.void_plane = self.add(|b| {
            b.color([0.0, 0.0, 0.0]);
            let s = 220.0;
            b.quad(v3(-s, 0.0, s), v3(s, 0.0, s), v3(s, 0.0, -s), v3(-s, 0.0, -s));
        });

        // 0 Crypt.
        let crypt = {
            let floors = (0..3u32)
                .map(|seed| {
                    self.add(|b| {
                        b.color(c(0x1c1a19));
                        b.cuboid(v3(0.0, -0.3, 0.0), v3(1.0, 0.2, 1.0));
                        for i in 0..2 {
                            for j in 0..2 {
                                let k = seed * 17 + i * 2 + j;
                                let shade = 0.75 + hashf(k) * 0.5;
                                let tintw = hashf(k + 99) * 0.15;
                                let base = c(0x5d5852);
                                b.color([base[0] * shade * (1.0 + tintw), base[1] * shade, base[2] * shade * (1.0 - tintw * 0.5)]);
                                let h = -0.012 - hashf(k + 7) * 0.03;
                                let x = -0.5 + i as f32;
                                let z = -0.5 + j as f32;
                                b.bevel_box(v3(x, h - 0.06, z), v3(0.475, 0.06, 0.475), 0.035);
                                if hashf(k + 31) > 0.7 {
                                    // A crack.
                                    b.color(c(0x221f1d));
                                    b.cuboid(v3(x + (hashf(k + 3) - 0.5) * 0.4, h + 0.001, z), v3(0.012, 0.002, 0.3));
                                }
                            }
                        }
                        let n = b.vertex_count();
                        b.mottle(n.saturating_sub(400), 0.12, seed);
                    })
                })
                .collect();
            let walls = (0..3u32)
                .map(|seed| {
                    self.add(|b| {
                        b.color(c(0x24211f));
                        b.cuboid(v3(0.0, 1.5, 0.0), v3(0.96, 1.5, 0.96));
                        let rows = 7;
                        let bh = 2.8 / rows as f32;
                        for side in 0..4 {
                            let rot = Mat4::from_rotation_y(side as f32 * std::f32::consts::FRAC_PI_2);
                            b.push(rot);
                            for r in 0..rows {
                                let off = if r % 2 == 0 { 0.0 } else { 0.33 };
                                let mut x: f32 = -1.0 + off - 0.33;
                                while x < 1.0 {
                                    let x0 = x.max(-1.0);
                                    let x1 = (x + 0.66).min(1.0);
                                    if x1 - x0 > 0.08 {
                                        let k = seed * 1000 + side * 100 + r * 10 + ((x + 2.0) * 3.0) as u32;
                                        let shade = 0.7 + hashf(k) * 0.5;
                                        let moss = if hashf(k + 5) > 0.88 { 0.25 } else { 0.0 };
                                        let base = c(0x6a625a);
                                        b.color([base[0] * shade * (1.0 - moss), base[1] * shade * (1.0 + moss * 0.6), base[2] * shade * (1.0 - moss)]);
                                        let inset = hashf(k + 9) * 0.03;
                                        b.cuboid(v3((x0 + x1) / 2.0, r as f32 * bh + bh / 2.0, 0.985 - inset), v3((x1 - x0) / 2.0 - 0.018, bh / 2.0 - 0.018, 0.03));
                                    }
                                    x += 0.66;
                                }
                            }
                            b.pop();
                        }
                        b.color(c(0x4a453f));
                        b.bevel_box(v3(0.0, 2.9, 0.0), v3(1.03, 0.1, 1.03), 0.04);
                    })
                })
                .collect();
            let cliff = self.add(|b| {
                b.color(c(0x2d2926));
                b.lathe(&[(1.25, -6.5), (1.35, -2.0), (1.38, -0.4), (1.36, -0.001)], 6, false);
                let n = b.vertex_count();
                b.mottle(n.saturating_sub(200), 0.25, 3);
            });
            let pillar = self.add(|b| {
                b.color(c(0x5e5850));
                b.bevel_box(v3(0.0, 0.15, 0.0), v3(0.42, 0.15, 0.42), 0.05);
                b.color(c(0x6b645b));
                b.with(tr(0.0, 0.3, 0.0), |b| b.lathe(&[(0.3, 0.0), (0.27, 0.2), (0.25, 1.2), (0.26, 2.2), (0.3, 2.35)], 12, true));
                b.color(c(0x5e5850));
                b.bevel_box(v3(0.0, 2.8, 0.0), v3(0.45, 0.12, 0.45), 0.05);
                b.bevel_box(v3(0.0, 2.95, 0.0), v3(0.55, 0.06, 0.55), 0.03);
            });
            let stairs_down = self.add(|b| stairs(b, c(0x5d5852), c(0x2a2624), [1.0, 0.35, 0.12]));
            let arch = self.add(|b| arch(b, c(0x6a625a), c(0xd06a20)));
            ThemeMeshes { floors, walls, cliff, pillar, stairs_down, arch }
        };
        self.themes.push(crypt);

        // 1 Caverns.
        let caverns = {
            let floors = (0..3u32)
                .map(|seed| {
                    self.add(|b| {
                        b.color(c(0x2a241e));
                        b.cuboid(v3(0.0, -0.31, 0.0), v3(1.0, 0.2, 1.0));
                        let n = 4;
                        let h = |i: i32, j: i32| -> f32 {
                            let ii = (i.rem_euclid(n)) as u32;
                            let jj = (j.rem_euclid(n)) as u32;
                            if i == 0 || j == 0 || i == n || j == n {
                                -0.03
                            } else {
                                -0.03 + (hashf(seed * 50 + ii * 7 + jj * 13) - 0.5) * 0.07
                            }
                        };
                        for i in 0..n {
                            for j in 0..n {
                                let s = 2.0 / n as f32;
                                let x0 = -1.0 + i as f32 * s;
                                let z0 = -1.0 + j as f32 * s;
                                let k = seed * 31 + (i * n + j) as u32;
                                let shade = 0.8 + hashf(k) * 0.4;
                                let base = c(0x5a4a3a);
                                b.color(scale3(base, shade));
                                let p = |a: i32, bb: i32| v3(x0 + (a - i) as f32 * s, h(a, bb), z0 + (bb - j) as f32 * s);
                                b.tri(p(i, j + 1), p(i + 1, j + 1), p(i + 1, j));
                                b.tri(p(i, j + 1), p(i + 1, j), p(i, j));
                            }
                        }
                        if seed == 1 {
                            b.color(c(0x4a3f36));
                            b.rock(v3(0.45, -0.02, -0.3), v3(0.18, 0.08, 0.14), 0.35, seed + 5, 6);
                            b.rock(v3(-0.5, -0.02, 0.4), v3(0.12, 0.06, 0.1), 0.35, seed + 9, 6);
                        }
                    })
                })
                .collect();
            let walls = (0..3u32)
                .map(|seed| {
                    self.add(|b| {
                        let base = c(0x4d4034);
                        b.color(scale3(base, 0.6));
                        b.cuboid(v3(0.0, 1.4, 0.0), v3(0.9, 1.4, 0.9));
                        for k in 0..5u32 {
                            let a = hashf(seed * 77 + k) * std::f32::consts::TAU;
                            let r = 0.35 + hashf(seed * 77 + k + 40) * 0.4;
                            let y = 0.6 + k as f32 * 0.55;
                            b.color(scale3(base, 0.75 + hashf(seed + k * 3) * 0.5));
                            b.rock(v3(a.cos() * r * 0.6, y, a.sin() * r * 0.6), v3(1.0, 0.75, 1.0) * (0.85 + hashf(k + seed * 9) * 0.3), 0.28, seed * 13 + k, 9);
                        }
                        b.color(c(0x3c3229));
                        b.rock(v3(0.0, 3.1, 0.0), v3(0.95, 0.35, 0.95), 0.3, seed + 200, 8);
                    })
                })
                .collect();
            let cliff = self.add(|b| {
                b.color(c(0x3a3028));
                b.rock(v3(0.0, -2.5, 0.0), v3(1.3, 2.6, 1.3), 0.18, 11, 8);
                b.rock(v3(0.2, -5.5, -0.1), v3(0.9, 1.8, 0.9), 0.25, 12, 7);
            });
            let pillar = self.add(|b| {
                b.color(c(0x584838));
                b.rock(v3(0.0, 0.5, 0.0), v3(0.6, 0.6, 0.6), 0.3, 2, 8);
                b.color(c(0x625040));
                b.with(tr(0.0, 0.6, 0.0), |b| b.lathe(&[(0.45, 0.0), (0.28, 0.8), (0.12, 1.7), (0.02, 2.3)], 7, false));
                b.with(tr(0.0, 3.0, 0.0) * Mat4::from_rotation_x(std::f32::consts::PI), |b| b.lathe(&[(0.4, 0.0), (0.22, 0.4), (0.05, 0.75)], 7, false));
            });
            let stairs_down = self.add(|b| stairs(b, c(0x5a4a3a), c(0x2a241e), [0.25, 0.9, 0.6]));
            let arch = self.add(|b| arch(b, c(0x584838), c(0x40c090)));
            ThemeMeshes { floors, walls, cliff, pillar, stairs_down, arch }
        };
        self.themes.push(caverns);

        // 2 Hellforge.
        let hell = {
            let floors = (0..3u32)
                .map(|seed| {
                    self.add(|b| {
                        b.color(c(0x140c0a));
                        b.cuboid(v3(0.0, -0.3, 0.0), v3(1.0, 0.2, 1.0));
                        for i in 0..3 {
                            for j in 0..3 {
                                let k = seed * 21 + i * 3 + j;
                                let s = 2.0 / 3.0;
                                let x = -1.0 + s * (i as f32 + 0.5);
                                let z = -1.0 + s * (j as f32 + 0.5);
                                let shade = 0.7 + hashf(k) * 0.5;
                                b.color(scale3(c(0x3a2a26), shade));
                                let h = -0.01 - hashf(k + 4) * 0.035;
                                b.bevel_box(v3(x, h - 0.05, z), v3(s / 2.0 - 0.025, 0.05, s / 2.0 - 0.025), 0.04);
                            }
                        }
                        // Glowing seams between the basalt plates.
                        b.glow([1.0, 0.25, 0.04], 1.3);
                        // A few short glowing seams between plates.
                        for i in 1..3u32 {
                            let x = -1.0 + 2.0 / 3.0 * i as f32;
                            let z = -1.0 + 2.0 / 3.0 * (hashf(seed * 7 + i) * 3.0).floor() + 1.0 / 3.0;
                            if hashf(seed * 3 + i) > 0.45 {
                                b.cuboid(v3(x, -0.07, z), v3(0.014, 0.02, 0.3));
                            }
                            if hashf(seed * 5 + i + 40) > 0.6 {
                                b.cuboid(v3(z, -0.07, x), v3(0.3, 0.02, 0.014));
                            }
                        }
                    })
                })
                .collect();
            let walls = (0..3u32)
                .map(|seed| {
                    self.add(|b| {
                        b.color(c(0x1a1413));
                        b.cuboid(v3(0.0, 1.5, 0.0), v3(0.95, 1.5, 0.95));
                        let mut y = 0.0;
                        let mut k = seed * 10;
                        while y < 2.9 {
                            let h = 0.5 + hashf(k) * 0.5;
                            let h = h.min(3.0 - y);
                            let inset = hashf(k + 1) * 0.05;
                            b.color(scale3(c(0x2e2422), 0.75 + hashf(k + 2) * 0.4));
                            b.bevel_box(v3((hashf(k + 3) - 0.5) * 0.05, y + h / 2.0, 0.0), v3(1.0 - inset, h / 2.0 - 0.02, 1.0 - inset), 0.06);
                            y += h;
                            k += 7;
                        }
                        // Iron studs.
                        b.color(c(0x50433a));
                        for side in 0..4 {
                            b.with(Mat4::from_rotation_y(side as f32 * std::f32::consts::FRAC_PI_2), |b| {
                                for i in 0..3 {
                                    b.cuboid(v3(-0.6 + i as f32 * 0.6, 2.75, 1.0), v3(0.05, 0.05, 0.03));
                                }
                            });
                        }
                    })
                })
                .collect();
            let cliff = self.add(|b| {
                b.color(c(0x1e1614));
                b.lathe(&[(1.2, -5.0), (1.36, -1.5), (1.38, -0.001)], 6, false);
                b.glow([1.0, 0.3, 0.05], 1.5);
                b.cylinder(v3(0.0, -1.6, 0.0), 1.385, 1.385, 0.05, 6);
            });
            let pillar = self.add(|b| {
                b.color(c(0x2a201e));
                b.bevel_box(v3(0.0, 0.2, 0.0), v3(0.5, 0.2, 0.5), 0.06);
                b.with(tr(0.0, 0.4, 0.0), |b| b.lathe(&[(0.34, 0.0), (0.3, 2.2), (0.42, 2.6)], 6, false));
                b.glow([1.0, 0.35, 0.06], 2.5);
                for i in 0..6 {
                    let a = i as f32 / 6.0 * std::f32::consts::TAU + 0.5;
                    b.cuboid(v3(a.cos() * 0.31, 1.5, -a.sin() * 0.31), v3(0.02, 0.9, 0.02));
                }
            });
            let stairs_down = self.add(|b| stairs(b, c(0x3a2a26), c(0x140c0a), [1.0, 0.25, 0.04]));
            let arch = self.add(|b| arch(b, c(0x2e2422), c(0xff4010)));
            ThemeMeshes { floors, walls, cliff, pillar, stairs_down, arch }
        };
        self.themes.push(hell);

        // 3 Abyss.
        let abyss = {
            let floors = (0..3u32)
                .map(|seed| {
                    self.add(|b| {
                        b.color(c(0x15121c));
                        b.cuboid(v3(0.0, -0.3, 0.0), v3(1.0, 0.2, 1.0));
                        let shade = 0.85 + hashf(seed) * 0.3;
                        b.color(scale3(c(0x2f2a3c), shade));
                        b.bevel_box(v3(0.0, -0.06, 0.0), v3(0.97, 0.05, 0.97), 0.05);
                        b.glow([0.35, 0.6, 1.0], 0.9);
                        match seed {
                            0 => {
                                b.ring(v3(0.0, -0.005, 0.0), 0.42, 0.46, 24);
                                b.ring(v3(0.0, -0.005, 0.0), 0.2, 0.22, 16);
                            }
                            1 => {
                                b.cuboid(v3(0.0, -0.007, 0.0), v3(0.7, 0.004, 0.02));
                                b.cuboid(v3(0.0, -0.007, 0.0), v3(0.02, 0.004, 0.7));
                            }
                            _ => {
                                for i in 0..3 {
                                    let a = i as f32 * 2.1;
                                    b.cuboid(v3(a.cos() * 0.45, -0.007, a.sin() * 0.45), v3(0.12, 0.004, 0.02));
                                }
                            }
                        }
                    })
                })
                .collect();
            let walls = (0..3u32)
                .map(|seed| {
                    self.add(|b| {
                        b.color(c(0x1f1b29));
                        let h = 1.6 + hashf(seed) * 1.4;
                        b.bevel_box(v3(0.0, h / 2.0, 0.0), v3(0.85, h / 2.0, 0.85), 0.12);
                        b.color(c(0x2c2639));
                        b.bevel_box(v3(0.0, 0.15, 0.0), v3(0.98, 0.15, 0.98), 0.05);
                        b.glow([0.5, 0.3, 1.0], 3.0);
                        for k in 0..3u32 {
                            let a = hashf(seed * 9 + k) * std::f32::consts::TAU;
                            b.spike(v3(a.cos() * 0.6, h * 0.6, a.sin() * 0.6), v3(a.cos(), 1.2, a.sin()), 0.6 + hashf(k + seed) * 0.5, 0.09, 5);
                        }
                    })
                })
                .collect();
            let cliff = self.add(|b| {
                b.color(c(0x1a1622));
                b.lathe(&[(1.3, -0.001), (1.1, -1.2), (0.7, -3.0), (0.25, -5.5), (0.0, -7.0)], 7, false);
                let n = b.vertex_count();
                b.mottle(n.saturating_sub(300), 0.3, 77);
                b.glow([0.4, 0.3, 1.0], 2.0);
                b.spike(v3(0.5, -1.5, 0.3), v3(0.3, -1.0, 0.2), 1.0, 0.08, 5);
            });
            let pillar = self.add(|b| {
                b.color(c(0x2a2436));
                b.bevel_box(v3(0.0, 0.2, 0.0), v3(0.45, 0.2, 0.45), 0.05);
                b.with(tr(0.0, 0.4, 0.0), |b| b.lathe(&[(0.3, 0.0), (0.28, 1.4), (0.2, 1.9)], 8, false));
                b.glow([0.4, 0.7, 1.0], 3.0);
                b.spike(v3(0.0, 2.3, 0.0), Vec3::Y, 0.8, 0.14, 6);
                b.spike(v3(0.0, 2.3, 0.0), -Vec3::Y, 0.25, 0.14, 6);
            });
            let stairs_down = self.add(|b| stairs(b, c(0x2f2a3c), c(0x15121c), [0.4, 0.5, 1.0]));
            let arch = self.add(|b| arch(b, c(0x2c2639), c(0x6080ff)));
            ThemeMeshes { floors, walls, cliff, pillar, stairs_down, arch }
        };
        self.themes.push(abyss);
    }

    // ------------------------------------------------------------------ props

    fn build_props(&mut self) {
        let iron = c(0x3a3634);
        let wood = c(0x5a3a22);
        let dark_wood = c(0x3a2414);
        self.torch = self.add(|b| {
            // Mounted against a wall face that lies along -Z of the prop.
            b.color(iron);
            b.cuboid(v3(0.0, 1.7, -0.02), v3(0.08, 0.12, 0.02));
            b.limb(v3(0.0, 1.62, 0.0), v3(0.0, 1.74, 0.22), 0.02, 0.02, 5);
            b.color(wood);
            b.limb(v3(0.0, 1.6, 0.22), v3(0.0, 1.95, 0.27), 0.03, 0.04, 6);
            b.color(iron);
            b.with(tr(0.0, 1.88, 0.265), |b| b.lathe(&[(0.04, 0.0), (0.07, 0.1)], 8, false));
            b.glow([1.0, 0.5, 0.15], 4.0);
            b.sphere(v3(0.0, 1.98, 0.27), 0.055, 8);
        });
        self.brazier = self.add(|b| {
            b.color(iron);
            for i in 0..3 {
                let a = i as f32 / 3.0 * std::f32::consts::TAU;
                b.limb(v3(a.cos() * 0.32, 0.0, a.sin() * 0.32), v3(a.cos() * 0.16, 0.75, a.sin() * 0.16), 0.03, 0.025, 5);
            }
            b.with(tr(0.0, 0.72, 0.0), |b| b.lathe(&[(0.08, 0.0), (0.3, 0.12), (0.4, 0.3), (0.42, 0.34)], 10, false));
            b.glow([1.0, 0.35, 0.08], 3.5);
            for i in 0..5u32 {
                let a = i as f32 * 1.3;
                b.rock(v3(a.cos() * 0.15, 1.02, a.sin() * 0.15), Vec3::splat(0.11), 0.3, i, 5);
            }
        });
        self.barrel = self.add(|b| {
            b.color(wood);
            b.lathe(&[(0.3, 0.0), (0.36, 0.25), (0.38, 0.45), (0.36, 0.65), (0.3, 0.9)], 12, true);
            b.color(iron);
            for y in [0.12, 0.45, 0.78] {
                b.torus(v3(0.0, y, 0.0), 0.35 + if y == 0.45 { 0.03 } else { 0.0 }, 0.018, 16, 4);
            }
            b.color(dark_wood);
            b.disc(v3(0.0, 0.901, 0.0), 0.29, 12);
        });
        for i in 0..4 {
            let m = self.add(|b| {
                b.color(if i % 2 == 0 { wood } else { dark_wood });
                b.cuboid(v3(0.0, 0.0, 0.0), v3(0.09, 0.4 - i as f32 * 0.05, 0.025));
            });
            self.barrel_staves.push(m);
        }
        self.crate_ = self.add(|b| {
            b.color(c(0x6a4a2a));
            b.cuboid(v3(0.0, 0.35, 0.0), v3(0.35, 0.35, 0.35));
            b.color(dark_wood);
            for s in 0..4 {
                b.with(Mat4::from_rotation_y(s as f32 * std::f32::consts::FRAC_PI_2), |b| {
                    b.cuboid(v3(0.0, 0.35, 0.36), v3(0.36, 0.04, 0.02));
                    b.cuboid(v3(-0.32, 0.35, 0.36), v3(0.04, 0.36, 0.02));
                    b.cuboid(v3(0.32, 0.35, 0.36), v3(0.04, 0.36, 0.02));
                });
            }
        });
        self.chest_base = self.add(|b| {
            b.color(c(0x5a3418));
            b.bevel_box(v3(0.0, 0.25, 0.0), v3(0.48, 0.25, 0.32), 0.03);
            b.color(c(0xb08a3a));
            for x in [-0.36, 0.0, 0.36] {
                b.cuboid(v3(x, 0.25, 0.0), v3(0.035, 0.26, 0.33));
            }
            b.cuboid(v3(0.0, 0.42, 0.33), v3(0.06, 0.07, 0.02));
        });
        self.chest_lid = self.add(|b| {
            // Hinged at the back top edge (origin), extends toward +Z.
            b.color(c(0x5a3418));
            b.with(tr(0.0, 0.0, 0.32) * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2), |b| {
                b.lathe(&[(0.32, -0.48), (0.32, 0.48)], 8, false);
            });
            b.color(c(0xb08a3a));
            for x in [-0.36, 0.0, 0.36] {
                b.with(tr(x, 0.0, 0.32) * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2), |b| {
                    b.lathe(&[(0.335, -0.035), (0.335, 0.035)], 8, false);
                });
            }
        });
        self.urn = self.add(|b| {
            b.color(c(0x7a5a3c));
            b.lathe(&[(0.12, 0.0), (0.22, 0.12), (0.27, 0.35), (0.18, 0.62), (0.12, 0.7), (0.16, 0.78)], 12, true);
            b.color(c(0x3a2a1c));
            b.torus(v3(0.0, 0.4, 0.0), 0.26, 0.015, 16, 4);
        });
        let bone = c(0xd8cfb8);
        self.bones = self.add(|b| {
            b.color(bone);
            for i in 0..7u32 {
                let a = hashf(i) * std::f32::consts::TAU;
                let r = hashf(i + 10) * 0.35;
                let p = v3(a.cos() * r, 0.03, a.sin() * r);
                let d = v3((hashf(i + 20) - 0.5) * 0.6, 0.0, (hashf(i + 30) - 0.5) * 0.6);
                b.limb(p - d * 0.5, p + d * 0.5, 0.025, 0.022, 5);
                b.sphere(p - d * 0.5, 0.035, 5);
                b.sphere(p + d * 0.5, 0.035, 5);
            }
            b.ellipsoid(v3(0.1, 0.1, 0.05), v3(0.1, 0.09, 0.12), 8, 6);
            b.color(c(0x1a1410));
            b.sphere(v3(0.06, 0.12, 0.15), 0.025, 5);
            b.sphere(v3(0.14, 0.12, 0.15), 0.025, 5);
        });
        self.candles = self.add(|b| {
            for i in 0..6u32 {
                let a = hashf(i * 3) * std::f32::consts::TAU;
                let r = 0.08 + hashf(i * 3 + 1) * 0.22;
                let h = 0.12 + hashf(i * 3 + 2) * 0.3;
                b.color(c(0xe8dcc0));
                b.smooth_cylinder(v3(a.cos() * r, 0.0, a.sin() * r), 0.035, 0.03, h, 8);
                b.glow([1.0, 0.6, 0.2], 6.0);
                b.ellipsoid(v3(a.cos() * r, h + 0.035, a.sin() * r), v3(0.014, 0.035, 0.014), 6, 4);
            }
            b.color(c(0xe0d4b0));
            b.disc(v3(0.0, 0.004, 0.0), 0.4, 14);
        });
        self.sarcophagus = self.add(|b| {
            b.color(c(0x5e5850));
            b.bevel_box(v3(0.0, 0.35, 0.0), v3(0.5, 0.35, 1.1), 0.05);
            b.color(c(0x6e675e));
            b.bevel_box(v3(0.0, 0.76, 0.0), v3(0.54, 0.07, 1.14), 0.04);
            // Carved effigy on the lid.
            b.color(c(0x77706a));
            b.ellipsoid(v3(0.0, 0.88, 0.75), v3(0.14, 0.1, 0.14), 8, 6);
            b.ellipsoid(v3(0.0, 0.88, 0.2), v3(0.26, 0.09, 0.4), 8, 6);
            b.ellipsoid(v3(0.0, 0.86, -0.55), v3(0.2, 0.07, 0.42), 8, 6);
            b.limb(v3(0.0, 0.92, 0.45), v3(0.0, 0.92, -0.25), 0.02, 0.02, 4);
        });
        self.banner = self.add(|b| {
            // Hangs against a wall face along -Z.
            b.color(iron);
            b.limb(v3(-0.45, 2.55, 0.06), v3(0.45, 2.55, 0.06), 0.02, 0.02, 5);
            b.color(c(0x6a1418));
            for i in 0..6 {
                let y0 = 2.5 - i as f32 * 0.28;
                let y1 = y0 - 0.28;
                let sway0 = (i as f32 * 0.7).sin() * 0.02;
                let sway1 = ((i + 1) as f32 * 0.7).sin() * 0.02;
                b.quad(v3(-0.4, y1, 0.07 + sway1), v3(0.4, y1, 0.07 + sway1), v3(0.4, y0, 0.07 + sway0), v3(-0.4, y0, 0.07 + sway0));
            }
            b.tri(v3(-0.4, 0.82, 0.08), v3(0.0, 0.55, 0.08), v3(0.0, 0.82, 0.08));
            b.tri(v3(0.0, 0.82, 0.08), v3(0.0, 0.55, 0.08), v3(0.4, 0.82, 0.08));
            b.color(c(0xc09030));
            b.with(tr(0.0, 1.85, 0.085) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), |b| b.ring(Vec3::ZERO, 0.15, 0.2, 16));
            b.cuboid(v3(0.0, 1.85, 0.085), v3(0.03, 0.15, 0.005));
        });
        self.mushrooms = self.add(|b| {
            for i in 0..6u32 {
                let a = hashf(i * 5) * std::f32::consts::TAU;
                let r = hashf(i * 5 + 1) * 0.35;
                let h = 0.15 + hashf(i * 5 + 2) * 0.55;
                let p = v3(a.cos() * r, 0.0, a.sin() * r);
                b.color(c(0xc8c0a8));
                b.limb(p, p + v3(0.0, h, 0.0), 0.035, 0.025, 6);
                let col = if i % 2 == 0 { [0.2, 1.0, 0.8] } else { [0.5, 0.4, 1.0] };
                b.glow(col, 2.2);
                b.with(tr(p.x, p.y + h - 0.02, p.z), |b| b.lathe(&[(0.0, 0.0), (0.06 + h * 0.18, 0.0), (0.05 + h * 0.15, 0.05), (0.0, 0.06 + h * 0.06)], 10, true));
            }
        });
        self.crystal = self.add(|b| {
            b.glow([0.45, 0.55, 1.0], 2.5);
            for i in 0..6u32 {
                let a = hashf(i * 7) * std::f32::consts::TAU;
                let tilt = 0.2 + hashf(i * 7 + 1) * 0.6;
                let d = v3(a.cos() * tilt, 1.0, a.sin() * tilt);
                let len = 0.4 + hashf(i * 7 + 2) * 0.9;
                b.spike(v3(a.cos() * 0.08, 0.0, a.sin() * 0.08), d, len, 0.08 + len * 0.06, 5);
            }
            b.color(c(0x2a2436));
            b.rock(v3(0.0, 0.0, 0.0), v3(0.3, 0.12, 0.3), 0.3, 4, 6);
        });
        self.anvil = self.add(|b| {
            b.color(c(0x3a2a20));
            b.cylinder(v3(0.0, 0.0, 0.0), 0.3, 0.25, 0.4, 8);
            b.color(c(0x2a2a2e));
            b.cuboid(v3(0.0, 0.48, 0.0), v3(0.12, 0.08, 0.2));
            b.cuboid(v3(0.0, 0.62, 0.0), v3(0.18, 0.07, 0.36));
            b.with(tr(0.0, 0.62, 0.36) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), |b| b.lathe(&[(0.09, 0.0), (0.0, 0.28)], 6, false));
            b.glow([1.0, 0.4, 0.05], 3.0);
            b.cuboid(v3(0.0, 0.71, 0.05), v3(0.04, 0.02, 0.12));
        });
        self.cage = self.add(|b| {
            b.color(iron);
            b.torus(v3(0.0, 0.05, 0.0), 0.45, 0.03, 16, 4);
            b.torus(v3(0.0, 1.9, 0.0), 0.45, 0.03, 16, 4);
            for i in 0..10 {
                let a = i as f32 / 10.0 * std::f32::consts::TAU;
                b.limb(v3(a.cos() * 0.45, 0.05, a.sin() * 0.45), v3(a.cos() * 0.45, 1.9, a.sin() * 0.45), 0.015, 0.015, 4);
            }
            b.with(tr(0.0, 1.9, 0.0), |b| b.lathe(&[(0.45, 0.0), (0.0, 0.35)], 10, false));
            b.limb(v3(0.0, 2.25, 0.0), v3(0.0, 3.0, 0.0), 0.02, 0.02, 4);
            b.color(bone);
            b.ellipsoid(v3(0.1, 0.12, 0.0), v3(0.09, 0.08, 0.11), 6, 5);
            b.limb(v3(-0.2, 0.06, 0.1), v3(0.15, 0.06, -0.2), 0.02, 0.02, 4);
        });
        self.shrine = self.add(|b| {
            b.color(c(0x6a6460));
            b.bevel_box(v3(0.0, 0.1, 0.0), v3(0.6, 0.1, 0.6), 0.04);
            b.bevel_box(v3(0.0, 0.3, 0.0), v3(0.45, 0.1, 0.45), 0.04);
            b.with(tr(0.0, 0.4, 0.0), |b| b.lathe(&[(0.2, 0.0), (0.12, 0.3), (0.12, 0.7), (0.3, 0.85)], 8, false));
            b.glow([0.4, 0.9, 1.0], 2.5);
            b.ring(v3(0.0, 0.205, 0.0), 0.5, 0.56, 24);
        });
        self.statue = self.add(|b| {
            let stone = c(0x6e6a64);
            b.color(c(0x5a5650));
            b.bevel_box(v3(0.0, 0.25, 0.0), v3(0.45, 0.25, 0.45), 0.04);
            b.color(stone);
            // Hooded praying figure.
            b.with(tr(0.0, 0.5, 0.0), |b| {
                b.lathe(&[(0.36, 0.0), (0.3, 0.6), (0.22, 1.2), (0.26, 1.4), (0.16, 1.55)], 10, false);
                b.ellipsoid(v3(0.0, 1.62, 0.02), v3(0.15, 0.17, 0.16), 8, 6);
                b.lathe(&[(0.18, 1.5), (0.19, 1.7), (0.0, 1.86)], 10, false);
                b.limb(v3(0.2, 1.3, 0.05), v3(0.04, 1.15, 0.25), 0.06, 0.05, 6);
                b.limb(v3(-0.2, 1.3, 0.05), v3(-0.04, 1.15, 0.25), 0.06, 0.05, 6);
                // Stone wings.
                for s in [-1.0f32, 1.0] {
                    b.with(Mat4::from_scale(v3(s, 1.0, 1.0)), |b| {
                        b.with(tr(0.15, 1.3, -0.15) * Mat4::from_rotation_y(-0.5), |b| {
                            b.extrude(&[Vec2::new(0.0, -0.5), Vec2::new(0.25, -0.2), Vec2::new(0.6, 0.2), Vec2::new(0.7, 0.55), Vec2::new(0.3, 0.3), Vec2::new(0.0, 0.2)], 0.06);
                        });
                    });
                }
            });
        });
        self.rubble = self.add(|b| {
            for i in 0..6u32 {
                let a = hashf(i * 11) * std::f32::consts::TAU;
                let r = hashf(i * 11 + 1) * 0.5;
                b.color(scale3(c(0x5a544c), 0.7 + hashf(i) * 0.5));
                b.rock(v3(a.cos() * r, 0.06, a.sin() * r), Vec3::splat(0.08 + hashf(i * 11 + 2) * 0.14), 0.4, i, 5);
            }
        });
        self.stalagmite = self.add(|b| {
            b.color(c(0x5c4c3c));
            b.lathe(&[(0.5, 0.0), (0.35, 0.5), (0.2, 1.2), (0.06, 1.9), (0.0, 2.2)], 7, false);
            b.color(c(0x4c3e30));
            b.with(tr(0.42, 0.0, 0.1), |b| b.lathe(&[(0.22, 0.0), (0.1, 0.5), (0.0, 0.9)], 6, false));
            b.with(tr(-0.3, 0.0, -0.32), |b| b.lathe(&[(0.18, 0.0), (0.07, 0.4), (0.0, 0.6)], 6, false));
        });
        self.spire = self.add(|b| {
            b.color(c(0x1a1214));
            b.lathe(&[(0.45, 0.0), (0.3, 0.8), (0.12, 2.0), (0.0, 2.8)], 5, false);
            b.glow([1.0, 0.3, 0.05], 3.0);
            b.lathe(&[(0.3, 0.75), (0.31, 0.85)], 5, false);
            b.lathe(&[(0.16, 1.7), (0.165, 1.78)], 5, false);
            b.color(c(0x221816));
            b.spike(v3(0.3, 0.0, 0.1), v3(0.4, 1.0, 0.1), 1.0, 0.16, 5);
            b.spike(v3(-0.2, 0.0, -0.25), v3(-0.3, 1.0, -0.4), 0.8, 0.13, 5);
        });
        self.chain_post = self.add(|b| {
            b.color(iron);
            b.cylinder(v3(0.0, 0.0, 0.0), 0.08, 0.06, 1.2, 6);
            b.sphere(v3(0.0, 1.22, 0.0), 0.09, 6);
            for i in 0..5 {
                let y = 1.1 - i as f32 * 0.12;
                b.with(tr(0.12, y, 0.0) * Mat4::from_rotation_x(if i % 2 == 0 { 0.0 } else { std::f32::consts::FRAC_PI_2 }) * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2), |b| b.torus(Vec3::ZERO, 0.05, 0.012, 8, 4));
            }
        });
        self.floating_rock = self.add(|b| {
            b.color(c(0x211c2a));
            b.rock(v3(0.0, 0.0, 0.0), v3(1.0, 0.45, 1.0), 0.3, 21, 8);
            b.rock(v3(0.1, -0.6, 0.0), v3(0.55, 0.6, 0.55), 0.3, 22, 6);
            b.glow([0.45, 0.4, 1.0], 2.0);
            b.spike(v3(0.0, -0.9, 0.0), -Vec3::Y, 0.9, 0.15, 5);
        });
        self.rune_circle = self.add(|b| {
            b.glow([1.0, 0.3, 0.1], 2.0);
            b.ring(v3(0.0, 0.01, 0.0), 6.6, 6.8, 64);
            b.ring(v3(0.0, 0.01, 0.0), 5.2, 5.3, 64);
            for i in 0..12 {
                let a = i as f32 / 12.0 * std::f32::consts::TAU;
                b.with(tr(a.cos() * 5.95, 0.012, -a.sin() * 5.95) * Mat4::from_rotation_y(a), |b| {
                    b.cuboid(Vec3::ZERO, v3(0.08, 0.004, 0.45));
                    b.cuboid(v3(0.0, 0.0, 0.2), v3(0.25, 0.004, 0.05));
                });
            }
            for i in 0..5 {
                let a0 = i as f32 / 5.0 * std::f32::consts::TAU;
                let a1 = (i as f32 + 2.0) / 5.0 * std::f32::consts::TAU;
                let p0 = v3(a0.cos() * 5.2, 0.011, -a0.sin() * 5.2);
                let p1 = v3(a1.cos() * 5.2, 0.011, -a1.sin() * 5.2);
                let d = p1 - p0;
                let mid = (p0 + p1) * 0.5;
                b.with(Mat4::from_rotation_translation(Quat::from_rotation_y(-d.z.atan2(d.x)), mid), |b| b.cuboid(Vec3::ZERO, v3(d.length() / 2.0, 0.004, 0.05)));
            }
        });
    }

    // ------------------------------------------------------------------ loot

    fn build_items(&mut self) {
        let steel = c(0xb8bcc4);
        let gold = c(0xd9a83a);
        let leather = c(0x4a2c18);
        // Lying flat: models built standing up and laid down by the game via instance transform.
        self.item_sword = self.add(|b| {
            b.color(steel);
            b.blade(v3(0.0, 0.18, 0.0), 0.75, 0.08, 0.02);
            b.color(gold);
            b.cuboid(v3(0.0, 0.17, 0.0), v3(0.12, 0.02, 0.025));
            b.color(leather);
            b.cylinder(v3(0.0, 0.0, 0.0), 0.022, 0.022, 0.16, 6);
            b.color(gold);
            b.sphere(v3(0.0, -0.01, 0.0), 0.035, 6);
        });
        self.item_axe = self.add(|b| {
            b.color(c(0x6a4428));
            b.cylinder(v3(0.0, 0.0, 0.0), 0.025, 0.022, 0.8, 6);
            b.color(steel);
            b.with(tr(0.0, 0.68, 0.0), |b| b.extrude(&[Vec2::new(0.0, -0.06), Vec2::new(0.12, -0.14), Vec2::new(0.24, -0.1), Vec2::new(0.26, 0.08), Vec2::new(0.13, 0.14), Vec2::new(0.0, 0.06)], 0.025));
        });
        self.item_mace = self.add(|b| {
            b.color(c(0x6a4428));
            b.cylinder(v3(0.0, 0.0, 0.0), 0.025, 0.022, 0.6, 6);
            b.color(c(0x707078));
            b.sphere(v3(0.0, 0.66, 0.0), 0.1, 8);
            for i in 0..6 {
                let a = i as f32 / 6.0 * std::f32::consts::TAU;
                b.spike(v3(0.0, 0.66, 0.0), v3(a.cos(), (i as f32 - 2.5) * 0.3, a.sin()), 0.16, 0.03, 4);
            }
        });
        self.item_armor = self.add(|b| {
            b.color(steel);
            b.with(Mat4::from_scale(v3(1.0, 1.0, 0.7)), |b| b.lathe(&[(0.18, 0.0), (0.23, 0.2), (0.24, 0.35), (0.15, 0.48)], 10, true));
            b.color(gold);
            b.torus(v3(0.0, 0.02, 0.0), 0.17, 0.015, 12, 4);
            b.sphere(v3(0.22, 0.42, 0.0), 0.08, 8);
            b.sphere(v3(-0.22, 0.42, 0.0), 0.08, 8);
        });
        self.item_helm = self.add(|b| {
            b.color(steel);
            b.lathe(&[(0.13, 0.0), (0.135, 0.15), (0.11, 0.25), (0.0, 0.3)], 10, true);
            b.color(c(0x101010));
            b.cuboid(v3(0.0, 0.13, 0.12), v3(0.08, 0.015, 0.03));
            b.color(c(0x8a1418));
            b.ellipsoid(v3(0.0, 0.3, -0.04), v3(0.03, 0.08, 0.12), 6, 5);
        });
        self.item_ring = self.add(|b| {
            b.color(gold);
            b.with(Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), |b| b.torus(Vec3::ZERO, 0.07, 0.018, 16, 6));
            b.glow([1.0, 0.2, 0.3], 2.0);
            b.sphere(v3(0.0, 0.085, 0.0), 0.03, 6);
        });
        self.item_amulet = self.add(|b| {
            b.color(gold);
            b.with(Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), |b| b.torus(v3(0.0, 0.0, -0.1), 0.12, 0.008, 20, 4));
            b.color(gold);
            b.sphere(v3(0.0, -0.02, 0.0), 0.05, 8);
            b.glow([0.3, 0.8, 1.0], 2.5);
            b.sphere(v3(0.0, -0.02, 0.03), 0.03, 6);
        });
        self.item_boots = self.add(|b| {
            b.color(c(0x5a3a22));
            for x in [-0.08, 0.08] {
                b.cylinder(v3(x, 0.0, 0.0), 0.05, 0.055, 0.22, 8);
                b.cuboid(v3(x, 0.03, 0.06), v3(0.05, 0.03, 0.1));
            }
        });
        let flask = |b: &mut MeshBuilder, liquid: [f32; 3]| {
            b.color(c(0x9ab0b8));
            b.lathe(&[(0.0, 0.0), (0.1, 0.01), (0.12, 0.08), (0.1, 0.16), (0.035, 0.2), (0.035, 0.27)], 10, true);
            b.glow(liquid, 2.0);
            b.lathe(&[(0.0, 0.015), (0.105, 0.02), (0.115, 0.08), (0.09, 0.14), (0.0, 0.145)], 10, true);
            b.color(c(0x6a4428));
            b.cylinder(v3(0.0, 0.26, 0.0), 0.03, 0.03, 0.05, 6);
        };
        self.potion_red = self.add(|b| flask(b, [1.0, 0.08, 0.06]));
        self.potion_blue = self.add(|b| flask(b, [0.1, 0.3, 1.0]));
        self.gold = self.add(|b| {
            b.color(gold);
            for i in 0..9u32 {
                let a = hashf(i) * std::f32::consts::TAU;
                let r = hashf(i + 3) * 0.12;
                let y = (i / 3) as f32 * 0.018;
                b.with(tr(a.cos() * r, y, a.sin() * r) * Mat4::from_rotation_x((hashf(i + 9) - 0.5) * 0.6), |b| b.cylinder(Vec3::ZERO, 0.05, 0.05, 0.015, 10));
            }
        });
    }

    // ------------------------------------------------------------------ effects

    fn build_fx(&mut self) {
        self.fx_sphere = self.add(|b| {
            b.color([1.0, 1.0, 1.0]);
            b.sphere(Vec3::ZERO, 1.0, 16);
        });
        self.fx_ring = self.add(|b| {
            b.color([1.0, 1.0, 1.0]);
            b.ring(Vec3::ZERO, 0.88, 1.0, 48);
        });
        self.fx_tube = self.add(|b| {
            b.color([1.0, 1.0, 1.0]);
            let seg = 20;
            for s in 0..seg {
                let a0 = s as f32 / seg as f32 * std::f32::consts::TAU;
                let a1 = (s + 1) as f32 / seg as f32 * std::f32::consts::TAU;
                let d0 = v3(a0.cos(), 0.0, -a0.sin());
                let d1 = v3(a1.cos(), 0.0, -a1.sin());
                b.quad(d0, d1, d1 + Vec3::Y, d0 + Vec3::Y);
            }
        });
        self.fx_disc = self.add(|b| {
            b.color([1.0, 1.0, 1.0]);
            b.disc(Vec3::ZERO, 1.0, 40);
        });
        self.fx_cone = self.add(|b| {
            b.color([1.0, 1.0, 1.0]);
            let seg = 16;
            for s in 0..seg {
                let a0 = s as f32 / seg as f32 * std::f32::consts::TAU;
                let a1 = (s + 1) as f32 / seg as f32 * std::f32::consts::TAU;
                b.tri(v3(a0.cos(), 0.0, -a0.sin()), v3(a1.cos(), 0.0, -a1.sin()), Vec3::Y);
            }
        });
        self.meteor = self.add(|b| {
            b.color(c(0x2a1a12));
            b.rock(Vec3::ZERO, Vec3::splat(1.0), 0.3, 99, 9);
            let start = b.vertex_count();
            b.glow([1.0, 0.45, 0.1], 4.0);
            b.rock(Vec3::ZERO, Vec3::splat(0.93), 0.35, 98, 7);
            let _ = start;
        });
        self.arrow = self.add(|b| {
            b.color(c(0x6a4428));
            b.limb(v3(0.0, 0.0, -0.4), v3(0.0, 0.0, 0.35), 0.012, 0.012, 4);
            b.color(c(0xb0b4bc));
            b.with(tr(0.0, 0.0, 0.35) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), |b| b.lathe(&[(0.03, 0.0), (0.0, 0.1)], 4, false));
            b.color(c(0xe0d8c8));
            b.quad(v3(0.0, 0.0, -0.4), v3(0.0, 0.0, -0.25), v3(0.0, 0.05, -0.3), v3(0.0, 0.05, -0.42));
            b.quad(v3(0.0, 0.0, -0.4), v3(0.0, 0.0, -0.25), v3(0.05, 0.0, -0.3), v3(0.05, 0.0, -0.42));
        });
        self.shard = self.add(|b| {
            b.glow([0.55, 0.85, 1.0], 1.2);
            b.with(Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), |b| {
                b.lathe(&[(0.0, -0.3), (0.09, 0.0), (0.0, 0.5)], 5, false);
            });
        });
        self.cursor_ring = self.add(|b| {
            b.color([1.0, 1.0, 1.0]);
            b.ring(Vec3::ZERO, 0.8, 1.0, 40);
            for i in 0..4 {
                let a = i as f32 / 4.0 * std::f32::consts::TAU + std::f32::consts::FRAC_PI_4;
                b.with(Mat4::from_rotation_y(a), |b| {
                    b.tri(v3(1.05, 0.0, 0.0), v3(1.35, 0.0, 0.12), v3(1.35, 0.0, -0.12));
                });
            }
        });
    }

    // ------------------------------------------------------------------ characters

    fn build_characters(&mut self) {
        let mut skins: Vec<Option<Skin>> = (0..SKIN_COUNT).map(|_| None).collect();
        let mut put = |id: SkinId, s: Skin| skins[id as usize] = Some(s);

        put(SkinId::Hero, self.hero());
        put(SkinId::Skeleton, self.skeleton(0));
        put(SkinId::SkeletonArcher, self.skeleton(1));
        put(SkinId::SkeletonKing, self.skeleton(2));
        put(SkinId::Zombie, self.zombie());
        put(SkinId::Spider, self.spider(false));
        put(SkinId::Broodmother, self.spider(true));
        put(SkinId::Ghoul, self.hound(false));
        put(SkinId::Hellhound, self.hound(true));
        put(SkinId::Slime, self.slime());
        put(SkinId::Bat, self.flyer(false));
        put(SkinId::Gazer, self.flyer(true));
        put(SkinId::Imp, self.demonkin(0));
        put(SkinId::Demon, self.demonkin(1));
        put(SkinId::Forgemaster, self.demonkin(2));
        put(SkinId::Boss, self.demonkin(3));
        put(SkinId::Wraith, self.wraith());
        put(SkinId::VoidKnight, self.void_knight());
        self.skins = skins.into_iter().map(|s| s.expect("skin")).collect();
    }

    #[allow(clippy::too_many_arguments)]
    fn humanoid(&self, pelvis: MeshId, torso: MeshId, head: MeshId, uarm: MeshId, farm: MeshId, legs: Option<(MeshId, MeshId)>, extras: Vec<(u8, MeshId, Mat4)>, height: f32, radius: f32) -> Skin {
        let mut parts = vec![
            Part { joint: hj::HIPS, mesh: pelvis, local: Mat4::IDENTITY },
            Part { joint: hj::CHEST, mesh: torso, local: Mat4::IDENTITY },
            Part { joint: hj::HEAD, mesh: head, local: Mat4::IDENTITY },
            Part { joint: hj::L_SHOULDER, mesh: uarm, local: Mat4::IDENTITY },
            Part { joint: hj::R_SHOULDER, mesh: uarm, local: Mat4::from_scale(v3(-1.0, 1.0, 1.0)) },
            Part { joint: hj::L_ELBOW, mesh: farm, local: Mat4::IDENTITY },
            Part { joint: hj::R_ELBOW, mesh: farm, local: Mat4::IDENTITY },
        ];
        // Mirrored instance transforms flip winding; arms are symmetric so the right arm reuses
        // the left mesh rotated half a turn instead.
        parts[4].local = Mat4::from_rotation_y(std::f32::consts::PI);
        if let Some((thigh, shin)) = legs {
            parts.push(Part { joint: hj::L_HIP, mesh: thigh, local: Mat4::IDENTITY });
            parts.push(Part { joint: hj::R_HIP, mesh: thigh, local: Mat4::IDENTITY });
            parts.push(Part { joint: hj::L_KNEE, mesh: shin, local: Mat4::IDENTITY });
            parts.push(Part { joint: hj::R_KNEE, mesh: shin, local: Mat4::IDENTITY });
        }
        for (j, m, l) in extras {
            parts.push(Part { joint: j, mesh: m, local: l });
        }
        Skin { body: Body::Humanoid, parts, height, radius }
    }

    fn hero(&mut self) -> Skin {
        let steel = c(0x9aa0aa);
        let dark_steel = c(0x50555e);
        let crimson = c(0x8a1620);
        let gold = c(0xc8962e);
        let leather = c(0x4a2c18);
        let pelvis = self.add(|b| {
            b.color(dark_steel);
            b.with(tr(0.0, -0.2, 0.0), |b| b.lathe(&[(0.25, 0.0), (0.2, 0.22), (0.19, 0.3)], 12, false));
            b.color(leather);
            b.torus(v3(0.0, 0.08, 0.0), 0.2, 0.03, 16, 4);
            b.color(gold);
            b.cuboid(v3(0.0, 0.08, 0.2), v3(0.05, 0.04, 0.02));
            b.color(crimson);
            b.quad(v3(-0.12, 0.05, 0.215), v3(0.12, 0.05, 0.215), v3(0.1, -0.42, 0.24), v3(-0.1, -0.42, 0.24));
        });
        let torso = self.add(|b| {
            b.color(steel);
            b.with(Mat4::from_scale(v3(1.0, 1.0, 0.72)), |b| b.lathe(&[(0.18, 0.0), (0.2, 0.12), (0.25, 0.3), (0.26, 0.4), (0.17, 0.52)], 14, true));
            b.color(gold);
            b.with(Mat4::from_scale(v3(1.0, 1.0, 0.72)), |b| b.torus(v3(0.0, 0.12, 0.0), 0.205, 0.015, 16, 4));
            b.color(crimson);
            b.quad(v3(-0.1, 0.42, 0.19), v3(0.1, 0.42, 0.19), v3(0.08, 0.02, 0.15), v3(-0.08, 0.02, 0.15));
            b.color(gold);
            b.extrude(&[Vec2::new(0.0, 0.33), Vec2::new(0.05, 0.25), Vec2::new(0.0, 0.17), Vec2::new(-0.05, 0.25)], 0.01);
            b.push(tr(0.0, 0.0, 0.195));
            b.extrude(&[Vec2::new(0.0, 0.33), Vec2::new(0.05, 0.25), Vec2::new(0.0, 0.17), Vec2::new(-0.05, 0.25)], 0.01);
            b.pop();
            b.color(dark_steel);
            b.torus(v3(0.0, 0.5, 0.0), 0.11, 0.035, 12, 5);
        });
        let head = self.add(|b| {
            b.color(steel);
            b.lathe(&[(0.1, 0.0), (0.135, 0.06), (0.14, 0.2), (0.12, 0.28), (0.06, 0.33), (0.0, 0.34)], 14, true);
            b.color(c(0x0c0c0e));
            b.cuboid(v3(0.0, 0.17, 0.125), v3(0.09, 0.014, 0.02));
            b.cuboid(v3(0.0, 0.11, 0.13), v3(0.012, 0.05, 0.015));
            b.color(gold);
            b.cuboid(v3(0.0, 0.25, 0.0), v3(0.015, 0.1, 0.14));
            b.color(crimson);
            b.ellipsoid(v3(0.0, 0.36, -0.06), v3(0.035, 0.07, 0.17), 8, 6);
            b.ellipsoid(v3(0.0, 0.3, -0.2), v3(0.03, 0.12, 0.05), 6, 5);
        });
        let uarm = self.add(|b| {
            b.color(dark_steel);
            b.limb(v3(0.0, 0.0, 0.0), v3(0.0, -0.3, 0.0), 0.065, 0.055, 8);
            b.color(steel);
            b.ellipsoid(v3(0.03, -0.01, 0.0), v3(0.14, 0.11, 0.13), 10, 6);
            b.color(gold);
            b.torus(v3(0.03, -0.07, 0.0), 0.125, 0.012, 14, 4);
        });
        let farm = self.add(|b| {
            b.color(steel);
            b.limb(v3(0.0, 0.0, 0.0), v3(0.0, -0.26, 0.0), 0.055, 0.06, 8);
            b.color(dark_steel);
            b.sphere(v3(0.0, 0.0, 0.0), 0.06, 8);
            b.cuboid(v3(0.0, -0.3, 0.02), v3(0.045, 0.05, 0.05));
        });
        let thigh = self.add(|b| {
            b.color(dark_steel);
            b.limb(v3(0.0, 0.0, 0.0), v3(0.0, -0.45, 0.0), 0.085, 0.07, 8);
            b.color(steel);
            b.sphere(v3(0.0, -0.45, 0.03), 0.075, 8);
        });
        let shin = self.add(|b| {
            b.color(steel);
            b.limb(v3(0.0, 0.0, 0.0), v3(0.0, -0.4, 0.0), 0.065, 0.055, 8);
            b.color(leather);
            b.bevel_box(v3(0.0, -0.43, 0.05), v3(0.06, 0.04, 0.12), 0.02);
        });
        let sword = self.add(|b| {
            b.with(Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2) * tr(0.0, -0.08, 0.0), |b| {
                b.color(c(0xd0d6e0));
                b.blade(v3(0.0, 0.18, 0.0), 0.85, 0.085, 0.022);
                b.color(gold);
                b.cuboid(v3(0.0, 0.17, 0.0), v3(0.13, 0.022, 0.03));
                b.color(leather);
                b.cylinder(v3(0.0, 0.0, 0.0), 0.024, 0.024, 0.16, 6);
                b.color(gold);
                b.sphere(v3(0.0, -0.01, 0.0), 0.035, 6);
            });
        });
        let shield = self.add(|b| {
            b.with(tr(0.07, -0.02, 0.04) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2), |b| {
                let kite = [Vec2::new(0.0, -0.42), Vec2::new(0.2, -0.1), Vec2::new(0.24, 0.18), Vec2::new(0.15, 0.27), Vec2::new(0.0, 0.29), Vec2::new(-0.15, 0.27), Vec2::new(-0.24, 0.18), Vec2::new(-0.2, -0.1)];
                b.color(gold);
                b.extrude(&kite, 0.035);
                b.color(crimson);
                let inner: Vec<Vec2> = kite.iter().map(|p| *p * 0.86 + Vec2::new(0.0, 0.01)).collect();
                b.push(tr(0.0, 0.0, 0.012));
                b.extrude(&inner, 0.025);
                b.pop();
                b.color(gold);
                b.push(tr(0.0, 0.0, 0.026));
                b.extrude(&[Vec2::new(0.0, 0.2), Vec2::new(0.03, 0.03), Vec2::new(0.13, 0.0), Vec2::new(0.03, -0.03), Vec2::new(0.0, -0.25), Vec2::new(-0.03, -0.03), Vec2::new(-0.13, 0.0), Vec2::new(-0.03, 0.03)], 0.01);
                b.pop();
            });
        });
        let cape = self.add(|b| {
            b.color(crimson);
            let rows = 6;
            for i in 0..rows {
                let t0 = i as f32 / rows as f32;
                let t1 = (i + 1) as f32 / rows as f32;
                let w0 = 0.22 + t0 * 0.12;
                let w1 = 0.22 + t1 * 0.12;
                let y0 = -t0 * 1.05;
                let y1 = -t1 * 1.05;
                let z0 = -t0 * 0.12;
                let z1 = -t1 * 0.12;
                for k in 0..4 {
                    let u0 = k as f32 / 4.0 * 2.0 - 1.0;
                    let u1 = (k + 1) as f32 / 4.0 * 2.0 - 1.0;
                    let bend = |u: f32| 0.05 * (1.0 - u * u);
                    b.quad(v3(u0 * w1, y1, z1 - bend(u0)), v3(u1 * w1, y1, z1 - bend(u1)), v3(u1 * w0, y0, z0 - bend(u1)), v3(u0 * w0, y0, z0 - bend(u0)));
                }
            }
        });
        self.humanoid(
            pelvis,
            torso,
            head,
            uarm,
            farm,
            Some((thigh, shin)),
            vec![(hj::R_HAND, sword, Mat4::IDENTITY), (hj::L_HAND, shield, Mat4::IDENTITY), (hj::BACK, cape, Mat4::IDENTITY)],
            1.85,
            0.42,
        )
    }

    fn skeleton(&mut self, variant: u32) -> Skin {
        let bone = if variant == 2 { c(0xc8bc98) } else { c(0xd8d0bc) };
        let eye = match variant {
            2 => [0.3, 1.0, 0.4],
            1 => [1.0, 0.7, 0.2],
            _ => [1.0, 0.25, 0.1],
        };
        let pelvis = self.add(|b| {
            b.color(bone);
            b.ellipsoid(v3(0.0, -0.02, 0.0), v3(0.17, 0.08, 0.1), 8, 5);
            b.limb(v3(0.0, 0.0, -0.03), v3(0.0, 0.12, -0.04), 0.03, 0.03, 5);
            if variant == 2 {
                b.color(c(0x3a1850));
                b.lathe(&[(0.27, -0.45), (0.22, -0.1), (0.2, 0.05)], 10, false);
            }
        });
        let torso = self.add(|b| {
            b.color(bone);
            b.limb(v3(0.0, 0.0, -0.05), v3(0.0, 0.48, -0.04), 0.03, 0.028, 5);
            for i in 0..4 {
                let y = 0.17 + i as f32 * 0.075;
                let r = 0.15 - (i as f32 - 1.5).abs() * 0.015;
                b.with(tr(0.0, y, 0.0) * Mat4::from_scale(v3(1.0, 1.0, 0.72)) * Mat4::from_rotation_x(-0.25), |b| b.torus(Vec3::ZERO, r, 0.016, 12, 4));
            }
            b.limb(v3(-0.25, 0.44, 0.0), v3(0.25, 0.44, 0.0), 0.022, 0.022, 4);
            b.cuboid(v3(0.0, 0.3, 0.1), v3(0.02, 0.13, 0.015));
            if variant == 2 {
                b.color(c(0x3a1850));
                b.ellipsoid(v3(0.0, 0.44, -0.05), v3(0.28, 0.06, 0.15), 8, 5);
                b.color(c(0xc8962e));
                b.sphere(v3(0.2, 0.46, 0.08), 0.04, 6);
            }
        });
        let head = self.add(|b| {
            b.color(bone);
            b.ellipsoid(v3(0.0, 0.16, 0.0), v3(0.11, 0.12, 0.13), 10, 7);
            b.cuboid(v3(0.0, 0.05, 0.06), v3(0.07, 0.03, 0.06));
            b.limb(v3(0.0, -0.05, -0.03), v3(0.0, 0.06, -0.02), 0.03, 0.03, 5);
            b.color(c(0x0c0806));
            b.sphere(v3(0.045, 0.17, 0.095), 0.032, 6);
            b.sphere(v3(-0.045, 0.17, 0.095), 0.032, 6);
            b.glow(eye, 6.0);
            b.sphere(v3(0.045, 0.17, 0.11), 0.014, 5);
            b.sphere(v3(-0.045, 0.17, 0.11), 0.014, 5);
            if variant == 2 {
                b.color(c(0xd9a83a));
                b.with(tr(0.0, 0.25, 0.0), |b| b.lathe(&[(0.12, 0.0), (0.125, 0.05)], 12, false));
                for i in 0..6 {
                    let a = i as f32 / 6.0 * std::f32::consts::TAU;
                    b.spike(v3(a.cos() * 0.115, 0.3, a.sin() * 0.115), v3(a.cos() * 0.2, 1.0, a.sin() * 0.2), 0.1, 0.025, 4);
                }
            }
            if variant == 1 {
                b.color(c(0x3a3020));
                b.lathe(&[(0.13, 0.12), (0.13, 0.22), (0.0, 0.34)], 10, false);
            }
        });
        let uarm = self.add(|b| {
            b.color(bone);
            b.sphere(v3(0.0, 0.0, 0.0), 0.04, 6);
            b.limb(v3(0.0, 0.0, 0.0), v3(0.0, -0.3, 0.0), 0.025, 0.022, 5);
        });
        let farm = self.add(|b| {
            b.color(bone);
            b.sphere(v3(0.0, 0.0, 0.0), 0.032, 6);
            b.limb(v3(0.015, 0.0, 0.0), v3(0.015, -0.26, 0.0), 0.018, 0.016, 4);
            b.limb(v3(-0.015, 0.0, 0.0), v3(-0.015, -0.26, 0.0), 0.016, 0.014, 4);
            b.cuboid(v3(0.0, -0.3, 0.01), v3(0.03, 0.04, 0.03));
        });
        let thigh = self.add(|b| {
            b.color(bone);
            b.sphere(v3(0.0, 0.0, 0.0), 0.04, 6);
            b.limb(v3(0.0, 0.0, 0.0), v3(0.0, -0.45, 0.0), 0.03, 0.026, 5);
            b.sphere(v3(0.0, -0.45, 0.0), 0.04, 6);
        });
        let shin = self.add(|b| {
            b.color(bone);
            b.limb(v3(0.0, 0.0, 0.0), v3(0.0, -0.42, 0.0), 0.025, 0.022, 5);
            b.cuboid(v3(0.0, -0.44, 0.05), v3(0.035, 0.02, 0.09));
        });
        let mut extras = Vec::new();
        match variant {
            0 => {
                let w = self.add(|b| {
                    b.with(Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2) * tr(0.0, -0.06, 0.0), |b| {
                        b.color(c(0x7a6a58));
                        b.blade(v3(0.0, 0.14, 0.0), 0.6, 0.08, 0.02);
                        b.color(c(0x4a3a2a));
                        b.cuboid(v3(0.0, 0.13, 0.0), v3(0.09, 0.018, 0.025));
                        b.cylinder(v3(0.0, 0.0, 0.0), 0.02, 0.02, 0.13, 5);
                    });
                });
                let s = self.add(|b| {
                    b.with(tr(0.06, -0.02, 0.04) * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2), |b| {
                        b.color(c(0x5a3a22));
                        b.lathe(&[(0.22, -0.02), (0.22, 0.02)], 12, false);
                        b.color(c(0x6a6260));
                        b.sphere(v3(0.0, 0.03, 0.0), 0.05, 6);
                    });
                });
                extras.push((hj::R_HAND, w, Mat4::IDENTITY));
                extras.push((hj::L_HAND, s, Mat4::IDENTITY));
            }
            1 => {
                let bow = self.add(|b| {
                    b.color(c(0x5a3a1e));
                    let pts: Vec<Vec3> = (0..=8).map(|i| {
                        let t = i as f32 / 8.0 * 2.0 - 1.0;
                        v3(0.0, t * 0.55, 0.1 + 0.12 * (1.0 - t * t))
                    }).collect();
                    for w in pts.windows(2) {
                        b.limb(w[0], w[1], 0.018, 0.018, 4);
                    }
                    b.color(c(0xe0dccc));
                    b.limb(pts[0], pts[8], 0.004, 0.004, 3);
                });
                let quiver = self.add(|b| {
                    b.color(c(0x4a2c18));
                    b.with(tr(0.0, -0.45, 0.0) * Mat4::from_rotation_z(0.3), |b| b.cylinder(Vec3::ZERO, 0.06, 0.07, 0.45, 8));
                    b.color(c(0xe0d8c8));
                    for i in 0..4 {
                        b.limb(v3(-0.04 + i as f32 * 0.025, -0.02, 0.0), v3(-0.06 + i as f32 * 0.03, 0.12, 0.0), 0.008, 0.008, 3);
                    }
                });
                extras.push((hj::L_HAND, bow, Mat4::IDENTITY));
                extras.push((hj::BACK, quiver, Mat4::IDENTITY));
            }
            _ => {
                let gs = self.add(|b| {
                    b.with(Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2) * tr(0.0, -0.1, 0.0), |b| {
                        b.color(c(0x8a8478));
                        b.blade(v3(0.0, 0.22, 0.0), 1.1, 0.13, 0.03);
                        b.glow([0.3, 1.0, 0.4], 1.6);
                        b.cuboid(v3(0.0, 0.6, 0.0), v3(0.01, 0.35, 0.017));
                        b.color(c(0x4a3a22));
                        b.cuboid(v3(0.0, 0.2, 0.0), v3(0.2, 0.03, 0.035));
                        b.cylinder(v3(0.0, -0.05, 0.0), 0.025, 0.025, 0.25, 6);
                        b.color(c(0xd9a83a));
                        b.sphere(v3(0.0, -0.06, 0.0), 0.045, 6);
                    });
                });
                let cape = self.add(|b| {
                    b.color(c(0x3a1850));
                    for i in 0..5 {
                        let y0 = -(i as f32) * 0.24;
                        let y1 = y0 - 0.24;
                        let w0 = 0.25 + i as f32 * 0.04;
                        let w1 = w0 + 0.04;
                        let tear = if i == 4 { 0.12 } else { 0.0 };
                        b.quad(v3(-w1, y1 + tear, -0.02 - i as f32 * 0.03), v3(w1, y1, -0.02 - i as f32 * 0.03), v3(w0, y0, -0.01 - i as f32 * 0.025), v3(-w0, y0, -0.01 - i as f32 * 0.025));
                    }
                });
                extras.push((hj::R_HAND, gs, Mat4::IDENTITY));
                extras.push((hj::BACK, cape, Mat4::IDENTITY));
            }
        }
        self.humanoid(pelvis, torso, head, uarm, farm, Some((thigh, shin)), extras, 1.8, 0.36)
    }

    fn zombie(&mut self) -> Skin {
        let flesh = c(0x6b7556);
        let rot = c(0x4a5038);
        let cloth = c(0x4a3a28);
        let pelvis = self.add(|b| {
            b.color(cloth);
            b.with(tr(0.0, -0.22, 0.0), |b| b.lathe(&[(0.24, 0.0), (0.21, 0.2), (0.2, 0.3)], 9, false));
        });
        let torso = self.add(|b| {
            b.color(flesh);
            b.with(Mat4::from_scale(v3(1.05, 1.0, 0.8)), |b| b.lathe(&[(0.19, 0.0), (0.24, 0.2), (0.27, 0.38), (0.15, 0.52)], 10, true));
            b.color(cloth);
            b.with(Mat4::from_scale(v3(1.08, 1.0, 0.84)), |b| b.lathe(&[(0.195, -0.02), (0.25, 0.2), (0.255, 0.3)], 10, false));
            b.color(rot);
            b.ellipsoid(v3(0.12, 0.33, 0.17), v3(0.07, 0.06, 0.03), 6, 4);
            b.color(c(0x5a1010));
            b.ellipsoid(v3(-0.08, 0.26, 0.19), v3(0.05, 0.04, 0.02), 6, 4);
        });
        let head = self.add(|b| {
            b.color(flesh);
            b.rock(v3(0.0, 0.15, 0.02), v3(0.12, 0.14, 0.13), 0.12, 5, 8);
            b.color(rot);
            b.cuboid(v3(0.0, 0.04, 0.09), v3(0.07, 0.025, 0.05));
            b.color(c(0x100c08));
            b.sphere(v3(0.045, 0.17, 0.11), 0.026, 5);
            b.sphere(v3(-0.045, 0.17, 0.11), 0.026, 5);
            b.glow([0.9, 0.85, 0.3], 3.0);
            b.sphere(v3(0.045, 0.17, 0.125), 0.01, 4);
            b.sphere(v3(-0.045, 0.17, 0.125), 0.01, 4);
        });
        let uarm = self.add(|b| {
            b.color(cloth);
            b.limb(v3(0.0, 0.02, 0.0), v3(0.0, -0.15, 0.0), 0.085, 0.07, 7);
            b.color(flesh);
            b.limb(v3(0.0, 0.0, 0.0), v3(0.0, -0.3, 0.0), 0.065, 0.055, 7);
        });
        let farm = self.add(|b| {
            b.color(flesh);
            b.limb(v3(0.0, 0.0, 0.0), v3(0.0, -0.26, 0.0), 0.055, 0.045, 7);
            b.color(rot);
            b.cuboid(v3(0.0, -0.3, 0.02), v3(0.05, 0.06, 0.03));
            b.limb(v3(0.0, -0.33, 0.03), v3(0.0, -0.4, 0.06), 0.012, 0.006, 3);
        });
        let thigh = self.add(|b| {
            b.color(cloth);
            b.limb(v3(0.0, 0.0, 0.0), v3(0.0, -0.45, 0.0), 0.09, 0.075, 7);
        });
        let shin = self.add(|b| {
            b.color(flesh);
            b.limb(v3(0.0, 0.0, 0.0), v3(0.0, -0.42, 0.0), 0.06, 0.05, 7);
            b.color(rot);
            b.cuboid(v3(0.0, -0.44, 0.05), v3(0.055, 0.025, 0.1));
        });
        self.humanoid(pelvis, torso, head, uarm, farm, Some((thigh, shin)), vec![], 1.7, 0.4)
    }

    fn spider(&mut self, mother: bool) -> Skin {
        let shell = if mother { c(0x241830) } else { c(0x2a1e16) };
        let mark = if mother { [0.3, 1.0, 0.3] } else { [1.0, 0.1, 0.05] };
        let body = self.add(|b| {
            b.color(shell);
            b.ellipsoid(Vec3::ZERO, v3(0.2, 0.13, 0.22), 10, 7);
            b.color(scale3(shell, 1.4));
            for i in 0..4 {
                b.sphere(v3(0.0, 0.1, 0.05 - i as f32 * 0.06), 0.03, 5);
            }
        });
        let abdomen = self.add(|b| {
            b.color(shell);
            b.ellipsoid(v3(0.0, 0.05, -0.2), v3(0.28, 0.24, 0.34), 12, 8);
            b.glow(mark, 3.0);
            b.ellipsoid(v3(0.0, 0.27, -0.2), v3(0.05, 0.02, 0.1), 6, 4);
            b.ellipsoid(v3(0.0, 0.26, -0.08), v3(0.04, 0.02, 0.04), 6, 4);
            if mother {
                for i in 0..7u32 {
                    let a = hashf(i) * std::f32::consts::TAU;
                    b.glow([0.5, 1.0, 0.4], 1.8);
                    b.sphere(v3(a.cos() * 0.22, 0.1 + hashf(i + 3) * 0.12, -0.2 + a.sin() * 0.25), 0.06, 7);
                }
            }
        });
        let head = self.add(|b| {
            b.color(shell);
            b.ellipsoid(v3(0.0, 0.0, 0.06), v3(0.11, 0.09, 0.1), 8, 6);
            b.color(c(0x4a2a1a));
            b.spike(v3(0.04, -0.03, 0.14), v3(0.1, -1.0, 0.5), 0.12, 0.022, 4);
            b.spike(v3(-0.04, -0.03, 0.14), v3(-0.1, -1.0, 0.5), 0.12, 0.022, 4);
            b.glow(if mother { [0.4, 1.0, 0.4] } else { [1.0, 0.15, 0.1] }, 6.0);
            for (x, y) in [(0.035, 0.05), (-0.035, 0.05), (0.06, 0.03), (-0.06, 0.03), (0.02, 0.07), (-0.02, 0.07)] {
                b.sphere(v3(x, y, 0.14), 0.014, 4);
            }
        });
        let upper_l = self.add(|b| {
            b.color(shell);
            b.limb(Vec3::ZERO, v3(0.36, 0.22, 0.0), 0.035, 0.03, 5);
            b.sphere(v3(0.36, 0.22, 0.0), 0.035, 5);
        });
        let lower_l = self.add(|b| {
            b.color(scale3(shell, 1.2));
            b.limb(Vec3::ZERO, v3(0.24, -0.64, 0.0), 0.03, 0.01, 5);
            b.color(if mother { c(0x403060) } else { c(0x6a3a1a) });
            b.limb(v3(0.12, -0.32, 0.0), v3(0.16, -0.42, 0.0), 0.034, 0.03, 5);
        });
        let upper_r = self.add(|b| {
            b.with(Mat4::from_scale(v3(-1.0, 1.0, 1.0)), |b| {
                b.color(shell);
                b.limb(Vec3::ZERO, v3(0.36, 0.22, 0.0), 0.035, 0.03, 5);
                b.sphere(v3(0.36, 0.22, 0.0), 0.035, 5);
            });
        });
        let lower_r = self.add(|b| {
            b.with(Mat4::from_scale(v3(-1.0, 1.0, 1.0)), |b| {
                b.color(scale3(shell, 1.2));
                b.limb(Vec3::ZERO, v3(0.24, -0.64, 0.0), 0.03, 0.01, 5);
                b.color(if mother { c(0x403060) } else { c(0x6a3a1a) });
                b.limb(v3(0.12, -0.32, 0.0), v3(0.16, -0.42, 0.0), 0.034, 0.03, 5);
            });
        });
        let mut parts = vec![
            Part { joint: sj::BODY, mesh: body, local: Mat4::IDENTITY },
            Part { joint: sj::ABDOMEN, mesh: abdomen, local: Mat4::IDENTITY },
            Part { joint: sj::HEAD, mesh: head, local: Mat4::IDENTITY },
        ];
        for i in 0..8u8 {
            let left = i < 4;
            parts.push(Part { joint: sj::LEG0 + i, mesh: if left { upper_l } else { upper_r }, local: Mat4::IDENTITY });
            parts.push(Part { joint: sj::KNEE0 + i, mesh: if left { lower_l } else { lower_r }, local: Mat4::IDENTITY });
        }
        Skin { body: Body::Spider, parts, height: 0.75, radius: 0.55 }
    }

    fn hound(&mut self, hell: bool) -> Skin {
        let skin = if hell { c(0x1c1414) } else { c(0x9a948a) };
        let accent = if hell { c(0x2a1a16) } else { c(0x7a7468) };
        let body = self.add(|b| {
            b.color(skin);
            b.ellipsoid(v3(0.0, 0.02, 0.05), v3(0.2, 0.19, 0.48), 12, 8);
            b.color(accent);
            for i in 0..5 {
                b.spike(v3(0.0, 0.16, 0.25 - i as f32 * 0.13), v3(0.0, 1.0, -0.4), 0.1 + if hell { 0.08 } else { 0.0 }, 0.03, 4);
            }
            if hell {
                b.glow([1.0, 0.35, 0.05], 3.0);
                for i in 0..6u32 {
                    let a = hashf(i) * std::f32::consts::PI;
                    b.ellipsoid(v3(a.cos() * 0.19, (hashf(i + 2) - 0.3) * 0.25, 0.3 - i as f32 * 0.1), v3(0.012, 0.06, 0.04), 4, 3);
                }
            } else {
                b.color(scale3(skin, 0.8));
                for i in 0..4 {
                    b.with(tr(0.0, -0.02, 0.1 - i as f32 * 0.08) * Mat4::from_scale(v3(1.0, 1.0, 0.3)), |b| b.torus(Vec3::ZERO, 0.195, 0.012, 12, 3));
                }
            }
        });
        let head = self.add(|b| {
            b.color(skin);
            b.ellipsoid(v3(0.0, 0.0, 0.06), v3(0.12, 0.11, 0.16), 10, 6);
            b.ellipsoid(v3(0.0, 0.0, 0.2), v3(0.08, 0.07, 0.12), 8, 5);
            b.color(accent);
            b.spike(v3(0.07, 0.07, 0.0), v3(0.4, 1.0, -0.6), if hell { 0.18 } else { 0.1 }, 0.035, 4);
            b.spike(v3(-0.07, 0.07, 0.0), v3(-0.4, 1.0, -0.6), if hell { 0.18 } else { 0.1 }, 0.035, 4);
            b.glow(if hell { [1.0, 0.5, 0.1] } else { [0.6, 1.0, 0.3] }, 6.0);
            b.sphere(v3(0.06, 0.04, 0.17), 0.018, 5);
            b.sphere(v3(-0.06, 0.04, 0.17), 0.018, 5);
            b.color(c(0xe8e0c8));
            for i in 0..4 {
                let x = -0.045 + i as f32 * 0.03;
                b.spike(v3(x, -0.04, 0.28), -Vec3::Y, 0.04, 0.008, 3);
            }
        });
        let jaw = self.add(|b| {
            b.color(accent);
            b.ellipsoid(v3(0.0, -0.02, 0.1), v3(0.07, 0.03, 0.12), 8, 4);
            b.color(c(0xe8e0c8));
            for i in 0..3 {
                b.spike(v3(-0.03 + i as f32 * 0.03, 0.0, 0.16), Vec3::Y, 0.035, 0.007, 3);
            }
        });
        let leg = self.add(|b| {
            b.color(skin);
            b.limb(Vec3::ZERO, v3(0.0, -0.3, -0.04), 0.06, 0.04, 6);
            b.limb(v3(0.0, -0.3, -0.04), v3(0.0, -0.55, 0.02), 0.035, 0.03, 5);
            b.color(accent);
            b.ellipsoid(v3(0.0, -0.55, 0.05), v3(0.045, 0.025, 0.07), 6, 4);
        });
        let tail = self.add(|b| {
            b.color(skin);
            b.horn(Vec3::ZERO, v3(0.0, 0.3, -1.0), Vec3::X, 0.5, 0.04, 5);
            if hell {
                b.glow([1.0, 0.4, 0.05], 4.0);
                b.sphere(v3(0.0, 0.3, -0.42), 0.05, 6);
            }
        });
        let parts = vec![
            Part { joint: qj::BODY, mesh: body, local: Mat4::IDENTITY },
            Part { joint: qj::HEAD, mesh: head, local: Mat4::IDENTITY },
            Part { joint: qj::JAW, mesh: jaw, local: Mat4::IDENTITY },
            Part { joint: qj::FL, mesh: leg, local: Mat4::IDENTITY },
            Part { joint: qj::FR, mesh: leg, local: Mat4::IDENTITY },
            Part { joint: qj::BL, mesh: leg, local: Mat4::IDENTITY },
            Part { joint: qj::BR, mesh: leg, local: Mat4::IDENTITY },
            Part { joint: qj::TAIL, mesh: tail, local: Mat4::IDENTITY },
        ];
        Skin { body: Body::Hound, parts, height: 0.95, radius: 0.45 }
    }

    fn slime(&mut self) -> Skin {
        let body = self.add(|b| {
            b.color(c(0x2a6a30));
            b.lathe(&[(0.0, 0.0), (0.42, 0.02), (0.45, 0.15), (0.38, 0.38), (0.22, 0.58), (0.0, 0.66)], 14, true);
            b.color(c(0x0a0a0a));
            b.sphere(v3(0.1, 0.45, 0.28), 0.05, 6);
            b.sphere(v3(-0.1, 0.45, 0.28), 0.05, 6);
            b.glow([0.9, 1.0, 0.3], 4.0);
            b.sphere(v3(0.1, 0.46, 0.32), 0.018, 4);
            b.sphere(v3(-0.1, 0.46, 0.32), 0.018, 4);
        });
        let core = self.add(|b| {
            b.glow([0.4, 1.0, 0.3], 2.5);
            b.rock(Vec3::ZERO, Vec3::splat(0.12), 0.4, 3, 6);
            b.color(c(0xd8d0bc));
            b.ellipsoid(v3(0.2, -0.15, 0.1), v3(0.05, 0.04, 0.05), 5, 4);
            b.limb(v3(-0.2, -0.2, -0.1), v3(-0.05, -0.25, 0.15), 0.015, 0.015, 3);
        });
        Skin {
            body: Body::Blob,
            parts: vec![Part { joint: bj::BODY, mesh: body, local: Mat4::IDENTITY }, Part { joint: bj::CORE, mesh: core, local: Mat4::IDENTITY }],
            height: 0.7,
            radius: 0.45,
        }
    }

    fn flyer(&mut self, gazer: bool) -> Skin {
        let membrane = if gazer { c(0x3a2050) } else { c(0x3a2a20) };
        let body = self.add(|b| {
            if gazer {
                b.color(c(0xd8d0d0));
                b.sphere(Vec3::ZERO, 0.32, 16);
                b.color(c(0x4a2a5a));
                b.with(Mat4::from_scale(v3(1.0, 1.0, 1.0)), |b| b.torus(v3(0.0, 0.0, 0.0), 0.322, 0.02, 20, 4));
            } else {
                b.color(c(0x3a2a20));
                b.ellipsoid(Vec3::ZERO, v3(0.12, 0.11, 0.18), 8, 6);
            }
        });
        let head = self.add(|b| {
            if gazer {
                b.glow([0.9, 0.3, 1.0], 3.0);
                b.with(tr(0.0, -0.08, 0.06) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), |b| b.disc(v3(0.0, 0.2, 0.0), 0.15, 20));
                b.color(c(0x050505));
                b.with(tr(0.0, -0.08, 0.065) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), |b| b.disc(v3(0.0, 0.205, 0.0), 0.06, 12));
                b.color(c(0x4a2a5a));
                b.with(tr(0.0, -0.08, 0.0), |b| {
                    b.spike(v3(0.0, 0.3, -0.1), v3(0.0, 1.0, -0.3), 0.2, 0.03, 4);
                    b.spike(v3(0.12, 0.26, -0.12), v3(0.4, 1.0, -0.3), 0.16, 0.025, 4);
                    b.spike(v3(-0.12, 0.26, -0.12), v3(-0.4, 1.0, -0.3), 0.16, 0.025, 4);
                });
            } else {
                b.color(c(0x3a2a20));
                b.ellipsoid(v3(0.0, 0.0, 0.03), v3(0.08, 0.07, 0.08), 8, 5);
                b.spike(v3(0.04, 0.05, 0.0), v3(0.3, 1.0, -0.2), 0.1, 0.025, 4);
                b.spike(v3(-0.04, 0.05, 0.0), v3(-0.3, 1.0, -0.2), 0.1, 0.025, 4);
                b.glow([1.0, 0.3, 0.1], 5.0);
                b.sphere(v3(0.03, 0.02, 0.09), 0.013, 4);
                b.sphere(v3(-0.03, 0.02, 0.09), 0.013, 4);
            }
        });
        let wing_poly = [Vec2::new(0.0, -0.08), Vec2::new(0.18, -0.12), Vec2::new(0.46, -0.03), Vec2::new(0.4, 0.14), Vec2::new(0.22, 0.2), Vec2::new(0.06, 0.12)];
        let tip_poly = [Vec2::new(0.0, -0.04), Vec2::new(0.35, 0.02), Vec2::new(0.42, 0.18), Vec2::new(0.2, 0.22), Vec2::new(0.0, 0.14)];
        let scale = if gazer { 1.5 } else { 1.0 };
        let mk_wing = |lib: &mut Lib, poly: &[Vec2], mirror: f32| {
            lib.add(|b| {
                b.with(Mat4::from_scale(v3(mirror * scale, scale, scale)) * Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2), |b| {
                    b.color(membrane);
                    b.extrude(poly, 0.012);
                    b.color(scale3(membrane, 0.6));
                    b.limb(v3(0.0, 0.0, 0.0), v3(poly[2].x, poly[2].y, 0.0), 0.012, 0.008, 4);
                });
            })
        };
        let wl = mk_wing(self, &wing_poly, 1.0);
        let wr = mk_wing(self, &wing_poly, -1.0);
        let tl = mk_wing(self, &tip_poly, 1.0);
        let tr_ = mk_wing(self, &tip_poly, -1.0);
        let tail = self.add(|b| {
            b.color(if gazer { c(0x4a2a5a) } else { c(0x3a2a20) });
            if gazer {
                for i in 0..3 {
                    let x = (i as f32 - 1.0) * 0.1;
                    b.horn(v3(x, -0.1, 0.1), v3(x, -1.0, -0.3), Vec3::X, 0.6, 0.035, 5);
                }
            } else {
                b.limb(Vec3::ZERO, v3(0.0, -0.05, -0.15), 0.02, 0.005, 4);
            }
        });
        let parts = vec![
            Part { joint: fj::BODY, mesh: body, local: Mat4::IDENTITY },
            Part { joint: fj::HEAD, mesh: head, local: if gazer { tr(0.0, -0.08, -0.22) } else { Mat4::IDENTITY } },
            Part { joint: fj::L_WING, mesh: wl, local: if gazer { tr(0.18, 0.05, 0.0) } else { Mat4::IDENTITY } },
            Part { joint: fj::R_WING, mesh: wr, local: if gazer { tr(-0.18, 0.05, 0.0) } else { Mat4::IDENTITY } },
            Part { joint: fj::L_TIP, mesh: tl, local: if gazer { tr(0.35, 0.05, 0.0) } else { Mat4::IDENTITY } },
            Part { joint: fj::R_TIP, mesh: tr_, local: if gazer { tr(-0.35, 0.05, 0.0) } else { Mat4::IDENTITY } },
            Part { joint: fj::TAIL, mesh: tail, local: Mat4::IDENTITY },
        ];
        Skin { body: Body::Flyer, parts, height: 1.9, radius: if gazer { 0.5 } else { 0.35 } }
    }

    /// 0 = imp, 1 = demon brute, 2 = forgemaster, 3 = Malgrath (boss).
    fn demonkin(&mut self, kind: u32) -> Skin {
        let skin = match kind {
            0 => c(0xa02a1a),
            1 => c(0x6a1a14),
            2 => c(0x2a2224),
            _ => c(0x4a0e12),
        };
        let horn = match kind {
            2 => c(0x1a1414),
            _ => c(0x2a1e18),
        };
        let armor = c(0x1c1618);
        let fire = [1.0, 0.4, 0.06];
        let pelvis = self.add(|b| {
            b.color(if kind >= 2 { armor } else { c(0x2a1a14) });
            b.with(tr(0.0, -0.2, 0.0), |b| b.lathe(&[(0.24, 0.0), (0.21, 0.22), (0.2, 0.3)], 10, false));
            if kind >= 2 {
                b.glow(fire, 2.5);
                b.torus(v3(0.0, 0.06, 0.0), 0.205, 0.02, 14, 4);
            }
        });
        let torso = self.add(|b| {
            b.color(skin);
            b.with(Mat4::from_scale(v3(1.1, 1.0, 0.8)), |b| b.lathe(&[(0.17, 0.0), (0.2, 0.15), (0.29, 0.36), (0.3, 0.44), (0.16, 0.54)], 12, true));
            // Pecs and abs.
            b.color(scale3(skin, 1.15));
            b.ellipsoid(v3(0.1, 0.36, 0.19), v3(0.1, 0.07, 0.04), 8, 5);
            b.ellipsoid(v3(-0.1, 0.36, 0.19), v3(0.1, 0.07, 0.04), 8, 5);
            for i in 0..3 {
                b.ellipsoid(v3(0.045, 0.22 - i as f32 * 0.07, 0.15), v3(0.04, 0.03, 0.03), 5, 4);
                b.ellipsoid(v3(-0.045, 0.22 - i as f32 * 0.07, 0.15), v3(0.04, 0.03, 0.03), 5, 4);
            }
            if kind >= 1 {
                b.color(armor);
                for s in [-1.0f32, 1.0] {
                    for i in 0..3 {
                        b.spike(v3(s * (0.2 + i as f32 * 0.04), 0.48, -0.02), v3(s * 0.6, 1.0, -0.3), 0.12 + kind as f32 * 0.03, 0.035, 4);
                    }
                }
            }
            if kind >= 2 {
                b.color(armor);
                b.with(Mat4::from_scale(v3(1.14, 1.0, 0.86)), |b| b.lathe(&[(0.2, 0.25), (0.3, 0.36), (0.31, 0.45), (0.2, 0.52)], 10, false));
                b.glow(fire, 5.0);
                b.sphere(v3(0.0, 0.32, 0.22), 0.07, 10);
                b.cuboid(v3(0.0, 0.2, 0.17), v3(0.012, 0.1, 0.01));
                b.cuboid(v3(0.08, 0.4, 0.2), v3(0.06, 0.008, 0.01));
                b.cuboid(v3(-0.08, 0.4, 0.2), v3(0.06, 0.008, 0.01));
            }
        });
        let head = self.add(|b| {
            b.color(skin);
            b.ellipsoid(v3(0.0, 0.14, 0.02), v3(0.12, 0.13, 0.13), 10, 7);
            b.ellipsoid(v3(0.0, 0.07, 0.09), v3(0.09, 0.06, 0.07), 8, 5);
            b.color(c(0x0a0606));
            b.cuboid(v3(0.0, 0.05, 0.15), v3(0.06, 0.012, 0.02));
            b.color(c(0xe8e0c8));
            b.spike(v3(0.04, 0.045, 0.15), -Vec3::Y, 0.04, 0.012, 3);
            b.spike(v3(-0.04, 0.045, 0.15), -Vec3::Y, 0.04, 0.012, 3);
            b.glow(if kind == 3 { [1.0, 0.75, 0.2] } else { [1.0, 0.6, 0.1] }, 7.0);
            b.ellipsoid(v3(0.05, 0.16, 0.115), v3(0.025, 0.012, 0.01), 5, 3);
            b.ellipsoid(v3(-0.05, 0.16, 0.115), v3(0.025, 0.012, 0.01), 5, 3);
            b.color(horn);
            let (hl, hr) = match kind {
                0 => (0.16, 0.035),
                1 => (0.35, 0.06),
                2 => (0.3, 0.05),
                _ => (0.55, 0.075),
            };
            for s in [-1.0f32, 1.0] {
                b.horn(v3(s * 0.09, 0.24, 0.0), v3(s * 0.7, 0.8, -0.1), v3(0.0, 0.0, s), hl, hr, 6);
                if kind == 3 {
                    b.horn(v3(s * 0.1, 0.2, -0.05), v3(s * 1.0, 0.1, -0.5), v3(0.0, s, 0.0), hl * 0.7, hr * 0.8, 6);
                }
            }
            if kind == 2 {
                b.color(armor);
                b.lathe(&[(0.135, 0.08), (0.14, 0.2), (0.1, 0.29), (0.0, 0.31)], 10, false);
                b.glow(fire, 6.0);
                b.cuboid(v3(0.0, 0.16, 0.135), v3(0.08, 0.01, 0.01));
            }
            if kind == 3 {
                b.color(c(0xd9a83a));
                b.with(tr(0.0, 0.26, 0.0), |b| b.lathe(&[(0.12, 0.0), (0.13, 0.05)], 14, false));
                for i in 0..8 {
                    let a = i as f32 / 8.0 * std::f32::consts::TAU;
                    b.spike(v3(a.cos() * 0.125, 0.31, a.sin() * 0.125), v3(a.cos() * 0.3, 1.0, a.sin() * 0.3), if i % 2 == 0 { 0.16 } else { 0.09 }, 0.022, 4);
                }
                b.glow([1.0, 0.2, 0.1], 5.0);
                b.sphere(v3(0.0, 0.29, 0.13), 0.025, 6);
            }
        });
        let bulk = match kind {
            0 => 1.0,
            1 => 1.35,
            _ => 1.25,
        };
        let uarm = self.add(|b| {
            b.color(skin);
            b.ellipsoid(v3(0.02, -0.02, 0.0), v3(0.1, 0.09, 0.1) * bulk, 8, 6);
            b.limb(Vec3::ZERO, v3(0.0, -0.3, 0.0), 0.07 * bulk, 0.06 * bulk, 8);
            if kind >= 2 {
                b.color(armor);
                b.ellipsoid(v3(0.04, 0.0, 0.0), v3(0.15, 0.11, 0.14), 8, 6);
                b.spike(v3(0.1, 0.06, 0.0), v3(0.6, 1.0, 0.0), 0.15, 0.035, 4);
            }
        });
        let farm = self.add(|b| {
            b.color(skin);
            b.limb(Vec3::ZERO, v3(0.0, -0.26, 0.0), 0.06 * bulk, 0.055 * bulk, 8);
            b.color(scale3(skin, 0.8));
            b.cuboid(v3(0.0, -0.3, 0.02), v3(0.05, 0.05, 0.05) * bulk);
            b.color(horn);
            for i in 0..3 {
                b.spike(v3(-0.03 + i as f32 * 0.03, -0.34, 0.05), v3(0.0, -1.0, 0.6), 0.07, 0.012, 3);
            }
            if kind >= 2 {
                b.color(armor);
                b.limb(v3(0.0, -0.05, 0.0), v3(0.0, -0.24, 0.0), 0.075, 0.07, 8);
                b.glow(fire, 3.0);
                b.torus(v3(0.0, -0.22, 0.0), 0.072, 0.008, 10, 3);
            }
        });
        let thigh = self.add(|b| {
            b.color(skin);
            b.limb(Vec3::ZERO, v3(0.0, -0.45, 0.02), 0.09 * bulk, 0.065 * bulk, 8);
        });
        let shin = self.add(|b| {
            b.color(skin);
            // Digitigrade-ish shin with a hoof.
            b.limb(Vec3::ZERO, v3(0.0, -0.25, -0.06), 0.065 * bulk, 0.05 * bulk, 7);
            b.limb(v3(0.0, -0.25, -0.06), v3(0.0, -0.42, 0.0), 0.05 * bulk, 0.045 * bulk, 7);
            b.color(horn);
            b.cylinder(v3(0.0, -0.46, 0.03), 0.06 * bulk, 0.05 * bulk, 0.06, 6);
        });
        let tail = self.add(|b| {
            b.color(skin);
            b.horn(Vec3::ZERO, v3(0.0, -0.5, -1.0), Vec3::X, 0.6 + kind as f32 * 0.1, 0.035 + kind as f32 * 0.01, 6);
            b.color(horn);
            b.spike(v3(0.0, -0.25, -0.55 - kind as f32 * 0.08), v3(0.0, 0.2, -1.0), 0.1, 0.04, 4);
        });
        let mut extras = vec![(hj::TAIL, tail, Mat4::IDENTITY)];
        if kind == 0 || kind == 3 {
            let span = if kind == 3 { 1.0 } else { 0.4 };
            let wings = self.add(|b| {
                for s in [-1.0f32, 1.0] {
                    b.with(Mat4::from_scale(v3(s, 1.0, 1.0)), |b| {
                        b.with(tr(0.1, 0.0, 0.0) * Mat4::from_rotation_y(-0.45) * Mat4::from_rotation_z(0.35), |b| {
                            b.color(if kind == 3 { c(0x2a0a0e) } else { c(0x5a1a10) });
                            let pts = [
                                Vec2::new(0.0, 0.0),
                                Vec2::new(0.3 * span, 0.25 * span),
                                Vec2::new(0.9 * span, 0.45 * span),
                                Vec2::new(0.85 * span, -0.05 * span),
                                Vec2::new(0.6 * span, -0.35 * span),
                                Vec2::new(0.3 * span, -0.5 * span),
                                Vec2::new(0.05 * span, -0.3 * span),
                            ];
                            b.extrude(&pts, 0.015);
                            b.color(horn);
                            for k in 1..6 {
                                b.limb(Vec3::ZERO, v3(pts[k].x, pts[k].y, 0.0), 0.012 * span.max(0.6) * 1.5, 0.006, 4);
                            }
                        });
                    });
                }
            });
            extras.push((hj::BACK, wings, tr(0.0, -0.1, 0.0)));
        }
        match kind {
            0 => {
                let orb = self.add(|b| {
                    b.glow(fire, 5.0);
                    b.sphere(v3(0.0, -0.06, 0.04), 0.06, 8);
                });
                extras.push((hj::L_HAND, orb, Mat4::IDENTITY));
            }
            2 => {
                let hammer = self.add(|b| {
                    b.with(Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), |b| {
                        b.color(c(0x3a2a20));
                        b.cylinder(v3(0.0, -0.2, 0.0), 0.035, 0.035, 1.1, 6);
                        b.color(armor);
                        b.bevel_box(v3(0.0, 0.95, 0.0), v3(0.28, 0.16, 0.16), 0.04);
                        b.glow(fire, 4.0);
                        b.cuboid(v3(0.0, 0.95, 0.0), v3(0.29, 0.03, 0.165));
                    });
                });
                extras.push((hj::R_HAND, hammer, Mat4::IDENTITY));
            }
            3 => {
                let sword = self.add(|b| {
                    b.with(Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2) * tr(0.0, -0.1, 0.0), |b| {
                        b.color(c(0x1a1214));
                        b.blade(v3(0.0, 0.25, 0.0), 1.3, 0.2, 0.04);
                        b.glow([1.0, 0.35, 0.05], 5.0);
                        b.blade(v3(0.0, 0.3, 0.0), 1.2, 0.08, 0.045);
                        b.color(c(0xd9a83a));
                        b.with(tr(0.0, 0.24, 0.0), |b| {
                            b.horn(Vec3::ZERO, v3(1.0, 0.4, 0.0), Vec3::Z, 0.25, 0.03, 4);
                            b.horn(Vec3::ZERO, v3(-1.0, 0.4, 0.0), -Vec3::Z, 0.25, 0.03, 4);
                        });
                        b.color(c(0x2a1a14));
                        b.cylinder(v3(0.0, -0.06, 0.0), 0.03, 0.03, 0.3, 6);
                        b.glow([1.0, 0.2, 0.1], 4.0);
                        b.sphere(v3(0.0, -0.08, 0.0), 0.05, 6);
                    });
                });
                extras.push((hj::R_HAND, sword, Mat4::IDENTITY));
            }
            _ => {}
        }
        let (h, r) = match kind {
            0 => (1.8, 0.34),
            1 => (1.95, 0.45),
            2 => (2.0, 0.45),
            _ => (2.2, 0.5),
        };
        self.humanoid(pelvis, torso, head, uarm, farm, Some((thigh, shin)), extras, h, r)
    }

    fn wraith(&mut self) -> Skin {
        let robe = c(0x241a30);
        let glow = [0.4, 0.9, 1.0];
        let pelvis = self.add(|b| {
            b.color(robe);
            let n = 12;
            // Tattered robe skirt: jagged hem.
            for s in 0..n {
                let a0 = s as f32 / n as f32 * std::f32::consts::TAU;
                let a1 = (s + 1) as f32 / n as f32 * std::f32::consts::TAU;
                let d0 = v3(a0.cos(), 0.0, -a0.sin());
                let d1 = v3(a1.cos(), 0.0, -a1.sin());
                let hem0 = -0.95 + hashf(s as u32) * 0.25;
                let hem1 = -0.95 + hashf(((s + 1) % n) as u32) * 0.25;
                b.quad(d0 * 0.2 + Vec3::Y * 0.1, d0 * 0.34 + Vec3::Y * hem0, d1 * 0.34 + Vec3::Y * hem1, d1 * 0.2 + Vec3::Y * 0.1);
            }
            b.glow(glow, 1.5);
            b.torus(v3(0.0, 0.02, 0.0), 0.21, 0.012, 14, 3);
        });
        let torso = self.add(|b| {
            b.color(robe);
            b.with(Mat4::from_scale(v3(1.0, 1.0, 0.8)), |b| b.lathe(&[(0.2, 0.0), (0.22, 0.25), (0.25, 0.42), (0.14, 0.55)], 10, false));
            b.color(c(0xb8b0a0));
            for i in 0..3 {
                b.with(tr(0.0, 0.2 + i as f32 * 0.08, 0.04) * Mat4::from_scale(v3(1.0, 1.0, 0.6)), |b| b.torus(Vec3::ZERO, 0.12, 0.012, 10, 3));
            }
            b.glow(glow, 3.0);
            b.sphere(v3(0.0, 0.3, 0.12), 0.05, 8);
        });
        let head = self.add(|b| {
            b.color(robe);
            b.with(tr(0.0, -0.02, -0.02), |b| b.lathe(&[(0.17, 0.0), (0.18, 0.15), (0.14, 0.3), (0.0, 0.4)], 10, false));
            b.color(c(0x020204));
            b.ellipsoid(v3(0.0, 0.14, 0.09), v3(0.11, 0.12, 0.08), 8, 6);
            b.glow(glow, 8.0);
            b.sphere(v3(0.045, 0.16, 0.15), 0.018, 5);
            b.sphere(v3(-0.045, 0.16, 0.15), 0.018, 5);
        });
        let uarm = self.add(|b| {
            b.color(robe);
            b.lathe(&[(0.07, 0.0), (0.09, -0.3)].map(|(r, y)| (r, y)), 8, false);
            b.with(Mat4::from_rotation_x(std::f32::consts::PI), |b| b.lathe(&[(0.07, 0.0), (0.1, 0.3)], 8, false));
        });
        let farm = self.add(|b| {
            b.color(robe);
            b.with(Mat4::from_rotation_x(std::f32::consts::PI), |b| b.lathe(&[(0.08, 0.0), (0.11, 0.2)], 8, false));
            b.color(c(0xb8b0a0));
            b.limb(v3(0.0, -0.18, 0.0), v3(0.0, -0.32, 0.02), 0.02, 0.015, 4);
            for i in 0..3 {
                b.limb(v3(-0.02 + i as f32 * 0.02, -0.32, 0.02), v3(-0.03 + i as f32 * 0.03, -0.4, 0.05), 0.007, 0.004, 3);
            }
        });
        let scythe = self.add(|b| {
            b.color(c(0x2a2030));
            b.with(Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2 - 1.2), |b| {
                b.cylinder(v3(0.0, -0.8, 0.0), 0.025, 0.025, 1.9, 6);
                b.glow(glow, 2.5);
                b.with(tr(0.0, 1.05, 0.0), |b| {
                    b.extrude(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, 0.08), Vec2::new(-0.35, 0.05), Vec2::new(-0.7, -0.15), Vec2::new(-0.4, -0.02)], 0.015);
                });
            });
        });
        self.humanoid(pelvis, torso, head, uarm, farm, None, vec![(hj::R_HAND, scythe, Mat4::IDENTITY)], 1.9, 0.38)
    }

    fn void_knight(&mut self) -> Skin {
        let plate = c(0x1e1a26);
        let trim = [0.3, 0.8, 1.0];
        let pelvis = self.add(|b| {
            b.color(plate);
            b.with(tr(0.0, -0.22, 0.0), |b| b.lathe(&[(0.26, 0.0), (0.21, 0.24), (0.2, 0.3)], 8, false));
            b.glow(trim, 2.0);
            b.torus(v3(0.0, -0.2, 0.0), 0.258, 0.01, 12, 3);
        });
        let torso = self.add(|b| {
            b.color(plate);
            b.with(Mat4::from_scale(v3(1.05, 1.0, 0.75)), |b| b.lathe(&[(0.19, 0.0), (0.22, 0.14), (0.28, 0.32), (0.29, 0.42), (0.17, 0.53)], 8, false));
            b.glow(trim, 3.0);
            b.cuboid(v3(0.0, 0.3, 0.215), v3(0.012, 0.14, 0.01));
            b.cuboid(v3(0.0, 0.34, 0.21), v3(0.12, 0.01, 0.01));
            b.color(plate);
            for s in [-1.0f32, 1.0] {
                b.spike(v3(s * 0.22, 0.5, 0.0), v3(s * 0.3, 1.0, -0.2), 0.18, 0.05, 4);
            }
        });
        let head = self.add(|b| {
            b.color(plate);
            b.lathe(&[(0.11, 0.0), (0.14, 0.08), (0.14, 0.22), (0.08, 0.32), (0.0, 0.42)], 8, false);
            b.glow(trim, 8.0);
            b.cuboid(v3(0.0, 0.17, 0.13), v3(0.08, 0.012, 0.02));
            b.color(plate);
            b.spike(v3(0.1, 0.24, 0.0), v3(0.6, 1.0, -0.3), 0.18, 0.03, 4);
            b.spike(v3(-0.1, 0.24, 0.0), v3(-0.6, 1.0, -0.3), 0.18, 0.03, 4);
        });
        let uarm = self.add(|b| {
            b.color(plate);
            b.limb(Vec3::ZERO, v3(0.0, -0.3, 0.0), 0.07, 0.06, 6);
            b.ellipsoid(v3(0.04, 0.0, 0.0), v3(0.15, 0.11, 0.14), 6, 5);
            b.glow(trim, 2.0);
            b.torus(v3(0.04, -0.06, 0.0), 0.13, 0.01, 10, 3);
        });
        let farm = self.add(|b| {
            b.color(plate);
            b.limb(Vec3::ZERO, v3(0.0, -0.26, 0.0), 0.06, 0.065, 6);
            b.cuboid(v3(0.0, -0.3, 0.02), v3(0.05, 0.05, 0.05));
        });
        let thigh = self.add(|b| {
            b.color(plate);
            b.limb(Vec3::ZERO, v3(0.0, -0.45, 0.0), 0.09, 0.075, 6);
            b.glow(trim, 2.0);
            b.sphere(v3(0.0, -0.45, 0.06), 0.03, 5);
        });
        let shin = self.add(|b| {
            b.color(plate);
            b.limb(Vec3::ZERO, v3(0.0, -0.4, 0.0), 0.07, 0.06, 6);
            b.bevel_box(v3(0.0, -0.43, 0.05), v3(0.065, 0.04, 0.13), 0.02);
        });
        let sword = self.add(|b| {
            b.with(Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2) * tr(0.0, -0.08, 0.0), |b| {
                b.color(c(0x14121a));
                b.blade(v3(0.0, 0.2, 0.0), 1.05, 0.12, 0.03);
                b.glow(trim, 4.0);
                b.cuboid(v3(0.0, 0.55, 0.0), v3(0.008, 0.32, 0.017));
                b.color(plate);
                b.cuboid(v3(0.0, 0.19, 0.0), v3(0.17, 0.03, 0.035));
                b.cylinder(v3(0.0, -0.02, 0.0), 0.025, 0.025, 0.21, 6);
            });
        });
        self.humanoid(pelvis, torso, head, uarm, farm, Some((thigh, shin)), vec![(hj::R_HAND, sword, Mat4::IDENTITY)], 1.95, 0.42)
    }
}

fn stairs(b: &mut MeshBuilder, step: [f32; 3], side: [f32; 3], glow: [f32; 3]) {
    // A stairwell inside one 2 x 2 tile descending toward +Z.
    let n = 8;
    for i in 0..n {
        let y = -(i as f32 + 1.0) * 0.32;
        let z0 = -1.0 + i as f32 * 0.25;
        let k = 0.85 + hashf(i as u32) * 0.3;
        b.color(scale3(step, k));
        b.bevel_box(v3(0.0, y + 0.08, z0 + 0.125), v3(0.8, 0.08 + 0.0, 0.125), 0.02);
        b.color(side);
        b.cuboid(v3(0.0, y - 0.6, z0 + 0.125), v3(0.8, 0.6, 0.125));
    }
    b.color(side);
    for s in [-1.0f32, 1.0] {
        b.cuboid(v3(s * 0.9, -1.6, 0.0), v3(0.1, 1.6, 1.0));
    }
    b.cuboid(v3(0.0, -1.6, -0.98), v3(0.9, 1.6, 0.02));
    b.color(scale3(step, 0.9));
    for s in [-1.0f32, 1.0] {
        b.bevel_box(v3(s * 0.9, 0.08, 0.0), v3(0.12, 0.08, 1.0), 0.03);
    }
    b.bevel_box(v3(0.0, 0.08, -0.92), v3(1.0, 0.08, 0.1), 0.03);
    b.glow(glow, 3.0);
    b.cuboid(v3(0.0, -2.75, 0.95), v3(0.75, 0.25, 0.05));
}

fn arch(b: &mut MeshBuilder, stone: [f32; 3], glow: [f32; 3]) {
    // Gate over the down-stairs (spans the tile along X).
    b.color(stone);
    for s in [-1.0f32, 1.0] {
        b.bevel_box(v3(s * 0.95, 1.2, 0.0), v3(0.16, 1.2, 0.2), 0.03);
    }
    let seg = 9;
    for i in 0..seg {
        let a0 = i as f32 / seg as f32 * std::f32::consts::PI;
        let a1 = (i + 1) as f32 / seg as f32 * std::f32::consts::PI;
        let p0 = v3(a0.cos() * 0.95, 2.4 + a0.sin() * 0.55, 0.0);
        let p1 = v3(a1.cos() * 0.95, 2.4 + a1.sin() * 0.55, 0.0);
        let mid = (p0 + p1) * 0.5;
        let d = p1 - p0;
        b.with(Mat4::from_rotation_translation(Quat::from_rotation_z(d.y.atan2(d.x)), mid), |b| b.cuboid(Vec3::ZERO, v3(d.length() / 2.0 + 0.02, 0.15, 0.2)));
    }
    b.glow(glow, 4.0);
    b.sphere(v3(0.0, 2.98, 0.18), 0.09, 8);
    for s in [-1.0f32, 1.0] {
        b.cuboid(v3(s * 0.95, 1.2, 0.205), v3(0.02, 0.8, 0.005));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_builds_with_valid_geometry() {
        let lib = Lib::build();
        assert_eq!(lib.skins.len(), SKIN_COUNT);
        let mut tris = 0;
        for (i, m) in lib.meshes.iter().enumerate() {
            assert!(!m.indices.is_empty(), "mesh {i} is empty");
            assert!(m.indices.iter().all(|&ix| (ix as usize) < m.vertices.len()), "mesh {i} has bad indices");
            assert!(m.vertices.iter().all(|v| v.pos.iter().chain(v.normal.iter()).all(|f| f.is_finite())), "mesh {i} has NaN");
            tris += m.indices.len() / 3;
        }
        assert!(tris > 10_000);
    }
}
