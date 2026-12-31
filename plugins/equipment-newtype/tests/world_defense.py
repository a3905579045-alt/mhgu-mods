"""Run the GU 1.4 defense paths with release skill data and in-memory hunters."""

import struct
from functools import cache
from math import isclose

from pack_source import affixes, test_equipment
from verify_newtype import QUEST, ROOT, Replay, arm, enter_quest, find_service

# Copy both displaced words when emulating Forge's function-entry hooks.
REACTIONS = {0x2B99D4, 0x2F1918, 0x2F22E8, 0x2F2874}
DEFENSE = REACTIONS | {0x2A3768, 0x2A3BEC, 0x2F2FA0, 0x2F331C}
ENTRIES = DEFENSE | {0x2A3E50, 0x2A451C}
FLOAT_HEALS = (0x29D018, 0x2E5680, 0x11DE200, 0x17934C)
INLINE = {
    0x2F4A5C,
    0x2A60D8,
    0x2F0FF4,
    0x2A4850,
    *FLOAT_HEALS,
    0x2EEDCC,
    0x2F3A60,
    0x2A5170,
    0x2A4B20,
    0x2A4EE4,
    0x2A5248,
    0x2EF6D0,
}
EVENT = struct.Struct("<4fIH6BII")
WEAPONS = ("", "defense_gs", "defense_lance", "defense_sns", "defense_db", "defense_gs")


@cache
def equipment():
    # Only define equipment in this synthetic pack. Every skill and decoration
    # comes from the release skills.ntc.
    items = {
        "defense_head": {
            "name": "defense_head",
            "group": "defense_head",
            "slot": "head",
            "model": {"kind": 1, "row": 1},
            "stats": {"sockets": {1: 4, 2: 4, 3: 4}},
        }
    }
    for name, kind in zip(WEAPONS[1:5], (7, 10, 8, 18), strict=True):
        items[name] = {
            "name": name,
            "group": name,
            "slot": "weapon",
            "model": {"kind": kind, "row": 1},
            "stats": {"attack": 60},
            "features": {"melee:sharpness": {"curve": 10, "level": 0}},
        }
    return test_equipment("defense-test", items)


