//! Match GU's shot classifications at creation, before integer conversion.
use super::super::projectiles;
use super::{inline, params, resume, scale};
use crate::gu::{gu, read, set};

pub(super) fn install(base: u32) {
    forge::install_hook!(base, capture_ammo);
    forge::install_hook!(base, bullet);
    inline(base, 0x11b8638, arrow);
}

// GU 118772C / 1193FFC check flag 16 via E19B8 and E10BC. The selected
// index belongs to the hunter at launch. Child shots inherit +5544 from
// their parent, bypassing 46FCDC, so switching rounds cannot restack it.
#[forge::hook(offset = 0x46fcdc)]
unsafe fn capture_ammo(projectile: u32, actor: u32) -> u32 {
    let result = original!(projectile, actor);
    if let Some(p) = params(actor)
        && p.internal_ammo != 0
    {
        unsafe {
            let index = read::<u32>(actor, 11128);
            let rows = read::<u32>(read(actor, 5060), 1060);
            // E1964 allocates 75 twelve-byte rows, including the empty row.
            if index < 75 && rows != 0 && read::<u8>(rows, 12 * index + 4) & 16 != 0 {
                let value = read::<f32>(projectile, 5544);
                set(projectile, 5544, scale(value, p.internal_ammo));
            }
        }
    }
    result
}

// 470E70 groups the three regular levels with the corresponding derived
// shots. Do not affect heavy rounds, crag explosions or the element field.
#[forge::hook(offset = 0x470e70)]
unsafe fn bullet(projectile: u32) -> u32 {
    unsafe {
        let actor = gu!(0x4a1b6c, projectile);
        let bound = params(actor);
        let attack = bound.and_then(|p| {
            let bonus = match gu!(0x4a1b50, projectile) {
                0..=2 | 84..=86 => p.normal,
                3..=5 => p.pierce,
                6..=8 | 80 => p.spread,
                _ => 0,
            };
            (bonus != 0).then(|| {
                let attack = read::<f32>(projectile, 5540);
                set(projectile, 5540, scale(attack, bonus));
                attack
            })
        });
        let result = original!(projectile);
        if let Some(attack) = attack {
            set(projectile, 5540, attack);
        }
        if bound.is_some() {
            projectiles::round(actor, projectile);
        }
        result
    }
}

// Only the projectile arm of 11B7AF4 reaches the skill 138 check. The
// later hit+56 write is shared with bow melee, where R6 isn't an arrow.
// Preserve GU's selection of S22 and the separate S18/S20 coating path.
#[unsafe(naked)]
unsafe extern "C" fn arrow() {
    core::arch::naked_asm!(
        "cmp r1,#5",
        "vmovlo.f32 s22,s16",
        "mov r0,r5",
        "mov r1,r6",
        "mov r2,r9",
        "vmov r3,s22",
        "bl {adjust}",
        "vmov s22,r0",
        "mov ip,r1",
        "mov r0,r5",
        "mov r1,#138",
        "bx ip",
        adjust = sym arrow_rate,
    );
}

extern "C" fn arrow_rate(actor: u32, kind: u32, mode: u32, bits: u32) -> u64 {
    let mut value = f32::from_bits(bits);
    if let Some(p) = params(actor) {
        let power = if matches!(mode, 2 | 5) {
            p.power_shot
        } else {
            0
        };
        let series = match kind {
            1..=5 => p.normal,
            11..=15 => p.pierce,
            _ => 0,
        };
        let spread = if (6..=10).contains(&kind) {
            p.spread
        } else {
            0
        };
        value = scale(scale(value, series), spread.max(power));
        if mode == 1 {
            value = scale(value, p.arc_shot);
        }
    }
    resume(0x11b8644, value.to_bits())
}
