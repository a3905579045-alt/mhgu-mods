"""Run GU 1.4 movement hooks with an isolated ARM32 client and synthetic hunters."""

import struct
from math import isclose
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import NamedTuple

from gu_replay import MANAGER, SDK_NRO, STACK, StrictGame, arm, build_probe
from verify_equipment_registry import find_service, install_libc_stubs

RUNTIME = Path(__file__).resolve().parents[1]
ROOT = RUNTIME.parents[1]
VTABLE = 0x1749A88
HOOKS = {0x283090, 0x2DF834, 0x2A6844, 0x2A3E50, 0x2A6080, 0x2A5B3C, 0x29C03C}
PROBE = r'''#![no_std]
mod gu;

#[forge::entry]
fn start() {
    use mhgu_sdk::weapon::style::{action, skills};
    extern "C" fn steps(_: u32, _: &action::Actions) -> bool { false }
    extern "C" fn guards(_: u32) -> bool { false }
    static SKILLS: skills::Service = skills::Service {
        modifiers: projection::modifiers::style_modifiers,
        bind_steps: steps,
        observe_guards: guards,
    };
    unsafe { skills::publish(&SKILLS) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn can_spend(actor: u32, evade: bool) -> bool {
    use mhgu_sdk::weapon::style::movement;
    if evade {
        unsafe { movement::has_evade_stamina(actor, 150.) }
    } else {
        unsafe { movement::has_fixed_stamina(actor, 150.) }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn spend(actor: u32, evade: bool, waiver: u32) {
    use mhgu_sdk::weapon::style::movement;
    if evade {
        unsafe { movement::spend_evade_stamina(actor, 150., waiver as f32) };
    } else {
        unsafe { movement::spend_stamina(actor, 150., waiver as f32) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn record(actor: u32, kind: u32) {
    use mhgu_sdk::weapon::style::movement::{self, DrawnEvade};
    unsafe {
        match kind {
            1 => movement::record_airborne_evade(actor, DrawnEvade::Step),
            2 => movement::record_drawn_evade(actor, DrawnEvade::DemonStep),
            _ => movement::record_drawn_evade(actor, DrawnEvade::Step),
        }
    }
}

mod weapon {
    pub mod style {
        pub struct Style { pub id: u32 }
        pub struct Entry { pub style: Style }
        impl Entry { pub fn extends_step(&self, _: u8) -> bool { false } }
        pub unsafe fn actor_entry(_: u32) -> Option<Entry> { None }
    }
}

mod projection {
    fn global(offset: u32) -> u32 { unsafe { crate::gu::read(forge::mem::text_addr(), offset) } }
    pub mod modifiers {
        use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
        use mhgu_sdk::{equipment::modifiers::Modifiers, sync::Shared};
        use crate::gu::read;
        mod movement;

        static OWNER: AtomicU32 = AtomicU32::new(0);
        static PARAMS: Shared<Option<Modifiers>> = Shared::new(None);
        #[derive(Clone, Copy, PartialEq, Eq)]
        struct Scope { actor: u32, equipment: u32, faints: u32, slot: u8, peer_style: u16 }
        impl Scope {
            fn current(actor: u32) -> Option<Self> {
                if actor == 0 || OWNER.load(Relaxed) != actor { return None; }
                unsafe {
                    Some(Self { actor, equipment: read(actor, 5060), faints: read(actor, 10352), slot: 0, peer_style: 0 })
                }
            }
        }
        fn with_actor<T>(actor: u32, get: impl FnOnce(&Modifiers) -> T) -> Option<T> {
            Scope::current(actor)?;
            PARAMS.with(|slot| slot.as_ref().map(get))
        }
        fn peer_support(_: u32) -> Option<(Scope, mhgu_sdk::equipment::modifiers::Support)> { None }
        fn stamina_reduction(_: u32) -> u16 { 0 }
        fn has_ailment(actor: u32) -> bool { unsafe { read::<u32>(actor, 10320) != 0 } }
        #[unsafe(no_mangle)]
        pub extern "C" fn bind(actor: u32, callback: u32, defense: u32, base: u32) {
            movement::reset();
            OWNER.store(actor, Relaxed);
            let mut m = Modifiers::default();
            m.movement.update = unsafe { core::mem::transmute(callback) };
            m.defense.on_evade = unsafe { core::mem::transmute(defense) };
            m.movement.fixed_cost_cut = base as u8;
            m.movement.evade_frames = (base >> 8) as u8;
            m.movement.hunger_interval = (base >> 16) as u8;
            PARAMS.with(|p| *p = Some(m));
            static INSTALLED: AtomicBool = AtomicBool::new(false);
            if (m.movement != Default::default() || m.defense.on_evade.is_some())
                && !INSTALLED.swap(true, Relaxed) {
                movement::install(forge::mem::text_addr());
            }
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn tick(actor: u32) { movement::tick(actor); }
        pub(crate) use movement::style_modifiers;
        #[unsafe(no_mangle)]
        pub extern "C" fn attempt(actor: u32) -> u32 {
            movement::evade_id(actor).unwrap_or(u32::MAX)
        }
        use crate::gu::inline;
    }
}
'''


