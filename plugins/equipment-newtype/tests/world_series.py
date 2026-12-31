"""Exercise armor thresholds in the release NROs with GU 1.4's own calculators."""

import struct
from functools import cache

from pack_source import affixes, CONTENT, read_pack, test_equipment
from panel_cases import start_ui
from verify_newtype import ROOT, NX, Replay, arm, enter_quest
import world_condition as conditions
import world_impact as impact

SLOTS = ("head", "chest", "arms", "waist", "legs")


@cache
def armor():
    # Retain the production IDs, names, thresholds and rewards. Stand-in armor
    # has neutral stats so individual skills cannot mask a broken set bonus.
    sets = read_pack(CONTENT / "armor.yaml")["definitions"]["series"]
    items = {}
    for key, entry in sets.items():
        entry["members"] = entry["members"][:5]
        for i, name in enumerate(entry["members"]):
            assert name == f"a{key[1:]}_{i}", (key, name)
            item = {
                "slot": SLOTS[i],
                "group": key,
                "name": name,
                "model": {"kind": i + 1, "row": 1},
                "stats": {"defense": 100},
            }
            if key in ("s1074", "s617") and i == 0:
                item["stats"]["skills"] = {"heroics": 2}
            if key == "s1110" and i == 0:
                # Keep both the movement and recovery hooks enabled, as on the live outfit.
                item["stats"]["skills"] = {"earplugs": 1, "quick_sheath": 2}
            items[name] = item
    return test_equipment("armor-test", items, series=sets)


def wear(g, rows, weapon="bherna_great_sword", skills=None):
    pieces = [
        dict(id=n + 2, equipment=f"a{row}_{n}", armor_level=1)
        for n, row in enumerate(rows)
    ]
    if skills:
        pieces[0]["modifiers"] = affixes([
            {"stat": {"skill": name}, "operations": [{"op": "Add", "value": n}]}
            for name, n in skills.items()
        ])
    g.equip_file(weapon, extra=pieces, armor=zip(SLOTS, range(2, 2 + len(pieces))))


class Hunt(conditions.Hunt):
    grid_hooks = conditions.Hunt.grid_hooks | impact.Hunt.grid_hooks | {0x2F2FA0, 0x2F4648, 0x2F6458}
    inline_hooks = conditions.Hunt.inline_hooks | impact.Hunt.inline_hooks | grid_hooks
    strike = impact.Hunt.strike

    def __init__(self, image, *rows, reverse=False, production=False):
        order = ["plugin", "sdk"] if reverse else ["sdk", "plugin"]
        if production:
            from verify_armor_switch import armor_catalog

            Replay.__init__(self, image, order, fixtures=False)
            raw = (self.rom_root / "table/armorSeriesData.asd").read_bytes()
            armor_catalog(self, raw, self.tables, {3, *rows})
        else:
            Replay.__init__(
                self, image, order, fixtures=False, weapons=False, before_select=armor()
            )
        wear(self, rows)
        self.eq = enter_quest(self)
        self.prepare_hunter()
        self.table = self.get(self.actor)
        self.put(self.table + 548, 0x2AD6B8)
        self.put(self.actor + 10638, 80)
        self.cpu.mem_write(self.actor + 10057, b"\1")
        self.stub(0x27BCD0, lambda *_: 1)

    def contact(self):
        impact.Hunt.prepare_target(self)
        self.put(self.monsters + 28, self.target)
        for at in [
            self.target + 4180,
            self.target + 46585,
            self.target + 30290,
            self.status + 416,
        ]:
            self.cpu.mem_write(at, b"\1")
        self.put(self.status + 438, 1)

    def faint(self):
        self.health(0)
        self.tick()
        self.put(self.actor + 10352, self.get(self.actor + 10352) + 1)
        self.health(25)
        self.stamina(200)
        self.tick()


