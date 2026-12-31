//! Tarnished weapon infusions (质变): physical, Magic (art gauge boost), and MHGU native elements/statuses.
use crate::armament::{INFUSION_BYTE, WeaponCategory};
use core::ffi::CStr;
use mhgu_sdk::weapon::{
    Element,
    customization::{CustomParams, EffectiveWeaponStats},
};

pub const STANDARD_ID: u8 = 0;
pub const HEAVY_ID: u8 = 1;
pub const KEEN_ID: u8 = 2;
pub const QUALITY_ID: u8 = 3;
pub const MAGIC_ID: u8 = 4;
pub const FIRE_ID: u8 = 5;
pub const WATER_ID: u8 = 6;
pub const THUNDER_ID: u8 = 7;
pub const ICE_ID: u8 = 8;
pub const DRAGON_ID: u8 = 9;
pub const POISON_ID: u8 = 10;
pub const PARALYSIS_ID: u8 = 11;
pub const SLEEP_ID: u8 = 12;
pub const BLAST_ID: u8 = 13;

#[derive(Clone, Copy)]
pub struct Infusion {
    pub id: u8,
    #[cfg_attr(target_arch = "arm", allow(dead_code))]
    pub key: &'static str,
    pub name: &'static str,
    pub option_label: &'static CStr,
    /// Attack multiplier in percent (100 = unchanged). Rounded to nearest 5.
    pub attack_pct: u16,
    pub affinity_delta: i8,
    pub sharpness_delta: i8,
    pub slots_delta: i8,
    pub element: Element,
    /// Element/status scaling in percent of base attack for heavy weapons (colossal swords, etc.).
    pub heavy_elem_pct: u16,
    /// Element/status scaling in percent of base attack for faster weapons (katanas, etc.).
    pub light_elem_pct: u16,
    /// Grants MHGU Deviant-style 1.2x Hunter Art / Alchemy gauge accumulation.
    pub art_gauge_bonus: bool,
}

pub static STANDARD: Infusion = Infusion {
    id: STANDARD_ID,
    key: "standard",
    name: "标准",
    option_label: c"解除质变（标准）",
    attack_pct: 100,
    affinity_delta: 0,
    sharpness_delta: 0,
    slots_delta: 0,
    element: Element::NONE,
    heavy_elem_pct: 0,
    light_elem_pct: 0,
    art_gauge_bonus: false,
};

pub static INFUSIONS: &[Infusion] = &[
    Infusion {
        id: HEAVY_ID,
        key: "heavy",
        name: "厚重",
        option_label: c"质变：厚重",
        attack_pct: 115,
        affinity_delta: -10,
        sharpness_delta: -2,
        slots_delta: -2,
        element: Element::NONE,
        heavy_elem_pct: 0,
        light_elem_pct: 0,
        art_gauge_bonus: false,
    },
    Infusion {
        id: KEEN_ID,
        key: "keen",
        name: "锋利",
        option_label: c"质变：锋利",
        attack_pct: 88,
        affinity_delta: 30,
        sharpness_delta: 2,
        slots_delta: 0,
        element: Element::NONE,
        heavy_elem_pct: 0,
        light_elem_pct: 0,
        art_gauge_bonus: false,
    },
    Infusion {
        id: QUALITY_ID,
        key: "quality",
        name: "优质",
        option_label: c"质变：优质",
        attack_pct: 93,
        affinity_delta: 10,
        sharpness_delta: 1,
        slots_delta: 1,
        element: Element::NONE,
        heavy_elem_pct: 0,
        light_elem_pct: 0,
        art_gauge_bonus: false,
    },
    Infusion {
        id: MAGIC_ID,
        key: "magic",
        name: "魔力",
        option_label: c"质变：魔力",
        attack_pct: 97,
        affinity_delta: 5,
        sharpness_delta: 0,
        slots_delta: -2,
        element: Element::NONE,
        heavy_elem_pct: 0,
        light_elem_pct: 0,
        art_gauge_bonus: true,
    },
    Infusion {
        id: FIRE_ID,
        key: "fire",
        name: "火",
        option_label: c"质变：火",
        attack_pct: 90,
        affinity_delta: 0,
        sharpness_delta: 0,
        slots_delta: 0,
        element: Element::FIRE,
        heavy_elem_pct: 22,
        light_elem_pct: 16,
        art_gauge_bonus: false,
    },
    Infusion {
        id: WATER_ID,
        key: "water",
        name: "水",
        option_label: c"质变：水",
        attack_pct: 90,
        affinity_delta: 0,
        sharpness_delta: 0,
        slots_delta: 0,
        element: Element::WATER,
        heavy_elem_pct: 22,
        light_elem_pct: 16,
        art_gauge_bonus: false,
    },
    Infusion {
        id: THUNDER_ID,
        key: "thunder",
        name: "雷",
        option_label: c"质变：雷",
        attack_pct: 90,
        affinity_delta: 0,
        sharpness_delta: 0,
        slots_delta: 0,
        element: Element::THUNDER,
        heavy_elem_pct: 22,
        light_elem_pct: 16,
        art_gauge_bonus: false,
    },
    Infusion {
        id: ICE_ID,
        key: "ice",
        name: "冰",
        option_label: c"质变：冰",
        attack_pct: 90,
        affinity_delta: 0,
        sharpness_delta: 0,
        slots_delta: 0,
        element: Element::ICE,
        heavy_elem_pct: 22,
        light_elem_pct: 16,
        art_gauge_bonus: false,
    },
    Infusion {
        id: DRAGON_ID,
        key: "dragon",
        name: "龙",
        option_label: c"质变：龙",
        attack_pct: 90,
        affinity_delta: 0,
        sharpness_delta: 0,
        slots_delta: 0,
        element: Element::DRAGON,
        heavy_elem_pct: 22,
        light_elem_pct: 16,
        art_gauge_bonus: false,
    },
    Infusion {
        id: POISON_ID,
        key: "poison",
        name: "毒",
        option_label: c"质变：毒",
        attack_pct: 90,
        affinity_delta: 0,
        sharpness_delta: 0,
        slots_delta: 0,
        element: Element::POISON,
        heavy_elem_pct: 13,
        light_elem_pct: 10,
        art_gauge_bonus: false,
    },
    Infusion {
        id: PARALYSIS_ID,
        key: "paralysis",
        name: "麻痹",
        option_label: c"质变：麻痹",
        attack_pct: 85,
        affinity_delta: 0,
        sharpness_delta: -1,
        slots_delta: -1,
        element: Element::PARALYSIS,
        heavy_elem_pct: 10,
        light_elem_pct: 8,
        art_gauge_bonus: false,
    },
    Infusion {
        id: SLEEP_ID,
        key: "sleep",
        name: "睡眠",
        option_label: c"质变：睡眠",
        attack_pct: 85,
        affinity_delta: 0,
        sharpness_delta: -1,
        slots_delta: -1,
        element: Element::SLEEP,
        heavy_elem_pct: 10,
        light_elem_pct: 8,
        art_gauge_bonus: false,
    },
    Infusion {
        id: BLAST_ID,
        key: "blast",
        name: "爆破",
        option_label: c"质变：爆破",
        attack_pct: 90,
        affinity_delta: 0,
        sharpness_delta: 0,
        slots_delta: 0,
        element: Element::BLAST,
        heavy_elem_pct: 13,
        light_elem_pct: 10,
        art_gauge_bonus: false,
    },
];

