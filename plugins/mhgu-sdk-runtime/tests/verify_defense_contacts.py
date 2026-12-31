"""Replay GU 1.4 incoming attacks with the real defense module and synthetic hunters."""

import struct
from pathlib import Path
from tempfile import TemporaryDirectory

from gu_replay import MANAGER, StrictGame, arm, build_probe
from verify_equipment_registry import install_libc_stubs

RUNTIME = Path(__file__).resolve().parents[1]
ROOT = RUNTIME.parents[1]
PROBE = r'''#![no_std]
#![allow(dead_code)]
mod gu;

#[forge::entry]
fn start() {}

fn global(offset: u32) -> u32 { unsafe { gu::read(forge::mem::text_addr(), offset) } }

mod weapon {
    pub mod style {
        pub mod attack {
            pub unsafe extern "C" fn intersect_call() { unreachable!() }
        }
        pub struct Style { pub id: u32 }
        pub struct Entry { pub style: Style }
        impl Entry { pub fn extends_step(&self, _: u8) -> bool { false } }
        pub unsafe fn actor_entry(_: u32) -> Option<Entry> { None }
    }
}

mod modifiers {
use crate::gu;
use crate::gu::{inline, resume};
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use mhgu_sdk::equipment::modifiers::{Modifiers, defense::Params};
use mhgu_sdk::sync::Shared;
mod defense;
mod movement;

static OWNER: AtomicU32 = AtomicU32::new(0);
static PARAMS: Shared<Option<Modifiers>> = Shared::new(None);

fn with_actor<T>(actor: u32, get: impl FnOnce(&Modifiers) -> T) -> Option<T> {
    if actor == 0 || OWNER.load(Relaxed) != actor { return None; }
    PARAMS.with(|p| p.as_ref().map(get))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Scope { slot: u8, actor: u32, equipment: u32, peer_style: u16 }
impl Scope {
    fn current(actor: u32) -> Option<Self> {
        with_actor(actor, |_| Self { slot: 0, actor, equipment: unsafe { gu::read(actor, 5060) }, peer_style: 0 })
    }
}

fn peer_support(_: u32) -> Option<(Scope, mhgu_sdk::equipment::modifiers::Support)> { None }
fn has_ailment(_: u32) -> bool { false }
fn stamina_reduction(_: u32) -> u16 { 0 }
fn live_reactions(_: u32) -> mhgu_sdk::equipment::modifiers::defense::Reactions {
    Default::default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bubbles(actor: u32, active: bool) {
    defense::bubbles(actor, active);
}

#[unsafe(no_mangle)]
pub extern "C" fn sampled_bubbles(actor: u32, out: &mut [u32; 3]) {
    let flags = unsafe { (gu::read(actor, 10304), gu::read(actor, 10320)) };
    let (ailments, blights) = defense::group_bubbles(flags);
    *out = [ailments as u32, (ailments >> 32) as u32, blights];
}

#[unsafe(no_mangle)]
pub extern "C" fn movement_bonus() {
    use mhgu_sdk::equipment::modifiers::movement::{Sample, Adjustment};
    extern "C" fn update(_: &Sample) -> Adjustment {
        Adjustment { evade_frames: 3, fixed_cost_cut: 30, ..Adjustment::default() }
    }
    PARAMS.with(|p| p.as_mut().unwrap().movement.update = Some(update));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn count_overlaps(manager: u32, actor: u32) -> u32 {
    use mhgu_sdk::combat::collision::attack::AttackScene;
    let mut count = 0;
    let scene = unsafe { AttackScene::from_raw(manager, actor) }.unwrap();
    scene.visit_body_hits(|_, _| count += 1);
    count
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bind(actor: u32, callbacks: u32, protection: u8) {
    let previous = OWNER.swap(actor, Relaxed);
    if previous != 0 { defense::leave(previous); }
    movement::reset();
    if actor == 0 { return; }
    let mut p = Params { protection_cut: protection, ..Params::default() };
    if callbacks != 0 {
        unsafe {
            p.before_hit = gu::read(callbacks, 0);
            p.on_damage = gu::read(callbacks, 4);
            p.immunity = gu::read(callbacks, 8);
            p.on_reaction = gu::read(callbacks, 12);
            p.on_evade = gu::read(callbacks, 16);
        }
    }
    PARAMS.with(|slot| *slot = Some(Modifiers { defense: p, ..Modifiers::default() }));
    static INSTALLED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    if p != Params::default() && !INSTALLED.swap(true, Relaxed) {
        defense::reactions::install(forge::mem::text_addr());
        defense::install(forge::mem::text_addr());
        movement::install(forge::mem::text_addr());
    }
    defense::enter(actor);
    defense::tick(actor);
}
}
'''


