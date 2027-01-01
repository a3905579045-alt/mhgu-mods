"""Check GU 1.4 reload, deviation, single-shot recovery and Extreme gunlance with release jewels."""

import argparse
import struct
from math import isclose

from pack_source import tuning
from panel_cases import (
    A, B, DOWN, L, RIGHT, X, ZR, choose, focus, install_localized_tables, start_ui, step,
)
from smithy_scene import check_offer
from verify_newtype import FILE, PLAYER, QUEST, ROOT, Replay, arm, enter_quest, unpack
from verify_armor_switch import armor_catalog
from verify_style import setup_controller
from world_weapon import bits, number


TIERS = {"recoil_down": (104, 103, 102), "reload_speed": (98, 97, 96), "steadiness": (109, 108)}
# (Reload Speed, Steadiness) alone, together and after removing all jewels.
CASES = ((0, 0), (1, 0), (2, 0), (3, 0), (0, 1), (0, 2), (1, 2), (3, 2), (0, 0))


def workshop(image):
    g = Replay(image, ["sdk", "plugin"], fixtures=False, weapons=False)
    start_ui(g)
    install_localized_tables(g)
    step(g, X, DOWN, A, A)
    offers = (
        ("早填珠", "装填速度", "reload_speed", 300, {340: 1, 325: 3}),
        ("抑反珠", "反动减轻", "recoil_down", 300, {340: 1, 855: 2, 845: 1}),
        ("点射珠", "抑制偏移", "steadiness", 100, {339: 1, 411: 2}),
    )
    items = {340: 6, 325: 9, 855: 6, 845: 3, 339: 2, 411: 4}
    rows = g.get(g.get(g.get(0x18583A8) + 28) + 108)
    for i, (item, n) in enumerate(items.items()):
        g.cpu.mem_write(rows + 56 * item + 14, b"\x63")
        g.put(g.chest + 26 + 4 * i, item | n << 16)
    money = 2000
    g.put(PLAYER + 36, money)
    step(g, L, L)
    choose(g, "生产装饰品", "武器与弹药")
    for jewel, skill, key, price, cost in offers:
        focus(g, jewel)
        check_offer(g, jewel, right=False, dark=False, jewel_level=1)
        assert {f"{skill} +1", "1 级孔", f"{price} z"} <= set(g.draw_ui()), g.draw_ui()
        for _ in TIERS[key]:
            step(g, A, A)
            money -= price
            assert g.get(PLAYER + 36) == money
            for item, qty in cost.items():
                items[item] -= qty
            assert {i: g.run(0x54FE8C, i) for i in items} == items
        check_offer(g, jewel, right=False, dark=True, jewel_level=1)
    g.save()
    assert unpack(g.files[FILE])["decorations"] == {"recoil_down": 3, "reload_speed": 3, "steadiness": 2}
    step(g, B, B, L)
    seen = set()
    for _ in offers:
        text = "".join(step(g, ZR))
        skill, key = next((s, k) for _, s, k, *_ in offers if s in text)
        seen.add(key)
        for level in range(1, len(TIERS[key]) + 1):
            text = "".join(g.draw_ui())
            assert f"{level} 档" in text, (skill, level, text)
            if key == "recoil_down":
                assert "速射除外" in text and ("爆龙轰炮后坐缩短" in text) == (level >= 2), text
            elif key == "reload_speed":
                assert "自动装瓶" in text and ("炼金" in text) == (level == 1), text
            else:
                assert "轻弩、重弩的弹道偏移" in text, text
            step(g, RIGHT)
        step(g, B, RIGHT)
    assert seen == TIERS.keys(), seen
    print("Ranged jewels: eight purchases, materials, inventory and tier text passed", flush=True)


def equip(g, weapon, *, recoil_down=0, reload_speed=0, steadiness=0, **opts):
    levels = dict(recoil_down=recoil_down, reload_speed=reload_speed, steadiness=steadiness)
    jewels = [key for key, n in levels.items() for _ in range(n)]
    if len(jewels) > 3:
        # Use the actual Vespoid X alpha helm for the two extra sockets.
        head = dict(id=2, equipment="a794_0", armor_level=1, sockets=dict(enumerate(jewels[3:], 1)))
        opts.update(extra=[head], armor={"head": 2})
    g.equip_file(weapon, sockets=dict(enumerate(jewels[:3], 1)), **opts)
    eq = enter_quest(g)
    for key, ids in TIERS.items():
        for tier, skill in enumerate(ids, 1):
            assert g.run(0x2864C4, g.actor, skill) == (tier == levels[key]), (weapon, levels, skill)
            assert not g.skill(g.classic, skill)
    return eq


