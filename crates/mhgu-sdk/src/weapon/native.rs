//! Register native GU 1.4 weapon rows (`w00..w14`, excluding unused `w05`).
//! Registrations are strictly append-only and never overwrite or patch built-in GU rows.

use super::WeaponKind;
use crate::stage::LANGUAGE_SLOTS;
use core::ffi::c_char;

/// First unused native GU weapon slot (`5` is unimplemented in GU 1.4).
pub const UNUSED_NATIVE_WEAPON_KIND: u8 = 5;
/// Maximum `mIndex` representable by `rWeaponXXLevelData.mNo` (`u8`).
pub const MAX_NATIVE_WEAPON_INDEX: u16 = 255;

pub const fn is_supported_native_kind(kind: WeaponKind) -> bool {
    let id = kind.gu_id();
    id != UNUSED_NATIVE_WEAPON_KIND && (id as usize) < WeaponKind::COUNT
}

/// First extended `model_id` free after GU 1.4's built-in weapon model tables
/// (`w14` Charge Blade reserves `0..150`; all other native weapons reserve `0..200`).
pub const fn native_model_limit(kind: WeaponKind) -> u16 {
    if kind.gu_id() == 14 { 150 } else { 200 }
}

/// Built-in GU 1.4 row count in `weaponXXBaseData` (`0..count` are protected built-in rows).
pub const fn native_weapon_count(kind: WeaponKind) -> u16 {
    match kind.gu_id() {
        0 => 137,
        1 => 129,
        2 => 132,
        3 => 127,
        4 => 109,
        6 => 110,
        7 => 127,
        8 => 110,
        9 => 115,
        10 => 108,
        11 => 126,
        12 => 112,
        13 => 83,
        14 => 81,
        _ => MAX_NATIVE_WEAPON_INDEX + 1,
    }
}

/// A low ID appends a per-kind GU row. A full-width ID uses the global
/// equipment registry shared with independent weapon classes.
pub const fn is_valid_equipment_id(kind: WeaponKind, index: u16) -> bool {
    is_supported_native_kind(kind) && index >= native_weapon_count(kind)
}

