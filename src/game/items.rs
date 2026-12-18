//! Loot: item bases, rarities, affixes and the hero's derived stats.

use super::rng::Rng;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Weapon,
    Armor,
    Helm,
    Boots,
    Ring,
    Amulet,
}

pub const SLOTS: [Slot; 6] = [Slot::Weapon, Slot::Helm, Slot::Armor, Slot::Boots, Slot::Ring, Slot::Amulet];

impl Slot {
    pub fn index(self) -> usize {
        SLOTS.iter().position(|s| *s == self).unwrap()
    }
    pub fn name(self) -> &'static str {
        match self {
            Slot::Weapon => "Weapon",
            Slot::Armor => "Armour",
            Slot::Helm => "Helm",
            Slot::Boots => "Boots",
            Slot::Ring => "Ring",
            Slot::Amulet => "Amulet",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rarity {
    Normal,
    Magic,
    Rare,
    Unique,
}

impl Rarity {
    pub fn color(self) -> [u8; 3] {
        match self {
            Rarity::Normal => [225, 222, 210],
            Rarity::Magic => [110, 140, 255],
            Rarity::Rare => [255, 225, 90],
            Rarity::Unique => [215, 150, 60],
        }
    }
    /// Linear-ish rgb used for loot beams.
    pub fn beam(self) -> [f32; 3] {
        match self {
            Rarity::Normal => [0.8, 0.8, 0.75],
            Rarity::Magic => [0.25, 0.4, 1.0],
            Rarity::Rare => [1.0, 0.8, 0.2],
            Rarity::Unique => [1.0, 0.45, 0.08],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponKind {
    Sword,
    Axe,
    Mace,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Affix {
    Life(f32),
    Mana(f32),
    DamagePct(f32),
    FlatDamage(f32),
    AttackSpeed(f32),
    LifeSteal(f32),
    Armor(f32),
    SpellPower(f32),
    MoveSpeed(f32),
    LifeRegen(f32),
    ManaRegen(f32),
    Crit(f32),
}

impl Affix {
    pub fn describe(&self) -> String {
        match *self {
            Affix::Life(v) => format!("+{v:.0} Life"),
            Affix::Mana(v) => format!("+{v:.0} Mana"),
            Affix::DamagePct(v) => format!("+{:.0}% Damage", v * 100.0),
            Affix::FlatDamage(v) => format!("+{v:.0} Damage"),
            Affix::AttackSpeed(v) => format!("+{:.0}% Attack Speed", v * 100.0),
            Affix::LifeSteal(v) => format!("{:.1}% Life Stolen per Hit", v * 100.0),
            Affix::Armor(v) => format!("+{v:.0} Armour"),
            Affix::SpellPower(v) => format!("+{:.0}% Spell Damage", v * 100.0),
            Affix::MoveSpeed(v) => format!("+{:.0}% Movement Speed", v * 100.0),
            Affix::LifeRegen(v) => format!("Regenerate {v:.1} Life per second"),
            Affix::ManaRegen(v) => format!("+{v:.1} Mana per second"),
            Affix::Crit(v) => format!("+{:.0}% Critical Strike Chance", v * 100.0),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub base: &'static str,
    pub slot: Slot,
    pub rarity: Rarity,
    pub ilvl: u32,
    pub dmg: (f32, f32),
    pub speed: f32,
    pub armor: f32,
    pub weapon: Option<WeaponKind>,
    pub affixes: Vec<Affix>,
    pub flavor: Option<&'static str>,
}

impl Item {
    pub fn lines(&self) -> Vec<String> {
        let mut v = Vec::new();
        v.push(format!("{}  (item level {})", self.slot.name(), self.ilvl));
        if self.slot == Slot::Weapon {
            v.push(format!("Damage {:.0}–{:.0}", self.dmg.0, self.dmg.1));
            v.push(format!("{:.2} attacks per second", self.speed));
        }
        if self.armor > 0.0 {
            v.push(format!("Armour {:.0}", self.armor));
        }
        for a in &self.affixes {
            v.push(a.describe());
        }
        v
    }

    /// Rough desirability, used for auto-equip and comparisons.
    pub fn score(&self) -> f32 {
        let mut s = (self.dmg.0 + self.dmg.1) * 0.5 * self.speed * 2.0 + self.armor * 1.2;
        for a in &self.affixes {
            s += match *a {
                Affix::Life(v) => v * 0.6,
                Affix::Mana(v) => v * 0.3,
                Affix::DamagePct(v) => v * 120.0,
                Affix::FlatDamage(v) => v * 2.5,
                Affix::AttackSpeed(v) => v * 100.0,
                Affix::LifeSteal(v) => v * 900.0,
                Affix::Armor(v) => v * 1.2,
                Affix::SpellPower(v) => v * 110.0,
                Affix::MoveSpeed(v) => v * 150.0,
                Affix::LifeRegen(v) => v * 6.0,
                Affix::ManaRegen(v) => v * 5.0,
                Affix::Crit(v) => v * 250.0,
            };
        }
        s
    }

    pub fn starter_sword() -> Item {
        Item {
            name: "Worn Longsword".into(),
            base: "Longsword",
            slot: Slot::Weapon,
            rarity: Rarity::Normal,
            ilvl: 1,
            dmg: (6.0, 11.0),
            speed: 1.45,
            armor: 0.0,
            weapon: Some(WeaponKind::Sword),
            affixes: vec![],
            flavor: None,
        }
    }

    pub fn starter_armor() -> Item {
        Item {
            name: "Dented Hauberk".into(),
            base: "Hauberk",
            slot: Slot::Armor,
            rarity: Rarity::Normal,
            ilvl: 1,
            dmg: (0.0, 0.0),
            speed: 0.0,
            armor: 8.0,
            weapon: None,
            affixes: vec![],
            flavor: None,
        }
    }
}

struct Base {
    name: &'static str,
    slot: Slot,
    weapon: Option<WeaponKind>,
    dmg: (f32, f32),
    speed: f32,
    armor: f32,
    min_lvl: u32,
}

const BASES: &[Base] = &[
    Base { name: "Short Sword", slot: Slot::Weapon, weapon: Some(WeaponKind::Sword), dmg: (5.0, 10.0), speed: 1.6, armor: 0.0, min_lvl: 1 },
    Base { name: "Longsword", slot: Slot::Weapon, weapon: Some(WeaponKind::Sword), dmg: (7.0, 13.0), speed: 1.45, armor: 0.0, min_lvl: 1 },
    Base { name: "Hand Axe", slot: Slot::Weapon, weapon: Some(WeaponKind::Axe), dmg: (6.0, 14.0), speed: 1.4, armor: 0.0, min_lvl: 1 },
    Base { name: "Flanged Mace", slot: Slot::Weapon, weapon: Some(WeaponKind::Mace), dmg: (9.0, 15.0), speed: 1.25, armor: 0.0, min_lvl: 2 },
    Base { name: "Bastard Sword", slot: Slot::Weapon, weapon: Some(WeaponKind::Sword), dmg: (11.0, 20.0), speed: 1.35, armor: 0.0, min_lvl: 4 },
    Base { name: "Battle Axe", slot: Slot::Weapon, weapon: Some(WeaponKind::Axe), dmg: (12.0, 26.0), speed: 1.25, armor: 0.0, min_lvl: 6 },
    Base { name: "Morning Star", slot: Slot::Weapon, weapon: Some(WeaponKind::Mace), dmg: (16.0, 24.0), speed: 1.2, armor: 0.0, min_lvl: 7 },
    Base { name: "Runeblade", slot: Slot::Weapon, weapon: Some(WeaponKind::Sword), dmg: (17.0, 30.0), speed: 1.4, armor: 0.0, min_lvl: 9 },
    Base { name: "Leather Jerkin", slot: Slot::Armor, weapon: None, dmg: (0.0, 0.0), speed: 0.0, armor: 10.0, min_lvl: 1 },
    Base { name: "Chain Mail", slot: Slot::Armor, weapon: None, dmg: (0.0, 0.0), speed: 0.0, armor: 20.0, min_lvl: 3 },
    Base { name: "Plate Cuirass", slot: Slot::Armor, weapon: None, dmg: (0.0, 0.0), speed: 0.0, armor: 34.0, min_lvl: 6 },
    Base { name: "Dread Plate", slot: Slot::Armor, weapon: None, dmg: (0.0, 0.0), speed: 0.0, armor: 50.0, min_lvl: 9 },
    Base { name: "Cap", slot: Slot::Helm, weapon: None, dmg: (0.0, 0.0), speed: 0.0, armor: 4.0, min_lvl: 1 },
    Base { name: "Great Helm", slot: Slot::Helm, weapon: None, dmg: (0.0, 0.0), speed: 0.0, armor: 12.0, min_lvl: 4 },
    Base { name: "Horned Crown", slot: Slot::Helm, weapon: None, dmg: (0.0, 0.0), speed: 0.0, armor: 20.0, min_lvl: 8 },
    Base { name: "Boots", slot: Slot::Boots, weapon: None, dmg: (0.0, 0.0), speed: 0.0, armor: 3.0, min_lvl: 1 },
    Base { name: "Greaves", slot: Slot::Boots, weapon: None, dmg: (0.0, 0.0), speed: 0.0, armor: 10.0, min_lvl: 5 },
    Base { name: "Ring", slot: Slot::Ring, weapon: None, dmg: (0.0, 0.0), speed: 0.0, armor: 0.0, min_lvl: 1 },
    Base { name: "Amulet", slot: Slot::Amulet, weapon: None, dmg: (0.0, 0.0), speed: 0.0, armor: 0.0, min_lvl: 2 },
];

const PREFIXES: &[&str] = &["Cruel", "Gleaming", "Grim", "Blessed", "Savage", "Vicious", "Jagged", "Hallowed", "Ashen", "Runic", "Sanguine", "Dire", "Thirsting", "Frozen", "Burning"];
const SUFFIXES: &[&str] = &["of the Bear", "of the Fox", "of Embers", "of the Leech", "of Haste", "of the Titan", "of the Owl", "of Ruin", "of the Moon", "of Thorns", "of the Wolf", "of Vigor"];
const RARE_A: &[&str] = &["Doom", "Blood", "Grave", "Storm", "Bone", "Soul", "Night", "Death", "Hate", "Wrath", "Shadow", "Dread"];
const RARE_B: &[&str] = &["bite", "song", "ward", "shard", "mark", "fang", "veil", "brand", "gnaw", "call", "spire", "grip"];

struct UniqueDef {
    name: &'static str,
    base: usize,
    affixes: &'static [Affix],
    flavor: &'static str,
}

const UNIQUES: &[UniqueDef] = &[
    UniqueDef { name: "Kingsbane", base: 4, affixes: &[Affix::DamagePct(0.6), Affix::LifeSteal(0.05), Affix::Crit(0.1)], flavor: "It remembers every crown it has split." },
    UniqueDef { name: "The Ember Heart", base: 18, affixes: &[Affix::SpellPower(0.5), Affix::Mana(40.0), Affix::ManaRegen(3.0)], flavor: "Still warm. Still beating." },
    UniqueDef { name: "Gravewalker Greaves", base: 16, affixes: &[Affix::MoveSpeed(0.25), Affix::Life(40.0), Affix::Armor(15.0)], flavor: "The dead never hear them coming." },
    UniqueDef { name: "Bulwark of Saint Aldric", base: 10, affixes: &[Affix::Armor(40.0), Affix::Life(80.0), Affix::LifeRegen(4.0)], flavor: "Faith, hammered flat." },
    UniqueDef { name: "Whisperfang", base: 5, affixes: &[Affix::AttackSpeed(0.35), Affix::FlatDamage(12.0), Affix::LifeSteal(0.04)], flavor: "It hungers between swings." },
    UniqueDef { name: "Band of the Hollow King", base: 17, affixes: &[Affix::DamagePct(0.3), Affix::SpellPower(0.3), Affix::Crit(0.08), Affix::Life(30.0)], flavor: "Too cold to wear for long." },
];

fn roll_affix(rng: &mut Rng, ilvl: u32, slot: Slot) -> Affix {
    let k = 1.0 + ilvl as f32 * 0.18;
    loop {
        let a = match rng.int(0, 12) {
            0 => Affix::Life(rng.range(8.0, 22.0) * k),
            1 => Affix::Mana(rng.range(6.0, 16.0) * k),
            2 => Affix::DamagePct(rng.range(0.08, 0.22) * (0.8 + k * 0.2)),
            3 => Affix::FlatDamage(rng.range(1.0, 4.0) * k),
            4 => Affix::AttackSpeed(rng.range(0.05, 0.15)),
            5 => Affix::LifeSteal(rng.range(0.01, 0.035)),
            6 => Affix::Armor(rng.range(4.0, 10.0) * k),
            7 => Affix::SpellPower(rng.range(0.08, 0.25) * (0.8 + k * 0.2)),
            8 => Affix::MoveSpeed(rng.range(0.04, 0.12)),
            9 => Affix::LifeRegen(rng.range(0.4, 1.2) * k),
            10 => Affix::ManaRegen(rng.range(0.4, 1.2) * k),
            _ => Affix::Crit(rng.range(0.02, 0.06)),
        };
        let ok = match a {
            Affix::MoveSpeed(_) => slot == Slot::Boots,
            Affix::AttackSpeed(_) | Affix::LifeSteal(_) => matches!(slot, Slot::Weapon | Slot::Ring | Slot::Amulet),
            Affix::FlatDamage(_) => matches!(slot, Slot::Weapon | Slot::Ring),
            _ => true,
        };
        if ok {
            return a;
        }
    }
}

/// Rolls a random item of roughly `ilvl`.
pub fn roll_item(rng: &mut Rng, ilvl: u32, rarity_bonus: f32) -> Item {
    let r = rng.f32() - rarity_bonus;
    let rarity = if r < 0.03 {
        Rarity::Unique
    } else if r < 0.15 {
        Rarity::Rare
    } else if r < 0.5 {
        Rarity::Magic
    } else {
        Rarity::Normal
    };
    if rarity == Rarity::Unique {
        let u = rng.pick(UNIQUES);
        let b = &BASES[u.base];
        let k = 1.0 + ilvl as f32 * 0.16;
        return Item {
            name: u.name.into(),
            base: b.name,
            slot: b.slot,
            rarity,
            ilvl,
            dmg: (b.dmg.0 * k * 1.2, b.dmg.1 * k * 1.2),
            speed: b.speed,
            armor: b.armor * k * 1.2,
            weapon: b.weapon,
            affixes: u.affixes.iter().map(|a| scale_affix(*a, k)).collect(),
            flavor: Some(u.flavor),
        };
    }
    let candidates: Vec<&Base> = BASES.iter().filter(|b| b.min_lvl <= ilvl.max(1)).collect();
    let b = *rng.pick(&candidates);
    let k = 1.0 + ilvl as f32 * 0.16;
    let q = rng.range(0.9, 1.15);
    let n_aff = match rarity {
        Rarity::Normal => 0,
        Rarity::Magic => rng.int(1, 3),
        _ => rng.int(3, 6),
    };
    let affixes: Vec<Affix> = (0..n_aff).map(|_| roll_affix(rng, ilvl, b.slot)).collect();
    let name = match rarity {
        Rarity::Normal => b.name.to_string(),
        Rarity::Magic => {
            let mut s = String::new();
            if n_aff >= 1 && rng.chance(0.7) {
                s.push_str(rng.pick(PREFIXES));
                s.push(' ');
            }
            s.push_str(b.name);
            if n_aff >= 2 || s == b.name {
                s.push(' ');
                s.push_str(rng.pick(SUFFIXES));
            }
            s
        }
        _ => format!("{}{} {}", rng.pick(RARE_A), rng.pick(RARE_B), b.name),
    };
    Item {
        name,
        base: b.name,
        slot: b.slot,
        rarity,
        ilvl,
        dmg: (b.dmg.0 * k * q, b.dmg.1 * k * q),
        speed: b.speed,
        armor: b.armor * k * q,
        weapon: b.weapon,
        affixes,
        flavor: None,
    }
}

fn scale_affix(a: Affix, k: f32) -> Affix {
    match a {
        Affix::Life(v) => Affix::Life(v * k * 0.6),
        Affix::Mana(v) => Affix::Mana(v * k * 0.6),
        Affix::Armor(v) => Affix::Armor(v * k * 0.6),
        Affix::FlatDamage(v) => Affix::FlatDamage(v * k * 0.6),
        Affix::LifeRegen(v) => Affix::LifeRegen(v * k * 0.6),
        other => other,
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub dmg_min: f32,
    pub dmg_max: f32,
    pub attack_speed: f32,
    pub armor: f32,
    pub max_life: f32,
    pub max_mana: f32,
    pub life_steal: f32,
    pub spell_power: f32,
    pub move_speed: f32,
    pub life_regen: f32,
    pub mana_regen: f32,
    pub crit: f32,
}

pub fn compute_stats(level: u32, equip: &[Option<Item>]) -> Stats {
    let lv = level as f32;
    let mut s = Stats {
        dmg_min: 2.0,
        dmg_max: 4.0,
        attack_speed: 1.3,
        armor: 0.0,
        max_life: 100.0 + (lv - 1.0) * 16.0,
        max_mana: 60.0 + (lv - 1.0) * 9.0,
        life_steal: 0.0,
        spell_power: (lv - 1.0) * 0.06,
        move_speed: 0.0,
        life_regen: 0.6 + lv * 0.15,
        mana_regen: 3.0 + lv * 0.25,
        crit: 0.05,
    };
    let mut pct = 0.0;
    let mut flat = lv * 0.8;
    let mut aspd = 0.0;
    for it in equip.iter().flatten() {
        if it.slot == Slot::Weapon {
            s.dmg_min = it.dmg.0;
            s.dmg_max = it.dmg.1;
            s.attack_speed = it.speed;
        }
        s.armor += it.armor;
        for a in &it.affixes {
            match *a {
                Affix::Life(v) => s.max_life += v,
                Affix::Mana(v) => s.max_mana += v,
                Affix::DamagePct(v) => pct += v,
                Affix::FlatDamage(v) => flat += v,
                Affix::AttackSpeed(v) => aspd += v,
                Affix::LifeSteal(v) => s.life_steal += v,
                Affix::Armor(v) => s.armor += v,
                Affix::SpellPower(v) => s.spell_power += v,
                Affix::MoveSpeed(v) => s.move_speed += v,
                Affix::LifeRegen(v) => s.life_regen += v,
                Affix::ManaRegen(v) => s.mana_regen += v,
                Affix::Crit(v) => s.crit += v,
            }
        }
    }
    s.dmg_min = (s.dmg_min + flat) * (1.0 + pct);
    s.dmg_max = (s.dmg_max + flat) * (1.0 + pct);
    s.attack_speed *= 1.0 + aspd;
    s.move_speed = s.move_speed.min(0.5);
    s.life_steal = s.life_steal.min(0.15);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_roll_sensibly() {
        let mut rng = Rng::new(5);
        for lvl in 1..14 {
            for _ in 0..200 {
                let it = roll_item(&mut rng, lvl, 0.1);
                assert!(!it.name.is_empty());
                if it.slot == Slot::Weapon {
                    assert!(it.dmg.1 >= it.dmg.0 && it.dmg.0 > 0.0);
                }
                assert!(it.score().is_finite());
            }
        }
    }

    #[test]
    fn stats_include_gear() {
        let base = compute_stats(1, &[]);
        let with = compute_stats(1, &[Some(Item::starter_sword()), Some(Item::starter_armor())]);
        assert!(with.dmg_max > base.dmg_max);
        assert!(with.armor > base.armor);
    }
}