def leave(g):
    g.run(0x27A858, g.actor)
    g.put(QUEST + 164, 0)
    g.put(g.scene + 28, 2)
    g.put(g.manager + 28, g.actor)
    g.put(g.actor + 5064, 1)
    g.put(g.actor + 5060, g.classic)


def shell_data(g):
    g.put(0x1853F3C, 1)  # GU's static empty ammunition row is initialized.
    # rBowgunShellData: 0x129FFC reads four payload bytes after the vtable.
    raw = (g.rom_root / "table/bowgunShellData.bgsd").read_bytes()
    count = struct.unpack_from("<I", raw, 4)[0]
    assert len(raw) == 8 + 4 * count
    table, rows = g.alloc(112), g.alloc(8 * count)
    g.put(table + 100, count)
    g.put(table + 108, rows)
    for i in range(count):
        g.cpu.mem_write(rows + 8 * i + 4, raw[8 + i * 4 : 12 + i * 4])
    return table


def single_shot(g, table):
    # Per-shell recovery at Lv0/1/2/3. GU returns 0/1/2 for small/medium/large.
    recovery = {
        0: (0, 0, 0, 0),  # Normal 1
        1: (0, 0, 0, 0),  # Normal 2
        2: (0, 0, 0, 0),  # Normal 3
        4: (1, 0, 0, 0),  # Pierce 2
        10: (1, 1, 0, 0),  # Crag 2
        12: (2, 1, 1, 0),  # Clust 1
    }
    a = g.actor
    for weapon, kind, vt, offset, selector in (
        ("g_6_76_5", 6, 0x174C694, 13132, 0x119645C),
        ("g_4_64_4", 4, 0x174BDC4, 13116, 0x1189778),
    ):
        assert g.get(vt + 1016) == selector
        cases = [(level, False) for level in range(4)]
        if kind == 6:
            cases.append((1, True))
        for level, silencer in [*cases, (0, False)]:
            mods = tuning("light_barrel_1") if silencer else None
            eq = equip(g, weapon, recoil_down=level, modifiers=mods)
            assert g.get(eq + 1236) & 255 == kind
            g.put(a, vt)
            g.put(a + offset, table)
            assert g.half(eq + 366) == 7 - silencer
            assert g.run(0xE173C, eq + 4, 29) == 7 - level - silencer
            assert g.run(0xE173C, eq + 4, 28) == g.half(eq + 364)  # Reload unchanged.
            for shell, expected in recovery.items():
                row = g.run(0xE19B8, eq + 4, shell)
                flags, capacity = g.cpu.mem_read(row + 4, 2)
                assert flags & 7 == 1 and capacity > 0  # Enabled, neither rapid nor siege.
                g.put(a + 11128, shell)
                result = g.run(selector, a, shell)
                assert result == expected[level + silencer], (weapon, level, silencer, shell, result)
            if kind == 6:
                # The Light Bowgun's Crag 1 rapid fire has its own fixed wait.
                g.put(a + 11128, 9)
                assert g.run(selector, a, 9) == 7
            leave(g)
        print(weapon, "single-shot recovery across all tiers and after removal passed", flush=True)


def deviation(g, expected):
    # GU stores the shooter's +1044 vtable result in the bullet before spawning effects.
    shot = g.alloc(5720)
    g.cpu.reg_write(arm.UC_ARM_REG_R4, shot)
    g.cpu.reg_write(arm.UC_ARM_REG_R5, g.actor)
    g.run(0x46C494, until=0x46C4B0)
    assert g.get(shot + 5560) & 255 == expected
    # Compare two ticks of a horizontal shot with fixed seed and unit deviation scale.
    g.put(shot + 28, bits(1))
    lateral = []
    for tick in (0, 6):
        g.put(shot + 4984, bits(tick))
        g.cpu.mem_write(shot + 4112, struct.pack("<3f", 0, 0, 1))
        g.run(0x46D810, shot, until=0x46E7DC)
        lateral.append(number(g.get(shot + 4112)))
    return lateral


