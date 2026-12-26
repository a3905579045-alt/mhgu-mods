"""Exercise shipped v1 recipes and skill effects in the two release NROs."""

import struct
from functools import cache

from mouse_cases import Mouse
from pack_source import FIXTURES, read_pack, test_equipment
from panel_cases import (
    DOWN,
    RIGHT,
    ZL,
    ZR,
    A,
    B,
    L,
    R,
    X,
    choose,
    focus,
    start_ui,
    step,
)
from verify_newtype import FILE, PLAYER, ROOT, Replay, arm, enter_quest, unpack


def production(image):
    mouse = Mouse()
    g = Replay(image, ["plugin", "sdk"], fixtures=False, mouse=mouse)
    start_ui(g)
    step(g, X, DOWN, A, A)
    assert g.snapshot()[-3:] == (60, 10, 0)
    before = g.get(PLAYER + 36)
    material_rows = g.get(g.get(g.get(0x18583A8) + 28) + 108)
    for index, ident in enumerate([339, 586, 303, 344, 1085, 782]):
        g.cpu.mem_write(material_rows + 56 * ident + 14, b"\x63")
        g.put(g.chest + 26 + 4 * index, ident | 4 << 16)
    step(g, R, R, R, R)
    rows = choose(g, "生产装饰品")
    assert {
        "输出与控制",
        "武器与弹药",
        "防御与耐性",
        "机动与耐力",
        "道具与支援",
        "采集与探索",
    } <= set(rows), rows
    assert "装饰品" in rows and "装备" not in rows
    entries = choose(g, "输出与控制")
    assert "攻击珠" in entries, entries
    focus(g, "攻击珠")
    assert {"攻击 +1", "1 级孔"} <= set(g.draw_ui()), g.draw_ui()
    step(g, A, B)
    assert g.get(PLAYER + 36) == before
    step(g, A, A)
    assert g.get(PLAYER + 36) == before - 100, g.draw_ui()
    assert [g.run(0x54FE8C, i) for i in (339, 586, 303)] == [3, 2, 3]
    g.save()
    save = unpack(g.files[FILE])
    assert save["version"] == 1 and save["decorations"] == {"attack_boost": 1}
    assert len(save["instances"]) == 6
    assert all(not item.get("sockets") for item in save["instances"])
    assert g.snapshot()[-3:] == (60, 10, 0)
    pages = [tuple(step(g, RIGHT)) for _ in range(4)]
    assert len(set(pages)) == 4
    for _ in range(15):
        if "挑战·体术珠" in step(g, RIGHT):
            break
    focus(g, "挑战·体术珠")
    assert {"挑战者 +1", "体术 +1", "4 级孔"} <= set(g.draw_ui())
    step(g, A, A)
    assert g.get(PLAYER + 36) == before - 4900
    step(g, B, B, L)
    focus(g, "挑战·体术珠")
    levels = [f"Lv.{i}" for i in range(1, 6)]

    def selected(name, lines):
        assert (
            name in lines
            and [label for label in lines if label.startswith("Lv.")] == levels
        ), lines

    selected("挑战者", step(g, ZR, RIGHT, RIGHT, RIGHT, RIGHT))
    selected("体术", step(g, RIGHT))
    mouse.x, mouse.y = 939, 395
    step(g, 0)
    mouse.buttons = 1
    selected("挑战者", step(g, 0))
    assert g.get(PLAYER + 36) == before - 4900
    print(
        "All six release categories, purchase, cancellation, paging, debit, v1 stock and unchanged starter passed"
    )


@cache
def gear():
    weapons = read_pack(FIXTURES / "weapons.yaml")["definitions"]["equipment"]
    return test_equipment(
        "gauge-test",
        {
            "iron_bow": weapons["iron_bow"],
            "iron_lbg": weapons["iron_lbg"],
            "gauge_head": {
                "group": "gauge",
                "slot": "head",
                "name": "测试头盔",
                "model": {"kind": 1, "row": 1},
                "stats": {"sockets": {i: 4 for i in range(1, 9)}},
            },
        },
    )


