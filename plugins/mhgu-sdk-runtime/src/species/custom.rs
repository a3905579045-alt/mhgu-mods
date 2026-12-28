//! Resource resolution and native metadata overrides for registered species.
use super::{
    MonsterKind, REGISTRY, notes,
    rows::{self, Row},
};
use alloc::ffi::CString;
use core::{
    ffi::{CStr, c_void},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};
use mhgu_sdk::monster::species::{LANGUAGE_SLOTS, ResourceKeys};

const TYPES: [u32; 51] = [
    0x58a15856, 0x58a15856, 0x58a15856, 0x7cd0e77e, 0x76820d81, 0x76820d81, 0x76820d81, 0x76820d81,
    0x76820d81, 0x76820d81, 0x76820d81, 0x39c52040, 0x10ebe843, 0x1bcc4966, 0x4541367c, 0x4541367c,
    0x5a525c16, 0x5a525c16, 0x254309c9, 0x254309c9, 0x254309c9, 0x254309c9, 0x254309c9, 0x254309c9,
    0x254309c9, 0x73850d05, 0x70bb64ba, 0x70bb64ba, 0x5653c1b0, 0x5653c1b0, 0x1ac7b52d, 0x1ac7b52d,
    0x59d9c3da, 0x48e8ac29, 0x1bbc291e, 0x496f8f22, 0, 0x3aabba02, 0x1f149aec, 0x1f149aec,
    0x4bf84f6f, 0x56d892d0, 0x197e4d7a, 0x15e98d21, 0x0947f3c8, 0x76820d81, 0x33a84e14, 0x33a84e14,
    0x33a84e14, 0x33a84e14, 0x33a84e14,
];

#[derive(PartialEq, Eq)]
pub(super) struct Data {
    /// Retail species whose actor class is reused (`None` for common large actors).
    pub base_template: Option<(MonsterKind, u32)>,
    pub ignore_terrain: bool,
    /// Retail species whose 51-slot resource row is inherited (`None` for `ResourceSource::Custom`).
    pub resource_template: Option<(MonsterKind, u32)>,
    pub keys: ResourceKeys,
    pub names: Option<[Option<CString>; LANGUAGE_SLOTS]>,
    pub icon: Option<u32>,
    pub texture: Option<&'static CStr>,
    pub points: Option<u16>,
    pub alerts_hunters: Option<bool>,
}

impl Data {
    pub(super) fn inherit_kind(&self) -> Option<MonsterKind> {
        self.base_template
            .or(self.resource_template)
            .map(|(kind, _)| kind)
    }

    pub(super) fn inherit_row(&self) -> Option<u32> {
        self.resource_template
            .or(self.base_template)
            .map(|(_, row)| row)
    }

    pub(super) fn localized_name(&self, lang: usize) -> Option<&CStr> {
        let names = self.names.as_ref()?;
        names
            .get(lang)
            .and_then(|n| n.as_deref())
            .or_else(|| names[1].as_deref())
            .or_else(|| names.iter().find_map(|n| n.as_deref()))
    }
}

pub(super) fn current_language() -> usize {
    let sys = unsafe { *((forge::mem::text_addr() + 0x188ca48) as *const u32) };
    if sys != 0 {
        unsafe { *((sys + 165) as *const u8) as usize }
    } else {
        1
    }
}

fn for_kind<T>(raw: u32, read: impl FnOnce(&Data) -> T) -> Option<T> {
    let kind = MonsterKind(raw.try_into().ok()?);
    REGISTRY.with(|registry| Some(read(&registry.defs.get(&kind)?.data)))
}

fn for_row<T>(row: Row, read: impl FnOnce(&Data) -> T) -> Option<T> {
    REGISTRY.with(|registry| {
        let owner = registry.rows.owner(row)?;
        Some(read(&registry.defs.get(&owner)?.data))
    })
}