def reload_and_deviation(g, table):
    a = g.actor
    # Skip animation, sound and magazine filling while retaining GU's action timing.
    for pc in (0x282FD8, 0x2E9B7C, 0x281998, 0x283238, 0x282348, 0x11952F4, 0x1188A8C):
        g.stub(pc, lambda *_: 0)
    # Normal projectile, normalized motion parameters, sin(0) and cos(0).
    g.stub(0x4A30DC, lambda *_: 0)
    g.stub(0x4A3164, lambda shot, i, *_: g.cpu.reg_write(arm.UC_ARM_REG_S0, bits(i == 5)))
    g.stub(0x13EFDE8, lambda *_: g.cpu.reg_write(arm.UC_ARM_REG_S0, bits(0)))
    g.stub(0x13EFDF4, lambda *_: g.cpu.reg_write(arm.UC_ARM_REG_S0, bits(1)))
    g.put(a + 5068, 1)
    for weapon, vt, offset, action, base, drift, ordinary in (
        ("g_6_33_4", 0x174C694, 13132, 0x118DB40, 5, (6, 5, 0), 12),
        ("g_4_64_4", 0x174BDC4, 13116, 0x117FD30, 3, (4, 3, 0), 28),
        ("g_6_73_6", 0x174C694, 13132, 0x118DB40, 7, (2, 1, 0), 17),
    ):
        baseline = None
        for level, steady in CASES:
            eq = equip(g, weapon, reload_speed=level, steadiness=steady)
            g.put(a, vt)
            g.put(a + offset, table)
            assert g.half(eq + 364) == base and g.half(eq + 362) == drift[0]
            speed = min(base + level, 9)
            assert g.run(0xE173C, eq + 4, 28) == speed
            assert g.run(0xE173C, eq + 4, 27) == drift[steady]
            assert g.run(0xE173C, eq + 4, 29) == g.half(eq + 366)
            timings = {}
            for shell in range(33):
                row = g.run(0xE19B8, eq + 4, shell)
                flags, capacity = g.cpu.mem_read(row + 4, 2)
                if flags & 7 != 1 or not capacity:
                    continue
                item = 100 + shell if shell < 32 else 253
                g.put(g.pouch + 26, item | (30 << 16))
                g.put(a + 11136, 0)
                g.run(0x2FEC70, a)
                assert g.get(a + 11128) == shell, (item, shell, g.get(a + 11128))
                g.put(a + 4, 0)
                g.put(a + 5296, bits(1))
                g.run(action, a)
                weight = g.half(g.run(0x129FFC, table, shell) + 6)
                delay = weight + 3 - speed
                expected = 1.25 if delay < 5 else 1.0 if delay < 8 else 0.75
                timings[shell] = number(g.get(a + 5296))
                assert timings[shell] == expected, (weapon, level, shell, expected, timings[shell])
            assert len(timings) == ordinary, (weapon, timings)
            side = deviation(g, drift[steady])
            if steady == 2:
                assert side == [0, 0], (weapon, side)
            elif steady == 1:
                # A smaller bilateral spread, or a lower chance of one-sided drift.
                if drift[0] == 6:
                    assert all(0 < abs(x) < abs(y) for x, y in zip(side, baseline))
                else:
                    assert side == [baseline[0], 0], (weapon, side)
            elif baseline is None:
                assert all(side)
                baseline = side
            else:
                assert side == baseline
            leave(g)
        print(weapon, "reload on ordinary ammo and projectile deviation passed", flush=True)


def bow(g):
    a = g.actor
    g.put(a + 5068, 1)
    for style in range(6):
        for level, steady in CASES:
            eq = equip(g, "g_10_1_9", reload_speed=level, steadiness=steady, style=style)
            assert g.get(eq + 1236) & 255 == 10
            g.put(a, 0x174E9E0)
            assert g.run(0x268818, a) == style
            # Bow stats 27/28 are arc and charge levels, not deviation and reload.
            assert [g.run(0xE173C, eq + 4, stat) for stat in (27, 28)] == [0, 3]
            g.run(0x11B7674, a, 1)
            assert number(g.cpu.reg_read(arm.UC_ARM_REG_S0)) == 60
            auto = level >= 2 or style == 4 and level == 1
            g.put(a + 11128, 74)
            for item, coating in ((208, 0), (209, 1), (206, 74)):
                g.put(g.pouch + 26, item | (30 << 16))
                g.put(a + 11136, 0)
                g.put(a + 11132, g.get(a + 11128))
                g.run(0x2FEC70, a)
                assert g.get(a + 11128) == (coating if auto else 74), (style, level, item, g.get(a + 11128))
                if not auto and coating != 74:
                    g.put(a + 4, 0)
                    g.put(a + 5296, bits(1))
                    g.run(0x11B4944, a)
                    assert g.get(a + 11128) == coating
                    speed = number(g.get(a + 5296))
                    expected = 1 / 0.85 if level or style == 4 else 1
                    assert isclose(speed, expected, rel_tol=1e-6), (style, level, steady, speed)
            leave(g)
        print("Bow style", style, "manual and automatic coatings passed", flush=True)


