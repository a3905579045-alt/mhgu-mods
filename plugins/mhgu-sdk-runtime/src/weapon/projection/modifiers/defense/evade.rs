//! GU normally skips narrow-phase collision while the evade clock is live.
//! Adept instead accepts a real hit and consumes its own action transition.
use super::{super::movement, *};
use mhgu_sdk::combat::collision::{Contact, attack::AttackScene};

pub(super) fn install(base: u32) {
    install_contacts(base);
    inline(base, 0x2eecb8, adept);
}

pub(super) fn install_contacts(base: u32) {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if !INSTALLED.swap(true, Relaxed) {
        inline(base, 0x16b3d0, invulnerable);
        inline(base, 0x16b510, crate::weapon::style::attack::intersect_call);
    }
}

static LAST: Shared<Option<(u32, u32)>> = Shared::new(None);
// The local binding can change while remote attempts are still live.
static PEERS: Shared<[Option<u32>; mhgu_sdk::hunter::party::PLAYER_COUNT]> =
    Shared::new([None; mhgu_sdk::hunter::party::PLAYER_COUNT]);

pub(super) fn reset() {
    LAST.with(|last| *last = None);
}

fn pending(actor: u32) -> Option<u32> {
    if with_actor(actor, |m| m.defense.on_evade)
        .flatten()
        .is_none()
        || unsafe { read::<i16>(actor, 5078) <= 0 || read::<u32>(actor, 9488) & 16 != 0 }
    {
        return None;
    }
    let id = movement::evade_id(actor)?;
    LAST.with(|last| (*last != Some((actor, id))).then_some(id))
}

fn notify(actor: u32, id: u32, source: MonsterSpawn) {
    if let Some(callback) = with_actor(actor, |m| m.defense.on_evade).flatten()
        && LAST.with(|last| last.replace((actor, id)) != Some((actor, id)))
    {
        callback(actor, source);
    }
}

// 16B15C has checked the hunter mask, area, hit history, targeting,
// contact class and invulnerability exclusions. Keep vtable+176's actual
// return value (2A680C on hunters), including when no callback is present.
#[unsafe(naked)]
unsafe extern "C" fn invulnerable() {
    core::arch::naked_asm!(
        "mov r0,r7",
        "blx r1",
        "mov r1,r7",
        "mov r2,r5",
        "ldr r3,[sp,#8]",
        "bl {check}",
        "bx r1",
        check = sym check,
    );
}

extern "C" fn check(rejected: u32, actor: u32, hit: u32, manager: u32) -> u64 {
    if rejected != 0
        && unsafe { read::<u8>(actor, 10058) & 1 == 0 && read::<f32>(actor, 11072) > 0. }
    {
        if let Some(id) = pending(actor) {
            if let Some(source) = overlap(actor, hit, manager) {
                notify(actor, id, source);
            }
        } else if let Some((slot, id, support)) = movement::peer_attempt(actor)
            && let Some(callback) = support.on_evade
            && PEERS.with(|seen| seen[usize::from(slot)] != Some(id))
            && let Some(source) = overlap(actor, hit, manager)
            && PEERS.with(|seen| seen[usize::from(slot)].replace(id) != Some(id))
        {
            callback(slot, actor, source);
        }
    }
    resume(0x16b3d8, rejected)
}

fn overlap(actor: u32, hit: u32, manager: u32) -> Option<MonsterSpawn> {
    // Owner type 1 is a monster. For projectiles 178B00 takes the root
    // from +112 instead. Compare addresses against the roster before use.
    let contact = unsafe { Contact::from_raw(hit) }?;
    let owner = unsafe {
        if !attack(read(hit, 58)) || contact.duration() <= 0. {
            return None;
        }
        match read::<u8>(hit, 16) {
            1 => contact.owner_address(),
            2.. if read::<u8>(hit, 110) == 1 => read(hit, 112),
            _ => return None,
        }
    };
    let scene = unsafe { AttackScene::from_raw(manager, actor) }?;
    if owner == 0 || !scene.overlaps_body(contact) {
        return None;
    }
    large_monster(actor, |address, _| address == owner)
}

// The 71 query at 2EECB8 commits the Adept dodge after 2F0670 rejected
// a guard. Do not observe speculative queries, guard 77, or the separate
// Valor reduction at 2EE94C. Capture the action ID before GU changes it.
#[unsafe(naked)]
unsafe extern "C" fn adept() {
    core::arch::naked_asm!(
        "bl {accept}",
        "cmp r0,#1",
        "bx r1",
        accept = sym accept,
    );
}

extern "C" fn accept(actor: u32, command: u32, check: u32, commit: u32) -> u64 {
    let event = pending(actor)
        .filter(|_| attack(unsafe { read(actor, 12822) }))
        .and_then(|id| Some((id, attacker(actor)?)));
    let accepted = unsafe { gu!(0x2edd2c, actor, command, check, commit) };
    if accepted == 1
        && let Some((id, source)) = event
    {
        notify(actor, id, source);
    }
    resume(0x2eecc0, accepted)
}
