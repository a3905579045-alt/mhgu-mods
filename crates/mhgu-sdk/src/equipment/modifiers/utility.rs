//! Optional changes to GU item, companion, gathering and perception rules.
//! Zero in any field leaves that part of the native calculation alone.

/// Sources eligible for an extra use when a finite field node runs out.
pub const BONE: u8 = 1;
pub const ACCOUNT: u8 = 2;
pub const MINING: u8 = 4;

/// Only the source's item-sharing rules travel to the recipient.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sharing {
    /// GU's full or half-strength sharing skill, zero for no override.
    pub native_skill: u16,
    /// Optional limit in world units within the same area. Zero keeps the whole area.
    pub share_radius: u16,
    /// GU mushroom IDs 292..301, bit zero = 292. A mask selects edible IDs.
    pub edible_mushrooms: u16,
    /// Fraction of full strength for GU's item-sharing events.
    pub share_numerator: u8,
    pub share_denominator: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Params {
    /// One additional field drop for each selected rItemData icon (bit = icon ID).
    pub extra_drop_icons: u32,
    pub sharing: Sharing,
    /// Relative increases, in percent, on top of the native values.
    pub item_duration: u8,
    pub barrel_damage: u8,
    pub companion_stats: u8,
    pub flash_radius: u8,
    pub paint_duration: u8,
    pub gather_speed: u8,
    /// Relative reductions in percent.
    pub eating_time_cut: u8,
    pub recognition_time_cut: u8,
    pub small_aggro_cut: u8,
    /// BONE, ACCOUNT and MINING bit set.
    pub extra_nodes: u8,
    /// Minimum intact-corpse chance, as a fraction, for breakable insects.
    pub intact_numerator: u8,
    pub intact_denominator: u8,
    /// Enable just the corresponding GU item or action checks.
    pub strong_dung: u8,
    pub fishing: u8,
    pub grilling: u8,
    pub gather_poise: u8,
}