def ranged(image):
    g = Replay(image, ["plugin", "sdk"], fixtures=False)
    armor_catalog(g, (g.rom_root / "table/armorSeriesData.asd").read_bytes(), g.tables, {3, 794})
    table = shell_data(g)
    reload_and_deviation(g, table)
    bow(g)
    single_shot(g, table)


def gunlance(image):
    g = Replay(image, ["sdk", "gunlance-extreme", "plugin"], fixtures=False)
    bank = ROOT / "plugins/gunlance-extreme/dist/gunlance-extreme/romfs/nativeNX/player/mot/frontier_gl/4.lmt"
    lmt = bank.read_bytes()
    a = g.actor
    vt = 0x174E110
    g.put(a, vt)
    g.put(g.run(g.get(vt + 20)) + 16, 0x1886BB8)  # uPlayerQuest RTTI
    g.put(a + 9776, a)
    g.put(a + 5068, 1)
    g.put(a + 28, bits(1))
    set_action = setup_controller(g, a)
    g.cpu.hook_del(g.traps.pop(0x2864C4))  # Use the real quest skill bitset.
    g.put(a + 10057, 1)
    g.put(a + 240, g.alloc(200))
    g.put(0x1897F78, g.alloc(17600))
    clock = g.alloc(120)
    g.put(0x2126764, clock)
    g.put(clock + 104, bits(1))
    for address in (0x55D2B4, 0x27D5C4, 0x5584A0, 0x27FE18, 0x27DB78, 0x3A5ED0):
        g.stub(address, lambda *_: 0)
    g.stub(0x53A058, lambda *_: 5001)

    def start(slot):
        set_action(16, 0x8000 + slot)
        g.put(a + 5140, 0)
        g.cpu.mem_write(a + 1276, bytes(12))
        g.run(g.hooks[0x2B8178], a)
        clip = g.half(a + 1204)
        motion, = struct.unpack_from("<I", lmt, 8 + 4 * (clip - 1400))
        frames, = struct.unpack_from("<I", lmt, motion + 8)
        g.put(a + 1284, bits(frames))
        return clip, frames

    for level in (0, 1, 2, 3, 0):
        equip(g, "g_9_1_11", recoil_down=level, style=15)
        g.put(a + 5104, 4)
        g.put(a + 10100, 240)
        g.put(a + 10104, 350)
        g.put(a + 5088, bits(600))
        g.cpu.mem_write(a + 11138, b"\x05\x00\x05")
        # Ordinary Wyvern Fire (horizontal and raised), then chambered releases.
        for slot, normal, frames, short in (
            (59, 1408, 171, 1468), (60, 1452, 165, 1472), (61, 1451, 165, 1471),
            (48, 1440, 201, 1468), (50, 1463, 201, 1469),
        ):
            actual = start(slot)
            assert actual == ((short, 113) if level >= 2 else (normal, frames)), (level, slot, actual)
        assert start(1) == (1401, 85)
        g.put(a + 5188, 0)
        g.cpu.mem_write(a + 1276, struct.pack("<2f", 40., 40.))
        g.put(a + 5140, 1 << 3)  # B at the early shell-to-hop window.
        g.run(g.hooks[0x2B8178], a)
        slot = g.half(a + 9482) - 0x8000
        assert slot == (84 if level else 1), (level, slot)
        leave(g)
    print("Extreme gunlance: shell hop and five discharge motions at Lv0–3 and after removal passed", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gunlance", action="store_true", help="also check the Extreme gunlance build")
    args = parser.parse_args()
    image = (ROOT / "research/mhgu/main.elf").read_bytes()
    workshop(image)
    ranged(image)
    if args.gunlance:
        gunlance(image)
