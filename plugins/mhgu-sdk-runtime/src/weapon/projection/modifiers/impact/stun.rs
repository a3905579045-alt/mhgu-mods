//! Retain hundredths of a projected KO bonus only for opted-in melee hits.
//! GU still applies its native skills and the selected part's KO coefficient.
use super::{
    super::{Scope, peer_support},
    damage,
};
use crate::gu::{gu, read};
use mhgu_sdk::{
    entity::MonsterSpawn, hunter::party::PLAYER_COUNT, monster::context::MonsterContext,
    scene::MONSTER_CAPACITY, sync::Shared,
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Source {
    scope: Scope,
    target: u32,
    spawn: MonsterSpawn,
    bonus: u8,
}

type Remainders = [[Option<(Source, u8)>; MONSTER_CAPACITY]; PLAYER_COUNT];
static CARRY: Shared<Remainders> = Shared::new([[None; MONSTER_CAPACITY]; PLAYER_COUNT]);

pub(super) fn reset() {
    CARRY.with(|all| all.fill([None; MONSTER_CAPACITY]));
}

fn source(actor: u32, bonus: u8) -> Option<(Source, usize)> {
    let (owner, target, part) = damage::stun_contact(actor)?;
    let mut scope = Scope::current(actor).or_else(|| peer_support(actor).map(|p| p.0))?;
    if scope.slot != owner.slot || (scope.generation != 0 && scope.generation != owner.generation) {
        return None;
    }
    scope.generation = owner.generation;
    let monster = unsafe { MonsterContext::from_raw(target) }?;
    let slot = monster.roster_slot()?;
    // 9DB54 discards zero-KO zones. A2E18 also rejects an absent KO table
    // and an already stunned monster. Neither may bank or consume fractions.
    unsafe {
        let tune = read::<u32>(target, 30188);
        let status = read::<u32>(target, 5160);
        if tune == 0 || read::<u32>(tune, 164) == 0 || read::<u8>(status, 24072) & 16 != 0 {
            return None;
        }
        let row = gu!(0xbab60, target, u32::from(read::<u8>(part, 6)));
        if row == 0 || read::<u8>(row, 8) == 0 {
            return None;
        }
    }
    Some((
        Source {
            scope,
            target,
            spawn: monster.spawn(),
            bonus,
        },
        slot,
    ))
}

pub(super) fn points(actor: u32, base: u32, bonus: u8) -> u32 {
    let scaled = base * (100 + u32::from(bonus));
    if scaled >= 25500 {
        return 255;
    }
    if scaled.is_multiple_of(100) {
        return scaled / 100;
    }
    let Some((key, slot)) = source(actor, bonus) else {
        return scaled / 100;
    };
    CARRY.with(|all| {
        let entry = &mut all[usize::from(key.scope.slot)][slot];
        let previous = entry
            .filter(|(source, _)| *source == key)
            .map_or(0, |(_, n)| n);
        let total = scaled + u32::from(previous);
        *entry = Some((key, (total % 100) as u8));
        total / 100
    })
}
