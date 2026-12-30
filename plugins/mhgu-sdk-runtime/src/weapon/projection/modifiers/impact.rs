//! Per-attack modifiers. Read the bound hunter at the point GU resolves each
//! channel. In particular, never rescale the combined HP amount or a reused HDP.
use super::{inline, resume};
use crate::{gu::read, monster::damage};
use core::sync::atomic::{AtomicBool, Ordering};
use mhgu_sdk::{
    equipment::modifiers::impact::{Hit, HitFn, Params},
    hunter::party::Role,
    service::on_game_thread,
};

mod ordnance;
mod parts;
mod shots;
mod source;
mod stun;
pub(crate) use parts::{
    BreakContact, break_state, enabled as break_enabled, install as enable_break,
};
pub(crate) use source::attack;

pub(crate) fn begin_hunt() {
    source::begin_hunt();
    stun::reset();
}

pub(crate) fn hunter_slot(actor: u32) -> Option<u8> {
    let member = crate::weapon::party::find(actor)?;
    let role = if super::in_battle(actor) {
        Role::Player
    } else {
        Role::Remote
    };
    (member.role == role && unsafe { read::<u8>(actor, 4177) } == member.slot)
        .then_some(member.slot)
}

pub(crate) fn still_bound(hit: &Hit, callback: HitFn) -> bool {
    let current = if super::in_battle(hit.actor) {
        params(hit.actor).and_then(|p| p.on_hit)
    } else {
        super::peer_hit(hit.actor)
    };
    current.is_some_and(|f| core::ptr::fn_addr_eq(f, callback))
        && hunter_slot(hit.actor) == Some(hit.slot)
}

pub(crate) fn params(actor: u32) -> Option<Params> {
    if !on_game_thread() {
        return None;
    }
    super::with_actor(actor, |m| m.impact)
}

// A remote hunter's cEquip is only a carrier. Only replay the explicitly
// published channels of the same frozen hunter, never the receiver's skills.
fn strike_params(actor: u32) -> Option<Params> {
    params(actor).or_else(|| {
        let peer = super::peer_effects(actor)?;
        Some(Params {
            jumping: peer.jumping,
            stun: peer.stun,
            part_break: peer.part_break,
            ..Default::default()
        })
    })
}

fn scale(value: f32, percent: u8) -> f32 {
    if percent == 0 || value <= 0. {
        value
    } else {
        value * ((100. + f32::from(percent)) / 100.)
    }
}

pub(crate) fn rate(value: f32) -> Option<f32> {
    (value.is_finite() && value > 0.).then_some(value)
}

pub(super) fn enable_hits(base: u32) {
    static HITS: AtomicBool = AtomicBool::new(false);
    if !HITS.swap(true, Ordering::Relaxed) {
        source::install(base);
        inline(base, 0x1770cc, element);
        inline(base, 0x1772ac, critical_status);
        inline(base, 0x17733c, ailments);
        parts::install_hits(base);
    }
}

// Remote cEquip is only a carrier. A frozen peer's explicit multiplier
// grants skill 148 for this contact, never for another native skill query.
// Keep GU's projectile exclusions, positive roll and 2AD200 call intact.
#[unsafe(naked)]
unsafe extern "C" fn critical_status() {
    core::arch::naked_asm!(
        "mov r1,r6",
        "bl {check}",
        "bx r0",
        check = sym status_skill,
    );
}

extern "C" fn status_skill(native: u32, hit: u32) -> u32 {
    let peer = damage::current(hit, |h, r| {
        !super::in_battle(h.actor) && rate(r.critical_status).is_some()
    });
    let next = if peer && unsafe { read::<u32>(hit, 72) } & 0x20007 != 0 {
        0x1772c4
    } else if native == 1 {
        0x1772b4
    } else {
        0x17733c
    };
    forge::mem::text_addr() + next
}

pub(super) fn install(base: u32) {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::Relaxed) {
        return;
    }
    crate::monster::damage::enable();
    inline(base, 0x2b7c48, draw);
    inline(base, 0x1772bc, status);
    inline(base, 0x1774f8, physical);
    inline(base, 0x177c84, buildup);
    inline(base, 0x9e2c4, threat);
    shots::install(base);
    ordnance::install(base);
}

// 2B76CC has accepted a roll. R4 is the same set of modifiers used for
// skill 91. Keep 3021F4's random word, including any dual-affinity bits.
#[unsafe(naked)]
unsafe extern "C" fn draw() {
    core::arch::naked_asm!(
        "push {{r0,lr}}",
        "mov r0,r7",
        "mov r1,r4",
        "sxth r2,r5",
        "bl {adjust}",
        "mov ip,r1",
        "mov r1,r0",
        "pop {{r2,lr}}",
        "bx ip",
        adjust = sym draw_affinity,
    );
}

