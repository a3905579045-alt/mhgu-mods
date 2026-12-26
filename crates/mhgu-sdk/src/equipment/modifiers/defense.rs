//! Optional adjustments at GU's hunter damage, reaction and healing stages.
//! Percentages are relative to the native value. Zero leaves that stage alone.

/// Replace a trip with the corresponding front/back flinch.
pub const SOFTEN_TRIP: u8 = 1;
/// Suppress the trip reaction, keeping damage and ailment buildup.
pub const IGNORE_TRIP: u8 = 2;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Params {
    /// Extra speed (%) of natural recovery up to GU's recoverable HP.
    pub red_recovery_speed: u16,
    /// Maximum interval between qualifying hits, in GU time units.
    pub hit_window: u16,
    /// A single burst of contacts may count once within this many time units.
    pub hit_interval: u16,
    /// Positive damage contacts on large monsters per heal, and base HP per heal.
    pub hits_per_heal: u8,
    pub hit_heal: u8,
    pub healing_bonus: u8,
    /// Damage reduction on the native positive protection roll.
    pub protection_cut: u8,
    /// Additional points removed from GU's guard impact, before recoil selection.
    pub guard_impact_cut: u8,
    pub guard_cost_cut: u8,
    pub ignore_flinch: u8,
    pub trip_response: u8,
    /// Duration reductions for small and large reactions, respectively.
    pub roar_cut: [u8; 2],
    pub wind_cut: [u8; 2],
    pub tremor_cut: [u8; 2],
    pub blight_time_cut: u8,
    pub defense_down_time_cut: u8,
    pub paralysis_time_cut: u8,
    pub sleep_time_cut: u8,
    pub stun_time_cut: u8,
    /// Fraction of poison damage ticks to skip. Zero denominator disables it.
    pub poison_skip: u8,
    pub poison_period: u8,
    pub blast_delay: u8,
    pub blast_damage_cut: u8,
    pub prevent_blast: u8,
    pub bleed_damage_cut: u8,
    pub prevent_mud: u8,
}
