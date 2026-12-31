//! Select a registered weapon model's skeletal clip at GU's part update.

use crate::{
    hunter::Hunter,
    memory::{Field, entry},
    service,
};
use core::ffi::CStr;

const SERVICE: service::Endpoint<Service> =
    service::Endpoint::new(c"mhgu::WeaponPartMotion", *b"WPMT");

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Pose {
    /// Borrowed hunter identity for looking up the style's own state.
    pub actor: u32,
    /// Decoded hunter motion request, including the style's private requests.
    pub motion: u32,
    /// Visual drawn pose, including the hand-held phase of native sharpening.
    pub drawn: bool,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Clip {
    pub bank: u8,
    pub slot: u8,
}

impl Clip {
    pub const NONE: Self = Self {
        bank: u8::MAX,
        slot: 0,
    };
}

/// Local transform of the primary weapon relative to a hunter joint.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Socket {
    pub joint: u32,
    pub offset: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: f32,
    /// Whether the part clip inherits the hunter's incoming motion blend.
    pub blend_motion: bool,
}

impl Socket {
    /// Leave GU's attachment, including its cached transform, untouched.
    pub const NATIVE: Self = Self {
        joint: u32::MAX,
        offset: [0.; 3],
        rotation: [0., 0., 0., 1.],
        scale: 1.,
        blend_motion: true,
    };
}

/// A GU weapon attachment row, relative to the joint selected by the grip.
pub struct Mount {
    pub offset: [f32; 3],
    pub angles_degrees: [f32; 3],
}

/// Read the primary part's native mount, including its model-specific carry type.
///
/// # Safety
/// Call during the part's socket callback with a grip supported by this weapon.
pub unsafe fn primary_mount(hunter: Hunter<'_>, grip: u8) -> Option<Mount> {
    let part = hunter.primary_weapon_part()?.object();
    let actor = hunter.actor_address();
    if part.get::<u32>(Field::at(48)) != actor {
        return None;
    }
    let kind = part.get::<u32>(Field::at(5072));
    let lookup: unsafe extern "C" fn(u32, u32, u32, u32) -> *const f32 =
        unsafe { core::mem::transmute(entry(0x308334)) };
    let row = unsafe { lookup(part.addr(), actor, kind, grip.into()) };
    if row.is_null() {
        return None;
    }
    Some(Mount {
        offset: unsafe { row.cast::<[f32; 3]>().read() },
        angles_degrees: unsafe { row.add(4).cast::<[f32; 3]>().read() },
    })
}

pub struct Motions {
    /// Select the parent for the displayed part frame and the hunter blend
    /// remaining. Adjacent keys attached to different joints cannot be
    /// interpolated in local space.
    pub socket: Option<extern "C" fn(Pose, f32, f32) -> Socket>,
    pub banks: &'static [&'static CStr],
    pub select: extern "C" fn(Pose) -> Clip,
}

impl Motions {
    /// Adjust only the primary socket on a native weapon style's private hunter
    /// clips. GU still owns both part animation layers and equipment events.
    pub const fn native_socket(select: extern "C" fn(Pose, f32, f32) -> Socket) -> Self {
        extern "C" fn no_clip(_: Pose) -> Clip {
            Clip::NONE
        }
        Self {
            banks: &[],
            select: no_clip,
            socket: Some(select),
        }
    }
}

#[doc(hidden)]
#[repr(C)]
pub struct Service(
    pub unsafe extern "C" fn(u32, *const Motions) -> bool,
    pub unsafe extern "C" fn(u32, u16, f32, f32),
);

/// Restart the linked part while GU advances the hunter's pose normally.
/// # Safety
/// Call just after starting `packed` on a live game-thread hunter.
pub unsafe fn begin_motion(actor: u32, packed: u16, blend: f32) {
    unsafe { begin_motion_with_hold(actor, packed, blend, -1.) };
}

/// Restart the linked part and hold the incoming hunter pose until this many
/// GU scene frames remain in the blend. A negative value uses native playback.
///
/// # Safety
/// Call just after starting `packed` on a live game-thread hunter.
pub unsafe fn begin_motion_with_hold(actor: u32, packed: u16, blend: f32, release_at: f32) {
    if let Some(api) = unsafe { SERVICE.find() } {
        unsafe { (api.1)(actor, packed, blend, release_at) };
    }
}

/// # Safety
/// Publish once from the registry during Forge initialization.
#[doc(hidden)]
pub unsafe fn publish(api: &'static Service) -> bool {
    unsafe { SERVICE.publish(api) }
}

/// Install expansion part tracks or a native style's [`Motions::native_socket`].
pub fn bind(id: u32, motions: &'static Motions) -> bool {
    unsafe { SERVICE.find_on_game_thread() }.is_some_and(|api| unsafe { (api.0)(id, motions) })
}

/// Additional native weapon part, sharing its primary part's archive.
pub struct Offhand {
    pub model: &'static CStr,
    pub motions: &'static Motions,
    /// Optional second animation layer for both parts, in native clip frames.
    pub overlay: Option<extern "C" fn(Pose, bool) -> Layer>,
}

/// Reusable offhand motion template shared across all manifest-registered
/// equipment entries belonging to one custom [`WeaponId`](crate::weapon::WeaponId).
pub struct OffhandTemplate {
    pub motions: &'static Motions,
    pub overlay: Option<extern "C" fn(Pose, bool) -> Layer>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Layer {
    pub clip: Clip,
    pub frame: f32,
}

const OFFHAND_SERVICE: service::Endpoint<OffhandService> =
    service::Endpoint::new(c"mhgu::WeaponOffhand", *b"WOFF");
#[doc(hidden)]
#[repr(C)]
pub struct OffhandService(pub extern "C" fn(u16, &'static Offhand) -> bool);

const OFFHAND_TEMPLATE_SERVICE: service::Endpoint<OffhandTemplateService> =
    service::Endpoint::new(c"mhgu::WeaponOffhandTemplate", *b"WOFT");
#[doc(hidden)]
#[repr(C)]
pub struct OffhandTemplateService(pub extern "C" fn(u16, &'static OffhandTemplate) -> bool);

#[doc(hidden)]
pub unsafe fn publish_offhand(api: &'static OffhandService) -> bool {
    unsafe { OFFHAND_SERVICE.publish(api) }
}

#[doc(hidden)]
pub unsafe fn publish_offhand_template(api: &'static OffhandTemplateService) -> bool {
    unsafe { OFFHAND_TEMPLATE_SERVICE.publish(api) }
}

pub fn bind_offhand(equipment: crate::weapon::EquipmentId, part: &'static Offhand) -> bool {
    unsafe { OFFHAND_SERVICE.find_on_game_thread() }
        .is_some_and(|api| (api.0)(equipment.get(), part))
}

/// Bind a default offhand motion/overlay template for all equipment entries of `weapon`
/// that supply an offhand model path in their manifest.
pub fn bind_offhand_template(
    weapon: crate::weapon::WeaponId,
    template: &'static OffhandTemplate,
) -> bool {
    unsafe { OFFHAND_TEMPLATE_SERVICE.find_on_game_thread() }
        .is_some_and(|api| (api.0)(weapon.get(), template))
}
