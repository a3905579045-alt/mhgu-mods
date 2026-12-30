//! Local hunter movement. Percentages are relative to the corresponding GU
//! cost, interval, duration or distance. Zero leaves that quantity unchanged.

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(unpredictable_function_pointer_comparisons)]
pub struct Params {
    pub continuous_cost_cut: u8,
    pub fixed_cost_cut: u8,
    pub wall_cost_cut: u8,
    pub recovery_speed: u8,
    pub hunger_interval: u8,
    /// Minimum reduction for discrete costs during a GU ailment.
    pub ailment_cost_cut: u8,
    /// Extra 60 Hz units for the ordinary evade timer, including its
    /// alternative minimum while afflicted.
    pub evade_frames: u8,
    pub ailment_evade_frames: u8,
    pub evade_distance: u8,
    pub sheathe_time_cut: u8,
    pub landing_time_cut: u8,
    pub crouch_speed: u8,
    pub dive_distance: u8,
    /// 0 uses GU's skill check. Positive allows forward dives, negative
    /// retains panic dives only, even with GU's fixed-cost reduction.
    pub forward_dive: i8,
    pub airborne_flinch_resist: bool,
    /// Trigger a timed reduction on crossing this percentage of max HP.
    pub low_health_percent: u8,
    pub low_health_cost_cut: u8,
    pub low_health_frames: u16,
    /// Observe the local quest hunter and return the current adjustments.
    /// Called on the game thread, without holding the equipment binding.
    pub update: Option<extern "C" fn(&Sample) -> Adjustment>,
}

/// One completed evasive action. Hunter Arts use their own event.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Evade {
    #[default]
    None,
    Roll,
    Step,
    Aerial,
}

/// A single notification per activation, independent of gauge changes.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Art {
    #[default]
    None,
    Started,
    /// Replaces Started for an art that automatically puts the weapon away.
    AutoSheatheEnded,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    /// Valid only for the duration of this call.
    pub actor: u32,
    /// GU 60 Hz units. An action notification may carry zero elapsed time.
    pub elapsed: f32,
    /// GU style index or the registered style ID.
    pub style: u16,
    pub drawn: bool,
    /// Voluntary locomotion, including sprinting and moving while aiming.
    pub moving: bool,
    pub evading: bool,
    pub sheathing: bool,
    pub evade: Evade,
    /// Draw state at the start of the completed evade.
    pub evade_drawn: bool,
    pub art: Art,
    /// Newly spent stamina in displayed points after waivers and clamping.
    /// Does not include damage, recovery or a reduction of the maximum.
    pub stamina_spent: f32,
    /// GU's same-area large monster check, as in condition::Sample.
    pub engaged: bool,
    /// The replayed hunter is in a committed GU launch reaction.
    pub launched: bool,
}

/// Replaces the previous result. All zeroes leave static modifiers intact.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Adjustment {
    /// Percent increase to horizontal drawn locomotion only.
    pub drawn_speed: u8,
    /// Minimum bonus in GU 60 Hz units for an ordinary evade.
    pub evade_frames: u8,
    /// Minimum percentage reduction for discrete stamina costs.
    pub fixed_cost_cut: u8,
    /// Further percentage reduction applied only to the resulting evade cost.
    pub evade_cost_cut: u8,
    /// Percent increase to natural hunger after interval adjustments.
    pub hunger_speed: u8,
}

/// Resolved for a controller managing its own movement. Values are zero for
/// an unbound hunter. Native GU timers and stamina debits are already adjusted.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StyleModifiers {
    pub evade_frames: u8,
    pub evade_distance: u8,
    pub fixed_cost_cut: u8,
    pub evade_cost_cut: u8,
}

/// Positive cost at GU 2A6080. Preserve native penalties, take the better
/// general discount, then apply any additional evade-only reduction.
pub fn fixed_cost(base: f32, native: f32, cut: u8, evade_cut: u8) -> f32 {
    let discount = |cost: f32, pct: u8| {
        if pct == 0 {
            cost
        } else {
            cost * f32::from(100 - pct.min(100)) / 100.
        }
    };
    discount(native.min(discount(base.max(native), cut)), evade_cut)
}
