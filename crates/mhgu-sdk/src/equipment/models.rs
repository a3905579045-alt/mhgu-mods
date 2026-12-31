//! Read-only model bindings. Keys identify registrations, not unique mesh paths.
use crate::{
    armor::ArmorPart,
    weapon::{EquipmentId, WeaponKind},
};
use core::ffi::CStr;

#[repr(C, u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelKey {
    /// Process-local handle returned by equipment_session::register_model.
    Private(u16),
    /// GU weapon class and its low row or full-width Classic ID.
    NativeWeapon(WeaponKind, u16),
    /// Global Classic equipment ID for a dedicated weapon class.
    Independent(EquipmentId),
    /// Armor table part and Classic series.
    Armor(ArmorPart, u16),
}

/// Owned copy of an optional GU resource path. Empty means the registration
/// did not override this field. Native defaults are not manufactured here.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelPath([u8; 128]);

impl ModelPath {
    #[doc(hidden)]
    pub fn copy_from(path: Option<&CStr>) -> Self {
        let mut out = Self([0; 128]);
        if let Some(bytes) = path.map(CStr::to_bytes).filter(|p| p.len() < 128) {
            out.0[..bytes.len()].copy_from_slice(bytes);
        }
        out
    }

    pub fn as_c_str(&self) -> Option<&CStr> {
        CStr::from_bytes_until_nul(&self.0)
            .ok()
            .filter(|s| !s.is_empty())
    }
}

/// A snapshot of a registration, independent of later table initialization.
/// Armor stores the male paths in archive/model/chain. For private armor the
/// common archive and, unless overridden, the same mesh and chain serve both.
#[repr(C)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelInfo {
    pub key: ModelKey,
    /// GU equipment category (1–5 or 7–21), or the dedicated weapon type.
    pub kind: u16,
    /// Public equipment ID of a dedicated weapon, otherwise zero.
    pub registered_id: u16,
    #[doc(hidden)]
    pub model_number: u16,
    #[doc(hidden)]
    pub assigned: bool,
    pub archive: ModelPath,
    pub model: ModelPath,
    pub offhand_model: ModelPath,
    pub chain: ModelPath,
    pub female_archive: ModelPath,
    pub female_model: ModelPath,
    pub female_chain: ModelPath,
}

impl ModelInfo {
    /// None for a private resource, dedicated weapon or pending automatic ID.
    pub fn model_id(&self) -> Option<u16> {
        self.assigned.then_some(self.model_number)
    }

    #[doc(hidden)]
    pub fn new(key: ModelKey, kind: u16, registered_id: u16, number: Option<u16>) -> Self {
        Self {
            key,
            kind,
            registered_id,
            model_number: number.unwrap_or(0),
            assigned: number.is_some(),
            archive: ModelPath::copy_from(None),
            model: ModelPath::copy_from(None),
            offhand_model: ModelPath::copy_from(None),
            chain: ModelPath::copy_from(None),
            female_archive: ModelPath::copy_from(None),
            female_model: ModelPath::copy_from(None),
            female_chain: ModelPath::copy_from(None),
        }
    }
}
