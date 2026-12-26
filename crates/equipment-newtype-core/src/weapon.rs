//! Resolve built-in weapon features once for a concrete item. GU table references
//! are indices, never pointers, and the resolver has no input for an appearance.
mod schema;
use crate::{
    Result,
    content::{Model, Table},
    feature::{Feature, FeatureTemplate},
};
use alloc::format;
pub(crate) use schema::bind_templates;

/// Built-in schemas are restored from the runtime, not embedded in every NTC.
pub(crate) fn builtin(id: &str) -> bool {
    schema::template(id).is_some()
}
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Weapon {
    pub special: u8,
    pub named: u8,
    pub negative_affinity: u8,
    pub curve: u8,
    pub level: u8,
    pub ends: [u16; 7],
    pub extra: u8,
    pub value: i16,
    pub insect: [u8; 10],
    pub arc: u8,
    pub charges: u8,
    pub shots: [u8; 4],
    pub coatings: [u8; 12],
    pub gun: Option<Gun>,
    pub parameters: Table<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gun {
    pub modifications: u8,
    pub deviation: u8,
    pub reload: u8,
    pub recoil: u8,
    pub special: [u8; 5],
    pub internal: [u8; 5],
    pub carry: [u8; 5],
    pub magazine: [u8; 5],
    pub capacity: [u8; 33],
    pub enabled: [u8; 33],
}

fn number<T: TryFrom<u64>>(v: &Value) -> Result<T> {
    v.as_u64()
        .and_then(|n| T::try_from(n).ok())
        .ok_or_else(|| "无效武器参数".into())
}
fn array<T: Default + Copy + TryFrom<u64>, const N: usize>(v: &Value) -> Result<[T; N]> {
    let fields = v
        .as_array()
        .filter(|a| a.len() == N)
        .ok_or("武器参数数量有误")?;
    let mut result = [T::default(); N];
    for (out, value) in result.iter_mut().zip(fields) {
        *out = number(value)?;
    }
    Ok(result)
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

fn require<'a>(features: &'a Table<Feature>, key: &str) -> Result<&'a Value> {
    features
        .get(key)
        .map(|f| &f.data)
        .ok_or_else(|| format!("缺少武器特性 {key}"))
}

impl Gun {
    fn read(kind: u16, features: &Table<Feature>) -> Result<Self> {
        let f = require(features, "bowgun:ammo")?;
        let mut gun = Gun {
            reload: number(&f["reload_speed"])?,
            recoil: number(&f["recoil"])?,
            deviation: number(&f["deviation"])?,
            modifications: 0,
            special: [0; 5],
            internal: [74; 5],
            carry: [0; 5],
            magazine: [0; 5],
            capacity: [0; 33],
            enabled: [0; 33],
        };
        if let Some(m) = features.get("bowgun:mods") {
            let barrel = match number::<u8>(&m.data["barrel"])? {
                0 => 0,
                1 if kind == 11 => 16,
                1 => 2,
                2 => 4,
                _ => return Err("无效弩炮改造".into()),
            };
            gun.modifications = barrel | (number::<u8>(&m.data["scope"])? << 3);
        }
        let mut rapid = 0;
        for (key, row) in f["ammo"].as_object().ok_or("无效弹表")? {
            let id = shell_id(key)?;
            if gun.capacity[id] != 0 {
                return Err(format!("重复弹种 {key}"));
            }
            gun.capacity[id] = number(&row["capacity"])?;
            gun.enabled[id] = number(&row["enabled"])?;
            let burst = number::<u8>(&row["burst_count"])?;
            if row["rapid_fire"] == true {
                if kind != 13 || gun.enabled[id] != 1 {
                    return Err("该弹种不可速射".into());
                }
                // The original shorthand remains valid for the first five GU
                // rapidshot rows. Explicit rows cover all regular/internal shots.
                let id = match (id, burst) {
                    (0, 5) => 1,
                    (1, 3) => 2,
                    (1, 4) => 3,
                    (3, 3) => 4,
                    (4, 3) => 5,
                    _ => return Err("请指定速射表行".into()),
                };
                *gun.special.get_mut(rapid).ok_or("速射行过多")? = id;
                rapid += 1;
            } else if burst != 1 {
                return Err("非速射弹仅发射一发".into());
            }
        }
        if !gun.enabled.contains(&1) {
            return Err("没有可用普通弹种".into());
        }
        if let Some(f) = features.get("bowgun:internal") {
            gun.internal = array(&f.data["shell"])?;
            gun.carry = array(&f.data["carry"])?;
            gun.magazine = array(&f.data["capacity"])?;
            for (i, &id) in gun.internal.iter().enumerate() {
                let (carry, mag) = (gun.carry[i], gun.magazine[i]);
                let invalid = if id == 74 {
                    carry != 0 || mag != 0
                } else {
                    gun.internal[..i].contains(&id) || mag == 0 || carry < mag
                };
                if invalid {
                    return Err(format!("内藏弹栏位 {} 无效", i + 1));
                }
            }
        }
        if let Some(f) = features.get(if kind == 11 {
            "bowgun:siege"
        } else {
            "bowgun:rapid"
        }) {
            if rapid != 0 {
                return Err("速射配置重复".into());
            }
            gun.special = array(&f.data["rows"])?;
        }
        for (i, &id) in gun.special.iter().enumerate() {
            if id != 0 && gun.special[..i].contains(&id) {
                return Err("重复速射或蹲射行".into());
            }
        }
        Ok(gun)
    }
}

