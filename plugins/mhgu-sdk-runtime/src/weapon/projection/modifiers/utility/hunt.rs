//! Projectile effects and per-hunter monster perception.
use super::*;
use mhgu_sdk::monster::context::MonsterContext;

pub(super) fn install(base: u32) {
    inline(base, 0x47d730, flash);
    inline(base, 0x171918, paint::<0x171920>);
    inline(base, 0x172fcc, paint::<0x172fd4>);
    inline(base, 0x177400, paint::<0x177408>);
    inline(base, 0x764b4, death_selection);
    forge::install_hook!(base, recognition);
    forge::install_hook!(base, sight);
}

// 2D36CC builds a category-20 shell. Types 1 and 2 are paint and flash
// respectively. Do not consult the owner's current item after the throw.
unsafe fn thrower(shell: u32, kind: u32) -> Option<Params> {
    if shell == 0 {
        return None;
    }
    unsafe {
        let source = read::<u32>(shell, 4972);
        if source == 0 || read::<u32>(source, 4) != 20 || read::<u32>(source, 8) != kind {
            return None;
        }
        params(gu!(0x4a1b6c, shell))
    }
}

// GU 47D434 loads S0 (radius) separately from R3 (lifetime). 5BB88
// publishes the event to the native queue consumed by C3144.
#[unsafe(naked)]
unsafe extern "C" fn flash() {
    core::arch::naked_asm!(
        "push {{r0,r1}}", "mov r0,r9", "bl {radius}",
        "vmov s0,r0", "mov ip,r1", "pop {{r0,r1}}",
        "mov r3,#54", "bx ip", radius = sym radius,
    );
}

unsafe extern "C" fn radius(shell: u32) -> u64 {
    let native = unsafe { read::<f32>(forge::mem::text_addr(), 0x47db24) };
    let extra = unsafe { thrower(shell, 2) }.map_or(0, |p| p.flash_radius);
    resume(0x47d738, (native * factor(extra)).to_bits())
}

// These are the accepted-hit calls to the monster's vtable[240]. R6 is
// the contact in all three paths. Leave map queries and network replay alone.
#[unsafe(naked)]
unsafe extern "C" fn paint<const NEXT: u32>() {
    core::arch::naked_asm!(
        ".if {next} == 0x177408",
        "mov r0,r9",
        ".else",
        "mov r0,r4",
        ".endif",
        "mov r2,r6", "bl {apply}", "bx r1",
        next = const NEXT,
        apply = sym apply_paint::<NEXT>,
    );
}

unsafe extern "C" fn apply_paint<const NEXT: u32>(
    monster: u32,
    callback: unsafe extern "C" fn(u32) -> u32,
    hit: u32,
) -> u64 {
    let extra = if unsafe { read::<u8>(hit, 16) } == 2 {
        unsafe { thrower(read(hit, 12), 1) }.map_or(0, |p| p.paint_duration)
    } else {
        0
    };
    let result = unsafe { callback(monster) };
    unsafe {
        if extra != 0 && read::<u8>(monster, 5609) & 4 == 0 && read::<u8>(monster, 29737) & 1 != 0 {
            let status = read::<u32>(monster, 5160);
            if status != 0 {
                let time = read::<f32>(status, 452);
                set(status, 452, time * factor(extra));
            }
        }
    }
    resume(NEXT, result)
}

// C3144 walks the four manager slots. Only modify the row for a bound hunter
// and only on the machine that owns this monster's AI.
fn observer(monster: u32, candidates: u8) -> Option<(u32, Params)> {
    if candidates & 15 == 0 || unsafe { read::<u8>(monster, 29728) } == 0 {
        return None;
    }
    let manager = unsafe { read::<u32>(forge::mem::text_addr(), 0x1885b58) };
    if manager == 0 {
        return None;
    }
    (0..4).filter(|i| candidates & (1 << i) != 0).find_map(|i| {
        let actor = unsafe { read::<u32>(manager, 28 + 4 * i) };
        params(actor).map(|p| (i, p))
    })
}