def build(directory):
    modifiers = RUNTIME / "src/weapon/projection/modifiers"
    (directory / "gu.rs").symlink_to(RUNTIME / "src/gu.rs")
    (directory / "modifiers").symlink_to(modifiers)
    return build_probe(directory, "defense-contacts-probe", PROBE)


class Hunt(StrictGame):
    grid_hooks = StrictGame.grid_hooks | {
        0x2F1918, 0x2F2874, 0x2F22E8, 0x2F331C, 0x2F2FA0,
        0x283090, 0x2DF834, 0x2A6844, 0x2A3E50,
    }
    inline_hooks = StrictGame.inline_hooks | grid_hooks

    def __init__(self, probe):
        super().__init__((ROOT / "research/mhgu/main.elf").read_bytes())
        install_libc_stubs(self)
        self.api = self.load(probe, 0x6000000)
        for name in ("forge_onLoad", "forge_onInit"):
            self.run(self.api[name], MANAGER)
        self.actor, self.other = self.alloc(16000), self.alloc(16000)
        self.table = self.alloc(2400)
        self.events, self.skills = [], set()
        self.roll, self.cut, self.ignore, self.immunity, self.style = 1, 0, 0, 0, 0
        self.put(0x18581C8, self.alloc(128))
        self.put(0x1885B58, self.alloc(128))
        self.put(0x1857830, self.alloc(10500))
        noop = self.callback(lambda *_: 0)
        for i in range(0, 2400, 4):
            self.put(self.table + i, noop)
        self.put(self.table + 1264, 0x2A451C)
        self.put(self.table + 136, self.callback(lambda *_: 1))
        self.put(self.table + 176, 0x2A680C)
        self.put(self.table + 360, self.callback(lambda *_: self.style))
        self.put(self.table + 1416, 0x2F4A2C)
        self.put(self.table + 1424, 0x2F4B20)
        for actor in (self.actor, self.other):
            self.put(actor, self.table)
            self.put(actor + 5060, self.alloc(1500))
            self.put(actor + 5068, 1)
            self.put(actor + 9776, actor)
        # GU keeps its actual damage, ailment, survival, guard and reaction code.
        # Substitute only unrelated scene, inventory, skill and animation services.
        for entry in (0x3A5ED0, 0x300190, 0x6A160, 0x48D4CC, 0x2864D4, 0x2864E0,
                      0x19928, 0x19C21C, 0x281998, 0x282FD8, 0x2A25A8, 0x2C17F8,
                      0x2A6760, 0x2A6710, 0x2826F4, 0x40B10, 0x40B50, 0x7E11C,
                      0xDF814, 0xDD4C4, 0x17260C, 0x258FFC, 0x5CEB4, 0x17B9C4,
                      0x13EFDE8, 0x13EFDF4, 0x278CE8, 0x227B3C, 0x2AD288, 0xE6890):
            self.stub(entry, lambda *_: 0)
        self.stub(0x2864C4, lambda actor, skill, *_: int(skill in self.skills))
        self.stub(0x27C8F8, lambda *_: self.roll)
        self.stub(0x282828, lambda *_: self.cpu.reg_write(arm.UC_ARM_REG_S0, 0x41400000))
        self.stub(0x276748, lambda manager, slot, *_: self.actor if slot == 0 else 0)
        self.stub(0x2831E0, self.transition)
        self.stub(0x950BCC, lambda *_: 1)
        self.monster, self.status = self.alloc(48000), self.alloc(25000)
        roster = self.alloc(10000)
        self.put(0x1851FE0, roster)
        self.put(roster + 28, self.monster)
        self.put(self.monster + 5160, self.status)
        self.write(self.monster + 46585, "B", 1)
        self.write(self.monster + 30290, "B", 1)
        self.put(self.monster + 46576, 57)
        self.put(self.status + 416, 1)
        self.put(self.status + 880, 700)
        self.write(self.status + 438, "H", 123)
        self.write(self.status + 23744, "B", 6)
        self.callbacks = self.alloc(20)
        self.write(self.callbacks, "5I", self.callback(self.before),
                   self.callback(lambda a, n, *_: self.events.append(("hp", a, n))),
                   self.callback(lambda *_: self.immunity),
                   self.callback(lambda a, k, *_: self.events.append(("reaction", a, k))),
                   self.callback(lambda a, pair, rev, _: self.events.append(
                       ("evade", a, pair & 65535, pair >> 16, rev & 255))))

    def write(self, address, fmt, *args):
        self.cpu.mem_write(address, struct.pack("<" + fmt, *args))

    def callback(self, fn):
        p = self.alloc(4)
        self.stub(p, fn)
        return p

    def transition(self, actor, group, slot, _):
        self.write(actor + 9478, "H2xH", group, slot)
        self.put(actor + 4, 0)

    def before(self, actor, p, *_):
        self.events.append(("before", actor, self.get(p), self.get(p + 4) & 255))
        self.write(p + 5, "BB", self.cut, self.ignore)

    def strike(self, kind=1, damage=40, power=10, *, actor=None, source=2, hp=100, fields=()):
        a = actor or self.actor
        self.events.clear()
        self.write(a + 5078, "3H", hp, 150, 150)
        self.transition(a, 1, 6 if self.style == 3 else 0, 0)
        self.cpu.mem_write(a + 12768, bytes(128))
        self.put(a + 12768, 1)
        self.write(a + 12822, "BB2xHh", kind, power, 123, damage)
        self.write(a + 12886, "B", source)
        for offset, value in fields:
            self.write(a + offset, "H", value)
        self.cpu.reg_write(arm.UC_ARM_REG_R4, a)
        self.run(0x29BD9C, until=0x29BDA4)
        return hp - self.half(a + 5078), self.half(a + 9482) if self.half(a + 9478) == 64 else None


