//! Apply only the parameters belonging to the current private cEquip.
//! Never borrow a binding across GU calls or callbacks into another NRO.
use super::{in_battle, inventory, private_weapon, public};
use crate::gu::{inline, read, resume};
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use mhgu_sdk::equipment::modifiers::{
    Active, Modifiers, Support,
    condition::{ENRAGED, REACTIONS},
    defense::Reactions,
    impact::Ordnance,
    weapon::Params,
};
use mhgu_sdk::equipment_session::BattleSupport;

mod condition;
pub(super) use condition::{stance_changed, temporary_skills};
mod defense;
use defense::reactions;
mod gauges;
pub(crate) use gauges::{health_bar, init_weapon};
pub(crate) mod impact;
mod movement;
pub(crate) use movement::style_modifiers;
mod projectiles;
mod utility;
mod weapon;
pub(in crate::weapon) use weapon::peer_action;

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
    if m.condition.frenzy_growth_cut != 0 {
        static FRENZY: AtomicBool = AtomicBool::new(false);
        if !FRENZY.swap(true, Relaxed) {
            condition::install_frenzy(forge::mem::text_addr());
        }
    }
    install!(gauges, m.health != 0);
    let has_defense = m.defense != Default::default();
    let live = m.condition.watch & REACTIONS != 0 && super::extension::reactions().is_some();
    install!(reactions, has_defense || live);
    install!(defense, has_defense);
    if shots || m.impact != Default::default() {
        impact::install(forge::mem::text_addr());
    }
    if m.impact.part_break != 0 {
        impact::enable_break(forge::mem::text_addr());
    }
    if m.impact.on_hit.is_some() {
        impact::enable_hits(forge::mem::text_addr());
    }
    if m.target_weight_cut.is_some() {
        impact::enable_targeting(forge::mem::text_addr());
    }
    install!(projectiles, shots);
    install!(
        movement,
        m.movement != Default::default()
            || m.defense.on_evade.is_some()
            || m.condition.watch & mhgu_sdk::equipment::modifiers::condition::COMBAT_BONUS != 0
    );
    install!(utility, m.utility != Default::default());
    install!(weapon, m.weapon != Default::default());
    if m.resource != Default::default() {
        weapon::enable_resource(m.resource);
    }
    if m.defense.healing_bonus != 0 {
        weapon::install_melody(forge::mem::text_addr());
    }
}

static PEER_COMBAT: AtomicBool = AtomicBool::new(false);

pub(in crate::weapon) fn enable_support(slot: usize, effects: &BattleSupport) {
    let base = forge::mem::text_addr();
    let p = &effects.base;
    let strikes = effects.jumping != 0 || effects.stun != 0;
    if effects.part_break != 0 {
        impact::enable_break(base);
    }
    if p.items.native_skill != 0 {
        utility::install_sharing(base);
    }
    if p.weapon.melody != Default::default() {
        weapon::install_melody(base);
    }
    if p.preparation {
        weapon::install_sharpened(base);
    }
    if strikes || p.on_hit.is_some() {
        impact::install(base);
    }
    if p.on_hit.is_some() {
        impact::enable_hits(base);
    }
    if p.target_weight_cut.is_some() {
        impact::enable_targeting(base);
    }
    if p.movement.is_some() || p.on_evade.is_some() {
        movement::enable_peer(base, slot, p.movement.is_some());
        if p.on_evade.is_some() {
            defense::install_contacts(base);
        }
    }
    if strikes
        || effects.part_break != 0
        || p.observe.is_some()
        || p.on_hit.is_some()
        || p.movement.is_some()
        || p.on_evade.is_some()
    {
        PEER_COMBAT.store(true, Relaxed);
    }
}

pub(in crate::weapon) fn stop_support(slot: usize, last: bool) {
    if last {
        PEER_COMBAT.store(false, Relaxed);
    }
    movement::stop_peer(slot);
}

pub(in crate::weapon) fn unbind_peer(equipment: u32, next: u32) -> Option<usize> {
    movement::unbind_peer(equipment, next)
}

pub(crate) fn peer_hit(actor: u32) -> Option<mhgu_sdk::equipment::modifiers::impact::HitFn> {
    if !PEER_COMBAT.load(Relaxed) {
        return None;
    }
    public::support(actor)?.on_hit
}