#[forge::hook(offset = 0x152960)]
unsafe fn resource(manager: u32, key: u32) -> u32 {
    let Some((row, slot)) = Row::from_key(key) else {
        if let Some(resolved) = crate::stage::resolve_resource(key) {
            return resolved;
        }
        if let Some(resolved) = crate::equipment::resolve_resource(key) {
            return resolved;
        }
        return original!(manager, key);
    };
    let Some(&kind) = TYPES.get(slot) else {
        return original!(manager, key);
    };
    let Some(Some(hash)) = for_row(row, |d| {
        (d.keys.present[slot / 32] & (1 << (slot % 32)) != 0).then_some(d.keys.paths[slot])
    }) else {
        return original!(manager, key);
    };
    let cache = unsafe { *((forge::mem::text_addr() + 0x2126a64) as *const u32) };
    if cache == 0 {
        return 0;
    }
    let lookup = unsafe { *(*(cache as *const *const u32)).add(14) };
    let lookup_fn: unsafe extern "C" fn(u32, u32, u32, u32) -> u32 =
        unsafe { core::mem::transmute(lookup) };
    unsafe { lookup_fn(cache, lookup, hash, kind) }
}

// CommonLarge actors have no retail CRO. Native-based variants delegate to their base template's CRO.
#[forge::hook(offset = 0x4ed10)]
unsafe fn module_name(id: u32) -> u32 {
    match for_kind(id, |d| d.base_template.map(|(k, _)| k.get() as u32)) {
        Some(Some(template)) => original!(template),
        Some(None) => c"".as_ptr() as u32,
        None => original!(id),
    }
}
// 0x4ed48 (`sub_4ED48`) checks whether a species CRO is still loaded (`sub_3CCF9C != 0`).
// Its sole caller (`0x3a4a40`, multi-wave quest unload state 0) waits for `0` before advancing
// to load the next wave, so `CommonLarge` species (which have no CRO) must return `0` here,
// while `0x4ed9c` (load) and `0x4edec` (unload) return `1` like retail GU.
macro_rules! resident {
    ($name:ident,$pc:literal,$no_cro_ret:literal) => {
        #[forge::hook(offset=$pc)]
        unsafe fn $name(id: u32) -> u32 {
            match for_kind(id, |d| d.base_template.map(|(k, _)| k.get() as u32)) {
                Some(Some(template)) => original!(template),
                Some(None) => $no_cro_ret,
                None => original!(id),
            }
        }
    };
}
resident!(module_ready, 0x4ed48, 0);
resident!(module_load, 0x4ed9c, 1);
resident!(module_unload, 0x4edec, 1);

#[forge::hook(offset = 0x560ca4)]
unsafe fn icon(manager: u32, id: u32) -> u32 {
    match for_kind(id, |d| (d.icon, d.inherit_kind())) {
        Some((Some(tile), _)) => tile,
        Some((None, Some(template))) => original!(manager, template.get().into()),
        _ => original!(manager, id),
    }
}
#[forge::hook(offset = 0x6b3fc)]
unsafe fn species_flags(manager: u32, id: u32) -> u32 {
    match for_kind(id, |d| (d.alerts_hunters, d.inherit_kind())) {
        Some((Some(flag), _)) => u32::from(flag),
        Some((None, Some(template))) => original!(manager, template.get().into()),
        Some((None, None)) => 0,
        None => original!(manager, id),
    }
}
#[forge::hook(offset = 0x264240)]
unsafe fn rank_points(manager: u32, row: u32) -> u32 {
    match Row::from_layout(row).and_then(|r| for_row(r, |d| (d.points, d.inherit_row()))) {
        Some((Some(pts), _)) => u32::from(pts),
        Some((None, Some(base_row))) => original!(manager, base_row),
        Some((None, None)) => 0,
        None => original!(manager, row),
    }
}
fn name(layout: u32, original: impl FnOnce(u32) -> u32) -> u32 {
    let Some(row) = Row::from_layout(layout) else {
        return original(layout);
    };
    match for_row(row, |d| {
        (
            d.localized_name(current_language())
                .map(|s| s.as_ptr() as u32),
            d.inherit_row(),
        )
    }) {
        Some((Some(text), _)) => text,
        Some((None, Some(base))) => original(base),
        _ => original(layout),
    }
}

// GU 5B20B0 uses LDRB for the title on all three pages. Capture the
// caller and its detail panel (r4) without a global "current monster".
static mut ORIGINAL_DISPLAY: *const c_void = ptr::null();

#[unsafe(naked)]
unsafe extern "C" fn display() {
    core::arch::naked_asm!(
        "push {{r4, lr}}",
        "mov r3, lr",
        "bl {resolve}",
        "pop {{r4, pc}}",
        resolve = sym display_at,
    );
}

