//! Optional Newtype weapon panels. Coordinates are local to the assigned region.
//! The host copies commands synchronously and retains no client buffers.
use crate::{Percent, feature::Text};
use alloc::format;
#[cfg(all(target_arch = "arm", target_endian = "little"))]
use core::ffi::CStr;
use core::{
    ffi::{c_char, c_void},
    marker::PhantomData,
};

pub const DETAIL: u32 = 1;
pub const STATUS: u32 = 2;
pub const TREE: u32 = 4;
pub const STATS: u32 = 8;
pub const PAGE: u32 = 16;
pub const SUMMARY: u32 = DETAIL | STATUS | TREE | STATS;

pub const GOLD: u32 = 0xffeccb8d;
pub const WHITE: u32 = 0xfffaf6ea;
pub const MINT: u32 = 0xff91f1d8;

pub type Draw = extern "C" fn(&mut Region<'_>);
#[doc(hidden)]
pub type Emit = unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32, u32, u32, *const u8, u32);
#[doc(hidden)]
pub type Get<'a> = unsafe extern "C" fn(*const c_void, Text<'_>) -> Text<'a>;
#[doc(hidden)]
pub type Read = unsafe extern "C" fn(*mut c_void, u32, *mut i32) -> bool;

#[repr(C)]
pub struct Region<'a> {
    pub position: u32,
    pub width: i32,
    pub height: i32,
    pub kind: u16,
    pub row: u16,
    pub registered: u8,
    /// This weapon's attack after customization, before hunter bonuses.
    pub weapon_attack: i16,
    context: *mut c_void,
    emit: Emit,
    read: Read,
    get: Get<'a>,
    lifetime: PhantomData<&'a mut ()>,
}

// The attack fits in v1's padding before the ARM32 callback context.
#[cfg(target_arch = "arm")]
const _: () = {
    assert!(core::mem::offset_of!(Region<'static>, context) == 20);
    assert!(core::mem::offset_of!(Region<'static>, read) == 28);
    assert!(core::mem::offset_of!(Region<'static>, get) == 32);
    assert!(size_of::<Region<'static>>() == 36);
};

impl<'a> Region<'a> {
    /// # Safety
    /// Only the resident provider can supply the context and callbacks.
    /// They must remain valid for the entire borrow.
    #[doc(hidden)]
    pub unsafe fn new<T>(
        context: &'a mut T,
        emit: Emit,
        read: Read,
        get: Get<'a>,
        position: u32,
        size: [i32; 2],
        (kind, row, registered): (u16, u16, bool),
        weapon_attack: i16,
    ) -> Self {
        Self {
            context: core::ptr::from_mut(context).cast(),
            emit,
            read,
            get,
            position,
            width: size[0],
            height: size[1],
            kind,
            row,
            registered: registered as u8,
            weapon_attack,
            lifetime: PhantomData,
        }
    }
    /// Read name, base.name or a string from the current feature.
    pub fn get(&self, key: &str) -> Option<&'a str> {
        unsafe { (self.get)(self.context, Text::new(Some(key))) }.get()
    }

    /// The resolved item's parameter, including pending customization.
    pub fn parameter(&self, key: [u8; 4]) -> Option<i32> {
        let mut out = 0;
        unsafe { (self.read)(self.context, u32::from_le_bytes(key), &mut out) }.then_some(out)
    }
    /// Draw only complete candidate data. A preview must never borrow a
    /// missing value from the hunter's currently equipped weapon.
    pub fn percent_pair(&mut self, left: Percent, right: Percent) -> bool {
        let [Some(a), Some(b)] = [left, right].map(|p| self.parameter(p.key)) else {
            return false;
        };
        let split = self.width / 2;
        let height = self.height.min(30);
        for (x, width, field, value) in [(0, split, left, a), (split, self.width - split, right, b)]
        {
            let text = format!("{} {}%", field.label, Percent::bounded(value));
            self.text([x, 0, width, height], 16, WHITE, &text);
        }
        true
    }

    pub fn fill(&mut self, [x, y, w, h]: [i32; 4], color: u32) {
        unsafe { (self.emit)(self.context, x, y, w, h, color, 0, core::ptr::null(), 0) }
    }
    pub fn text(&mut self, [x, y, w, h]: [i32; 4], size: u32, color: u32, text: &str) {
        if size > 0 && !text.is_empty() {
            unsafe {
                (self.emit)(
                    self.context,
                    x,
                    y,
                    w,
                    h,
                    color,
                    size,
                    text.as_ptr(),
                    text.len() as u32,
                )
            }
        }
    }
}

#[repr(C)]
#[doc(hidden)]
pub struct Service {
    pub size: u32,
    pub register: unsafe extern "C" fn(*const c_char, u32, *const c_char, Draw) -> bool,
}
/// The original V1 prefix remains usable by numeric-only clients.
#[repr(C)]
#[doc(hidden)]
pub struct ExtendedService {
    pub base: Service,
    pub region_size: u32,
}
#[cfg(all(target_arch = "arm", target_endian = "little"))]
const API: &CStr = c"equipment-newtype::PanelsV1";
#[cfg(all(target_arch = "arm", target_endian = "little"))]
const MAGIC: u32 = u32::from_le_bytes(*b"NUI1");

/// Call during `when_ready`. Use a feature ID, a bit mask of summary regions
/// and optionally PAGE with a title. The callback must remain resident.
#[cfg(all(target_arch = "arm", target_endian = "little"))]
pub fn register(feature: &CStr, positions: u32, title: &CStr, draw: Draw) -> bool {
    let Some(base) = (unsafe { mhgu_sdk::service::find_on_game_thread::<Service>(API, MAGIC) })
        .filter(|s| s.size >= size_of::<ExtendedService>() as u32)
    else {
        return false;
    };
    let service = unsafe { &*core::ptr::from_ref(base).cast::<ExtendedService>() };
    service.region_size >= size_of::<Region<'_>>() as u32
        && unsafe { (base.register)(feature.as_ptr(), positions, title.as_ptr(), draw) }
}

/// # Safety
/// Only the resident provider may publish this during startup.
#[cfg(all(target_arch = "arm", target_endian = "little"))]
#[doc(hidden)]
pub unsafe fn publish(api: &'static ExtendedService) -> bool {
    unsafe { mhgu_sdk::service::publish(API, MAGIC, &api.base) }
}
