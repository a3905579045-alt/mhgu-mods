"""Replay conditional skills with the release packs and in-memory hunters."""

import struct
from functools import cache

from pack_source import FIXTURES, read_pack, test_equipment
from verify_newtype import QUEST, ROOT, Replay, arm, enter_quest, find_service

HOOKS = {0xE23C8, 0xE2DB4, 0xE2F50, 0xE3FF8, 0x2A451C, 0x2A3E50}
RAGE, FULL, RED, LOW, FAINT, LATENT, MIGHT, GUARD, CURE = (1 << n for n in range(9))
DRAW = 1 << 12


def jewels(dual):
    # Real skills.ntc jewels, including the two-point variants.
    counts = {
        "attack_boost_2": 2,
        "agitator_2": 2,
        "agitator": 1,
        "peak_performance": 3 if dual else 2,
        "resentment_2": 2,
        "resentment": 0 if dual else 1,
        "heroics_2": 2,
        "heroics": 1,
        "fortify": 1,
        "latent_power_2": 0 if dual else 2,
        "latent_power": 1,
        "maximum_might": 3,
        "offensive_guard": 3,
        "coalescence": 3,
    }
    return [name for name, count in counts.items() for _ in range(count)]


@cache
def gear():
    weapons = read_pack(FIXTURES / "weapons.yaml")["definitions"]["equipment"]
    equipment = {name: weapons[name] for name in ("iron_lbg", "iron_bow")}
    equipment["condition_head"] = {
        "name": "Condition",
        "group": "condition_head",
        "slot": "head",
        "model": {"kind": 1, "row": 1},
        "stats": {"sockets": {i: 4 for i in range(1, 1 + len(jewels(False)))}},
    }
    for dual in (False, True):
        name = "condition_db" if dual else "condition_gs"
        item = {
            "name": name,
            "group": name,
            "slot": "weapon",
            "model": {"kind": 18 if dual else 7, "row": 1},
            "stats": {
                "attack": 188,
                "affinity": 2,
                "defense": 199,
                "element": {"fire": 40},
            },
            "features": {"melee:sharpness": {"curve": 10, "level": 0}},
        }
        if dual:
            item["features"]["dual_blades:offhand"] = {"poison": 41}
        else:
            item["effects"] = [
                {
                    "id": "condition:draw",
                    "source": "Equipment",
                    "while": "weapon_drawn",
                    "modifiers": [
                        {"stat": "attack", "operations": [{"op": "Add", "value": 100}]}
                    ],
                }
            ]
        equipment[name] = item
    return test_equipment("condition-test", equipment)