// Accelerate just the unseen slot's retention timer. GU still expires the
// timer, clears recognition bits, changes phases and finishes attacks.
#[forge::hook(offset = 0xc9604)]
unsafe fn recognition(monster: u32) -> u32 {
    unsafe {
        let status = read::<u32>(monster, 5160);
        let unseen = read::<u8>(status, 589) & !read::<u8>(status, 588);
        if let Some((slot, p)) = observer(monster, unseen)
            && p.recognition_time_cut != 0
            && MonsterContext::from_raw(monster).is_some_and(|ctx| ctx.kind().is_valid_large())
        {
            let timer = 712 + slot * 4;
            let remaining = read::<f32>(status, timer);
            let dt = read::<f32>(monster, 28);
            if dt.is_finite() && dt > 0. && remaining > 0. {
                let cut = f32::from(p.recognition_time_cut.min(99));
                set(status, timer, (remaining - dt * cut / (100. - cut)).max(0.));
            }
        }
    }
    original!(monster)
}

#[forge::hook(offset = 0xc3144)]
unsafe fn sight(monster: u32) -> u32 {
    let status = unsafe { read::<u32>(monster, 5160) };
    let before = unsafe { read::<u8>(status, 589) };
    let result = original!(monster);
    unsafe {
        let seen = read::<u8>(status, 588);
        if let Some((slot,p)) = observer(monster, seen & !before)
            && p.small_aggro_cut != 0
            && read::<i32>(status, 880) == read::<i32>(status, 884)
            && read::<u8>(status, 704) == 0
            && MonsterContext::from_raw(monster).is_some_and(|ctx| ctx.kind().is_small())
            // One decision for the action, not a fresh roll on every frame.
            && read::<u16>(monster, 29672) % 100 < u16::from(p.small_aggro_cut)
        {
            let bit = 1u8 << slot;
            set(status, 588, seen & !bit);
            set(status, 589, read::<u8>(status, 589) & !bit);
            set(status, 712 + slot * 4, 0f32);
        }
    }
    result
}

// 76154 repeats the species action selector (vtable +508) until its output
// is stable. Always run the original first. Only ordinary insect deaths
// that GU would shatter are eligible for an intact death animation.
#[unsafe(naked)]
unsafe extern "C" fn death_selection() {
    core::arch::naked_asm!(
        "mov r0,r9", "bl {select}", "bx r1",
        select = sym select_death,
    );
}

unsafe extern "C" fn select_death(
    monster: u32,
    group: u32,
    slot: u32,
    select: unsafe extern "C" fn(u32, u32, u32),
) -> u64 {
    unsafe {
        select(monster, group, slot);
        if read::<u8>(group, 0) == 11 {
            preserve_insect(monster, slot);
        }
    }
    resume(0x764bc, 0)
}

unsafe fn preserve_insect(monster: u32, slot: u32) {
    unsafe {
        let action = read::<u8>(slot, 0);
        // 10D4B10 uses seed % 20, 10D6844 / 10F4D88 use seed % 8.
        // Altaroth's 10FD0A0 has no intact counterpart for slot 1.
        let interval = match read::<u16>(monster, 46576) {
            0x1005 if action <= 1 => 20,
            0x1006 | 0x101a if action <= 1 => 8,
            0x101b if action == 0 => 0,
            _ => return,
        };
        let status = read::<u32>(monster, 5160);
        if status == 0 {
            return;
        }
        // 176AD0 writes the hunter slot of the accepted hit, or 0xff for
        // other sources. Never grant one hunter's skill to another's hit.
        let source = read::<u8>(status, 1252);
        if source >= 4 {
            return;
        }
        let Some((_, p)) = observer(monster, 1 << source) else {
            return;
        };
        if p.intact_denominator == 0 || p.intact_numerator == 0 {
            return;
        }
        // Rank the remaining seeds after reserving every native success.
        let seed = u32::from(read::<u16>(monster, 29672));
        let rank = if interval != 0 {
            65536u32.div_ceil(interval) + seed - seed.div_ceil(interval)
        } else {
            seed
        };
        if rank * u32::from(p.intact_denominator) < 65536 * u32::from(p.intact_numerator) {
            set(slot, 0, action + 19);
        }
    }
}
