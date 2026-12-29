//! GU action edges. A remote replay can notify its provider, never adjust GU.
use super::{
    Adjustment, Art, Evade, Sample, Scope, Shared, Support, action, gu, locomotion, params,
    peer_support, read, with_actor,
};
use core::sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed};
use mhgu_sdk::hunter::party::PLAYER_COUNT;

pub(super) fn install(base: u32) {
    forge::install_hook!(base, change);
}

pub(super) fn install_style(base: u32) {
    forge::install_hook!(base, style_evade);
}

#[derive(Clone, Copy)]
struct Attempt {
    action: (u16, u16),
    serial: u32,
    kind: Evade,
    drawn: bool,
}

struct State {
    scope: Scope,
    evade: Option<Attempt>,
    auto_sheathe: bool,
    moved: bool,
    was_moving: bool,
    adjustment: Adjustment,
}

static LIVE: Shared<Option<State>> = Shared::new(None);
static PEERS: Shared<[Option<State>; PLAYER_COUNT]> = Shared::new([const { None }; PLAYER_COUNT]);
static ENABLED: AtomicU8 = AtomicU8::new(0);
static SERIAL: AtomicU32 = AtomicU32::new(1);

pub(super) fn reset() {
    LIVE.with(|slot| *slot = None);
}

pub(super) fn enable_peer(slot: usize) {
    PEERS.with(|peers| peers[slot] = None);
    ENABLED.fetch_or(1 << slot, Relaxed);
}

pub(super) fn stop_peer(slot: usize) {
    ENABLED.fetch_and(!(1 << slot), Relaxed);
    PEERS.with(|peers| peers[slot] = None);
}

// GU can clear cEquip+1292 and bind the same address again without
// destroying its hunter. The departure remains valid, the old attempt does not.
pub(super) fn unbind_peer(equipment: u32, next: u32) -> Option<usize> {
    if ENABLED.load(Relaxed) == 0 {
        return None;
    }
    PEERS.with(|peers| {
        let slot = peers.iter_mut().find(|slot| {
            slot.as_ref()
                .is_some_and(|s| s.scope.equipment == equipment && s.scope.actor != next)
        })?;
        Some(usize::from(slot.take()?.scope.slot))
    })
}

// The slot mask is a fast rejection only. Always verify the live roster,
// controller generation and frozen cEquip before using a peer's state.
pub(super) fn enabled_peer(actor: u32) -> bool {
    let mask = ENABLED.load(Relaxed);
    if mask == 0 || actor == 0 {
        return false;
    }
    let slot = usize::from(unsafe { read::<u8>(actor, 4177) });
    slot < PLAYER_COUNT && mask & (1 << slot) != 0
}

struct Observer {
    scope: Scope,
    peer: Option<Support>,
}

impl Observer {
    fn local(actor: u32) -> Option<Self> {
        with_actor(actor, |m| {
            m.movement.update.is_some() || m.defense.on_evade.is_some()
        })
        .filter(|watch| *watch)?;
        Some(Self {
            scope: Scope::current(actor)?,
            peer: None,
        })
    }

    fn current(actor: u32) -> Option<Self> {
        if let Some(local) = Self::local(actor) {
            return Some(local);
        }
        if !enabled_peer(actor) {
            return None;
        }
        let (scope, p) = peer_support(actor)?;
        (p.movement.is_some() || p.on_evade.is_some()).then_some(Self {
            scope,
            peer: Some(p),
        })
    }