pub const fn with_infusion(mut params: CustomParams, id: u8) -> CustomParams {
    params[INFUSION_BYTE] = id;
    params
}

pub fn resolve(params: CustomParams) -> &'static Infusion {
    by_id(params[INFUSION_BYTE])
}

pub fn by_id(id: u8) -> &'static Infusion {
    INFUSIONS
        .iter()
        .find(|inf| inf.id == id)
        .unwrap_or(&STANDARD)
}

fn is_heavy_category(category: WeaponCategory) -> bool {
    matches!(
        category,
        WeaponCategory::Greatsword
            | WeaponCategory::ColossalSword
            | WeaponCategory::CurvedGreatsword
            | WeaponCategory::Greataxe
            | WeaponCategory::Hammer
            | WeaponCategory::GreatHammer
            | WeaponCategory::ColossalWeapon
            | WeaponCategory::Halberd
    )
}

impl Infusion {
    pub fn attack(&self, base: i16) -> i16 {
        if self.id == STANDARD_ID {
            return base;
        }
        let scaled = (i32::from(base.max(0)) * i32::from(self.attack_pct) + 50) / 100;
        (((scaled + 2) / 5) * 5).min(i32::from(i16::MAX)) as i16
    }
}

pub fn apply(category: WeaponCategory, infusion: &Infusion, stats: &mut EffectiveWeaponStats) {
    if infusion.id == STANDARD_ID {
        return;
    }
    let base_attack = i32::from(stats.attack.max(0));
    stats.attack = infusion.attack(stats.attack);
    stats.affinity =
        (i16::from(stats.affinity) + i16::from(infusion.affinity_delta)).clamp(-100, 100) as i8;
    stats.sharpness_level =
        (i16::from(stats.sharpness_level) + i16::from(infusion.sharpness_delta)).clamp(0, 12) as u8;
    stats.slots = (i16::from(stats.slots) + i16::from(infusion.slots_delta)).clamp(0, 3) as u8;

    if infusion.element.id() != 0 {
        let pct = if is_heavy_category(category) {
            infusion.heavy_elem_pct
        } else {
            infusion.light_elem_pct
        };
        let mag = ((base_attack * i32::from(pct) + 50) / 100).clamp(1, i16::MAX as i32) as i16;
        stats.elements[0] = infusion.element;
        stats.element_values[0] = mag;
        stats.elements[1] = Element::NONE;
        stats.element_values[1] = 0;
    }
}