/// Whether `index` is a valid explicit appended native weapon `mIndex` (`native_weapon_count(kind)..=MAX_NATIVE_WEAPON_INDEX`).
pub const fn is_valid_extended_index(kind: WeaponKind, index: u16) -> bool {
    is_supported_native_kind(kind)
        && index >= native_weapon_count(kind)
        && index <= MAX_NATIVE_WEAPON_INDEX
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct NativeWeaponBase {
    pub kind: WeaponKind,
    /// Stable per-kind GU row up to 255 or a global SDK equipment ID from 256.
    pub index: u16,
    pub model_id: u16,
    pub srqr_no: u16,
    pub snd_material: u8,
    pub max_lv_for_limit: u8,
    pub rarity: u8,
    pub price: u32,
    pub price_change_lv: u8,
    pub element: u8,
    /// Class-specific byte (`mElement2` for DB, `mBinType` for SA/CB, `mShootType` for GL, `mInsectType` for IG).
    pub element2_or_extra: u8,
    pub color_index: u8,
    pub sort_id: u16,
    pub named: u8,
    pub special_skill: u8,
    pub derive_lv: [u8; 5],
    pub derive_id: [u8; 5],
}

impl Default for NativeWeaponBase {
    fn default() -> Self {
        Self {
            kind: WeaponKind::from_gu(0).unwrap(),
            index: 0,
            model_id: 0,
            srqr_no: 0,
            snd_material: 0,
            max_lv_for_limit: 1,
            rarity: 1,
            price: 0,
            price_change_lv: 0,
            element: 0,
            element2_or_extra: 0,
            color_index: 0,
            sort_id: 0,
            named: 0,
            special_skill: 0,
            derive_lv: [0; 5],
            derive_id: [0; 5],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct NativeWeaponLevel {
    pub level: u8,
    pub attack: i16,
    pub defense: u8,
    pub affinity: i8,
    pub slots: u8,
    pub kire_type: u8,
    pub kire_level: u8,
    pub element_value: i16,
    /// Class-specific value (`mElementValue2` DB, `mBinElementValue` SA/CB, `mShootLevel` GL, `mFueMusicType` HH).
    pub element_value2_or_extra: i16,
    // Bow (`w10`) fields
    pub arc_shot: u8,
    pub charge_levels: u8,
    pub charge_shots: [u8; 4],
    pub coatings: [u8; 12],
    // Bowgun (`w04` HBG / `w06` LBG) fields
    pub deviation: u8,
    pub reload_speed: u8,
    pub recoil: u8,
    pub special_shots: [u8; 5],
    pub unique_shell: [u8; 5],
    pub unique_have_shell_count: [u8; 5],
    pub unique_shell_count: [u8; 5],
    pub load_shell_count: [u8; 33],
    pub load_enable_shell: [u8; 33],
}

impl Default for NativeWeaponLevel {
    fn default() -> Self {
        Self {
            level: 1,
            attack: 100,
            defense: 0,
            affinity: 0,
            slots: 0,
            kire_type: 0,
            kire_level: 0,
            element_value: 0,
            element_value2_or_extra: 0,
            arc_shot: 0,
            charge_levels: 0,
            charge_shots: [0; 4],
            coatings: [0; 12],
            deviation: 0,
            reload_speed: 0,
            recoil: 0,
            special_shots: [0; 5],
            unique_shell: [0; 5],
            unique_have_shell_count: [0; 5],
            unique_shell_count: [0; 5],
            load_shell_count: [0; 33],
            load_enable_shell: [0; 33],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(C)]
pub struct NativeWeaponCreate {
    pub lv: u16,
    pub disp_flag: u16,
    pub items: [u16; 4],
    pub nums: [u8; 4],
    pub keys: [u8; 4],
    pub category: u16,
    pub rank: u16,
    pub pieces: [u16; 3],
    pub piece_nums: [u16; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(C)]
pub struct NativeWeaponProcess {
    pub lv: u16,
    pub items: [u16; 4],
    pub nums: [u8; 4],
    pub category: u16,
    pub rank: u16,
    pub pieces: [u16; 3],
    pub piece_nums: [u16; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(C)]
pub struct NativeShopEntry {
    pub open_flag: i32,
    pub open_flag2: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(C)]
pub struct NativePlayerWeaponListEntry {
    pub gmk_mot_no: u32,
    pub disp_type: u32,
    pub carry_type: u32,
    pub sub_param: [u8; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct NativeWeaponTexts {
    pub base_names: [*const c_char; LANGUAGE_SLOTS],
    pub base_descriptions: [*const c_char; LANGUAGE_SLOTS],
    pub final_names: [*const c_char; LANGUAGE_SLOTS],
    pub final_descriptions: [*const c_char; LANGUAGE_SLOTS],
    pub limit_names: [*const c_char; LANGUAGE_SLOTS],
    pub limit_descriptions: [*const c_char; LANGUAGE_SLOTS],
}

impl Default for NativeWeaponTexts {
    fn default() -> Self {
        Self {
            base_names: [core::ptr::null(); LANGUAGE_SLOTS],
            base_descriptions: [core::ptr::null(); LANGUAGE_SLOTS],
            final_names: [core::ptr::null(); LANGUAGE_SLOTS],
            final_descriptions: [core::ptr::null(); LANGUAGE_SLOTS],
            limit_names: [core::ptr::null(); LANGUAGE_SLOTS],
            limit_descriptions: [core::ptr::null(); LANGUAGE_SLOTS],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct NativeWeaponModelOverride {
    pub archive: *const c_char,
    pub primary_model: *const c_char,
    pub secondary_model: *const c_char,
}

impl Default for NativeWeaponModelOverride {
    fn default() -> Self {
        Self {
            archive: core::ptr::null(),
            primary_model: core::ptr::null(),
            secondary_model: core::ptr::null(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct NativeWeaponRegistration {
    pub base: NativeWeaponBase,
    pub levels: *const NativeWeaponLevel,
    pub level_count: usize,
    pub text: NativeWeaponTexts,
    pub creates: *const NativeWeaponCreate,
    pub create_count: usize,
    pub processes: *const NativeWeaponProcess,
    pub process_count: usize,
    pub shop: *const NativeShopEntry,
    pub pwl: *const NativePlayerWeaponListEntry,
    pub model_override: *const NativeWeaponModelOverride,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct NativeWeaponDerivationRegistration {
    pub kind: WeaponKind,
    /// Appended GU row or registered SDK parent of this native kind.
    pub from_index: u16,
    /// 1-based required parent level (`1..=255`).
    pub required_level: u8,
    /// Target in the same storage and class. SDK IDs require a fixed Lv.1 recipe.
    pub target_index: u16,
    /// Optional `lv = 1` derivation recipe for `target_index`; null if omitted.
    pub process: *const NativeWeaponProcess,
}

#[cfg(all(target_arch = "arm", target_endian = "little"))]
mod runtime {
    use super::{NativeWeaponDerivationRegistration, NativeWeaponRegistration};
    use crate::memory::{Field, Object, entry, singleton};
    use crate::service;
    use alloc::{string::String, vec::Vec};
    use core::ffi::{CStr, c_char};
    #[deprecated(note = "Use mhgu_sdk::equipment::when_ready")]
    pub fn when_ready(init: extern "C" fn()) {
        crate::equipment::when_ready(init);
    }
    use core::marker::PhantomData;

    #[repr(C)]
    #[doc(hidden)]
    pub struct Service {
        pub register: unsafe extern "C" fn(*const NativeWeaponRegistration, *mut u16) -> i32,
        pub register_derivation: unsafe extern "C" fn(*const NativeWeaponDerivationRegistration) -> i32,
    }

    const SERVICE: service::Endpoint<Service> =
        service::Endpoint::new(c"mhgu::NativeWeaponRegistry", *b"NWP1");

    // Only access live equipment tables on the game thread. The returned
    // row stays inside this module and is never retained by callers.
    fn row_at(tables: Object<'_>, offset: usize, stride: usize, index: u8) -> Option<Object<'_>> {
        unsafe {
            let table = Object::at(tables.get(Field::at(offset)))?;
            if u32::from(index) >= table.get::<u32>(Field::at(100)) {
                return None;
            }
            let records = Object::at(table.get(Field::at(108)))?;
            Some(records.embedded(usize::from(index) * stride))
        }
    }

    fn message(address: u32, index: u32) -> Option<String> {
        unsafe {
            let gmd = singleton(address)?;
            if index >= gmd.get::<u32>(Field::at(136)) || gmd.get::<u32>(Field::at(152)) == 0 {
                return None;
            }
            let lookup: unsafe extern "C" fn(u32, u32) -> *const c_char =
                core::mem::transmute(entry(0xb84114));
            let ptr = lookup(gmd.addr(), index);
            if ptr.is_null() {
                return None;
            }
            let text = CStr::from_ptr(ptr).to_str().ok()?;
            (!text.is_empty()).then(|| text.into())
        }
    }

    /// Localized current or base kinsect name. GU 5838E0 uses the message
    /// index in the expanded insect record, not the equipment's species ID.
    pub fn kinsect_name(id: u8) -> Option<String> {
        if id == 0 || !service::on_game_thread() {
            return None;
        }
        let row = row_at(unsafe { singleton(0x1856b18)? }, 268, 56, id)?;
        message(0x1856b64, row.get(Field::at(52)))
    }

    /// Notes in the weapon's three input slots. Song zero is valid.
    pub fn horn_notes(song: u8) -> Option<[u8; 3]> {
        if !service::on_game_thread() {
            return None;
        }
        let row = row_at(unsafe { singleton(0x1856b18)? }, 452, 8, song)?;
        Some(row.get(Field::at(4)))
    }

    pub struct HornMelody {
        /// Play from left to right, ignoring zero padding.
        pub notes: [u8; 4],
        pub effect: u8,
    }

    impl HornMelody {
        /// GU 13F2C0 checks all four slots against the three available
        /// notes. Preserve score order, including alternate scores per effect.
        pub fn for_song(song: u8) -> Vec<Self> {
            let mut result = Vec::new();
            let Some(tones) = horn_notes(song) else {
                return result;
            };
            let Some(tables) = (unsafe { singleton(0x1856b18) }) else {
                return result;
            };
            for index in 0..75 {
                let Some(row) = row_at(tables, 460, 12, index) else {
                    break;
                };
                let mut notes = row.get::<[u8; 4]>(Field::at(4));
                if notes.iter().all(|n| *n == 0 || tones.contains(n)) {
                    // 11C93F0 compares +4 against the most recent input.
                    notes.reverse();
                    result.push(Self {
                        notes,
                        effect: row.get(Field::at(8)),
                    });
                }
            }
            result
        }

        /// Localized title, the first of three messages per effect (581308).
        pub fn name(&self) -> Option<String> {
            if !service::on_game_thread() {
                return None;
            }
            let row = row_at(unsafe { singleton(0x1856b18)? }, 456, 16, self.effect)?;
            message(0x1856b60, row.get::<u32>(Field::at(4)).checked_mul(3)?)
        }
    }

    /// Shell index and either burst length (rapid) or crouching magazine
    /// size (siege). GU's special-shot row numbers are not shell indices.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct SpecialShot {
        pub shell: u8,
        pub count: u8,
    }

    impl SpecialShot {
        pub fn rapid(row: u8) -> Option<Self> {
            Self::load(256, row)
        }

        pub fn siege(row: u8) -> Option<Self> {
            Self::load(264, row)
        }

        fn load(offset: usize, row: u8) -> Option<Self> {
            if row == 0 || !service::on_game_thread() {
                return None;
            }
            // GU 13F298 / 13F2A0: vtable prefix followed by shell and count.
            let shot = row_at(unsafe { singleton(0x1856b18)? }, offset, 8, row)?;
            let [shell, count] = shot.get::<[u8; 2]>(Field::at(4));
            (shell < 74 && count != 0).then_some(Self { shell, count })
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Error {
        ServiceUnavailable,
        Conflict,
        InvalidRegistration,
    }

    #[derive(Clone, Copy)]
    pub struct NativeWeaponRegistry(&'static Service, PhantomData<*const ()>);

    impl NativeWeaponRegistry {
        pub(crate) fn new(api: &'static Service) -> Self {
            Self(api, PhantomData)
        }

        #[deprecated(note = "Use EquipmentManager::current()?.weapons().native()")]
        pub fn current() -> Option<Self> {
            unsafe { SERVICE.find_on_game_thread() }.map(|api| Self(api, PhantomData))
        }

        /// Register a native weapon. Built-in GU weapon rows, models, and PWL rows
        /// are never overwritten or patched.
        pub fn register(&self, entry: &NativeWeaponRegistration) -> Result<u16, Error> {
            let mut out_index = 0u16;
            match unsafe { (self.0.register)(entry, &mut out_index) } {
                0 => Ok(out_index),
                1 => Err(Error::Conflict),
                2 => Err(Error::InvalidRegistration),
                _ => Err(Error::ServiceUnavailable),
            }
        }

        /// Both endpoints must use the same storage. For global IDs register
        /// both definitions before the derivation and supply its Lv.1 recipe.
        pub fn register_derivation(
            &self,
            entry: &NativeWeaponDerivationRegistration,
        ) -> Result<(), Error> {
            match unsafe { (self.0.register_derivation)(entry) } {
                0 => Ok(()),
                1 => Err(Error::Conflict),
                2 => Err(Error::InvalidRegistration),
                _ => Err(Error::ServiceUnavailable),
            }
        }
    }

    #[doc(hidden)]
    pub unsafe fn publish(api: &'static Service) -> bool {
        unsafe { SERVICE.publish(api) }
    }
}

#[cfg(all(target_arch = "arm", target_endian = "little"))]
pub use runtime::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_weapon_kind_rejects_unused_slot_five() {
        assert!(!is_supported_native_kind(WeaponKind::from_gu(5).unwrap()));
        assert!(is_supported_native_kind(WeaponKind::from_gu(0).unwrap()));
        assert!(is_supported_native_kind(WeaponKind::from_gu(14).unwrap()));
    }

    #[test]
    fn native_weapon_count_and_extended_index_protect_builtin_rows() {
        for raw in 0..WeaponKind::COUNT as u8 {
            let kind = WeaponKind::from_gu(raw).unwrap();
            let count = native_weapon_count(kind);
            if raw == UNUSED_NATIVE_WEAPON_KIND {
                assert!(!is_valid_equipment_id(kind, 65535));
                assert!(!is_valid_extended_index(kind, 0));
                assert!(!is_valid_extended_index(kind, 200));
                assert!(!is_valid_extended_index(kind, MAX_NATIVE_WEAPON_INDEX));
                continue;
            }
            assert!((1..=MAX_NATIVE_WEAPON_INDEX).contains(&count));
            assert!(!is_valid_extended_index(kind, 0));
            assert!(!is_valid_extended_index(kind, count - 1));
            assert!(!is_valid_equipment_id(kind, count - 1));
            for id in [count, 255, 256, 4097, 4865, 32768, 65534, 65535] {
                assert!(is_valid_equipment_id(kind, id));
            }
            assert!(is_valid_extended_index(kind, count));
            assert!(is_valid_extended_index(kind, MAX_NATIVE_WEAPON_INDEX));
            assert!(!is_valid_extended_index(kind, MAX_NATIVE_WEAPON_INDEX + 1));
        }
    }
}
