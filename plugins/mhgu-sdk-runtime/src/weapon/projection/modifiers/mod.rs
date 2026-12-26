//! Apply only the parameters belonging to the current private cEquip.
//! Never borrow a binding across GU calls or callbacks into another NRO.
use super::{in_battle, inventory, private_weapon};
use crate::gu::read;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use mhgu_sdk::equipment::modifiers::{Active, Modifiers, Support};

mod condition;
mod defense;
mod gauges;
pub(crate) use gauges::{health_bar, init_sharpness};
pub(crate) mod impact;
mod movement;
mod projectiles;
mod utility;
mod weapon;

// Replace two ARM words. Each bridge either reproduces those instructions
// or calls their target before returning to the continuation in GU.
fn inline(base: u32, offset: u32, detour: unsafe extern "C" fn()) {
    unsafe {
        forge::sys::hook::forge_hook_create(
            (base + offset) as _,
            detour as _,
            core::ptr::null_mut(),
        );
    }
}

// AAPCS returns the result in R0 and the continuation address in R1.
fn resume(offset: u32, value: u32) -> u64 {
    (u64::from(forge::mem::text_addr() + offset) << 32) | u64::from(value)
}

// Install a family once, only when an accepted loadout needs it. This also
// keeps the stock equipment screen and zero-effect outfits off the detours.
pub(super) fn enable(m: &Modifiers) {
    macro_rules! install {
        ($module:ident, $needed:expr) => {{
            static INSTALLED: AtomicBool = AtomicBool::new(false);
            if $needed && !INSTALLED.swap(true, Relaxed) {
                $module::install(forge::mem::text_addr());
            }
        }};
    }
    let shots = m.projectile != [Default::default(); 9]
        || m.condition.watch & mhgu_sdk::equipment::modifiers::condition::RECOVERED != 0;
    install!(condition, m.condition.watch != 0);
    install!(gauges, m.health != 0);
    install!(defense, m.defense != Default::default());
    install!(impact, shots || m.impact != Default::default());
    install!(projectiles, shots);
    install!(
        movement,
        m.movement != Default::default()
            || m.condition.watch & mhgu_sdk::equipment::modifiers::condition::COMBAT_BONUS != 0
    );
    install!(utility, m.utility != Default::default());
    install!(weapon, m.weapon != Default::default());
    if m.defense.healing_bonus != 0 {
        weapon::install_melody(forge::mem::text_addr());
    }
}

pub(in crate::weapon) fn enable_support(p: &Support) {
    let base = forge::mem::text_addr();
    if p.items.native_skill != 0 {
        utility::install_sharing(base);
    }
    if p.melody != Default::default() {
        weapon::install_melody(base);
    }
}

fn with_equipment<T>(equipment: u32, get: impl FnOnce(&Modifiers) -> T) -> Option<T> {
    private_weapon::get(equipment, |p| get(&p.modifiers))
}

fn binding(actor: u32) -> Option<u32> {
    if !in_battle(actor) {
        return None;
    }
    let eq = unsafe { inventory::actor_equipment(actor) };
    if eq == 0 || unsafe { read::<u32>(eq, 1292) } != actor {
        return None;
    }
    Some(eq)
}

fn with_actor<T>(actor: u32, get: impl FnOnce(&Modifiers) -> T) -> Option<T> {
    with_equipment(binding(actor)?, get)
}

// A hunter address can survive a mission change. Quest timers follow the
// current controller and private copy. Area changes only affect local contacts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Scope {
    actor: u32,
    slot: u8,
    equipment: u32,
    quest: u32,
    faints: u32,
}

impl Scope {
    fn current(actor: u32) -> Option<Self> {
        let equipment = binding(actor)?;
        let (slot, true) = super::local_scene()? else {
            return None;
        };
        let manager = super::global(0x188ad90);
        if manager == 0
            || unsafe { mhgu_sdk::hunter::local() } != Some(actor)
            || unsafe { read::<u8>(actor, 4177) } != slot
        {
            return None;
        }
        let quest = unsafe { read::<u32>(manager, 164) };
        (quest != 0).then(|| Self {
            actor,
            slot,
            equipment,
            quest,
            // GU 2C3220 increments this counter and 269394 reads it.
            faints: unsafe { read(actor, 10352) },
        })
    }
}

fn local<T>(get: impl FnOnce(&Modifiers) -> T) -> Option<T> {
    if !private_weapon::active() {
        return None;
    }
    with_actor(unsafe { crate::weapon::local_hunter() }, get)
}

// E23C8: union of the two masks in GU's ailment tables at 159FE48 / 159FEE0.
fn ailments(actor: u32) -> (u64, u32) {
    unsafe {
        (
            read::<u64>(actor, 10304) & 0x0000_0007_80fd_09cf,
            read::<u32>(actor, 10320) & 0xe781_efff,
        )
    }
}

fn has_ailment(actor: u32) -> bool {
    ailments(actor) != (0, 0)
}

fn stamina_reduction(actor: u32) -> u16 {
    condition::stamina_reduction(actor)
}

// Only the committed quest outfit runs timers. In particular, a passive
// outfit needs no private equipment lookup or timer lock per frame.
const CONDITIONS: u8 = 1;
const RECOVERY: u8 = 2;
const STAMINA: u8 = 4;
static TIMERS: AtomicU8 = AtomicU8::new(0);

pub(super) fn timers(m: &Modifiers) -> u8 {
    (u8::from(m.condition.watch != 0) * CONDITIONS)
        | (u8::from(m.defense.hits_per_heal != 0) * RECOVERY)
        | (u8::from(m.movement.low_health_frames != 0) * STAMINA)
}

pub(super) fn enter(actor: u32, timers: u8) {
    TIMERS.store(timers, Relaxed);
    condition::enter(actor);
    defense::enter(actor);
    movement::reset();
    weapon::enter(actor);
}

pub(super) fn leave(actor: u32) {
    TIMERS.store(0, Relaxed);
    condition::leave(actor);
    defense::leave(actor);
    movement::reset();
    weapon::leave(actor);
}

pub(super) fn tick(actor: u32) {
    let timers = TIMERS.load(Relaxed);
    if timers & CONDITIONS != 0 {
        condition::tick(actor);
    }
    if timers & RECOVERY != 0 {
        defense::tick(actor);
    }
    if timers & STAMINA != 0 {
        movement::tick(actor);
    }
}

pub(super) fn guarded(actor: u32) {
    if TIMERS.load(Relaxed) & CONDITIONS != 0 {
        condition::guarded(actor);
    }
}

pub(crate) fn sharpness_protected(actor: u32) -> bool {
    in_battle(actor) && weapon::active(actor)
}

pub(super) extern "C" fn active(actor: u32) -> Active {
    if !in_battle(actor) {
        return Active::default();
    }
    Active {
        conditions: condition::active(actor),
        sharpness_lock: weapon::active(actor),
        stamina_recovery: movement::active(actor),
        ailment_mitigation: with_actor(actor, |m| m.movement.ailment_cost_cut != 0)
            .unwrap_or(false)
            && has_ailment(actor),
    }
}

pub(super) extern "C" fn weapon_modifiers(
    actor: u32,
) -> mhgu_sdk::equipment::modifiers::weapon::Params {
    with_actor(actor, |m| m.weapon).unwrap_or_default()
}
