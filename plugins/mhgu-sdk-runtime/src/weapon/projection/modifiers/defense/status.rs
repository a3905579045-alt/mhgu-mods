//! GU 1.4 incoming ailments. Never alter attack damage or monster buildup.
use super::*;

const BLIGHTS: [u32; 5] = [10476, 10484, 10488, 10492, 10496];
const DEFENSE_DOWN: [u32; 2] = [10440, 10444];
const POISON: u32 = 0x2a4b20;
const BLEED: u32 = 0x2a4ee4;
const FUSE: u32 = 0x2a5248;
const IMPACT: u32 = 0x2ef6d0;
const MUD_CHECK: u32 = 0x2eedcc;
const BLAST_CHECK: u32 = 0x2f3a60;

pub(super) fn install(base: u32) {
    forge::install_hook!(base, blights);
    forge::install_hook!(base, defense_down);
    inline(base, MUD_CHECK, check::<MUD_CHECK>);
    inline(base, BLAST_CHECK, check::<BLAST_CHECK>);
    inline(base, 0x2a5170, advance_fuse);
    inline(base, POISON, damage::<POISON>);
    inline(base, BLEED, damage::<BLEED>);
    inline(base, FUSE, damage::<FUSE>);
    inline(base, IMPACT, damage::<IMPACT>);
}

// Check for a newly applied or refreshed duration. An unrelated hit must not
// compound the reduction on an active timer. Fire's damage clock at +10480
// is independent of its expiry time.
unsafe fn shorten<const N: usize>(
    actor: u32,
    fields: [u32; N],
    cut: u8,
    apply: impl FnOnce() -> u32,
) -> u32 {
    if cut == 0 {
        return apply();
    }
    let before = fields.map(|f| unsafe { read::<f32>(actor, f) });
    let result = apply();
    for (f, old) in fields.into_iter().zip(before) {
        let new = unsafe { read::<f32>(actor, f) };
        if new > old && new > 0. {
            unsafe { set(actor, f, new * remaining(cut)) };
        }
    }
    result
}

#[forge::hook(offset = 0x2f331c)]
unsafe fn blights(actor: u32) -> u32 {
    let cut = with_actor(actor, |m| m.defense.blight_time_cut).unwrap_or(0);
    unsafe { shorten(actor, BLIGHTS, cut, || original!(actor)) }
}

#[forge::hook(offset = 0x2f2fa0)]
unsafe fn defense_down(actor: u32) -> u32 {
    let cut = with_actor(actor, |m| m.defense.defense_down_time_cut).unwrap_or(0);
    unsafe { shorten(actor, DEFENSE_DOWN, cut, || original!(actor)) }
}

// 2EE508 case 22 sets the mud latch (+10540). 2F38F8 consumes blast
// buildup (+12850) and writes +10464. Override just these two checks, not
// the other uses of 15 (snow/bubbles) or 26 (stench and dung bombs).
#[unsafe(naked)]
unsafe extern "C" fn check<const SITE: u32>() {
    core::arch::naked_asm!(
        "bl {query}",
        "cmp r0,#0",
        "bx r1",
        query = sym immunity::<SITE>,
    );
}

extern "C" fn immunity<const SITE: u32>(actor: u32, skill: u32) -> u64 {
    let prevent = params(actor).is_some_and(|p| match SITE {
        MUD_CHECK => p.prevent_mud != 0,
        BLAST_CHECK => p.prevent_blast != 0,
        _ => false,
    });
    let result = if prevent {
        1
    } else {
        unsafe { gu!(0x2864c4, actor, skill) }
    };
    resume(SITE + 8, result)
}

// Only adjust the increment passed to GU 53AA70 for the active fuse at
// +10468. Keep GU's stage thresholds, rolls to cleanse and explosion rules.
#[unsafe(naked)]
unsafe extern "C" fn advance_fuse() {
    core::arch::naked_asm!(
        "mov r0,r4",
        "bl {rate}",
        "vmov s0,r0",
        "mov ip,r1",
        "mov r0,r4",
        "bx ip",
        rate = sym fuse_rate,
    );
}

extern "C" fn fuse_rate(actor: u32) -> u64 {
    let delay = with_actor(actor, |m| m.defense.blast_delay).unwrap_or(0);
    resume(0x2a5178, (100. / (100. + f32::from(delay))).to_bits())
}

// Preserve fractional amounts across small integer pulses. In particular a
// 2 HP bleed must not round both a quarter and a half reduction to 1 HP.
#[derive(Default)]
struct Fractions {
    poison: u16,
    bleed: u16,
}

static FRACTIONS: Shared<Fractions> = Shared::new(Fractions {
    poison: 0,
    bleed: 0,
});

pub(super) fn reset() {
    FRACTIONS.with(|v| *v = Fractions::default());
}

fn adjusted(site: u32, delta: i32, p: Params) -> i32 {
    if delta >= 0 {
        return delta;
    }
    match site {
        POISON if p.poison_period != 0 && p.poison_skip != 0 => FRACTIONS.with(|v| {
            let period = u16::from(p.poison_period);
            v.poison += u16::from(p.poison_skip.min(p.poison_period));
            if v.poison >= period {
                v.poison -= period;
                0
            } else {
                delta
            }
        }),
        BLEED if p.bleed_damage_cut != 0 => FRACTIONS.with(|v| {
            let amount = -i64::from(delta) * i64::from(100u8.saturating_sub(p.bleed_damage_cut))
                + i64::from(v.bleed);
            v.bleed = (amount % 100) as u16;
            (-(amount / 100)) as i32
        }),
        FUSE | IMPACT if p.blast_damage_cut != 0 => {
            (i64::from(delta) * i64::from(100u8.saturating_sub(p.blast_damage_cut)) / 100) as i32
        }
        _ => delta,
    }
}

// Each site is BL <damage>; CMP R0,#0. GU has already chosen the tick
// source, so e.g. fire damage and ordinary monster attacks cannot be scaled.
#[unsafe(naked)]
unsafe extern "C" fn damage<const SITE: u32>() {
    core::arch::naked_asm!(
        "bl {apply}",
        "cmp r0,#0",
        "bx r1",
        apply = sym apply_damage::<SITE>,
    );
}

extern "C" fn apply_damage<const SITE: u32>(actor: u32, delta: i32, saved: u32, mode: u32) -> u64 {
    if SITE == IMPACT {
        direct::finish_damage(actor);
    }
    let amount = params(actor).map_or(delta, |p| adjusted(SITE, delta, p));
    let result = if amount == 0 && delta < 0 {
        0
    } else if matches!(SITE, POISON | BLEED) {
        unsafe { gu!(0x2f4930, actor, amount as u32) }
    } else {
        unsafe { gu!(0x2f0c9c, actor, amount as u32, saved, mode) }
    };
    resume(SITE + 8, result)
}
