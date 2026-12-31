//! Optional takeover of the local hunter's native menu controllers.
//! Ownership is scoped to one live GU controller. GU still creates and closes it.
use super::preview::{Host, Preview, State};
use super::{flags, global, projected, smithy_menu, status_menu};
use crate::{
    gu::{read, set},
    save::extension,
    weapon::{stats, trade},
};
use core::sync::atomic::{AtomicBool, Ordering};
use mhgu_sdk::{equipment_session as api, sync::Shared};

static ENABLED: AtomicBool = AtomicBool::new(false);
static CURRENT: Shared<Option<(u32, u32)>> = Shared::new(None);
// Separate ownership for two Start entries on the same controller. Providers
// that ignore the additional flag still receive a read-only STATUS request.
pub(super) const DETAILS: u32 = api::STATUS | api::EQUIPMENT_DETAILS;
static CANDIDATE: Shared<Option<api::Outfit>> = Shared::new(None);
static VIEWER: Shared<Option<(Host, Preview)>> = Shared::new(None);

unsafe extern "C" fn preview(candidate: *const api::Loadout) {
    CANDIDATE.with(|s| {
        *s = unsafe { candidate.as_ref() }.map(|&view| api::Outfit {
            view,
            ..Default::default()
        })
    });
}

unsafe extern "C" fn preview_outfit(candidate: *const api::Outfit) {
    CANDIDATE.with(|s| *s = unsafe { candidate.as_ref() }.copied());
}

fn origin(owner: u32, scene: u32) -> Option<Host> {
    match scene {
        api::ROOT => Some(Host::Box(owner)),
        api::SMITHY => Some(Host::Smithy(owner)),
        api::SHOP => Some(Host::Shop(owner)),
        _ => None,
    }
}

/// Called by the active native controller, outside all provider callbacks.
/// True means this frame already consumed the stock viewer's update.
pub(super) fn frame(owner: u32, scene: u32) -> bool {
    let Some(host) = origin(owner, scene) else {
        return false;
    };
    let mut viewer = match VIEWER.with(Option::take) {
        Some((current, viewer)) if current == host => viewer,
        Some((previous, mut viewer)) => {
            // A controller can replace another without an intervening idle frame.
            unsafe {
                viewer.close(previous);
            }
            Preview::default()
        }
        None => Preview::default(),
    };
    let candidate = CANDIDATE.with(|s| *s);
    let state = unsafe { viewer.frame(host, candidate.as_ref()) };
    VIEWER.with(|v| *v = Some((host, viewer)));
    matches!(state, State::Applied | State::Loading)
}

pub(super) fn close_viewer(owner: u32, scene: u32) {
    let Some(host) = origin(owner, scene) else {
        return;
    };
    if let Some((_, mut v)) = VIEWER.with(|s| s.take_if(|(h, _)| *h == host)) {
        unsafe {
            v.close(host);
        }
        CANDIDATE.with(|s| *s = None);
    }
}

extern "C" fn enable() -> bool {
    if !extension::registered() {
        return false;
    }
    if !ENABLED.swap(true, Ordering::AcqRel) {
        let base = forge::mem::text_addr();
        super::box_menu::install_shortcuts(base);
        status_menu::install(base);
        smithy_menu::install(base);
    }
    true
}

extern "C" fn stock(item: u16) -> u32 {
    if item == 0 || trade::item_record(item) == 0 {
        return 0;
    }
    trade::available(item)
}

unsafe extern "C" fn sharpness(curve: u8, out: *mut [u16; 7]) -> bool {
    if curve >= 164 || out.is_null() {
        return false;
    }
    let Some(row) = stats::sharpness_curve(curve) else {
        return false;
    };
    unsafe { out.write(row) };
    true
}

extern "C" fn weapon_name(kind: u16) -> *const core::ffi::c_char {
    crate::weapon::inventory::weapon_type(kind)
        .and_then(|(entry, _)| entry.weapon_name)
        .map_or(core::ptr::null(), |name| name.as_ptr())
}

pub(crate) fn publish_menus() {
    static ORDNANCE: extern "C" fn(u32) -> mhgu_sdk::equipment::modifiers::impact::Ordnance =
        super::modifiers::ordnance_modifiers;
    static MODELS: api::ProjectionServiceV2 = api::ProjectionServiceV2 {
        register: super::models::register,
        project: super::project_outfit,
        preview: preview_outfit,
    };
    static SERVICE: api::MenuService = api::MenuService {
        enable,
        balance: trade::balance,
        credit: trade::external_credit,
        stock,
        sharpness,
        preview,
        vitals: super::vitals::vitals,
        status_values: super::vitals::status_values,
        native_status: super::vitals::native_status,
        icon: crate::weapon::icon::resolve,
        weapon_name,
    };
    unsafe {
        api::publish_menus(&SERVICE);
        api::publish_projection(&super::PROJECTION);
        api::publish_projection_v2(&MODELS);
        api::publish_ordnance(&ORDNANCE);
    }
}

pub(super) fn reset() {
    if let Some((owner, scene)) = CURRENT.with(|s| *s) {
        close(owner, scene);
    }
}

pub(super) fn close(owner: u32, scene: u32) {
    close_viewer(owner, scene);
    if CURRENT
        .with(|current| current.take_if(|id| *id == (owner, scene)))
        .is_some()
        && let Some(listener) = extension::listener()
    {
        let mut page = api::Page::EMPTY;
        unsafe { (listener.menu)(api::CLOSED, 0, 0, &mut page) };
    }
}

// 3DDF1C: menu layout, rising edges + repeat for directions only.
// Do not forward held shoulder buttons as repeated tab/page changes.
pub(super) fn buttons() -> Option<u32> {
    let pad = global(0x188c670);
    (pad != 0).then(|| unsafe { read::<u32>(pad, 27644) | (read::<u32>(pad, 27700) & 0xf0) })
}

/// Keep GU's own exit, sounds and parent transition. Do not leak a pointer
/// click to another controller polling the same pad later in this frame.
pub(crate) fn native_back(original: impl FnOnce() -> u32) -> u32 {
    let pad = global(0x188c670);
    if pad == 0 {
        return original();
    }
    unsafe {
        let edges = read::<u32>(pad, 27644);
        set(pad, 27644, edges | 0x4000);
        let result = original();
        set(pad, 27644, edges);
        result
    }
}

pub(super) fn owns(owner: u32, scene: u32) -> bool {
    CURRENT.with(|s| *s == Some((owner, scene)))
}

pub(super) fn input(owner: u32, scene: u32, back: &mut bool) -> bool {
    if owner == 0 || !projected() {
        close(owner, scene);
        return false;
    }
    let (Some(listener), Some(keys)) = (extension::listener(), buttons()) else {
        close(owner, scene);
        return false;
    };
    let current = CURRENT.with(|s| *s);
    let opened = current == Some((owner, scene));
    if !opened && current.is_some() {
        reset();
    }
    let (origin, flags) = if scene == DETAILS {
        (api::STATUS, flags() | api::EQUIPMENT_DETAILS)
    } else {
        (scene, flags())
    };
    let event = if opened { api::INPUT } else { origin };
    let mut page = api::Page::EMPTY;
    // The edge which opened the native controller must not confirm a choice.
    let reply = unsafe { (listener.menu)(event, if opened { keys } else { 0 }, flags, &mut page) };
    super::commit();
    if reply == api::OVERLAY {
        CURRENT.with(|s| *s = Some((owner, scene)));
        true
    } else {
        close_viewer(owner, scene);
        CURRENT.with(|s| *s = None);
        *back = opened && reply == api::BACK;
        reply == api::DISMISS
    }
}
