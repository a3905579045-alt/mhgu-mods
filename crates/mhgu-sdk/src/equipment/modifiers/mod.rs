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
#[allow(unpredictable_function_pointer_comparisons)]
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
    pub resource: weapon::Resource,
    /// Changes only the score compared for a new target, never stored threat.
    pub target_weight_cut: Option<impact::TargetWeightFn>,
}

/// Source adjustments for GU actions evaluated on a teammate's machine.
/// Derived from the provider's frozen profile, never a second network payload.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(unpredictable_function_pointer_comparisons)]
pub struct Support {
    pub items: utility::Sharing,
    /// The source's own controller parameters, including hunting horn melodies.
    pub weapon: weapon::Params,
    pub ordnance: impact::Ordnance,
    /// Replay this remote hunter's own weapon contacts using the departure profile.
    pub on_hit: Option<impact::HitFn>,
    /// Read-only remote clock. A reset with a zero actor ends the binding.
    pub observe: Option<extern "C" fn(&condition::Sample)>,
    /// Deliver confirmed weapon preparation to the same observer at zero elapsed time.
    pub preparation: bool,
    /// Read-only movement clock and action edges from this slot's GU replay.
    /// Edges have zero elapsed time. The receiver never applies hunter commands.
    pub movement: Option<extern "C" fn(slot: u8, sample: &movement::Sample)>,
    /// First overlapping large monster attack rejected by the live evade clock.
    /// No inference from a remote counter animation or invulnerability alone.
    pub on_evade:
        Option<extern "C" fn(slot: u8, actor: u32, attacker: crate::entity::MonsterSpawn)>,
    /// Same query for this hunter's frozen departure profile.
    pub target_weight_cut: Option<impact::TargetWeightFn>,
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
