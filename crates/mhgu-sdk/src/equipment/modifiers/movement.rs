//! Local hunter movement. Percentages are relative to the corresponding GU
//! cost, interval, duration or distance. Zero leaves that quantity unchanged.

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
}