def verify_bubbles(g):
    a, bind, bubbles = g.actor, g.api["bind"], g.api["bubbles"]
    g.put(g.table + 432, 0x269338)
    g.put(g.table + 436, 0x26935C)
    g.write(a + 5078, "3H", 100, 150, 150)
    g.write(g.other + 5078, "H", 100)
    g.write(a + 28, "f", 2.)
    g.put(a + 10320, 4)
    g.run(bubbles, a, 1)
    assert g.get(a + 10596) == 0
    g.run(bind, a, 0, 0)
    g.run(bubbles, g.other, 1)
    assert g.get(g.other + 10596) == 0 and 0x29D2C0 not in g.hooks

    def native_bonuses():
        evade = g.run(0x2A69DC, a)
        g.write(a + 5088, "2f", 900., 900.)
        g.cpu.reg_write(arm.UC_ARM_REG_S0, 0xC2C80000)  # -100
        g.run(0x2A5EBC, a, 0)
        return evade, 900 - struct.unpack("<f", g.cpu.mem_read(a + 5088, 4))[0]

    def advance(dt=2., actor=a, rate=1.):
        g.write(actor + 28, "f", dt)
        g.cpu.reg_write(arm.UC_ARM_REG_R4, actor)
        g.cpu.reg_write(arm.UC_ARM_REG_S16, struct.unpack("<I", struct.pack("<f", rate))[0])
        g.run(0x29D2C0, until=0x29D2D4)
        g.run(0x29EDF4, actor)

    assert native_bonuses() == (0, 100)
    g.run(bubbles, a, 1)
    held = g.get(a + 10596)
    assert held and g.get(a + 10320) == 0x4004
    assert 0x29D2C0 in g.hooks
    g.put(0x29D2C4, 0xE7F000F0)  # Both displaced instructions must be replayed.
    g.write(g.other + 10596, "f", 1.)
    advance(actor=g.other)
    assert not g.get(g.other + 10596)
    g.run(bubbles, g.other, 0)
    g.put(a + 10320, 4)
    advance()
    assert g.get(a + 10596) == held and g.get(a + 10320) == 0x4004
    assert native_bonuses() == (0, 100)
    # Both GU visual controllers must select their ordinary light bubble.
    visual, parent, effects = g.alloc(6000), g.alloc(16), []
    g.put(visual, g.table)
    g.put(visual + 4972, parent)
    g.put(parent + 12, a)
    g.put(a + 12, 1)
    g.put(g.table + 344, g.callback(lambda _, group, slot, p: effects.append((group, slot))))
    g.run(0x44D260, visual, until=0x44D3FC)
    g.run(0x4590D8, visual, until=0x4592C4)
    assert effects == [(12, 6), (14, 83)], effects
    # Positive control. GU skill 167 would independently grant both bonuses.
    g.skills.add(167)
    assert native_bonuses() == (1, 75)
    g.run(bubbles, a, 0)
    g.run(bubbles, a, 1)
    assert g.get(a + 10596) == 0 and g.get(a + 10320) == 4
    g.skills.clear()

    def enemy(colour):
        field = a + 12880 + 2 * colour
        g.write(field, "H", 1)
        g.run(0x2F38F8, a)
        g.write(field, "H", 0)

    sample = g.alloc(12)

    def observed():
        g.run(g.api["sampled_bubbles"], a, sample)
        return bytes(g.cpu.mem_read(sample, 12))

    for colour in range(3):
        enemy(colour)
        advance()
        native = observed()
        timer = g.get(a + 10596)
        g.run(bubbles, a, 1)
        g.run(bubbles, a, 0)
        assert timer and g.get(a + 10596) == timer and g.get(a + 10592) == colour
        assert g.get(a + 10320) == 4 | (0x4000 << colour)
        # Let GU own the colour and clock up to its last step. No sample
        # between the two sources may report a cure to the condition policy.
        g.write(a + 10596, "f", 40.)
        g.run(bubbles, a, 1)
        advance(78., rate=.5)
        assert g.get(a + 10596) == 0x3F800000 and g.get(a + 10592) == colour
        assert g.get(a + 10320) == 4 | (0x4000 << colour)
        advance(2. if colour else 3., rate=.5)
        assert g.get(a + 10596) == held and g.get(a + 10592) == 0
        assert g.get(a + 10320) == 0x4004 and observed() == native
        g.run(bubbles, a, 0)
        advance()
        assert not g.get(a + 10596) and g.get(a + 10320) == 4
        g.run(bubbles, a, 1)
        enemy(colour)
        assert g.get(a + 10560) == 1 and g.get(a + 10596) == 0
        # End the request on either side of GU's status word rebuild.
        if colour == 1:
            g.run(bubbles, a, 0)
            assert observed() == native
        advance()
        assert g.get(a + 10592) == colour and observed() == native
        heavy = bytes(g.cpu.mem_read(a + 10560, 44))
        g.run(bubbles, a, 0)
        g.run(bubbles, a, 1)
        assert g.cpu.mem_read(a + 10560, 44) == heavy
        g.run(0x2F53CC, a, 0)
        advance()
        assert observed() != native
    g.transition(a, 64, 140, 0)
    g.run(bubbles, a, 1)
    assert g.get(a + 10596) == 0
    g.transition(a, 1, 0, 0)
    for address, bits in ((10304, 0x200000), (10308, 2), (10308, 4), (10320, 0x10000)):
        old = g.get(a + address)
        g.put(a + address, old | bits)
        g.run(bubbles, a, 1)
        assert not g.get(a + 10596) and g.get(a + address) == old | bits
        g.put(a + address, old)
    # Immunity to heavy bubbles lets a new native light timer replace ours.
    g.run(bubbles, a, 1)
    g.skills.add(15)
    enemy(0)
    advance()
    g.skills.clear()
    g.run(bubbles, a, 0)
    assert g.get(a + 10596) not in (0, held) and g.get(a + 10320) == 0x4004
    g.put(a + 10596, 0)
    advance()
    g.run(bind, a, g.callbacks, 0)
    for kind, reaction in ((1, 1), (37, 16)):
        g.run(bubbles, a, 1)
        assert g.get(a + 10596) == held
        g.ignore, g.immunity = 1, 16
        g.strike(kind, 0 if kind == 37 else 10)
        assert g.get(a + 10596) == held and not any(e[0] == "reaction" for e in g.events)
        g.ignore, g.immunity = 0, 0
        g.strike(kind, 0 if kind == 37 else 10)
        assert g.events[-1] == ("reaction", a, reaction)
        # GU clears the timer before the provider withdraws the request.
        advance()
        assert not g.get(a + 10596) and g.get(a + 10320) == 4
        g.run(bubbles, a, 0)
        assert not g.get(a + 10596) and g.get(a + 10320) == 4
        enemy(2)
        advance()
        g.write(a + 10596, "f", 1.)
        g.run(bubbles, a, 1)
        g.strike(kind, 0 if kind == 37 else 10)
        assert g.events[-1] == ("reaction", a, reaction)
        advance()
        assert not g.get(a + 10596) and g.get(a + 10320) == 4
        g.run(bubbles, a, 0)
    g.run(bubbles, a, 1)
    # A movement callback supplies the only bonus on a normal roll.
    g.stub(0x66F5C, lambda *_: 0)
    g.run(g.api["movement_bonus"])
    g.transition(a, 1, 6, 0)
    g.run(0x2A6844, a, 0)
    assert g.get(a + 10596) == held and g.get(a + 10320) == 0x4004
    assert struct.unpack("<f", g.cpu.mem_read(a + 11072, 4))[0] == 12 + 3
    assert native_bonuses() == (0, 70)
    g.run(bind, 0, 0, 0)
    assert not g.get(a + 10596) and g.get(a + 10320) == 4
    print("Light bubble state, native visual selection, bonuses, heavy upgrades and cleanup passed")


