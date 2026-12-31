"""Exercise GU 1.4 hit channels with the release skill pack and a synthetic hunter."""

import struct
from functools import cache

from pack_source import affixes, test_equipment
from verify_newtype import QUEST, ROOT, Replay, arm, damage_target, enter_quest, find_service

JEWELS = (
    "critical_boost",
    "partbreaker",
    "slugger",
    "stamina_thief",
    "airborne",
    "diversion",
    "normal_shots",
    "piercing_shots",
    "spread_shots",
    "special_ammo_boost",
    "heavy_artillery",
    "artillery",
)
PASSIVES = ("critical_element", "critical_status", "master_mounter")
HOOKS = {0x46FCDC, 0x470E70, 0x97DDC}
INLINE = {
    0x2B7C48,
    0x1772BC,
    0x1774F8,
    0x177C84,
    0x9E2C4,
    0x6C208,
    0x98070,
    0x11B8638,
    0xE6D98,
    0x11B0A44,
}
NATIVE = {
    "critical_boost": 3,
    "partbreaker": 3,
    "normal_shots": 1,
    "piercing_shots": 1,
    "stamina_thief": 1,
    "master_mounter": 1,
    "critical_element": 1,
}


@cache
def socket_pack():
    # Register only an empty test helmet. All skills and jewels come from skills.ntc.
    helmet = {
        "name": "Impact",
        "group": "impact",
        "slot": "head",
        "model": {"kind": 1, "row": 1},
        "stats": {"sockets": {i + 1: 4 for i in range(len(JEWELS))}},
    }
    return test_equipment("test-impact", {"impact": helmet})


def bits(value):
    return struct.unpack("<I", struct.pack("<f", value))[0]


