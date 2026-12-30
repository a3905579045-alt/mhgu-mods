"""Cross-check the shipped style, equipment and SDK NROs with a real quest binding."""

import struct
from functools import cache

from pack_source import FIXTURES, read_pack, test_equipment
from verify_newtype import ROOT, Replay, enter_quest, find_service
import world_condition as condition
import world_movement as movement


@cache
def gear():
    weapons = read_pack(FIXTURES / "weapons.yaml")["definitions"]["equipment"]
    items = {k: weapons[k] for k in ("iron_db", "iron_ls", "iron_sa", "iron_sns", "iron_gl")}
    # XR has no production Newtype tree. Use its actual registered model.
    items["style_xr"] = {
        "name": "style_xr", "group": "style_xr", "slot": "weapon",
        "model": {"registered": True, "kind": 18, "row": 4609},
        "stats": {"attack": 110},
        "features": {"melee:sharpness": {"curve": 12, "level": 0}},
    }
    items["style_head"] = {
        "name": "style_head", "group": "style_head", "slot": "head",
        "model": {"kind": 1, "row": 1},
        "stats": {"skills": {
            "evade_window": 5, "evade_extender": 3, "constitution": 3,
            "guard": 5, "guard_up": 1, "offensive_guard": 3,
        }},
    }
    return test_equipment("style-test", items)


class Hunt(condition.Hunt):
    grid_hooks = condition.Hunt.grid_hooks | movement.HOOKS
    inline_hooks = condition.Hunt.inline_hooks | grid_hooks
    action = movement.Hunt.action
    write_float = movement.Hunt.write_float
    number = movement.Hunt.number

    def __init__(self, image, module, weapon, style):
        order = ("sdk", module, "plugin") if style else ("plugin", module, "sdk")
        Replay.__init__(self, image, order, fixtures=False, weapons=False, before_select=gear())
        head = dict(id=2, equipment="style_head", armor_level=1)
        self.equip_file(weapon, style=style, armor={"head": 2}, extra=[head])
        self.eq = enter_quest(self)
        self.prepare_hunter()
        # The style dispatcher verifies uPlayerQuest RTTI before running a policy.
        self.put(self.get(self.actor) + 20, self.get(movement.VTABLE + 20))
        self.put(self.run(self.get(movement.VTABLE + 20)) + 16, 0x1886BB8)
        self.put(self.get(self.actor) + 1416, 0x2F4A2C)
        self.put(self.actor + 9776, self.actor)
        self.stub(0x2F2BA0, lambda *_: 0)  # Require private policies to accept the hit.
        query = self.get(find_service(self, b"mhgu::StyleSkillsV1", b"SSK1"))
        assert self.run(query, self.actor) == int.from_bytes(bytes([12, 30, 30, 0]), "little")
        assert self.run(query, self.actor + 4) == 0


def check_distance(g, steps, excluded):
    table = g.get(g.actor)
    g.put(g.actor, movement.VTABLE)
    cases = [(1, 6, 3), (1, 166, 0)]
    cases.extend((16, 0x8000 + i, 3) for i in steps)
    cases.extend((16, 0x8000 + i, 0) for i in excluded)
    movement.check_root_motion(g, cases)
    g.put(g.actor, table)


def check_magnet_guard(g):
    a = g.actor
    assert g.run(0x2864C4, a, 168) and g.run(0x2864C4, a, 171)
    g.put(a + 9488, 0)  # Neither private guard sets GU's shield flag.
    g.put(a + 5280, 0)
    g.cpu.mem_write(a + 12820, struct.pack("<HBxHHh", 0x20, 0, 0, 0xFFFF, 55))
    hit = g.alloc(8)
    for state, end in ((14, 30), (112, 36)):
        g.action(16, 0x8000 + state, 1)
        for frame, expected in ((end - 1, 1), (end, 0)):
            g.write_float(1280, frame)
            assert g.run(g.hooks[0x2F2BA0], a, 0) == expected, (state, frame)
            assert not g.active()
    g.write_float(1280, 0)
    g.put(a + 12820, 0x100)
    assert not g.run(g.hooks[0x2F2BA0], a, 0)  # Absolute exclusion survives Guard Up.
    g.put(a + 12820, 0x20)
    for age in (31, 30):
        g.action(16, 0x8000 + 112, 1)
        g.write_float(1280, age)
        assert not g.tick(age)
        assert g.run(g.hooks[0x2F2BA0], a, 0) == 1, age
        assert not g.active()  # A probe alone must never trigger Offensive Guard.
        g.put(hit, 55)
        assert g.run(0x2F0670, a, 0, hit, hit + 4) == 1 and not g.get(hit)
        assert g.active() == (condition.GUARD if age == 30 else 0)
        assert not g.get(a + 9488) & 16
        g.action(1, 0)
        g.tick()
    assert g.tick(718) == condition.GUARD and not g.tick()


def prepare_controller(g):
    a = g.actor
    g.put(a + 10057, 1)
    g.put(a + 240, g.alloc(200))
    clock = g.alloc(120)
    g.put(0x2126764, clock)
    g.put(clock + 104, movement.bits(1))
    for address in (0x27D5C4, 0x5584A0, 0x27FE18, 0x27DB78):
        g.stub(address, lambda *_: 0)
    g.stub(0x53A06C, lambda actor, layer, request, *_: g.put(actor + 1204, request & 0xFFFF) or 1)