def party(image):
    from inspect_room_profile import Endpoint, check_sharpness, roster

    tx = Endpoint(image, ["plugin", "sdk"], fixtures=False, before_select=gear())
    head = {
        "id": 2,
        "equipment": "gauge_head",
        "armor_level": 1,
        "sockets": {
            "1": "stamina_thief_attack_boost",
            "2": "attack_boost_2",
            "3": "handicraft",
        },
    }
    tx.g.equip_file("starter_blade", extra=[head], armor={"head": 2})
    msg = tx.send()
    rx = Endpoint(image, ["sdk", "plugin"], fixtures=False, before_select=gear())
    g = rx.g
    before = g.snapshot(), g.files.copy()
    frame, native = roster(rx)
    assert not frame() and native
    rx.receive(msg, transport=True)
    assert {"攻击", "Lv.3", "69", "夺取耐力", "匠"} <= set(frame())
    check_sharpness(g, 160)
    assert {"夺气·攻击珠", "攻击珠Ⅱ", "匠珠"} <= set(frame(DOWN))
    # Fill the rest of this in-memory helmet. A list that scrolls must
    # keep its position visible even when the last skill fits on screen.
    head["sockets"].update(
        {
            "4": "peak_performance_health_boost",
            "5": "maximum_might_recovery_up",
            "6": "mushroomancer_critical_eye",
            "7": "stamina_surge_constitution",
            "8": "wide_range_evade_window",
        }
    )
    tx.g.equip_file("starter_blade", extra=[head], armor={"head": 2})
    rx.receive(tx.send(), transport=True)
    assert "1/13" in frame()
    assert "13/13" in frame(ZL)
    assert "1/13" in frame(ZR)
    assert (g.snapshot(), g.files) == before
    print("Classic peer saw resolved skills, sharpness and socketed jewels", len(msg))


GAUGES = {0xE1BBC, 0x2A490C, 0x2A4804, 0x2A451C, 0x29B7D4, 0x2A4324, 0x470E70, 0x64571C}


class Hunt(Replay):
    grid_hooks = Replay.grid_hooks | GAUGES
    inline_hooks = Replay.inline_hooks | GAUGES

    def __init__(self, image, jewels, weapon="starter_blade"):
        super().__init__(image, ["sdk", "plugin"], fixtures=False, before_select=gear())
        start_ui(self)
        head = {
            "id": 2,
            "equipment": "gauge_head",
            "armor_level": 1,
            "sockets": {str(i): key for i, key in enumerate(jewels, 1)},
        }
        eq = self.equip_file(weapon, extra=[head], armor={"head": 2})
        self.before = self.half(eq + 824)
        self.eq = eq = enter_quest(self)
        a = self.actor
        self.stub(self.trampolines[0x29CEC4], lambda *_: 0)
        self.put(a + 5068, 1)
        self.put(0x18581C8, self.alloc(128))
        self.meal = self.alloc(128)
        # GU reads the projected cEquip via the hunter stat vtable slot.
        table, nop = self.alloc(2400), self.alloc(4)
        self.put(a, table)
        self.stub(nop, lambda *_: 0)
        for slot in range(0, 2400, 4):
            self.put(table + slot, nop)
        for slot, address in [
            (432, 0x269338),
            (436, 0x26935C),
            (444, 0x269394),
            (1260, 0x2A4324),
            (1264, 0x2A451C),
            (1268, 0x2A490C),
        ]:
            self.put(table + slot, address)
        for slot, func in [
            (20, lambda *_: 0x1886BB8),
            (
                348,
                lambda actor, stat, *_: self.half(
                    self.get(actor + 5060) + 800 + 2 * stat
                ),
            ),
            (508, lambda actor, *_: self.get(actor + 5104)),
        ]:
            addr = self.alloc(4)
            self.put(table + slot, addr)
            self.stub(addr, func)
        for addr in (
            0x3A5ED0,
            0x2864D4,
            0x2864E0,
            0x281998,
            0x30225C,
            0x27B918,
            0x1913D0,
        ):
            self.stub(addr, lambda *_: 0)
        self.stub(0x27BCD0, lambda *_: 1)
        self.stub(0x26FCA4, lambda *_: self.meal)
        self.put(eq + 1296, self.meal)

    def tick(self, elapsed):
        self.cpu.mem_write(self.actor + 28, struct.pack("<f", elapsed))
        self.run(0x29CEC4, self.actor)
        return self.draw_ui()

    def hp(self):
        return tuple(self.half(self.actor + i) for i in (5078, 5080, 5082, 5086))


