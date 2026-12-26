//! Optional changes to one hunter's GU attacks. Zero leaves each channel untouched.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Params {
    /// Percentage points added when GU creates a draw attack's affinity roll.
    pub draw_affinity: i16,
    /// Minimum positive physical critical multiplier, in percent of normal damage.
    pub positive_critical: u8,
    /// Include blast buildup in GU's Critical Status eligibility test.
    pub critical_blast: u8,
    /// Relative increases, in percent, to existing contributions.
    pub part_break: u8,
    pub stun: u8,
    pub exhaust: u8,
    pub jumping: u8,
    pub threat: u8,
    /// Physical shot damage. A spread power shot takes the larger of the two.
    pub normal: u8,
    pub pierce: u8,
    pub spread: u8,
    pub power_shot: u8,
    pub arc_shot: u8,
    pub internal_ammo: u8,
    /// Separate GU projectile or explosion stages, in percent.
    pub siege: u8,
    pub shelling: u8,
    pub impact_phial: u8,
    pub crag_explosion: u8,
    /// Reduction in the newly started Wyvern's Fire cooldown, in percent.
    pub wyvern_cooldown_cut: u8,
}