def check_magnet_steps(g):
    prepare_controller(g)
    a = g.actor
    g.stub(0x65FA04, lambda *_: 0x800)
    g.stub(0x3F8398, lambda *_: 0)
    for state in (107, 116):
        g.action(16, 0x8000 + state)
        g.put(a + 11072, 0)
        g.stamina(600)
        g.cpu.mem_write(a + 1276, struct.pack("<3f", 1., 0., 90.))
        g.run(g.hooks[0x2B8178], a)
        assert g.number(11072) == 30 and g.number(5088) == 558


def check_tonfa(g):
    prepare_controller(g)
    a = g.actor
    g.cpu.mem_write(a + 12820, struct.pack("<HBxHHh", 0x20, 0, 0, 0xFFFF, 55))
    g.action(16, 0x8000 + 14)
    hit = g.alloc(8)
    for frame in (0, 15, 16, 25, 29, 30):
        g.cpu.mem_write(a + 1276, struct.pack("<3f", frame + 1., frame, 90.))
        g.run(g.hooks[0x2B8178], a)
        assert not g.get(a + 9488) & 16
        assert g.run(g.hooks[0x2F2BA0], a, 0) == (16 <= frame < 30)
        if frame == 29:
            assert not g.tick()
            g.put(hit, 55)
            assert g.run(0x2F0670, a, 0, hit, hit + 4) == 1 and not g.get(hit)
            assert g.active() == condition.GUARD
    # A real hop pays 105 instead of 150 with Constitution 3. Its private
    # timer must receive 12 units exactly once, even with native hooks present.
    g.action(16, 0x8000 + 202)
    g.put(a + 11072, 0)
    g.stamina(105)
    g.run(g.hooks[0x2B8178], a)
    assert g.number(11072) == 30 and g.number(5088) == 0
    # Ordinary guard still uses GU recoil. Guard 5 takes 30 off impact and
    # halves the resulting cost before the 30% Constitution reduction.
    g.action(32, 0, 1)
    g.put(a + 9488, 16)
    g.cpu.mem_write(a + 12823, bytes([55]))
    assert g.run(0x2F4A2C, a) == 25
    g.stamina(600)
    g.run(0x2A609C, a)
    assert g.number(5088) == 530


def check_in_place(g, *, guard):
    # Both use the same collision path, but XR damage reduction isn't a guard.
    a, hit = g.actor, g.alloc(8)
    g.action(16, 0x8000 + (109 if guard else 12), 1)
    g.cpu.mem_write(a + 1276, struct.pack("<3f", 42., 41., 165.))
    g.cpu.mem_write(a + 12823, bytes([55]))
    g.put(hit, 100)
    assert not g.tick()
    assert g.run(g.hooks[0x2F2BA0], a, 0) == 1
    assert g.run(0x2F0670, a, 0, hit, hit + 4) == 1
    assert g.get(hit) == (0 if guard else 20)
    assert g.active() == (condition.GUARD if guard else 0)


def check_starscourge(g):
    # The opening guard owns the frame before the private motion begins.
    a, hit = g.actor, g.alloc(8)
    g.put(a + 10057, 1)
    g.stub(0x27EBBC, lambda *_: 0)
    g.action(16, 0x8008)
    g.run(g.hooks[0x27EBBC], a)
    g.put(a + 12820, 0x20)
    assert g.run(g.hooks[0x2F2BA0], a, 0) == 1 and not g.tick()
    g.put(hit, 55)
    assert g.run(0x2F0670, a, 0, hit, hit + 4) == 1 and not g.get(hit)
    assert g.active() == condition.GUARD


CASES = (
    ("magnet-spike", "magnet_spike_trial_1", 0, (11, 53, 107, 158), (14, 66, 67, 112)),
    ("tonfa", "tonfa_trial_1", 0, (6, 80, 100, 113, 202, 209), (1, 14, 34)),
    ("dual-blades-extreme", "iron_db", 11, (36, 40, 73, 88), (32, 78)),
    ("long-sword-extreme", "iron_ls", 12, (32,), (36, 78)),
    ("switch-axe-extreme", "iron_sa", 13, (36, 106, 120, 154), (89, 91)),
    ("sword-shield-extreme", "iron_sns", 14, (37, 39, 57), (32,)),
    ("gunlance-extreme", "iron_gl", 15, (63, 66, 84, 86, 106), (37, 47)),
    ("great-sword-extreme", "bherna_great_sword", 10, (), (32, 64)),
    ("tarnished", "er_40000_1", 0, (), (32, 36)),
    ("accel-axe", "style_xr", 0, (13,), (32, 36)),
)


if __name__ == "__main__":
    image = (ROOT / "research/mhgu/main.elf").read_bytes()
    for module, weapon, style, steps, excluded in CASES:
        g = Hunt(image, module, weapon, style)
        check_distance(g, steps, excluded)
        if module == "magnet-spike":
            check_magnet_steps(g)
            check_magnet_guard(g)
        elif module == "tonfa":
            check_tonfa(g)
        elif module in ("gunlance-extreme", "accel-axe"):
            check_in_place(g, guard=module == "gunlance-extreme")
        elif module == "tarnished":
            check_starscourge(g)
        print(module, "Newtype style skills passed")
