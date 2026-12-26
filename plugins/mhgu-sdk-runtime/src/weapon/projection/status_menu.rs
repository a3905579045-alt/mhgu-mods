//! GU 1.4 personal status, reached from the two Start menu controllers.
//! The roster (794344) shares 672C88 and 673ADC but uses 672D98 for input.
//! Hook the personal dispatcher only, even when the roster selects our slot.
use super::{global, scene_menu};
use crate::gu::{gu, read};
use mhgu_sdk::equipment_session::STATUS;

pub(super) fn install(base: u32) {
    forge::install_hook!(base, update);
    forge::install_hook!(base, close_status);
    forge::install_hook!(base, details);
    forge::install_hook!(base, close_details);
    forge::install_hook!(base, destroy_menu);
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
        let session = global(0x188ca48);
        if session == 0 {
            return None;
        }
        let slot = unsafe { read::<u32>(session, 48) };
        if slot >= 4 {
            return None;
        }
        let actor = unsafe { crate::weapon::local_hunter() };
        if actor == 0 || u32::from(unsafe { read::<u8>(actor, 4177) }) != slot {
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
    scene_menu::close(owner, STATUS);
    original!(owner)
}

// Both derived menus release their widgets via the common base destructor.
#[forge::hook(offset = 0x66e3ac)]
unsafe fn destroy_menu(owner: u32) -> u32 {
    scene_menu::close(owner, scene_menu::DETAILS);
    scene_menu::close(owner, STATUS);
    original!(owner)
}
