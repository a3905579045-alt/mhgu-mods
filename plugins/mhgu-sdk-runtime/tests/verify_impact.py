"""Run private hunter hit policies through GU 1.4's ARM damage and status queues."""

import struct
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import NamedTuple

from unicorn import UC_HOOK_MEM_WRITE

from gu_replay import MANAGER, StrictGame, arm, build_probe
from verify_equipment_registry import install_libc_stubs

RUNTIME = Path(__file__).resolve().parents[1]
ROOT = RUNTIME.parents[1]
sys.path.insert(0, str(ROOT / "plugins/great-sword-extreme/tests"))
from damage_target import damage_target

# Link production projection, hit and queue code. Supply synthetic local and
# frozen peer bindings without character files, inventories or content plugins.
PROBE = r'''#![no_std]
#![allow(dead_code)]
extern crate alloc;
mod gu;

#[forge::entry]
fn start() {
    weapon::projection::modifiers::impact::begin_hunt();
    forge::install_hook!(forge::mem::text_addr(), roll);
}

mod monster {
    use mhgu_sdk::monster::context::MonsterContext;
    pub(crate) mod damage;

    pub fn install_damage_queue() {
        forge::install_hook!(forge::mem::text_addr(), accept);
    }

    #[forge::hook(offset = 0x9d6f8)]
    unsafe fn accept(actor: u32, part: u32, amount: i32, mode: i32) -> i32 {
        let n = original!(actor, part, amount, mode);
        if n > 0 && part < 8 {
            let ctx = unsafe { MonsterContext::from_raw(actor).unwrap() };
            damage::accepted(&ctx, part as u8, n as u32);
        }
        n
    }
}

#[forge::hook(offset = 0x17885c)]
unsafe fn roll(manager: u32, hit: u32, target: u32, part: u32, actor: u32, ratio: *mut f32) -> u32 {
    unsafe {
        let old = weapon::projection::before_affinity(actor, hit, target, part);
        let result = original!(manager, hit, target, part, actor, ratio);
        if let Some(value) = old { gu::set(hit, 144, value); }
        if let Some(zone) = monster::damage::observed_zone(actor, hit, target, part) {
            monster::damage::resolved(actor, hit, target, part, ratio, zone);
        }
        result
    }
}

mod weapon {
    mod party {
        use mhgu_sdk::hunter::party::{Member, Role};
        pub fn find(actor: u32) -> Option<Member> {
            let manager = unsafe { crate::gu::read::<u32>(forge::mem::text_addr(), 0x1885b58) };
            let actors = unsafe { crate::gu::read::<[u32; 4]>(manager, 28) };
            let slot = actors.iter().position(|&a| a == actor)? as u8;
            let local = unsafe { mhgu_sdk::hunter::local() } == Some(actor);
            let role = if local { Role::Player } else { Role::Remote };
            Some(Member { actor, slot, role, generation: 1 })
        }
    }
    pub mod style {
        pub mod attack {
            use mhgu_sdk::combat::damage::HunterDamage;
            pub struct Recipient;
            impl Recipient { pub fn applied(&self, _: &HunterDamage) {} }
            pub unsafe fn receipt(_: u32, _: u32, _: u32) -> Option<Recipient> { None }
            pub unsafe fn detached(_: u32, hit: u32, _: u32) -> bool {
                unsafe { crate::gu::read::<u32>(hit, 48) == 0x02000000 }
            }
        }
    }
    pub mod projection {
        use crate::gu::{read,set};
        use mhgu_sdk::{equipment::modifiers::Modifiers, sync::Shared};
        use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

        struct View { min_zone: u8, hit_affinity: i16 }
        struct Binding { view: View, modifiers: Modifiers }
        static LOCAL: AtomicU32 = AtomicU32::new(0);
        static LOADOUT: Shared<Option<Binding>> = Shared::new(None);
        pub fn in_battle(actor: u32) -> bool { actor != 0 && LOCAL.load(Relaxed) == actor }
        pub fn melee(_: u32) {}
        mod inventory {
            pub unsafe fn actor_equipment(actor: u32) -> u32 { unsafe { crate::gu::read(actor, 5060) } }
        }
        mod private_weapon {
            pub(super) fn get<T>(_: u32, f: impl FnOnce(&super::Binding) -> T) -> Option<T> {
                super::LOADOUT.with(|b| Some(f(b.as_ref()?)))
            }
        }
        // BEFORE

        pub mod modifiers {
            use super::*;
            use mhgu_sdk::equipment::modifiers::{Support, impact::{HitFn, TargetWeightFn}};
            pub(crate) mod impact;
            mod projectiles { pub unsafe fn round(_: u32, _: u32) {} }
            // INLINE
            static PEER: Shared<Option<(u32, Support)>> = Shared::new(None);
            mod public {
                use super::*;
                pub fn support(actor: u32) -> Option<Support> {
                    PEER.with(|p| p.filter(|v| v.0 == actor).map(|v| v.1))
                }
            }
            pub fn peer_hit(actor: u32) -> Option<HitFn> {
                public::support(actor)?.on_hit
            }
            #[unsafe(no_mangle)]
            pub extern "C" fn bind_peer(actor: u32, on_hit: Option<HitFn>) {
                PEER.with(|p| *p = on_hit.map(|_| (actor, Support { on_hit, ..Support::default() })));
                if on_hit.is_some() {
                    impact::install(forge::mem::text_addr());
                    impact::enable_hits(forge::mem::text_addr());
                }
            }
            #[unsafe(no_mangle)]
            pub extern "C" fn weights(peer: u32, local: Option<TargetWeightFn>, remote: Option<TargetWeightFn>) {
                LOADOUT.with(|b| b.as_mut().unwrap().modifiers.target_weight_cut = local);
                PEER.with(|p| *p = remote.map(|_| (peer, Support {
                    target_weight_cut: remote, ..Support::default()
                })));
                if local.is_some() || remote.is_some() {
                    impact::enable_targeting(forge::mem::text_addr());
                }
            }
            #[derive(Clone, Copy, PartialEq, Eq)]
            struct Scope { actor: u32, faints: u32 }
            impl Scope {
                fn current(actor: u32) -> Option<Self> {
                    in_battle(actor).then(|| Self {actor, faints: unsafe {read(actor, 10352)}})
                }
            }
            fn with_actor<T>(actor: u32, f: impl FnOnce(&Modifiers) -> T) -> Option<T> {
                Scope::current(actor)?;
                private_weapon::get(0, |b| f(&b.modifiers))
            }
            #[unsafe(no_mangle)]
            pub unsafe extern "C" fn bind(actor: u32, callback: u32, weak: i16, floor: u8) {
                LOCAL.store(actor, Relaxed);
                let mut m = Modifiers::default();
                m.impact.on_hit = unsafe { core::mem::transmute(callback) };
                m.impact.positive_critical = floor;
                m.impact.critical_blast = u8::from(callback != 0);
                LOADOUT.with(|b| *b = Some(Binding {
                    view: View { min_zone: 45, hit_affinity: weak }, modifiers: m,
                }));
                if m.impact != Default::default() {
                    impact::install(forge::mem::text_addr());
                }
                if callback != 0 { impact::enable_hits(forge::mem::text_addr()); }
            }
        }
    }
}
'''


