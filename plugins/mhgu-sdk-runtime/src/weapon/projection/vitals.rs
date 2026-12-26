//! Read GU's status panel on the game thread. No actor or cEquip is retained.
use super::{bound, global, projected, quest_equipment};
use crate::{
    gu::{gu, read},
    weapon::{inventory, local_hunter},
};
use mhgu_sdk::equipment_session::{NativeStatus, StatusValues};

fn local_scene() -> Option<(u8, bool)> {
    let scene = global(0x188ca48);
    if scene == 0 {
        return None;
    }
    // 276278 indexes the manager with 3F8398's local room slot.
    let slot = unsafe { read::<u32>(scene, 48) };
    if slot >= 4 {
        return None;
    }
    let quest = match unsafe { read::<u32>(scene, 28) } {
        2..=4 => false,
        5 | 6 | 8 => true, // 3F8634
        _ => return None,
    };
    Some((slot as u8, quest))
}

/// Low half: health. High half: stamina in displayed units. Zero: unavailable.
pub(super) extern "C" fn vitals() -> u32 {
    let Some((_, quest)) = local_scene() else {
        return 0;
    };
    let Some(personal) = inventory::hunter_equipment() else {
        return 0;
    };
    let (health, stamina) = unsafe {
        let actor = local_hunter();
        if quest && actor != 0 {
            // 62EBF0..62EC70 overrides both values on a quest. +5078 and
            // +5088 are the consumable gauges, not the status-page values.
            (
                read::<i16>(actor, 5080),
                (read::<f32>(actor, 5092) / 6.0) as i32,
            )
        } else {
            // 62EB04 reads the calculated cEquip fields, including meals.
            // Prefer the local hunter's live copy as in quest_equipment::status_stats.
            // GU keeps the personal values if the actor hasn't spawned yet.
            let live = inventory::actor_equipment(actor);
            let stats = if live != 0 { live } else { personal } + 4;
            (
                gu!(0xe173c, stats, 12) as i16,
                gu!(0xe173c, stats, 13) as i32 / 6,
            )
        }
    };
    if health <= 0 || !(1..=i32::from(u16::MAX)).contains(&stamina) {
        return 0;
    }
    u32::from(health as u16) | ((stamina as u32) << 16)
}

/// # Safety
/// Called on GU's game thread with a writable output or null. Only the live
/// local projection may supply equipment stats. Leave the output alone on failure.
pub(super) unsafe extern "C" fn status_values(out: *mut StatusValues) -> bool {
    if out.is_null() || !projected() {
        return false;
    }
    let Some((slot, _)) = local_scene() else {
        return false;
    };
    unsafe {
        let actor = local_hunter();
        if actor == 0
            || read::<u8>(actor, 4177) != slot
            || read::<u32>(actor, 5064) > 1
            || read::<u8>(actor, 5068) & 8 != 0
        {
            return false;
        }
        // 26FD90 binds cEquip back to its actor. During a refresh several
        // copies can still exist, so follow the actor's current pointer only.
        let equipment = inventory::actor_equipment(actor);
        if !bound(equipment) || read::<u32>(equipment, 1292) != actor {
            return false;
        }
        let source = quest_equipment::source(equipment);
        if !inventory::is_native_local(source) && !inventory::is_local_room(source) {
            return false;
        }

        out.write(values(equipment));
    }
    true
}

unsafe fn values(equipment: u32) -> StatusValues {
    unsafe {
        // 62EB04 / 62F138 read E1FE4's signed results. E3FF8 stores affinity
        // at index 16. DBF78 -> DEE34 -> E3750 preserves armor resistance
        // order: 175FF4 and 178B00 use 25 for ice (0x80), 26 for dragon (0x20).
        let value = |index| gu!(0xe173c, equipment + 4, index) as i16;
        StatusValues {
            attack: value(15),
            defense: value(21),
            affinity: value(16),
            elements: [value(17), value(18)],
            amounts: [value(19), value(20)],
            resistances: [value(22), value(23), value(24), value(25), value(26)],
        }
    }
}

// 56E810 resolves a name with the actual record type, row and upgrade. Copy
// the UTF-8 now so a menu never retains GU resource or weapon pointers.
unsafe fn weapon_name(record: u32) -> [u8; 96] {
    use core::ffi::{CStr, c_char};
    let mut name = [0; 96];
    unsafe {
        let ptr = if let Some(w) = crate::weapon::records::for_record(record) {
            w.definition.name.as_ptr()
        } else {
            let tables = global(0x1856b18);
            let packed = u32::from(read::<u16>(record, 4));
            let row = u32::from(read::<u16>(record, 6));
            if tables == 0 || !(7..=20).contains(&(packed & 31)) || row == 0 {
                return name;
            }
            let data = gu!(0x13c208, tables, packed & 31, row);
            if data == 0 {
                return name;
            }
            let vtable = read::<u32>(data, 0);
            if vtable == 0 {
                return name;
            }
            let get = read::<u32>(vtable, 188);
            if get == 0 {
                return name;
            }
            let get: unsafe extern "C" fn(u32, u32) -> *const c_char = core::mem::transmute(get);
            get(data, (packed >> 5) & 31)
        };
        if !ptr.is_null()
            && let Ok(s) = CStr::from_ptr(ptr).to_str()
        {
            let n = s.floor_char_boundary(s.len().min(name.len() - 1));
            name[..n].copy_from_slice(&s.as_bytes()[..n]);
        }
    }
    name
}

pub(super) unsafe extern "C" fn native_status(out: *mut NativeStatus) -> bool {
    if out.is_null() || !matches!(local_scene(), Some((_, false))) {
        return false;
    }
    let Some(eq) = inventory::hunter_equipment() else {
        return false;
    };
    unsafe {
        let health = gu!(0xe173c, eq + 4, 12) as i16;
        let stamina = gu!(0xe173c, eq + 4, 13) as i32 / 6;
        if health <= 0 || !(1..=i32::from(u16::MAX)).contains(&stamina) {
            return false;
        }
        out.write(NativeStatus {
            stats: values(eq),
            health: health as u16,
            stamina: stamina as u16,
            weapon: weapon_name(eq + 24),
        });
    }
    true
}