def check_hud(g, maximum):
    # GU 645868 clamps three independent values. Keep the actual width
    # calculators 54E344 / 54E598 / 54E180 and replace only layout services.
    panel = g.alloc(512)
    g.put(panel + 36, g.alloc(1024))
    for offset in (76, 124, 184):
        g.put(panel + offset + 4, 1)
        g.put(panel + offset + 12, 600)
        g.cpu.mem_write(panel + offset + 24, struct.pack("<2f", 150, 150))
    g.put(panel + 236, maximum)
    g.put(panel + 240, 0x40400000)
    for pc in [
        0x6457A4,
        0x6666D4,
        0x54533C,
        0x56E538,
        0x6459F8,
        0x54E38C,
        0x54E68C,
        0x666F4C,
    ]:
        if pc in g.traps:
            g.cpu.hook_del(g.traps.pop(pc))
        g.stub(pc, lambda *_: 0)

    def widths():
        g.run(0x64571C, panel)
        for i in [100, 148, 208]:
            assert struct.unpack("<2f", g.cpu.mem_read(panel + i, 8)) == (150.0, 150.0)
        return tuple(g.get(panel + i + 16) for i in (76, 124, 184))

    assert widths() == (600, 600, 600)
    g.cpu.mem_write(g.actor + 5078, struct.pack("<h", maximum - 10))
    assert widths() == (int(600 * (maximum - 10) / maximum), 600, 600), widths()
    g.cpu.mem_write(g.actor + 5078, struct.pack("<h", maximum))
    # The stock gauge animates group 18 when a meal or item reaches the cap.
    # With added health, crossing 150 must not prematurely trigger that effect.
    plays = []
    g.stub(0x56E5B0, lambda _, group, *_args: plays.append(group))
    for address, offset in [(0x188C56C, 104), (0x2126764, 56)]:
        if not g.get(address):
            g.put(address, g.alloc(512))
        g.put(g.get(address) + offset, 0x3F800000)
    g.put(panel + 236, 149)
    if maximum > 150:
        g.cpu.mem_write(g.actor + 5080, struct.pack("<h", 160))
        widths()
        assert plays == [], plays
        g.cpu.mem_write(g.actor + 5080, struct.pack("<h", maximum))
    widths()
    widths()
    assert plays == [18], plays