extern "C" fn draw_affinity(actor: u32, flags: u32, value: i32) -> u64 {
    let mut value = value as i16;
    if flags & 0x10 != 0
        && let Some(p) = params(actor)
    {
        value = value.saturating_add(p.draw_affinity);
    }
    resume(0x2b7c50, value as i32 as u32)
}

// 176AD0 already verified skill 148. Its low-byte test skips blast, which
// the actual 2AD200 multiplier table accepts. Keep GU's projectile exclusions,
// positive roll check, rounding and status observer on the same path.
#[unsafe(naked)]
unsafe extern "C" fn status() {
    core::arch::naked_asm!(
        "mov r0,r5",
        "ldr r1,[r6,#72]",
        "bl {check}",
        "bx r0",
        check = sym status_eligible,
    );
}

extern "C" fn status_eligible(actor: u32, flags: u32) -> u32 {
    let eligible = flags & 7 != 0
        || (flags & 0x20000 != 0 && params(actor).is_some_and(|p| p.critical_blast != 0));
    forge::mem::text_addr() + if eligible { 0x1772c4 } else { 0x17733c }
}

// 176AD0: S30 is GU's element correction for this particular contact.
// The sum in S20 has not yet gone through 149. Never mutate a hitzone row
// or the weapon's element flags to supply a second element.
#[unsafe(naked)]
unsafe extern "C" fn element() {
    core::arch::naked_asm!(
        "vadd.f32 s0,s18,s0",
        "vmul.f32 s20,s30,s0",
        "push {{r0,r1}}",
        "mov r0,r6",
        "vmov r1,s20",
        "vmov r2,s30",
        "ldr r3,[sp,#0x3c]",
        "bl {adjust}",
        "vmov s20,r0",
        "mov ip,r1",
        "pop {{r0,r1}}",
        "bx ip",
        adjust = sym elemental,
    );
}

extern "C" fn elemental(hit: u32, bits: u32, correction: u32, base: u32) -> u64 {
    let (extra, peer) = damage::current(hit, |h, r| {
        let flags = unsafe { read::<u32>(hit, 72) };
        let fire = if flags & 0x208010 == 0x10 && h.fire > 0 {
            base as f32 * f32::from(r.fire_zone_add)
        } else {
            0.
        };
        let thunder = if h.fixed {
            0.
        } else {
            f32::from(h.thunder) * f32::from(r.thunder_add)
        };
        let peer = !super::in_battle(h.actor) && rate(r.critical_element).is_some();
        ((fire + thunder) / 100., peer)
    });
    let value = if extra > 0. {
        (f32::from_bits(bits) + extra * f32::from_bits(correction)).to_bits()
    } else {
        bits
    };
    // Supply 149 only for this remote hit. 1770E0 still tests the native
    // element mask, shell group, ammo index and resolved critical multiplier.
    resume(if peer { 0x1770e0 } else { 0x1770d4 }, value)
}

// Both branches of GU's 148 check arrive here. This stack copy is the
// current dose, after critical status and before the +148 motion correction.
#[unsafe(naked)]
unsafe extern "C" fn ailments() {
    core::arch::naked_asm!(
        "mov r0,r6",
        "ldr r1,[sp,#0x34]",
        "bl {adjust}",
        "str r0,[sp,#0x34]",
        "mov ip,r1",
        "mov r0,r5",
        "mov r1,#184",
        "bx ip",
        adjust = sym dose,
    );
}

extern "C" fn dose(hit: u32, amount: u32) -> u64 {
    let flags = unsafe { read::<u32>(hit, 72) };
    let mut value = amount;
    if amount > 0 && flags & 0x2000_0000 == 0 && flags & 0x20007 != 0 {
        let factor = damage::current(hit, |_, r| {
            let blast = if flags & 0x20000 != 0 {
                rate(r.blast_buildup)
            } else {
                None
            };
            rate(r.status).unwrap_or(1.) * blast.unwrap_or(1.)
        });
        if let Some(factor) = rate(factor).filter(|&f| f != 1.) {
            value = ((amount as f32 * factor) as u32).min(i16::MAX as u32);
        }
    }
    resume(0x177344, value)
}

// 176AD0: skill 199 uses the negative attack flag or these reaction IDs.
// Only S16 is physical. S20 holds the independently resolved element.
#[unsafe(naked)]
unsafe extern "C" fn physical() {
    core::arch::naked_asm!(
        "mov r0,r5",
        "mov r1,r6",
        "mov r2,r8",
        "vmov r3,s16",
        "bl {adjust}",
        "vmov s16,r0",
        "vadd.f32 s0,s20,s16",
        "vmov.f32 s4,#1.0",
        "bx r1",
        adjust = sym jumping,
    );
}