class Hunt(Replay):
    grid_hooks = Replay.grid_hooks | HOOKS
    inline_hooks = Replay.inline_hooks | HOOKS

    def __init__(self, image, level, order, *, only=None):
        super().__init__(image, order, fixtures=False, weapons=False, before_select=socket_pack())
        levels = (
            only
            if only is not None
            else {name: level for name in JEWELS + PASSIVES if level}
        )
        sockets = [name for name in levels if name not in PASSIVES]
        stats = {name: n - int(name in sockets) for name, n in levels.items()}
        helmet = {
            "id": 2,
            "equipment": "impact",
            "armor_level": 1,
            "modifiers": affixes([
                {"stat": {"skill": name}, "operations": [{"op": "Add", "value": n}]}
                for name, n in stats.items()
                if n
            ]),
            "sockets": {str(i + 1): name for i, name in enumerate(sockets)},
        }
        self.equip_file("bherna_great_sword", armor={"head": 2}, extra=[helmet])
        assert self.snapshot()[1] == 1, self.logs
        self.eq = enter_quest(self)
        if level:
            assert (HOOKS | INLINE) <= self.hooks.keys(), (
                HOOKS | INLINE
            ) - self.hooks.keys()
            # Poison the second ARM word as on Switch. No other branch may enter it.
            for pc in INLINE:
                self.put(pc + 4, 0xE7F000F0)
        expected = {148, 149, 197} if level else set()
        expected.update({1: {112, 113, 173}, 3: {150, 177}}.get(level, set()))
        if only == NATIVE:
            expected = {112, 113, 149, 150, 173, 177, 197}
        skills = (
            91,
            112,
            113,
            114,
            138,
            148,
            149,
            150,
            172,
            173,
            175,
            176,
            177,
            194,
            197,
            199,
        )
        assert {i for i in skills if self.skill(self.eq, i)} == expected, (
            level,
            self.logs,
        )
        self.level = level
        self.table = self.alloc(2400)
        self.put(self.actor, self.table)
        noop = self.alloc(4)
        self.stub(noop, lambda *_: 0)
        for i in range(0, 2400, 4):
            self.put(self.table + i, noop)
        self.prepare_target()

    def prepare_target(self):
        self.put(self.table + 148, self.alloc(4))
        self.put(self.actor + 12, 1)
        self.put(self.actor + 11120, 100)
        self.other = self.alloc(50000)
        self.cpu.mem_write(self.other, bytes(self.cpu.mem_read(self.actor, 50000)))
        self.put(self.other + 5060, self.classic)
        self.cpu.mem_write(self.other + 4177, b"\x01")
        self.originals = self.trampolines
        self.target, self.status, self.vt, self.part, self.manager_hit, _ = (
            damage_target(self, self.table, native_affinity=True)
        )
        self.zone = self.run(0xBAB60, self.target, 0)
        self.cpu.mem_write(self.zone, bytes([100] * 10))
        self.put(self.target + 46576, 57)
        self.put(self.vt + 928, 0x6C208)
        self.put(self.vt + 932, 0x6C214)
        one = self.alloc(4)
        self.stub(one, lambda *_: 1)
        self.put(self.vt + 708, one)
        self.put(self.table + 508, one)
        for pc in (0x27C90C, 0x2864E0, 0x2864D4):
            self.stub(pc, lambda *_: 0)
        self.cpu.hook_del(self.traps.pop(0x173944))
        self.stub(0x173944, lambda *_: 100)
        self.stub(0x169548, lambda *_: self.cpu.reg_write(arm.UC_ARM_REG_S0, bits(1)))
        self.hit, self.point = self.alloc(512), self.alloc(48)
        self.put(self.manager + 32, self.other)
        for pc in (0x27B918, 0x81558, 0x813E0, 0x80EF8, 0x3A8D68):
            self.stub(pc, lambda *_: 0)

    def strike(
        self,
        *,
        owner=None,
        crit=0,
        roll=0,
        jump=False,
        reaction=0,
        element=0,
        stun=0,
        exhaust=0,
        projectile=False,
        flags=0x20020,
        cut=False,
        append=False,
    ):
        owner = owner or self.actor
        h, p, status = self.hit, self.point, self.status
        self.cpu.mem_write(h, bytes(512))
        self.put(h + 16, int(projectile))
        self.put(h + (112 if projectile else 12), owner)
        self.put(h + 48, flags)
        self.put(h + 56, 100 | reaction << 16)
        self.put(h + 64, int(jump) << 31 | int(cut))
        self.put(h + 72, element)
        self.put(h + 80, 30 if element else 0)
        self.cpu.mem_write(h + 86, bytes([stun, 0, 0, exhaust]))
        self.cpu.mem_write(h + 109, b"\x01")
        self.put(h + 144, (crit & 0xFFFF) | (roll << 16))
        self.put(h + 148, bits(1))
        self.put(h + 152, bits(1))
        self.put(h + 164, 40)
        if not append:
            self.put(self.target + 5168, 0)
            self.cpu.mem_write(status + 1160, bytes(64))
            for offset in (1234, 1240):
                self.cpu.mem_write(status + offset, bytes(2))
        self.run(
            0x170968, self.manager_hit, h, self.target, p, p + 16, p + 32, self.part, 0
        )
        assert self.get(h + 144) == (crit & 0xFFFF) | (roll << 16)
        assert bytes(self.cpu.mem_read(h + 86, 4)) == bytes([stun, 0, 0, exhaust])
        return tuple(self.half(status + offset) for offset in (1160, 1234, 1240))