def build(directory):
    src = RUNTIME / "src"
    (directory / "gu.rs").symlink_to(src / "gu.rs")
    (directory / "monster").symlink_to(src / "monster")
    (directory / "weapon").symlink_to(src / "weapon")
    pr = src / "weapon/projection"
    common = (pr / "modifiers/mod.rs").read_text()
    inline = common[common.index("fn inline("):common.index("// Install a family")]
    battle = (pr / "battle.rs").read_text()
    start = battle.index("pub(crate) unsafe fn before_affinity")
    before = battle[start:battle.index("\n}", start) + 2]
    source = PROBE.replace("// INLINE", inline).replace("// BEFORE", before)
    return build_probe(directory, "hunter-impact-probe", source)


class Hit(NamedTuple):
    actor: int
    target: int
    x: float
    y: float
    z: float
    attack: int
    amount: int
    kind: int
    set_id: int
    revision: int
    phase: int
    slot: int
    part: int
    zone: int
    fire: int
    thunder: int
    large: bool
    ranged: bool
    fixed: bool
    angry: bool
    poisoned: bool
    breakable: bool
    broken: bool
    stun_head: bool
    positive: bool


REPLY = struct.Struct("<hBB7fBxHBxHf")


def reply(affinity=0, floor=0, physical=0, element=0, critical_status=0, status=0,
          blast=0, blast_damage=0, stagger=0, part_break=0, fire=0,
          thunder=0, stun=0, fixed=0, extra_thunder=0):
    return REPLY.pack(affinity, floor, physical, element, critical_status,
                       status, blast, blast_damage, stagger, part_break, fire,
                       thunder, stun, fixed, extra_thunder)


INLINE = {0x1770CC, 0x1772AC, 0x17733C, 0x98640, 0x981CC, 0x9D6BC, 0x9D98C, 0xAACAC}
HOOKS = {0x170968, 0x17885C, 0x9D6F8, 0x97DDC, 0x4A24F8, 0x2F6458}


