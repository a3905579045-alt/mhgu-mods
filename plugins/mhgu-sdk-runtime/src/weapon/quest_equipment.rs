//! GU equipment owned by an expanded quest hunter.
use super::{
    gu, inventory, party, profile, projection, projection::Projected, read, records, resource, set,
};
use alloc::{boxed::Box, collections::BTreeMap};
use core::cell::UnsafeCell;
use mhgu_sdk::sync::Shared;

pub(super) struct Equipment(Box<UnsafeCell<[u32; 344]>>);

impl Equipment {
    pub(super) fn address(&self) -> u32 {
        self.0.get() as u32
    }

    // GU owns the seven slot scratch buffers. Always initialize and copy them
    // before replacing either a single weapon or the entire private loadout.
    unsafe fn copy_from(source: u32) -> Self {
        let equipment = Self(Box::new(UnsafeCell::new([0; 344])));
        let dest = equipment.address();
        unsafe {
            gu!(0x26e354, dest);
            gu!(0x26e600, dest, source);
            set(dest, 1292, 0u32); // Never inherit the source actor.
        }
        equipment
    }

    unsafe fn recalculate(&self) {
        let dest = self.address();
        unsafe {
            gu!(0x26e580, dest, 1);
            gu!(0x26fc24, dest);
        }
    }

    pub(super) unsafe fn projected(source: u32, view: &Projected) -> Option<Self> {
        let equipment = unsafe { Self::copy_from(source) };
        if !unsafe { projection::fill(equipment.address(), view) } {
            return None;
        }
        unsafe { equipment.recalculate() };
        Some(equipment)
    }

    unsafe fn new(source: u32, weapon: records::DisplayEquipment) -> Self {
        let equipment = unsafe { Self::copy_from(source) };
        let dest = equipment.address();
        unsafe {
            gu!(0xe1018, dest + 4, 0, 0xffff); // This record has no box index.
            if weapon.definition.native.is_some() {
                weapon.project_native(dest);
            } else {
                weapon.write_payload(dest + 24, 7);
                set(dest, 1236, 0u8);
                set(dest, 1241, 0u8);
            }
            records::remember(dest, Some(weapon));
            equipment.recalculate();
        }
        equipment
    }
}

impl Drop for Equipment {
    fn drop(&mut self) {
        projection::forget(self.address());
        records::remember(self.address(), None);
        unsafe { gu!(0x26e50c, self.address()) };
    }
}

