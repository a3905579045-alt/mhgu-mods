//! Optional policy for the local hunter's battle conditions. Only values cross
//! the plugin boundary. The callback never receives a GU object or owns a timer in GU.

pub const ENRAGED: u32 = 1 << 0;
pub const FULL_HEALTH: u32 = 1 << 1;
pub const RED_HEALTH: u32 = 1 << 2;
pub const LOW_HEALTH: u32 = 1 << 3;
pub const FAINTED: u32 = 1 << 4;
pub const COMBAT_BONUS: u32 = 1 << 5;
pub const FULL_STAMINA: u32 = 1 << 6;
pub const TIMED_GUARD: u32 = 1 << 7;
pub const RECOVERED: u32 = 1 << 8;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(unpredictable_function_pointer_comparisons)]
pub struct Params {
    /// Requested condition bits. Zero disables observation and stat updates.
    pub watch: u32,
    /// Opaque, copied with the loadout. Never interpreted by the runtime.
    pub data: [u8; 8],
    pub update: Option<extern "C" fn(&Params, &Sample) -> Adjustment>,
}

/// One observation on the game thread. Only the hunter timer advances elapsed
/// time (GU 60 Hz units). Guard settlement can also deliver a zero-time sample.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    /// GU status words with tiers of the same ailment grouped together.
    pub ailments: u64,
    pub blights: u32,
    pub faints: u32,
    /// Actual HP lost since the last observation, before any subsequent heals.
    pub damage: u32,
    pub elapsed: f32,
    pub stamina: f32,
    pub max_stamina: f32,
    pub health: i16,
    pub max_health: i16,
    pub red_health: i16,
    pub native_full_health: bool,
    pub enraged: bool,
    pub engaged: bool,
    pub guarding: bool,
    pub guarded: bool,
    /// Discard previous observations on entry, a different quest, faint or exit.
    pub reset: bool,
}

/// Deltas to the current weapon stance, before GU applies food, inventory and
/// native skills. Relative changes are increments, so zero is always neutral.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Adjustment {
    pub active: u32,
    pub attack: i16,
    /// Additional basis points, applied before the flat attack delta.
    pub attack_bp: u16,
    pub affinity: i16,
    pub defense: i16,
    pub element: i16,
    pub status_percent: u16,
    pub stamina_reduction: u16,
}
