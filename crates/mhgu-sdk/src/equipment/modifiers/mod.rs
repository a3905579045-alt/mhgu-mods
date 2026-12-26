//! Optional adjustments to a single hunter's private equipment.
//! All-zero parameters preserve the underlying GU calculations.
pub mod condition;
pub mod defense;
pub mod impact;
pub mod movement;
pub mod utility;
pub mod weapon;

/// Apply to a non-zero attribute, after GU resolves the round or coating.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attribute {
    pub increase_pct: u8,
    pub add: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Additional capacity after GU applies its meal and item limits.
    pub health: u16,
    /// Additional usable units on the weapon's existing sharpness curve.
    pub sharpness: u16,
    /// GU weapon element ID minus one. Does not affect weapon-derived arrows.
    pub projectile: [Attribute; 9],
    pub condition: condition::Params,
    pub defense: defense::Params,
    pub impact: impact::Params,
    pub movement: movement::Params,
    pub utility: utility::Params,
    pub weapon: weapon::Params,
}

/// Source adjustments for GU actions evaluated on a teammate's machine.
/// Derived from the provider's frozen profile, never a second network payload.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Support {
    pub items: utility::Sharing,
    pub melody: weapon::Melody,
}

/// Already evaluated by GU and the active controller. Read-only, no timers advance.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Active {
    pub conditions: u32,
    pub sharpness_lock: bool,
    pub stamina_recovery: bool,
    pub ailment_mitigation: bool,
}
