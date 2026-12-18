//! Dungeon generation (rooms and corridors, cellular caves, floating islands),
//! tile queries, collision, line of sight and the monster flow field.

use std::collections::VecDeque;

use glam::{Vec2, Vec3};

use super::monsters::MonsterKind;
use super::rng::Rng;

pub const TILE: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    /// Solid rock never seen.
    Void,
    Wall,
    Floor,
    /// A chasm: walk around it, look down into it.
    Pit,
    Lava,
    Water,
    StairsDown,
}

impl Tile {
    pub fn walkable(self) -> bool {
        matches!(self, Tile::Floor | Tile::StairsDown)
    }
    pub fn blocks_sight(self) -> bool {
        matches!(self, Tile::Wall | Tile::Void)
    }
    pub fn blocks_projectiles(self) -> bool {
        self.blocks_sight()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Crypt,
    Caverns,
    Hellforge,
    Abyss,
}

impl Theme {
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn from_depth(d: usize) -> Theme {
        [Theme::Crypt, Theme::Caverns, Theme::Hellforge, Theme::Abyss][d.min(3)]
    }
    pub fn name(self) -> &'static str {
        match self {
            Theme::Crypt => "The Forsaken Crypt",
            Theme::Caverns => "The Weeping Caverns",
            Theme::Hellforge => "The Hellforge",
            Theme::Abyss => "The Abyss",
        }
    }
    pub fn subtitle(self) -> &'static str {
        match self {
            Theme::Crypt => "Level 1 — where the old kings refuse to rest",
            Theme::Caverns => "Level 2 — something breeds in the dark below",
            Theme::Hellforge => "Level 3 — the furnaces that arm the legions",
            Theme::Abyss => "Level 4 — the throne of Malgrath, the Hollow King",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropKind {
    Torch,
    Brazier,
    Pillar,
    Barrel,
    Crate,
    Chest,
    Urn,
    Bones,
    Candles,
    Sarcophagus,
    Banner,
    Mushrooms,
    Crystal,
    Anvil,
    Cage,
    Shrine,
    Statue,
    Rubble,
    Stalagmite,
    Spire,
    ChainPost,
    Arch,
}

impl PropKind {
    pub fn solid_radius(self) -> f32 {
        match self {
            PropKind::Pillar => 0.55,
            PropKind::Brazier => 0.4,
            PropKind::Barrel | PropKind::Urn => 0.38,
            PropKind::Crate => 0.45,
            PropKind::Chest => 0.5,
            PropKind::Sarcophagus => 0.7,
            PropKind::Anvil => 0.35,
            PropKind::Cage => 0.5,
            PropKind::Shrine => 0.6,
            PropKind::Statue => 0.5,
            PropKind::Stalagmite => 0.5,
            PropKind::Spire => 0.45,
            PropKind::Crystal => 0.35,
            _ => 0.0,
        }
    }
    pub fn breakable(self) -> bool {
        matches!(self, PropKind::Barrel | PropKind::Crate | PropKind::Urn)
    }
}

#[derive(Clone, Debug)]
pub struct Prop {
    pub kind: PropKind,
    pub pos: Vec3,
    pub yaw: f32,
    pub scale: f32,
    /// Chest lid opening / shrine used progress.
    pub state: f32,
    pub alive: bool,
    pub used: bool,
    pub light: Option<PropLight>,
    pub seed: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct PropLight {
    pub offset: Vec3,
    pub color: [f32; 3],
    pub radius: f32,
    pub intensity: f32,
    pub flicker: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Room {
    pub fn centre(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
    fn overlaps(&self, o: &Room, margin: i32) -> bool {
        self.x - margin < o.x + o.w && o.x - margin < self.x + self.w && self.y - margin < o.y + o.h && o.y - margin < self.y + self.h
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Spawn {
    pub pos: Vec3,
    pub kind: MonsterKind,
    pub champion: bool,
}

pub struct Level {
    pub theme: Theme,
    pub depth: usize,
    pub w: i32,
    pub h: i32,
    pub tiles: Vec<Tile>,
    pub variant: Vec<u8>,
    pub rooms: Vec<Room>,
    pub start: Vec3,
    pub stairs: Option<(i32, i32)>,
    pub props: Vec<Prop>,
    pub spawns: Vec<Spawn>,
    pub explored: Vec<f32>,
    pub boss_room: Option<Room>,
    pub lava_lights: Vec<Vec3>,
    pub floaters: Vec<(Vec3, f32, f32)>,
    /// Walking distance from the start (u16::MAX = unreachable).
    pub reach: Vec<u16>,
}

pub fn world_of(x: i32, y: i32) -> Vec3 {
    Vec3::new((x as f32 + 0.5) * TILE, 0.0, (y as f32 + 0.5) * TILE)
}

pub fn tile_of(p: Vec3) -> (i32, i32) {
    ((p.x / TILE).floor() as i32, (p.z / TILE).floor() as i32)
}

const DIRS4: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const DIRS8: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];

impl Level {
    pub fn tile(&self, x: i32, y: i32) -> Tile {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return Tile::Void;
        }
        self.tiles[(y * self.w + x) as usize]
    }

    fn set(&mut self, x: i32, y: i32, t: Tile) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.tiles[(y * self.w + x) as usize] = t;
        }
    }

    pub fn tile_at(&self, p: Vec3) -> Tile {
        let (x, y) = tile_of(p);
        self.tile(x, y)
    }

    pub fn walkable_at(&self, p: Vec3) -> bool {
        self.tile_at(p).walkable()
    }

    pub fn idx(&self, x: i32, y: i32) -> usize {
        (y * self.w + x) as usize
    }

    pub fn generate(depth: usize, seed: u64) -> Level {
        let theme = Theme::from_depth(depth);
        let mut rng = Rng::new(seed.wrapping_mul(31).wrapping_add(depth as u64 * 7919));
        let (w, h) = match theme {
            Theme::Caverns => (58, 58),
            Theme::Abyss => (62, 62),
            _ => (56, 56),
        };
        let mut lv = Level {
            theme,
            depth,
            w,
            h,
            tiles: vec![Tile::Void; (w * h) as usize],
            variant: (0..w * h).map(|_| rng.int(0, 255) as u8).collect(),
            rooms: Vec::new(),
            start: Vec3::ZERO,
            stairs: None,
            props: Vec::new(),
            spawns: Vec::new(),
            explored: vec![0.0; (w * h) as usize],
            boss_room: None,
            lava_lights: Vec::new(),
            floaters: Vec::new(),
            reach: Vec::new(),
        };
        match theme {
            Theme::Caverns => lv.gen_caves(&mut rng),
            _ => lv.gen_rooms(&mut rng),
        }
        lv.finish_walls();
        match theme {
            Theme::Crypt => lv.add_pits(&mut rng, 3),
            Theme::Caverns => lv.add_water(&mut rng),
            Theme::Hellforge => lv.add_lava(&mut rng),
            Theme::Abyss => {}
        }
        lv.place_stairs();
        lv.reach = lv.bfs(tile_of(lv.start));
        lv.decorate(&mut rng);
        lv.populate(&mut rng);
        lv
    }

    fn carve_room(&mut self, r: &Room, circular: bool) {
        let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                if circular {
                    let dx = (x as f32 + 0.5 - cx) / (r.w as f32 / 2.0);
                    let dy = (y as f32 + 0.5 - cy) / (r.h as f32 / 2.0);
                    if dx * dx + dy * dy > 1.0 {
                        continue;
                    }
                }
                self.set(x, y, Tile::Floor);
            }
        }
    }

    fn carve_corridor(&mut self, a: (i32, i32), b: (i32, i32), width: i32, rng: &mut Rng) {
        let horizontal_first = rng.chance(0.5);
        let mut p = a;
        let carve = |lv: &mut Level, x: i32, y: i32| {
            for dy in 0..width {
                for dx in 0..width {
                    lv.set(x + dx, y + dy, Tile::Floor);
                }
            }
        };
        let step = |lv: &mut Level, p: &mut (i32, i32), axis_x: bool, to: i32| {
            while (if axis_x { p.0 } else { p.1 }) != to {
                carve(lv, p.0, p.1);
                if axis_x {
                    p.0 += (to - p.0).signum();
                } else {
                    p.1 += (to - p.1).signum();
                }
            }
            carve(lv, p.0, p.1);
        };
        if horizontal_first {
            step(self, &mut p, true, b.0);
            step(self, &mut p, false, b.1);
        } else {
            step(self, &mut p, false, b.1);
            step(self, &mut p, true, b.0);
        }
    }

    fn gen_rooms(&mut self, rng: &mut Rng) {
        let abyss = self.theme == Theme::Abyss;
        let mut rooms: Vec<Room> = Vec::new();
        // Fixed start room in one corner; for the abyss the boss arena goes in the far one.
        rooms.push(Room { x: 3, y: 3, w: 7, h: 7 });
        if abyss {
            let br = Room { x: self.w - 22, y: self.h - 22, w: 18, h: 18 };
            self.boss_room = Some(br);
            rooms.push(br);
        }
        let target = if abyss { 12 } else { 15 };
        let mut tries = 0;
        while rooms.len() < target && tries < 2000 {
            tries += 1;
            let rw = rng.int(5, 11);
            let rh = rng.int(5, 11);
            let r = Room { x: rng.int(2, self.w - rw - 2), y: rng.int(2, self.h - rh - 2), w: rw, h: rh };
            if rooms.iter().all(|o| !r.overlaps(o, if abyss { 4 } else { 3 })) {
                rooms.push(r);
            }
        }
        for (i, r) in rooms.iter().enumerate() {
            let circular = (abyss && (i == 1 || rng.chance(0.4))) || (!abyss && rng.chance(0.15) && r.w >= 7 && r.h >= 7);
            self.carve_room(r, circular);
        }
        // Prim's MST over room centres, plus a few loops.
        let n = rooms.len();
        let mut in_tree = vec![false; n];
        in_tree[0] = true;
        let mut edges = Vec::new();
        for _ in 1..n {
            let mut best = (f32::MAX, 0, 0);
            for i in 0..n {
                if !in_tree[i] {
                    continue;
                }
                for j in 0..n {
                    if in_tree[j] {
                        continue;
                    }
                    // The boss arena is only reachable from one room.
                    if abyss && (j == 1 || i == 1) && edges.iter().any(|&(a, b)| a == 1 || b == 1) {
                        continue;
                    }
                    let (ax, ay) = rooms[i].centre();
                    let (bx, by) = rooms[j].centre();
                    let d = ((ax - bx).pow(2) + (ay - by).pow(2)) as f32;
                    if d < best.0 {
                        best = (d, i, j);
                    }
                }
            }
            if best.0 == f32::MAX {
                break;
            }
            in_tree[best.2] = true;
            edges.push((best.1, best.2));
        }
        for _ in 0..3 {
            let i = rng.int(0, n as i32) as usize;
            let j = rng.int(0, n as i32) as usize;
            if i != j && !(abyss && (i == 1 || j == 1)) {
                edges.push((i, j));
            }
        }
        for (i, j) in edges {
            let width = if abyss { if rng.chance(0.5) { 1 } else { 2 } } else { 2 };
            self.carve_corridor(rooms[i].centre(), rooms[j].centre(), width, rng);
        }
        self.start = world_of(rooms[0].centre().0, rooms[0].centre().1);
        self.rooms = rooms;
    }

    fn gen_caves(&mut self, rng: &mut Rng) {
        let (w, h) = (self.w, self.h);
        let mut solid: Vec<bool> = (0..w * h).map(|i| {
            let (x, y) = (i % w, i / w);
            x < 2 || y < 2 || x >= w - 2 || y >= h - 2 || rng.chance(0.45)
        }).collect();
        for _ in 0..5 {
            let mut next = solid.clone();
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    let mut n = 0;
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            if (dx != 0 || dy != 0) && solid[((y + dy) * w + x + dx) as usize] {
                                n += 1;
                            }
                        }
                    }
                    next[(y * w + x) as usize] = n >= 5 || (n == 0 && rng.chance(0.1));
                }
            }
            solid = next;
        }
        for i in 0..(w * h) as usize {
            self.tiles[i] = if solid[i] { Tile::Void } else { Tile::Floor };
        }
        // Keep the largest connected region.
        let mut label = vec![-1i32; (w * h) as usize];
        let mut best = (0usize, -1i32);
        let mut lbl = 0;
        for i in 0..(w * h) as usize {
            if self.tiles[i] != Tile::Floor || label[i] >= 0 {
                continue;
            }
            let mut q = VecDeque::from([i]);
            label[i] = lbl;
            let mut count = 0;
            while let Some(c) = q.pop_front() {
                count += 1;
                let (x, y) = ((c as i32) % w, (c as i32) / w);
                for (dx, dy) in DIRS4 {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        continue;
                    }
                    let ni = (ny * w + nx) as usize;
                    if self.tiles[ni] == Tile::Floor && label[ni] < 0 {
                        label[ni] = lbl;
                        q.push_back(ni);
                    }
                }
            }
            if count > best.0 {
                best = (count, lbl);
            }
            lbl += 1;
        }
        for i in 0..(w * h) as usize {
            if self.tiles[i] == Tile::Floor && label[i] != best.1 {
                self.tiles[i] = Tile::Void;
            }
        }
        // Start: the floor tile with open space nearest the top-left corner.
        let mut start = (w / 2, h / 2);
        let mut best_d = i32::MAX;
        for y in 0..h {
            for x in 0..w {
                if self.open_area(x, y, 1) && x + y < best_d {
                    best_d = x + y;
                    start = (x, y);
                }
            }
        }
        self.start = world_of(start.0, start.1);
        // Pseudo-rooms: well-spaced open spots, used for spawns and decoration.
        let mut rooms: Vec<Room> = vec![Room { x: start.0 - 2, y: start.1 - 2, w: 5, h: 5 }];
        for _ in 0..3000 {
            let x = rng.int(3, w - 3);
            let y = rng.int(3, h - 3);
            if !self.open_area(x, y, 1) {
                continue;
            }
            if rooms.iter().all(|r| {
                let (cx, cy) = r.centre();
                (cx - x).pow(2) + (cy - y).pow(2) > 64
            }) {
                rooms.push(Room { x: x - 2, y: y - 2, w: 5, h: 5 });
            }
        }
        self.rooms = rooms;
    }

    fn open_area(&self, x: i32, y: i32, r: i32) -> bool {
        (-r..=r).all(|dy| (-r..=r).all(|dx| self.tile(x + dx, y + dy) == Tile::Floor))
    }

    fn finish_walls(&mut self) {
        let abyss = self.theme == Theme::Abyss;
        let snapshot = self.tiles.clone();
        for y in 0..self.h {
            for x in 0..self.w {
                if snapshot[(y * self.w + x) as usize] != Tile::Void {
                    continue;
                }
                let near_floor = DIRS8.iter().any(|(dx, dy)| {
                    let (nx, ny) = (x + dx, y + dy);
                    nx >= 0 && ny >= 0 && nx < self.w && ny < self.h && snapshot[(ny * self.w + nx) as usize] == Tile::Floor
                });
                if abyss {
                    self.set(x, y, Tile::Pit);
                } else if near_floor {
                    self.set(x, y, Tile::Wall);
                }
            }
        }
        if abyss {
            // Ruined wall stubs on some island edges.
            for i in 0..self.tiles.len() {
                let (x, y) = (i as i32 % self.w, i as i32 / self.w);
                if self.tiles[i] == Tile::Pit && (self.variant[i] as u32) < 18 {
                    let n = DIRS4.iter().filter(|(dx, dy)| self.tile(x + dx, y + dy) == Tile::Floor).count();
                    let in_boss = self.boss_room.is_some_and(|r| x >= r.x - 1 && y >= r.y - 1 && x <= r.x + r.w && y <= r.y + r.h);
                    if n == 1 && !in_boss {
                        self.set(x, y, Tile::Wall);
                    }
                }
            }
        }
    }

    /// Breadth-first walking distance from a tile (u16::MAX = unreachable).
    pub fn bfs(&self, from: (i32, i32)) -> Vec<u16> {
        let mut d = vec![u16::MAX; self.tiles.len()];
        if !self.tile(from.0, from.1).walkable() {
            return d;
        }
        let mut q = VecDeque::new();
        d[self.idx(from.0, from.1)] = 0;
        q.push_back(from);
        while let Some((x, y)) = q.pop_front() {
            let cd = d[self.idx(x, y)];
            for (dx, dy) in DIRS4 {
                let (nx, ny) = (x + dx, y + dy);
                if self.tile(nx, ny).walkable() {
                    let ni = self.idx(nx, ny);
                    if d[ni] == u16::MAX {
                        d[ni] = cd + 1;
                        q.push_back((nx, ny));
                    }
                }
            }
        }
        d
    }

    fn connected_all(&self) -> bool {
        let s = tile_of(self.start);
        let d = self.bfs(s);
        self.rooms.iter().all(|r| {
            let (cx, cy) = r.centre();
            // Any walkable tile in the room counts.
            (r.y..r.y + r.h).any(|y| (r.x..r.x + r.w).any(|x| self.tile(x, y).walkable() && d[self.idx(x, y)] != u16::MAX)) || !self.tile(cx, cy).walkable()
        }) && self.stairs.is_none_or(|(x, y)| d[self.idx(x, y)] != u16::MAX)
    }

    fn try_hazard(&mut self, cells: &[(i32, i32)], t: Tile) -> bool {
        let old: Vec<Tile> = cells.iter().map(|&(x, y)| self.tile(x, y)).collect();
        for &(x, y) in cells {
            self.set(x, y, t);
        }
        if self.connected_all() {
            true
        } else {
            for (&(x, y), &o) in cells.iter().zip(&old) {
                self.set(x, y, o);
            }
            false
        }
    }

    fn add_pits(&mut self, rng: &mut Rng, count: usize) {
        let mut made = 0;
        let rooms = self.rooms.clone();
        for r in rooms.iter().skip(1) {
            if made >= count || r.w < 7 || r.h < 7 || !rng.chance(0.6) {
                continue;
            }
            let pw = rng.int(2, (r.w - 4).min(4) + 1);
            let ph = rng.int(2, (r.h - 4).min(4) + 1);
            let x0 = r.x + (r.w - pw) / 2;
            let y0 = r.y + (r.h - ph) / 2;
            let cells: Vec<(i32, i32)> = (y0..y0 + ph).flat_map(|y| (x0..x0 + pw).map(move |x| (x, y))).filter(|&(x, y)| self.tile(x, y) == Tile::Floor).collect();
            if self.try_hazard(&cells, Tile::Pit) {
                made += 1;
            }
        }
    }

    fn add_water(&mut self, rng: &mut Rng) {
        let rooms = self.rooms.clone();
        for r in rooms.iter().skip(1) {
            if !rng.chance(0.35) {
                continue;
            }
            let (cx, cy) = r.centre();
            let rad = rng.range(1.5, 3.2);
            let mut cells = Vec::new();
            for y in cy - 4..=cy + 4 {
                for x in cx - 4..=cx + 4 {
                    let d = (((x - cx).pow(2) + (y - cy).pow(2)) as f32).sqrt() + rng.range(-0.6, 0.6);
                    if d < rad && self.tile(x, y) == Tile::Floor {
                        cells.push((x, y));
                    }
                }
            }
            let t = if rng.chance(0.3) { Tile::Pit } else { Tile::Water };
            self.try_hazard(&cells, t);
        }
    }

    fn add_lava(&mut self, rng: &mut Rng) {
        let rooms = self.rooms.clone();
        for r in rooms.iter().skip(1) {
            if r.w < 6 || r.h < 6 || !rng.chance(0.7) {
                continue;
            }
            let mut cells = Vec::new();
            let bridge_x = rng.chance(0.5);
            let (cx, cy) = r.centre();
            for y in r.y + 1..r.y + r.h - 1 {
                for x in r.x + 1..r.x + r.w - 1 {
                    let on_bridge = if bridge_x { y == cy || y == cy - 1 } else { x == cx || x == cx - 1 };
                    let edge = x == r.x + 1 || y == r.y + 1 || x == r.x + r.w - 2 || y == r.y + r.h - 2;
                    if !on_bridge && !(edge && rng.chance(0.6)) && self.tile(x, y) == Tile::Floor {
                        cells.push((x, y));
                    }
                }
            }
            self.try_hazard(&cells, Tile::Lava);
        }
        for i in 0..self.tiles.len() {
            if self.tiles[i] == Tile::Lava && self.variant[i].is_multiple_of(5) {
                let (x, y) = (i as i32 % self.w, i as i32 / self.w);
                self.lava_lights.push(world_of(x, y) + Vec3::Y * 0.6);
            }
        }
    }

    fn place_stairs(&mut self) {
        if self.theme == Theme::Abyss {
            return;
        }
        let d = self.bfs(tile_of(self.start));
        let mut best = (0u16, None);
        for y in 1..self.h - 1 {
            for x in 1..self.w - 1 {
                let i = self.idx(x, y);
                // Needs a wall behind (north) for the gate and floor around.
                if self.tile(x, y) == Tile::Floor && d[i] != u16::MAX && d[i] > best.0 && self.tile(x, y + 1) == Tile::Floor && self.tile(x - 1, y) == Tile::Floor && self.tile(x + 1, y) == Tile::Floor && self.tile(x, y - 1) == Tile::Floor {
                    best = (d[i], Some((x, y)));
                }
            }
        }
        if let Some((x, y)) = best.1 {
            self.set(x, y, Tile::StairsDown);
            self.stairs = Some((x, y));
        }
    }

    pub fn reachable(&self, p: Vec3) -> bool {
        let (x, y) = tile_of(p);
        self.tile(x, y).walkable() && self.reach.get(self.idx(x, y)).is_some_and(|&d| d != u16::MAX)
    }

    fn free_spot(&self, p: Vec3, r: f32) -> bool {
        if !self.reachable(p) {
            return false;
        }
        for (dx, dz) in [(r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r)] {
            if !self.walkable_at(p + Vec3::new(dx, 0.0, dz)) {
                return false;
            }
        }
        if (p - self.start).length() < 3.5 {
            return false;
        }
        if let Some((sx, sy)) = self.stairs
            && (p - world_of(sx, sy)).length() < 3.5 {
                return false;
            }
        self.props.iter().all(|o| (o.pos - p).length() > o.kind.solid_radius().max(0.5) + r)
    }

    fn prop(&mut self, kind: PropKind, pos: Vec3, yaw: f32, scale: f32, seed: u32) {
        // Solid props never narrow a corridor: they need open floor all around.
        if kind.solid_radius() > 0.0 {
            let (tx, ty) = tile_of(pos);
            if !(-1..=1).all(|dy| (-1..=1).all(|dx| self.tile(tx + dx, ty + dy).walkable())) {
                return;
            }
        }
        let light = match kind {
            PropKind::Torch => Some(PropLight { offset: Vec3::new(0.0, 2.05, 0.28), color: [1.0, 0.55, 0.22], radius: 7.5, intensity: 3.2, flicker: 1.0 }),
            PropKind::Brazier => Some(PropLight { offset: Vec3::new(0.0, 1.4, 0.0), color: [1.0, 0.45, 0.15], radius: 9.0, intensity: 4.0, flicker: 1.0 }),
            PropKind::Candles => Some(PropLight { offset: Vec3::new(0.0, 0.6, 0.0), color: [1.0, 0.65, 0.3], radius: 4.5, intensity: 1.6, flicker: 0.6 }),
            PropKind::Mushrooms => Some(PropLight { offset: Vec3::new(0.0, 0.6, 0.0), color: [0.25, 1.0, 0.8], radius: 5.5, intensity: 1.6, flicker: 0.0 }),
            PropKind::Crystal => Some(PropLight { offset: Vec3::new(0.0, 1.0, 0.0), color: [0.45, 0.55, 1.0], radius: 6.5, intensity: 2.2, flicker: 0.0 }),
            PropKind::Shrine => Some(PropLight { offset: Vec3::new(0.0, 1.8, 0.0), color: [0.4, 0.9, 1.0], radius: 6.0, intensity: 2.5, flicker: 0.0 }),
            PropKind::Arch => Some(PropLight { offset: Vec3::new(0.0, 2.6, 0.6), color: [1.0, 0.5, 0.2], radius: 7.0, intensity: 2.5, flicker: 0.3 }),
            _ => None,
        };
        self.props.push(Prop { kind, pos, yaw, scale, state: 0.0, alive: true, used: false, light, seed });
    }

    fn decorate(&mut self, rng: &mut Rng) {
        let theme = self.theme;
        // Wall torches along room perimeters.
        if theme != Theme::Abyss {
            let mut placed: Vec<Vec3> = Vec::new();
            for y in 1..self.h - 1 {
                for x in 1..self.w - 1 {
                    if self.tile(x, y) != Tile::Wall {
                        continue;
                    }
                    for (dx, dy) in DIRS4 {
                        if self.tile(x + dx, y + dy) != Tile::Floor {
                            continue;
                        }
                        // A straight wall face: neighbours along the face are walls too.
                        let (px, py) = (-dy, dx);
                        if self.tile(x + px, y + py) != Tile::Wall || self.tile(x - px, y - py) != Tile::Wall {
                            continue;
                        }
                        let face = world_of(x, y) + Vec3::new(dx as f32, 0.0, dy as f32) * (TILE / 2.0);
                        let spacing = if theme == Theme::Caverns { 13.0 } else { 9.0 };
                        if placed.iter().all(|p| (*p - face).length() > spacing) && rng.chance(0.5) {
                            let yaw = (dx as f32).atan2(dy as f32);
                            let kind = if theme == Theme::Crypt && rng.chance(0.25) { PropKind::Banner } else { PropKind::Torch };
                            let s = rng.int(0, 1 << 30) as u32;
                            self.prop(kind, face, yaw, 1.0, s);
                            if kind == PropKind::Banner {
                                // Banners still want a light nearby.
                                let off = Vec3::new(-dy as f32, 0.0, dx as f32) * 1.6;
                                self.prop(PropKind::Torch, face + off, yaw, 1.0, s + 1);
                            }
                            placed.push(face);
                        }
                    }
                }
            }
        }
        if let Some((sx, sy)) = self.stairs {
            // Gate behind the stairs.
            let p = world_of(sx, sy) - Vec3::Z * 0.9;
            let s = rng.int(0, 1 << 30) as u32;
            self.prop(PropKind::Arch, p, 0.0, 1.0, s);
        }

        let rooms = self.rooms.clone();
        for (ri, r) in rooms.iter().enumerate() {
            let rand_in = |rng: &mut Rng, inset: f32| -> Vec3 {
                Vec3::new(rng.range(r.x as f32 + inset, (r.x + r.w) as f32 - inset) * TILE, 0.0, rng.range(r.y as f32 + inset, (r.y + r.h) as f32 - inset) * TILE)
            };
            let big = r.w >= 8 && r.h >= 8;
            // Pillar rows in big crypt / hellforge halls.
            if big && matches!(theme, Theme::Crypt | Theme::Hellforge) && rng.chance(0.6) && ri != 0 {
                for x in (r.x + 2..r.x + r.w - 1).step_by(3) {
                    for y in [r.y + 1, r.y + r.h - 2] {
                        let p = world_of(x, y);
                        if self.tile(x, y) == Tile::Floor && self.free_spot(p, 0.8) {
                            let s = rng.int(0, 1 << 30) as u32;
                            self.prop(PropKind::Pillar, p, 0.0, 1.0, s);
                        }
                    }
                }
            }
            let n_decor = (r.w * r.h / 9).clamp(2, 9);
            for _ in 0..n_decor {
                let p = rand_in(rng, 0.8);
                let kinds: &[PropKind] = match theme {
                    Theme::Crypt => &[PropKind::Bones, PropKind::Candles, PropKind::Sarcophagus, PropKind::Urn, PropKind::Barrel, PropKind::Rubble, PropKind::Statue, PropKind::Bones, PropKind::Crate],
                    Theme::Caverns => &[PropKind::Mushrooms, PropKind::Stalagmite, PropKind::Rubble, PropKind::Bones, PropKind::Mushrooms, PropKind::Barrel, PropKind::Stalagmite],
                    Theme::Hellforge => &[PropKind::Brazier, PropKind::Anvil, PropKind::Cage, PropKind::Spire, PropKind::Barrel, PropKind::ChainPost, PropKind::Bones, PropKind::Crate],
                    Theme::Abyss => &[PropKind::Crystal, PropKind::Spire, PropKind::Statue, PropKind::Brazier, PropKind::Rubble, PropKind::Crystal, PropKind::Urn],
                };
                let kind = *rng.pick(kinds);
                let r_need = kind.solid_radius().max(0.4) + 0.5;
                let (tx, ty) = tile_of(p);
                let open = kind.solid_radius() <= 0.0 || (-1..=1).all(|dy| (-1..=1).all(|dx| self.tile(tx + dx, ty + dy).walkable()));
                if open && self.free_spot(p, r_need) {
                    let yaw = rng.range(0.0, std::f32::consts::TAU);
                    let scale = match kind {
                        PropKind::Stalagmite | PropKind::Spire | PropKind::Crystal => rng.range(0.7, 1.4),
                        _ => 1.0,
                    };
                    let s = rng.int(0, 1 << 30) as u32;
                    self.prop(kind, p, yaw, scale, s);
                }
            }
            // Barrel clusters in corners.
            if rng.chance(0.5) && ri != 0 {
                let corner = Vec3::new((r.x as f32 + 0.6) * TILE, 0.0, (r.y as f32 + 0.6) * TILE);
                for k in 0..rng.int(2, 5) {
                    let p = corner + Vec3::new((k % 2) as f32 * 0.9 + rng.range(-0.1, 0.1), 0.0, (k / 2) as f32 * 0.9 + rng.range(-0.1, 0.1));
                    if self.free_spot(p, 0.45) {
                        let kind = if theme == Theme::Abyss { PropKind::Urn } else if rng.chance(0.7) { PropKind::Barrel } else { PropKind::Crate };
                        let s = rng.int(0, 1 << 30) as u32;
                        self.prop(kind, p, rng.range(0.0, std::f32::consts::TAU), 1.0, s);
                    }
                }
            }
        }
        // Chests and a shrine.
        let mut chests = 0;
        let mut shrine = false;
        let mut order: Vec<usize> = (1..rooms.len()).collect();
        for i in (1..order.len()).rev() {
            let j = rng.int(0, i as i32 + 1) as usize;
            order.swap(i, j);
        }
        for &ri in &order {
            let r = rooms[ri];
            if self.boss_room.is_some_and(|b| b.x == r.x && b.y == r.y) {
                continue;
            }
            let (cx, cy) = r.centre();
            let p = world_of(cx, cy) + Vec3::new(rng.range(-1.0, 1.0), 0.0, rng.range(-1.0, 1.0));
            if !shrine && self.free_spot(p, 1.2) {
                let s = rng.int(0, 1 << 30) as u32;
                self.prop(PropKind::Shrine, p, 0.0, 1.0, s);
                shrine = true;
                continue;
            }
            if chests < 3 && self.free_spot(p, 0.9) {
                let s = rng.int(0, 1 << 30) as u32;
                self.prop(PropKind::Chest, p, rng.range(-0.5, 0.5), 1.0, s);
                chests += 1;
            }
        }
        if theme == Theme::Abyss {
            // Islands of rock drifting far below and around the platforms.
            for _ in 0..90 {
                let x = rng.int(-6, self.w + 6);
                let y = rng.int(-6, self.h + 6);
                if self.tile(x, y) != Tile::Pit && self.tile(x, y) != Tile::Void {
                    continue;
                }
                let depth = rng.range(-16.0, -2.5);
                self.floaters.push((world_of(x, y) + Vec3::new(rng.range(-1.0, 1.0), depth, rng.range(-1.0, 1.0)), rng.range(0.5, 2.2), rng.range(0.0, std::f32::consts::TAU)));
            }
        }
    }

    fn populate(&mut self, rng: &mut Rng) {
        use MonsterKind::*;
        let theme = self.theme;
        let (pack, rare): (&[MonsterKind], &[MonsterKind]) = match theme {
            Theme::Crypt => (&[Skeleton, Skeleton, Zombie, SkeletonArcher, Skeleton, Zombie], &[Bat]),
            Theme::Caverns => (&[Spider, Spider, Ghoul, Slime, Spider, Ghoul], &[Bat, Slime]),
            Theme::Hellforge => (&[Imp, Demon, Hellhound, Imp, Hellhound], &[Demon]),
            Theme::Abyss => (&[Wraith, VoidKnight, Gazer, Wraith, VoidKnight], &[Gazer]),
        };
        let rooms = self.rooms.clone();
        let stairs_room = self.stairs.and_then(|(sx, sy)| rooms.iter().position(|r| sx >= r.x && sy >= r.y && sx < r.x + r.w && sy < r.y + r.h));
        for (ri, r) in rooms.iter().enumerate() {
            if ri == 0 {
                continue;
            }
            if self.boss_room.is_some_and(|b| b.x == r.x && b.y == r.y) {
                continue;
            }
            let area = r.w * r.h;
            let mut n = (area / 9).clamp(3, 8) + self.depth as i32;
            if theme == Theme::Caverns {
                n = rng.int(3, 7) + self.depth as i32;
            }
            let champion = rng.chance(0.18 + self.depth as f32 * 0.04);
            let lead = *rng.pick(pack);
            for k in 0..n {
                let kind = if k == 0 || rng.chance(0.55) { lead } else if rng.chance(0.15) { *rng.pick(rare) } else { *rng.pick(pack) };
                for _ in 0..12 {
                    let p = Vec3::new(rng.range(r.x as f32 + 0.6, (r.x + r.w) as f32 - 0.6) * TILE, 0.0, rng.range(r.y as f32 + 0.6, (r.y + r.h) as f32 - 0.6) * TILE);
                    if self.reachable(p) && (p - self.start).length() > 12.0 {
                        self.spawns.push(Spawn { pos: p, kind, champion: champion && k < 4 });
                        break;
                    }
                }
            }
            if Some(ri) == stairs_room || (stairs_room.is_none() && ri == rooms.len() - 1) {
                let unique = match theme {
                    Theme::Crypt => Some(SkeletonKing),
                    Theme::Caverns => Some(Broodmother),
                    Theme::Hellforge => Some(Forgemaster),
                    Theme::Abyss => None,
                };
                if let Some(u) = unique {
                    let (cx, cy) = r.centre();
                    let mut p = world_of(cx, cy);
                    if let Some((sx, sy)) = self.stairs {
                        p = world_of(sx, sy) + Vec3::new(0.0, 0.0, 3.5);
                        if !self.walkable_at(p) {
                            p = world_of(sx, sy) + Vec3::new(2.5, 0.0, 0.0);
                        }
                    }
                    self.spawns.push(Spawn { pos: p, kind: u, champion: false });
                }
            }
        }
        // Caverns pseudo-rooms are small; add stragglers in corridors.
        let extra = 6 + self.depth * 2;
        for _ in 0..extra {
            for _ in 0..30 {
                let x = rng.int(1, self.w - 1);
                let y = rng.int(1, self.h - 1);
                let p = world_of(x, y);
                if self.tile(x, y) == Tile::Floor && self.reachable(p) && (p - self.start).length() > 16.0 && !self.boss_room.is_some_and(|b| x >= b.x && y >= b.y && x < b.x + b.w && y < b.y + b.h) {
                    self.spawns.push(Spawn { pos: p, kind: *rng.pick(pack), champion: false });
                    break;
                }
            }
        }
    }

    /// Tiles along a segment (DDA); false if a sight-blocking tile is crossed.
    pub fn line_of_sight(&self, a: Vec3, b: Vec3) -> bool {
        let d = Vec2::new(b.x - a.x, b.z - a.z);
        let len = d.length();
        if len < 1e-3 {
            return true;
        }
        let steps = (len / (TILE * 0.25)).ceil() as i32;
        for i in 1..steps {
            let t = i as f32 / steps as f32;
            let p = a + (b - a) * t;
            if self.tile_at(p).blocks_sight() {
                return false;
            }
        }
        true
    }

    /// Pushes a circle out of non-walkable tiles. Returns the corrected position.
    pub fn collide(&self, mut p: Vec3, r: f32, allow_hazard: bool) -> Vec3 {
        for _ in 0..2 {
            let (tx, ty) = tile_of(p);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let t = self.tile(tx + dx, ty + dy);
                    let blocked = if allow_hazard { t.blocks_sight() } else { !t.walkable() };
                    if !blocked {
                        continue;
                    }
                    let x0 = (tx + dx) as f32 * TILE;
                    let z0 = (ty + dy) as f32 * TILE;
                    let cx = p.x.clamp(x0, x0 + TILE);
                    let cz = p.z.clamp(z0, z0 + TILE);
                    let dv = Vec2::new(p.x - cx, p.z - cz);
                    let dist = dv.length();
                    if dist < r {
                        if dist > 1e-5 {
                            let push = dv / dist * (r - dist);
                            p.x += push.x;
                            p.z += push.y;
                        } else {
                            // Centre inside the tile: push toward the tile we came from.
                            let c = Vec2::new(x0 + TILE / 2.0, z0 + TILE / 2.0);
                            let away = (Vec2::new(p.x, p.z) - c).normalize_or(Vec2::X);
                            p.x += away.x * r;
                            p.z += away.y * r;
                        }
                    }
                }
            }
        }
        for o in &self.props {
            let sr = o.kind.solid_radius() * o.scale;
            if !o.alive || sr <= 0.0 {
                continue;
            }
            let dv = Vec2::new(p.x - o.pos.x, p.z - o.pos.z);
            let dist = dv.length();
            if dist < sr + r && dist > 1e-4 {
                let push = dv / dist * (sr + r - dist);
                p.x += push.x;
                p.z += push.y;
            }
        }
        p
    }

    /// A* over tiles (8-way, no corner cutting). Returns world waypoints excluding the start.
    pub fn path(&self, from: Vec3, to: Vec3, max_nodes: usize) -> Option<Vec<Vec3>> {
        let s = tile_of(from);
        let mut g = tile_of(to);
        if !self.tile(g.0, g.1).walkable() {
            // Nearest walkable tile to the goal.
            let mut best = None;
            for r in 1..4 {
                for dy in -r..=r {
                    for dx in -r..=r {
                        let (x, y) = (g.0 + dx, g.1 + dy);
                        if self.tile(x, y).walkable() {
                            let d = (world_of(x, y) - to).length();
                            if best.is_none_or(|(bd, _)| d < bd) {
                                best = Some((d, (x, y)));
                            }
                        }
                    }
                }
                if best.is_some() {
                    break;
                }
            }
            g = best?.1;
        }
        if !self.tile(s.0, s.1).walkable() {
            return None;
        }
        let n = self.tiles.len();
        // Tiles holding a solid prop near their centre are treated as blocked.
        let mut prop_block = vec![false; n];
        for o in &self.props {
            if o.alive && o.kind.solid_radius() * o.scale > 0.3 {
                let (x, y) = tile_of(o.pos);
                if x >= 0 && y >= 0 && x < self.w && y < self.h && (world_of(x, y) - o.pos).length() < 0.9 + o.kind.solid_radius() * o.scale * 0.5 && (x, y) != g && (x, y) != s {
                    prop_block[self.idx(x, y)] = true;
                }
            }
        }
        let mut gs = vec![f32::MAX; n];
        let mut came = vec![u32::MAX; n];
        let mut open = std::collections::BinaryHeap::new();
        let h = |x: i32, y: i32| {
            let dx = (x - g.0).abs() as f32;
            let dy = (y - g.1).abs() as f32;
            dx.max(dy) + 0.414 * dx.min(dy)
        };
        let si = self.idx(s.0, s.1);
        gs[si] = 0.0;
        open.push(Node(-(h(s.0, s.1)), si as u32));
        let mut expanded = 0;
        while let Some(Node(_, ci)) = open.pop() {
            let ci = ci as usize;
            let (x, y) = (ci as i32 % self.w, ci as i32 / self.w);
            if (x, y) == g {
                let mut pts = Vec::new();
                let mut c = ci;
                while c != si {
                    pts.push(world_of(c as i32 % self.w, c as i32 / self.w));
                    c = came[c] as usize;
                }
                pts.reverse();
                if let Some(last) = pts.last_mut()
                    && self.walkable_at(to) {
                        *last = to;
                    }
                return Some(self.smooth_path(from, pts));
            }
            expanded += 1;
            if expanded > max_nodes {
                return None;
            }
            for (dx, dy) in DIRS8 {
                let (nx, ny) = (x + dx, y + dy);
                if !self.tile(nx, ny).walkable() || prop_block[self.idx(nx, ny)] {
                    continue;
                }
                if dx != 0 && dy != 0 && (!self.tile(x + dx, y).walkable() || !self.tile(x, y + dy).walkable()) {
                    continue;
                }
                let ni = self.idx(nx, ny);
                let cost = gs[ci] + if dx != 0 && dy != 0 { 1.414 } else { 1.0 };
                if cost < gs[ni] {
                    gs[ni] = cost;
                    came[ni] = ci as u32;
                    open.push(Node(-(cost + h(nx, ny)), ni as u32));
                }
            }
        }
        None
    }

    /// Drops waypoints that can be skipped with a clear, walkable straight line.
    fn smooth_path(&self, from: Vec3, pts: Vec<Vec3>) -> Vec<Vec3> {
        let mut out = Vec::new();
        let mut cur = from;
        let mut i = 0;
        while i < pts.len() {
            let mut j = pts.len() - 1;
            while j > i && !self.walk_line(cur, pts[j], 0.4) {
                j -= 1;
            }
            out.push(pts[j]);
            cur = pts[j];
            i = j + 1;
        }
        out
    }

    pub fn walk_line(&self, a: Vec3, b: Vec3, r: f32) -> bool {
        let d = b - a;
        let len = Vec2::new(d.x, d.z).length();
        let steps = (len / 0.4).ceil().max(1.0) as i32;
        let side = Vec3::new(-d.z, 0.0, d.x).normalize_or_zero() * r;
        for i in 0..=steps {
            let p = a + d * (i as f32 / steps as f32);
            if !self.walkable_at(p) || !self.walkable_at(p + side) || !self.walkable_at(p - side) {
                return false;
            }
        }
        // Solid props along the way.
        let flat_d = Vec3::new(d.x, 0.0, d.z);
        let l2 = flat_d.length_squared().max(1e-6);
        for o in &self.props {
            let sr = o.kind.solid_radius() * o.scale;
            if !o.alive || sr <= 0.0 {
                continue;
            }
            let ap = Vec3::new(o.pos.x - a.x, 0.0, o.pos.z - a.z);
            let t = (ap.dot(flat_d) / l2).clamp(0.0, 1.0);
            if (ap - flat_d * t).length() < sr + r {
                return false;
            }
        }
        true
    }

    /// Dijkstra distance field toward `goal`, limited to `max` steps.
    pub fn flow_field(&self, goal: Vec3, max: u16, out: &mut Vec<u16>) {
        out.clear();
        out.resize(self.tiles.len(), u16::MAX);
        let g = tile_of(goal);
        if !self.tile(g.0, g.1).walkable() {
            return;
        }
        let mut q = VecDeque::new();
        out[self.idx(g.0, g.1)] = 0;
        q.push_back(g);
        while let Some((x, y)) = q.pop_front() {
            let cd = out[self.idx(x, y)];
            if cd >= max {
                continue;
            }
            for (dx, dy) in DIRS8 {
                let (nx, ny) = (x + dx, y + dy);
                if !self.tile(nx, ny).walkable() {
                    continue;
                }
                if dx != 0 && dy != 0 && (!self.tile(x + dx, y).walkable() || !self.tile(x, y + dy).walkable()) {
                    continue;
                }
                let ni = self.idx(nx, ny);
                if out[ni] == u16::MAX {
                    out[ni] = cd + 1;
                    q.push_back((nx, ny));
                }
            }
        }
    }

    /// Direction to move from `p` following the flow field (None if unreachable / at goal).
    pub fn flow_dir(&self, field: &[u16], p: Vec3) -> Option<Vec3> {
        let (x, y) = tile_of(p);
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return None;
        }
        let here = field[self.idx(x, y)];
        if here == u16::MAX || here == 0 {
            return None;
        }
        let mut best = (here, None);
        for (dx, dy) in DIRS8 {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= self.w || ny >= self.h {
                continue;
            }
            let v = field[self.idx(nx, ny)];
            if v < best.0 {
                best = (v, Some((nx, ny)));
            }
        }
        best.1.map(|(nx, ny)| {
            let d = world_of(nx, ny) - p;
            Vec3::new(d.x, 0.0, d.z).normalize_or_zero()
        })
    }

    pub fn reveal(&mut self, p: Vec3, radius: f32) {
        let (cx, cy) = tile_of(p);
        let r = (radius / TILE).ceil() as i32;
        for y in cy - r..=cy + r {
            for x in cx - r..=cx + r {
                if x < 0 || y < 0 || x >= self.w || y >= self.h {
                    continue;
                }
                let d = (world_of(x, y) - p).length();
                if d <= radius {
                    let i = self.idx(x, y);
                    if self.explored[i] < 1.0 && (d < 3.0 || self.line_of_sight(p, world_of(x, y))) {
                        self.explored[i] = 1.0;
                    }
                }
            }
        }
    }
}

