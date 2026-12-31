//! Resolve from the owning tables on every read. In particular, registration
//! can precede PWL allocation and armor series can be merged before GU loads.
use super::{STORE, armor_table_loaded, weapon_table};
use crate::weapon::{inventory, projection::models};
use alloc::vec::Vec;
use mhgu_sdk::{
    armor::ArmorPart,
    equipment::{ModelInfo, ModelKey, ModelPath},
    service::on_game_thread,
    weapon::{EquipmentId, WeaponKind},
};

pub(super) unsafe extern "C" fn keys(
    ctx: *mut (),
    sink: unsafe extern "C" fn(*mut (), *const ModelKey, usize),
) {
    if !on_game_thread() {
        return;
    }
    let mut keys: Vec<_> = (1..=models::count()).map(ModelKey::Private).collect();
    STORE.with(|s| {
        for item in s.native_weapons.iter().flatten() {
            if let Some(row) = item.resolved_index {
                keys.push(ModelKey::NativeWeapon(item.parsed.base.kind, row));
            }
        }
        for series in &s.armor_series {
            let Some(id) = series.resolved_index else {
                continue;
            };
            for part in ArmorPart::ALL {
                if series.parsed.enabled[part.table_index()] {
                    keys.push(ModelKey::Armor(part, id as u16));
                }
            }
        }
    });
    inventory::EQUIPMENT.with(|db| {
        for (&id, item) in db {
            if let Some(native) = item.native {
                if let Some(kind) = WeaponKind::from_gu(native.kind) {
                    keys.push(ModelKey::NativeWeapon(kind, id));
                }
            } else if item.model.is_some() {
                keys.push(ModelKey::Independent(item.equipment.id));
            }
        }
    });
    unsafe { sink(ctx, keys.as_ptr(), keys.len()) };
}

fn weapon_paths(w: inventory::RegisteredEquipment, mut info: ModelInfo) -> ModelInfo {
    info.archive = ModelPath::copy_from(w.model.map(|m| m.archive));
    info.model = ModelPath::copy_from(w.model.map(|m| m.model));
    info.offhand_model = ModelPath::copy_from(w.part_model(1).map(|m| m.model));
    info
}

fn resolve(key: ModelKey) -> Option<ModelInfo> {
    match key {
        ModelKey::Private(handle) => models::info(handle),
        ModelKey::NativeWeapon(kind, row) if !EquipmentId::is_custom(row) => {
            let table = weapon_table(kind)?;
            STORE.with(|s| {
                let w = &s.native_weapons[table.s_equip_slot]
                    .iter()
                    .find(|item| item.resolved_index == Some(row))?
                    .parsed;
                let number = (!w.auto_model_id).then_some(w.base.model_id);
                let mut info = ModelInfo::new(key, 7 + u16::from(kind.gu_id()), 0, number);
                info.archive = ModelPath::copy_from(w.archive.as_deref());
                info.model = ModelPath::copy_from(w.primary_model.as_deref());
                info.offhand_model = ModelPath::copy_from(w.secondary_model.as_deref());
                Some(info)
            })
        }
        ModelKey::NativeWeapon(kind, id) => {
            let w = inventory::definition(id)?;
            let n = w.native.filter(|n| n.kind == kind.gu_id())?;
            let number = n.model_assigned().then(|| n.current_model_id());
            Some(weapon_paths(
                w,
                ModelInfo::new(key, 7 + u16::from(n.kind), 0, number),
            ))
        }
        ModelKey::Independent(id) => {
            let w = inventory::definition(id.get())?;
            if w.native.is_some() || w.model.is_none() {
                return None;
            }
            Some(weapon_paths(
                w,
                ModelInfo::new(key, w.equipment.weapon.get(), id.get(), None),
            ))
        }
        ModelKey::Armor(part, id) => STORE.with(|s| {
            let row = s
                .armor_series
                .iter()
                .find(|s| s.resolved_index == Some(u32::from(id)))?;
            if !row.parsed.enabled[part.table_index()] {
                return None;
            }
            let number = (!row.parsed.auto_model_id || armor_table_loaded())
                .then_some(row.resolved_model_id);
            let mut info = ModelInfo::new(key, 1 + part.table_index() as u16, 0, number);
            for entry in row.parsed.model_overrides.iter().filter(|v| v.part == part) {
                let paths = (
                    ModelPath::copy_from(entry.archive.as_deref()),
                    ModelPath::copy_from(entry.model.as_deref()),
                    ModelPath::copy_from(entry.chain.as_deref()),
                );
                if entry.gender == 0 {
                    (info.archive, info.model, info.chain) = paths;
                } else {
                    (info.female_archive, info.female_model, info.female_chain) = paths;
                }
            }
            Some(info)
        }),
    }
}

pub(super) unsafe extern "C" fn get(key: *const ModelKey, out: *mut ModelInfo) -> bool {
    if !on_game_thread() || key.is_null() || out.is_null() {
        return false;
    }
    let Some(info) = resolve(unsafe { *key }) else {
        return false;
    };
    unsafe { out.write(info) };
    true
}