def throne(image):
    # Use the actual α/β resistances and Dreadking's two high-fire pieces.
    for rows, resistances in [
        ((633, 1066, 634, 1067), (14, -2, -8, 0, -2)),
        ((633, 1066, 634, 1067, 1066), (16, 10, 10, 10, 10)),
        ((633, 1066, 1067, 1067, 1066), (13, 10, 10, 10, 10)),
        ((1067, 1066, 1067, 1067, 1066), (10,) * 5),
    ]:
        count = sum(row in (1066, 1067) for row in rows)
        g = Hunt(image, *rows, reverse=count % 2 == 1, production=True)
        g.stub(0x2864E0, lambda *_: 0)  # No Palico defense-down immunity.
        g.recalc()
        assert struct.unpack("<5h", g.cpu.mem_read(g.eq + 844, 10)) == resistances
        assert g.skill(g.eq, 23) == (count >= 3)
        # GU checks ordinary and strong defense down separately.
        for field, timer in [(12852, 10440), (12854, 10444)]:
            g.cpu.mem_write(g.actor + field, struct.pack("<h", 60))
            g.run(0x2F2FA0, g.actor)
            assert g.get(g.actor + timer) == impact.bits(0 if count >= 3 else 10800)
    print("Throne: mixed α/β, resistance floors and both defense-down timers passed")


def condition(image):
    g = Hunt(image, 1044, 1044, 1044, 932, 932)
    a = g.actor
    assert g.half(a + 10628) == 0
    g.monster(0)
    g.tick()
    assert (g.half(a + 10628), g.half(a + 10636)) == (1, 80), (
        g.half(a + 10628),
        g.half(a + 10636),
    )
    g.tick(60)
    assert g.half(a + 10628) == 1
    for _ in range(4):
        g.run(0x2F4648, a, 1)
    assert g.half(a + 10628) == 4
    g.run(0x2F58B4, a, -80, 1)
    assert g.get(a + 10640) == impact.bits(3600)
    g.run(0x29EDF4, a)
    g.tick()
    assert g.recalc()[1] == 30, g.stats()
    g.put(a + 10640, 0)
    g.run(0x29EDF4, a)
    g.tick()
    assert g.half(a + 10628) == 0 and g.recalc()[1] == 0
    print(
        "Frenzy: GU application, growth, overcoming, affinity and delayed reinfection passed"
    )
    g = Hunt(image, 1074, 1074, 1074, reverse=True)
    for hp, active in [(46, False), (45, True), (35, True), (47, False)]:
        g.health(hp)
        assert bool(g.tick() & conditions.LOW) == active
        assert g.recalc()[0] == (63 if active else 60), g.stats()
    g = Hunt(image, 990, 990, 990)
    g.contact()
    g.put(g.actor + 10320, 0x4000)
    for hp, active in [(67, False), (66, True), (100, False)]:
        g.health(hp)
        g.tick()
        assert g.skill(g.eq, 185) == active
        assert g.run(0x2AD6B8, g.actor) == active
        assert g.recalc()[0] == (66 if active else 60), g.stats()
        assert (
            struct.unpack("<5h", g.cpu.mem_read(g.eq + 844, 10))
            == ((50 if active else 0),) * 5
        )
        assert g.get(g.actor + 10320) == (0x4200 if active else 0x4000)
        assert g.strike(element=16)[0] == (100 if active else 130)
        assert g.strike(element=128)[0] == 130
    # Run GU's own Dragonheart timer, then heal just above the threshold.
    # No additional quest tick should be required to get elemental damage back.
    g.run(0x2A451C, g.actor, -34, 0)
    assert g.skill(g.eq, 185) and g.half(g.actor + 5078) == 66
    g.cpu.reg_write(arm.UC_ARM_REG_R4, g.actor)
    g.run(0x29D740, until=0x29D898)
    assert g.get(g.actor + 10496) == impact.bits(30)
    g.run(0x2A4804, g.actor, 1)
    assert not g.skill(g.eq, 185) and g.half(g.actor + 5078) == 67
    assert g.get(g.actor + 10496) == 0 and g.get(g.actor + 10320) == 0x4000
    assert g.strike(element=16)[0] == 130
    print("GU dragon activation, five resistances and 45% heroics threshold passed")
    g = Hunt(image, 1060, 1060, 1060)
    g.monster(0)
    g.tick(1799)
    assert not g.skill(g.eq, 85) and not g.skill(g.eq, 139)
    g.tick()
    assert g.skill(g.eq, 85) and g.skill(g.eq, 139)
    g.check_cost(70)
    g.put(g.monsters + 28, 0)
    g.tick()
    assert not g.skill(g.eq, 85) and not g.skill(g.eq, 139)
    g = Hunt(image, 1253, 1253, 1253, 1253)
    assert g.get(g.actor + 5088) == impact.bits(600)
    g.stamina(150)
    g.health(23)
    g.tick()
    assert g.get(g.actor + 5088) == impact.bits(150) and g.half(g.actor + 5078) == 23
    g.faint()
    assert g.get(g.actor + 5088) == impact.bits(600) and g.half(g.actor + 5078) == 100
    print("Temporary native skills, stamina and post-faint refill passed")