    fn state<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        let scope = self.scope;
        let access = |slot: &mut Option<State>| {
            if slot.as_ref().is_some_and(|s| s.scope != scope) {
                *slot = None;
            }
            f(slot.get_or_insert_with(|| State {
                scope,
                evade: None,
                auto_sheathe: false,
                moved: false,
                was_moving: false,
                adjustment: Adjustment::default(),
            }))
        };
        if self.peer.is_some() {
            PEERS.with(|peers| access(&mut peers[usize::from(scope.slot)]))
        } else {
            LIVE.with(access)
        }
    }

    fn start(&self, kind: Evade) {
        let actor = self.scope.actor;
        if unsafe { read::<i16>(actor, 5078) } <= 0 {
            return;
        }
        let current = unsafe { action::current(actor) };
        let drawn = unsafe { action::weapon_drawn(actor) };
        let started = self.state(|s| {
            if s.evade.is_some_and(|e| e.action == current) {
                return false;
            }
            s.evade = Some(Attempt {
                action: current,
                serial: SERIAL.fetch_add(1, Relaxed),
                kind,
                drawn,
            });
            true
        });
        // Publish before any same-frame contact. Repeated timer writes
        // neither restart the attempt nor advance the client's clock.
        if started {
            self.send(Sample::default());
        }
    }

    fn send(&self, sample: Sample) {
        if let Some(peer) = self.peer {
            if let Some(callback) = peer.movement
                && let Some(sample) = self.sample(sample)
            {
                callback(self.scope.slot, &sample);
            }
        } else if let Some(update) = params(self.scope.actor).and_then(|p| p.update) {
            observe(self.scope, update, sample);
        }
    }

    fn sample(&self, mut sample: Sample) -> Option<Sample> {
        let scope = self.scope;
        let actor = scope.actor;
        if unsafe { read::<i16>(actor, 5078) } <= 0 {
            return None;
        }
        let current = unsafe { action::current(actor) };
        sample.actor = actor;
        sample.style = if self.peer.is_some() {
            scope.peer_style
        } else {
            unsafe {
                crate::weapon::style::actor_entry(actor).map_or_else(
                    || u16::from(read::<u8>(scope.equipment, 1241)),
                    |e| e.style.id as u16,
                )
            }
        };
        sample.drawn = unsafe { action::weapon_drawn(actor) };
        sample.sheathing = sheathing(current);
        sample.launched = self.peer.is_some() && launched(current);
        let monsters = super::super::super::global(0x1851fe0);
        sample.engaged = monsters != 0 && unsafe { gu!(0x66f5c, monsters, actor) } == 1;
        self.state(|s| {
            sample.evading = s.evade.is_some_and(|e| e.action == current);
            sample.moving = s.moved;
            if sample.elapsed > 0. {
                s.was_moving = s.moved;
                s.moved = false;
            }
        });
        Some(sample)
    }
}

pub(super) fn peer_tick(scope: Scope, p: Support, leaving: bool) {
    if leaving || unsafe { read::<i16>(scope.actor, 5078) } <= 0 {
        PEERS.with(|peers| {
            let slot = &mut peers[usize::from(scope.slot)];
            if slot.as_ref().is_some_and(|s| s.scope.actor == scope.actor) {
                *slot = None;
            }
        });
        return;
    }
    let elapsed = unsafe { read::<f32>(scope.actor, 28) };
    if p.movement.is_some() && elapsed.is_finite() && elapsed > 0. {
        Observer {
            scope,
            peer: Some(p),
        }
        .send(Sample {
            elapsed,
            ..Default::default()
        });
    }
}

pub(super) fn adjustment(actor: u32) -> Adjustment {
    let cached = LIVE.with(|slot| {
        slot.as_ref()
            .filter(|s| s.scope.actor == actor && s.adjustment != Adjustment::default())
            .map(|s| (s.scope, s.adjustment))
    });
    match cached {
        Some((scope, value)) if Scope::current(actor) == Some(scope) => value,
        _ => Adjustment::default(),
    }
}

// The clock (29BACC) precedes motion (29C03C). Report the first actual
// step immediately so a contact later this frame sees the new stance.
pub(super) fn moved(actor: u32) {
    let Some(observer) = Observer::current(actor) else {
        return;
    };
    let started = observer.state(|s| {
        let started = !s.moved && !s.was_moving;
        s.moved = true;
        started
    });
    if started {
        observer.send(Sample::default());
    }
}

// Only a real GU evade entry creates an ID. Repeated timer writes during
// an aerial evade keep that ID, even if the timer briefly reached zero.
fn attempt(slot: &Option<State>, scope: Scope) -> Option<u32> {
    let e = slot.as_ref().filter(|s| s.scope == scope)?.evade?;
    (unsafe { action::current(scope.actor) } == e.action).then_some(e.serial)
}

pub(super) fn evade_id(actor: u32) -> Option<u32> {
    let scope = Scope::current(actor)?;
    LIVE.with(|slot| attempt(slot, scope))
}