def build(directory):
    src = RUNTIME / "src/weapon/projection/modifiers"
    (directory / "gu.rs").symlink_to(RUNTIME / "src/gu.rs")
    (directory / "projection").mkdir()
    (directory / "projection/modifiers").symlink_to(src)
    return build_probe(directory, "movement-events-probe", PROBE)


class Sample(NamedTuple):
    actor: int
    elapsed: float
    style: int
    drawn: bool
    moving: bool
    evading: bool
    sheathing: bool
    evade: int
    evade_drawn: bool
    art: int
    spent: float
    engaged: bool


class Hunt(StrictGame):
    grid_hooks = StrictGame.grid_hooks | HOOKS
    inline_hooks = StrictGame.inline_hooks | grid_hooks

    def __init__(self, image, probe):
        super().__init__(image)
        install_libc_stubs(self)
        self.api = self.load(probe, 0x6000000)
        for name in ("forge_onLoad", "forge_onInit"):
            self.run(self.api[name], MANAGER)
        self.style_params = self.get(find_service(self, b"mhgu::StyleSkillsV1", b"SSK1"))
        self.actor, self.other = self.alloc(18000), self.alloc(18000)
        self.eq = self.alloc(1600)
        self.callback = self.alloc(4)
        self.samples = []
        self.reply = bytes(5)
        self.engaged, self.climate = False, 0
        self.skills = set()
        self.clips = []
        self.put(0x1851FE0, self.alloc(128))
        for actor in (self.actor, self.other):
            self.put(actor, VTABLE)
            self.put(actor + 5060, self.eq)
            self.put(actor + 5068, 1)
            self.put(actor + 5078, 100 | (100 << 16))
            self.write(actor + 28, "f", 1)
            self.write(actor + 5088, "ff", 600, 900)
        self.stub(self.callback, self.update)
        self.stub(0x66F5C, lambda *_: self.engaged)
        self.stub(0x2864C4, lambda _, skill, *__: skill in self.skills)
        self.stub(0x2864D4, lambda *_: 0)
        self.stub(0x282828, lambda _, row, *__: self.s0(
            {30: 12, 31: 34, 33: 18, 34: 22, 117: 8, 119: 14}.get(row, 8)))
        self.stub(0x281998, lambda _, clip, *__: self.clips.append(clip))
        self.stub(0x27C8F8, lambda *_: 123)
        self.stub(self.get(VTABLE + 428), lambda *_: self.climate)
        for addr in (0xE6890, 0x2E9B7C, 0x2ACF90, 0x950BCC,
                     self.get(VTABLE + 528), self.get(VTABLE + 984)):
            self.stub(addr, lambda *_: 0)

    def update(self, dest, sample, *_):
        self.samples.append(Sample(*struct.unpack("<IfH????B?B3xf?", self.cpu.mem_read(sample, 25))))
        self.cpu.mem_write(dest, self.reply)
        return dest

    def write(self, addr, fmt, *args):
        self.cpu.mem_write(addr, struct.pack("<" + fmt, *args))

    def number(self, offset):
        return struct.unpack("<f", self.cpu.mem_read(self.actor + offset, 4))[0]

    def s0(self, value):
        self.cpu.reg_write(arm.UC_ARM_REG_S0, struct.unpack("<I", struct.pack("<f", value))[0])

    def change(self, group, slot, flags=0):
        self.run(0x283090, self.actor, group, slot, flags)

    def tick(self):
        self.run(self.api["tick"], self.actor)

    def attempt(self):
        return self.run(self.api["attempt"], self.actor)