// Resource handles keep their path for the lifetime of the game.
fn quest_archive(kind: usize, slot: usize) -> &'static core::ffi::CStr {
    use core::ffi::CStr;
    static PATHS: Shared<[[Option<&'static CStr>; 8]; 15]> = Shared::new([[None; 8]; 15]);
    PATHS.with(|paths| {
        *paths[kind][slot].get_or_insert_with(|| {
            let suffix = ["", "_m", "_m0", "_m1", "_m2", "_m3", "_m4", "_m5"][slot];
            let path =
                alloc::ffi::CString::new(alloc::format!(r"arc\player\quest\w{kind:02}{suffix}"))
                    .unwrap();
            Box::leak(path.into_boxed_c_str())
        })
    })
}

struct Creation {
    manager: u32,
    slot: u32,
    original: Option<u32>,
    plan: Option<party::Plan>,
    equipment: Option<Equipment>,
}

// 275A68 synchronously registers the new hunter in the manager before
// 26FD90 binds cEquip. Construction and destruction both run on GU's thread.
static CREATING: Shared<Option<Creation>> = Shared::new(None);
static OWNED: Shared<BTreeMap<u32, (u32, Equipment)>> = Shared::new(BTreeMap::new());

// Character load can precede actor creation. In the village, swap only the live
// actor's pointer and let GU's normal part queue refresh all six visible models.
pub(super) fn refresh(view: Option<&Projected>) -> bool {
    let actor = unsafe { super::local_hunter() };
    if actor == 0 {
        return true;
    }
    let old = unsafe { inventory::actor_equipment(actor) };
    let base = source(old);
    if old == 0
        || unsafe { read::<u32>(actor, 5064) } > 1
        || (inventory::hunter_equipment() != Some(base)
            && !unsafe { inventory::is_local_room(base) })
    {
        return false;
    }
    if old != base && !projection::bound(old) {
        return false;
    }
    let dest = if let Some(view) = view {
        let Some(next) = (unsafe { Equipment::projected(base, view) }) else {
            return false;
        };
        let dest = next.address();
        OWNED.with(|owned| owned.insert(dest, (base, next)));
        dest
    } else {
        base
    };
    unsafe {
        // GU recalculates the original record before an online send, even
        // after this actor has left. It no longer owns the original record.
        if old == base && dest != base && read::<u32>(base, 1292) == actor {
            gu!(0x26fd90, base, 0);
        }
        set(actor, 5060, dest);
        gu!(0x26fd90, dest, actor);
        super::model::refresh_weapon(actor, dest + 24);
        for part in 1..6 {
            gu!(0x2861c4, actor, dest + 24 + 44 * part);
        }
    }
    if old != base {
        drop(OWNED.with(|owned| owned.remove(&old)));
    }
    true
}

pub(super) fn source(equipment: u32) -> u32 {
    OWNED.with(|owned| {
        owned
            .get(&equipment)
            .map_or(equipment, |(source, _)| *source)
    })
}

// 632EE8 opens the status panel with the original cEquip. Quest buffs
// update the hunter's private copy. Resolve it on every redraw so the UI
// never retains a pointer past hunter destruction.
#[forge::hook(offset = 0x62eb04)]
unsafe fn status_stats(panel: u32, equipment: u32) -> u32 {
    let current = OWNED.with(|owned| {
        owned.iter().find_map(|(&quest, &(source, _))| {
            (source == equipment && equipment != 0).then_some(quest)
        })
    });
    original!(panel, current.unwrap_or(equipment))
}

#[forge::hook(offset = 0x26e600)]
unsafe fn copy_equipment(dest: u32, equipment: u32) -> u32 {
    // For example, 2776F4 copies back the human loadout before switching to
    // Prowler. Reproduce GU's copy of the original record to itself.
    let equipment = if source(equipment) == dest
        || (projection::bound(equipment)
            && (inventory::hunter_equipment() == Some(dest)
                || unsafe { inventory::is_local_room(dest) }))
    {
        dest
    } else {
        equipment
    };
    let result = original!(dest, equipment);
    unsafe { profile::copy_departure(dest, equipment) };
    result
}

#[forge::hook(offset = 0x27697c)]
unsafe fn recreate_hunter(manager: u32, actor: u32, equipment: u32) -> u32 {
    // GU destroys the actor before reading the incoming equipment again.
    let source = source(equipment);
    party::recreate(manager, actor, source, || original!(manager, actor, source))
}

#[forge::hook(offset = 0x275a68)]
unsafe fn create_hunter(manager: u32, slot: u32, kind: u32, source: u32) -> u32 {
    if kind > 1 || slot >= 4 || unsafe { read::<u32>(manager, 28 + slot * 4) } != 0 {
        if slot < 4 && kind <= 1 {
            party::discard(slot as usize);
        }
        return original!(manager, slot, kind, source);
    }
    let plan = if kind == 0 {
        party::consume(manager, slot, source)
    } else {
        party::discard(slot as usize);
        None
    };
    // An explicit simulation owns its loadout even if seeded from the player's cEquip.
    let view = if plan.is_none() {
        projection::selected(slot, source)
    } else {
        None
    };
    let equipment = if let Some(projected) = &view {
        if projected.view.weapon.registered_kind != 0 {
            for bank in 0..3 {
                resource::load(0x2124df0, quest_archive(0, bank));
            }
        }
        let Some(equipment) = (unsafe { Equipment::projected(source, projected) }) else {
            projection::unavailable();
            return original!(manager, slot, kind, source);
        };
        Some(equipment)
    } else if kind != 0 {
        return original!(manager, slot, kind, source);
    } else {
        let weapon = match plan {
            Some(plan) => plan.weapon,
            None => unsafe {
                records::display(source).or_else(|| profile::quest_display(manager, slot, source))
            },
        };
        weapon
            .filter(|w| w.definition.native.is_some() || !w.definition.kind.ranged)
            .map(|weapon| {
                let class = weapon.definition.native.map_or(0, |n| usize::from(n.kind));
                let style = if weapon.definition.native.is_some() {
                    usize::from(unsafe { read::<u8>(source, 1241) }).min(5)
                } else {
                    0
                };
                for bank in [0, 1, style + 2] {
                    resource::load(0x2124df0, quest_archive(class, bank));
                }
                unsafe { Equipment::new(source, weapon) }
            })
    };
    let dest = equipment.as_ref().map_or(source, Equipment::address);
    let previous = CREATING.with(|pending| {
        pending.replace(Creation {
            manager,
            slot,
            original: view.map(|_| source),
            plan,
            equipment,
        })
    });
    let actor = original!(manager, slot, kind, dest);
    let unused = CREATING.with(|pending| core::mem::replace(pending, previous));
    if actor == 0
        && let Some(plan) = unused.as_ref().and_then(|c| c.plan)
    {
        party::failed(manager, slot, plan);
    }
    drop(unused);
    if kind == 0 && actor != 0 && view.is_some() {
        projection::enter(actor, dest);
    }
    actor
}

#[forge::hook(offset = 0x26fd90)]
unsafe fn bind_equipment(source: u32, actor: u32) -> u32 {
    let creation = CREATING.with(|pending| {
        if pending.as_ref().is_some_and(|c| {
            actor != 0 && unsafe { read::<u32>(c.manager, 28 + 4 * c.slot) } == actor
        }) {
            pending.take()
        } else {
            None
        }
    });
    let Some(Creation {
        manager,
        slot,
        original: previous,
        plan,
        equipment,
    }) = creation
    else {
        let result = original!(source, actor);
        unsafe { profile::bind_room(source, actor) };
        return result;
    };
    party::attach(manager, slot as usize, actor, plan);
    let Some(equipment) = equipment else {
        return original!(source, actor);
    };
    // 27697C can copy a temporary outfit (including the retired hunter at
    // +1292) back to the local record. GU would rebind it here, but for a
    // private loadout only the copy owns the new actor. 227D68 still calls
    // 26FC24 on the original before sending, even when it has no owner.
    if let Some(base) = previous {
        unsafe { gu!(0x26fd98, base) };
    }
    let dest = equipment.address();
    OWNED.with(|owned| owned.insert(dest, (previous.unwrap_or(source), equipment)));
    unsafe { set(actor, 5060, dest) };
    original!(dest, actor)
}

#[forge::hook(offset = 0x27a858)]
unsafe fn destroy_hunter(actor: u32) -> u32 {
    projection::leave(actor);
    unsafe { crate::weapon::style::controller::retire(actor) };
    party::retire(actor);
    profile::forget_hunter(actor);
    crate::weapon::model::forget_actor(actor);
    let equipment = unsafe { read::<u32>(actor, 5060) };
    let result = original!(actor);
    let owned = OWNED.with(|owned| owned.remove(&equipment));
    drop(owned);
    result
}

pub(super) fn install(base: u32) {
    forge::install_hook!(base, status_stats);
    forge::install_hook!(base, copy_equipment);
    forge::install_hook!(base, recreate_hunter);
    forge::install_hook!(base, create_hunter);
    forge::install_hook!(base, bind_equipment);
    forge::install_hook!(base, destroy_hunter);
}