class Hunt(StrictGame):
    grid_hooks = StrictGame.grid_hooks | HOOKS
    inline_hooks = StrictGame.inline_hooks | grid_hooks

    def __init__(self, probe):
        super().__init__((ROOT / "research/mhgu/main.elf").read_bytes())
        install_libc_stubs(self)
        self.api = self.load(probe, 0x6000000)
        for name in ("forge_onLoad", "forge_onInit"):
            self.run(self.api[name], MANAGER)
        self.originals = self.trampolines
        self.actor, self.peer = self.alloc(17000), self.alloc(17000)
        self.callback, self.events, self.skills = self.alloc(4), [], set()
        self.peer_callback = self.alloc(4)
        self.stub(self.callback, lambda h, out, *_: self.policy(h, out, self.actor))
        self.stub(self.peer_callback, lambda h, out, *_: self.policy(h, out, self.peer))
        self.before = self.after = reply()
        self.policy_fn = None
        self.table = self.alloc(2400)
        noop, one = self.alloc(4), self.alloc(4)
        self.stub(noop, lambda *_: 0)
        self.stub(one, lambda *_: 1)
        for i in range(0, 2400, 4):
            self.put(self.table + i, noop)
        self.put(self.table + 148, self.alloc(4))
        manager = self.alloc(10000)
        self.put(0x1885B58, manager)
        for slot, actor in enumerate((self.actor, self.peer)):
            self.put(manager + 28 + 4 * slot, actor)
            self.put(actor, self.table)
            self.put(actor + 12, 1)
            self.put(actor + 5060, self.alloc(1600))
            self.put(self.get(actor + 5060) + 1292, actor)
            self.put(actor + 5068, 1)
            self.put(actor + 11120, 100)
            self.put(actor + 4177, slot)
        self.stub(0x276278, lambda *_: self.actor)
        self.stub(0x2864C4, lambda actor, skill, *_: actor == self.actor and skill in self.skills)
        for pc in (0x27C90C, 0x2864D4, 0x2864E0, 0x27B918, 0x81558, 0x813E0,
                   0x80EF8, 0x3A8D68, 0x7E11C, 0xBAD44, 0xC4194):
            self.stub(pc, lambda *_: 0)
        self.target, self.status, vt, self.part, self.manager, _ = damage_target(
            self, self.table, native_affinity=True)
        self.vt = vt
        self.tune = self.get(self.target + 30188)
        self.put(self.tune + 164, self.alloc(32))
        self.write(self.status + 23928, "H", 1000)
        self.rows = self.get(self.tune + 104)
        self.zone = self.run(0xBAB60, self.target, 0)
        self.cpu.mem_write(self.zone, bytes([100, 33, 60, 20, 10, 0, 50, 0, 100, 0]))
        for pc in (0x173944, 0x9DD40, 0xAAB9C):
            self.cpu.hook_del(self.traps.pop(pc))
        self.stub(0x169548, lambda *_: self.cpu.reg_write(arm.UC_ARM_REG_S0, 0x3F800000))
        self.put(vt + 928, 0x6C208)
        self.put(vt + 932, 0x6C214)
        self.put(vt + 1036, 0x9D8B4)
        self.put(vt + 708, one)
        self.put(self.target + 46576, 57)
        self.put(self.status + 416, 1)
        self.put(self.status + 438, 123)
        self.put(self.status + 23744, 6)
        self.put(self.target + 46585, 1)
        self.put(self.target + 30290, 1)
        roster = self.alloc(1200)
        self.put(0x1851FE0, roster)
        self.put(roster + 28 + 4 * 3, self.target)
        self.hit, self.point = self.alloc(512), self.alloc(48)
        self.write(self.point, "3f", 11., 22., -33.)
        self.arts = []
        self.cpu.hook_del(self.traps.pop(0x1722C0))
        self.stub(0x1722C0, lambda _mgr, hit, *_: self.arts.append(hit))

    def write(self, addr, fmt, *values):
        self.cpu.mem_write(addr, struct.pack("<" + fmt, *values))

    def bind(self, enabled=True, weak=0, floor=0):
        self.run(self.api["bind"], self.actor, self.callback if enabled else 0, weak, floor)

    def bind_peer(self, enabled=True):
        self.run(self.api["bind_peer"], self.peer, self.peer_callback if enabled else 0)

    def policy(self, hit, out, actor):
        sample = Hit(*struct.unpack("<II3fIIHHBx6B9?3x", self.cpu.mem_read(hit, 52)))
        assert (sample.actor, sample.slot) == (actor, int(actor == self.peer))
        self.events.append(sample)
        assert not any(REPLY.unpack(self.cpu.mem_read(out, REPLY.size)))
        value = self.policy_fn(sample) if self.policy_fn else (
            self.before if sample.phase == 0 else self.after)
        self.cpu.mem_write(out, value)

    def strike(self, *, owner=None, flags=0x20020, crit=0, roll=0, element=0, shell=0,
               stun=0, append=False, correction=1., cut=False, serial=6, old_roll=0):
        owner = owner or self.actor
        h, p, t = self.hit, self.point, self.status
        self.cpu.mem_write(h, bytes(512))
        self.put(h + 12, shell or owner)
        if shell:
            self.put(h + 16, 2)
            self.put(h + 112, owner)
        self.put(h + 48, flags)
        self.put(h + 52, serial)
        self.put(h + 56, 100)
        self.put(h + 64, int(cut))
        self.put(h + 72, element)
        self.put(h + 80, 30 if element else 0)
        self.write(h + 84, "B", old_roll)
        self.write(h + 86, "B", stun)
        self.write(h + 109, "B", 1)
        self.write(h + 144, "hHff", crit, roll, correction, 1.)
        if not append:
            self.run(0x9D67C, self.target)
            self.put(self.target + 5168, 0)
        self.events.clear()
        self.arts.clear()
        self.run(0x170968, self.manager, h, self.target, p, p+16, p+32, self.part, 0)
        assert self.get(h + 144) == (crit & 65535) | (roll << 16)
        assert self.half(h + 80) == (30 if element else 0)
        assert self.arts == [h], self.arts
        return self.half(t + 1160)