pub(super) fn peer_clock(actor: u32, leaving: bool) {
    if actor == 0 || !PEER_COMBAT.load(Relaxed) {
        return;
    }
    let Some((scope, p)) = peer_support(actor) else {
        return;
    };
    if p.movement.is_some() || p.on_evade.is_some() {
        movement::peer_tick(scope, p, leaving);
    }
    if let Some(observe) = p.observe {
        condition::peer(actor, leaving, 0, observe);
    }
}

fn peer_support(actor: u32) -> Option<(Scope, Support)> {
    let (member, p, peer_style) = public::supported_member(actor)?;
    if unsafe { read::<u8>(actor, 4177) } != member.slot {
        return None;
    }
    let manager = super::global(0x188ad90);
    let scope = Scope {
        actor,
        slot: member.slot,
        generation: member.generation,
        peer_style,
        equipment: unsafe { inventory::actor_equipment(actor) },
        quest: if manager != 0 {
            unsafe { read(manager, 164) }
        } else {
            0
        },
        faints: unsafe { read(actor, 10352) },
    };
    Some((scope, p.base))
}

fn peer_effects(actor: u32) -> Option<BattleSupport> {
    if !PEER_COMBAT.load(Relaxed) {
        return None;
    }
    let (member, effects, _) = public::supported_member(actor)?;
    (unsafe { read::<u8>(actor, 4177) } == member.slot).then_some(effects)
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

// No clock, HP or stat updates while GU selects a reaction. Release the
// equipment and session locks before consulting GU or the provider.
fn live_reactions(actor: u32) -> Reactions {
    let Some(params) = with_actor(actor, |m| m.condition).filter(|p| p.watch & REACTIONS != 0)
    else {
        return Reactions::default();
    };
    let Some(query) = super::extension::reactions() else {
        return Reactions::default();
    };
    if Scope::current(actor).is_none() || unsafe { read::<i16>(actor, 5078) <= 0 } {
        return Reactions::default();
    }
    query(
        actor,
        &params,
        params.watch & ENRAGED != 0 && condition::enraged(actor),
    )
}

// A hunter address can survive a mission change. Quest timers follow the
// current controller and private copy. Area changes only affect local contacts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Scope {
    actor: u32,
    slot: u8,
    generation: u32,
    peer_style: u16,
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
            generation: 0,
            peer_style: 0,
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
const STANCE: u8 = 8;
static TIMERS: AtomicU8 = AtomicU8::new(0);

pub(super) fn timers(m: &Modifiers) -> u8 {
    (u8::from(m.condition.watch != 0) * CONDITIONS)
        | (u8::from(
            m.condition.watch & mhgu_sdk::equipment::modifiers::condition::STANCE_CHANGE != 0,
        ) * STANCE)
        | (u8::from(m.defense.hits_per_heal != 0) * RECOVERY)
        | (u8::from(m.movement.low_health_frames != 0 || m.movement.update.is_some()) * STAMINA)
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
    // Sample movement before publishing this frame's conditions. A provider
    // can then use the same observed stance in combat and in the HUD.
    if timers & STAMINA != 0 {
        movement::tick(actor);
    }
    if timers & CONDITIONS != 0 {
        condition::tick(actor);
    }
    if timers & RECOVERY != 0 {
        defense::tick(actor);
    }
}

pub(super) fn guarded(actor: u32) {
    if TIMERS.load(Relaxed) & CONDITIONS != 0 {
        condition::guarded(actor);
    }
}

pub(super) fn watches_stance() -> bool {
    TIMERS.load(Relaxed) & STANCE != 0
}

pub(crate) fn skip_sharpness(actor: u32, amount: i32, fixed: u32) -> bool {
    in_battle(actor) && (weapon::active(actor) || weapon::defer_sharpness(actor, amount, fixed))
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

pub(super) extern "C" fn weapon_modifiers(actor: u32) -> Params {
    with_actor(actor, |m| m.weapon)
        .or_else(|| public::support(actor).map(|p| p.weapon))
        .unwrap_or_default()
}

pub(super) extern "C" fn ordnance_modifiers(actor: u32) -> Ordnance {
    with_actor(actor, |m| m.impact.ordnance)
        .or_else(|| public::support(actor).map(|p| p.ordnance))
        .unwrap_or_default()
}
