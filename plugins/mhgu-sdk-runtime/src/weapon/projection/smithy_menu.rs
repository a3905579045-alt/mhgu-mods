//! GU 1.4. Village dialogue (6CE4B8) and the two-choice counter (6EDCD8)
//! both use 55E4F8. Cases 2 and 3 construct uUIArmsShop and uUIBlackSmith.
//! Leave the counter, item shops (4/5/29) and Palico smithy (17) alone.
//!
//! Both dispatchers take the owner in r0. The pad at [base + 0x188C670]
//! supplies pressed (+27644) and repeat (+27700). The smithy also caches
//! pressed, pressed | repeat and held (+27636) at owner +108/+112/+116.
//! Only an overlay BACK request adds a scoped Cancel during GU’s own update.
use super::scene_menu;
use crate::gu::{gu, read};
use core::sync::atomic::{AtomicBool, Ordering};
use mhgu_sdk::{equipment_session as api, sync::Shared};

// trade::install already hooks both updates before the optional menu service
// is published. A trade registration alone must never opt in to scene input.
static ENABLED: AtomicBool = AtomicBool::new(false);

// 6E814C and 6F0F84 leave only the list, page counter and signboard visible.
// Save identities for comparison only. Never dereference a previous frame's panel.
const PANELS: [u32; 3] = [0, 1, 4];
static HIDDEN: Shared<Option<(u32, [u32; 3])>> = Shared::new(None);

pub(super) fn reset() {
    HIDDEN.with(|hidden| *hidden = None);
}

fn close(owner: u32, scene: u32) {
    HIDDEN.with(|hidden| hidden.take_if(|id| id.0 == owner));
    scene_menu::close(owner, scene);
}

unsafe fn panel(owner: u32, slot: u32) -> u32 {
    unsafe {
        if slot < read::<u32>(owner, 48) && read::<u32>(owner, 52) != 0 {
            gu!(0x65cb3c, owner, slot)
        } else {
            0
        }
    }
}

unsafe fn restore(owner: u32) {
    let Some((_, panels)) = HIDDEN.with(|h| h.take_if(|id| id.0 == owner)) else {
        return;
    };
    for (slot, old) in PANELS.into_iter().zip(panels) {
        if old != 0 && unsafe { panel(owner, slot) } == old {
            unsafe { gu!(0x65cb48, owner, slot) };
        }
    }
}

unsafe fn consume(owner: u32, scene: u32, back: &mut bool) -> bool {
    if !scene_menu::input(owner, scene, back) {
        unsafe { restore(owner) };
        return false;
    }
    if !HIDDEN.with(|h| h.is_some_and(|id| id.0 == owner)) {
        let panels = PANELS.map(|slot| unsafe {
            let current = panel(owner, slot);
            if current == 0 || read::<u8>(current, 24) == 0 {
                return 0;
            }
            gu!(0x65cb74, owner, slot);
            current
        });
        HIDDEN.with(|h| *h = Some((owner, panels)));
    }
    true
}

/// Called only outside the existing trade catalogue. None lets trade/menu
/// invoke the original exactly once. Some contains the final ARM r0.
pub(in crate::weapon) unsafe fn update(
    owner: u32,
    scene: u32,
    original: impl FnOnce() -> u32,
) -> Option<u32> {
    if !ENABLED.load(Ordering::Acquire) {
        return None;
    }
    let (kind, root, exit, viewer) = match scene {
        // 6F0038 -> vtable 177D988 + 0x24 -> 6F1AE8
        api::SMITHY => (3, 1, 8, 12816),
        // 6E7B4C -> vtable 177D838 + 0x24 -> 6E8558
        api::SHOP => (2, 2, 7, 2016),
        _ => return None,
    };
    unsafe {
        // 70E7B0 stores the facility ID at +56. +4 packs several substates.
        if owner == 0 || read::<u8>(owner, 56) != kind {
            return None;
        }
        let phase = read::<u8>(owner, 4);
        if phase < root {
            // GU builds its cursor and plays the opening sound. Open on this
            // same frame so the entry edge cannot confirm the first recipe.
            let out = original();
            if read::<u8>(owner, 4) == root {
                consume(owner, scene, &mut false);
            }
            return Some(out);
        }
        if phase == exit {
            // GU releases the viewer and calls virtual +0x40 -> 70E888.
            close(owner, scene);
            return None;
        }
        if phase != root {
            return None;
        }
        if scene == api::SMITHY {
            // 6F1AF8 gives a pending native dialog priority over facility input.
            let busy: unsafe extern "C" fn() -> u32 =
                core::mem::transmute(forge::mem::text_addr() + 0x65d9e8);
            if busy() != 0 {
                restore(owner);
                scene_menu::close(owner, scene);
                return None;
            }
        }
        let mut back = false;
        if !consume(owner, scene, &mut back) {
            if back {
                return Some(scene_menu::native_back(original));
            }
            // Pass B through untouched. GU changes phase and releases the
            // parent counter's lock itself, then closes on the next update.
            return None;
        }

        // Preserve the common update tail (6F2628 / 6E9320) on consumed
        // frames. The return value is the viewer tick, not a menu result.
        let state = (read::<u32>(owner, 12) & 7).wrapping_sub(1);
        if state > 1 {
            return Some(state);
        }
        let viewer = read::<u32>(owner, viewer);
        Some(if viewer == 0 || scene_menu::frame(owner, scene) {
            0
        } else {
            gu!(0x4ad0e8, viewer)
        })
    }
}

// Forced scene teardown can bypass the B/exit phases. Both deleting
// destructors (6E7DF4 / 6F085C) also enter these class-specific destructors.
#[forge::hook(offset = 0x6e7c3c)]
unsafe fn destroy_shop(owner: u32) -> u32 {
    close(owner, api::SHOP);
    original!(owner)
}

#[forge::hook(offset = 0x6f02fc)]
unsafe fn destroy_smithy(owner: u32) -> u32 {
    close(owner, api::SMITHY);
    original!(owner)
}

pub(super) fn install(base: u32) {
    forge::install_hook!(base, destroy_shop);
    forge::install_hook!(base, destroy_smithy);
    ENABLED.store(true, Ordering::Release);
}