def contacts(g):
    g.bind(False)
    assert not (INLINE | {0x4A24F8, 0x2F6458}) & g.hooks.keys()
    assert g.strike(crit=100) == 125 and not g.events
    g.bind()
    assert INLINE | HOOKS <= g.hooks.keys()
    # Recomp must keep 2AB670's style detour reachable from weapon plugins.
    assert not any(0x2AB670 < pc < 0x2AC4BC for pc in g.hooks)
    assert 0xC60D0 not in g.hooks
    for pc in INLINE | {0x177290, 0x177334, 0x1774F8, 0x177C84, 0x9E2C4}:
        g.put(pc + 4, 0xE7F000F0)
    g.put(g.status + 1285, 2)
    g.put(g.status + 24072, 2)
    assert g.strike(crit=100) == 125
    before, applied = g.events
    assert (before.phase, before.actor, before.target) == (0, g.actor, g.target)
    assert (before.kind, before.set_id, before.revision) == (57, 123, 6)
    assert (before.x, before.y, before.z) == (11., 22., -33.)
    assert (before.zone, before.fire, before.thunder) == (100, 20, 50)
    assert before.angry and before.poisoned and before.large and before.stun_head
    assert not (before.positive or before.fixed or before.amount or before.breakable)
    assert applied == before._replace(phase=1, positive=True, amount=125)
    g.put(g.status + 1285, 0)
    g.put(g.status + 24072, 0)
    g.before = reply(affinity=20, floor=135, physical=120)
    assert g.strike(roll=20) == 120 and not g.events[-1].positive
    assert g.strike(roll=19) == 162 and g.events[-1].positive
    assert g.strike(crit=-100) == 90 and not g.events[-1].positive
    assert g.strike(flags=0x20, crit=100, old_roll=2) == 120
    assert not any(e.positive for e in g.events)
    g.bind(weak=10, floor=140)
    assert g.strike(roll=29) == 168
    assert g.strike(roll=30) == 120
    assert g.strike(crit=100, owner=g.peer) == 125 and not g.events
    assert g.strike(flags=0x2000000) == 100 and g.events[0].fixed
    assert g.strike(flags=0) == 100 and not g.events
    g.bind()
    g.put(g.actor + 11120, 100 << 8)
    g.strike()
    assert g.events[0].zone == 33
    g.put(g.actor + 11120, 100)
    # A piercing shot can rebuild its HDP and hit serial in flight. Reusing
    # its pooled shell with a new setup is a different trigger pull.
    shell, setup = g.alloc(6000), g.alloc(64)
    g.put(shell, g.table)
    g.put(setup + 4, 42)
    g.put(setup + 12, g.actor)
    def fire(serial):
        assert g.run(0x4A1B38, shell) == 42
        g.strike(shell=shell, flags=0x20001, serial=serial)
        assert g.events[-1].ranged and g.events[-1].zone == 60
        return g.events[-1].attack
    assert g.run(0x4A24F8, shell, setup)
    first = fire(10)
    assert first == fire(11)
    assert g.run(0x4A24F8, shell, setup)
    assert first != fire(10)
    g.put(setup + 12, g.peer)
    g.strike(shell=shell, flags=0x20001)
    assert not g.events
    g.put(setup + 12, g.actor)
    g.put(setup + 4, 20)
    g.strike(shell=shell, flags=0x20001)
    assert not g.events
    g.strike()
    action = g.events[-1].attack
    g.strike(serial=21)
    assert g.events[-1].attack == action
    g.run(0x2F6458, g.actor, 16, 19)
    assert g.half(g.actor + 12902) == 0xFFFF
    g.strike()
    assert g.events[-1].attack != action
    # A positive roll that never reaches 9D6F8 cannot consume a trigger.
    g.stub(g.trampolines[0x9D6F8], lambda *_: 0)
    assert g.strike(crit=100) == 0 and [h.phase for h in g.events] == [0]
    g.cpu.hook_del(g.traps.pop(g.trampolines[0x9D6F8]))
    print("Local/peer ownership, hit data, actions, projectiles, blocked hits and critical floors passed")