def verify_hits(g):
    a = g.actor
    bind = g.api["bind"]
    g.run(bind, a, 0, 0)
    assert not {0x29BD9C, 0x2EE508, 0x16B3D0, 0x16B510} & g.hooks.keys()
    assert g.strike() == (40, 0) and not g.events
    g.run(bind, a, g.callbacks, 0)
    assert 0x2EE508 not in g.hooks
    for site in (0x29BD9C, 0x2F0CF4, 0x2F0FF4, 0x16B3D0, 0x16B510, 0x2EECB8):
        assert site in g.hooks
        g.put(site + 4, 0xE7F000F0)
    assert g.strike() == (40, 0)
    assert g.events == [("before", a, 40, 1), ("hp", a, 40), ("reaction", a, 1)], g.events
    g.cut, g.ignore = 35, 3
    assert g.strike() == (26, None) and g.events[-1] == ("hp", a, 26)
    assert g.strike(power=11) == (26, None)
    assert g.strike(2) == (26, 25) and g.events[-1] == ("reaction", a, 4)
    assert g.strike(actor=g.other) == (40, 0) and not g.events
    assert g.strike(source=1) == (26, None) and g.events[0][-1] == 0
    g.ignore = 7
    for kind, power in [(2, 10), (2, 40), (3, 10), (24, 10), (31, 10), (49, 10)]:
        assert g.strike(kind, power=power) == (26, None), (kind, g.events)
    g.skills.add(208)
    g.roll = 0
    assert g.strike(damage=41) == (26, None) and g.events[0][2] == 28
    g.cut = 15
    assert g.strike(damage=41) == (28, None)
    g.skills.clear()
    g.run(bind, a, g.callbacks, 50)
    g.cut = 35
    assert g.strike() == (20, None) and g.events[0][2] == 20
    g.roll = 1
    assert g.strike() == (26, None)
    g.cut = 100
    assert g.strike(damage=5, fields=[(12830, 15)]) == (0, None)
    assert g.events == [("before", a, 5, 1)] and g.half(a + 10380) == 15
    assert g.strike(damage=5, fields=[(12836, 20)])[0] == 0 and g.get(a + 10412) == 20
    assert g.events[-1] == ("reaction", a, 8), g.events
    g.put(a + 10412, 0)
    assert g.strike(damage=5, fields=[(12840, 20)])[0] == 0 and g.get(a + 10404) == 20
    g.put(a + 10404, 0)
    assert g.strike(2, 5, fields=[(12838, 50)]) == (0, 25) and g.get(a + 10392) == 50
    g.put(a + 10392, 0)
    for kind, slot in ((11, 0), (12, 6), (71, 7)):
        assert g.strike(kind, 5)[0] == 0
        assert (g.half(a + 9478), g.half(a + 9482)) == (128, slot)
        assert g.events[-1] == ("reaction", a, 8)
    for kind in (21, 22, 48, 56, 60, 61, 62):
        g.cpu.mem_write(a + 10532, bytes(176))
        assert g.strike(kind, 5)[0] == 0 and g.run(0x2A98AC, a)
        assert g.events[-1] == ("reaction", a, 8)
    g.cpu.mem_write(a + 10532, bytes(176))
    assert g.strike(2, 5, fields=[(10464, 20)]) == (30, None)
    assert g.events == [("before", a, 5, 1)]  # Existing blast was not a direct hit.
    g.cut, g.ignore = 35, 3
    assert g.strike(2, fields=[(10464, 20)]) == (56, 25)
    assert g.events == [("before", a, 40, 1), ("hp", a, 26), ("reaction", a, 4)]
    g.put(a + 9488, 16)
    g.write(a + 5088, "f", 900)
    assert g.strike(2, power=45) == (6, None)
    assert g.events == [("before", a, 10, 1), ("hp", a, 6)]
    native = g.get(g.table + 432)
    g.put(g.table + 432, g.callback(lambda actor, unused, low, high: int(high == 64)))
    g.cut = 100
    assert g.strike(2, power=45) == (0, None)
    assert g.events == [("before", a, 5, 1)]
    g.put(g.table + 432, native)
    assert g.strike(2, power=9) == (0, None) and not g.events
    g.put(a + 9488, 0)
    assert g.strike(1, fields=[(12891, 32)]) == (40, 0)
    assert g.events == [("hp", a, 40), ("reaction", a, 1)]
    g.cut, g.ignore = 0, 0
    assert g.strike(power=11) == (40, 2) and g.events[-1] == ("reaction", a, 2)
    g.skills.add(192)
    assert g.strike(damage=120)[0] == 99 and ("hp", a, 99) in g.events
    g.skills.clear()
    assert g.strike(damage=120)[0] == 100 and ("hp", a, 100) in g.events
    g.events.clear()
    g.write(a + 5078, "H", 100)
    g.run(0x2F0C9C, a, (-7) & 0xFFFFFFFF, g.alloc(4), 0)
    assert g.half(a + 5078) == 93 and not g.events
    for kind, slot in ((4, 2), (5, 16), (6, 17), (7, 18), (37, 80), (47, 15)):
        g.immunity = 0
        assert g.strike(kind, 0) == (0, slot)
        assert g.events == ([("reaction", a, 16)] if kind >= 37 else [])
        g.immunity = 32 if kind >= 37 else 16
        assert g.strike(kind, 0) == (0, slot)
        g.immunity = 16 if kind >= 37 else 32
        assert g.strike(kind, 0) == (0, None) and not g.events
        assert g.strike(kind, 0, actor=g.other) == (0, slot)
    assert g.strike(19, 0) == (0, 22) and not g.events
    print("Direct hits, protection, immunity, ailments and reaction isolation passed")