def check_contacts(g):
    level = g.level
    positive = (125, 130, 135, 140)[level]
    buildup = (50, 60, 65, 70)[level]
    aerial = 130 if level else 100
    # The draw flag alone must not change affinity or the roll.
    g.stub(0x2AD190, lambda *_: 0xFFFFFFEC)
    g.stub(0x3021F4, lambda *_: 37)
    row = g.alloc(64)
    for owner, flags, expected in (
        (g.actor, 0x14, -20),
        (g.actor, 4, -20),
        (g.other, 0x14, -20),
    ):
        g.run(0x2B76CC, owner, g.hit, row, flags)
        assert g.get(g.hit + 144) == (37 << 16) | (expected & 0xFFFF)
    assert g.strike(crit=30, roll=29) == (positive, 0, 0)
    assert g.strike(crit=30, roll=30) == (100, 0, 0)
    assert g.strike(crit=-100) == (75, 0, 0)
    assert g.strike(crit=100, owner=g.other) == (125, 0, 0)
    # Great sword's element rate is 1.20. Neither airborne nor the raw
    # critical bonus should multiply the elemental or ailment channel.
    assert g.strike(crit=100, element=16)[0] == positive + (36 if level else 30)
    amounts = []
    observe = g.alloc(4)
    g.put(g.vt + 1036, observe)
    g.stub(observe, lambda *_: amounts.append(g.get(g.cpu.reg_read(arm.UC_ARM_REG_SP))))
    for flags in (1, 2, 4, 0x20000):
        assert g.strike(element=flags)[0] == 100 and amounts[-1] == 30
        assert g.strike(crit=100, element=flags)[0] == positive
        assert amounts[-1] == (36 if level else 30), (hex(flags), amounts[-1])
        assert (
            g.strike(crit=100, element=flags, owner=g.other)[0] == 125
            and amounts[-1] == 30
        )
    assert g.strike(crit=100, element=0x10000)[0] == positive and amounts[-1] == 30
    for shot in (False, True):
        assert g.strike(stun=50, exhaust=50, projectile=shot) == (100, buildup, buildup)
    g.cpu.mem_write(g.zone + 8, b"\0")
    assert g.strike(stun=50, exhaust=50) == (100, 0, buildup)
    g.cpu.mem_write(g.zone + 8, b"\x64")
    g.put(g.part + 8, 0x200 << 16)
    g.put(g.status + 1244, 0)
    assert g.strike(jump=True, element=16) == (aerial + 30, 0, 0)
    assert g.half(g.status + 1244) == (50 if level else 40)
    g.put(g.part + 8, 0)
    for reaction in (34, 35, 36, 73):
        assert g.strike(reaction=reaction)[0] == aerial
    assert g.strike(jump=True, stun=50, exhaust=50, owner=g.other, roll=99) == (
        100,
        50,
        50,
    )


def break_roster(g):
    # A sparse monster roster. Both parts have one ordinary break stage.
    roster, data, row = g.alloc(128), g.alloc(256), g.alloc(8)
    g.put(0x1851FE0, roster)
    g.put(roster + 28 + 5 * 4, g.target)
    g.put(g.target + 30192, data)
    g.put(data + 100, row)
    g.put(data + 140, 2)
    g.put(row, 0x010100)
    g.put(row + 4, 0x010101)
    tune = g.get(g.target + 30188)
    parts = g.get(tune + 104)
    g.cpu.mem_write(parts + 10, struct.pack("<H", 1000))
    return tune, parts


def cut_threshold(g, tune, parts):
    # A second cut threshold. Keep the actual 9D8B4 writes and row lookup.
    g.cpu.hook_del(g.traps.pop(0x710F0))
    channels = g.alloc(4)
    g.put(tune + 108, channels)
    g.put(channels, 0xFFFF00)
    g.put(parts, 1 << 16 | 1000)
    g.put(parts + 4, 0xFF00)
    g.put(g.vt + 564, g.get(g.vt + 708))
    g.put(g.vt + 1036, 0x9D8B4)


def check_break(g):
    tune, parts = break_roster(g)
    for stage in (0, 1):
        g.put(g.status + 880, 1000)
        g.put(g.status + 956, 1000 << 16 | stage)
        assert g.strike()[0] == 100
        g.run(0x97DDC, g.target)
        assert g.get(g.status + 880) == 900
        assert g.half(g.status + 958) == 900 - (0 if stage else 10 * g.level)
    cut_threshold(g, tune, parts)
    bonus = 10 * g.level
    for owner, extra in ((g.actor, bonus), (g.other, 0)):
        g.put(g.status + 880, 1000)
        g.put(g.status + 956, 1000 << 16)
        g.put(g.status + 960, 1000)
        g.strike(owner=owner, cut=True, roll=99)
        assert g.half(g.status + 1176) == 100
        g.run(0x97DDC, g.target)
        assert g.get(g.status + 880) == 900
        assert g.half(g.status + 958) == g.half(g.status + 960) == 900 - extra
    check_direct(g, bonus)

    # Different hunters contribute to stagger and cut independently.
    if g.level in (1, 2):
        check_mixed_break(g, bonus)
        g.put(g.status + 880, 1000)
        for i in (0, 1):
            g.put(g.part + 8, i)
            g.put(g.status + 956 + i * 12, 1000 << 16)
            g.strike(append=bool(i))
        g.put(g.part + 8, 0)
        g.run(0x97DDC, g.target)
        assert g.get(g.status + 880) == 800
        assert g.half(g.status + 958) == g.half(g.status + 970) == 900 - bonus