def armor(level, *, native_only=False):
    # Only this in-memory instance has affixes.
    # Use the shipped Guard+ and Guard jewels to exercise stacking and the cap.
    names = [
        "recovery_speed",
        "recovery_up",
        "divine_blessing",
        "flinch_free",
        "earplugs",
        "windproof",
        "tremor_resistance",
        "blight_resistance",
        "poison_resistance",
        "paralysis_resistance",
        "sleep_resistance",
        "stun_resistance",
        "blast_resistance",
        "bleeding_resistance",
        "defense_lock",
        "guard_up",
        "heat_guard",
        "coldproof",
        "guts",
        "hasten_recovery",
        "muck_resistance",
    ]
    skills = dict.fromkeys(names, level) if level else {}
    if native_only:
        skills = {"guard_up": 1, "recovery_speed": 1, "divine_blessing": 2}
    elif level == 5:
        skills["health_boost"] = 3
    modifiers = [
        {"stat": {"skill": name}, "operations": [{"op": "Add", "value": value}]}
        for name, value in skills.items()
    ]
    jewels = ["guard_2"] * (level // 2) + ["guard"] * (level % 2)
    sockets = {str(i): jewel for i, jewel in enumerate(jewels, 1)}
    return {
        "id": 2,
        "equipment": "defense_head",
        "armor_level": 1,
        "modifiers": affixes(modifiers),
        "sockets": sockets,
    }


class Hunt(Replay):
    grid_hooks = Replay.grid_hooks | ENTRIES
    inline_hooks = Replay.inline_hooks | ENTRIES

    def __init__(self, image, level, order, *, native_only=False, head=None):
        equipped = "plugin" in order
        super().__init__(
            image,
            order,
            fixtures=False,
            weapons=False,
            before_select=equipment() if equipped else None,
        )
        self.level = level
        self.eq = self.classic
        if equipped:
            if head is None:
                head = armor(level, native_only=native_only)
            self.equip_file(WEAPONS[level or 1], armor={"head": 2}, extra=[head])
            self.eq = enter_quest(self)
        if level and not native_only:
            required = DEFENSE | INLINE
            assert required <= self.hooks.keys(), required - self.hooks.keys()
            for site in INLINE:
                self.put(
                    site + 4, 0xE7F000F0
                )  # Forge overwrites both ARM instructions.
            self.stub(0x29CEC4, lambda *_: 0)
        self.put(0x18581C8, self.alloc(128))
        self.put(self.actor + 5068, 1)
        self.set_float(28, 1)
        self.out = self.alloc(16)
        self.roll = 0
        self.stub(0x27C8F8, lambda *_: self.roll)
        # No terrain, temporary food effects or Palico skills.
        for addr in (0x3A5ED0, 0x300190, 0x6A160, 0x48D4CC, 0x2864D4, 0x2864E0):
            self.stub(addr, lambda *_: 0)
        self.table, nop = self.alloc(2400), self.alloc(4)
        self.put(self.actor, self.table)
        self.stub(nop, lambda *_: 0)
        for i in range(0, 2400, 4):
            self.put(self.table + i, nop)
        self.put(self.table + 1264, 0x2A451C)
        self.put(self.table + 1416, 0x2F4A2C)
        self.put(self.actor + 9776, self.actor)
        self.changes = []
        self.stub(
            0x2831E0, lambda _, group, slot, flags: self.changes.append((group, slot))
        )
        # No motion player, camera, inventory earplugs, particles or UI.
        for addr in (
            0x19928,
            0x19C21C,
            0x281998,
            0x282FD8,
            0x2A25A8,
            0x2C17F8,
            0x2A6760,
            0x2A6710,
            0x2826F4,
            0x40B10,
            0x40B50,
            0x5CF90,
        ):
            self.stub(addr, lambda *_: 0)
        self.stub(0x950BCC, lambda *_: 1)
        self.health()

    def health(self, hp=80, limit=150):
        self.cpu.mem_write(self.actor + 5078, struct.pack("<3h", hp, limit, limit))

    def set_float(self, field, value):
        self.cpu.mem_write(self.actor + field, struct.pack("<f", value))

    def number(self, field):
        return struct.unpack("<f", self.cpu.mem_read(self.actor + field, 4))[0]

    def byte(self, field, value):
        self.cpu.mem_write(self.actor + field, bytes([value]))

    def short(self, field, value):
        self.cpu.mem_write(self.actor + field, struct.pack("<h", value))

    def tick(self, dt):
        self.set_float(28, dt)
        self.hunter_clock(self.actor)

    def strike(self, kind, power=10):
        """Run the native hit, HP change, immunity and reaction selection."""
        a = self.actor
        self.health()
        self.put(a + 4, 0)
        self.short(9478, 1)
        self.short(9482, 0)
        self.cpu.mem_write(a + 12768, bytes(128))
        self.byte(12768, 1)
        self.byte(12822, kind)
        self.byte(12823, power)
        self.short(12828, 10)
        self.changes.clear()
        self.roll = 1
        self.run(0x2EE508, a)
        assert self.half(a + 5078) == 70, (kind, self.half(a + 5078))
        if self.changes:
            assert len(self.changes) == 1 and self.changes[0][0] == 64
            return self.changes[0][1]
        return None

    def dispatch(self, slot, phase=0):
        self.put(self.actor + 4, phase << 8)
        self.short(9478, 64)
        self.short(9482, slot)
        self.set_float(5296, 1)
        self.run(0x2B99D4, self.actor)
        return self.number(5296)


def guard_up(g, enabled):
    # The shields in this pack can block a frontal hit with 150 stamina.
    # The dual blades cannot enter the shield branch, even with skill 171.
    a = g.actor
    g.set_float(5088, 150)
    g.put(a + 9488, 16)
    for flag, forced, kind, expected in (
        (0, 0, 0, True),
        (32, 0, 0, enabled),
        (32, 1, 0, False),
        (32, 0, 25, False),
    ):
        g.byte(12820, flag)
        g.byte(12821, forced)
        g.byte(12822, kind)
        assert g.run(0x2F2BA0, a, 0) == (expected and WEAPONS[g.level] != "defense_db")
    g.put(a + 9488, 0)
    g.put(a + 12820, 0)


def guard_and_healing(g):
    a, n = g.actor, g.level
    assert g.skill(g.eq, 171) == bool(n) and not g.skill(g.eq, 170)
    guard_up(g, bool(n))
    g.byte(12823, 55)
    assert g.run(0x2F4A2C, a) == [55, 45, 45, 35, 35, 25][n]
    g.set_float(5088, 900)
    g.set_float(5092, 900)
    g.run(0x2A609C, a)
    expected_cost = [360, 360, 306, 170, 140, 100][n]
    assert isclose(900 - g.number(5088), expected_cost, abs_tol=0.001), g.number(5088)
    g.health()
    g.run(0x2A4804, a, 20)
    assert g.half(a + 5078) == 100 + 2 * min(n, 3)
    g.run(0x2A4804, a, -10 & 0xFFFFFFFF)
    assert g.half(a + 5078) == 90 + 2 * min(n, 3)
    limit = 200 if n == 5 else 150
    g.health(1, limit)
    g.run(0x2A4804, a, 150)
    assert g.half(a + 5078) == limit
    g.health()
    g.set_float(10140, 0)
    g.run(0x2A3768, a)
    assert g.half(a + 5078) == 81
    interval = [120, 60, 40, 30][min(n, 3)]
    assert g.number(10140) == interval, g.number(10140)
    g.run(0x2A3768, a)
    assert g.number(10140) == interval - 1 and g.half(a + 5078) == 81


def other_heals(g):
    a, n = g.actor, min(g.level, 3)
    other = g.alloc(16000)
    g.put(other, g.table)
    g.put(other + 5060, g.classic)
    g.put(other + 5068, 1)
    g.cpu.mem_write(other + 5078, struct.pack("<3h", 80, 150, 150))
    g.run(0x2A4804, other, 20)
    assert g.half(other + 5078) == 100
    # The unmodified code at each of these sites also leaves S16 intact.
    for site in FLOAT_HEALS:
        register = arm.UC_ARM_REG_R9 if site == 0x17934C else arm.UC_ARM_REG_R4
        for owner, amount, expected in (
            (a, 20, 20 + 2 * n),
            (other, 20, 20),
            (a, -20, -20),
        ):
            g.cpu.reg_write(register, owner)
            g.cpu.reg_write(
                arm.UC_ARM_REG_S16, struct.unpack("<I", struct.pack("<f", amount))[0]
            )
            g.run(site, until=site + 8)
            value = g.cpu.reg_read(arm.UC_ARM_REG_S16)
            assert struct.unpack("<f", struct.pack("<I", value))[0] == expected
    g.health()
    # The continuous healing buff heals one HP per pulse. Only its rate changes.
    flag, original = g.alloc(4), g.get(g.table + 432)
    g.stub(flag, lambda *args: int(args[3] == 0x1000000))
    g.put(g.table + 432, flag)
    g.set_float(10232, 0)
    for i in range(2):
        g.run(0x2A3BEC, a)
        assert isclose(g.number(10232), 60 / (1 + n / 10) - i, rel_tol=1e-6)
        assert g.half(a + 5078) == 81
    g.put(g.table + 432, original)


def environment(g):
    g.stub(0x500818, lambda *_: climate)
    for climate, unprotected in ((1, 4), (2, 6), (3, 4), (4, 6)):
        hot = g.run(0x2A6B4C, g.actor)
        cold = g.run(0x2A6C68, g.actor)
        expected = 3 if g.level else unprotected
        assert (hot, cold) == ((expected, 0) if climate <= 2 else (0, expected))


def protection(g):
    a, n = g.actor, min(3, g.level)
    for roll in range(4):
        g.health(120)
        g.roll = roll
        g.run(0x2F0F04, a, 40, g.out)
        assert g.half(a + 5078) == ([80, 86, 92, 100][n] if roll == 0 else 80)
    # GU bypass flag excludes this damage from the equipment roll.
    g.health(120)
    g.roll = 0
    g.byte(12891, 0x20)
    g.run(0x2F0F04, a, 40, g.out)
    assert g.half(a + 5078) == 80
    g.byte(12891, 0)
    for initial, expected in ((63, 0), (64, int(bool(n))), (90, 0)):
        g.health(initial)
        g.run(0x2F0C9C, a, (-90) & 0xFFFFFFFF, g.out, 2)
        assert g.half(a + 5078) == g.get(g.out) == expected
    assert g.get(a + 10356) == bool(n)
    g.health()
    g.run(0x30225C, a, 1)
    assert g.get(a + 10356) == 0


def reactions(g):
    a, n = g.actor, g.level
    assert g.strike(1) == (None if n else 0)
    assert g.strike(1, 11) == [2, 2, 0, None][min(n, 3)]
    assert g.strike(2) in (4, 25)  # Launch is never a trip.
    assert g.strike(18) == (None if n else 21)
    assert g.strike(19) == (22 if n < 3 else None)
    if n < 3:
        g.dispatch(22)
        assert g.number(9512) == (80 if n == 2 else 160)
    for kind, slot, cap in (
        (37, 80, 3),
        (38, 12, 3),
        (42, 80, 5),
        (4, 2, 3),
        (5, 16, 3),
        (6, 17, 5),
        (7, 18, 6),
    ):
        assert g.strike(kind) == (slot if n < cap else None), (n, kind, g.changes)
        if n < cap:
            speed = (
                {1: 4 / 3, 2: 2}.get(n, 1)
                if cap == 3
                else 2
                if cap == 5 and n == 4
                else 1
            )
            assert isclose(g.dispatch(slot), speed, rel_tol=1e-6), (
                n,
                kind,
                g.number(5296),
            )
    g.strike(22)
    assert g.get(a + 10540) == int(n == 0)
    g.put(a + 10540, 0)
    g.strike(21)
    assert g.get(a + 10532) == 1  # Snow, independent from mud and bubbles.
    g.put(a + 10532, 0)
    if n < 3:
        g.dispatch(26)
        assert g.number(9512) == (750, 300, 75)[n]
        g.set_float(9512, 1)
        g.run(0x2B99D4, a)
        assert g.number(9512) == (750, 300, 75)[n] and g.get(a + 4) >> 24 == 3
        g.dispatch(29, 1)
        assert g.number(9512) == (480, 336, 192)[n]
        for slot, duration in [(30, 260), (113, 90)]:
            g.dispatch(slot)
            expected = duration * (100, 70, 40)[n] // 100
            assert g.number(10420) == expected, (slot, g.number(10420), expected)
    g.short(9478, 1)
    g.short(9482, 0)


def ailments(g):
    a, n = g.actor, min(3, g.level)
    g.health(150)
    g.cpu.mem_write(a + 12820, bytes(80))
    for field in (12852, 12856, 12858, 12860, 12862, 12864, 12850, 12830, 12876):
        g.short(field, 60)
    g.run(0x2F331C, a)
    g.run(0x2F38F8, a)
    for _ in range(2):
        for field, duration in (
            (10476, 900),
            (10484, 3600),
            (10488, 3600),
            (10492, 3600),
            (10496, 7200),
            (10440, 10800),
        ):
            assert g.number(field) == duration * (1, 0.5, 0.25, 0)[n], (
                field,
                g.number(field),
            )
        # No incoming ailment. Existing durations must not be scaled again.
        g.cpu.mem_write(a + 12820, bytes(80))
        g.run(0x2F331C, a)
        g.run(0x2F2FA0, a)
    # A fresh fire application resets its expiry. Strong defense down
    # supersedes the regular timer. Stench stays independent from blast.
    g.set_float(10476, 0 if n == 3 else 1)
    for field in (12856, 12854, 12848):
        g.short(field, 60)
    g.run(0x2F331C, a)
    g.run(0x2F2FA0, a)
    assert g.number(10476) == (900, 450, 225, 0)[n]
    assert g.number(10440) == 0 and g.number(10444) == (10800, 5400, 2700, 0)[n]
    assert g.number(10460) == 3600
    assert g.half(a + 10464) == g.half(a + 10380) == (60 if n < 3 else 0)
    assert g.half(a + 10680) == (4 if n < 3 else 0)
    if n == 3:
        for skill in (1, 3, 5, 7, 14, 23, 27, 60):
            assert g.skill(g.eq, skill)
        assert not g.skill(g.eq, 26)
        return
    # Replay GU's isolated status calls. Do not fake the damage or HP routines.
    for site, delta, count, loss in (
        (0x2A4B20, -1, 6, (6, 4, 2)),
        (0x2A4EE4, -2, 4, (8, 6, 4)),
        (0x2A5248, -30, 1, (30, 22, 15)),
        (0x2EF6D0, -30, 1, (30, 22, 15)),
    ):
        before = g.half(a + 5078)
        for _ in range(count):
            g.run(site, a, delta & 0xFFFFFFFF, g.out, 0, until=site + 8)
        assert before - g.half(a + 5078) == loss[n], hex(site)
    g.cpu.reg_write(arm.UC_ARM_REG_R4, a)
    g.cpu.reg_write(arm.UC_ARM_REG_R5, a + 10468)
    g.set_float(10468, 0)
    g.set_float(28, 60)
    g.run(0x2A5170, until=0x2A5180)
    assert g.number(10468) == (60, 48, 40)[n]


def damage_reporter(g):
    api = find_service(g, b"mhgu::HunterDamageV2", b"HDM2")
    report, data = g.get(api + 4), g.alloc(EVENT.size)

    def hit(dt=12, species=57, local=1, slot=0):
        if dt is not None:
            g.tick(dt)
        event = EVENT.pack(0, 0, 0, 1, 30, species, 2, slot, local, 55, 0, 0, 0, 0)
        g.cpu.mem_write(data, event)
        assert g.run(report, data)

    return hit


def recovery_chain(g):
    a, n = g.actor, g.level
    hit = damage_reporter(g)
    hits, hp = [(0, 0), (4, 22), (5, 12), (6, 6), (7, 6), (4, 26)][n]
    g.health(50)
    hit()
    hit(301)
    hit(0)
    hit(species=0x1001)
    hit(local=0)
    hit(slot=1)
    for _ in range(hits - 2):
        hit()
    assert g.half(a + 5078) == 50
    hit()
    assert g.half(a + 5078) == 50 + hp
    for _ in range(hits - 1):
        hit()
    g.health(0)
    hit()
    g.health(50)
    hit()
    assert g.half(a + 5078) == 50
    g.run(0x27A858, a)
    for _ in range(hits):
        hit()
    assert g.half(a + 5078) == 50


def recovery_handoffs(image):
    # A great sword with just Hasten Recovery heals 20 on its fourth hit.
    head = armor(0)
    head["modifiers"] = affixes([
        {
            "stat": {"skill": "hasten_recovery"},
            "operations": [{"op": "Add", "value": 1}],
        }
    ])
    g = Hunt(image, 1, ["sdk", "plugin"], head=head)
    hit = damage_reporter(g)
    a = g.actor

    def prime():
        g.health(50)
        for _ in range(3):
            hit()
        assert g.half(a + 5078) == 50
        g.tick(12)  # The next hit is outside the multi-hit exclusion period.

    def fresh(name):
        for index in range(4):
            hit(None if index == 0 else 12)
            assert g.half(a + 5078) == (70 if index == 3 else 50), (name, index)

    g.byte(4180, 1)
    prime()
    g.byte(4180, 2)
    fresh("first hit in a new area before tick")

    # No hit arrives during the gap. The next one sees the original binding.
    for name, address, value in (
        ("equipment owner", g.eq + 1292, 0),
        ("local slot", g.scene + 48, 1),
        ("quest", QUEST + 164, g.alloc(300)),
    ):
        prime()
        old = g.get(address)
        g.put(address, value)
        g.tick(12)
        g.put(address, old)
        fresh(name)

    prime()
    g.byte(4177, 1)
    hit(None)  # A late callback while the hunter no longer owns the slot.
    g.byte(4177, 0)
    fresh("hunter slot lost between ticks")
    print("Defense recovery handoffs passed")


def native_skills(image):
    g = Hunt(image, 1, ["plugin", "sdk"], native_only=True)
    a = g.actor
    guard_up(g, True)
    g.byte(12823, 55)
    assert g.run(0x2F4A2C, a) == 45
    g.set_float(10140, 0)
    g.run(0x2A3768, a)
    assert g.number(10140) == 60 and g.half(a + 5078) == 81
    g.run(0x2A4804, a, 20)
    assert g.half(a + 5078) == 101
    g.run(0x2F0F04, a, 40, g.out)
    assert g.half(a + 5078) == 73
    print("Defense native skills passed")


def verify(image):
    recovery_handoffs(image)
    native_skills(image)
    cases = [(0, ["sdk"])]
    for level in range(6):
        cases.append((level, ["sdk", "plugin"] if level % 2 else ["plugin", "sdk"]))
    for level, order in cases:
        g = Hunt(image, level, order)
        guard_and_healing(g)
        other_heals(g)
        environment(g)
        protection(g)
        reactions(g)
        ailments(g)
        if level:
            recovery_chain(g)
        print("Defense tier", level, "passed", order)


if __name__ == "__main__":
    verify((ROOT / "research/mhgu/main.elf").read_bytes())
