//! GU 1.4 hunter defense. Only a live, locally bound hunter supplies adjustments.
use super::{inline, resume, with_actor};
use crate::gu::{gu, read, set};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use mhgu_sdk::{
    combat::collision::hurt::HurtScene, entity::MonsterSpawn,
    equipment::modifiers::defense::Params, monster::MonsterKind, sync::Shared,
};

mod direct;
mod evade;
mod reactions;
mod recovery;
mod status;

pub(super) fn install_contacts(base: u32) {
    evade::install_contacts(base);
}

fn params(actor: u32) -> Option<Params> {
    with_actor(actor, |m| m.defense)
}

pub(super) fn install(base: u32) {
    reactions::install(base);
    recovery::install(base);
    status::install(base);
    inline(base, 0x2f4a5c, impact);
    inline(base, 0x2a60d8, cost);
    inline(base, 0x2f0ff4, protect);
}

pub(super) fn enter(actor: u32) {
    static DIRECT: AtomicBool = AtomicBool::new(false);
    static EVADE: AtomicBool = AtomicBool::new(false);
    if let Some(p) = params(actor) {
        let base = forge::mem::text_addr();
        if (p.before_hit.is_some() || p.on_damage.is_some() || p.on_reaction.is_some())
            && !DIRECT.swap(true, Relaxed)
        {
            direct::install(base);
        }
        if p.on_evade.is_some() && !EVADE.swap(true, Relaxed) {
            evade::install(base);
        }
    }
    evade::reset();
    status::reset();
    recovery::enter(actor);
}

pub(super) fn leave(actor: u32) {
    bubbles(actor, false);
    evade::reset();
    status::reset();
    recovery::leave(actor);
}

// A request can coexist with GU's own light bubbles. Only the held timer
// belongs to us. 53AA84 leaves this finite value unchanged at game speed.
static BUBBLES: AtomicU32 = AtomicU32::new(0);
const HELD: f32 = f32::MAX;
const LIGHT: u32 = 0x4000;
const LIGHTS: u32 = 0x1c000;
const HEAVY: u64 = 0x6_0020_0000;

// 29EDF4 puts the two tiers in different status words. Group them in the
// observation only, so changing tier or colour never reports a recovery.
pub(super) fn group_bubbles((ailments, blights): (u64, u32)) -> (u64, u32) {
    if ailments & HEAVY != 0 || blights & LIGHTS != 0 {
        (ailments | HEAVY, blights | LIGHTS)
    } else {
        (ailments, blights)
    }
}

fn can_hold_bubbles(actor: u32) -> bool {
    // 29CC40 includes the heavy bubble actions after the counter clears.
    // Skill 167 supplies its own bonuses in 2A69DC / 2A5EBC.
    with_actor(actor, |_| ()).is_some()
        && unsafe {
            read::<i16>(actor, 5078) > 0
                && read::<u64>(actor, 10304) & HEAVY == 0
                && gu!(0x29cc40, actor) == 0
                && gu!(0x2864c4, actor, 167) == 0
        }
}

fn hold_bubbles(actor: u32) {
    // 2DF834 sets the type, timer and immediate status bit. 29EDF4 rebuilds
    // the bit every frame for the native effect selectors 44D260 / 4590D8.
    unsafe {
        set(actor, 10592, 0u32);
        set(actor, 10596, HELD);
        set(actor, 10600, 0u32);
        set(actor, 10320, (read::<u32>(actor, 10320) & !LIGHTS) | LIGHT);
    }
}

pub(super) fn bubbles(actor: u32, active: bool) {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if actor == 0 {
        return;
    }
    if active {
        if !can_hold_bubbles(actor) {
            return;
        }
        let timer = unsafe { read::<f32>(actor, 10596) };
        if timer == HELD {
            return;
        }
        if timer <= 0. {
            if unsafe { read::<u32>(actor, 10320) & LIGHTS != 0 } {
                return;
            }
            hold_bubbles(actor);
        }
        if !INSTALLED.swap(true, Relaxed) {
            inline(forge::mem::text_addr(), 0x29d2c0, bubble_timer);
        }
        BUBBLES.store(actor, Relaxed);
    } else if BUBBLES.compare_exchange(actor, 0, Relaxed, Relaxed).is_ok() {
        unsafe {
            let timer = read::<f32>(actor, 10596);
            if timer == HELD {
                set(actor, 10596, 0f32);
            } else if timer != 0. || read::<i32>(actor, 10560) > 0 {
                // 2F4258 clears the timer before 29EDF4 replaces the light
                // bit with heavy bubbles. Leave GU's transition intact.
                return;
            }
            // 2F22E8 may already have zeroed the timer on a hit.
            set(actor, 10320, read::<u32>(actor, 10320) & !LIGHT);
        }
    }
}

// 29CEC4 decrements +10596 after condition sampling. Take over on the
// exact expiring step so neither 29EDF4 nor the next sample sees a cure.
// A hit, cleanse or upgrade to heavy bubbles already set the timer to zero.
#[unsafe(naked)]
unsafe extern "C" fn bubble_timer() {
    core::arch::naked_asm!(
        "mov r0,r4",
        "vmov r1,s16",
        "bl {step}",
        "vmov.f32 s0,s16",
        "bx r1",
        step = sym bubble_step,
    );
}

