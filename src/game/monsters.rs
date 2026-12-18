//! The bestiary: stats and behaviour parameters for every monster.

use crate::anim::Act;
use crate::models::SkinId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MonsterKind {
    Skeleton,
    SkeletonArcher,
    Zombie,
    Bat,
    Spider,
    Spiderling,
    Ghoul,
    Slime,
    Imp,
    Demon,
    Hellhound,
    Wraith,
    VoidKnight,
    Gazer,
    SkeletonKing,
    Broodmother,
    Forgemaster,
    Malgrath,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjKind {
    Fireball,
    Arrow,
    FireBolt,
    VoidBolt,
    Acid,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    Melee,
    Ranged { proj: ProjKind, speed: f32, keep: f32 },
    Slam { radius: f32 },
}

#[derive(Clone, Copy, Debug)]
pub struct MonsterDef {
    pub name: &'static str,
    pub skin: SkinId,
    pub scale: f32,
    pub hp: f32,
    pub dmg: f32,
    pub speed: f32,
    pub range: f32,
    /// Total attack animation time (s) and the fraction at which it connects.
    pub attack_time: f32,
    pub hit_at: f32,
    pub cooldown: f32,
    pub style: Style,
    pub act: Act,
    pub xp: u32,
    pub aggro: f32,
    pub anim_style: u8,
    pub stride: f32,
    pub shatter: bool,
    pub unique: bool,
    pub armor: f32,
}

const fn d(name: &'static str, skin: SkinId, scale: f32, hp: f32, dmg: f32, speed: f32, range: f32, attack_time: f32, style: Style, act: Act, xp: u32) -> MonsterDef {
    MonsterDef {
        name,
        skin,
        scale,
        hp,
        dmg,
        speed,
        range,
        attack_time,
        hit_at: 0.5,
        cooldown: 0.5,
        style,
        act,
        xp,
        aggro: 13.0,
        anim_style: 0,
        stride: 1.6,
        shatter: false,
        unique: false,
        armor: 0.0,
    }
}

impl MonsterKind {
    pub fn def(self) -> MonsterDef {
        use MonsterKind::*;
        use ProjKind as P;
        match self {
            Skeleton => MonsterDef { shatter: true, ..d("Skeleton", SkinId::Skeleton, 1.0, 24.0, 5.0, 2.7, 1.5, 0.9, Style::Melee, Act::Swing, 12) },
            SkeletonArcher => MonsterDef {
                shatter: true,
                hit_at: 0.6,
                cooldown: 1.0,
                ..d("Skeleton Archer", SkinId::SkeletonArcher, 1.0, 16.0, 5.0, 2.6, 11.0, 1.0, Style::Ranged { proj: P::Arrow, speed: 15.0, keep: 6.0 }, Act::Shoot, 14)
            },
            Zombie => MonsterDef { anim_style: 1, stride: 1.2, ..d("Rotting Dead", SkinId::Zombie, 1.05, 44.0, 8.0, 1.35, 1.5, 1.2, Style::Melee, Act::Swing, 16) },
            Bat => MonsterDef { cooldown: 0.3, ..d("Crypt Bat", SkinId::Bat, 0.9, 10.0, 3.0, 5.2, 1.3, 0.6, Style::Melee, Act::Bite, 6) },
            Spider => MonsterDef { stride: 1.0, ..d("Cave Spider", SkinId::Spider, 1.0, 32.0, 8.0, 4.6, 1.5, 0.7, Style::Melee, Act::Bite, 22) },
            Spiderling => MonsterDef { stride: 0.6, aggro: 30.0, ..d("Spiderling", SkinId::Spider, 0.5, 9.0, 4.0, 5.5, 1.0, 0.5, Style::Melee, Act::Bite, 4) },
            Ghoul => MonsterDef { stride: 1.8, ..d("Pale Ghoul", SkinId::Ghoul, 1.1, 50.0, 11.0, 3.8, 1.7, 0.8, Style::Melee, Act::Bite, 28) },
            Slime => MonsterDef {
                stride: 1.2,
                cooldown: 1.6,
                ..d("Bog Slime", SkinId::Slime, 1.2, 70.0, 10.0, 1.6, 8.0, 1.0, Style::Ranged { proj: P::Acid, speed: 9.0, keep: 3.0 }, Act::Bite, 30)
            },
            Imp => MonsterDef {
                cooldown: 1.2,
                ..d("Fire Imp", SkinId::Imp, 0.8, 46.0, 12.0, 3.4, 12.0, 0.9, Style::Ranged { proj: P::FireBolt, speed: 12.0, keep: 7.0 }, Act::Cast, 40)
            },
            Demon => MonsterDef { anim_style: 3, hit_at: 0.62, armor: 10.0, ..d("Pit Brute", SkinId::Demon, 1.35, 150.0, 24.0, 2.4, 2.3, 1.4, Style::Slam { radius: 2.6 }, Act::Slam, 70) },
            Hellhound => MonsterDef { stride: 2.2, ..d("Hellhound", SkinId::Hellhound, 1.0, 62.0, 14.0, 6.0, 1.7, 0.7, Style::Melee, Act::Bite, 45) },
            Wraith => MonsterDef {
                anim_style: 2,
                cooldown: 1.4,
                ..d("Wraith", SkinId::Wraith, 1.05, 115.0, 20.0, 3.0, 12.0, 1.0, Style::Ranged { proj: P::VoidBolt, speed: 11.0, keep: 7.0 }, Act::Cast, 80)
            },
            VoidKnight => MonsterDef { armor: 25.0, ..d("Void Knight", SkinId::VoidKnight, 1.1, 240.0, 32.0, 2.9, 1.9, 1.0, Style::Melee, Act::Swing, 110) },
            Gazer => MonsterDef {
                cooldown: 0.8,
                ..d("Gazer", SkinId::Gazer, 1.0, 95.0, 16.0, 2.2, 13.0, 0.7, Style::Ranged { proj: P::VoidBolt, speed: 13.0, keep: 8.0 }, Act::Bite, 85)
            },
            SkeletonKing => MonsterDef {
                shatter: true,
                unique: true,
                hit_at: 0.62,
                aggro: 15.0,
                armor: 10.0,
                ..d("Bonelord Varric", SkinId::SkeletonKing, 1.55, 480.0, 18.0, 2.5, 2.6, 1.3, Style::Slam { radius: 3.4 }, Act::Slam, 300)
            },
            Broodmother => MonsterDef {
                unique: true,
                stride: 1.5,
                aggro: 15.0,
                armor: 12.0,
                ..d("The Broodmother", SkinId::Broodmother, 2.1, 950.0, 24.0, 3.0, 2.6, 0.9, Style::Melee, Act::Bite, 600)
            },
            Forgemaster => MonsterDef {
                unique: true,
                anim_style: 3,
                hit_at: 0.62,
                aggro: 16.0,
                armor: 25.0,
                ..d("Forgemaster Kragg", SkinId::Forgemaster, 1.9, 1800.0, 38.0, 2.3, 3.3, 1.5, Style::Slam { radius: 4.2 }, Act::Slam, 1200)
            },
            Malgrath => MonsterDef {
                unique: true,
                anim_style: 3,
                hit_at: 0.55,
                aggro: 18.0,
                armor: 40.0,
                stride: 2.4,
                ..d("Malgrath, the Hollow King", SkinId::Boss, 2.6, 7000.0, 46.0, 2.7, 4.2, 1.3, Style::Melee, Act::Swing, 5000)
            },
        }
    }
}