def channels(g):
    g.skills = {148, 149}
    g.before = reply(element=1.5, critical_status=1.3, physical=120)
    # At 20 fire and 100 physical, 149 replaces the native great sword 1.2.
    assert g.strike(crit=100, element=16) == 159
    assert g.strike(element=16) == 126
    assert g.strike(crit=100, element=16, owner=g.peer) == 131
    g.before = reply(fire=10, thunder=10)
    assert g.strike(element=16) == 114
    assert g.strike() == 105
    assert g.strike(element=32) == 108
    g.write(g.zone + 3, "B", 0)
    assert g.strike(element=16) == 105
    g.write(g.zone + 3, "B", 20)
    g.before = reply(status=1.2, critical_status=1.3, blast=1.4)
    for flag, field in ((1, 1224), (2, 1226), (4, 1228), (0x20000, 1232)):
        assert g.strike(crit=100, element=flag) == 125
        assert g.half(g.status + field) == (65 if flag == 0x20000 else 46)
        assert g.strike(element=flag) == 100
        assert g.half(g.status + field) == (50 if flag == 0x20000 else 36)
    assert g.strike(crit=100, element=8) == 125 and g.half(g.status + 1230) == 30
    g.before = reply(stun=15)
    g.put(g.status + 596, 0)
    assert g.strike(stun=10) == 100
    assert g.get(g.status + 596) == 2000
    assert g.half(g.status + 1234) == 25
    g.write(g.zone + 8, "B", 0)
    assert g.strike(stun=10) == 100
    assert not g.events[0].stun_head and g.half(g.status + 1234) == 0
    g.write(g.zone + 8, "B", 100)
    table = g.get(g.tune + 164)
    g.put(g.tune + 164, 0)
    assert g.strike() == 100 and not g.events[0].stun_head
    assert g.half(g.status + 1234) == 0
    g.put(g.tune + 164, table)
    g.put(g.status + 24072, 16)
    assert g.strike() == 100 and not g.events[0].stun_head
    assert g.half(g.status + 1234) == 0
    g.put(g.status + 24072, 0)
    print("Element, fire immunity, additive thunder, native critical replacement, status, stun and threat passed")


def settle(g):
    g.put(g.status + 880, 1000)
    g.write(g.status + 958, "HH", 1000, 1000)
    g.run(0x97DDC, g.target)
    return (1000 - g.get(g.status + 880), 1000 - g.half(g.status + 958),
            1000 - g.half(g.status + 960))