def verify_order(g):
    # GU 2DF834 can enable skill 167 on this very step. Moving it before
    # 2A5EBC would change even a Classic hunter's stamina.
    a = g.actor
    g.skills = {167}
    for first, tagged, expected in ((False, False, 450), (False, True, 450), (True, False, 487.5)):
        g.write(a + 5088, "f", 600)
        g.put(a + 10320, 0)
        g.put(a + 10600, 70)
        if first:
            g.run(g.api["record"], a, 0)
        g.run(g.api["spend"], a, tagged, 0)
        if not first:
            g.run(g.api["record"], a, 0)
        assert g.number(5088) == expected and g.get(a + 10320) == 0x4000
    g.skills.clear()
    g.put(a + 10320, 0)
    g.put(a + 10596, 0)
    g.write(a + 5088, "f", 600)


def verify_actions(g):
    a = g.actor
    g.run(g.api["bind"], a, 0, 0, 0)
    assert g.run(g.style_params, a) == 0
    assert not (HOOKS & g.hooks.keys())
    # A defense-only registration needs a fresh ID per action, even when
    # GU repeats the same slot and random seed. No movement callback.
    g.run(g.api["bind"], a, 0, g.callback, 0)
    assert HOOKS <= g.hooks.keys()
    g.change(1, 6)
    g.run(0x2CBFCC, a)
    first = g.attempt()
    assert g.clips[-1] == 28 and first != 0xFFFFFFFF
    g.change(1, 6)
    assert g.attempt() == 0xFFFFFFFF
    g.run(0x2CBFCC, a)
    assert g.attempt() not in (first, 0xFFFFFFFF)
    assert not g.samples and g.number(5088) == 300
    g.run(g.api["bind"], a, g.callback, 0, 0)
    g.tick()
    g.change(1, 6)
    g.run(0x2CBFCC, a)
    assert g.samples[-1].evading and g.samples[-1].elapsed == 0
    g.tick()
    assert g.samples[-1].evading and not g.samples[-1].evade
    g.change(1, 6)
    assert g.samples[-1].evade == 1 and not g.samples[-1].evade_drawn
    g.run(0x2CBFCC, a)
    g.change(64, 6)
    assert g.attempt() == 0xFFFFFFFF
    assert sum(bool(s.evade) for s in g.samples) == 1  # interrupted
    # Dispatch the actual GU lance hop, Aerial style rolls and demon
    # steps. Only the model/animation lookup and unrelated effects are stubbed.
    for addr in (0x2A8D10, 0x1177160, 0x2A8CFC, 0x117DA70, 0x11BA574, 0x27C7EC, 0x27C6F4):
        g.stub(addr, lambda *_: 0)
    g.stub(0x11C1624, lambda *_: 1)
    g.stub(0x13EFDE8, lambda *_: g.s0(0))  # sinf(0)
    g.stub(0x13EFDF4, lambda *_: g.s0(1))  # cosf(0)
    tables = {3: 0x174B4F0, 7: 0x174CF64, 11: 0x174F2B4}
    g.write(a + 10057, "B", 1)
    for weapon, group, slot, kind, event in (
        (3, 1, 55, 0, 2), (9, 1, 13, 0, 2), (11, 1, 64, 4, 2),
        (4, 16, 53, 0, 1), (4, 16, 76, 0, 1), (6, 16, 82, 0, 2),
        (7, 1, 166, 0, 3), (3, 1, 187, 0, 3), (11, 1, 198, 0, 3), (7, 1, 283, 0, 2),
    ):
        g.write(g.eq + 1236, "B", weapon)
        g.write(g.eq + 1241, "B", 2 if event == 3 else 0)
        g.change(group, slot)
        first = len(g.samples)
        if slot in (55, 64, 166, 187, 198):
            g.write(a + 5088, "f", 600)
            g.put(a, tables[weapon])
            g.run(0x2CBFCC, a)
            assert g.number(5088) < 600
            g.put(a, VTABLE)
        else:
            g.run(0x2A6844, a, kind)
        ident = g.attempt()
        assert ident != 0xFFFFFFFF
        if slot == 64:
            # GU w11 calls 2DF834(3), 2DF9D0(6) and then timer 4.
            assert sum(s.evading and not s.spent for s in g.samples[first:]) == 1
        if event == 3:
            g.run(0x2A6844, a, 5)
            assert g.attempt() == ident
        g.change(16, 1)
        s = g.samples[-1]
        assert s.evade == event and s.evade_drawn and s.actor == a and s.elapsed == 0
        assert s.style == (2 if event == 3 else 0)
        g.tick()
        assert not g.samples[-1].evade and not g.samples[-1].evading
    # A registered demon step uses the same blight and Bladescale
    # categories but sets its own clock. Only 2DF834 starts the attempt.
    for kind, event in ((0, 2), (1, 3), (2, 2)):
        g.change(16, 0x80A0)
        g.run(0x282FD8, a, 2 if kind == 1 else 0, 1, 0)
        assert g.attempt() == 0xFFFFFFFF
        first = len(g.samples)
        g.run(g.api["record"], a, kind)
        assert g.attempt() != 0xFFFFFFFF
        assert len(g.samples) == first + 1 and g.samples[-1].evading
        g.change(1, 0)
        assert len(g.samples) == first + 2 and g.samples[-1].evade == event
    g.write(a + 9477, "B", 0)
    g.change(16, 0x80A2)
    g.write(a + 11072, "f", 20)
    assert g.attempt() == 0xFFFFFFFF  # an invulnerable attack
    for group, slot, kind in ((32, 0, 0), (64, 1, 3), (1, 39, 2), (0x4000, 1, 0)):
        g.change(group, slot)
        g.run(0x2A6844, a, kind)
        assert g.attempt() == 0xFFFFFFFF
    # Feed GU's command 0x13 into 2EA5FC, including the actual weapon
    # redirect and commit. Stub the gauge write so it stays nonzero.
    def art(group, slot):
        g.write(STACK + 210, "HHH", 0, slot, group)
        g.write(STACK + 226, "H", 0x13)
        g.cpu.reg_write(arm.UC_ARM_REG_R4, a)
        g.run(0x2EA5FC, until=0x2AB70C)

    for fn in (0x2ACBEC, 0x2AC4BC, 0x2AC690, 0x2A2DB4):
        g.stub(fn, lambda *_: 0)
    g.write(g.eq + 1236, "B", 0)
    g.write(a + 10072, "HHH", 7, 11, 13)
    g.samples.clear()
    art(16, 51)
    g.change(16, 52)
    art(0x4000, 14)
    assert [s.art for s in g.samples] == [1, 1]
    for slot in (1, 13):
        g.run(0x2A2560, a, 1)
        art(0x4000, slot)
        g.run(0x2E3528, a)
        assert g.clips[-1] == 6012
        g.tick()
        assert not g.samples[-1].art and g.samples[-1].sheathing and not g.samples[-1].drawn
        g.change(2, 1)
        assert g.samples[-1].art == 2 and not g.samples[-1].drawn
    assert tuple(s.art for s in g.samples if s.art) == (1, 1, 2, 2)
    assert bytes(g.cpu.mem_read(a + 10072, 6)) == struct.pack("<HHH", 7, 11, 13)
    g.change(1, 2)
    assert g.samples[-1].sheathing and g.samples[-1].elapsed == 0
    g.tick()
    assert g.samples[-1].sheathing