def gauges(image):
    for level, extra in enumerate([0, 15, 30, 50]):
        g = Hunt(image, ["health_boost"] * level + ["handicraft"] * level)
        a = g.actor
        assert g.before == 100 + extra, (level, g.before)
        g.run(0x29B7D4, a)
        maximum = 150 + 10 * level
        assert [g.get(a + offset) for offset in (10100, 10104)] == [maximum] * 2
        assert g.get(a + 5104) == g.run(0x29CDFC, a, maximum)
        g.run(0x2AD288, a, 0xFFFFFFFF, 1)
        assert g.get(a + 10100) == maximum - 1
        g.run(0x2AD288, a, 60, 0)
        assert g.get(a + 10100) == maximum
        assert g.hp() == (100 + extra,) * 4, g.hp()
        g.cpu.mem_write(g.meal + 4, b"\x32")
        g.run(0x2A4324, a, 0)
        assert g.hp() == (150 + extra,) * 4
        g.run(0x2A451C, a, 0x100000000 - 80, 0)
        assert g.hp()[0] == 70 + extra
        g.run(0xE1BBC, g.eq + 4, a, g.meal)
        assert g.hp()[0] == 70 + extra
        assert g.half(g.eq + 824) == 150 + extra
        g.cpu.mem_write(g.meal + 4, b"\x00")
        g.run(0x2A4324, a, 0)
        assert g.hp() == (100 + extra,) * 4
        g.run(0x2A490C, a, 100, 1)
        assert g.hp() == (100 + extra, 150 + extra, 100 + extra, 100 + extra)
        g.run(0x2A451C, a, 1 - (100 + extra) & 0xFFFFFFFF, 0)
        g.run(0x2A490C, a, 150, 0)
        assert g.hp()[0] == 1
        g.run(0x2A4804, a, 150)
        assert g.hp() == (150 + extra,) * 4
        check_hud(g, 150 + extra)
        # An unrelated hunter has the native ceiling even with a local bonus.
        peer = g.alloc(15000)
        g.run(0x2A490C, peer, 180, 0)
        assert g.half(peer + 5080) == 150
        print(
            "GU hunter health, meal, healing, faint, sharpness and teardown",
            level,
            g.hp(),
        )


def shots(image):
    from world_impact import projectile

    g = Hunt(
        image,
        ["ice_attack_2"] * 3 + ["poison_attack_2"] * 2 + ["dragon_attack"],
        "iron_lbg",
    )
    g.put(g.actor + 12, 1)
    g.put(g.actor + 11128, 0)
    g.put(g.eq + 1060, g.alloc(900))
    g.put(0x1853F3C, 1)  # GU static empty ammunition row has already been initialized.

    def bullet(kind, flags, owner=g.actor):
        shot = projectile(g, kind, owner)
        g.put(shot + 5104, flags)
        g.put(shot + 5112, 40)
        g.run(0x470E70, shot)
        assert g.half(shot + 5088) == 100
        return g.half(shot + 5112)

    g.stub(0x2FF984, lambda *_: 0)
    regular = bullet(15, 0x10)
    assert regular > 0
    assert bullet(18, 0x200) == regular * 120 // 100 + 10
    assert bullet(19, 0x80) == regular + 3
    assert bullet(22, 2) == 53
    assert bullet(22, 4) == 40
    assert bullet(22, 2, 0) == 40
    g = Hunt(
        image,
        ["water_attack_2"] * 3 + ["poison_attack_2"] * 2 + ["blast_attack"],
        "iron_bow",
    )
    assert 0x11B87B8 in g.hooks
    g.put(0x11B87BC, 0xE7F000F0)
    g.stub(0x282870, lambda *_: g.cpu.reg_write(arm.UC_ARM_REG_S0, 0x3F800000))
    g.stub(0x2864D4, lambda *_: 0)
    g.put(g.actor + 12, 1)
    hit = g.alloc(512)
    source = [0, 0]

    def attribute(_, mask, amount, *_args):
        g.put(mask, source[0])
        g.cpu.mem_write(amount, struct.pack("<H", source[1]))
        return source[0]

    g.stub(0x2ACFB8, attribute)

    def arrow(coating):
        g.cpu.mem_write(hit, bytes(512))
        g.put(hit + 56, 100)
        g.cpu.reg_write(arm.UC_ARM_REG_S0, 0x3F800000)
        g.run(0x11B7AF4, g.actor, hit, coating, 0, 1, 0, 1, 1, 1, 1)
        return g.get(hit + 72), g.half(hit + 80)

    poison, buildup = arrow(5)
    assert poison == 2 and buildup > 0
    source[:] = [0x20, 28]
    water = arrow(12)
    assert water[0] == 0x20
    other = g.alloc(50000)
    g.cpu.mem_write(other, bytes(g.cpu.mem_read(g.actor, 50000)))
    g.actor = other
    assert arrow(12) == water
    source[:] = [0, 0]
    assert buildup == arrow(5)[1] * 130 // 100 + 1
    print(
        "GU elemental rounds, status rounds, bow coatings and inherited arrow values",
        regular,
        water,
        buildup,
    )