class Hunt(Replay):
    grid_hooks = Replay.grid_hooks | HOOKS | {0x470E70}
    inline_hooks = Replay.inline_hooks | grid_hooks

    def __init__(self, image, order, weapon, gems=None):
        super().__init__(image, order, fixtures=False, weapons=False, before_select=gear())
        full_set = gems is None
        if full_set:
            gems = jewels(weapon == "condition_db")
        head = {
            "id": 2,
            "equipment": "condition_head",
            "armor_level": 1,
            "sockets": dict(enumerate(gems, 1)),
        }
        self.equip_file(weapon, extra=[head], armor={"head": 2})
        self.eq = enter_quest(self)
        if full_set:
            assert HOOKS <= self.hooks.keys()
        self.prepare_hunter()

    def prepare_hunter(self):
        service = find_service(self, b"mhgu::EquipmentProjectionV1", b"EPR1")
        self.query = self.get(service + 16)
        self.out = self.alloc(8)
        self.stub(0x29CEC4, lambda *_: 0)
        self.stub(0x3A5ED0, lambda *_: 0)
        self.stub(0x2864D4, lambda *_: 0)
        self.put(0x18581C8, self.alloc(128))
        self.monsters = self.alloc(10000)
        self.put(0x1851FE0, self.monsters)
        self.put(self.actor + 4180, 1)
        self.put(self.actor + 5068, 1)
        table, noop = self.alloc(2400), self.alloc(4)
        self.put(self.actor, table)
        self.stub(noop, lambda *_: 0)
        for i in range(0, 2400, 4):
            self.put(table + i, noop)
        self.stat_slots(table)
        self.health(100)
        self.stamina(500)
        self.tick()

    def stat_slots(self, table):
        for offset, fn in [
            (432, 0x269338),
            (436, 0x26935C),
            (444, 0x269394),
            (1264, 0x2A451C),
        ]:
            self.put(table + offset, fn)
        # No extra actor-specific attack multiplier, defense or affinity.
        for offset, bits in [(512, 0x3F800000), (480, 0), (1180, 0)]:
            fn = self.alloc(4)
            self.stub(fn, lambda *_, n=bits: self.cpu.reg_write(arm.UC_ARM_REG_S0, n))
            self.put(table + offset, fn)

    def monster(self, slot):
        em, data = self.alloc(50000), self.alloc(2000)
        self.put(self.monsters + 28 + 4 * slot, em)
        self.put(em + 5160, data)
        for p in (
            em + 46585,
            em + 30290,
            em + 4180,
            data + 424,
            data + 589,
            data + 704,
            data + 1304,
        ):
            self.cpu.mem_write(p, b"\1")
        return em, data

    def health(self, hp, red=None):
        self.cpu.mem_write(
            self.actor + 5078, struct.pack("<3h", hp, 100, hp if red is None else red)
        )

    def stamina(self, amount):
        self.cpu.mem_write(self.actor + 5088, struct.pack("<2f", amount, 600))

    def check_cost(self, expected):
        for entry in (0x2A5CE4, 0x2A5EBC):  # continuous and fixed
            self.stamina(500)
            self.cpu.reg_write(arm.UC_ARM_REG_S0, 0xC2C80000)  # -100
            self.run(entry, self.actor, 0)
            assert (
                struct.unpack("<f", self.cpu.mem_read(self.actor + 5088, 4))[0]
                == 500 - expected
            )

    def active(self, actor=None):
        # Active is returned via the AAPCS hidden result pointer.
        self.run(self.query, self.out, self.actor if actor is None else actor)
        return self.get(self.out)

    def tick(self, elapsed=1):
        self.cpu.mem_write(self.actor + 28, struct.pack("<f", elapsed))
        self.hunter_clock(self.actor)
        return self.active()

    def stats(self):
        return struct.unpack("<7h", self.cpu.mem_read(self.eq + 830, 14))

    def recalc(self):
        self.run(0xE1FE4, self.eq + 4, self.actor, self.get(self.eq + 1296), 0, 0)
        return self.stats()


def native_controls(image):
    # GU alone provides these stat bonuses. Never require a detour for them.
    gems = ["peak_performance"] * 3 + ["resentment_2"] * 2 + ["fortify"]
    for enabled in (False, True):
        g = Hunt(image, ["sdk", "plugin"], "condition_db", gems if enabled else [])
        assert all(g.skill(g.eq, key) == enabled for key in (183, 189, 190))
        for hp, red, bit in [(100, 100, FULL), (90, 95, RED), (90, 90, 0)]:
            g.health(hp, red)
            g.run(0x29EDF4, g.actor)
            assert g.tick() == (bit if enabled else 0)
            assert g.recalc()[0] == 188 + (20 if enabled and bit else 0)
        # Run GU's cart action. Skip animation, scene and party bookkeeping.
        for pc in (0x27BCD0, 0x2A6760, 0x281998, 0x50028C, 0x30225C, 0x3A9754, 0x5BA34):
            g.stub(pc, lambda *_: 1)
        g.health(0)
        g.put(g.actor + 4, 0)
        g.run(0x2C3220, g.actor, 0)
        assert g.get(g.actor + 10352) == 1 and not g.tick()
        g.health(90)
        g.put(g.actor + 4180, 2)
        assert g.tick() == (FAINT if enabled else 0)
        assert g.recalc()[::6] == ((206, 230) if enabled else (188, 200))
        # GU creates a fresh quest actor with a zeroed personal cart count.
        g.put(QUEST + 164, g.alloc(300))
        g.put(g.actor + 10352, 0)
        assert not g.tick() and g.recalc()[::6] == (188, 200)
        g.check_cost(100)