def verify_costs(g):
    a = g.actor
    g.run(g.api["bind"], a, g.callback, 0, 20 | (2 << 8))
    g.engaged = True
    g.reply = bytes([15, 3, 30, 25, 100])
    g.tick()
    assert g.run(g.style_params, a) == int.from_bytes(bytes([3, 0, 30, 25]), "little")
    assert g.run(g.style_params, g.other) == 0
    for skills, bubbles, fixed in ((set(), 0, 105), ({156}, 0, 75),
                                   ({157, 167}, 0, 105), ({157, 167}, 0x4000, 75)):
        g.skills = skills
        g.put(a + 10320, bubbles)
        for evade, cost in ((0, fixed), (1, fixed * .75)):
            g.write(a + 5088, "f", cost - .125)
            assert not g.run(g.api["can_spend"], a, evade)
            g.write(a + 5088, "f", cost)
            assert g.run(g.api["can_spend"], a, evade)
            g.run(g.api["spend"], a, evade, 0)
            assert g.number(5088) == 0, (skills, bubbles, evade, cost)
    g.skills.clear()
    g.put(a + 10320, 0)
    g.samples.clear()
    g.write(a + 5088, "f", 600)
    g.write(g.eq + 1236, "B", 0)
    g.write(a + 10057, "B", 0)
    g.change(1, 6)
    g.run(0x2CBFCC, a)
    assert g.number(11072) == 15 and g.number(5088) == 521.25
    assert sum(s.spent for s in g.samples if s.engaged) == 13.125
    # A guard debit while the action still carries a roll ID is a separate
    # fixed charge. Do not apply the extra evade reduction.
    g.stub(g.get(VTABLE + 1416), lambda *_: 0)
    g.run(0x2A609C, a)
    assert g.number(5088) == 416.25 and g.samples[-1].spent == 17.5
    g.change(16, 1)
    g.samples.clear()
    g.write(a + 5088, "f", 521.25)
    g.s0(-150)
    g.run(0x2A5EBC, a, 0)
    assert g.number(5088) == 416.25 and g.samples[-1].spent == 17.5
    g.write(a + 28, "f", 0.5)
    g.s0(-60)
    g.run(0x2A5CE4, a)
    assert g.number(5088) == 386.25 and g.samples[-1].spent == 5
    g.write(a + 28, "f", 1)
    g.s0(30)
    g.run(0x2A3E50, a, 1)
    g.run(0x179678, a, 25, until=0x17967C)
    assert g.number(5088) == 266.25 and len(g.samples) == 2
    g.write(a + 10500, "f", 5)
    g.s0(-150)
    g.run(0x2A5EBC, a, 0)
    assert len(g.samples) == 2
    g.write(a + 10500, "f", 0)
    g.engaged = False
    g.write(a + 5088, "f", 12)
    g.s0(-150)
    g.run(0x2A5EBC, a, 0)
    assert g.samples[-1].spent == 2 and not g.samples[-1].engaged
    assert g.number(5088) == 0
    g.s0(-150)
    g.run(0x2A5EBC, a, 0)
    assert len(g.samples) == 3
    g.run(g.api["bind"], a, g.callback, 0, 40 | (5 << 8))
    g.write(a + 5088, "f", 600)
    g.tick()
    g.change(1, 6)
    g.run(0x2CBFCC, a)
    assert g.number(11072) == 17 and g.number(5088) == 532.5
    g.skills.add(156)
    g.change(1, 6)
    g.run(0x2CBFCC, a)
    assert g.number(5088) == 476.25
    g.skills.clear()
    g.run(g.api["bind"], a, g.callback, 0, 0)
    g.tick()
    for skill, group, slot, kind, expected in (
        (164, 1, 6, 0, 18), (163, 1, 6, 0, 22), (164, 16, 86, 7, 14),
    ):
        g.skills = {skill}
        g.write(g.eq + 1236, "B", 4 if kind == 7 else 0)
        g.change(group, slot)
        g.run(0x2A6844, a, kind)
        assert g.number(11072) == expected
    g.change(1, 0)
    for skills, cold, rate in ((set(), 0, 2), ({222}, 0, 1), ({221}, 0, 0),
                               ({221}, 4, 2), (set(), 4, 4)):
        g.skills, g.climate = skills, cold
        g.write(a + 5096, "f", 600)
        g.run(0x2A59E0, a)
        assert g.number(5096) == 600 - rate
    g.skills, g.climate = set(), 0
    g.run(g.api["bind"], a, g.callback, 0, 50 << 16)
    g.tick()
    g.write(a + 5096, "f", 600)
    g.run(0x2A59E0, a)
    assert isclose(g.number(5096), 600 - 4 / 3, abs_tol=0.0001)

    # Light bowgun 11930A4 enters the evade clock and tail-calls the
    # debit. All three command branches must preserve the caller site.
    g.put(a, 0x174C694)
    g.write(g.eq + 1236, "B", 6)
    g.stub(0x282870, lambda *_: g.s0(1))
    for slot in (82, 85, 94):
        g.write(a + 5088, "f", 600)
        g.change(16, slot)
        g.run(0x118D334, a)
        assert g.number(5088) == 521.25 and g.samples[-1].spent == 13.125
        assert g.samples[-1].evading
        g.change(1, 0)
        assert g.samples[-1].evade == 2
    g.put(a, VTABLE)
    g.change(16, 0x8001)
    g.write(a + 11072, "f", 20)
    g.run(g.api["spend"], a, False, 0)
    assert g.samples[-1].spent == 17.5 and not g.samples[-1].evading
    g.change(16, 0x8002)
    # The style can charge before committing the action's GU entry effects.
    # A tagged fee alone must not create a dodge ID or complete an evade.
    g.run(g.api["spend"], a, True, 0)
    assert g.samples[-1].spent == 13.125 and g.attempt() == 0xFFFFFFFF
    assert not g.samples[-1].evading and not g.samples[-1].evade
    g.change(16, 0x8003)
    g.run(g.api["record"], a, 0)
    g.run(g.api["spend"], a, False, 0)
    assert g.samples[-1].spent == 13.125
    # GU can also debit a guard while the registered action is current.
    # Use the real BL so 2A609C's tail call retains the guard return PC.
    g.run(0x2C535C, a, until=0x2C5360)
    assert g.samples[-1].spent == 17.5 and g.samples[-1].evading
    g.change(1, 0)
    # Dash Juice shields this very cost before the caller shortens it.
    # The melody expires in the same transaction and must clear its level.
    g.change(16, 0x8004)
    g.write(a + 10500, "f", 240)
    g.write(a + 10768, "f", 120)
    g.write(a + 10721, "B", 1)
    before = (len(g.samples), g.number(5088))
    g.run(g.api["spend"], a, True, 150)
    assert before == (len(g.samples), g.number(5088))
    assert g.number(10500) == 90 and g.number(10768) == 0
    assert not g.cpu.mem_read(a + 10721, 1)[0]
    g.write(a + 10500, "f", 0)