unsafe extern "C" fn display_at(manager: u32, group: u32, row: u32, lr: u32, panel: u32) -> u32 {
    let display: unsafe extern "C" fn(u32, u32, u32) -> u32 =
        unsafe { core::mem::transmute(ORIGINAL_DISPLAY) };
    let original = |index| unsafe { display(manager, group, index) };
    if group == 17 {
        return notes::message(row).unwrap_or_else(|| original(row));
    }
    if group != 3 {
        return original(row);
    }
    let layout = match lr.wrapping_sub(forge::mem::text_addr()) {
        // Family names share group 3, including messages 253 and 254.
        0x5b24e4 => return original(row),
        0x5b2268 | 0x5b22b0 | 0x5b2324 if row == rows::MARKER => {
            unsafe { notes::detail_name(panel) }.unwrap_or(row)
        }
        _ => row,
    };
    name(layout, original)
}

#[forge::hook(offset = 0x55bac0)]
unsafe fn message(manager: u32, bank: u32, group: u32, row: u32) -> u32 {
    if bank == 0 && group == 3 {
        return name(row, |index| original!(manager, bank, group, index));
    }
    original!(manager, bank, group, row)
}

#[forge::hook(offset = 0x551e1c)]
unsafe fn card_bit(row: u32, word: *mut u32, mask: *mut u32) -> u32 {
    if row >= rows::FIRST as u32 && REGISTRY.with(|r| r.rows.contains_cached(row)) {
        unsafe {
            word.write(0);
            mask.write(0)
        };
        return 0;
    }
    original!(row, word, mask)
}

// Only the branch for a missing explicit quest setting reaches ACB1C. Leave
// explicit settings alone. Native-based variants fall back to their template's
// default parameter row; CommonLarge species use row zero.
#[unsafe(naked)]
unsafe extern "C" fn default_parameter() {
    core::arch::naked_asm!("push {{r0,r1,r3,ip}}","mov r0,r4","bl {select}","mov r2,r0","mov lr,r1","pop {{r0,r1,r3,ip}}","bx lr",select=sym parameter);
}
unsafe extern "C" fn parameter(actor: u32) -> u64 {
    let row = unsafe { *((actor + 46582) as *const u8) } as u32;
    let index = if row >= rows::FIRST as u32 {
        // [actor + 46576] holds the full packed species ID (GU 0x6FB14).
        let packed_kind = unsafe { *((actor + 46576) as *const u32) };
        match for_kind(packed_kind, |d| d.inherit_row()) {
            Some(Some(base_row)) => base_row + 1,
            Some(None) => 0,
            None => row + 1,
        }
    } else {
        row + 1
    };
    (u64::from(forge::mem::text_addr() + 0xacb28) << 32) | u64::from(index)
}

static RESOURCE_HOOK_INSTALLED: AtomicBool = AtomicBool::new(false);
static CUSTOM_HOOKS_INSTALLED: AtomicBool = AtomicBool::new(false);

pub(crate) fn install_resource_hook() {
    if !RESOURCE_HOOK_INSTALLED.swap(true, Ordering::AcqRel) {
        forge::install_hook!(forge::mem::text_addr(), resource);
    }
}

pub(super) fn install_display() {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if !INSTALLED.swap(true, Ordering::AcqRel) {
        let base = forge::mem::text_addr();
        unsafe {
            forge::sys::hook::forge_hook_create(
                (base + 0x55bc4c) as *const c_void,
                display as *const c_void,
                ptr::addr_of_mut!(ORIGINAL_DISPLAY),
            );
        }
    }
}

pub(super) fn install() {
    if CUSTOM_HOOKS_INSTALLED.swap(true, Ordering::AcqRel) {
        return;
    }
    let base = forge::mem::text_addr();
    install_resource_hook();
    forge::install_hook!(base, module_name);
    forge::install_hook!(base, module_ready);
    forge::install_hook!(base, module_load);
    forge::install_hook!(base, module_unload);
    forge::install_hook!(base, icon);
    forge::install_hook!(base, species_flags);
    forge::install_hook!(base, rank_points);
    install_display();
    forge::install_hook!(base, message);
    forge::install_hook!(base, card_bit);
    unsafe {
        forge::sys::hook::forge_hook_create(
            (base + 0xacb1c) as *const c_void,
            default_parameter as *const c_void,
            ptr::null_mut(),
        );
    }
}