def ranged_recovery(image):
    from world_impact import projectile

    def clear_blight(g):
        g.put(g.actor + 10320, 1)
        assert g.tick() == 0
        g.put(g.actor + 10320, 0)
        assert g.tick() == CURE

    # No static projectile skill. The recovery policy alone needs these hooks.
    gems = ["coalescence"] * 3
    g = Hunt(image, ["sdk", "plugin"], "iron_lbg", gems)
    assert 0x470E70 in g.hooks
    g.put(g.actor + 12, 1)
    g.put(0x1853F3C, 1)  # GU empty ammunition row initialized
    g.stub(0x2FF984, lambda *_: 0)

    def bullet(kind, flags, owner=g.actor):
        shot = projectile(g, kind, owner)
        g.put(shot + 5104, flags)
        g.put(shot + 5112, 40)
        g.run(0x470E70, shot)
        assert g.half(shot + 5088) == 100
        return g.half(shot + 5112)

    fire = bullet(15, 0x10)
    assert fire > 0 and bullet(22, 2) == 40
    clear_blight(g)
    assert bullet(15, 0x10) == fire + 9 and bullet(22, 2) == 46
    assert bullet(22, 2, 0) == 40
    assert not g.tick(5400) and bullet(15, 0x10) == fire and bullet(22, 2) == 40

    g = Hunt(image, ["plugin", "sdk"], "iron_bow", gems)
    assert 0x11B87B8 in g.hooks
    g.put(0x11B87BC, 0xE7F000F0)
    g.put(g.actor + 12, 1)
    g.stub(0x282870, lambda *_: g.cpu.reg_write(arm.UC_ARM_REG_S0, 0x3F800000))

    def source(_, flags, amount, *_args):
        g.put(flags, 0x20)  # inherited water, already processed through E2DB4
        g.cpu.mem_write(amount, struct.pack("<H", 28))
        return 0x20

    g.stub(0x2ACFB8, source)

    def arrow(coating):
        hit = g.alloc(512)
        g.put(hit + 56, 100)
        g.cpu.reg_write(arm.UC_ARM_REG_S0, 0x3F800000)
        g.run(0x11B7AF4, g.actor, hit, coating, 0, 1, 0, 1, 1, 1, 1)
        return g.get(hit + 72), g.half(hit + 80)

    poison, inherited = arrow(5), arrow(12)
    assert poison[0] == 2 and poison[1] > 0 and inherited[0] == 0x20
    clear_blight(g)
    assert arrow(5) == (2, poison[1] * 115 // 100) and arrow(12) == inherited
    assert not g.tick(5400) and arrow(5) == poison


def critical_draw(image):
    for level, (weapon, bonus) in enumerate(
        [("condition_db", 10), ("iron_bow", 25), ("condition_gs", 40)], 1
    ):
        gems = ["critical_draw"] * level
        if weapon == "condition_gs":
            gems += ["offensive_guard"] * 3
        order = ["plugin", "sdk"] if level == 2 else ["sdk", "plugin"]
        g = Hunt(image, order, weapon, gems)
        a = g.actor
        base = g.recalc()[1]
        assert not g.skill(g.eq, 91) and 0x2B7C48 not in g.hooks and not g.active()
        g.run(g.ui.init, 0, 0, 0)
        g.run(0x2A2560, a, 1)
        assert g.active() == DRAW and g.stats()[1] == base + bonus
        assert g.tick(299) == DRAW and g.recalc()[1] == base + bonus
        assert "「拔刀术【技】」发动" in g.draw_ui()
        g.run(0x2A2560, a, 1)
        assert not g.tick() and g.stats()[1] == base
        assert "「拔刀术【技】」效果结束" in g.draw_ui()
        g.run(0x2A2560, a, 1)
        assert not g.active()
        g.run(0x2A2560, a, 0)
        g.run(0x2A2560, a, 1)
        assert g.tick() == DRAW and g.stats()[1] == base + bonus
        g.run(0x2A2560, a, 0)
        assert not g.active() and g.stats()[1] == base
        if weapon == "condition_gs":
            # Settle a guard without a draw attack. Both effects have their own clocks.
            hit = g.alloc(16)
            g.put(a + 9488, 16)
            g.run(0x2A2560, a, 1)
            assert g.run(0x2F0670, a, 0, hit, hit + 4) == 1
            assert g.active() == DRAW | GUARD and g.stats()[1] == base + bonus
            assert g.tick(300) == GUARD and g.stats()[1] == base
    print("Critical Draw: dual blades, bow, great sword, guard, sheathe and 299/300 passed")


def verify(image):
    stock = Replay(image, ["sdk"])
    assert not HOOKS.intersection(stock.hooks)
    critical_draw(image)
    native_controls(image)
    g = Hunt(image, ["sdk", "plugin"], "condition_gs")
    a, e = g.actor, g.eq
    assert g.skill(e, 189) and not g.skill(e, 183) and not g.skill(e, 190)
    assert g.active() == FULL and g.stats()[0] == 210
    g.monster(0)
    g.monster(1)
    assert g.tick() == RAGE | FULL
    meal = g.alloc(128)
    g.put(e + 1296, meal)
    g.cpu.mem_write(meal + 6, b"\x07")
    for drawn in (0, 1, 1, 0):
        g.run(0x2A2560, a, drawn)
        for _ in range(2):
            assert g.recalc()[:2] == (237 + 100 * drawn, 17)
            assert g.half(e + 336) == 200 + 100 * drawn
    g.put(e + 1296, 0)
    g.put(a + 4180, 2)
    g.health(36, 37)
    assert g.tick() == RED and g.stats()[0] == 225
    defense = g.stats()[-1]  # GU itself already gives +30 at 40% and below.
    g.health(35)
    assert g.tick() == LOW and (g.stats()[0], g.stats()[-1]) == (230, defense + 100)
    g.health(90)
    g.stamina(600)
    assert g.tick(299) == 0 and g.tick() == MIGHT and g.stats()[1] == 37
    g.stamina(500)
    assert g.tick(179) == MIGHT and g.tick() == 0
    hit = g.alloc(16)
    g.put(a + 9488, 16)
    g.tick(31)
    assert g.run(0x2F0670, a, 0, hit, hit + 4) == 1 and not g.active()
    g.put(a + 9488, 0)
    g.tick()
    g.put(a + 9488, 16)
    g.tick(30)
    for _ in range(2):
        assert g.run(0x2F0670, a, 0, hit, hit + 4) == 1
        assert g.active() == GUARD and g.stats()[0] == 230
    g.health(35)
    assert g.tick() == GUARD | LOW and g.stats()[0] == 264
    g.health(90)
    assert g.tick(718) == GUARD and g.tick() == 0
    for n, expected in [(1, (220, 230)), (2, (240, 260)), (3, (240, 260))]:
        g.put(a + 10352, n)
        assert g.tick() == FAINT and g.stats()[::6] == expected
    g.put(a + 4180, 1)
    assert g.tick() == FAINT | RAGE and g.stats()[0] == 264
    assert g.tick(17998) == FAINT | RAGE and g.tick() == FAINT | RAGE | LATENT
    assert g.stats()[1] == 67
    g.check_cost(50)
    assert g.tick(7199) & LATENT and not g.tick() & LATENT
    g.check_cost(100)
    g.put(a + 4180, 2)
    assert g.tick() == FAINT
    for _ in range(2):
        g.health(100)
        g.run(0x2A451C, a, (-90) & 0xFFFFFFFF, 0)
        g.run(0x2A451C, a, 90, 0)
    assert g.tick() == FAINT | LATENT | FULL
    other = g.alloc(50000)
    assert not g.active(other)
    g.run(0x27A858, a)
    assert not g.active()

    g = Hunt(image, ["plugin", "sdk"], "condition_db")
    a, e = g.actor, g.eq
    assert all(g.skill(e, k) for k in (183, 189, 190))
    g.run(g.ui.init, 0, 0, 0)
    g.run(0x29EDF4, a)
    assert g.tick() == FULL and g.stats()[0] == 220
    assert "「无伤」发动" in g.draw_ui()
    g.tick()
    assert g.draw_ui().count("「无伤」发动") == 1
    g.health(75, 77)
    g.run(0x29EDF4, a)
    assert g.tick() == RED and g.stats()[0] == 220
    assert {"「无伤」效果结束", "「怨恨」发动"} <= set(g.draw_ui())
    g.health(75)
    for bits in (1, 2):
        g.put(a + 10320, bits)
        assert g.tick() == 0
    g.stub(0x27BCD0, lambda *_: 1)
    g.put(a + 10476, 0x3F800000)
    g.run(0x2A645C, a, 1)  # GU clears the blight when the duration expires.
    assert g.get(a + 10320) == 0
    assert g.tick() == CURE and g.stats() == (218, 7, 1, 6, 49, 47, 200)
    assert "「转祸为福」发动" in g.draw_ui()
    assert g.tick(5399) == CURE and g.tick() == 0 and g.stats()[4:6] == (40, 41)
    # Use GU's status producer for poison, distinct from elemental blights.
    for poison, expected in [(1, 0), (0, CURE)]:
        g.put(a + 10380, poison)
        g.run(0x29EDF4, a)
        assert g.tick() == expected
    g.put(a + 10320, 1)
    g.tick()
    g.put(a + 4180, 3)
    assert g.tick() == CURE  # Moving areas does not erase a running timer.
    g.put(a + 10320, 0)
    assert g.tick() == CURE
    g.put(QUEST + 164, g.alloc(300))
    assert not g.tick()
    # Heal between hits to distinguish actual damage from the net HP change.
    g.health(95)
    for loss in (89, 90, 1):
        g.run(0x2A451C, a, (-loss) & 0xFFFFFFFF, 0)
        g.run(0x2A451C, a, loss, 0)
        assert g.tick() == (LATENT if loss == 1 else 0)
    g.check_cost(70)
    g.health(0)
    assert not g.tick()
    g.health(75)
    assert not g.tick()
    g.check_cost(100)
    # Control, quest and cEquip can change before 27A858 retires the old hunter.
    # Reads are passive and must not count towards the next 300-tick window.
    g.stamina(600)
    for address, replacement in (
        (g.scene + 48, 1),
        (e + 1292, g.alloc(50000)),
        (g.scene + 28, 2),
        (QUEST + 164, 0),
    ):
        assert g.tick(299) == 0 and not g.active() and g.tick() == MIGHT
        saved = g.get(address)
        g.put(address, replacement)
        assert not g.tick()
        g.put(address, saved)
        assert not g.tick() and g.stats()[1] == 7
        g.stamina(599)
        g.tick()
        g.stamina(600)
    g.run(0x27A858, a)
    assert not g.draw_ui()
    print(
        "Conditional skills, cached indications, native stats, timers and actor isolation passed"
    )
    ranged_recovery(image)
    print("Coalescence rounds, coatings and inherited bow attributes passed")


if __name__ == "__main__":
    verify((ROOT / "research/mhgu/main.elf").read_bytes())
