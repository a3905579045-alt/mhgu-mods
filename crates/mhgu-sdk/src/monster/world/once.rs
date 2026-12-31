//! Extend GU's 20-entry hunter history only for registered HDE lifetimes.
use super::{Contact, Field, Geometry, MonsterContext, MonsterSpawn, Object, SLOTS, Shared, Vec};
use crate::monster::{MonsterKind, context::AttackChannel};
use alloc::collections::BTreeMap;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);
// All valid large kinds fit in 12 bits, including the variant.
static KINDS: [AtomicU32; 4096 / 32] = [const { AtomicU32::new(0) }; 4096 / 32];

pub extern "C" fn register(kind: MonsterKind) -> bool {
    if !kind.is_valid_large() || !crate::service::on_game_thread() {
        return false;
    }
    let id = usize::from(kind.get());
    KINDS[id / 32].fetch_or(1 << (id % 32), Ordering::Relaxed);
    ENABLED.store(true, Ordering::Release);
    true
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Hunter {
    actor: u32,
    generation: u32,
}

#[derive(Default)]
pub(super) struct Receivers(Vec<Hunter>);

impl Receivers {
    pub(super) fn reset(&mut self) {
        self.0.clear();
    }

    fn remember(&mut self, hunter: Hunter) {
        if let Some(old) = self.0.iter_mut().find(|h| h.actor == hunter.actor) {
            *old = hunter;
        } else {
            self.0.push(hunter);
        }
    }
}

struct Channel {
    owner: u32,
    raw: u32,
    spawn: MonsterSpawn,
    area: u8,
    serial: u16,
    id: u32,
    receivers: Receivers,
}

static CHANNELS: Shared<Vec<Channel>> = Shared::new(Vec::new());
static NEXT_CHANNEL: AtomicU32 = AtomicU32::new(1);

// Pool cells never move or leave SLOTS. Index each address once, lazily,
// so many contacts do not require a full pool scan per hunter per pass.
fn pool_index(slots: &[super::Slot], raw: u32) -> Option<usize> {
    static INDEX: Shared<BTreeMap<u32, usize>> = Shared::new(BTreeMap::new());
    INDEX.with(|index| {
        for (i, slot) in slots.iter().enumerate().skip(index.len()) {
            index.insert(slot.storage.iter().next().unwrap().as_raw(), i);
        }
        index.get(&raw).copied()
    })
}

pub(super) fn retire(owner: u32) {
    if ENABLED.load(Ordering::Acquire) {
        CHANNELS.with(|entries| entries.retain(|e| e.owner != owner));
    }
}

pub(in crate::monster) fn reopen(owner: u32, raw: u32) {
    if ENABLED.load(Ordering::Acquire) {
        CHANNELS.with(|entries| {
            if let Some(e) = entries
                .iter_mut()
                .find(|e| e.owner == owner && e.raw == raw)
            {
                e.serial = u16::MAX;
                e.id = 0;
                e.receivers.reset();
            }
        });
    }
}

// Never keep a reference or lock across GU dispatch. A callback can cancel
// and reuse a slot, including reopening a channel after the serial wrapped.
enum Strike {
    Channel(u32),
    Independent(usize, u32),
}

impl Strike {
    fn lookup(hit: Contact<'_>, ctx: &MonsterContext<'_>, hunter: Hunter) -> Option<(Self, bool)> {
        let owner = hit.owner_address();
        let raw = hit.as_raw();
        let spawn = ctx.spawn();
        let area = ctx.character().area();
        let serial = hit.hit_serial();
        if [AttackChannel::Primary, AttackChannel::Secondary]
            .into_iter()
            .any(|c| ctx.live_attack_channel(c).is_some_and(|h| h.addr() == raw))
        {
            return CHANNELS.with(|entries| {
                if let Some(e) = entries
                    .iter_mut()
                    .find(|e| e.owner == owner && e.raw == raw)
                {
                    if e.spawn != spawn || e.area != area || e.serial != serial {
                        e.spawn = spawn;
                        e.area = area;
                        e.serial = serial;
                        e.id = NEXT_CHANNEL.fetch_add(1, Ordering::Relaxed);
                        e.receivers.reset();
                    }
                    return Some((Self::Channel(e.id), e.receivers.0.contains(&hunter)));
                }
                let id = NEXT_CHANNEL.fetch_add(1, Ordering::Relaxed);
                entries.push(Channel {
                    owner,
                    raw,
                    spawn,
                    area,
                    serial,
                    id,
                    receivers: Receivers::default(),
                });
                Some((Self::Channel(id), false))
            });
        }
        SLOTS.with(|slots| {
            let i = pool_index(slots, raw)?;
            let index = match slots[i].geometry {
                Geometry::SweepSegment { parent, .. } => parent,
                _ => i,
            };
            let s = slots.get(index)?;
            let main = s.storage.iter().next().unwrap();
            (s.id == slots[i].id
                && s.spawn == spawn
                && s.area == area
                && main.owner_address() == owner
                && main.hit_serial() == serial
                && main.enabled())
            .then(|| {
                (
                    Self::Independent(index, s.id),
                    s.receivers.0.contains(&hunter),
                )
            })
        })
    }

    fn remember(self, hunter: Hunter) {
        match self {
            Self::Channel(id) => CHANNELS.with(|entries| {
                if let Some(e) = entries.iter_mut().find(|e| e.id == id) {
                    e.receivers.remember(hunter);
                }
            }),
            Self::Independent(i, id) => SLOTS.with(|slots| {
                if let Some(s) = slots.get_mut(i).filter(|s| s.id == id) {
                    s.receivers.remember(hunter);
                }
            }),
        }
    }
}

/// # Safety
/// Only during 16BB38 with its live contact and hunter on the game thread.
pub unsafe fn resolve(
    raw: u32,
    actor: u32,
    generation: impl FnOnce() -> u32,
    native: impl FnOnce() -> u32,
) -> u32 {
    if !ENABLED.load(Ordering::Acquire) {
        return native();
    }
    let (Some(hit), Some(target)) = (unsafe { Contact::from_raw(raw) }, unsafe {
        Object::at(actor)
    }) else {
        return native();
    };
    if hit.0.get::<u32>(Field::at(16)) != 1
        || hit.0.get::<u8>(Field::at(109)) != 2
        || !hit.enabled()
        || hit.hit_serial() == u16::MAX
    {
        return native();
    }
    let owner = hit.owner_address();
    if crate::entity::roster::slot_of(owner).is_none() {
        return native();
    }
    let Some(ctx) = (unsafe { MonsterContext::from_raw(owner) }) else {
        return native();
    };
    let id = usize::from(ctx.kind().get());
    if id >= 4096 || KINDS[id / 32].load(Ordering::Relaxed) & (1 << (id % 32)) == 0 {
        return native();
    }
    let hunter = Hunter {
        actor,
        generation: generation(),
    };
    let Some((strike, seen)) = Strike::lookup(hit, &ctx, hunter) else {
        return native();
    };
    if seen {
        return 0;
    }
    // 170758 writes the serial into the old cursor slot and advances modulo
    // 20. Neither a shape overlap nor 16BB38's return value proves acceptance.
    const CURSOR: Field<u8> = Field::at(12776);
    let before = target.get(CURSOR);
    let serial = hit.hit_serial();
    let result = native();
    if before < 20
        && target.get(CURSOR) != before
        && target.get::<u16>(Field::at(12778 + 2 * usize::from(before))) == serial
    {
        strike.remember(hunter);
    }
    result
}
