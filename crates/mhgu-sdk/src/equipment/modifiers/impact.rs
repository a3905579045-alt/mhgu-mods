//! Optional changes to one hunter's GU attacks. Zero leaves each channel untouched.
use crate::entity::MonsterSpawn;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(unpredictable_function_pointer_comparisons)]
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
    pub ordnance: Ordnance,
    /// Optional local weapon policy. Called on the game thread without a binding lock.
    pub on_hit: Option<HitFn>,
}

/// Separate GU projectile or explosion stages, in percent. Kept together so
/// controllers can read the same numbers without borrowing the hit callback.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ordnance {
    pub siege: u8,
    pub shelling: u8,
    pub impact_phial: u8,
    pub crag_explosion: u8,
    /// Reduction in the newly started Wyvern's Fire cooldown, in percent.
    pub wyvern_cooldown_cut: u8,
}

impl Ordnance {
    pub fn wyvern_cooldown(self, base: f32) -> f32 {
        base * (f32::from(100u8.saturating_sub(self.wyvern_cooldown_cut)) / 100.)
    }
}

/// Addresses and borrows are valid only during this call. Use `spawn` across frames.
/// A frozen peer profile can supply a separate callback. Every replay counts its
/// accepted hits, but only the monster's GU controller submits extra damage and KO.
pub type HitFn = unsafe extern "C" fn(&Hit, &mut Reply);

/// Read the current percentage reduction (0..=100) to this hunter's score
/// during GU target selection. No contact is required. Zero preserves GU.
pub type TargetWeightFn = extern "C" fn(actor: u32, slot: u8) -> u8;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// Before GU rolls affinity. A blocked hit can end here. Do not consume a proc yet.
    #[default]
    Before,
    /// GU accepted positive damage for this exact contact and stagger part.
    Applied,
    /// GU detonated a blast caused by this hunter. Never a second weapon hit.
    Blast,
}

/// A snapshot of the target at the time of contact, including the selected GU hitzone.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Hit {
    pub actor: u32,
    pub target: u32,
    pub position: [f32; 3],
    /// Opaque identity of one action or projectile. Compare for equality only.
    pub attack: u32,
    /// Zero before resolution. Applied damage or the separate native blast amount.
    pub amount: u32,
    pub spawn: MonsterSpawn,
    pub phase: Phase,
    /// Live GU hunter slot (0..4). The local hunter can occupy any slot.
    pub slot: u8,
    pub part: u8,
    pub hitzone: u8,
    pub fire: u8,
    pub thunder: u8,
    pub large: bool,
    pub ranged: bool,
    pub fixed: bool,
    pub angry: bool,
    pub poisoned: bool,
    /// Has a break stage, including a part whose final stage is complete.
    pub breakable: bool,
    pub broken: bool,
    /// The struck volume accepts GU head stun buildup.
    pub stun_head: bool,
    /// Resolved positive critical. Always false during Before.
    pub positive: bool,
}

/// Floating-point multipliers are ratios (1.0 is neutral). Zero always preserves GU's value.
/// Only the two extra damage fields are read during Applied. Blast is notification only.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Reply {
    /// Signed percentage points added to this contact's existing affinity roll.
    pub affinity: i16,
    /// Positive physical critical floor as a percentage of normal damage.
    pub positive_critical: u8,
    /// Physical damage as a percentage of the original, before GU truncates.
    pub physical_pct: u8,
    /// Replace the multiplier after GU's element, projectile and critical checks.
    /// Local contacts require skill 149 or 148 respectively. For a peer, a
    /// positive value supplies that skill, including blast for Critical Status.
    pub critical_element: f32,
    pub critical_status: f32,
    pub status: f32,
    pub blast_buildup: f32,
    pub blast_damage: f32,
    pub critical_stagger: f32,
    pub part_break: f32,
    pub fire_zone_add: u8,
    /// Additional thunder on the original hit, before motion correction and hitzone.
    pub thunder_add: u16,
    pub stun_add: u8,
    /// Separate damage before quest defense, without another attack or art gain.
    pub extra_fixed: u16,
    /// Separate base thunder before the struck volume's thunder hitzone and defense.
    pub extra_thunder: f32,
}
