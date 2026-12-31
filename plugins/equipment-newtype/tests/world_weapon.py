"""GU 1.4 weapon actions with release skills, real jewels and in-memory hunters."""

import struct
from functools import cache

from pack_source import affixes, FIXTURES, read_pack, test_equipment
from verify_newtype import ROOT, Replay, arm, enter_quest, find_service

HOOKS = {0x2D6634, 0x2AD4F4, 0x278460, 0x11C9FC8, 0x12AD80}
INIT_HUNTER = 0x29B7D4
RECOVERY = {0x2B0420, 0x2B0A98, 0x2AFD3C}
INLINE = {
    0x2D6870,
    0x2A3234,
    0x11C15F8,
    0x11A7A28,
    0x116838C,
    0x117569C,
    0x11B7718,
    0x11B8A2C,
    0x118D310,
    0x1166ED4,
    0x119EFE8,
    0x11C1280,
    0x11DD7DC,
    0x11D2FE8,
    0x11D3028,
}
SLOTS = ("head", "chest", "arms", "waist", "legs")
VTABLES = {
    0: 0x1749A88,
    2: 0x174AC20,
    6: 0x174C694,
    7: 0x174CF64,
    8: 0x174D838,
    9: 0x174E110,
    10: 0x174E9E0,
    11: 0x174F2B4,
    12: 0x174FB80,
    13: 0x1750450,
    14: 0x1750D20,
}


@cache
def equipment_pack():
    # No test skill or jewel definitions. Supply the missing weapon kinds
    # and five pieces of armour with ordinary level-two sockets.
    src = read_pack(FIXTURES / "weapons.yaml")["definitions"]
    equipment = {k: v for k, v in src["equipment"].items() if k.startswith("iron_")}
    gl = equipment["iron_gl"]
    for kind, name in ((1, "wide_gl"), (2, "long_gl")):
        equipment[name] = {
            **gl,
            "name": name,
            "features": {**gl["features"], "gunlance:shelling": {"type": kind, "level": 2}},
        }
    groups = {v["group"]: src["groups"][v["group"]] for v in equipment.values()}
    groups["weapon_test"] = {"name": "武器回放", "order": 1}
    for kind, slot in enumerate(SLOTS, 1):
        name = "weapon_test_" + slot
        equipment[name] = {
            "group": "weapon_test",
            "slot": slot,
            "name": name,
            "model": {"kind": kind, "row": 1},
            "stats": {"sockets": {1: 2, 2: 2, 3: 2}},
        }
    return test_equipment("weapon-test", equipment, groups)