def native(image):
    for ident, zones, drink, check, extra in [
        (930, (1, 2), 1024, 0x2A6B4C, (0, 10)),
        (928, (3, 4), 512, 0x2A6C68, (5, 0)),
    ]:
        g = Hunt(image, ident, ident, ident)
        g.stub(0x500818, lambda *_: area)
        g.stub(0x27B918, lambda *_: 0)
        for area in range(5):
            hot_or_cold = area in zones
            attack, defense = (75, 321) if hot_or_cold else (60, 301)
            g.put(g.actor + 10304, 0)
            assert g.recalc()[::6] == (attack, defense)
            assert g.run(check, g.actor) == (3 if hot_or_cold else 0)
            g.put(g.actor + 10304, drink)
            assert g.recalc()[::6] == (attack + extra[0], defense + extra[1])
    for count, step, cap in [(3, 50, 18), (5, 30, 30)]:
        g = Hunt(image, *([617] * count))
        bonus = g.alloc(4)
        g.stub(bonus, lambda *_: gain)
        g.put(g.table + 488, bonus)
        for gain in (0, 29, 49, 130, 810, 0):
            defense = g.recalc()[-1]
            g.tick()
            assert g.recalc()[0] == 60 + min(cap, defense // step)
        for health, defense_gain in [(30, 80), (100, 0)] * 2:
            g.health(health)
            g.tick()
            attack, defense = g.stats()[::6]
            assert defense == count * 100 + 1 + defense_gain
            assert attack == 60 + min(cap, defense // step) + (3 if health == 30 else 0)
    g = Hunt(image, 1048, 1048, 1048)
    g.contact()
    for _ in range(6):
        assert g.strike()[0] == 100
        g.tick(12)
    assert g.skill(g.eq, 87) and g.skill(g.eq, 136)
    g.run(0xDEE34, g.eq + 4)
    assert g.skill(g.eq, 87) and g.skill(g.eq, 136)
    assert g.strike()[0] == 106
    g.tick(1200)
    assert not g.skill(g.eq, 87) and not g.skill(g.eq, 136)
    assert g.strike()[0] == 100
    print(
        "Native climates, drink overlap, defense changes and temporary skill rebuild passed"
    )


def feather(image):
    from verify_series_fx import particle_scene

    g = Hunt(image, 1110, 1110, 1110)
    assert {0x29C03C, 0x29D018} <= g.hooks.keys()
    g.contact()
    g.put(g.scene + 73, 1)
    _, banks, units, _, _ = particle_scene(g, NX, [g.actor])
    g.tick()
    g.run(0x2A2560, g.actor, 0)
    g.tick(119)
    assert not units
    g.tick()
    assert len(units) == 1 and g.get(units[0] + 52) == banks[r"effect\nt_armor\feather"]
    g.run(0x2A2560, g.actor, 1)
    g.tick(299)
    assert g.strike()[0] == 120
    g.tick()
    assert any(g.get(u + 68) == 7 for u in units)  # Contact plume.
    assert g.strike()[0] == 120
    g.run(0x2F6458, g.actor, 16, 19)
    assert g.strike()[0] == 100
    print("Nightcloak: sheathe clock, back and impact particles, multi-hit and next action passed")


def contacts(image):
    from verify_series_fx import particle_scene

    g = Hunt(image, 926, 926, 926, 982, 982)
    start_ui(g)
    g.contact()
    g.put(g.scene + 73, 1)
    _, banks, units, _, _ = particle_scene(g, NX, [g.actor])

    def layers():
        return [(g.get(u + 52), g.get(u + 68)) for u in units]

    assert g.recalc()[1] == 0
    other = g.strike(owner=g.other, roll=99)
    assert other[0] == 100, other
    g.tick()
    assert g.recalc()[1] == 0
    for i in range(5):
        strike = g.strike()
        assert strike[0] == 100, strike
        g.strike()
        g.tick(12)
        assert g.recalc()[1] == (30 if i == 4 else 25), (i, g.stats())
    assert set(g.draw_ui()) == {"「连击的心得」发动", "「光鳞」发动"}
    assert layers() == [
        (banks[r"effect\nt_armor\chain"], 0),
        (banks[r"effect\nt_armor\scales"], 0),
    ]
    g.run(0x2A451C, g.actor, -40, 0)
    g.strike()
    g.tick()
    assert g.half(g.actor + 5078) == 80
    assert layers()[-1] == (banks[r"effect\nt_armor\scales"], 2)
    assert g.get(units[1] + 48) & 255 == 2
    assert "「光鳞」效果结束" in g.draw_ui()
    g.tick(301)
    assert g.recalc()[1] == 0
    assert g.draw_ui() == ["「连击的心得」效果结束"]
    g.faint()
    assert all(g.get(u + 48) & 255 == 2 for u in units)
    print(
        "GU contact: credited hunter, time gate, mixed series and scale recovery passed"
    )
    # Dragon scales heal through GU's HP callback. Defense feedback must never
    # reapply the low-health snapshot over that newer attack/defense pair.
    g = Hunt(image, 617, 617, 617, 982, 982)
    g.contact()
    for _ in range(5):
        g.strike()
        g.tick(12)
    g.run(0x2A451C, g.actor, -70, 0)
    assert g.stats()[::6] == (74, 581)
    g.strike()
    g.tick()
    assert g.half(g.actor + 5078) == 50 and g.stats()[::6] == (70, 501)
    assert not g.active()
    print("Scale recovery cancels Heroics and updates Redhelm in the same frame")
    g = Hunt(image, 1004, 1004, 1004, 1004)
    g.contact()
    assert g.skill(g.eq, 149)
    assert g.strike(element=16, crit=100)[0] == 164
    assert g.strike(element=16)[0] == 130
    g = Hunt(image, 1114, 1114, 1114, 1114, 1114)
    start_ui(g)
    g.contact()
    for _ in range(5):
        assert g.strike(crit=100)[0] == 125
        g.tick(12)
    assert g.strike(crit=100)[0] == 140
    assert g.recalc()[1] == 15
    assert g.draw_ui() == ["「荷电Ⅱ」发动"]
    g.faint()
    assert g.strike(crit=100)[0] == 125
    assert g.recalc()[1] == 0
    print("True elemental critical and upgraded 5-piece physical critical passed")


def targets(image):
    g = Hunt(image, *([629] * 5))
    g.contact()
    g.put(g.monsters + 9492, 1)
    g.put(g.status + 880, 1000)
    g.put(g.status + 884, 1000)
    g.tick()
    assert g.recalc()[::6] == (60, 501)
    # Exercise AC0EC, its fallback rHagi table and the live pickup list.
    g.put(0x18570D0, g.alloc(64))
    g.put(0x1889EC0, g.alloc(180))
    g.put(0x18977A0, g.alloc(440))
    g.put(g.target + 30184, g.alloc(208))
    hagi = g.alloc(456)
    for i in range(5):
        g.put(g.target + 30260 + 4 * i, hagi)
    g.cpu.mem_write(hagi + 118, b"\xff")
    noop = g.alloc(4)
    g.stub(noop, lambda *_: 0)
    for offset in (1048, 1052, 596):
        g.put(g.vt + offset, noop)
    for fn in (0x499A0, 0x496F0, 0x3F8344, 0x49AF8, 0x31945C):
        if fn in g.traps:
            g.cpu.hook_del(g.traps.pop(fn))
        g.stub(fn, lambda *_: 0)
    pickups = []

    def reserve(manager, kind, limit, _):
        pickups.append(g.alloc(128))
        return pickups[-1]

    g.stub(0x31B454, reserve)
    g.cpu.mem_write(g.status + 23868, b"\xff" * 12)
    for stage in (1, 1, 2, 3, 4):
        # Simulate a free pickup slot after three shines. Extra drops do not
        # require or consume GU's ordinary material quota, even at max stacks.
        if stage == 4:
            g.put(g.status + 23868, 0xFFFFFFFF)
            g.put(g.status + 23880, 0)
        ordinary = 1 if stage < 3 else 0
        g.cpu.mem_write(g.status + 23892, bytes([ordinary]))
        g.cpu.mem_write(g.status + 957, bytes([stage]))
        g.tick()
        layers = min(stage, 3)
        assert g.recalc()[::6] == (60 + 8 * layers, 501 + 25 * layers)
        assert len(pickups) == stage
        assert g.half(pickups[-1] + 82) == 1716
        assert g.cpu.mem_read(g.status + 23892, 1)[0] == ordinary
    g.faint()
    assert g.recalc()[0] == 60
    assert len(pickups) == 4

    # One point of durability per part. Let GU settle each hit, reset the
    # part and register its DTP break (97DDC -> 99D64 -> 99DB8 -> 99F98).
    dtt = g.get(g.get(g.target + 30188) + 104)
    for part in range(6):
        g.cpu.mem_write(dtt + 10 * part, b"\1\0")
    g.put(g.vt + 844, 0x6C214)
    g.put(g.run(0xBAAAC, g.target, 2) + 12, impact.bits(1))
    g.cpu.mem_write(g.status + 23856, b"\xff\xff")
    g.cpu.hook_del(g.traps.pop(0x3A8D68))
    g.stub(0x4994C, lambda *_: 0)
    g.stub(0xA44E8, lambda *_: 0)
    reports = []
    g.stub(0x49964, lambda _, __, slot, ___: reports.append(slot))
    rows = [
        (2, 1, 2, 3),  # back
        (0, 2, 3, 1),  # head
        (1, 1, 1, 0),  # intermediate stage
        (1, 2, 2, 0x82),  # reward 2 requires both parts 1 and 3
        (1, 2, 2, 5),  # same threshold, only the first reward is selected
        (3, 1, 1, 0x82),
        (4, 255, 255, 4),
        (255, 0, 0, 0),
        (5, 1, 1, 5),  # past GU's terminator
    ]
    data, table = g.alloc(192), g.alloc(4 * len(rows))
    g.put(g.target + 30192, data)
    g.put(data + 100, table)
    g.put(data + 140, len(rows))
    g.cpu.mem_write(table, b"".join(map(bytes, rows)))

    def check(parts, drops, slots):
        g.cpu.mem_write(g.status + 23868, b"\xff" * 12 + bytes(12))
        for part in parts:
            before = g.run(0x9D428, g.target, part)
            g.run(0x9D67C, g.target)
            assert g.run(0x9D6F8, g.target, part, 1, 0) == 1
            g.run(0x97DDC, g.target)
            assert g.run(0x9D428, g.target, part) == before + 1
        g.tick()
        layers = min(drops, 3)
        stats = g.recalc()[::6]
        assert stats == (60 + 8 * layers, 501 + 25 * layers), (parts, stats, reports)
        assert reports == slots and len(pickups) == drops, (reports, len(pickups))
        assert g.cpu.mem_read(g.status + 23892, 1) == b"\0"

    for mode, back, head in [(3, 1, 2), (5, 2, 3)]:
        g.cpu.mem_write(g.get(conditions.QUEST + 164) + 15, bytes([mode]))
        g.cpu.mem_write(g.status + 956, struct.pack("<BBH8x", 0, 0, 1) * 6)
        g.cpu.mem_write(g.status + 23742, b"\0")
        reports.clear()
        pickups.clear()
        g.faint()
        g.health(100)  # Avoid GU's native low-health defense bonus after a faint.
        assert g.run(0x3A8D68, conditions.QUEST) == mode

        check([4, 5] + [2] * (back - 1) + [0] * (head - 1), 0, [])
        check([2], 1, [3])
        check([0], 2, [3, 1])
        check([0, 2], 2, [3, 1])
        check([1, 1], 4, [3, 1, 0])
        check([3], 5, [3, 1, 0, 2])
        check([], 5, [3, 1, 0, 2])
        g.faint()
        g.health(100)
        g.tick()
        assert g.recalc()[::6] == (60, 501) and len(pickups) == 5

    g = Hunt(image, *([631] * 5))
    g.contact()
    g.put(g.monsters + 9492, 1)
    g.put(g.status + 880, 1000)
    g.cpu.mem_write(g.status + 589, b"\x01")
    for state, damage in [
        (1, 105),
        (1, 105),
        (0, 105),
        (2, 110),
        (0, 110),
        (1, 115),
        (3, 115),
    ]:
        g.cpu.mem_write(g.status + 1285, bytes([state]))
        g.tick()
        assert g.strike()[0] == damage
    print(
        "GU extra drops, quota, layer cap, faint, rage edges and physical rounding passed"
    )


def party(image, *teams, weapons=(), skills=(), modules=()):
    from inspect_room_profile import Endpoint, departure, roster

    tx = Endpoint(
        image, ("plugin", *modules, "sdk"), fixtures=False, weapons=False, before_select=armor()
    )
    classic = tx.send(details=False)
    rx = Endpoint(
        image, ("sdk", *modules, "plugin"), fixtures=False, weapons=False, before_select=armor()
    )
    g = rx.g
    g.grid_hooks |= Hunt.grid_hooks | {0x283090, 0x2A6844}
    g.inline_hooks |= Hunt.inline_hooks | g.grid_hooks
    roster(rx)
    # The receiver remains Classic. A live lobby description alone is insufficient.
    g.put(g.actor + 5064, 0)
    for slot, team in enumerate(teams, 1):
        message = classic
        if team:
            wear(
                tx.g, team,
                weapons[slot - 1] if weapons else "bherna_great_sword",
                skills[slot - 1] if skills else None,
            )
            message = tx.send()
        rx.receive(message, slot, transport=slot == 1)
    assert not {0x1770CC, 0x1774F8, 0x97DDC} & g.hooks.keys()
    departure(rx)
    assert 0x1774F8 in g.hooks
    if not skills:
        assert 0x1770CC in g.hooks
    g.table = g.alloc(2400)
    noop = g.alloc(4)
    g.stub(noop, lambda *_: 0)
    for i in range(0, 2400, 4):
        g.put(g.table + i, noop)
    g.put(g.actor, g.table)
    g.put(g.actor + 4180, 1)
    g.monsters = g.alloc(10000)
    g.put(0x1851FE0, g.monsters)
    Hunt.contact(g)
    g.stub(0x29CEC4, lambda *_: 0)
    actors = [g.other, g.alloc(50000), g.alloc(50000)]
    for slot, actor in enumerate(actors, 1):
        eq = g.manager + 1500 + 1376 * slot
        g.put(g.manager + 28 + 4 * slot, actor)
        g.put(actor, g.table)
        g.put(actor + 12, 1)
        g.put(actor + 28, impact.bits(12))
        g.cpu.mem_write(actor + 4177, bytes([slot]))
        g.put(actor + 4180, 1)
        g.put(actor + 5060, eq)
        g.put(actor + 5068, 0)
        g.put(actor + 5078, 100 | (100 << 16))
        g.put(actor + 11120, 100)
        g.run(0x26FD90, eq, actor)
        g.hunter_clock(actor)
    return g, actors


def peer_strikes(image):
    # No series threshold, no local projection and no native skills on the
    # receiver. Only the sender's frozen outfit supplies the bonuses.
    g, (first, second, classic) = party(
        image, [631], [631], None,
        skills=({"airborne": 1, "slugger": 3, "partbreaker": 1},
                {"slugger": 1, "partbreaker": 3}),
    )
    impact.break_roster(g)
    assert 0x1770CC not in g.hooks

    def check(actor, air, stun, bonus):
        g.run(0x9D67C, g.target)
        assert impact.Hunt.strike(g, owner=actor, jump=True, stun=10)[:2] == (air, stun)
        _, reset, burst = impact.direct_queue(g, actor)
        reset()
        burst(mark=True)
        assert impact.Hunt.strike(g, owner=actor, append=True)[0] == 200
        assert impact.Hunt.strike(g, owner=classic, append=True)[0] == 300
        g.run(0x97DDC, g.target)
        assert g.get(g.status + 880) == 700
        assert g.half(g.status + 958) == 700 - 2 * bonus

    check(first, 130, 14, 10)
    check(second, 100, 12, 30)
    check(classic, 100, 10, 0)
    g.run(0x26FD90, g.get(first + 5060), 0)
    assert impact.Hunt.strike(g, owner=first, jump=True, stun=10)[:2] == (100, 10)
    print("Classic receiver: per-hunter jump, KO, ordinary and direct part damage passed")


def peers(image):
    g, actors = party(image, [1114] * 5, [1004] * 4, None)

    def hit(slot, element=0):
        return impact.Hunt.strike(g, owner=actors[slot - 1], crit=100, element=element)[
            0
        ]

    for _ in range(5):
        value = hit(1)
        assert value == 125, value
        g.hunter_clock(g.other)
    values = [hit(1), hit(2, 16), hit(3, 16)]
    assert values == [140, 164, 155], values
    # The actor must still point at the accepted departure copy.
    eq = g.get(g.other + 5060)
    g.run(0x26FD90, eq, 0)
    assert hit(1) == 125
    assert g.snapshot()[1] == 0
    print(
        "Classic receiver: two distinct frozen Newtype series, Classic sender and unbind passed"
    )


def movement(image):
    # A Classic receiver replays ordinary GU action packets for three slots.
    # Keep the real dispatcher, action commit, evade entry and clock callbacks.
    g, (snow, frost, classic) = party(image, [619] * 5, [1116] * 5, None)
    assert {0x283090, 0x2A6844, 0x29C03C} <= g.hooks.keys()
    assert not {0x2DF834, 0x2EECB8, 0x16B3D0} & g.hooks.keys()
    g.put(g.table + 136, g.get(g.vt + 708))
    for offset in (760, 792, 1300):
        g.put(g.table + offset, g.get(0x1749A88 + offset))
    for pc in (
        0x281998,
        0x2E9B7C,
        0x2ACF90,
        0x950BCC,
        0x27DB78,
        0x2AD288,
        0x2AC690,
        0x2827B4,
        0x227B3C,
        0x280548,
        0xE174C,
        0x887648,
        0x887660,
        0x2B76CC,
        0x2864C4,
        0x2A264C,
        0x53A454,
    ):
        if pc not in g.traps:
            g.stub(pc, lambda *_: 0)
    g.stub(0x282828, lambda *_: g.cpu.reg_write(arm.UC_ARM_REG_S0, impact.bits(12)))
    for actor in (snow, frost, classic):
        g.cpu.mem_write(actor + 10057, b"\1\0")
        g.cpu.mem_write(actor + 5088, struct.pack("<2f", 900, 900))
        g.run(0x283090, actor, 1, 0, 0)
    packet = g.alloc(200)
    g.put(packet + 96, 100 | (100 << 16))
    g.put(packet + 16, 1)
    g.put(packet + 100, impact.bits(900))

    def receive(actor, group, slot):
        g.cpu.mem_write(packet + 54, struct.pack("<3H", group, slot, 0))
        before = bytes(g.cpu.mem_read(packet, 200))
        g.run(g.hooks[0x1FF308], packet, actor)
        assert bytes(g.cpu.mem_read(packet, 200)) == before
        assert (g.half(actor + 9478), g.half(actor + 9482)) == (group, slot)
        if (group, slot) == (1, 6):
            g.run(0x282DA8, actor)
            assert g.run(0x2A680C, actor) == 1
        return impact.Hunt.strike(g, owner=actor)[0]

    g.put(frost + 28, impact.bits(120))
    g.hunter_clock(frost)
    assert impact.Hunt.strike(g, owner=frost)[0] == 108
    for actor, damage in [(classic, 100), (snow, 115), (frost, 100)]:
        assert receive(actor, 1, 6) == 100
        assert receive(actor, 2, 0) == damage
    g.run(0x2776D4, g.manager, 1)
    assert impact.Hunt.strike(g, owner=snow)[0] == 100
    print("Remote standing, completed roll, unmodified GU packets and detach passed")


def preparation(image):
    g, actors = party(
        image,
        [639] * 5,
        [639] * 3,
        [639] * 5,
        weapons=("bherna_light_bowgun", "bherna_bow", "bherna_great_sword"),
    )
    gun, bow, sword = actors
    g.put(g.table + 136, g.get(g.vt + 708))
    g.put(g.vt + 1036, 0x9D8B4)
    for pc in (0x7E11C, 0xBAD44, 0xC4194, 0x280548, 0xE174C):
        if pc not in g.traps:
            g.stub(pc, lambda *_: 0)

    def dose(actor):
        g.run(0x9D67C, g.target)
        impact.Hunt.strike(g, owner=actor, element=0x20000)
        return g.half(g.status + 1232)

    packet = g.alloc(200)
    g.put(packet + 96, 100 | (100 << 16))
    g.put(packet + 54, 16)

    def receive(actor, action, previous, current):
        g.put(actor + 9478, 16)
        g.put(actor + 9482, action)
        g.put(actor + 11128, previous[0])
        g.cpu.mem_write(actor + 11138, bytes([previous[1]]))
        g.put(packet + 106, current[0])
        g.put(packet + 16, current[1] << 16)
        g.run(g.hooks[0x1FF308], packet, actor)
        return dose(actor)

    assert list(map(dose, actors)) == [30, 30, 30]
    g.cpu.reg_write(arm.UC_ARM_REG_R4, sword)
    g.run(0x2D6870, until=0x2D6878)
    assert list(map(dose, actors)) == [30, 30, 42]
    assert receive(gun, 1, (12, 2), (12, 2)) == 30
    assert receive(gun, 9, (12, 2), (12, 3)) == 30
    assert receive(gun, 1, (12, 2), (3, 3)) == 30
    assert receive(gun, 1, (12, 2), (12, 3)) == 42
    assert receive(bow, 15, (74, 0), (9, 0)) == 37
    print("Remote sharpening, confirmed reload, coating and ambiguous updates passed")


def controller(image):
    g, actors = party(image, [1080] * 4, [637] * 5, [1006] * 4)
    # Keep GU's weapon damage, stagger and HP accounting and record art credits.
    g.put(g.get(g.target + 30188) + 164, g.alloc(32))
    g.put(g.status + 23928, 1000)
    g.put(g.vt + 1036, 0x9D8B4)
    for pc in (0x7E11C, 0xBAD44, 0xC4194):
        if pc not in g.traps:
            g.stub(pc, lambda *_: 0)
    arts = []
    g.cpu.hook_del(g.traps.pop(0x1722C0))
    g.stub(0x1722C0, lambda manager, h, *_: arts.append(h))

    def strike(slot, owned=1, **kw):
        g.put(g.target + 29728, owned)
        g.run(0x9D67C, g.target)
        arts.clear()
        value = impact.Hunt.strike(g, owner=actors[slot - 1], **kw)
        assert arts == [g.hit], arts
        return value

    # The monster changes controller just before the fourth hit. Thunder uses
    # the remote weapon base (60), strikes once and earns no additional arts.
    result = []
    for owned in (0, 0, 0, 1, 1):
        value = strike(1, owned)
        g.put(g.status + 880, 1000)
        g.run(0x97DDC, g.target)
        result.append((value[0], 1000 - g.get(g.status + 880)))
        g.hunter_clock(actors[0])
    assert result == [(100, 0)] * 3 + [(172, 172), (100, 100)], result
    assert [strike(2), strike(2)] == [(100, 15, 0), (100, 0, 0)]
    for _ in range(5):
        g.hunter_clock(actors[1])
    g.put(g.status + 1285, 2)
    assert strike(2) == (100, 30, 0)
    for element, off in [(1, 1224), (0x20000, 1232)]:
        assert strike(3, crit=100, element=element)[0] == 125
        assert g.half(g.status + off) == 39
    print(
        "Controller change, thunder HP, art credits, KO cooldown, poison and blast passed"
    )


def verify(image):
    for check in CHECKS.values():
        check(image)


CHECKS = {
    fn.__name__: fn
    for fn in (
        throne,
        condition,
        native,
        feather,
        contacts,
        targets,
        peers,
        peer_strikes,
        controller,
        movement,
        preparation,
    )
}

if __name__ == "__main__":
    import sys

    image = (ROOT / "research/mhgu/main.elf").read_bytes()
    for case in sys.argv[1:] or CHECKS:
        CHECKS[case](image)
