//! Per-attack modifiers. Read the bound hunter at the point GU resolves each
//! channel. In particular, never rescale the combined HP amount or a reused HDP.
use super::{inline, resume};
use crate::gu::read;
use mhgu_sdk::{equipment::modifiers::impact::Params, service::on_game_thread};

mod ordnance;
mod parts;
mod shots;
pub(crate) use parts::BreakContact;

pub(crate) fn params(actor: u32) -> Option<Params> {
    if !on_game_thread() {
        return None;
    }
    super::with_actor(actor, |m| m.impact)
}

fn scale(value: f32, percent: u8) -> f32 {
    if percent == 0 || value <= 0. {
        value
    } else {
        value * ((100. + f32::from(percent)) / 100.)
    }
}

pub(super) fn install(base: u32) {
    crate::monster::damage::enable();
    inline(base, 0x2b7c48, draw);
    inline(base, 0x1772bc, status);
    inline(base, 0x1774f8, physical);
    inline(base, 0x177c84, buildup);
    inline(base, 0x9e2c4, threat);
    parts::install(base);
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

// 176AD0: skill 199 uses the negative attack flag or these reaction IDs.
// Only S16 is physical. S20 holds the independently resolved element.
#[unsafe(naked)]
unsafe extern "C" fn physical() {
    core::arch::naked_asm!(
        "mov r0,r5",
        "ldr r1,[r6,#64]",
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

extern "C" fn jumping(actor: u32, flags: i32, reaction: u32, bits: u32) -> u64 {
    let mut value = f32::from_bits(bits);
    if (flags < 0 || matches!(reaction, 34..=36 | 73))
        && let Some(p) = params(actor)
    {
        value = scale(value, p.jumping);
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
    if let Some(p) = params(actor) {
        for (value, bonus) in amounts.iter_mut().zip([p.stun, p.exhaust]) {
            if bonus != 0 && (1..=255).contains(value) {
                *value = (*value * (100 + u32::from(bonus)) / 100).min(255);
            }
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