def notices(image):
    g = Hunt(
        image,
        [
            "peak_performance",
            "maximum_might",
            "resuscitate",
            "heroics",
            "resentment",
            "coalescence",
            "protective_polish",
            "recovery_up",
        ],
    )
    a = g.actor
    g.cpu.mem_write(a + 5078, struct.pack("<3h", 100, 100, 100))
    g.cpu.mem_write(a + 5088, struct.pack("<2f", 600, 600))
    assert g.tick(1) == ["「无伤」发动"]
    assert g.tick(179) == ["「无伤」发动"]
    assert not g.tick(1)
    assert g.tick(119) == ["「精神抖擞」发动"]
    g.cpu.mem_write(a + 5078, struct.pack("<h", 99))
    assert "「无伤」效果结束" in g.tick(1)
    g.cpu.mem_write(a + 5088, struct.pack("<f", 400))
    assert "「精神抖擞」效果结束" not in g.tick(119)
    assert "「精神抖擞」效果结束" in g.tick(1)
    g.put(a + 10304, 1)
    assert "「死里逃生」发动" in g.tick(1)
    g.put(a + 10304, 0)
    lines = g.tick(1)
    assert "「死里逃生」效果结束" in lines and "「死里逃生」发动" not in lines
    g.cpu.mem_write(a + 5078, struct.pack("<h", 100))
    lines = g.tick(1)
    assert "「无伤」发动" in lines and "「无伤」效果结束" not in lines
    assert "「转祸为福」发动" in lines
    # Conditions can change together. Old messages give way to the new
    # transitions and a sustained state must not continually renew them.
    g.cpu.mem_write(a + 5078, struct.pack("<3h", 30, 100, 70))
    lines = g.tick(1)
    assert len(lines) == 4
    assert {"「火场怪力」发动", "「怨恨」发动", "「无伤」效果结束"} <= set(lines)
    assert not g.tick(180)
    g.cpu.mem_write(a + 5078, struct.pack("<3h", 100, 100, 100))
    assert set(g.tick(1)) == {
        "「无伤」发动",
        "「火场怪力」效果结束",
        "「怨恨」效果结束",
    }
    # GU can release cEquip before the hunter's destructor dispatches LEAVE.
    g.put(a + 5060, g.classic)
    g.run(0x27A858, a)
    assert g.draw_ui() == []
    print(
        "Condition activation, one notification per transition, timeouts and silent teardown passed"
    )


if __name__ == "__main__":
    import argparse

    import world_condition
    import world_defense
    import world_impact
    import world_movement
    import world_sharing
    import world_utility
    import world_weapon

    checks = {
        "production": production,
        "party": party,
        "gauges": gauges,
        "notices": notices,
        "shots": shots,
        "condition": world_condition.verify,
        "defense": world_defense.verify,
        "impact": world_impact.verify,
        "movement": world_movement.verify,
        "utility": world_utility.verify,
        "sharing": world_sharing.verify,
        "weapon": world_weapon.verify,
    }
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cases", nargs="*", metavar="CASE", help=", ".join(checks))
    requested = parser.parse_args().cases
    if unknown := set(requested) - checks.keys():
        parser.error(f"unknown case(s) {sorted(unknown)}")
    image = (ROOT / "research/mhgu/main.elf").read_bytes()
    for name in requested or checks:
        checks[name](image)
