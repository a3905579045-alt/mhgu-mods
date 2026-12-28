"""Exercise the GU 1.4 weapon debit and preparation paths with an EPR1 client.

The client supplies the condition callback and one-shot requests. GU supplies
the actual hit, roll, magazine, pouch-limit and coating code. Player allocation,
unrelated combat services, sound and inventory lookup use in-memory fixtures.
"""

import argparse
import struct
from pathlib import Path
from tempfile import TemporaryDirectory

from gu_replay import MANAGER, QUEST, SDK_NRO, STACK, StrictGame, arm, build_probe
from verify_equipment_registry import install_fake_heap

PROBE = r"""#![no_std]
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use mhgu_sdk::{
    equipment::modifiers::{Modifiers, condition, weapon},
    equipment_session as ui,
};
static MODE: AtomicU32 = AtomicU32::new(0);
static ACTIONS: AtomicU32 = AtomicU32::new(0);
static EVENTS: AtomicU32 = AtomicU32::new(0);
#[forge::entry]
fn start() {
    mhgu_sdk::scene::when_ready(register);
}
extern "C" fn register() {
    let listener = ui::Listener {
        size: size_of::<ui::Listener>() as u32,
        character,
        menu,
        battle,
    };
    ui::register(&listener, c"resource-probe", c"bin");
}
extern "C" fn character(_: u32, _: u32, _: u64) {}
unsafe extern "C" fn menu(_: u32, _: u32, _: u32, _: *mut ui::Page) -> u32 {
    ui::PASS
}
unsafe extern "C" fn battle(_: u32, _: u32, _: *mut ui::BattleReply) -> bool {
    false
}
extern "C" fn sample(_: &condition::Params, s: &condition::Sample) -> condition::Adjustment {
    let mut out = condition::Adjustment::default();
    let flags = ACTIONS.swap(0, Relaxed);
    out.actions.restore_sharpness = flags as _;
    out.actions.reload = (flags >> 8) as _;
    out.actions.evade_repair = flags >> 16 != 0;
    out.skills = match MODE.load(Relaxed) {
        1 => [85, 139],
        id => [id as u16, 0],
    };
    if s.preparation != 0 {
        EVENTS.store(
            EVENTS.load(Relaxed) * 16 + u32::from(s.preparation),
            Relaxed,
        );
    }
    out
}
#[unsafe(no_mangle)]
pub extern "C" fn turn(on: u32, action: u32) {
    MODE.store(on, Relaxed);
    ACTIONS.store(action, Relaxed);
}
#[unsafe(no_mangle)]
pub extern "C" fn events() -> u32 {
    EVENTS.swap(0, Relaxed)
}
#[unsafe(no_mangle)]
pub extern "C" fn equip(pct: u32, flags: u32) -> bool {
    let mut e = ui::Loadout::default();
    for (i, p) in e.parts.iter_mut().enumerate() {
        p.kind = i as u16;
    }
    e.parts[0] = ui::Part { kind: 7, row: 1 };
    e.weapon.level.level = 1;
    e.weapon.sharpness = [25, 50, 100, 150, 200, 250, 450];
    let mut m = Modifiers::default();
    if flags & 128 == 0 {
        m.condition.watch = condition::CLOCK;
        m.condition.update = Some(sample);
        m.resource = weapon::Resource {
            sharpness_save_pct: pct as u8,
            ammo_save_pct: (pct >> 8) as u8,
            close_coating_pct: (pct >> 16) as u8,
            critical_sharpness: flags & 1 != 0,
            preparation: flags & 2 != 0,
            evade_sharpness_pct: (flags >> 8) as u8,
        };
    }
    ui::project_with(&e, 0, &m)
}
"""

ROOT = Path(__file__).resolve().parents[3]
ENTRY = {0x1188A8C, 0x11952F4, 0x11B4944}
INLINE = {
    0x176D08,
    0x176DD4,
    0x1770B8,
    0x2AD320,
    0x301738,
    0x11B7C24,
    0x2D6870,
    0x2DFB78,
}


