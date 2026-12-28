//! Private weapon events share 170968's exact contact scope. A speculative
//! affinity check, a direct queue write or a nested observer is not another hit.
use super::{CURRENT, HunterDamage, direct, impact};
use crate::gu::{gu, read};
use mhgu_sdk::{
    combat::collision::hurt::HurtScene,
    equipment::modifiers::impact::{Hit, HitFn, Phase, Reply},
    hunter,
    monster::context::MonsterContext,
    service::on_game_thread,
};

pub(super) struct WeaponHit {
    pub hit: Hit,
    pub reply: Reply,
    callback: HitFn,
}

pub(crate) unsafe fn before(actor: u32, hit: u32, target: u32, part: u32, callback: HitFn) -> i16 {
    if !on_game_thread()
        || !CURRENT.with(|slot| {
            slot.as_ref().is_some_and(|c| {
                (c.hit, c.target, c.part) == (hit, target, part) && c.weapon.is_none()
            })
        })
        || unsafe { gu!(0x27c6f8, actor) } == 1
    {
        return 0;
    }
    let Some(ctx) = (unsafe { MonsterContext::from_raw(target) }) else {
        return 0;
    };
    let Some(info) = (unsafe { snapshot(actor, hit, &ctx, part) }) else {
        return 0;
    };
    let mut reply = Reply::default();
    unsafe { callback(&info, &mut reply) };
    let affinity = if info.fixed { 0 } else { reply.affinity };
    CURRENT.with(|slot| {
        if let Some(c) = slot {
            c.weapon = Some(WeaponHit {
                hit: info,
                reply,
                callback,
            });
        }
    });
    affinity
}

unsafe fn snapshot(actor: u32, hit: u32, ctx: &MonsterContext<'_>, row: u32) -> Option<Hit> {
    let target = ctx.actor_address();
    unsafe {
        let part = read::<u8>(row, 8);
        if part >= 8 || read::<u8>(hit, 58) == 29 {
            return None;
        }
        let flags = read::<u32>(hit, 48);
        let slot = impact::hunter_slot(actor)?;
        let equipment = read::<u32>(actor, 5060);
        if equipment == 0 || read::<u32>(equipment, 1292) != actor {
            return None;
        }
        let (attack, ranged, fixed) = impact::attack(actor, slot, hit, target, flags)?;
        let zone = gu!(0xbab60, target, u32::from(read::<u8>(row, 6)));
        let status = read::<u32>(target, 5160);
        let tune = read::<u32>(target, 30188);
        let large = ctx.kind().is_valid_large();
        let (breakable, broken) = if large {
            impact::break_state(target, status, part)
        } else {
            (false, false)
        };
        let value = |offset| {
            if zone == 0 {
                0
            } else {
                read::<u8>(zone, offset)
            }
        };
        Some(Hit {
            actor,
            slot,
            target,
            spawn: ctx.spawn(),
            position: read(hit, 32),
            attack,
            part,
            hitzone: if fixed {
                0
            } else {
                super::physical_zone(actor, hit, target, row)
            },
            fire: value(3),
            thunder: value(6),
            large,
            ranged,
            fixed,
            angry: ctx.is_enraged(),
            poisoned: read::<u8>(status, 24072) & 2 != 0,
            breakable,
            broken,
            // 9DB54 checks this volume's KO coefficient. A2E18 also
            // rejects an absent stun row or an already stunned monster.
            stun_head: !fixed
                && value(8) != 0
                && tune != 0
                && read::<u32>(tune, 164) != 0
                && read::<u8>(status, 24072) & 16 == 0,
            ..Hit::default()
        })
    }
}

pub(crate) fn current<T: Default>(hit: u32, sample: impl FnOnce(&Hit, &Reply) -> T) -> T {
    if !on_game_thread() {
        return T::default();
    }
    CURRENT.with(|slot| {
        slot.as_ref()
            .filter(|c| c.hit == hit)
            .and_then(|c| c.weapon.as_ref())
            .map_or_else(T::default, |w| sample(&w.hit, &w.reply))
    })
}

pub(crate) fn blast(target: u32, part: u32) -> Option<(Hit, HitFn, f32)> {
    CURRENT.with(|slot| {
        let c = slot.as_ref()?;
        let w = c.weapon.as_ref()?;
        (c.target == target
            && u32::from(w.hit.part) == part
            && c.event.is_some()
            && unsafe { read::<u32>(c.hit, 72) } & 0x20000 != 0)
            .then_some((w.hit, w.callback, w.reply.blast_damage))
    })
}

impl WeaponHit {
    pub(super) fn applied(mut self, event: &HunterDamage) {
        let hit = &mut self.hit;
        if event.amount == 0
            || event.hunter_slot != hit.slot
            || !impact::still_bound(hit, self.callback)
        {
            return;
        }
        hit.phase = Phase::Applied;
        hit.amount = event.amount;
        let mut reply = Reply::default();
        unsafe { (self.callback)(hit, &mut reply) };
        let stun = if hit.stun_head {
            self.reply.stun_add
        } else {
            0
        };
        let thunder = impact::rate(reply.extra_thunder * f32::from(hit.thunder) / 100.)
            .map_or(0, |n| n as u16);
        if stun == 0 && reply.extra_fixed == 0 && thunder == 0 {
            return;
        }
        // Re-resolve the spawn after calling out. GU 9D6F8 applies quest
        // defense itself. Never run 1722C0 (art gain) or a second 170968.
        let Some(local) = (unsafe { hunter::local() }) else {
            return;
        };
        let Some(scene) = (unsafe { HurtScene::from_raw(local) }) else {
            return;
        };
        let Some(monster) = scene.monsters().find(|m| {
            m.actor_address() == hit.target && m.spawn() == hit.spawn && m.locally_owned()
        }) else {
            return;
        };
        monster.add_stun(u16::from(stun));
        for amount in [reply.extra_fixed, thunder] {
            if amount == 0 {
                continue;
            }
            let accepted = direct(|| monster.queue_part_damage(hit.part, amount));
            if accepted > 0 && monster.in_displayed_area() {
                super::report(&HunterDamage {
                    amount: accepted,
                    affinity: 1.,
                    hitzone: 0,
                    elemental_crit: false,
                    status_crit: false,
                    ..*event
                });
            }
        }
    }
}