def verify_motion(g):
    a = g.actor
    # Check the guard, aim and moving charge dispatches independently of
    # the synthetic root-motion samples. Skip model and resource callbacks.
    for addr in (0x281B4C, 0x281D08):
        g.stub(addr, lambda _, clip, *__: g.clips.append(clip))
    for addr in (0x11770BC, 0x117E944, 0x118C750, 0x269370, 0x27C7EC):
        g.stub(addr, lambda *_: 0)
    for off in (1984, 2040):
        g.stub(g.get(0x174E9E0 + off), lambda *_: 0)
    for weapon, table, dispatch, group, slot, clip in (
        (3, 0x174B4F0, 0x2C4EEC, 32, 6, 5011),
        (4, 0x174BDC4, 0x2E5810, 2, 0, 5042),
        (6, 0x174C694, 0x2E5810, 2, 30, 5034),
        (2, 0x174AC20, 0x116F718, 16, 17, 5131),
        (2, 0x174AC20, 0x116F718, 16, 41, 5131),
        (10, 0x174E9E0, 0x11B2A98, 16, 13, 5005),
    ):
        g.put(a, table)
        g.write(g.eq + 1236, "B", weapon)
        g.write(a + 10057, "B", 1)
        g.change(group, slot)
        g.run(dispatch, a)
        assert g.clips[-1] == clip and g.get(a + 9488) & 64
    g.put(a, VTABLE)

    # Supply only the curve samples. GU 281EF8/951168/954A68 integrate them.
    def sample(curve, *_):
        values = {1424: (10, 8, -20, 0), 1440: (0, 0, 0, 1)}[curve - a]
        for i, value in enumerate(values):
            bits = struct.unpack("<I", struct.pack("<f", value))[0]
            g.cpu.reg_write(arm.UC_ARM_REG_S0 + i, bits)

    g.stub(0xAFE6D4, sample)
    g.stub(0x8A7DC4, lambda *_: 0)
    g.stub(0x280984, lambda *_: 0)
    g.put(a + 240, g.alloc(200))
    g.put(a + 1188, 1)
    g.put(a + 1192, 0x20000000)
    for off in (92, 96, 100, 104, 1272, 1292, 1340, 3792, 3796, 3800, 5296):
        g.write(a + off, "f", 1)
    g.write(a + 1284, "f", 30)
    for weapon, group, slot, phase, drawn, stick, walking in (
        (0, 2, 0, 1, 1, 120, True),
        (2, 16, 17, 1, 1, 120, True),
        (2, 16, 41, 1, 1, 120, True),
        (3, 32, 6, 1, 1, 120, True),
        (3, 32, 0, 1, 1, 120, False),
        (4, 2, 0, 1, 1, 120, True),
        (6, 2, 30, 1, 1, 120, True),
        (10, 16, 13, 1, 1, 120, True),
        (10, 16, 2, 2, 1, 120, False),
        (6, 16, 13, 1, 1, 120, False),
        (10, 16, 5, 1, 1, 120, False),
        (10, 16, 2, 2, 1, 0, False),
        (7, 16, 2, 2, 1, 120, False),
        (7, 1, 6, 1, 1, 120, False),
        (7, 1, 3, 1, 1, 120, False),
        (7, 2, 2, 1, 0, 120, True),
        (7, 2, 0, 1, 1, 0, False),
        (7, 16, 0x8020, 1, 1, 120, True),
    ):
        g.change(group, slot)
        g.write(g.eq + 1236, "B", weapon)
        g.write(a + 5, "B", phase)
        g.write(a + 10057, "B", drawn)
        g.write(a + 5136, "H", stick)
        if slot == 0x8020:
            g.put(a + 9488, 0x1180)
        g.write(a + 64, "3f", 100, 110, 100)
        g.cpu.mem_write(a + 1376, bytes(12))
        g.cpu.reg_write(arm.UC_ARM_REG_R4, a)
        count = len(g.samples)
        g.run(0x29C034, until=0x29C044)
        assert len(g.samples) == count + int(walking)
        if walking:
            assert g.samples[-1].moving and g.samples[-1].elapsed == 0
        gain = 1.5 if walking and drawn else 0
        assert (g.number(64), g.number(68), g.number(72)) == (110 + gain, 118, 80 - 2 * gain)
        assert g.number(5296) == 1
        g.tick()
        assert g.samples[-1].moving == walking
        if walking:
            count = len(g.samples)
            g.cpu.mem_write(a + 1376, bytes(12))  # replay the same root delta
            g.cpu.reg_write(arm.UC_ARM_REG_R4, a)
            g.run(0x29C034, until=0x29C044)
            assert len(g.samples) == count  # no repeated start edge
            g.tick()
            assert g.samples[-1].moving
        g.tick()
        assert not g.samples[-1].moving