pub(super) fn peer_attempt(actor: u32) -> Option<(u8, u32, Support)> {
    if !enabled_peer(actor)
        || unsafe { read::<i16>(actor, 5078) <= 0 || read::<u32>(actor, 9488) & 16 != 0 }
    {
        return None;
    }
    let (scope, p) = peer_support(actor)?;
    p.on_evade?;
    let id = PEERS.with(|peers| attempt(&peers[usize::from(scope.slot)], scope))?;
    Some((scope.slot, id, p))
}

pub(super) fn native_evade(actor: u32, timer: u32) {
    if matches!(timer, 0 | 1 | 4 | 7)
        && let Some(observer) = Observer::current(actor)
    {
        let kind = unsafe { locomotion::evade_kind(actor) };
        if kind != Evade::None {
            observer.start(kind);
        }
    }
}

// SDK record_drawn_evade / record_airborne_evade call 2DF834 exactly
// once for the controlled hunter. Replayed invulnerable moves alone do
// not identify a custom evade on the receiving console.
#[forge::hook(offset = 0x2df834)]
unsafe fn style_evade(actor: u32, category: u32) -> u32 {
    if category <= 3
        && let Some(observer) = Observer::local(actor)
        && matches!(
            unsafe { action::current(actor) },
            (action::GROUP, action::FIRST..)
        )
    {
        let kind = if unsafe { read::<u8>(actor, 9477) } == 2 {
            Evade::Aerial
        } else if category == 0 {
            Evade::Roll
        } else {
            Evade::Step
        };
        observer.start(kind);
    }
    original!(actor, category)
}

// 2EA614 sets bit 6 for command 0x13. 2AB670 calls 2AC4BC, resolves redirects and
// commits the final group/slot at 2AB708. 283090 preserves the old pair
// at +9480/+9484 even when a command chains into the same action again.
#[forge::hook(offset = 0x283090)]
unsafe fn change(actor: u32, group: u32, slot: u32, flags: u32) -> u32 {
    let out = original!(actor, group, slot, flags);
    let Some(observer) = Observer::current(actor) else {
        return out;
    };
    let current = unsafe { action::current(actor) };
    let previous = unsafe { action::previous(actor) };
    let art = observer.peer.is_none() && flags & 0x40 != 0;
    let delayed = art && matches!(current, (0x4000, 1 | 13));
    let (evade, ended) = observer.state(|s| {
        let ended = core::mem::replace(&mut s.auto_sheathe, delayed);
        (s.evade.take().filter(|e| e.action == previous), ended)
    });
    // Accepted cancels count. Damage and forced replacements do not.
    let completed = matches!(current.0, 1 | 2 | 4 | 16 | 32 | 0x4000);
    let mut sample = Sample::default();
    if completed && let Some(e) = evade {
        sample.evade = e.kind;
        sample.evade_drawn = e.drawn;
    }
    if completed && ended && matches!(previous, (0x4000, 1 | 13)) {
        sample.art = Art::AutoSheatheEnded;
    }
    if art && !delayed {
        if sample.art != Art::None {
            observer.send(sample);
            sample = Sample::default();
        }
        sample.art = Art::Started;
    }
    if sample.art != Art::None
        || sample.evade != Evade::None
        || sheathing(current)
        || (observer.peer.is_some() && launched(current))
    {
        observer.send(sample);
    }
    out
}

pub(super) fn observe(scope: Scope, update: extern "C" fn(&Sample) -> Adjustment, sample: Sample) {
    let observer = Observer { scope, peer: None };
    let Some(sample) = observer.sample(sample) else {
        return;
    };
    let next = update(&sample);
    LIVE.with(|slot| {
        if let Some(s) = slot.as_mut().filter(|s| s.scope == scope) {
            s.adjustment = next;
        }
    });
}

// 2CDB38, Valor's 2E201C and the sheathing arts.
fn sheathing(current: (u16, u16)) -> bool {
    matches!(
        current,
        (1, 2 | 3 | 161 | 162 | 276 | 289 | 385) | (0x4000, 1 | 13)
    )
}

// GU 2EE508, 2BEE4C and 2BBC1C launch reactions. Use the action actually
// committed for the peer, never the receiver's last local damage record.
fn launched(current: (u16, u16)) -> bool {
    matches!(
        current,
        (64, 4..=7 | 25 | 36 | 38 | 67 | 117 | 118 | 141 | 142)
    )
}