impl Weapon {
    pub fn barrel_bonus(&self, attack: i32) -> i32 {
        if self.gun.as_ref().is_some_and(|g| g.modifications & 4 != 0) {
            attack / 20
        } else {
            0
        }
    }

    pub fn resolve(
        model: Model,
        features: &Table<Feature>,
        templates: &Table<FeatureTemplate>,
    ) -> Result<Self> {
        if model.row == 0
            || (model.registered && (model.kind < 16 || model.row < 256))
            || model.level != 0
            || (!model.registered
                && (!(7..=21).contains(&model.kind) || model.kind == 12 || model.row > 255))
        {
            return Err("无效武器型号".into());
        }
        let mut weapon = Self::default();
        let kind = if model.registered { 0 } else { model.kind };
        for (key, f) in features {
            let valid = match key.as_str() {
                "native:special" => true,
                "melee:sharpness" => !matches!(kind, 11 | 13 | 17),
                "bowgun:ammo" | "bowgun:mods" | "bowgun:internal" => matches!(kind, 11 | 13),
                "bowgun:rapid" => kind == 13,
                "bowgun:siege" => kind == 11,
                "bow:charge" | "bow:coating" => kind == 17,
                "gunlance:shelling" => kind == 16,
                "switch_axe:phial" => kind == 15,
                "charge_blade:phial" => kind == 21,
                "hunting_horn:melody" => kind == 19,
                "insect_glaive:kinsect" => kind == 20,
                _ => {
                    let template = templates
                        .get(key)
                        .ok_or_else(|| format!("missing template {key}"))?;
                    if let Some(owner) = template.registered_kind {
                        if !model.registered || owner != model.kind {
                            return Err(format!("武器不支持 {key}"));
                        }
                        for (field, config) in &template.fields {
                            let Some(tag) = &config.parameter else {
                                continue;
                            };
                            let value = f.data[field]
                                .as_i64()
                                .and_then(|n| i32::try_from(n).ok())
                                .ok_or_else(|| format!("{key}.{field}: expected i32"))?;
                            if weapon.parameters.insert(tag.clone(), value).is_some()
                                || weapon.parameters.len() > 8
                            {
                                return Err(format!("{key}: duplicate or excess parameter {tag}"));
                            }
                        }
                    }
                    continue;
                }
            };
            if !valid || f.version != 1 {
                return Err(format!("武器不支持 {key}"));
            }
        }
        if let Some(s) = features.get("native:special") {
            weapon.special = number(&s.data["skill"])?;
            weapon.named = number(&s.data["named"])?;
            weapon.negative_affinity = number(&s.data["negative_affinity"])?;
            if weapon.negative_affinity > 0 && weapon.special != 3 {
                return Err("负会心值仅适用于狂龙双会心".into());
            }
            if (weapon.special == 1 && matches!(kind, 11 | 13 | 17))
                || (weapon.special == 2 && !matches!(kind, 11 | 13))
            {
                return Err("无效武器固有效果".into());
            }
        }
        if !matches!(kind, 11 | 13 | 17)
            && let Some(f) = features.get("melee:sharpness")
        {
            weapon.curve = number(&f.data["curve"])?;
            weapon.level = number(&f.data["level"])?;
            weapon.ends = array(&f.data["ends"])?;
            if weapon.ends != [0; 7] && (!weapon.ends.is_sorted() || weapon.ends[6] != 450) {
                return Err("锋利度边界须递增至 450".into());
            }
        }
        match kind {
            11 | 13 => weapon.gun = Some(Gun::read(kind, features)?),
            15 | 21 => {
                let f = require(
                    features,
                    if kind == 15 {
                        "switch_axe:phial"
                    } else {
                        "charge_blade:phial"
                    },
                )?;
                weapon.extra = number(&f["type"])?;
                weapon.value = number(&f["value"])?;
            }
            16 => {
                let f = require(features, "gunlance:shelling")?;
                weapon.extra = number(&f["type"])?;
                weapon.value = number::<i16>(&f["level"])? - 1;
            }
            17 => {
                let f = require(features, "bow:charge")?;
                weapon.arc = number(&f["arc"])?;
                weapon.charges = number(&f["levels"])?;
                weapon.shots = array(&f["shots"])?;
                if weapon
                    .shots
                    .get(..usize::from(weapon.charges))
                    .is_none_or(|shots| shots.contains(&0))
                {
                    return Err("蓄力段缺少箭种".into());
                }
                weapon.coatings = array(&require(features, "bow:coating")?["bottles"])?;
            }
            19 => weapon.value = number(&require(features, "hunting_horn:melody")?["song"])?,
            20 => {
                let f = require(features, "insect_glaive:kinsect")?;
                weapon.extra = number(&f["base"])?;
                weapon.insect[0] = number(&f["id"])?;
                for (i, key) in ["level", "power", "stamina", "speed"].iter().enumerate() {
                    weapon.insect[i + 1] = number::<u8>(&f[*key])?
                        .checked_sub(1)
                        .ok_or("无效猎虫等级")?;
                }
                weapon.insect[5..].copy_from_slice(&array::<u8, 5>(&f["elements"])?);
            }
            _ => {}
        }
        Ok(weapon)
    }
}