def verify_reset(g):
    a = g.actor
    g.change(1, 6)
    g.run(0x2A6844, a, 0)
    assert g.attempt() != 0xFFFFFFFF
    g.put(a + 10352, 1)
    assert g.attempt() == 0xFFFFFFFF
    g.write(a + 5096, "f", 600)
    g.run(0x2A59E0, a)
    assert isclose(g.number(5096), 600 - 2 / 3, abs_tol=0.0001)
    g.samples.clear()
    g.change(16, 2)
    g.run(0x2A6844, g.other, 0)
    g.s0(-150)
    g.run(0x2A5EBC, g.other, 0)
    assert g.get(g.other + 5088) == struct.unpack("<I", struct.pack("<f", 450))[0]
    assert not g.samples
    g.run(g.api["bind"], 0, 0, 0, 0)
    verify_order(g)
    g.change(1, 6)
    g.write(a + 5088, "f", 600)
    g.run(0x2CBFCC, a)
    assert g.number(5088) == 450 and g.number(11072) == 12
    g.change(0x4000, 14, 0x40)
    assert not g.samples


def verify(probe):
    image = (ROOT / "research/mhgu/main.elf").read_bytes()
    stock = StrictGame(image)
    sdk = stock.load(SDK_NRO, 0x6000000)
    for name in ("forge_onLoad", "forge_onInit"):
        stock.run(sdk[name], MANAGER)
    assert not (HOOKS & stock.hooks.keys())
    g = Hunt(image, probe)
    verify_order(g)
    verify_actions(g)
    verify_costs(g)
    verify_motion(g)
    verify_reset(g)
    print("GU movement, evade IDs, art commits, actual stamina, hunger and cleanup passed")


if __name__ == "__main__":
    with TemporaryDirectory() as directory:
        verify(build(Path(directory)))