def direct_queue(g, actor):
    # Use the actual DirectHit service, with and without GU's hit marker.
    direct = g.get(find_service(g, b"mhgu::HunterHitV1", b"HIT1") + 20)
    party = find_service(g, b"mhgu::HunterPartyV1", b"HPT1")
    g.put(g.table + 20, g.get(0x1749A88 + 20))
    g.put(g.run(g.get(g.table + 20)) + 16, 0x1886BB8)
    target, request, key = (g.alloc(n) for n in (16, 28, 12))
    g.cpu.mem_write(target, struct.pack("<IIHHBBB", g.target, g.status, 57, 0, 1, 0, 0))
    assert g.run(g.get(party + 4), actor, key)
    owner_slot = g.cpu.mem_read(key + 8, 1)[0]

    def reset(stage=0):
        g.run(0x9D67C, g.target)
        g.put(g.target + 5164, bits(1))
        g.put(g.target + 5168, 0)
        g.cpu.mem_write(g.status + 23856, b"\xff\xff")
        g.put(g.status + 880, 1000)
        g.put(g.status + 956, 1000 << 16 | stage)
        g.put(g.status + 960, 1000)

    def burst(issuer=key, mark=False, slot=owner_slot, amount=100, accepted=None):
        g.cpu.mem_write(request, struct.pack(
            "<3fHBBHBxII", 1., 2., 3., amount, 0, slot, 9, mark, 0, 0
        ))
        assert g.run(direct, target, issuer, request) == (amount if accepted is None else accepted)

    return key, reset, burst


