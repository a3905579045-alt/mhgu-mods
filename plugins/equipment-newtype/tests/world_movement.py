"""Run GU's real action and stamina routines with in-memory Newtype equipment."""

import struct
from functools import cache
from math import isclose

from gu_replay import STACK
from pack_source import affixes, test_equipment
from verify_newtype import QUEST, ROOT, Replay, arm, enter_quest, find_service

HOOKS = {
    0x2A3E50,
    0x2A6080,
    0x2A5B3C,
    0x2A6844,
    0x2CDB38,
    0x29C03C,
    0x2EC130,
    0x2BB164,
    0x2D1DBC,
    0x2F147C,
}
VTABLE = 0x1749A88


def jewels(level):
    if not level:
        return ["marathon_runner"] * 3 + ["hunger_resistance_2"]
    tier = min(level, 3)
    result = ["evade_extender", "quick_sheath"] * tier + ["resuscitate"]
    result += ["hunger_resistance_2"] * (tier // 2) + ["hunger_resistance"] * (tier % 2)
    result += ["marathon_runner", "stamina_surge"] * (tier - 1)
    if level == 1:
        result += [
            "marathon_runner",
            "stamina_surge",
            "constitution",
            "evade_window",
            "acrobat",
        ]
    else:
        result += ["marathon_runner_constitution", "stamina_surge_evade_window"]
        result += ["constitution_2", "evade_window_2"] * ((level - 1) // 2)
        if level % 2 == 0 or level == 5:  # Surplus points at 5 stay capped.
            result += ["constitution", "evade_window"]
    if level in (1, 4, 5):
        result += ["latent_power"]
    if level == 5:
        result += ["latent_power_2"]
    return result


@cache
def equipment_pack():
    # The weapons grant only the five skills without decorations.
    gear = {
        "movement_head": {
            "name": "movement_head",
            "group": "movement_head",
            "slot": "head",
            "model": {"kind": 1, "row": 1},
            "stats": {"sockets": {i: 4 for i in range(1, len(jewels(5)) + 1)}},
        }
    }
    for name, skills in (
        ("movement_native", {}),
        ("movement_timed", {"adrenaline": 1}),
        (
            "movement_all",
            {
                "adrenaline": 1,
                "speed_crawler": 1,
                "leap_of_faith": 1,
                "jump_master": 1,
                "cliffhanger": 1,
            },
        ),
    ):
        gear[name] = {
            "name": name,
            "group": "movement",
            "slot": "weapon",
            "model": {"kind": 7, "row": 1},
            "stats": {"attack": 60, "skills": skills},
            "features": {"melee:sharpness": {"curve": 10, "level": 0}},
        }
    return test_equipment("movement-test", gear)


def bits(value):
    return struct.unpack("<I", struct.pack("<f", value))[0]


class Hunt(Replay):
    grid_hooks = Replay.grid_hooks | HOOKS
    inline_hooks = Replay.inline_hooks | HOOKS

    def __init__(self, image, level):
        order = ["sdk", "plugin"] if level % 2 else ["plugin", "sdk"]
        super().__init__(image, order, fixtures=False, weapons=False, before_select=equipment_pack())
        sockets = dict(enumerate(jewels(level), 1))
        head = {
            "id": 2,
            "equipment": "movement_head",
            "armor_level": 1,
            "sockets": sockets,
        }
        weapon = {0: "movement_native", 1: "movement_all"}.get(level, "movement_timed")
        self.equip_file(weapon, armor={"head": 2}, extra=[head])
        self.eq = enter_quest(self)
        # A native-only loadout needs no detour. Even with detours already
        # installed, the GU settlement results must be identical.
        if level == 1:
            assert HOOKS <= self.hooks.keys(), HOOKS - self.hooks.keys()
        self.query = self.get(
            find_service(self, b"mhgu::EquipmentProjectionV1", b"EPR1") + 16
        )
        self.style_movement = self.get(find_service(self, b"mhgu::StyleSkillsV1", b"SSK1"))
        self.result = self.alloc(8)
        self.put(self.actor, VTABLE)
        self.put(self.actor + 5068, 1)
        self.cpu.mem_write(self.actor + 5078, struct.pack("<hhh", 100, 100, 100))
        self.write_float(28, 1)
        self.write_float(5092, 900)
        if level:
            self.stub(0x29CEC4, lambda *_: 0)
        self.meals = set()
        self.climate = 0
        self.monster = False
        self.put(0x1851FE0, self.alloc(128))
        self.stub(0x66F5C, lambda *_: self.monster)
        self.stub(0x2864D4, lambda _, meal, *__: meal in self.meals)
        self.stub(self.get(VTABLE + 428), lambda *_: self.climate)
        for offset in (528, 984):
            self.stub(self.get(VTABLE + offset), lambda *_: 0)
        self.stub(0x282828, lambda _, row, *__: self.s0({30: 12, 31: 34}.get(row, 8)))
        self.clips = []
        self.stub(0x281998, lambda _, clip, *__: self.clips.append(clip))
        for addr in (0x2E9B7C, 0x2ACF90):
            self.stub(addr, lambda *_: 0)
        self.stub(0x950BCC, lambda *_: int(self.half(self.actor + 9482) == 36))

    def s0(self, value):
        self.cpu.reg_write(arm.UC_ARM_REG_S0, bits(value))

    def write_float(self, off, value):
        self.put(self.actor + off, bits(value))

    def number(self, off):
        return struct.unpack("<f", self.cpu.mem_read(self.actor + off, 4))[0]

    def action(self, group, slot, phase=0):
        self.cpu.mem_write(self.actor + 9478, struct.pack("<H2xH", group, slot))
        self.put(self.actor + 4, phase << 8)

    def spend(self, entry=0x2A5EBC, value=-150):
        self.write_float(5088, 600)
        self.s0(value)
        self.run(entry, self.actor, 0)
        return 600 - self.number(5088)

    def evade(self, kind=0, slot=6):
        self.action(1, slot)
        self.run(0x2A6844, self.actor, kind)
        return self.number(11072)

    def tick(self, hp, elapsed=1):
        self.cpu.mem_write(self.actor + 5078, struct.pack("<h", hp))
        self.write_float(28, elapsed)
        self.hunter_clock(self.actor)
        self.write_float(28, 1)

    def active(self, actor=None):
        self.run(self.query, self.result, self.actor if actor is None else actor)
        return tuple(self.cpu.mem_read(self.result + 5, 2))


def verify_hunger(g, natural):
    # Cold drain uses GU's table at 162541C even with natural hunger disabled.
    for climate, cold in ((0, 0), (4, 2), (5, 4), (6, 3), (7, 6)):
        g.climate = climate
        g.write_float(28, 0.5)
        g.write_float(5096, 600)
        g.run(0x2A59E0, g.actor)
        assert isclose(g.number(5096), 600 - (natural + cold) / 2, abs_tol=0.0001)
        assert g.number(5092) == 900 and g.number(28) == 0.5
    g.climate = 0
    g.write_float(28, 1)


def verify_native(g):
    assert g.skill(g.eq, 154) and g.skill(g.eq, 222)
    assert g.spend() == 150 and g.spend(0x2A5CE4, -100) == 50
    assert g.evade() == 12
    assert g.run(g.style_movement, g.actor) == 0
    verify_hunger(g, 0.5)


def verify_levels(g, level):
    a, tier = g.actor, min(level, 3)
    assert g.skill(g.eq, 154) == (tier == 3)
    assert g.skill(g.eq, 156) == (level == 5)
    assert g.skill(g.eq, 222) == (tier == 2)
    assert g.skill(g.eq, 221) == (tier == 3)
    fixed, continuous = 150 - 15 * level, (85, 70, 50)[tier - 1]
    assert g.spend() == fixed and g.spend(0x2A5CE4, -100) == continuous
    assert isclose(g.spend(0x2A60EC), continuous / 100, abs_tol=0.0001)
    g.write_float(10500, 5)
    assert g.spend() == g.spend(0x2A5CE4, -100) == 0
    g.write_float(10500, 0)
    # Use GU's BLs, including the tail branch from fixed-cost damage at 2A62EC.
    g.write_float(5088, 600)
    g.run(0x179678, a, 25, until=0x17967C)
    assert g.number(5088) == 450
    g.s0(2)
    g.run(0x29DE60, a, 0, until=0x29DE64)
    assert isclose(g.number(5088), 452 + tier * 0.2, abs_tol=0.0001)
    assert g.spend(0x2A3E50, 100) == -100
    verify_hunger(g, (2 / 3, 0.5, 0)[tier - 1])
    # Let GU dispatch the roll and set its actual cost, clock and clip.
    ordinary = (12, 14, 16, 18, 21, 24)[level]
    # Level 5 Constitution comes from GU skill 156. The controller
    # receives only the extra, non-native reductions.
    projected = bytes([ordinary - 12, 10 * tier, 10 * level if level < 5 else 0, 0])
    assert g.run(g.style_movement, a).to_bytes(4, "little") == projected
    for slot, clip, window in ((6, 28, ordinary), (7, 22, ordinary), (27, 28, 34)):
        g.action(1, slot)
        g.write_float(5088, 600)
        g.write_float(11072, 0)
        g.run(0x2CBFCC, a)
        assert g.clips[-1] == clip and g.number(11072) == window
        assert g.number(5088) == 600 - fixed
    assert g.evade(slot=64) == ordinary  # Ground step with the same base clock.
    g.cpu.mem_write(g.eq + 1241, b"\3")  # Adept rolls do not get ordinary iframes.
    assert g.evade() == 0
    g.cpu.mem_write(g.eq + 1241, b"\0")
    for field in (10304, 10320):
        g.put(a + field, 1)
        assert g.active() == (0, 1)
        assert g.evade() == max(18, ordinary)
        assert g.run(g.style_movement, a) & 255 == max(6, ordinary - 12)
        assert g.spend() == min(fixed, 105)
        g.put(a + field, 0)
        assert g.evade() == ordinary and g.spend() == fixed
    for slot, clip in ((2, 5003), (3, 5009), (161, 5240), (162, 5241)):
        g.action(1, slot)
        g.write_float(5296, 1)
        g.run(0x2CBFCC, a)
        assert g.clips[-1] == clip
        g.run(0x2CBFCC, a)
        assert isclose(g.number(5296), 1 / (1 - tier / 10), abs_tol=1e-6)
    g.tick(41)
    assert g.spend() == fixed
    g.tick(40)
    assert g.active() == (1, 0)
    assert g.spend() == 75 and g.spend(0x2A5CE4, -100) == 50
    g.tick(39, 5399)
    assert g.spend() == 75
    g.tick(39)
    assert g.active() == (0, 0) and g.spend() == fixed
    g.tick(90)
    g.tick(40)
    assert g.spend() == 75
    g.tick(0)
    assert g.active() == (0, 0)
    g.tick(100)
    assert g.spend() == fixed


def check_root_motion(g, cases):
    a = g.actor

    # One unrotated layer. Supply just the two curve samples, leaving
    # 281EF8 -> 951168 -> 954A68 to integrate the root motion.
    def sample(curve, *_):
        values = {1424: (10, 8, -20, 0), 1440: (0, 0, 0, 1)}[curve - a]
        for i, value in enumerate(values):
            g.cpu.reg_write(arm.UC_ARM_REG_S0 + i, bits(value))

    g.stub(0xAFE6D4, sample)
    g.stub(0x8A7DC4, lambda *_: 0)  # Identity orientation.
    g.stub(0x280984, lambda *_: 0)  # No auxiliary clip tracks.
    g.put(a + 240, g.alloc(200))
    g.put(a + 1188, 1)
    g.put(a + 1192, 0x20000000)
    for off in (92, 96, 100, 104, 1272, 1292, 1340, 3792, 3796, 3800):
        g.write_float(off, 1)
    g.write_float(1284, 30)
    for group, slot, expected in cases:
        g.action(group, slot, 1)
        g.cpu.mem_write(a + 64, struct.pack("<3f", 100, 110, 100))
        g.cpu.mem_write(a + 1376, bytes(12))
        g.cpu.reg_write(arm.UC_ARM_REG_R4, a)
        g.run(0x29C034, until=0x29C044)
        assert (g.number(3808), g.number(3812), g.number(3816)) == (10, 8, -20)
        assert (g.number(64), g.number(68), g.number(72)) == (
            110 + expected,
            118,
            80 - 2 * expected,
        ), (group, slot)
    g.put(a + 240, 0)
    g.put(a + 1188, 0)


def verify_motion(g, level):
    a = g.actor
    check_root_motion(g, (
        (1, 6, min(3, level)),
        (1, 55, min(3, level)),
        (2, 6, 5 if level == 1 else 0),
        (2, 7, 5 if level == 1 else 0),
        (2, 1, 0),
        (1, 36, 0),
        (1, 39, 0),
        (1, 166, 0),
        (16, 51, 0),
        (16, 53, 0),
        (64, 6, 0),
    ))
    assert g.evade(slot=166) == g.evade(slot=276) == 12
    g.write_float(5088, 600)
    g.s0(-150)
    g.run(0x2D132C, a, 1, until=0x2D1330)
    assert g.number(5088) == 600 - (75 if level == 1 else 150 - level * 15)


def verify_dive(g, enabled):
    a = g.actor
    # Real command 1:36 after GU has accepted the directional B + sprint
    # input. Supply the scene's monster query and test GU's branch targets.
    g.put(STACK + 0x84, a + 9482)
    g.put(STACK + 0xA4, a + 9478)
    g.put(STACK + 220, (36 << 16) | 1)
    g.stub(0x671AC, lambda *_: 1)
    for slot, monster, stamina, expected in (
        (2, 1, 150, enabled),
        (2, 0, 150, False),
        (2, 1, 149, False),
        (1, 1, 150, False),
        (13, 1, 150, True),
    ):
        g.monster = monster
        g.action(2, slot, 1)
        g.write_float(5088, stamina)
        g.cpu.reg_write(arm.UC_ARM_REG_R4, a)
        g.run(0x2EC0E8, until=0x2EA9DC if expected else 0x2ECEA0, count=1000)
    g.monster = False
    # Launch clip 47 at yaw 0. GU owns the trajectory and the floor check.
    vector = g.alloc(16)
    g.cpu.mem_write(vector, struct.pack("<4f", 2, 4, 6, 0))
    g.stub(0x27C8C4, lambda *_: vector)
    g.stub(0x13EFDE8, lambda *_: g.s0(0))
    g.stub(0x13EFDF4, lambda *_: g.s0(1))
    g.action(1, 36, 1)
    g.put(a + 4076, 0)
    g.run(0x2D1DBC, a)
    assert g.clips[-1] == 47
    for off in (4112, 4128):
        gain = 1.3 if enabled else 1
        assert isclose(g.number(off), 2 * gain, abs_tol=1e-6)
        assert g.number(off + 4) == 4
        assert isclose(g.number(off + 8), 6 * gain, abs_tol=1e-6)


def verify_reactions(g, enabled):
    a = g.actor
    g.stub(0x2A84D8, lambda _, floor, *__: g.put(floor, 0) or 1)
    for drawn, direction, block in (
        (1, 0, None),
        (1, 1, None),
        (0, 1, None),
        (1, 0, (10392, 50)),
        (1, 1, (10532, 1)),
        (1, 0, (9493, 4)),
    ):
        g.action(64, 6 + direction, 1)
        g.cpu.mem_write(a + 10057, bytes([drawn]))
        if block:
            g.cpu.mem_write(a + block[0], bytes([block[1]]))
        for field, value in ((5296, 1), (4116, -1), (10160, 1), (9512, 0)):
            g.write_float(field, value)
        g.run(0x2BB164, a, direction)
        assert g.clips[-1] == 1015
        assert g.number(5296) == (2 if enabled and drawn and not block else 1)
        if block:
            g.cpu.mem_write(a + block[0], b"\0")
    g.action(4, 5)
    for mode in (0, 2):
        g.cpu.mem_write(a + 9477, bytes([mode]))
        for kind in (1, 15, 16, 34, 35, 36, 72, 73):
            assert g.run(0x2F147C, a, kind) == (enabled and mode == 2)
        assert not g.run(0x2F147C, a, 7) and not g.run(0x2F147C, a, 37)
    g.put(a + 10392, 50)
    assert not g.run(0x2F147C, a, 1)
    g.put(a + 10392, 0)
    assert g.half(a + 5078) == 100


def verify_combined(g, level):
    fixed = 150 - 15 * level
    g.meals = {4}
    assert g.spend() == min(fixed, 112.5)
    g.meals.clear()
    if level not in (1, 4, 5):
        return
    # Actual condition provider and the GU co-location query. Include both
    # native half-cost skills and cheaper tiers above and below 30%.
    g.monster = True
    g.tick(100, 18000)
    g.active()
    assert g.get(g.result) & (1 << 5)
    assert g.spend() == min(fixed, 105)
    assert g.spend(0x2A5CE4, -100) == (70 if level == 1 else 50)
    g.meals = {4}
    g.tick(40)
    assert g.spend() == 75 and g.spend(0x2A5CE4, -100) == 50
    g.meals.clear()
    g.monster = False
    g.tick(100, 7200)
    assert g.active() == (0, 0) and g.spend() == fixed


def verify_leave(g, level):
    g.tick(40)
    assert g.active() == (1, 0)
    if level == 1:
        # A scene may recycle the same hunter allocation in another mission.
        g.put(g.actor + 4180, 2)
        g.tick(75)
        assert g.active() == (1, 0)
        g.put(QUEST + 164, g.alloc(300))
        g.tick(75)
        assert g.active() == (0, 0)
        g.tick(40)
        assert g.active() == (1, 0)
        # Even a second actor with a copy of the local state must stay stock.
        g.action(1, 6)
        g.write_float(5088, 600)
        other = g.alloc(50000)
        g.cpu.mem_write(other, bytes(g.cpu.mem_read(g.actor, 50000)))
        g.s0(-150)
        g.run(0x2A5EBC, other, 0)
        g.run(0x2A6844, other, 0)
        assert g.get(other + 5088) == bits(450) and g.get(other + 11072) == bits(12)
        assert g.active(other) == (0, 0)
        assert g.run(g.style_movement, other) == 0
    g.run(0x27A858, g.actor)
    assert g.active() == (0, 0)
    assert g.run(g.style_movement, g.actor) == 0
    if level == 1:
        # Return to the village and equip the bare weapon in the same VM.
        # The next quest reuses the actor and all installed detours.
        g.put(g.scene + 28, 2)
        g.put(g.manager + 28, g.actor)
        g.put(g.actor + 5064, 1)
        g.put(g.actor + 5060, g.classic)
        g.equip_file("movement_native")
        g.eq = enter_quest(g)
        assert g.spend() == 150 and g.spend(0x2A5CE4, -100) == 100
        assert g.evade() == 12 and g.active() == (0, 0)
        verify_hunger(g, 1)


def verify_missing_trampolines(image):
    failed = set()

    class Partial(Replay):
        def hook(self, ret, addr, detour, saved):
            if addr not in (0x2A3E50, 0x2FD67C):
                return super().hook(ret, addr, detour, saved)
            # Forge leaves the original code intact on allocation failure.
            assert saved
            failed.add(addr)
            self.put(saved, 0)
            self.cpu.mem_write(ret, bytes(24))
            return ret

    g = Partial(image, ["sdk", "plugin"], fixtures=False, weapons=False)
    head = {
        "id": 2,
        "equipment": "bherna_head",
        "armor_level": 1,
        "modifiers": affixes([
            {"stat": {"skill": name}, "operations": [{"op": "Add", "value": 1}]}
            for name in ("constitution", "item_prolonger")
        ]),
    }
    g.equip_file("bherna_great_sword", armor={"head": 2}, extra=[head])
    enter_quest(g)
    assert failed == {0x2A3E50, 0x2FD67C}
    assert not {0x2A6080, 0x2A368C}.intersection(g.hooks)
    assert {0x2A5B3C, 0x2FCA80} <= g.hooks.keys()
    g.stub(0x2864D4, lambda *_: 0)
    for offset in (528, 984):
        g.stub(g.get(VTABLE + offset), lambda *_: 0)
    other = g.alloc(50000)
    g.put(other + 5060, g.classic)
    for actor in (g.actor, other):
        g.put(actor, VTABLE)
        g.put(actor + 5068, 1)
        g.put(actor + 28, bits(1))
        g.put(actor + 5092, bits(900))
        g.put(actor + 5088, bits(600))
        g.cpu.reg_write(arm.UC_ARM_REG_S0, bits(-150))
        g.run(0x2A5EBC, actor, 0)
        assert g.get(actor + 5088) == bits(450)
        g.cpu.reg_write(arm.UC_ARM_REG_S0, bits(18000))
        g.run(0x2A3660, actor, 1, 0, 0)
        assert g.get(actor + 5100) == bits(18000)


def verify(image):
    stock = Replay(image, ["sdk"])
    assert not HOOKS.intersection(stock.hooks)
    verify_missing_trampolines(image)
    verify_native(Hunt(image, 0))
    for level in range(1, 6):
        g = Hunt(image, level)
        verify_levels(g, level)
        verify_motion(g, level)
        verify_dive(g, level == 1)
        verify_reactions(g, level == 1)
        verify_combined(g, level)
        verify_leave(g, level)
    print(
        "14 movement skills, GU actions, skill caps, both load orders and cleanup passed"
    )


if __name__ == "__main__":
    verify((ROOT / "research/mhgu/main.elf").read_bytes())
