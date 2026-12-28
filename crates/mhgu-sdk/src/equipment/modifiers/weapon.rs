//! Optional deltas for GU weapon mechanics. Zero preserves the native path.
//! Controllers using the corresponding native routines already receive these
//! adjustments. Only apply them explicitly to independently managed mechanics.

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Params {
    /// GU timer units (60 per second) after a successful whetstone action.
    pub sharpness_lock_ticks: u16,
    /// Reduction in time to charge. A rate-based controller divides its
    /// normal rate by (1 - reduction / 100).
    pub charge_time_reduction_pct: u8,
    /// Increase to positive weapon gauge changes, excluding hunter arts.
    pub gauge_gain_pct: u8,
    /// Increase to ordinary powered-state lifetimes, excluding hunter arts.
    pub power_duration_pct: u8,
    /// Strokes removed from the sharpening action, retaining at least one.
    pub sharpening_strokes_removed: u8,
    /// Additional capacity only. Neither field grants a reload.
    pub extra_shells: u8,
    pub extra_phials: u8,
    pub melody: Melody,
}

/// Increases to a performer's initial and encore durations and to
/// immediate recovery melodies, respectively.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Melody {
    pub duration_pct: u8,
    pub healing_pct: u8,
}

/// Successful GU actions reported in the condition sample. Automatic refills
/// and changes to a gauge or magazine alone do not generate these events.
pub const SHARPENED: u8 = 1;
pub const RELOADED: u8 = 2;
pub const BLAST_COATED: u8 = 3;

/// Overrides at GU's point of consumption. Leave an override at zero to keep
/// the native decision. These do not change the style controller's Params.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Resource {
    /// Probability of waiving a sharpness charge, in percent.
    pub sharpness_save_pct: u8,
    /// Probability of sparing a round or coating when charged to the pouch.
    pub ammo_save_pct: u8,
    /// Waive the current melee hit's charge on a positive affinity roll.
    pub critical_sharpness: bool,
    /// Minimum physical multiplier as a percentage for close-range coating.
    pub close_coating_pct: u8,
    /// Observe successful sharpening, manual reloads and blast coating.
    pub preparation: bool,
    /// Minimum progress per evade as a percentage of GU's melee repair
    /// threshold, rounded up to whole points. Requires a native counter.
    pub evade_sharpness_pct: u8,
}