extern "C" fn bubble_step(actor: u32, rate: u32) -> u64 {
    if BUBBLES.load(Relaxed) == actor {
        let left = unsafe { read::<f32>(actor, 10596) };
        if left > 0.
            && left != HELD
            && left <= unsafe { read::<f32>(actor, 28) } * f32::from_bits(rate)
            && can_hold_bubbles(actor)
        {
            hold_bubbles(actor);
        }
    }
    // Replay MOVW R0,#0x2964. GU still calls 53AA84 with its original rate.
    resume(0x29d2c8, 10596)
}

// 178B00 and 175FF4 copy a monster's set ID for a body attack or its projectile.
// Never resolve a stale ID from a different incoming source category.
fn attacker(actor: u32) -> Option<MonsterSpawn> {
    let id = unsafe { read::<u16>(actor, 12826) };
    if id == u16::MAX || !matches!(unsafe { read::<u8>(actor, 12886) }, 2 | 8) {
        return None;
    }
    large_monster(actor, |_, spawn| spawn.set_id == id)
}

fn large_monster(actor: u32, matches: impl Fn(u32, MonsterSpawn) -> bool) -> Option<MonsterSpawn> {
    let scene = unsafe { HurtScene::from_raw(actor) }?;
    scene.monsters().find_map(|monster| {
        let spawn = monster.spawn();
        (MonsterKind::new(spawn.kind).is_valid_large() && matches(monster.actor_address(), spawn))
            .then_some(spawn)
    })
}

// GU 2F2ABC marks support effects. 16B15C also filters non-hunter attacks.
// Wind pressure, tremors and roars have separate reaction paths in 2EE508.
fn attack(kind: u8) -> bool {
    !matches!(kind, 4..=9 | 18 | 19 | 25..=29 | 37..=47 | 52 | 58 | 65 | 67..=70)
}

pub(super) fn tick(actor: u32) {
    recovery::tick(actor);
}

fn remaining(cut: u8) -> f32 {
    f32::from(100u8.saturating_sub(cut)) / 100.
}

// 2F4A2C has already excluded nonstandard guards via vtable+1432. R5
// holds the original impact. Keep the stack copy in sync for GU's no-skill
// path and let the weapon's vtable+2168 make the final adjustment.
#[unsafe(naked)]
unsafe extern "C" fn impact() {
    core::arch::naked_asm!(
        "mov r0,r4",
        "mov r1,r5",
        "bl {adjust}",
        "mov r5,r0",
        "str r0,[sp,#4]",
        "mov ip,r1",
        "mov r0,r4",
        "mov r1,#168",
        "bx ip",
        adjust = sym guard_impact,
    );
}

extern "C" fn guard_impact(actor: u32, power: u32) -> u64 {
    let cut = with_actor(actor, |m| m.defense.guard_impact_cut).unwrap_or(0);
    let value = if cut > 0 && power > 0 {
        power.saturating_sub(u32::from(cut)).max(1)
    } else {
        power
    };
    resume(0x2f4a64, value)
}

// 2A609C is the actual guard recoil debit. S0 holds the negative cost
// selected by GU. Tail-call its usual fixed stamina routine, including any
// other active stamina modifiers, before the gauge is clamped to zero.
#[unsafe(naked)]
unsafe extern "C" fn cost() {
    core::arch::naked_asm!(
        "vmov r1,s0",
        "bl {adjust}",
        "vmov s0,r0",
        "mov ip,r1",
        "mov r0,r4",
        "mov r1,#0",
        "pop {{r4,lr}}",
        "bx ip",
        adjust = sym guard_cost,
    );
}

extern "C" fn guard_cost(actor: u32, bits: u32) -> u64 {
    let cost = f32::from_bits(bits);
    let cut = with_actor(actor, |m| m.defense.guard_cost_cut).unwrap_or(0);
    let value = if cut != 0 && cost < 0. {
        (cost * remaining(cut)).to_bits()
    } else {
        bits
    };
    resume(0x2a5ebc, value)
}

// Only GU's successful equipment protection roll reaches 2F0FF4. Failed
// rolls, horns, meals and unmitigable damage take their own native branches.
#[unsafe(naked)]
unsafe extern "C" fn protect() {
    core::arch::naked_asm!(
        "mov r0,r9",
        "mov r1,r7",
        "bl {adjust}",
        "mov r7,r0",
        "mov ip,r1",
        "mov r0,r9",
        "mov r1,#208",
        "bx ip",
        adjust = sym protection,
    );
}

extern "C" fn protection(actor: u32, damage: u32) -> u64 {
    let Some(p) = params(actor) else {
        return resume(0x2f0ffc, damage);
    };
    let cut = p.protection_cut;
    if p.before_hit.is_some() && damage > 0 {
        if cut == 0 {
            // Run exactly 2F0FFC..2F1040's equipment checks. A later meal
            // or melody roll must not be mistaken for equipment protection.
            if [208, 268, 286, 307]
                .into_iter()
                .any(|skill| unsafe { gu!(0x2864c4, actor, skill) != 0 })
            {
                direct::protected(actor, damage, 30);
                return resume(0x2f1044, damage);
            }
            return resume(0x2f1418, damage);
        }
        direct::protected(actor, damage, cut);
    }
    if cut == 0 || damage == 0 {
        return resume(0x2f0ffc, damage);
    }
    // Match GU's effect (2F1044) and minimum damage. Continue before the
    // independent frenzy, damage reduction and survival checks.
    unsafe {
        let effect: unsafe extern "C" fn(u32, u32) =
            core::mem::transmute(read::<u32>(read(actor, 0), 2220));
        effect(actor, 6);
    }
    let scaled = u64::from(damage) * u64::from(100u8.saturating_sub(cut)) / 100;
    resume(0x2f1078, scaled.max(1) as u32)
}
