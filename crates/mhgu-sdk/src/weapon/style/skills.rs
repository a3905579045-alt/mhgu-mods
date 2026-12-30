//! Opt-in equipment effects for actions owned by a style controller.
use super::action;
use crate::{equipment::modifiers::movement::StyleModifiers, service};

// EquipmentProjectionV1 returns a fixed-size weapon record. Keep style queries
// optional for old runtimes and leave that interface and the style ABI intact.
#[doc(hidden)]
#[repr(C)]
pub struct Service {
    pub modifiers: extern "C" fn(u32) -> StyleModifiers,
    pub bind_steps: extern "C" fn(u32, &action::Actions) -> bool,
    pub observe_guards: extern "C" fn(u32) -> bool,
}

const SERVICE: service::Endpoint<Service> =
    service::Endpoint::new(c"mhgu::StyleSkillsV1", *b"SSK1");

/// # Safety
/// Publish the resident table once on the GU startup thread.
#[doc(hidden)]
pub unsafe fn publish(api: &'static Service) -> bool {
    unsafe { SERVICE.publish(api) }
}

/// Select private steps whose horizontal root motion accepts the equipment
/// distance bonus. Evaluate the predicate once at registration, never in GU.
pub fn bind_evade_steps(style: u32, step: fn(u8) -> bool) -> bool {
    let Some(api) = (unsafe { SERVICE.find_on_game_thread() }) else {
        return false;
    };
    let mut steps = action::Actions::default();
    for id in 0..=u8::MAX {
        if step(id) {
            steps = steps.with(id);
        }
    }
    (api.bind_steps)(style, &steps)
}

/// Allow passive skill sampling to consult the style's private guard policies.
/// Both guard and in-place policies must be read-only, safe without a pending
/// hit, and defer effects to settlement. No contact or block is synthesized.
pub fn observe_guards(style: u32) -> bool {
    unsafe { SERVICE.find_on_game_thread() }.is_some_and(|api| (api.observe_guards)(style))
}

pub(super) fn movement(actor: u32) -> StyleModifiers {
    unsafe { SERVICE.find_on_game_thread() }
        .map(|s| (s.modifiers)(actor))
        .unwrap_or_default()
}
