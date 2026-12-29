//! Keep red HP recovery separate from effects affected by GU's healing skill.
use super::{super::Scope, *};
use mhgu_sdk::combat::damage::{HunterDamage, observe_hunter_damage};

pub(super) fn install(base: u32) {
    forge::install_hook!(base, red_health);
    forge::install_hook!(base, gradual_heal);
    inline(base, 0x2a4850, direct);
    inline(base, 0x29d018, delayed);
    inline(base, 0x2e5680, support);
    inline(base, 0x11de200, phial);
    inline(base, 0x17934c, projectile);
}

// 2A3768 and 2A3BEC decrement their timers and reload them on a pulse.
// Only adjust that fresh interval. GU retains poison/fire suppression, caps
// and all other natural recovery conditions, even at full red health.
unsafe fn adjust_interval(actor: u32, offset: u32, old: f32, speed: u16) {
    unsafe {
        let new = read::<f32>(actor, offset);
        if new > 0. && (new > old || (new == old && old <= read::<f32>(actor, 28))) {
            set(actor, offset, new * 100. / (100. + f32::from(speed)));
        }
    }
}

#[forge::hook(offset = 0x2a3768)]
unsafe fn red_health(actor: u32) -> u32 {
    let speed = with_actor(actor, |m| m.defense.red_recovery_speed).unwrap_or(0);
    if speed == 0 {
        return original!(actor);
    }
    let old = unsafe { read(actor, 10140) };
    let result = original!(actor);
    unsafe { adjust_interval(actor, 10140, old, speed) };
    result
}

#[forge::hook(offset = 0x2a3bec)]
unsafe fn gradual_heal(actor: u32) -> u32 {
    let bonus = healing(actor);
    if bonus == 0 {
        return original!(actor);
    }
    let old = unsafe { read(actor, 10232) };
    let result = original!(actor);
    unsafe { adjust_interval(actor, 10232, old, u16::from(bonus)) };
    result
}

fn healing(actor: u32) -> u8 {
    with_actor(actor, |m| m.defense.healing_bonus).unwrap_or(0)
}

// GU 2A4804 takes all positive item / powder heals through the equipment
// check after the meal and before the independent song effect. Negative
// changes and direct HP assignments never reach this branch.
#[unsafe(naked)]
unsafe extern "C" fn direct() {
    core::arch::naked_asm!(
        "mov r0,r4",
        "mov r1,r5",
        "bl {apply}",
        "mov r5,r0",
        "mov ip,r1",
        "mov r0,r4",
        "mov r1,#211",
        "bx ip",
        apply = sym direct_amount,
    );
}

extern "C" fn direct_amount(actor: u32, amount: u32) -> u64 {
    let bonus = u32::from(healing(actor));
    let adjusted = if bonus != 0 && (1..=i16::MAX as u32).contains(&amount) {
        (amount * (100 + bonus) / 100).min(i16::MAX as u32)
    } else {
        amount
    };
    resume(0x2a4858, adjusted)
}

// Other healing handlers compute a float in S16 and inline GU's skill 211
// check. Scale that value before GU rounds it, once for the recipient.
macro_rules! healing_site {
    ($name:ident, $owner:literal, $next:literal) => {
        #[unsafe(naked)]
        unsafe extern "C" fn $name() {
            core::arch::naked_asm!(
                concat!("mov r0,", $owner),
                "vmov r1,s16",
                "bl {apply}",
                "vmov s16,r0",
                "mov ip,r1",
                concat!("mov r0,", $owner),
                "mov r1,#211",
                "bx ip",
                apply = sym float_amount::<$next>,
            );
        }
    };
}
healing_site!(delayed, "r4", 0x29d020);
healing_site!(support, "r4", 0x2e5688);
healing_site!(phial, "r4", 0x11de208);
healing_site!(projectile, "r9", 0x179354);

extern "C" fn float_amount<const NEXT: u32>(actor: u32, bits: u32) -> u64 {
    let amount = f32::from_bits(bits);
    let bonus = healing(actor);
    let adjusted = if bonus != 0 && amount > 0. {
        (amount * (100. + f32::from(bonus)) / 100.).to_bits()
    } else {
        bits
    };
    resume(NEXT, adjusted)
}

// Unlike quest-wide effects, a sequence of contacts is local to one area.
fn current(actor: u32) -> Option<(Scope, u8, Params)> {
    let scope = Scope::current(actor)?;
    if unsafe { read::<i16>(actor, 5078) } <= 0 {
        return None;
    }
    Some((
        scope,
        unsafe { mhgu_sdk::hunter::area(actor) },
        chain_params(actor)?,
    ))
}

fn chain_params(actor: u32) -> Option<Params> {
    params(actor).filter(|p| p.hits_per_heal != 0 && p.hit_heal != 0 && p.hit_window != 0)
}

#[derive(Default)]
struct Chain {
    owner: u32,
    scope: Option<(Scope, u8)>,
    hits: u8,
    elapsed: f32,
}

impl Chain {
    fn sync(&mut self, scope: Option<(Scope, u8)>) {
        if self.scope != scope {
            self.scope = scope;
            self.hits = 0;
            self.elapsed = f32::INFINITY;
        }
    }
}

static CHAIN: Shared<Chain> = Shared::new(Chain {
    owner: 0,
    scope: None,
    hits: 0,
    elapsed: 0.,
});

pub(super) fn enter(actor: u32) {
    let enabled = chain_params(actor).is_some();
    CHAIN.with(|c| {
        *c = Chain {
            owner: if enabled { actor } else { 0 },
            ..Chain::default()
        }
    });
    if enabled {
        // The existing service deduplicates by function address. It emits
        // accepted ranged and melee contacts after the damage queue commits.
        observe_hunter_damage(contact);
    }
}

pub(super) fn leave(actor: u32) {
    CHAIN.with(|c| {
        if c.owner == actor {
            *c = Chain::default();
        }
    });
}

pub(super) fn tick(actor: u32) {
    if !CHAIN.with(|c| c.owner == actor && c.scope.is_some()) {
        return;
    }
    // Observe gaps even when no hit arrives while the binding is missing.
    let state = current(actor);
    CHAIN.with(|c| {
        if let Some((scope, area, p)) = state
            && c.scope == Some((scope, area))
        {
            let dt = unsafe { read::<f32>(actor, 28) };
            if dt.is_finite() && dt > 0. {
                c.elapsed += dt;
            }
            if c.elapsed <= f32::from(p.hit_window) {
                return;
            }
        }
        c.sync(None);
    });
}

extern "C" fn contact(event: &HunterDamage) {
    if !event.local || event.amount == 0 || !event.kind.is_valid_large() {
        return;
    }
    let actor = CHAIN.with(|c| c.owner);
    if actor == 0 {
        return;
    }
    // Damage can commit before the next hunter update.
    let Some((scope, area, p)) = current(actor) else {
        CHAIN.with(|c| c.sync(None));
        return;
    };
    let heal = CHAIN.with(|c| {
        c.sync(Some((scope, area)));
        if scope.slot != event.hunter_slot || c.elapsed < f32::from(p.hit_interval) {
            return false;
        }
        c.elapsed = 0.;
        c.hits = c.hits.saturating_add(1);
        if c.hits < p.hits_per_heal {
            return false;
        }
        c.hits = 0;
        true
    });
    if heal {
        // Use the same healing path as a potion, including its cap and bonus.
        unsafe { gu!(0x2a4804, actor, u32::from(p.hit_heal)) };
    }
}
