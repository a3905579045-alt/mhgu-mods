//! Shared weapon categories and Ashes of War used by the pack compiler and both workshops.
use core::ffi::CStr;

// WCM2 layout shared by both workshops, the moveset and the Newtype compiler.
pub const ASH_BYTE: usize = 0; // u16, little endian
pub const INFUSION_BYTE: usize = 2;
pub const BLEED_BYTE: usize = 3;
pub const MOVESET_BYTE: usize = 4;
pub const CATEGORY_BYTE: usize = 5;

// A moveset owns these defaults even when a table row overrides its category.
pub struct Armament {
    pub equipment: u16,
    pub name: &'static str,
    pub skill: &'static str,
    pub bleed: bool,
    pub category: WeaponCategory,
}

impl Armament {
    pub fn category(&self, key: Option<&[u8]>) -> Option<WeaponCategory> {
        key.map_or(Some(self.category), WeaponCategory::from_bytes)
    }
}

pub static STARSCOURGE: Armament = Armament {
    equipment: 40000,
    name: "starscourge",
    skill: "唤星",
    bleed: false,
    category: WeaponCategory::ColossalSword,
};

pub static RUINS: Armament = Armament {
    equipment: 40001,
    name: "ruins",
    skill: "崩坏波",
    bleed: false,
    category: WeaponCategory::ColossalSword,
};

pub static RIVERS: Armament = Armament {
    equipment: 40002,
    name: "rivers",
    skill: "尸横遍野",
    bleed: true,
    category: WeaponCategory::Katana,
};

// Public moveset indices start at 1. Zero belongs to Classic instances.
pub const ARMAMENTS: [&Armament; 3] = [&STARSCOURGE, &RUINS, &RIVERS];

// Keep the SDK handle, equipment manifest key and display name on the same row.
macro_rules! categories {
    ($( $kind:ident = $id:literal, $key:literal, $name:literal; )*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        pub enum WeaponCategory { $( $kind = $id, )* }

        impl WeaponCategory {
            #[cfg(not(target_arch = "arm"))]
            pub const ALL: &[Self] = &[$(Self::$kind),*];

            #[cfg(not(target_arch = "arm"))]
            pub fn key(self) -> &'static str {
                match self { $( Self::$kind => $key, )* }
            }

            pub fn from_raw(raw: u8) -> Option<Self> {
                match raw { $( $id => Some(Self::$kind), )* _ => None }
            }

            pub fn from_bytes(key: &[u8]) -> Option<Self> {
                match core::str::from_utf8(key).ok()? { $( $key => Some(Self::$kind), )* _ => None }
            }

            pub fn label(self) -> &'static str {
                match self { $( Self::$kind => $name, )* }
            }
        }
    };
}

categories! {
    StraightSword = 0, "straight_sword", "直剑";
    Greatsword = 1, "greatsword", "大剑";
    ColossalSword = 2, "colossal_sword", "特大剑";
    CurvedSword = 3, "curved_sword", "曲剑";
    CurvedGreatsword = 4, "curved_greatsword", "大曲剑";
    Katana = 5, "katana", "刀";
    Axe = 6, "axe", "斧";
    Greataxe = 7, "greataxe", "大斧";
    Hammer = 8, "hammer", "槌";
    GreatHammer = 9, "great_hammer", "大槌";
    ColossalWeapon = 10, "colossal_weapon", "特大武器";
    Spear = 11, "spear", "枪";
    Halberd = 12, "halberd", "戟";
    Twinblade = 13, "twinblade", "双头剑";
}

pub struct AshOfWar {
    #[cfg_attr(target_arch = "arm", allow(dead_code))]
    pub key: &'static str,
    pub id: u16,
    pub name: &'static str,
    pub label: &'static CStr,
    pub compatible: &'static [WeaponCategory],
}

pub const LIONS_CLAW_ID: u16 = 1;

// EquipParamGem 10000: swords (excluding small/thrusting), axes, and hammers.
pub static ASHES: &[AshOfWar] = &[AshOfWar {
    id: LIONS_CLAW_ID,
    key: "lions_claw",
    name: "狮子斩",
    label: c"战灰：狮子斩",
    compatible: &[
        WeaponCategory::StraightSword,
        WeaponCategory::Greatsword,
        WeaponCategory::ColossalSword,
        WeaponCategory::CurvedSword,
        WeaponCategory::CurvedGreatsword,
        WeaponCategory::Katana,
        WeaponCategory::Axe,
        WeaponCategory::Greataxe,
        WeaponCategory::Hammer,
        WeaponCategory::GreatHammer,
        WeaponCategory::ColossalWeapon,
    ],
}];

pub fn ash_for(category: WeaponCategory, id: u16) -> Option<&'static AshOfWar> {
    ASHES
        .iter()
        .find(|ash| ash.id == id && ash.compatible.contains(&category))
}