def parts(g):
    g.skills.clear()
    g.before = reply(stagger=1.30, part_break=1.4)
    g.strike(crit=100)
    assert not g.events[0].breakable
    assert settle(g) == (125, 163, 0)
    # A monster's own stagger coefficient applies to just the ordinary
    # hits, before GU rounds them. HP and the other hunter are unaffected.
    coefficient = g.alloc(4)
    g.stub(coefficient, lambda *_: g.cpu.reg_write(arm.UC_ARM_REG_S0, 0x3F000000))
    g.put(g.vt + 932, coefficient)
    g.strike(crit=100)
    assert settle(g) == (125, 81, 0)
    g.strike(crit=100)
    g.strike(owner=g.peer, append=True)
    assert settle(g) == (225, 131, 0)
    g.put(g.vt + 932, 0x6C214)
    data, rows, channels = g.alloc(192), g.alloc(12), g.alloc(4)
    g.put(g.target + 30192, data)
    g.put(data + 100, rows)
    g.put(data + 140, 2)
    g.write(rows, "8B", 0, 1, 1, 0, 0, 2, 3, 0)
    g.put(g.tune + 108, channels)
    g.put(channels, 0xFFFF00)
    g.cpu.hook_del(g.traps.pop(0x710F0))
    g.put(g.vt + 564, g.get(g.vt + 708))
    g.write(g.rows, "HHBB", 1000, 1, 0, 255)
    for stagger, cut, done in ((0, 0, False), (1, 1, False), (2, 0, False), (2, 1, True)):
        g.write(g.status + 956, "BB", stagger, cut)
        assert g.strike(cut=True) == 100
        assert g.events[0].breakable and g.events[0].broken == done
        actual = settle(g)
        assert actual == (100, 100 if stagger == 2 else 140, 0 if cut else 140), (actual, stagger, cut)
    g.write(g.status + 956, "BB", 0, 0)
    # A second hunter and the original positive crit share the batch.
    for first in (g.actor, g.peer):
        for i, actor in enumerate((first, g.peer if first == g.actor else g.actor)):
            g.strike(owner=actor, crit=100 if actor == g.actor else 0, cut=True, append=bool(i))
        actual = settle(g)
        assert actual == (225, 313, 275), actual
    g.strike(flags=0x2000000, cut=True)
    actual = settle(g)
    assert actual == (100, 140, 0), actual  # 178660 clears the native cut flag.
    g.strike(crit=100)
    g.put(g.actor + 10352, 1)
    assert settle(g) == (125, 125, 0)
    g.strike(crit=100)
    g.strike(owner=g.peer)  # GU reset without the intervening settlement
    assert settle(g) == (100, 100, 0)
    print("Ordinary and typed break stages, fixed parts, mixed batches, stagger-only bonus and reset passed")


def extras(g):
    g.before = reply(stun=15)
    g.after = reply(fixed=50, extra_thunder=120.)
    g.write(g.status + 904, "f", .8)
    g.put(g.status + 23926, 1000 << 16)
    # 100 * 0.8 + 50 * 0.8 + 120 * 0.5 * 0.8, with one original art credit.
    assert g.strike() == 168
    assert [e.amount for e in g.events] == [0, 80]
    assert settle(g)[0] == 168 and g.half(g.status + 23926) == 15
    g.write(g.zone + 6, "B", 0)
    assert g.strike() == 120
    g.write(g.zone + 6, "B", 50)
    # The non-controller still observes the original local hit. GU rejects
    # even a second direct 9D6F8 amount at 97DDC, without consuming KO.
    g.put(g.target + 29728, 0)
    assert g.strike() == 80 and [e.phase for e in g.events] == [0, 1]
    assert g.half(g.status + 1234) == 0
    assert g.run(0x9D6F8, g.target, 0, 50, 0) == 40
    assert g.half(g.status + 1160) == 120 and settle(g) == (0, 0, 0)
    g.put(g.target + 29728, 1)
    g.write(g.status + 904, "f", 1.)
    g.after = reply()
    print("Separate fixed and thunder damage, defense, single art credit, KO and non-owner rejection passed")


def blasts(g):
    table = g.alloc(32)
    g.put(g.tune + 184, table)
    g.write(table, "7H", 50, 300, 0, 0, 0, 50, 100)
    g.before = reply(blast_damage=1.2)
    for first, second, own in ((g.peer, g.actor, True), (g.actor, g.peer, False)):
        g.put(g.status + 23976, 50)
        g.strike(owner=first, element=0x20000)
        g.strike(owner=second, element=0x20000, append=True)
        assert g.half(g.status + 1232) == 60
        assert settle(g)[0] == (320 if own else 300)
        assert [h.amount for h in g.events if h.phase == 2] == ([120] if own else [])
        assert g.half(g.status + 23978) == 0 and g.half(table + 12) == 100
    # A later peer contact cannot steal the threshold. An early GU return
    # must discard the pending proc even when the same target is reused.
    for blocked in (True, False):
        g.put(g.status + 23976, (25 << 16) | 50)
        g.strike(element=0x20000)
        g.strike(owner=g.peer, element=0x20000, append=True)
        g.write(g.status + 23756, "B", int(blocked))
        assert settle(g)[0] == (0 if blocked else 320)
        assert [h.phase for h in g.events] == ([] if blocked else [2])
    g.bind(False)
    assert g.strike(crit=100, element=16) == 131 and not g.events
    print("Native blast ownership, late peer contact, blocked detonation and callback removal passed")


