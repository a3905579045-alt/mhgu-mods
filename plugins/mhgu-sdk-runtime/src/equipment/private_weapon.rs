//! Private rWeaponXXBaseData and rWeaponXXLevelData rows for one live cEquip.
//! GU still runs the class-specific getters, including 0xDEE34 and 0xE1FE4.
//! Neither the registry nor the native equipment tables are patched.
use super::tables::{self, BaseVariant};
use crate::gu::{gu, read, set};
use crate::weapon::projection::Projected;
use alloc::{boxed::Box, collections::BTreeMap};
use core::sync::atomic::{
    AtomicBool,
    Ordering::{Acquire, Release},
};
use mhgu_sdk::{
    equipment_session::{BattleReply, WeaponData},
    sync::Shared,
    weapon::WeaponKind,
};

// The table pointers are handed to GU. Keep the allocation stable and retire
// the private stats, independent style and native rows in one operation.
struct Binding {
    projected: Projected,
    base: [u32; 10],
    level: [u32; 26],
    sharpness: [u16; 7],
}

static BINDINGS: Shared<BTreeMap<u32, Box<Binding>>> = Shared::new(BTreeMap::new());
static LIVE: AtomicBool = AtomicBool::new(false);

pub(crate) fn active() -> bool {
    LIVE.load(Acquire)
}

/// Read a value without borrowing across native calls or plugin callbacks.
pub(crate) fn get<T>(eq: u32, read: impl FnOnce(&Projected) -> T) -> Option<T> {
    if !active() {
        return None;
    }
    BINDINGS.with(|map| Some(read(&map.get(&eq.checked_add(24)?)?.projected)))
}

pub(crate) fn update_stats(eq: u32, reply: &BattleReply) -> bool {
    BINDINGS.with(|map| {
        let Some(binding) = map.get_mut(&(eq + 24)) else {
            return false;
        };
        let view = &mut binding.projected.view;
        view.attack = reply.attack;
        view.affinity = reply.affinity;
        view.defense = reply.defense;
        view.amounts = reply.amounts;
        true
    })
}

pub(crate) fn install(base: u32) {
    // 0x13F03C resolves a part. All 14 base vtables call 127070 at +216.
    super::wide::install_base_query(base);
    forge::install_hook!(base, weapon_level);
    super::enable_exact_sharpness();
    super::traits::enable_chaotic_query();
}

pub(super) fn base_for_record(record: u32) -> Option<u32> {
    if !active() {
        return None;
    }
    BINDINGS.with(|rows| rows.get(&record).map(|r| r.base.as_ptr() as u32))
}

#[forge::hook(offset = 0x127070)]
unsafe fn weapon_level(base: u32, level: u32) -> u32 {
    if active()
        && let Some(row) = BINDINGS.with(|rows| {
            rows.values()
                .find(|w| w.base.as_ptr() as u32 == base)
                .map(|w| w.level.as_ptr() as u32)
        })
    {
        return row;
    }
    original!(base, level)
}

pub(super) fn boundary(level: u32, colour: usize) -> Option<u16> {
    if !active() {
        return None;
    }
    BINDINGS.with(|rows| {
        let r = rows.values().find(|w| w.level.as_ptr() as u32 == level)?;
        (r.sharpness[6] != 0).then_some(r.sharpness[colour])
    })
}

pub(crate) fn remove(eq: u32) {
    if active() {
        BINDINGS.with(|rows| {
            rows.remove(&(eq + 24));
            LIVE.store(!rows.is_empty(), Release);
        })
    }
}