def bits(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


def number(word):
    return struct.unpack("<f", struct.pack("<I", word))[0]


def weapon_params(g, actor):
    service = find_service(g, b"mhgu::EquipmentProjectionV1", b"EPR1")
    out = g.alloc(10)
    g.run(g.get(service + 12), out, actor)
    return struct.unpack("<H8B", g.cpu.mem_read(out, 10))


class Hunt(Replay):
    grid_hooks = Replay.grid_hooks | HOOKS | {INIT_HUNTER}
    inline_hooks = Replay.inline_hooks | HOOKS | {INIT_HUNTER}

    def __init__(self, image, weapon, order=("sdk", "plugin"), **skills):
        super().__init__(image, order, fixtures=False, weapons=False, before_select=equipment_pack())
        # Passive skills without jewels are granted by the equipment instance.
        passive = ("razor_sharp",)
        jewels = [
            name for name, n in skills.items() if name not in passive for _ in range(n)
        ]
        assert len(jewels) <= 3 * len(SLOTS)
        parts = [
            {
                "equipment": "weapon_test_" + slot,
                "id": i + 2,
                "armor_level": 1,
                "sockets": {
                    str(n): jewel
                    for n, jewel in enumerate(jewels[3 * i : 3 * i + 3], 1)
                },
            }
            for i, slot in enumerate(SLOTS)
        ]
        parts[0]["modifiers"] = affixes([
            {
                "stat": {"skill": skill},
                "operations": [{"op": "Add", "value": skills[skill]}],
            }
            for skill in passive
            if skills.get(skill)
        ])
        eq = self.equip_file(weapon, extra=parts, armor=dict(zip(SLOTS, range(2, 7))))
        self.kind = self.get(eq + 1236) & 255
        self.service = find_service(self, b"mhgu::EquipmentProjectionV1", b"EPR1")
        self.out = self.alloc(16)
        assert self.params() == (0,) * 9
        if self.kind in (9, 14):
            self.native_capacity = self.half(eq + 858) if self.kind == 9 else 5
            self.put(self.actor + 11140, self.native_capacity)
            self.put(self.actor + 11136, 2 << 16)
        self.eq = enter_quest(self)
        focus = skills.get("focus", 0)
        speed = skills.get("speed_sharpening", 0)
        extra = skills.get("capacity_boost", 0)
        horn = skills.get("horn_maestro", 0)
        expected = (
            3600 * skills.get("protective_polish", 0),
            5 * focus,
            (0, 5, 10, 20)[focus],
            (0, 10, 20, 40)[skills.get("power_prolonger", 0)],
            speed if speed < 3 else 0,
            extra,
            extra,
            10 * horn,
            10 * horn,
        )
        assert self.params() == expected, self.params()
        # Only check live detours after binding a loadout that uses them.
        # Zero-delta/native-only controls run untouched GU instructions.
        required = (HOOKS | INLINE) if any(expected) else set()
        if horn or skills.get("recovery_up"):
            required |= RECOVERY
        assert required <= self.hooks.keys(), required - self.hooks.keys()
        for pc in required - HOOKS:
            self.put(pc + 4, 0xE7F000F0)  # Forge also overwrites the second word.
        self.table = self.alloc(2240)
        self.cpu.mem_write(
            self.table, bytes(self.cpu.mem_read(VTABLES[self.kind], 2240))
        )
        self.put(self.actor, self.table)
        self.put(self.actor + 5068, 1)
        self.put(self.actor + 28, bits(1))
        self.stub(0x3A5ED0, lambda *_: 0)
        self.noop = self.alloc(4)
        self.stub(self.noop, lambda *_: 0)
        for offset in (864, 924, 940, 960, 1132, 1440, 1472):
            self.put(self.table + offset, self.noop)
        assert self.params(self.alloc(16000)) == (0,) * 9
        for name, ids in (
            ("razor_sharp", (85, 139)),
            ("minds_eye", (87, 136)),
            ("bludgeoner", (90,)),
        ):
            for skill in ids:
                assert self.skill(self.eq, skill) == skills.get(name, 0)
        assert self.skill(self.eq, 81) == (speed == 3)
        assert not any(self.skill(self.eq, skill) for skill in (89, 137, 152, 174))

    def params(self, actor=None):
        return weapon_params(self, actor or self.actor)

    def protected(self):
        self.run(self.get(self.service + 16), self.out, self.actor)
        return self.get(self.out + 4) & 255

    def timer(self, offset):
        return number(self.get(self.actor + offset))

    def ammo(self):
        # 2AD4F4 also copies the visual counter into the adjacent byte.
        return self.cpu.mem_read(self.actor + 11138, 1)[0]

    def set_timer(self, offset, value):
        self.put(self.actor + offset, bits(value))


def gs_charge(g, actor, ticks):
    g.cpu.reg_write(arm.UC_ARM_REG_S0, bits(ticks))
    g.run(0x11681DC, actor)
    return number(g.cpu.reg_read(arm.UC_ARM_REG_S0))


def sharpness(g, level, polish, ticks):
    a = g.actor
    # Use GU's actual frame-crossing check and count the jump to the
    # finishing segment. No model, inventory writes or scene transitions.
    for pc in (0x282FD8, 0x283238, 0x2864D4, 0x950BCC):
        g.stub(pc, lambda *_: 0)
    motion = []
    g.stub(
        0x281998,
        lambda actor, clip, *_: motion.append(
            (clip, number(g.cpu.reg_read(arm.UC_ARM_REG_S1)))
        ),
    )
    # The aerial GS action sets motion speed separately from the threshold.
    g.put(a + 4, 0)
    g.run(0x1166CC4, a)
    assert abs(g.timer(5296) - 60 / ticks) < 0.00001
    motion.clear()
    g.put(a + 9504, 56)
    g.put(a + 10100, 40)
    g.put(a + 10104, 100)
    g.put(a + 4, 0)
    g.run(0x2D6634, a)
    g.set_timer(1284, 320)
    g.set_timer(5332, 1)
    for frame in (96, 142, 190):
        g.set_timer(5328, frame - 1)
        g.run(0x2D6634, a)
        jump = (None, 190, 142, 96)[level]
        assert motion == [(5255, 0)] + ([(5255, 238)] if jump and frame >= jump else [])
    assert not g.protected() and g.get(a + 10100) == 40
    g.set_timer(5328, 259)
    g.run(0x2D6634, a)
    assert g.get(a + 10100) == 100
    if polish:
        assert g.protected() and g.timer(10108) == 3600
        for fixed in (0, 1):
            g.run(0x2AD288, a, -4, fixed)
            assert g.get(a + 10100) == 100
        g.set_timer(10108, 40)
        g.run(0x2D6634, a)
        assert g.timer(10108) == 3600
        for elapsed, remaining in ((3599, 1), (1, 0)):
            # Execute the actual 29CEC4 countdown site including GU 53AA84.
            g.cpu.reg_write(arm.UC_ARM_REG_R4, a)
            g.cpu.reg_write(arm.UC_ARM_REG_S16, bits(1))
            g.set_timer(28, elapsed)
            g.run(0x29D34C, until=0x29D360)
            assert g.timer(10108) == remaining and g.protected() == bool(remaining)
    assert not g.protected()
    g.run(0x2AD288, a, -4, 0)
    assert g.get(a + 10100) == (98 if level else 96)
    g.put(a + 12325, 1)  # ordinary contact with bounce result zero
    assert g.run(0x2A87A8, a) == (2 if level else 0)
    g.put(a + 12368, 0x40000)  # forced bounce retains GU's exception
    assert g.run(0x2A87A8, a) == 0
    g.set_timer(13104, 1)  # GS vtable +512, ordinary physical multiplier
    g.put(a + 5078, 80 | 100 << 16)
    for colour, attack in enumerate((72, 72, 69, 66, 60, 60, 60)):
        g.put(a + 5104, colour)
        g.run(0xE1FE4, g.eq + 4, a, 0, 0, 0)
        assert g.half(g.eq + 830) == (attack if level else 60), (
            colour,
            g.half(g.eq + 830),
        )


def great_sword(image):
    stock = Replay(image, ["sdk"], fixtures=False)
    assert not (HOOKS | INLINE | RECOVERY).intersection(stock.hooks)
    assert gs_charge(stock, stock.actor, 60) == 60
    # The last case equips only GU-native skills, including skill 81.
    for level, focus in ((0, 0), (1, 1), (2, 2), (3, 3), (3, 0)):
        ticks = (60, 57, 54, 51)[focus]
        passive = int(level > 0)
        order = ["plugin", "sdk"] if level == 2 else ["sdk", "plugin"]
        g = Hunt(
            image,
            "bherna_great_sword",
            order,
            focus=focus,
            speed_sharpening=level,
            protective_polish=int(focus > 0),
            minds_eye=passive,
            razor_sharp=passive,
            bludgeoner=passive,
        )
        assert gs_charge(g, g.actor, 60) == ticks
        assert gs_charge(g, g.actor, 9999) == 9999
        other = g.alloc(16000)
        g.put(other + 5060, g.eq)
        assert gs_charge(g, other, 60) == 60
        sharpness(g, level, focus > 0, ticks)
        g.run(0x27A858, g.actor)
        assert g.params() == (0,) * 9 and not g.protected()
        if focus == 3:
            # In the same SDK instance, a fresh binding without the jewels
            # must take the stock path through the already installed hooks.
            g.put(g.scene + 28, 2)
            g.put(g.manager + 28, g.actor)
            g.put(g.actor + 5060, g.classic)
            g.put(g.actor + 5064, 0)
            g.equip_file("bherna_great_sword")
            g.eq = enter_quest(g)
            assert g.params() == (0,) * 9 and gs_charge(g, g.actor, 60) == 60
        print(
            f"GS Lv{focus}, sharpening Lv{level}, lock, bounce, sharpness use and attack passed"
        )


def ranged(g, level):
    a = g.actor
    changes = []
    spend = g.alloc(4)
    g.stub(spend, lambda actor, item, count, _: changes.append((item, count)))
    g.put(g.table + 864, spend)
    for roll in (19, 20):
        g.put(a + 9506, roll)
        g.run(0x3016F0, a, 9, -1)
    g.put(a + 9506, 0)
    g.run(0x3016F0, a, 9, 1)
    assert changes == [(9, 0xFFFFFFFF)] * (1 if level else 2) + [(9, 1)]
    # Probe an arrow between the original and extended range limits.
    shot, info = g.alloc(6000), g.alloc(100)
    g.put(a + 12, 1)
    g.put(shot + 4972, info)
    g.put(info + 12, a)
    g.put(shot + 5624, 1)
    g.put(shot + 4984, bits(21))
    g.stub(0x4A30DC, lambda *_: 1)
    g.stub(
        0x4A3164,
        lambda obj, i, *_: g.cpu.reg_write(
            arm.UC_ARM_REG_S0, bits({7: 20, 11: 5}.get(i, 60))
        ),
    )
    g.run(0x47B34C, shot)
    assert g.get(shot + 5624) == (1 if level else 2)


def charging(image):
    g = Hunt(image, "iron_hammer", focus=2)
    assert g.run(0x1175564, g.actor) == 54
    # GU skill 152 takes the native path (60 / 1.25), never both paths.
    mask = g.get(g.eq + 396) + 988 + (152 // 32) * 4
    g.put(mask, g.get(mask) | 1 << (152 % 32))
    assert g.run(0x1175564, g.actor) == 48
    for level, native in ((0, 0), (0, 1), (3, 1)):
        threshold = 51 if level else 60
        g = Hunt(image, "iron_bow", focus=level, minds_eye=native, razor_sharp=native)
        a = g.actor
        g.run(0x11B7674, a, 1)
        assert number(g.cpu.reg_read(arm.UC_ARM_REG_S0)) == threshold
        for elapsed in (threshold - 1, threshold, threshold * 2, 240):
            g.set_timer(11124, elapsed)
            assert g.run(0x11B88CC, a) == min(2, elapsed // threshold)
        ranged(g, native)
    g = Hunt(image, "iron_lbg", focus=3)
    g.stub(
        0x282870,
        lambda actor, i, *_: g.cpu.reg_write(
            arm.UC_ARM_REG_S0, bits({17: 60, 18: 120, 19: 180}[i])
        ),
    )
    for elapsed, stage in ((51, 1), (52, 2), (103, 3), (154, 4)):
        g.set_timer(11124, elapsed)
        g.run(0x118D1B4, g.actor)
        assert g.half(g.actor + 11122) & 7 == stage
    print(
        "Hammer, bow, bowgun charging, range, actual ammo spend and native priority passed"
    )


def capacity(g, extra=1):
    a, limit = g.actor, g.native_capacity + extra
    assert g.half(a + 11140) == limit and g.ammo() == 2
    g.put(a + 11136, 0)
    # Keep GU's 29B7D4 -> 30225C -> vtable +1544 path. Restore the
    # uPlayerQuest parent normally linked at boot, isolating model and meal setup.
    assert g.get(g.table + 1544) == {9: 0x11B1350, 14: 0x11DD69C}[g.kind]
    g.put(g.run(g.get(g.table + 20)) + 16, 0x1886BB8)
    for slot in (308, 884, 1260, 1536, 1848):
        g.put(g.table + slot, g.noop)
    for pc in (0x281998, 0x2864D4, 0x2864E0, 0x27B918, 0x29CEC4, 0x2A6760):
        g.stub(pc, lambda *_: 0)
    g.put(0x18581C8, g.alloc(128))
    g.run(INIT_HUNTER, a)
    if g.kind == 9:
        assert g.ammo() == g.half(a + 11140) == limit, (g.ammo(), g.half(a + 11140), limit)
        assert g.cpu.mem_read(a + 11139, 1)[0] == limit
        g.run(0x2AD4F4, a, -limit)
        g.run(0x11B1350, a, 2)
        g.run(0x2AD4F4, a, 0)
        assert g.ammo() == 0
        g.run(0x2AD4F4, a, 1)
        assert g.ammo() == 1
        # A full reload reads the expanded limit through vtable +464.
        g.cpu.reg_write(arm.UC_ARM_REG_R4, a)
        g.run(0x11ACE0C, until=0x11ACE28)
    else:
        # Keep GU's 3/5 phial loads. A second load can reach six.
        assert g.ammo() == 0
        for pc in (0x282FD8, 0x2A8D10):
            g.stub(pc, lambda *_: 0)
        for stage, loaded in ((1, 5), (0, 3), (0, 6)):
            if loaded < limit:
                g.put(a + 11136, 0)
            g.put(a + 4, 0)
            g.put(a + 10112, 80)
            g.run(0x11D6DCC, a, stage)
            assert g.ammo() == loaded
    assert g.ammo() == limit
    for _ in range(3):
        g.run(0x2AD4F4, a, 0)
        assert g.half(a + 11140) == limit and g.ammo() == limit
    g.run(0x2AD4F4, a, -1)
    assert g.ammo() == limit - 1


def gauges(image):
    for weapon, base, extra in (
        ("iron_gl", 5, 0),
        ("iron_gl", 5, 1),
        ("wide_gl", 2, 1),
        ("long_gl", 3, 1),
    ):
        order = ("plugin", "sdk") if weapon == "wide_gl" else ("sdk", "plugin")
        gl = Hunt(image, weapon, order, capacity_boost=extra)
        assert gl.native_capacity == base
        capacity(gl, extra)
        gl.run(0x27A858, gl.actor)
        assert gl.half(gl.actor + 11140) == base
    print("Gunlance quest start, display, partial/full reloads and teardown passed")
    for name, lv in (
        ("iron_ls", 1),
        ("iron_db", 2),
        ("iron_cb", 3),
        ("iron_ig", 3),
        ("iron_sa", 1),
    ):
        skills = {}
        if name == "iron_cb":
            skills.update(capacity_boost=1, recovery_up=3, horn_maestro=2)
        g = Hunt(
            image,
            name,
            focus=lv if name != "iron_ig" else 0,
            power_prolonger=lv if name != "iron_sa" else 0,
            **skills,
        )
        a = g.actor
        if name == "iron_sa":
            for _ in range(20):
                g.cpu.reg_write(arm.UC_ARM_REG_S0, bits(1))
                g.run(0x11A7968, a)
            assert g.get(a + 13100) == 21
            g.cpu.reg_write(arm.UC_ARM_REG_S0, bits(-10))
            g.run(0x11A7968, a)
            assert g.get(a + 13100) == 11
            continue
        if name == "iron_ig":
            powered, unchanged = (13096, 13100, 13104), (13108, 13140, 13144)
            update = 0x11D2DFC
        elif name == "iron_db":
            g.put(a + 13168, 1)
            g.run(0x11C1454, a, 0, 0)  # actual move table, 20 gauge
            assert g.get(a + 10112) == 22
            g.put(a + 13168, 0)
            g.set_timer(13136, 50)
            g.run(0x11C11D0, a)
            assert g.timer(13136) == 49
            g.put(a + 13168, 2)
            powered, unchanged = (13136,), (13144,)
            update = 0x11C11D0
        else:
            g.run(0x2A309C, a, 20)
            if name == "iron_ls":
                assert g.get(a + 10112) == 21
                g.put(a + 13104, 2)
                powered, unchanged = (13100,), (13108, 13120)
                update = 0x119EEF0
            else:
                assert g.get(a + 10112) == 24
                capacity(g)
                g.run(0x2AD4F4, a, 1)
                g.put(a + 13124, 1)
                powered, unchanged = (13100,), (13144,)
                update = 0x11DD730
        for field in powered + unchanged:
            g.set_timer(field, 50)
        g.run(update, a)
        for field in powered:
            assert (
                abs(g.timer(field) - (50 - 100 / (100 + (0, 10, 20, 40)[lv]))) < 0.001
            )
        for field in unchanged:
            assert g.timer(field) == 49
        if name == "iron_cb":
            # The real update rewrote the ceiling to five before clamping.
            assert g.ammo() == g.half(a + 11140) == 6
            g.put(a + 13132, 1)
            g.put(a + 11140, 7)
            g.set_timer(13104, 50)
            g.run(update, a)
            assert g.half(a + 11140) == 7 and g.timer(13104) == 49
            # 11DE200 is defense's recipient-only phial heal. Even with
            # Horn Maestro on this loadout it must have no performer bonus.
            assert 0x11DE200 in g.hooks
            g.stub(0x2864D4, lambda *_: 0)
            g.put(a + 5078, 50 | 150 << 16)
            g.run(0x11DE170, a, 2, 2, 0)
            assert g.half(a + 5078) == 76
    print("Weapon gauge gain, powered-state timers, shell and phial capacity passed")


def melody_companion(g):
    # Keep 278460, 2AFF84, 112A030, the song tables and hunter HP
    # settlement. Replace only UI, companion discovery and Palico HP.
    for pc in (0x65DCE4, 0x65DD24, 0x2A3FDC, 0x259124, 0x258FFC, 0x1126618):
        g.stub(pc, lambda *_: 0)
    cat, table, hp = g.alloc(16000), g.alloc(1600), g.alloc(4)
    received = []
    g.put(cat, table)
    g.put(cat + 13096, g.alloc(1600))
    g.put(cat + 5078, 1)
    g.put(table + 520, 0x26941C)
    g.put(table + 1264, hp)
    g.stub(hp, lambda actor, amount, *_: received.append(amount))
    g.stub(0x259058, lambda *_: cat)
    return cat, received


def melodies(image):
    for level, recovery in ((0, 0), (1, 0), (2, 0), (0, 3), (2, 3)):
        g = Hunt(image, "iron_hh", horn_maestro=level, recovery_up=recovery)
        a = g.actor
        _, received = melody_companion(g)
        g.put(a + 4180, 0)
        g.put(a + 5078, 50 | 150 << 16)
        data = g.get(g.get(g.tables + 456) + 108)
        original = bytes(g.cpu.mem_read(data, 52 * 16))

        def play(score, sender=-1, g=g):
            g.run(0x278460, g.manager, score, 0xFFFF, 0, sender & 0xFFFFFFFF)

        play(2)
        assert g.timer(10752) == g.timer(10868) == 7200 + 720 * level
        g.put(a + 10328, 2)
        g.set_timer(10752, 20)
        play(2)
        assert g.timer(10752) == 5420 + 540 * level
        play(2)
        assert g.timer(10752) == 7200 + 720 * level
        for score, amount in ((25, 10), (27, 20), (27 | 0x80, 25), (65, 10)):
            g.put(a + 5078, 50 | 150 << 16)
            play(score)
            played = amount * (10 + level) // 10
            adjusted = played * (10 + recovery) // 10
            assert g.half(a + 5078) == 50 + adjusted, (
                level,
                recovery,
                score,
                g.half(a + 5078),
            )
            assert (
                received[-1] == played
            )  # Palico never inherits the hunter's Recovery Up
        g.put(a + 5078, 50 | 150 << 16)
        g.put(a + 10328, 0)
        g.set_timer(10752, 0)
        g.set_timer(10868, 0)
        play(2, 1)
        play(25, 1)
        assert g.timer(10752) == 7200
        assert g.half(a + 5078) == 60 + recovery and received[-1] == 10
        g.stub(0x2864D4, lambda *_: 0)
        g.run(0x2A4804, a, 20)
        assert g.half(a + 5078) == 80 + 3 * recovery
        # The self-only art bypasses 278460. The iron horn's health song
        # raises both current and maximum HP by 30, not an immediate heal.
        g.stub(0x227B3C, lambda *_: 0)
        g.put(a + 5078, 50 | 100 << 16)
        g.put(a + 10328, 0)
        g.set_timer(10752, 0)
        g.run(0x11C9FC8, a, 0)
        assert g.timer(10752) == 7200 + 720 * level
        assert g.timer(10760) == 10800 + 1080 * level
        assert g.half(a + 5078) == 80 and g.half(a + 5080) == 130
        assert bytes(g.cpu.mem_read(data, 52 * 16)) == original
        print(
            f"Horn Lv{level}, Recovery Up Lv{recovery}: local, companion, remote and item passed"
        )


def remote_melodies(image):
    from unittest.mock import patch

    import inspect_room_profile as room
    from room_transport import deliver

    class HornReplay(room.ProfileReplay):
        grid_hooks = room.ProfileReplay.grid_hooks | HOOKS
        inline_hooks = room.ProfileReplay.inline_hooks | grid_hooks

    def endpoint(order):
        with patch.object(room, "ProfileReplay", HornReplay):
            return room.Endpoint(
                image, order, fixtures=False, weapons=False, before_select=equipment_pack()
            )

    def equip(g, level, recovery):
        parts = [
            {
                "id": 2,
                "equipment": "weapon_test_head",
                "armor_level": 1,
                "sockets": {str(i + 1): "horn_maestro" for i in range(level)},
            },
            {
                "id": 3,
                "equipment": "weapon_test_chest",
                "armor_level": 1,
                "sockets": {str(i + 1): "recovery_up" for i in range(recovery)},
            },
            {
                "id": 4,
                "equipment": "weapon_test_arms",
                "armor_level": 1,
                "sockets": {
                    "1": "focus",
                    "2": "power_prolonger",
                    "3": "focus" if level == 2 else "power_prolonger",
                },
            },
            {
                "id": 5,
                "equipment": "weapon_test_waist",
                "armor_level": 1,
                "sockets": {str(i + 1): "artillery" for i in range(level)},
            },
        ]
        g.equip_file("iron_hh", extra=parts, armor={"head": 2, "chest": 3, "arms": 4, "waist": 5})

    def horn_route(peer):
        # Register netPlHornPowUp, then reuse this endpoint's synthetic route
        # with GU's horn procedure (+36 = 20B788) after the equipment exchange.
        g = peer.g
        g.run(0x7AEDCC, 0x185B278, 0x155A794, 0, 16, 0, 0, 0)
        g.put(0x185B278, 0x1742650)
        g.put(peer.procedure, 0x174337C)

    tx = endpoint(["plugin", "sdk"])
    # 227D68 recomputes the underlying Classic weapon before sending an outfit.
    levels, rows = tx.g.alloc(128), tx.g.alloc(3 * 20)
    tx.g.put(tx.g.tables + 180, levels)
    tx.g.put(levels + 100, 3)
    tx.g.put(levels + 108, rows)
    for i in range(3):
        tx.g.run(0x1200FC, rows + i * 20)
    tx.g.put(tx.g.classic + 28, 19 | (1 << 16))
    tx.g.cpu.mem_write(tx.g.classic + 1236, b"\x0c")
    profiles = [tx.send(details=False)]
    for level in (1, 2):
        equip(tx.g, level, 3)  # The performer's own Recovery Up must stay local.
        profiles.append(tx.send())
    horn_route(tx)

    def send(first, second, area=0):
        tx.g.put(tx.g.actor + 4180, area)
        tx.g.run(0x2038AC, tx.procedure, tx.g.actor, first, second)
        assert len(tx.sent) == 1
        target, song, flags = tx.sent.pop()
        assert target == 0x1040
        return song, flags

    normal = send(2, 25)
    boosted = send(2 | 0x100, 27 | 0x80)
    away = send(2, 25, area=1)

    def receive(recovery):
        rx = endpoint(["sdk", "plugin"])
        g = rx.g
        if recovery:
            equip(g, 1, recovery)
        for slot, packet in enumerate(profiles, 1):
            rx.receive(packet, slot, transport=True)
        g.stub(0x258EF0, lambda *_: 0)
        room.departure(rx)
        if recovery:
            enter_quest(g)
        else:
            assert g.snapshot()[1] == 0
            g.put(g.actor + 5064, 0)
        assert ({0x278460, 0x12AD80} | RECOVERY) <= g.hooks.keys()
        # Change every lobby slot, including Classic -> Lv1 and Lv2 -> Classic.
        # The identical pair of songs must use each slot's departure levels.
        for slot, packet in enumerate(profiles[1:] + profiles[:1], 1):
            rx.receive(packet, slot, transport=True)
        horn_route(rx)
        cat, received = melody_companion(g)
        g.put(0x1899458, g.alloc(18000))  # 20B8BC reads the healing notice ID.
        for pc in (0x3A5ED0, 0x554278):
            g.stub(pc, lambda *_: 0)
        table, noop = g.alloc(2240), g.alloc(4)
        g.cpu.mem_write(table, bytes(g.cpu.mem_read(VTABLES[12], 2240)))
        g.stub(noop, lambda *_: 0)
        for offset in (924, 940, 960, 1472):
            g.put(table + offset, noop)
        g.put(g.actor, table)
        g.put(g.actor + 5068, 1)

        def check(slot, packet, duration, heal):
            received.clear()
            g.put(g.actor + 5078, 50 | 150 << 16)
            for member in (g.actor, cat):
                for field in (10328, 10752, 10868):
                    g.put(member + field, 0)
            deliver(g, rx.router, slot, *packet)
            for member in (g.actor, cat):
                assert number(g.get(member + 10752)) == duration, (
                    slot,
                    recovery,
                    member,
                )
            assert received == ([heal] if heal else []), (slot, recovery, received)
            hp = g.half(g.actor + 5078)
            assert hp == 50 + heal * (10 + recovery) // 10, (slot, recovery, hp)

        for slot, level in enumerate((0, 1, 2), 1):
            # Run GU's remote factory branch through 26FD90, including slot,
            # actor +5060 and cEquip +1292. Only allocation is simulated.
            actor = g.alloc(50000)
            g.put(actor, table)
            for reg, value in ((6, slot), (7, 0), (9, g.manager), (10, actor)):
                g.cpu.reg_write(arm.UC_ARM_REG_R0 + reg, value)
            g.run(0x275C1C, until=0x275D80)
            eq = g.manager + 1500 + 1376 * slot
            assert g.get(g.manager + 28 + 4 * slot) == actor
            assert g.get(actor + 5060) == eq and g.get(eq + 1292) == actor
            # Weapon controllers read their own departure profile even when
            # the receiver is Classic or changed the lobby loadout mid-quest.
            expected = ((0, 0, 0), (5, 5, 20), (10, 10, 10))[level]
            assert weapon_params(g, actor)[1:4] == expected
            assert g.ordnance_params(actor)[1::3] == (10 * level, 15 * level)
            assert weapon_params(g, g.actor)[1:4] == ((5, 5, 20) if recovery else (0, 0, 0))
            check(slot, normal, 7200 + 720 * level, 10 + level)
            # GU's boosted duration wins. Its stronger heal still uses both bonuses.
            check(slot, boosted, 9000, 25 * (10 + level) // 10)
            if level == 2:
                check(slot, away, 0, 0)
                g.put(eq + 1292, 0)  # Stale Lv2 binding must fall back to GU.
                assert weapon_params(g, actor) == (0,) * 9
                assert g.ordnance_params(actor) == (0,) * 5
                check(slot, normal, 7200, 10)
        print(
            f"Remote horn packets, frozen Classic/Lv1/Lv2 and Recovery Up Lv{recovery} passed"
        )

    receive(0)
    receive(3)


def weapon_panels(image):
    from inspect_room_profile import Endpoint, roster
    from panel_cases import LEFT, RIGHT, X, install_localized_tables, step

    tx = Endpoint(
        image, ["plugin", "sdk"], fixtures=False, weapons=False, before_select=equipment_pack()
    )
    rx = Endpoint(
        image, ["sdk", "plugin"], fixtures=False, weapons=False, before_select=equipment_pack()
    )
    install_localized_tables(rx.g)
    before = rx.g.snapshot(), rx.g.files.copy()
    frame, native = roster(rx)
    assert not frame() and native

    def send(name, *jewels):
        head = {
            "id": 2,
            "equipment": "weapon_test_head",
            "armor_level": 1,
            "sockets": {str(i): jewel for i, jewel in enumerate(jewels, 1)},
        }
        tx.g.equip_file(name, extra=[head], armor={"head": 2})
        rx.receive(tx.send(), transport=True)

    def hands(lines):
        return lines[lines.index("冰") + 1], lines[lines.index("毒") + 1]

    send("iron_db", "ice_attack", "poison_attack")
    piece = hands(step(tx.g, 0))
    total = hands(step(tx.g, X))
    assert hands(frame()) == total == ("15", "11")
    assert hands(frame(RIGHT)) == piece == ("12", "10")

    # Slot 60 is Stone S, not an elemental round. Use GU's item lookup.
    send("iron_lbg", "non_elemental_boost")
    overview = frame()
    assert overview[overview.index("攻击力") + 1] == "126"
    item = rx.g.run(0x279410, 0, 60)
    assert item == 164
    name = rx.g.string(rx.g.run(0xB84114, rx.g.get(0x18583AC), 2 * item))
    assert name in frame(LEFT)
    assert (rx.g.snapshot(), rx.g.files) == before
    print("Local and peer dual-blade values, internal shell names and raw bonus passed")


def verify(image):
    great_sword(image)
    charging(image)
    gauges(image)
    melodies(image)
    remote_melodies(image)
    weapon_panels(image)


if __name__ == "__main__":
    verify((ROOT / "research/mhgu/main.elf").read_bytes())