def peer_channels(g):
    # A GU player with no private equipment can control the monster. Only
    # the other slot has a frozen hit policy. Neither carrier has 148/149.
    g.bind_peer()
    old = g.hooks.copy()
    g.bind_peer()
    assert old == g.hooks
    g.before = reply(affinity=20, floor=135, physical=120, element=1.5, critical_status=1.3)
    assert g.strike(element=16, crit=100) == 131 and not g.events
    assert g.strike(owner=g.peer, roll=19, element=16) == 171
    assert [e.phase for e in g.events] == [0, 1]
    assert g.events[-1].positive and g.events[-1].slot == 1
    assert g.strike(owner=g.peer, roll=20, element=16) == 126
    g.put(g.status + 600, 0)
    assert g.strike(owner=g.peer, roll=20) == 120
    # 9E2BC caps this contact's native threat at 2000.
    assert g.get(g.status + 600) == 2000
    for flag, field in ((1, 1224), (2, 1226), (4, 1228), (0x20000, 1232)):
        g.strike(owner=g.peer, roll=19, element=flag)
        assert g.half(g.status + field) == 39
        g.strike(owner=g.peer, roll=20, element=flag)
        assert g.half(g.status + field) == 30
    # 177124 and 1772F4 exclude particular shell indices even with the skill.
    shell, setup = g.alloc(6000), g.alloc(64)
    g.put(shell, g.table)
    g.put(setup + 4, 42)
    g.put(setup + 12, g.peer)
    assert g.run(0x4A24F8, shell, setup)
    g.before = reply(critical_status=1.3, element=1.5)
    for ammo, expected in ((0, 39), (38, 30), (44, 30)):
        g.put(setup + 8, ammo)
        g.strike(owner=g.peer, shell=shell, flags=0x20001, crit=100, element=1)
        assert g.half(g.status + 1224) == expected
    for ammo, expected in ((0, 84), (9, 81)):
        g.put(setup + 8, ammo)
        actual = g.strike(owner=g.peer, shell=shell, flags=0x20001, crit=100, element=16)
        assert actual == expected, (ammo, actual)

    # No admittance by address alone. Stale equipment, slot or frozen
    # profile cannot alter a native result or invoke a local callback.
    g.before = reply(physical=200)
    ptr = g.get(g.peer + 5060) + 1292
    for address, stale in ((ptr, g.actor), (g.peer + 4177, 0), (g.peer + 4177, 4),
                           (g.get(0x1885B58) + 32, 0)):
        old = g.get(address)
        g.put(address, stale)
        assert g.strike(owner=g.peer) == 100 and not g.events
        g.put(address, old)
    g.bind_peer(False)
    assert g.strike(owner=g.peer) == 100 and not g.events
    print("Peer-only installation, remote critical eligibility, ammo exclusions and stale identity passed")


def peer_ownership(g):
    g.bind_peer()
    count = [0, 0]
    def chain(h):
        if h.phase == 0:
            return reply(stun=15)
        assert h.phase == 1
        count[h.slot] += 1
        return reply(fixed=50, extra_thunder=120) if count[h.slot] % 2 == 0 else reply()
    g.policy_fn = chain
    for i, owned in enumerate((0, 1, 1, 0, 1, 1), 1):
        g.put(g.target + 29728, owned)
        total = 210 if owned and i % 2 == 0 else 100
        assert g.strike(owner=g.peer) == total
        assert [h.amount for h in g.events] == [0, 100] and count == [0, i]
        assert g.half(g.status + 1234) == 15 * owned
        assert settle(g)[0] == total * owned
    g.policy_fn = None
    # Before the local hunter equips anything, a peer can be the one
    # responsible for a part bonus or the dose that detonates a blast.
    g.before = reply(stagger=1.3, part_break=1.4)
    g.write(g.rows, "HHBB", 1000, 1, 0, 255)
    g.strike(owner=g.actor)
    g.strike(owner=g.peer, crit=100, append=True)
    assert settle(g)[:2] == (225, 263)
    table = g.alloc(32)
    g.put(g.tune + 184, table)
    g.write(table, "7H", 50, 300, 0, 0, 0, 50, 100)
    g.before = reply(blast_damage=1.2)
    for owner in (g.peer, g.actor):
        g.put(g.status + 23976, (25 << 16) | 50)
        g.strike(owner=owner, element=0x20000)
        assert settle(g)[0] == (220 if owner == g.peer else 200)
        assert [e.slot for e in g.events if e.phase == 2] == ([1] if owner == g.peer else [])
    # Installation order must not duplicate hooks, borrow another slot's
    # action or project a local critical floor onto a remote hunter.
    g.bind(floor=140)
    g.before = reply(floor=135)
    assert g.strike(crit=100) == 140
    local_action = g.events[-1].attack
    assert g.strike(owner=g.peer, crit=100) == 135
    peer_action = g.events[-1].attack
    g.run(0x2F6458, g.peer, 16, 19)
    g.strike()
    assert g.events[-1].attack == local_action
    g.strike(owner=g.peer)
    assert g.events[-1].attack != peer_action
    print("Peer combos across controller changes, single-owner extra damage, KO, blast and slots passed")