// Validate indices used by GU's class-specific getters before binding the row.
// These are runtime table bounds, independent of the producer's content schema.
pub(crate) fn valid(tables: u32, kind: u16, weapon: &WeaponData) -> bool {
    let table_has = |offset: u32, index: u8| unsafe {
        let table = read::<u32>(tables, offset);
        table != 0 && read::<u32>(table, 108) != 0 && u32::from(index) < read::<u32>(table, 100)
    };
    let level = &weapon.level;
    if !(1..=32).contains(&level.level)
        || level.slots > 3
        || weapon.special > 3
        || weapon.named > 1
        || weapon.negative_affinity > 100
        || (weapon.negative_affinity > 0 && weapon.special != 3)
    {
        return false;
    }
    if weapon
        .parameters
        .iter()
        .enumerate()
        .any(|(i, p)| p.key != 0 && weapon.parameters[..i].iter().any(|k| k.key == p.key))
    {
        return false;
    }
    if !matches!(kind, 11 | 13 | 17) {
        if level.kire_level > 12 {
            return false;
        }
        if weapon.sharpness == [0; 7] {
            if !table_has(252, level.kire_type) {
                return false;
            }
        } else if weapon.sharpness[6] != 450 || !weapon.sharpness.is_sorted() {
            return false;
        }
    }
    match kind {
        11 | 13 => {
            if level.deviation > 6 || level.reload_speed > 7 || level.recoil > 8 {
                return false;
            }
            let offset = if kind == 11 { 264 } else { 256 };
            let attach = weapon.modifications & !8;
            if !(matches!(attach, 0 | 4) || attach == if kind == 11 { 16 } else { 2 }) {
                return false;
            }
            let mut seen = [false; 75];
            for id in level.special_shots {
                if !table_has(offset, id) {
                    return false;
                }
                if id == 0 {
                    continue;
                }
                let shot = unsafe {
                    let table = read::<u32>(tables, offset);
                    read::<u8>(read::<u32>(table, 108), 8 * u32::from(id) + 4)
                };
                if shot >= 74 || seen[shot as usize] {
                    return false;
                }
                seen[shot as usize] = true;
                if shot < 33 {
                    // GU tracks special fire separately from ordinary ammo unlocks.
                    if level.load_shell_count[shot as usize] == 0 {
                        return false;
                    }
                } else if !level.unique_shell.contains(&shot) {
                    return false;
                }
            }
            level.unique_shell.iter().all(|id| (33..=74).contains(id))
                && level.load_enable_shell.iter().all(|v| *v <= 1)
        }
        15 => weapon.extra <= 5,
        16 => weapon.extra <= 2 && (0..=4).contains(&level.element_value2_or_extra),
        17 => {
            level.arc_shot <= 2
                && (2..=4).contains(&level.charge_levels)
                && level.charge_shots.iter().all(|n| *n <= 20)
                && level.coatings.iter().all(|n| *n <= 2)
        }
        18 => weapon.extra <= 9,
        19 => u8::try_from(level.element_value2_or_extra).is_ok_and(|id| table_has(452, id)),
        20 => {
            let [id, lv, attack, stamina, speed, ..] = weapon.insect;
            // GU 145D24 allows all 3 points per normal level in one element
            // (Lv.12 = 36). DD7F4 also seeds special kinsects with 16 or 20.
            id != 0
                && table_has(268, id)
                && table_has(272, lv)
                && table_has(276, attack.max(stamina).max(speed))
                && weapon.insect[5..].iter().all(|&n| n <= 36)
        }
        21 => weapon.extra <= 1,
        _ => true,
    }
}

pub(crate) fn bind(eq: u32, projected: &Projected) -> bool {
    let view = &projected.view;
    let part = view.parts[0];
    let Some(desc) = part
        .kind
        .checked_sub(7)
        .and_then(|v| u8::try_from(v).ok())
        .and_then(WeaponKind::from_gu)
        .and_then(tables::weapon_table)
    else {
        return false;
    };
    let source = view.weapon;
    let mut rows = Box::new(Binding {
        projected: *projected,
        base: [0; 10],
        level: [0; 26],
        sharpness: source.sharpness,
    });
    let base = rows.base.as_mut_ptr() as u32;
    let level = rows.level.as_mut_ptr() as u32;
    unsafe {
        let mgr = read::<u32>(forge::mem::text_addr(), 0x1856b18);
        if mgr == 0 || read::<u32>(mgr, 80 + desc.s_equip_slot as u32 * 4) == 0 {
            return false;
        }
        let original = gu!(0x13c208, mgr, part.kind.into(), part.row.into());
        if original == 0 {
            return false;
        }
        core::ptr::copy_nonoverlapping(
            original as *const u8,
            base as *mut u8,
            desc.base_fns.stride,
        );
        if view.appearances[0] != 0 {
            let skin = gu!(0x13c208, mgr, part.kind.into(), view.appearances[0].into());
            if skin == 0 {
                return false;
            }
            // Only the mesh and its tint are cosmetic. Do not copy its type,
            // level index, element, sound, special skill, or class-specific byte.
            set(base, 8, read::<u16>(skin, 8));
            let color = match desc.base_variant {
                BaseVariant::Bowgun => 21,
                BaseVariant::Standard => 22,
                BaseVariant::ExtraByte => 23,
            };
            set(base, color, read::<u8>(skin, color));
        }
        if desc.base_variant != BaseVariant::Bowgun {
            set(base, 21, view.elements[0] as u8);
        }
        if desc.base_variant == BaseVariant::ExtraByte {
            set(base, 22, source.extra);
        }
        let special = if desc.base_variant == BaseVariant::Bowgun {
            25
        } else {
            27
        };
        set(base, special - 1, source.named);
        set(base, special, source.special);
        // Use the native constructor for its exact vtable. 104 is the largest
        // native level stride. The private row has no global index or lifetime.
        gu!(desc.level_fns.ctor, level);
        tables::write_weapon_level(level, desc.level_variant, 0, part.row as u8, &source.level);
    }
    BINDINGS.with(|map| {
        map.insert(eq + 24, rows);
        LIVE.store(true, Release);
    });
    true
}