def bits(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


def fp(x):
    return struct.unpack("<f", struct.pack("<I", x))[0]


def setreg(g, n, x):
    g.cpu.reg_write(getattr(arm, "UC_ARM_REG_" + n), x)


def put8(g, a, n):
    g.cpu.mem_write(a, bytes([n]))


def put16(g, a, n):
    g.cpu.mem_write(a, struct.pack("<H", n & 65535))


def byte(g, a):
    return g.cpu.mem_read(a, 1)[0]


class Quest(StrictGame):
    grid_hooks = (
        StrictGame.grid_hooks
        | ENTRY
        | {0x275A68, 0x26FD90, 0x27A858, 0x2AD288, 0x178030, 0x17885C}
    )
    inline_hooks = StrictGame.inline_hooks | grid_hooks

    def __init__(self, image, modules):
        super().__init__(image)
        install_fake_heap(self)
        self.manager = self.alloc(50000)
        self.scene = self.alloc(5000)
        self.tables = self.alloc(512)
        guild = self.alloc(6000)
        for x, p in (
            (0x1856FE8, self.alloc(0x50000)),
            (0x1885B58, self.manager),
            (0x188CA48, self.scene),
            (0x1856B18, self.tables),
            (0x1857668, guild),
            (0x188C670, self.alloc(28000)),
            (0x18843F0, self.alloc(4096)),
        ):
            self.put(x, p)
        self.put(self.scene + 28, 5)
        self.put(MANAGER + 40, self.alloc(64))
        self.put(self.tables + 80, self.alloc(128))
        self.put(guild + 2256, 123)
        row = self.alloc(40)
        self.stub(0x13C208, lambda *_: row)
        self.stub(0x276278, lambda *_: self.get(self.manager + 28))
        self.a = self.alloc(30000)
        self.table = self.alloc(2256)
        self.skills = self.alloc(1100)
        self.put(self.a, self.table)
        self.put(self.a + 5068, 1)
        self.put(self.a + 28, bits(1))
        self.put(self.a + 5078, 90 | 100 << 16)
        self.put(self.a + 10100, 60)
        self.put(self.a + 10104, 100)
        self.put(self.a + 11120, 100)
        self.put(self.a + 9478, 16)
        self.put(self.a + 9482, 1)
        for n, (key, path) in enumerate(modules.items()):
            ex = self.load(path, 0x9000000 + n * 0x400000)
            if key == "probe":
                self.ex = ex
            for stage in ["forge_onLoad", "forge_onInit"]:
                self.run(ex[stage], MANAGER)
            assert (ENTRY | INLINE).isdisjoint(self.hooks)
        if "probe" not in modules:
            return
        self.put(MANAGER + 56, 1)
        self.put(MANAGER + 60, 14)
        self.put(MANAGER + 64, 0)
        self.run(self.hooks[0x3E6434], MANAGER)
        for pc in (0x26E354, 0x26E600, 0x26E580, 0x26FC24, 0x26E50C, 0xE1FE4):
            self.stub(pc, lambda *_: 0)
        self.stub(0x29CEC4, lambda *_: 0)
        self.stub(self.trampolines[0x27A858], lambda *_: 0)

        def bind(eq, actor, *_):
            self.put(eq + 396, self.skills)
            self.put(eq + 1292, actor)

        self.stub(self.trampolines[0x26FD90], bind)
        desc = self.alloc(300)
        self.put(QUEST + 164, desc)
        self.put(desc + 8, 1234)
        self.put(desc + 44, 2)
        # GU 275A68 registers the allocated actor in slot zero and invokes 26FD90.
        create = self.alloc(48)
        self.cpu.mem_write(
            create,
            struct.pack(
                "<11I",
                0xE92D4010,
                0xE59F4018,
                0xE580401C,
                0xE1A00003,
                0xE1A01004,
                0xE59FC00C,
                0xE12FFF3C,
                0xE1A00004,
                0xE8BD8010,
                self.a,
                0x26FD90,
            ),
        )
        self.cpu.mem_write(
            self.trampolines[0x275A68], struct.pack("<II", 0xE51FF004, create)
        )
        self.setup()

    def enter(self, sharp=0, ammo=0, close=0, flags=0, evade=0):
        pct = sharp | (ammo << 8) | (close << 16)
        assert self.run(self.ex["equip"], pct, flags | (evade << 8)), self.logs[-5:]
        assert self.run(0x275A68, self.manager, 0, 0, self.manager + 124) == self.a
        self.eq = self.get(self.a + 5060)
        assert self.eq and self.eq != self.manager + 124
        # The loader overwrites both ARM words at each hook.
        for pc in (INLINE | ENTRY) & self.hooks.keys():
            self.put(pc + 4, 0xE7F000F0)

    def leave(self):
        self.run(0x27A858, self.a)
        self.put(self.manager + 28, 0)

    def setup(self):
        a = self.a
        self.item = self.alloc(16)
        self.data = self.alloc(24)
        self.innate = 0
        self.roll = 0
        self.rolls = []
        self.costs = []
        self.cues = []
        self.zero = self.fn(lambda *_: 0)
        self.put(self.table + 20, self.fn(lambda *_: 0x1886BB8))  # Quest hunter
        self.put(self.table + 376, self.fn(lambda *_: 1))  # Weapon drawn
        for slot in (360, 432, 440, 508, 520, 940, 1132, 1400):
            self.put(self.table + slot, self.zero)
        self.put(
            self.table + 864,
            self.fn(lambda a, b, c, d: self.costs.append((b, c, d)) or 987),
        )
        cue = self.fn(lambda a, b, c, d: self.cues.append((b, c, d)))
        for slot in (912, 916):
            self.put(self.table + slot, cue)
        self.put(self.table + 460, 0x2693A0)
        self.put(self.table + 464, 0x2693AC)
        self.put(self.table + 1076, 0x1196B7C)
        self.stub(0x287FEC, lambda *_: self.item)
        self.stub(0x194228, lambda *_: self.data)
        self.stub(0x27C8F8, lambda *_: self.rolls.append(self.roll) or self.roll)
        self.stub(0xDE16C, lambda *_: self.innate)
        self.arrow = self.alloc(512)

        def attribute(_, flags, amount, *_args):
            self.put(flags, 0x20)  # Inherited water
            put16(self, amount, 28)
            return 0x20

        self.stub(0x2ACFB8, attribute)
        self.stub(0x282870, lambda *_: setreg(self, "S0", bits(1)))
        for addr in (
            0x29CDFC,
            0x27C90C,
            0x2864D4,
            0x2864E0,
            0x169548,
            0x16DC6C,
            0x1720D4,
            0x3A8D68,
            0x1725D8,
            0x16DB68,
            0x281998,
            0x282FD8,
            0x950BCC,
            0x2E9B7C,
            0x283238,
            0x282348,
            0xE173C,
            0x2AC974,
        ):
            self.stub(addr, lambda *_: 0)
        self.zone = self.alloc(24)
        self.stub(0xBAB60, lambda *_: self.zone)
        self.hit = self.alloc(256)
        self.target = self.alloc(1800)
        self.part = self.alloc(32)
        self.put(self.target, self.alloc(900))
        self.put(self.get(self.target) + 796, self.zero)
        self.ctx = self.alloc(14000)
        self.put(self.hit + 12, a)
        self.put(self.hit + 148, bits(1))
        put8(self, self.hit + 109, 1)
        self.put(self.hit + 100, bits(1))

    def tick(self, on=0, sharp=0, rounds=0, evade=False):
        self.run(self.ex["turn"], on, sharp | (rounds << 8) | (int(evade) << 16))
        self.hunter_clock(self.a)

    def fn(self, f):
        p = self.alloc(4)
        self.stub(p, f)
        return p

    def event(self):
        return self.run(self.ex["events"])

    def edge(self, cost=1, fixed=0):
        self.put(self.a + 10100, 70)
        self.rolls.clear()
        self.run(0x2AD288, self.a, -cost, fixed)
        return 70 - self.get(self.a + 10100), len(self.rolls)

    def contact(self, aff, roll=0, flags=0x20020):
        self.put(self.a + 10100, 70)
        self.rolls.clear()
        self.put(self.hit + 48, flags)
        self.put(self.hit + 144, (aff & 65535) | (roll << 16))
        for n, x in [
            ("R4", self.ctx),
            ("R5", self.a),
            ("R6", self.hit),
            ("R9", self.target),
            ("R11", self.part),
        ]:
            setreg(self, n, x)
        self.put(STACK + 0xD4, self.alloc(12))
        # Reuse a dirty frame and the same hit buffer across successive contacts.
        self.put(STACK + 0x1C, 0xDEADBEEF)
        self.run(0x176D08, until=0x1770C0)
        return (
            70 - self.get(self.a + 10100),
            len(self.rolls),
            fp(self.get(STACK + 0x4C)),
            byte(self, self.hit + 84),
        )

    def consume(self, roll, amt=-1):
        self.costs.clear()
        put16(self, self.a + 9506, roll)
        n = self.run(0x3016F0, self.a, 217, amt)
        assert (self.costs, n) in [([], 1), ([(217, amt & 0xFFFFFFFF, 1)], 987)], (
            self.costs,
            n,
        )
        return n == 1

    def coating(self, kind=4, level=1, mode=0):
        put8(self, self.eq + 4 + 1112 + 8 * 4 + 4, level)
        self.cpu.mem_write(self.arrow, bytes(512))
        self.put(self.arrow + 56, 100)
        setreg(self, "S0", bits(1))
        self.run(0x11B7AF4, self.a, self.arrow, kind, 0, 1, mode, 1, 1, 1, 1)
        if mode != 4:
            assert (self.get(self.arrow + 72), self.half(self.arrow + 80)) == (0x20, 23)
        return self.half(self.arrow + 56)

    def rounds(self):
        return byte(self, self.a + 11138)

    def gun(self, kind, stock, current=1, cap=4):
        self.put(self.eq + 1236, kind)
        self.put(self.table + 1036, 0x1188A8C if kind == 4 else 0x11952F4)
        self.put(self.table + 1492, 0x1188AE4 if kind == 4 else 0x119539C)
        self.put(self.a + 11136, (current << 16) | 1)
        self.put(self.a + 11140, cap)
        self.put(self.item, 101 | (stock << 16))
        self.put(self.data + 12, 1)
        self.put(self.a + 13128, 1 if kind == 6 else 0)

    def manual(self, kind, slot):
        put16(self, self.a + 9482, slot)
        self.put(self.a + 4, 0 if slot <= 3 else 2 << 8)
        self.run(0x117F3B8 if kind == 4 else 0x118D334, self.a)
        return self.rounds(), self.event()

    def apply(self, idx):
        self.put(self.a + 4, 0)
        self.put(self.item, idx | (5 << 16))
        self.run(0x11B4944, self.a)
        return self.get(self.a + 11128), self.event()


def innate_repair(g, kind, action, points, threshold, completion=False):
    # Submit a successful extra award on *every* action, including the one
    # that trips GU's counter. Only the native owner may repair or play SFX.
    g.put(g.eq + 1236, kind)
    g.put(g.a + 10100, 55)
    g.put(g.a + 10704, 0)
    g.innate = 1
    g.cues.clear()
    progress = 0
    while progress < threshold:
        g.run(0x2DF9D0, g.a, action)
        if completion:
            g.tick(sharp=5, evade=True)
        progress += points
        paid = progress >= threshold
        assert g.get(g.a + 10704) == (0 if paid else progress)
        assert g.get(g.a + 10100) == (60 if paid else 55)
        assert [c[0] for c in g.cues] == ([129] if paid else [])
    g.innate = 0


def consumption(g):
    # A private outfit with no overrides must leave all these hooks dormant.
    g.enter(flags=128)
    assert not (ENTRY | INLINE) & g.hooks.keys()
    assert g.edge(3) == (3, 0) and not g.consume(0)
    innate_repair(g, 0, 2, 5, 35)
    g.leave()
    g.enter()
    g.tick(on=1)
    assert g.edge(3) == (1, 0)
    assert g.consume(19) and not g.consume(20)
    g.roll = 0
    assert g.edge() == (1, 1)
    g.roll = 1
    assert g.edge() == (0, 1)
    for roll in range(100):
        g.roll = roll
        assert g.edge() == (int(roll % 2 == 0), 1), roll
        assert g.edge(5) == (2, 0)
        assert g.consume(roll) == (roll < 20)
    g.tick(on=0)
    assert g.edge(3) == (3, 0) and not g.consume(0)
    g.leave()
    g.enter(75, 30, 115, 3, evade=20)
    g.tick(on=1)  # Overlap a native skill with explicit overrides.
    assert (INLINE | ENTRY) <= g.hooks.keys()
    assert 0x178428 not in g.hooks
    for roll in range(100):
        g.roll = roll
        assert g.edge() == (int(roll >= 75), 1)
        assert g.edge(5) == (5 * int(roll >= 75), 1)
        assert g.consume(roll + 300) == (roll < 30)
    assert not g.consume(1, 1)
    assert g.edge(4, 1) == (4, 0)

    # One shared GU roll per hit. +84 can retain a stale positive value.
    g.roll = 75
    assert g.contact(100) == (0, 0, 1.25, 2)
    assert g.contact(0, flags=0x20) == (1, 1, 1.0, 2)
    assert g.contact(-100) == (1, 1, 0.75, 1)
    assert g.contact(0) == (1, 1, 1.0, 0)
    assert g.contact(100, flags=0x8020020) == (0, 0, 1.25, 2)
    assert g.contact(0, flags=0x8020020) == (0, 0, 1.0, 0)
    g.roll = 74
    assert g.contact(0) == (0, 1, 1.0, 0)

    # Lose the private binding while hooks remain installed.
    g.put(g.eq + 1292, 0)
    assert g.contact(100) == (1, 1, 1.25, 2)
    assert g.consume(19) and not g.consume(20)
    assert g.coating() == 100
    innate_repair(g, 0, 2, 5, 35)
    g.put(g.eq + 1292, g.a)
    g.tick(on=0)
    for level, expected in [(1, 115), (3, 150), (7, 165)]:
        assert g.coating(level=level) == expected, level
    assert g.coating(4, 3, 4) == 100
    assert g.coating(0) == 130 and g.coating(1) == 150 and g.coating(12) == 100


def preparation(g):
    a = g.a
    g.put(a + 10100, 99)
    g.tick(sharp=5)
    assert g.get(a + 10100) == 100 and not g.event()
    # GU 1628EF0/1628F14. Faster action, equal rate and slower actions at
    # each threshold. The next sheathing award is independent of evasion.
    for case in [(0, 1, 15, 35), (9, 2, 5, 25), (3, 2, 9, 45), (0, 2, 7, 35)]:
        innate_repair(g, *case, completion=True)
    g.tick(sharp=10)
    assert g.get(a + 10100) == 70
    g.tick(sharp=5, evade=True)
    assert g.get(a + 10100) == 75 and g.cues[-1][0] == 129
    # An innate repair combined with either native skill still pays GU's
    # larger award once. Carry progress between two different evade types.
    for skill in (95, 297):
        g.innate = 1
        g.tick(on=skill)
        g.put(a + 10100, 68)
        g.cues.clear()
        for action, progress in [(1, 15), (2, 22), (0, 29), (2, 0)]:
            g.run(0x2DF9D0, a, action)
            g.tick(on=skill, sharp=5, evade=True)
            assert g.get(a + 10704) == progress
            assert g.get(a + 10100) == (68 if progress else 75)
        assert [c[0] for c in g.cues] == [129]
    g.innate = 0
    g.tick(on=0)
    g.stub(0x3A5ED0, lambda *_: 0)
    g.put(a + 4, 1 << 8)
    g.put(a + 9504, 56)
    g.put(a + 1284, bits(320))
    g.put(a + 5332, bits(1))
    g.put(a + 5328, bits(180))
    g.run(0x2D6634, a)
    assert g.event() == 0 and g.get(a + 10100) == 75
    g.put(a + 5328, bits(259))
    g.run(0x2D6634, a)
    assert g.event() == 1 and g.get(a + 10100) == 100
    g.stub(0x280C1C, lambda *_: 1)  # Timed reload crosses its commit frame.
    for k in (4, 6):
        for stock, cur, cap, expect in [
            (0, 0, 4, 0),
            (3, 3, 4, 3),
            (4, 2, 3, 3),
            (3, 2, 4, 3),
            (8, 1, 4, 3),
            (8, 4, 4, 4),
        ]:
            g.gun(k, stock, cur, cap)
            g.tick(rounds=2)
            assert g.rounds() == expect, (k, stock, cur, cap, g.rounds())
            assert g.half(g.item + 2) == stock and not g.event()
        g.gun(k, 9)
        g.tick(rounds=1, evade=True)
        assert g.rounds() == 2 and not g.event()
        g.gun(k, 9)
        g.innate = 2
        g.run(0x2DF9D0, a, 0)
        assert g.rounds() == 2 and not g.event()
        g.tick(rounds=1, evade=True)
        assert g.rounds() == 2
        g.tick(rounds=1)
        assert g.rounds() == 3 and not g.event()
        g.innate = 0
        for slot in (1, 2, 3, *((0x51, 0x52) if k == 4 else (0x58, 0x59))):
            g.gun(k, 8)
            assert g.manual(k, slot) == (4, 2), (k, slot)
            assert g.manual(k, slot) == (4, 0)
            g.gun(k, 0, current=0)
            assert g.manual(k, slot) == (0, 0)
        # The same native reload routine also runs outside manual actions.
        for group, slot in ((16, 0x1C), (1, 1)):
            g.gun(k, 8)
            put16(g, a + 9478, group)
            put16(g, a + 9482, slot)
            g.run(g.get(g.table + 1036), a, 8, 4, 0)
            assert g.rounds() == 4 and not g.event()
        put16(g, a + 9478, 16)

    g.put(g.eq + 1236, 10)
    g.put(a + 11128, 74)
    put16(g, a + 9482, 15)
    assert g.apply(217) == (9, 3)
    assert g.apply(217) == (74, 0)
    assert g.apply(212) == (4, 0)
    assert g.apply(217) == (9, 3)

    g.leave()
    g.enter(flags=128)
    innate_repair(g, 0, 2, 5, 35)
    g.put(g.eq + 1236, 10)
    assert g.apply(212) == (4, 0)
    assert g.apply(217) == (9, 0)
    assert not g.consume(0) and g.coating() == 100
    g.leave()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--sdk", type=Path, default=SDK_NRO)
    sdk = parser.parse_args().sdk
    image = (ROOT / "research/mhgu/main.elf").read_bytes()
    Quest(image, {"sdk": sdk})
    with TemporaryDirectory() as directory:
        probe = build_probe(Path(directory), "resource-client", PROBE)
        for modules in ({"sdk": sdk, "probe": probe}, {"probe": probe, "sdk": sdk}):
            g = Quest(image, modules)
            consumption(g)
            preparation(g)
            print(
                f"{' then '.join(modules)}: native skills, single-roll costs, affinity, close coating, bounded restoration and manual events OK"
            )