def targeting(g):
    g.bind(False)
    s, m = g.status, g.target
    g.put(g.table + 136, g.get(g.vt + 708))
    for pc in (0x49240, 0x498F0, 0x2A702C, 0xC21C8):
        g.stub(pc, lambda *_: 0)
    g.write(s + 589, "B", 3)
    g.write(s + 596, "2I", 10000, 8000)
    g.write(s + 560, "BxBxB", 1, 2, 0)  # Already attacking hunter zero.
    g.write(g.actor + 64, "f", 10.)
    g.write(g.peer + 64, "f", 50.)
    args, query = g.alloc(12), g.alloc(4)
    cuts, calls, rolls, writes = [0, 0], [], [], []

    def weight(actor, slot, *_):
        assert actor == (g.actor, g.peer)[slot]
        calls.append(slot)
        return cuts[slot]

    g.stub(query, weight)
    g.stub(0x496F0, lambda *_: rolls.append(1) or 0)
    g.cpu.hook_add(UC_HOOK_MEM_WRITE, lambda *args: writes.append(args[2]),
                   begin=s + 560, end=s + 611)

    def choose(expected, observed=(), mode=0):
        calls.clear()
        writes.clear()
        g.write(args, "3I", 1, mode, 255)
        g.run(0xC5B14, m, args, args + 4, args + 8, 1)
        assert (g.get(args), g.get(args + 8)) == (1, expected), (mode, g.get(args + 8))
        assert calls == list(observed) and not writes, (calls, writes)

    choose(0)
    assert 0xC60D0 not in g.hooks
    g.run(g.api["weights"], g.peer, query, 0)
    assert 0xC60D0 in g.hooks and 0x9D6F8 not in g.hooks
    g.put(0xC60D4, 0xE7F000F0)
    choose(0, [0])
    cuts[0] = 50
    choose(1, [0])  # Active before dealing any damage.
    assert g.run(0xBC7C4, m, 0) == 10000 and g.run(0xBC7C4, m, 1) == 8000
    choose(0, mode=1)  # Nearest, independent of score.
    choose(1, mode=0x20)  # GU's -1 exclusion of the current target.
    g.put(s + 592, 9000)
    choose(0, [0])  # Raw admission threshold, no other candidate.
    g.put(s + 592, 0)
    g.put(s + 600, 5000)
    choose(1, [0])
    assert rolls == [1]  # GU still resolves ties.
    g.write(s + 596, "2I", 0x7FFFFFFF, 1_000_000_000)
    choose(0, [0])
    g.put(s + 600, 1_073_741_824)
    choose(1, [0])
    g.write(s + 596, "2I", 10000, 8000)
    assert g.strike() == 100 and g.get(s + 596) == 12000
    choose(1, [0])
    cuts[0] = 0
    choose(0, [0])  # Expiration does not need another hit.
    g.write(s + 596, "2I", 8000, 10000)
    cuts[1] = 50
    old = g.hooks.copy()
    g.run(g.api["weights"], g.peer, 0, query)
    assert old == g.hooks
    choose(0, [1])
    for address, invalid in ((g.peer + 4177, 0), (m + 29728, 0)):
        saved = g.get(address)
        g.put(address, invalid)
        choose(1)
        g.put(address, saved)
    g.run(g.api["weights"], g.peer, query, query)
    cuts[0] = 75
    choose(1, [0, 1])
    g.run(g.api["weights"], g.peer, 0, 0)
    choose(1)
    print("GU targeting: local and peer weights, native filters, ties, expiration and intact threat passed")


def verify(probe):
    targeting(Hunt(probe))
    g = Hunt(probe)
    contacts(g)
    channels(g)
    parts(g)
    extras(g)
    blasts(g)
    g = Hunt(probe)
    peer_channels(g)
    peer_ownership(g)


if __name__ == "__main__":
    if len(sys.argv) > 1:
        verify(Path(sys.argv[1]))
    else:
        with TemporaryDirectory() as tmp:
            verify(build(Path(tmp)))
