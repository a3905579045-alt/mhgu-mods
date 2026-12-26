//! GU 1.4 personal status, reached from the two Start menu controllers.
//! The roster (794344) shares 672C88 and 673ADC but uses 672D98 for input.
//! Keep the personal controller and a remote player's read-only page separate.
use super::{fixed_outfit, local_scene, scene_menu};
use crate::gu::{gu, read};
use crate::weapon::profile::public;
use mhgu_sdk::{equipment_session::STATUS, sync::Shared};

pub(super) fn install(base: u32) {
    forge::install_hook!(base, update);
    forge::install_hook!(base, close_status);
    forge::install_hook!(base, details);
    forge::install_hook!(base, close_details);
    forge::install_hook!(base, destroy_menu);
    if public::enabled() {
        forge::install_hook!(base, roster);
        forge::install_hook!(base, roster_input);
    }
}

// The GU controller owns the selection. A scene transition also changes
// the source of the displayed equipment, even if the slot stays the same.
static ROSTER: Shared<Option<(u32, u32, bool)>> = Shared::new(None);

pub(in crate::weapon) fn close_roster(slot: Option<u32>) {
    let old = ROSTER.with(|p| p.take_if(|current| slot.is_none_or(|i| i == current.1)));
    if let Some((_, slot, _)) = old {
        public::close(slot);
    }
}

fn close_owner(owner: u32) {
    if ROSTER.with(|r| r.is_some_and(|current| current.0 == owner)) {
        close_roster(None);
    }
}

unsafe fn roster_target(owner: u32) -> Option<(u32, u32, bool)> {
    unsafe {
        if !matches!(read::<u32>(owner, 152), 3 | 4) || read::<u32>(owner, 112) != 0 {
            return None;
        }
        let (local, quest) = local_scene()?;
        let slot = read::<u8>(owner, 1718);
        let list = gu!(0x65cb3c, owner, 46);
        (slot != local && list != 0 && read::<u32>(list, 96) == 0 && !fixed_outfit()).then_some((
            owner,
            u32::from(slot),
            quest,
        ))
    }
}

// GU selects the member, handles switching to a Palico and closes on B.
// Its own status is always initialized underneath, including on fallback.
#[forge::hook(offset = 0x794344)]
unsafe fn roster(owner: u32) -> u32 {
    let out = original!(owner);
    let target = unsafe { roster_target(owner) };
    let current = ROSTER.with(|r| *r);
    if current != target {
        close_roster(None);
    }
    if let Some((_, slot, quest)) = target {
        let keys = if current == target {
            scene_menu::buttons().unwrap_or(0)
        } else {
            0
        };
        if public::inspect(slot, quest, keys) {
            ROSTER.with(|r| *r = target);
        } else {
            close_roster(None);
        }
    }
    out
}

#[forge::hook(offset = 0x672d98)]
unsafe fn roster_input(owner: u32) -> u32 {
    if ROSTER.with(|p| {
        p.is_some_and(|(id, slot, _)| {
            id == owner && slot == u32::from(unsafe { read::<u8>(owner, 1718) })
        })
    }) {
        return 0;
    }
    original!(owner)
}

fn hide_hint() {
    let hide: unsafe extern "C" fn() -> u32 =
        unsafe { core::mem::transmute(forge::mem::text_addr() + 0x65e794) };
    unsafe { hide() };
}

// Both Start controllers enter with +88 == 0. Keep it there for the
// lifetime of the overlay so a fallback always initializes GU's widgets.
fn page(owner: u32, scene: u32) -> Option<u32> {
    if unsafe { read::<u32>(owner, 88) } != 0 {
        return None;
    }
    let opened = scene_menu::owns(owner, scene);
    if scene == STATUS && !opened {
        // 672B98 gets the target from the local actor, not the roster.
        let (slot, _) = local_scene()?;
        let actor = unsafe { crate::weapon::local_hunter() };
        if actor == 0 || unsafe { read::<u8>(actor, 4177) } != slot {
            return None;
        }
    }
    let mut back = false;
    if scene_menu::input(owner, scene, &mut back) {
        if !opened {
            hide_hint();
        }
        return Some(0);
    }
    if !opened || !(back || scene_menu::buttons().is_some_and(|keys| keys & 0x4000 != 0)) {
        return None;
    }

    // 673ADC can call 632EE8 even on Cancel (+140), and reads cursors
    // that only the stock window initializes. Use the same close methods
    // as forced Start exit and return GU's parent transition directly.
    unsafe {
        if scene == STATUS {
            hide_hint();
        }
        gu!(0x54f260, 0, 2);
        if scene == STATUS {
            gu!(0x672dac, owner);
        } else {
            gu!(0x674794, owner);
        }
    }
    Some(2)
}

// 790414 case 9 / 677EE0 case 7. Claim before 672C88 -> 632EE8 ->
// 631430 copies the original cEquip (+1292 included) and recalculates
// stats against its actor. A private quest hunter owns a different cEquip.
#[forge::hook(offset = 0x672b98)]
unsafe fn update(owner: u32) -> u32 {
    page(owner, STATUS).unwrap_or_else(|| original!(owner))
}

// 790414 case 10 / 677EE0 case 8.
#[forge::hook(offset = 0x67443c)]
unsafe fn details(owner: u32) -> u32 {
    page(owner, scene_menu::DETAILS).unwrap_or_else(|| original!(owner))
}

// Forced exit through 66FF3C -> vtable +120 (79119C or 6783BC).
#[forge::hook(offset = 0x674794)]
unsafe fn close_details(owner: u32) -> u32 {
    scene_menu::close(owner, scene_menu::DETAILS);
    original!(owner)
}

#[forge::hook(offset = 0x672dac)]
unsafe fn close_status(owner: u32) -> u32 {
    close_owner(owner);
    scene_menu::close(owner, STATUS);
    original!(owner)
}

// Both derived menus release their widgets via the common base destructor.
#[forge::hook(offset = 0x66e3ac)]
unsafe fn destroy_menu(owner: u32) -> u32 {
    close_owner(owner);
    scene_menu::close(owner, scene_menu::DETAILS);
    scene_menu::close(owner, STATUS);
    original!(owner)
}