#[derive(PartialEq)]
struct Node(f32, u32);
impl Eq for Node {}
impl PartialOrd for Node {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Node {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&o.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_level_is_connected_and_has_an_exit() {
        for seed in 0..6u64 {
            for depth in 0..4 {
                let lv = Level::generate(depth, seed);
                assert!(lv.walkable_at(lv.start), "start not walkable d{depth} s{seed}");
                let d = lv.bfs(tile_of(lv.start));
                if depth < 3 {
                    let (sx, sy) = lv.stairs.expect("stairs");
                    assert_ne!(d[lv.idx(sx, sy)], u16::MAX, "stairs unreachable d{depth} s{seed}");
                } else {
                    let b = lv.boss_room.unwrap();
                    let (cx, cy) = b.centre();
                    assert_ne!(d[lv.idx(cx, cy)], u16::MAX, "boss unreachable s{seed}");
                }
                assert!(lv.spawns.len() > 25, "only {} spawns d{depth} s{seed}", lv.spawns.len());
                let reachable = lv.spawns.iter().filter(|s| d[lv.idx(tile_of(s.pos).0, tile_of(s.pos).1)] != u16::MAX).count();
                assert!(reachable * 10 >= lv.spawns.len() * 9, "spawns unreachable d{depth} s{seed}");
            }
        }
    }

    #[test]
    fn path_finds_the_stairs() {
        let lv = Level::generate(0, 3);
        let (sx, sy) = lv.stairs.unwrap();
        let p = lv.path(lv.start, world_of(sx, sy), 100_000).expect("path");
        assert!(!p.is_empty());
        assert!((p.last().unwrap().x - world_of(sx, sy).x).abs() < 0.01);
    }
}
