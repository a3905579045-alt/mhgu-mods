//! Ordinary and internal ammunition keep GU's original slot order, including gaps.
use super::{Feature, Result, Table, array, number, require, schema::*};
use crate::feature::FieldKind;
use alloc::{boxed::Box, format};

pub const AMMO: &str = "bowgun:ammo";
pub const INTERNAL: &str = "bowgun:internal";
pub const MODS: &str = "bowgun:mods";
pub const RAPID: &str = "bowgun:rapid";
pub const SIEGE: &str = "bowgun:siege";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bowgun {
    pub heavy: bool,
    pub barrel: Barrel,
    pub scope: bool,
    pub deviation: u8,
    pub reload: u8,
    pub recoil: u8,
    pub special_shots: [u8; 5],
    pub ammo: [Option<Ammo>; SHELL_KEYS.len()],
    pub internal: [Option<InternalAmmo>; 5],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ammo {
    pub capacity: u8,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InternalAmmo {
    pub shell: u8,
    pub carry: u8,
    pub capacity: u8,
}

impl Bowgun {
    pub(crate) fn has_elemental_ammo(&self) -> bool {
        self.ammo[15..=19].iter().flatten().any(|a| a.enabled)
            || self
                .internal
                .iter()
                .flatten()
                .any(|a| matches!(a.shell, 43..=55)) // Lv2 elements and piercing elements
    }
}

/// GU 1.4 279410 looks up shell slots in 16280A4. Internal items 164..204
/// are not in slot order (notably Stone S and the four buff rounds).
pub fn internal_item_id(shell: usize) -> Option<u16> {
    const ITEMS: [u16; 41] = [
        165, 166, 167, 168, 169, 174, 175, 176, 177, 178, 179, 180, 181, 182, 183, 184, 185, 186,
        187, 188, 189, 190, 191, 192, 193, 194, 195, 164, 196, 197, 198, 199, 170, 171, 172, 173,
        200, 201, 202, 203, 204,
    ];
    ITEMS.get(shell.checked_sub(SHELL_KEYS.len())?).copied()
}

// GU has five three-level families, five elemental Lv1 shots and five
// two-level families. Unnumbered support shots require full expansion.
pub(crate) fn ammo_level(id: usize) -> u16 {
    match id {
        0..=14 => (id % 3 + 1) as u16,
        15..=19 => 1,
        20..=29 => (id % 2 + 1) as u16,
        _ => 3,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Barrel {
    Standard,
    Silencer,
    Shield,
    Long,
    Power,
}

impl Barrel {
    fn resolve(heavy: bool, id: u8) -> Result<Self> {
        Ok(match (heavy, id) {
            (_, 0) => Self::Standard,
            (false, 1) => Self::Silencer,
            (true, 1) => Self::Shield,
            (false, 2) => Self::Long,
            (true, 2) => Self::Power,
            _ => return Err("无效弩炮改造".into()),
        })
    }

    pub(super) fn attack_bonus(self, attack: i32) -> i32 {
        match self {
            Self::Long | Self::Power => attack / 20,
            _ => 0,
        }
    }
}

pub(super) fn supports(kind: Option<u16>) -> bool {
    matches!(kind, Some(11 | 13))
}

pub(super) fn ammo_schema() -> Fields {
    let row = field(FieldKind::Object {
        fields: fields([("capacity", int(1, 99)), ("enabled", default(int(0, 1), 1))]),
    });
    fields([
        ("reload_speed", int(0, 7)),
        ("recoil", int(0, 8)),
        ("deviation", default(int(0, 6), 0)),
        (
            "ammo",
            field(FieldKind::Map {
                key: Some("ammo_id".into()),
                value: Box::new(row),
                min: Some(1),
                max: Some(SHELL_KEYS.len()),
            }),
        ),
    ])
}

pub(super) fn internal_schema() -> Fields {
    fields([
        ("shell", array_field(int(33, 74), 5)),
        ("carry", array_field(int(0, 255), 5)),
        ("capacity", array_field(int(0, 99), 5)),
    ])
}

pub(super) fn mods_schema() -> Fields {
    fields([
        ("barrel", default(int(0, 2), 0)),
        ("scope", default(int(0, 1), 0)),
    ])
}

pub(super) fn rapid_schema() -> Fields {
    fields([("rows", array_field(int(0, 54), 5))])
}

pub(super) fn siege_schema() -> Fields {
    fields([("rows", array_field(int(0, 73), 5))])
}

// Slots 0..32 match GU's ordinary ammunition array. Allow its numeric keys
// as well so names and local translations never determine the slot order.
pub const SHELL_KEYS: [&str; 33] = [
    "normal_1",
    "normal_2",
    "normal_3",
    "pierce_1",
    "pierce_2",
    "pierce_3",
    "pellet_1",
    "pellet_2",
    "pellet_3",
    "crag_1",
    "crag_2",
    "crag_3",
    "clust_1",
    "clust_2",
    "clust_3",
    "fire",
    "water",
    "thunder",
    "ice",
    "dragon",
    "poison_1",
    "poison_2",
    "paralysis_1",
    "paralysis_2",
    "sleep_1",
    "sleep_2",
    "exhaust_1",
    "exhaust_2",
    "recover_1",
    "recover_2",
    "paint",
    "tranq",
    "alchemy",
];

pub fn shell_id(key: &str) -> Result<usize> {
    SHELL_KEYS
        .iter()
        .position(|&k| k == key)
        .or_else(|| {
            key.strip_prefix("shell_")?
                .parse::<usize>()
                .ok()
                .filter(|&n| n < SHELL_KEYS.len())
        })
        .ok_or_else(|| format!("未知弹种 {key}"))
}

fn internal_ammo(f: &Feature) -> Result<[Option<InternalAmmo>; 5]> {
    let shells = array::<u8, 5>(&f.data["shell"])?;
    let carry = array::<u8, 5>(&f.data["carry"])?;
    let capacity = array::<u8, 5>(&f.data["capacity"])?;
    let mut slots = [None; 5];
    for (i, &shell) in shells.iter().enumerate() {
        let (carry, capacity) = (carry[i], capacity[i]);
        if shell == 74 && carry == 0 && capacity == 0 {
            continue;
        }
        if shell == 74 || shells[..i].contains(&shell) || capacity == 0 || capacity > carry {
            return Err(format!("内藏弹栏位 {} 无效", i + 1));
        }
        slots[i] = Some(InternalAmmo {
            shell,
            carry,
            capacity,
        });
    }
    Ok(slots)
}

pub(super) fn resolve(heavy: bool, features: &Table<Feature>) -> Result<Bowgun> {
    let f = require(features, AMMO)?;
    let mut ammo = [None; SHELL_KEYS.len()];
    for (key, row) in f["ammo"].as_object().ok_or("无效弹表")? {
        let id = shell_id(key)?;
        if ammo[id].is_some() {
            return Err(format!("重复弹种 {key}"));
        }
        ammo[id] = Some(Ammo {
            capacity: number(&row["capacity"])?,
            enabled: row["enabled"] == 1,
        });
    }
    if !ammo.iter().flatten().any(|slot| slot.enabled) {
        return Err("没有可用普通弹种".into());
    }
    let (barrel, scope) = match features.get(MODS) {
        Some(m) => (
            Barrel::resolve(heavy, number(&m.data["barrel"])?)?,
            m.data["scope"] == 1,
        ),
        None => (Barrel::Standard, false),
    };
    let mut special_shots = [0; 5];
    if let Some(shots) = features.get(if heavy { SIEGE } else { RAPID }) {
        special_shots = array(&shots.data["rows"])?;
        for (i, &id) in special_shots.iter().enumerate() {
            if id != 0 && special_shots[..i].contains(&id) {
                return Err("重复速射或蹲射行".into());
            }
        }
    }
    Ok(Bowgun {
        heavy,
        barrel,
        scope,
        reload: number(&f["reload_speed"])?,
        recoil: number(&f["recoil"])?,
        deviation: number(&f["deviation"])?,
        special_shots,
        ammo,
        internal: features
            .get(INTERNAL)
            .map(internal_ammo)
            .transpose()?
            .unwrap_or_default(),
    })
}