extern "C" fn jumping(actor: u32, hit: u32, reaction: u32, bits: u32) -> u64 {
    let flags = unsafe { read::<i32>(hit, 64) };
    let mut value = f32::from_bits(bits);
    if let Some(p) = strike_params(actor)
        && p.jumping != 0
        && (flags < 0 || matches!(reaction, 34..=36 | 73) || damage::jumping(actor, hit))
    {
        value = scale(value, p.jumping);
    }
    let percent = damage::current(hit, |h, r| if h.fixed { 0 } else { r.physical_pct });
    if value > 0. && percent != 0 {
        // Multiplying by a pre-rounded 1.05 would truncate a 100-point hit to 104.
        value = value * f32::from(percent) / 100.;
    }
    resume(0x177500, value.to_bits())
}

// Scale the *current contact* after GU's doubling flags and before the skill
// and hitzone checks. Projectiles also reach this point with their own KO.
#[unsafe(naked)]
unsafe extern "C" fn buildup() {
    core::arch::naked_asm!(
        "mov r0,r9",
        "add r1,sp,#0x1c",
        "bl {adjust}",
        "ldr r7,[sp,#0x1c]",
        "ldr r4,[sp,#0x20]",
        "bx r0",
        adjust = sym scale_buildup,
    );
}

extern "C" fn scale_buildup(actor: u32, amounts: &mut [u32; 2]) -> u32 {
    if let Some(p) = strike_params(actor) {
        let [stun, exhaust] = amounts;
        if p.stun != 0 && (1..=255).contains(stun) {
            *stun = stun::points(actor, *stun, p.stun);
        }
        if p.exhaust != 0 && (1..=255).contains(exhaust) {
            *exhaust = (*exhaust * (100 + u32::from(p.exhaust)) / 100).min(255);
        }
    }
    forge::mem::text_addr() + 0x177c8c
}

// 9DD40's hunter branch, after GU has calculated this player's contribution.
// BB75C still owns the total cap. Ignore shared, non-damaging and AI-only calls.
#[unsafe(naked)]
unsafe extern "C" fn threat() {
    core::arch::naked_asm!(
        "mov r0,r7",
        "mov r1,r9",
        "mov r2,r8",
        "mov r3,r6",
        "bl {adjust}",
        "mov r6,r0",
        "mov ip,r1",
        "mov r0,r9",
        "mov r1,r10",
        "bx ip",
        adjust = sym contribution,
    );
}

extern "C" fn contribution(actor: u32, target: u32, damage: i32, value: i32) -> u64 {
    let mut amount = value;
    if damage > 0
        && value > 0
        && let Some(p) = params(actor)
        && p.threat != 0
        && unsafe { read::<u8>(target, 29728) } != 0
    {
        amount = value * (100 + i32::from(p.threat)) / 100;
    }
    resume(0x9e2cc, amount as u32)
}

pub(super) fn enable_targeting(base: u32) {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if !INSTALLED.swap(true, Ordering::Relaxed) {
        inline(base, 0xc60d0, compare_target);
    }
}

// C5B14 has checked eligibility and the raw BC7C4 score against +592.
// R1 is the candidate's comparison score (-1 when excluded). Distance
// selection uses S26 instead. GU still resolves ties and commits the winner.
#[unsafe(naked)]
unsafe extern "C" fn compare_target() {
    core::arch::naked_asm!(
        "ldr r0,[sp,#0x48]",
        "cmp r0,#0",
        "moveq r0,r5",
        "movne r0,#0",
        "mov r2,r4",
        "mov r3,r9",
        "bl {adjust}",
        "mov ip,r1",
        "mov r1,r0",
        "ldrb r0,[sp,#0x38]",
        "bx ip",
        adjust = sym target_score,
    );
}

extern "C" fn target_score(actor: u32, score: i32, slot: u8, monster: u32) -> u64 {
    let mut weight = score as u32;
    if actor != 0
        && score > 0
        && on_game_thread()
        && unsafe { read::<u8>(monster, 29728) } != 0
        && hunter_slot(actor) == Some(slot)
    {
        let query = if super::in_battle(actor) {
            super::with_actor(actor, |m| m.target_weight_cut).flatten()
        } else {
            super::public::support(actor).and_then(|p| p.target_weight_cut)
        };
        if let Some(query) = query {
            let percent = 100u8.saturating_sub(query(actor, slot));
            weight = (u64::from(weight) * u64::from(percent) / 100) as u32;
        }
    }
    resume(0xc60d8, weight)
}