def verify_evades(g):
    a, manager = g.actor, g.get(0x1857830)
    evade = ("evade", a, 57, 123, 6)
    hit, hts, methods, group, rows = (g.alloc(n) for n in (256, 128, 80, 16, 8))
    g.put(manager + 8224, hit)
    g.put(manager + 10288, 1)
    g.put(hit + 132, hts)
    g.put(hts, methods)
    g.put(methods + 68, g.callback(lambda *_, shape_group=group: shape_group))
    g.write(group + 4, "2I", 1, rows)
    g.put(rows, g.alloc(8))
    g.write(hit + 5, "4B", 1, 0, 0, 1)
    g.write(hit + 12, "IB", g.monster, 1)
    g.write(hit + 52, "HHhB", 77, 0, 40, 1)
    g.write(hit + 96, "f", 20)
    g.write(hit + 109, "B", 2)
    g.write(manager + 28, "B3x7f", 2, 3, 0, -3, 0, 0, 3, 0)
    g.write(a + 5078, "H", 100)
    g.put(a + 12768, 0)
    g.put(a + 12896, 0)
    g.events.clear()
    accepted = []
    g.stub(0x16BB38, lambda _, contact, actor, unused: accepted.append((contact, actor)))

    def start(group=1, slot=6):
        g.run(0x283090, a, group, slot, 0x40 if group == 0x4000 else 0)
        if group == 16 and slot >= 0x8000:
            g.run(0x2DF834, a, 2)
        else:
            g.run(0x2A6844, a, 0)

    def scan(distance=0, window=4, shape=1):
        g.write(a + 11072, "f", window)
        g.write(manager + 8240, "B3x7f", shape, 2, distance, -1, 0, distance, 1, 0)
        g.run(0x16B15C, manager)

    start()
    scan(window=0)
    assert accepted == [(hit, a)] and not g.events
    for group, slot in ((0x4000, 1), (32, 3), (16, 4)):
        start(group, slot)
        scan()  # A live timer alone is not an evasive action.
        assert not g.events
    start()
    scan(distance=30)
    assert g.run(g.api["count_overlaps"], manager, a) == 0
    for addr, fmt, value, original in (
        (a + 10058, "B", 1, 0), (a + 9488, "I", 16, 0), (a + 12778, "H", 77, 0),
        (hit + 7, "B", 2, 0), (hit + 58, "B", 37, 1), (hit + 50, "B", 128, 0),
        (hit + 96, "f", 0, 20), (g.monster + 46576, "H", 0x1001, 57),
        (g.status + 880, "I", 0, 700), (g.monster + 4180, "B", 1, 0),
    ):
        g.write(addr, fmt, value)
        scan()
        assert not g.events, (hex(addr), g.events)
        g.write(addr, fmt, original)
    # GU permits the sentinel serial on multiple contacts. An overlapping
    # small monster must not count as the distant large monster's attack.
    second, small = g.alloc(256), g.alloc(48000)
    g.cpu.mem_write(small, bytes(g.cpu.mem_read(g.monster, 48000)))
    g.put(small + 46576, 0x1001)
    g.put(g.get(0x1851FE0) + 32, small)
    g.write(hit + 52, "H", 65535)
    g.cpu.mem_write(second, bytes(g.cpu.mem_read(hit, 256)))
    g.put(second + 12, small)
    g.put(second + 28, 1)
    g.put(hit + 44, second)
    g.put(manager + 10288, 2)
    g.write(manager + 8272, "B3x7f", 1, 2, 0, -1, 0, 0, 1, 0)
    scan(distance=30)
    assert not g.events and g.run(g.api["count_overlaps"], manager, a) == 1
    scan()
    scan()
    assert g.run(g.api["count_overlaps"], manager, a) == 2
    g.put(hit + 44, 0)
    assert g.events == [evade] and accepted == [(hit, a)], (g.events, accepted)
    g.write(hit + 52, "H", 78)
    scan()
    assert g.events == [evade]
    # A projectile uses its monster root. A hunter-owned shell is ineligible.
    g.write(hit + 12, "IB", g.alloc(32), 4)
    g.put(hit + 112, g.monster)
    start()
    scan()
    assert g.events == [evade]
    g.write(hit + 110, "B", 1)
    scan(shape=2)
    start(1, 166)  # Aerial
    scan(shape=3)
    g.run(0x2A6844, a, 1)
    scan()
    assert g.events == [evade] * 3, g.events
    start(16, 0x8001)  # registered style
    scan()
    start(1, 64)  # step
    scan()
    assert g.events == [evade] * 5, g.events

    # Give GU 2EDD2C an action 71 command in frames 5..10. Execute 281474's
    # actual window test, the speculative effect query and the committed path.
    g.style = 3
    table, entries, entry, resource = (g.alloc(n) for n in (24, 4, 24, 124))
    g.write(table, "6I", 0, 0, 1, 1, 0, entries)
    g.put(entries, entry)
    g.write(entry, "3I3f", 0, 1, resource, 0, 5, 10)
    g.write(resource + 100, "4H4I", 1, 171, 0, 0, 71, 0, 0, 0)
    g.put(a + 9384, table)
    g.write(a + 1284, "f", 100)
    start()
    g.write(a + 5328, "f", 4)
    g.strike()
    assert evade not in g.events and ("hp", a, 40) in g.events
    g.write(a + 5328, "f", 5)
    g.events.clear()
    assert g.run(0x2EDD2C, a, 71, 1, 0) == 1 and not g.events
    g.strike()
    assert g.events == [evade] and g.half(a + 9482) == 171, g.events
    g.strike()
    assert not g.events
    start()
    g.strike(37, 0)
    assert not g.events
    g.strike(source=1)
    assert not g.events
    g.strike()
    assert g.events == [evade]
    g.run(g.api["bind"], 0, 0, 0)
    g.style = 0
    assert g.strike() == (40, 0) and not g.events
    g.put(a + 12768, 0)
    start()
    scan()
    assert not g.events
    print("Native collision, action deduplication, projectile owners, Adept and detach passed")


if __name__ == "__main__":
    with TemporaryDirectory() as directory:
        probe = build(Path(directory))
        verify_bubbles(Hunt(probe))
        hunt = Hunt(probe)
        verify_hits(hunt)
        verify_evades(hunt)