def check_direct(g, bonus):
    key, reset, burst = direct_queue(g, g.actor)
    stale = g.alloc(12)
    g.cpu.mem_write(stale, bytes(g.cpu.mem_read(key, 12)))
    g.put(stale + 4, g.get(key + 4) + 1)

    def settle(hp, part, cut=0):
        g.run(0x97DDC, g.target)
        actual = (1000 - g.get(g.status + 880), 1000 - g.half(g.status + 958),
                  1000 - g.half(g.status + 960))
        assert actual == (hp, part, cut), (bonus, actual, hp, part, cut)

    for stage in (0, 1):
        for mark in (False, True):
            reset(stage)
            burst(mark=mark)
            assert not g.get(g.target + 5168)
            settle(100, 100 if stage else 100 + bonus)
    for issuer, slot in ((0, 0), (stale, 0), (key, 1)):
        reset()
        burst(issuer, slot=slot)
        settle(100, 100)
    # Apply the bonus to the amount accepted after quest defense.
    reset()
    g.put(g.status + 904, bits(0.5))
    burst(accepted=50)
    settle(50, 50 + bonus // 2)
    g.put(g.status + 904, bits(1))
    # 9D6F8 writes general damage to 126/127, but 988DC and 98910 only
    # grant the typed break multiplier to rows whose primary type is 0 or 1.
    tune = g.get(g.target + 30188)
    channels, parts = g.get(tune + 108), g.get(tune + 104)
    for kind in (126, 127):
        reset()
        g.put(channels, 0xFFFF00 | kind)
        g.put(parts + 4, 0xFF00 | kind)
        burst()
        settle(100, 100 + bonus, 100)
    g.put(channels, 0xFFFF00)
    g.put(parts + 4, 0xFF00)
    # Keep the ordinary hit's typed channel separate in both submission orders.
    for first in (True, False):
        reset()
        if first:
            burst()
        g.strike(owner=g.other, append=True, cut=True, roll=99)
        if not first:
            burst()
        settle(200, 200 + bonus, 100)
    reset()
    g.strike(append=True, cut=True)
    burst(stale)
    settle(200, 200 + bonus, 100 + bonus)
    # An abandoned GU batch must not enhance the next one.
    reset()
    burst()
    reset()
    burst(amount=0)
    burst(stale)
    settle(100, 100)


def check_mixed_break(g, bonus):
    def reset():
        g.put(g.status + 880, 1000)
        g.put(g.status + 956, 1000 << 16)
        g.put(g.status + 960, 1000)

    # Give the other hunter the actual native skill, leaving the local set alone.
    word = g.get(g.classic + 396) + 988 + 4 * (177 // 32)
    original = g.get(word)
    for native in (0, 1):
        g.put(word, original | native << (177 % 32))
        assert g.run(0x2864C4, g.other, 177) == native
        remote = 100 + 30 * native
        for first in (g.actor, g.other):
            for local_cut, remote_cut in ((True, True), (True, False), (False, True)):
                reset()
                g.strike(
                    owner=first,
                    cut=local_cut if first == g.actor else remote_cut,
                    roll=99,
                )
                assert g.get(g.target + 5168) & 255 == (
                    native if first == g.other else 0
                )
                second = g.other if first == g.actor else g.actor
                g.strike(
                    owner=second,
                    cut=remote_cut if second == g.other else local_cut,
                    append=True,
                    roll=99,
                )
                assert g.get(g.target + 5168) & 255 == native
                g.run(0x97DDC, g.target)
                assert g.get(g.status + 880) == 800
                assert g.half(g.status + 958) == 1000 - (100 + bonus) - remote
                assert (
                    g.half(g.status + 960)
                    == 1000 - (100 + bonus) * local_cut - remote * remote_cut
                )
    # A native contributor must not boost a hit excluded by hit+50 bit 0.
    reset()
    g.strike(flags=0x30020, cut=True)
    g.strike(owner=g.other, append=True, cut=True, roll=99)
    g.run(0x97DDC, g.target)
    assert g.get(g.status + 880) == 800
    assert g.half(g.status + 958) == g.half(g.status + 960) == 770
    # 170968 -> 173A24 clears +5168 even when the alternate role deals zero.
    # Also cover mixed damage: a native 125-point crit contributes 162.5.
    role = g.get(g.other + 5068)
    for mixed in (False, True):
        reset()
        g.strike(cut=True)
        if mixed:
            g.strike(owner=g.other, append=True, cut=True, crit=100)
            assert g.get(g.target + 5168) & 255 == 1
        g.put(g.other + 5068, role | 4)
        assert g.run(0x27C6F8, g.other) == 1
        g.strike(owner=g.other, append=True, roll=99)
        g.put(g.other + 5068, role)
        assert g.get(g.target + 5168) & 255 == 0
        g.run(0x97DDC, g.target)
        assert g.get(g.status + 880) == 900 - 125 * mixed
        assert (
            g.half(g.status + 958)
            == g.half(g.status + 960)
            == 900 - bonus - 163 * mixed
        )
    g.put(word, original)
    # The next batch starts empty.
    reset()
    g.strike(owner=g.other, cut=True, roll=99)
    g.run(0x97DDC, g.target)
    assert g.half(g.status + 958) == g.half(g.status + 960) == 900

    # Dropping the binding or changing quests before commit invalidates the batch.
    for field, value in ((g.eq + 1292, 0), (QUEST + 164, g.alloc(300))):
        reset()
        g.strike(cut=True)
        old = g.get(field)
        g.put(field, value)
        g.run(0x97DDC, g.target)
        g.put(field, old)
        assert g.get(g.status + 880) == 900
        assert g.half(g.status + 958) == g.half(g.status + 960) == 900


def check_threat(g):
    # Restore the actual credit calculation after the stationary target's observer.
    g.cpu.hook_del(g.traps.pop(0x9DD40))
    for pc in (0xBAD44, 0xC4194):
        g.stub(pc, lambda *_: 0)
    for owned, slot in ((True, 0), (False, 0), (True, 1)):
        g.put(g.target + 29728, int(owned))
        score = g.status + 596 + 4 * slot
        g.put(score, 0)
        g.run(0x9DD40, g.target, 0, slot, 20, 0)
        assert g.get(score) == (900 if owned and slot == 0 and g.level else 450)


def projectile(g, kind, owner, category=42):
    obj, desc = g.alloc(6000), g.alloc(64)
    g.put(obj + 4972, desc)
    g.put(desc + 4, category)
    g.put(desc + 8, kind)
    g.put(desc + 12, owner)
    g.put(obj + 5088, 100)
    g.put(obj + 5540, bits(1))
    g.put(obj + 5544, bits(1))
    return obj


def check_shots(g):
    normal = (100, 110, 120, 120)[g.level]
    spread = (100, 110, 115, 115)[g.level]
    # Give the hunter a 75-row GU ammo table with just one internal round.
    rows = g.alloc(900)
    g.put(g.eq + 1060, rows)
    g.put(rows + 12 * 33 + 4, 0x11)

    def bullet(kind, slot=0, owner=g.actor):
        obj = projectile(g, kind, owner)
        g.put(owner + 11128, slot)
        g.run(0x46FCDC, obj, owner)
        g.put(owner + 11128, 0)
        g.run(0x470E70, obj)
        assert g.get(obj + 5540) == bits(1)
        return g.half(obj + 5088)

    assert [bullet(k) for k in range(12)] == [normal] * 6 + [spread] * 3 + [100] * 3
    assert bullet(33, 33) == normal and bullet(33, 0) == 100
    assert bullet(6, owner=g.other) == 100
    g.stub(0x2ACFB8, lambda *_: 0)
    g.stub(0x282870, lambda *_: g.cpu.reg_write(arm.UC_ARM_REG_S0, bits(1)))

    def arrow(kind, mode=0, owner=g.actor):
        g.cpu.mem_write(g.hit, bytes(512))
        g.put(g.hit + 56, 100)
        g.cpu.reg_write(arm.UC_ARM_REG_S0, bits(1))
        g.run(0x11B7AF4, owner, g.hit, 12, 0, 1, mode, kind, 1, 1, 1)
        return g.half(g.hit + 56)

    assert [arrow(k) for k in (1, 5, 6, 10, 11, 15, 16, 20)] == [
        normal,
        normal,
        spread,
        spread,
        normal,
        normal,
        100,
        100,
    ]
    assert arrow(34, 1) == normal
    # With coating 11, melee leaves hit+156 in R6. This is not an arrow type.
    for value in (1, 6, 11):
        g.cpu.mem_write(g.hit, bytes(512))
        g.put(g.hit + 56, 100)
        g.put(g.hit + 156, value)
        g.cpu.reg_write(arm.UC_ARM_REG_S0, bits(1))
        g.run(0x11B7AF4, g.actor, g.hit, 11, 1, 1, 255, 255, 1, 1, 1)
        assert g.half(g.hit + 56) == 100
    for mode in (2, 5):
        assert arrow(6, mode) == spread and arrow(16, mode) == spread
        assert arrow(1, mode) == (100, 121, 138, 138)[g.level]
        assert arrow(6, mode, g.other) == 100


def check_ordnance(g):
    artillery = 100 + 10 * g.level
    siege = (100, 150, 200, 200)[g.level]
    rate = g.alloc(4)
    g.put(rate, bits(2))
    assert g.run(0xE6D78, 3, rate) == 1 and g.get(rate) == bits(1.3)
    g.stub(0x4A3060, lambda *_: 0xFFFFFFFF)
    g.stub(0x4A30DC, lambda *_: 100)
    g.stub(0x4A2ED0, lambda *_: g.cpu.reg_write(arm.UC_ARM_REG_S0, bits(1)))
    for owner in (g.actor, g.other):
        expected = artillery if owner == g.actor else 100
        bonus = expected - 100
        assert g.ordnance_params(owner) == (
            siege - 100 if owner == g.actor else 0, bonus, bonus, bonus,
            (0, 15, 30, 50)[g.level] if owner == g.actor else 0,
        )
        for function, kind, category in (
            (0x462DA8, 0, 28),
            (0x466C54, 0, 31),
            (0x466C54, 2, 31),
            (0x47631C, 0, 0),
            (0x47631C, 9, 0),
        ):
            obj = projectile(g, kind, owner, category)
            g.put(obj + 5112, 30)
            g.run(function, obj)
            damage = (siege if owner == g.actor else 100) if category else expected
            assert g.half(obj + 5088) == damage, (hex(function), g.half(obj + 5088))
            assert g.half(obj + 5112) == 30
        for kind in (9, 10, 11, 12, 63, 64, 79):
            obj = projectile(g, kind, owner)
            g.run(0x4718CC, obj)
            assert g.half(obj + 5088) == (expected if 9 <= kind <= 11 else 100)
        # Only the impact phial's damage should change. The contact later
        # handles the phial's KO and exhaust through its normal channels.
        output = g.alloc(4)
        g.put(g.get(owner + 5060) + 800, 100)
        g.put(g.hit + 56, 100)
        g.cpu.mem_write(g.hit + 86, bytes([50, 0, 0, 20]))
        g.run(0x11E01A0, owner, 0, g.hit, output, output + 2, output + 3)
        assert bytes(g.cpu.mem_read(output, 4)) == bytes([expected, 0, 50, 20])

    g.stub(g.trampolines.get(0x2AD288, 0x2AD288), lambda *_: 0)
    for pc in (0x2A063C, 0x282850, 0x11AA480):
        g.stub(pc, lambda *_: 0)
    g.cpu.hook_del(g.traps.pop(0x282870))
    g.stub(
        0x282870,
        lambda actor, i, *_: g.cpu.reg_write(
            arm.UC_ARM_REG_S0, bits(0.5 if i == 9 else 10)
        ),
    )
    for owner in (g.actor, g.other):
        ticks = (600, 510, 420, 300)[g.level] if owner == g.actor else 600
        for variant in (0, 2):
            g.run(0x11B086C, owner, variant)
            assert g.get(owner + 13096) == bits(ticks // 2 if variant else ticks)


def check_native(image):
    # Native skill 177 also needs direct-queue settlement, without installing
    # the ordinary physical, ailment or projectile modifiers.
    g = Hunt(image, 0, ["plugin", "sdk"], only=NATIVE)
    assert 0x97DDC in g.hooks and 0x1774F8 not in g.hooks
    assert g.strike(crit=100, element=16, stun=50, exhaust=50) == (176, 50, 60)
    g.put(g.eq + 1060, g.alloc(900))
    for kind in (0, 3, 6):
        obj = projectile(g, kind, g.actor)
        g.run(0x46FCDC, obj, g.actor)
        g.run(0x470E70, obj)
        assert g.half(obj + 5088) == (100 if kind == 6 else 110)
    cut_threshold(g, *break_roster(g))
    check_direct(g, 30)


def verify(image):
    stock = Replay(image, ["sdk"], fixtures=False)
    assert not (HOOKS | INLINE).intersection(stock.hooks)
    assert stock.ordnance_params(stock.actor) == (0,) * 5
    check_native(image)
    print("Impact SDK alone and native-only equipment passed")
    for level in range(4):
        order = ["plugin", "sdk"] if level % 2 else ["sdk", "plugin"]
        g = Hunt(image, level, order)
        check_contacts(g)
        check_break(g)
        check_threat(g)
        check_shots(g)
        check_ordnance(g)
        # Release the quest binding and return to Classic with the same actor.
        g.run(0x27A858, g.actor)
        g.put(g.actor + 5060, g.classic)
        assert g.ordnance_params(g.actor) == (0,) * 5
        assert g.strike(crit=100, jump=True, stun=50, exhaust=50) == (125, 50, 50)
        print(
            f"Impact Lv{level}: contacts, break, threat, shots, ordnance passed ({order})"
        )


if __name__ == "__main__":
    verify((ROOT / "research/mhgu/main.elf").read_bytes())
