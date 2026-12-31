"""Exercise shipped v1 recipes and skill effects in the two release NROs."""

import struct
from functools import cache

from mouse_cases import Mouse
from pack_source import FIXTURES, read_pack, test_equipment
from panel_cases import (
    DOWN,
    LEFT,
    RIGHT,
    UP,
    ZL,
    ZR,
    A,
    B,
    L,
    R,
    X,
    Y,
    choose,
    focus,
    install_localized_tables,
    start_ui,
    step,
)
from smithy_scene import GOLD, MASK, check_icon, check_offer
from verify_newtype import FILE, PLAYER, ROOT, Replay, arm, enter_quest, unpack


def great_sword(g, name):
    categories = choose(g, "生产武器")
    assert {"大剑", "×135"} <= set(categories), categories
    focus(g, "大剑")
    first = rows = step(g, ZR)
    while name not in rows:
        rows = step(g, RIGHT)
        assert rows != first, (name, rows)
    check_offer(g, name, right=True, dark=False)
    return choose(g, name)


def production(image):
    from inspect_room_profile import NATIVE, Endpoint, fields, roster

    mouse = Mouse()
    room = Endpoint(image, ["plugin", "sdk"], fixtures=False, mouse=mouse)
    g = room.g
    install_localized_tables(g)
    before = g.get(PLAYER + 36)
    step(g, X, DOWN, A, A)
    assert g.snapshot()[3:] == (1, 2, 3, 4, 5, 6, 0, 60, 10, 0)
    values = step(g, X)
    assert values[values.index("水耐性") + 1] == "+5", values
    step(g, B)
    # Cycle through the box and back to the equipped great sword. No weapon
    # should offer the jewel action, including the two guns and the bow.
    kinds = (7, 14, 8, 18, 9, 19, 10, 16, 15, 21, 20, 13, 11, 17)
    for ident, kind in zip([1, *range(7, 20)], kinds, strict=True):
        eq = g.get(g.actor + 5060)
        assert (g.half(eq + 28) & 31, g.half(eq + 30)) == (kind, 1)
        assert g.snapshot()[3] == ident
        assert g.run(0xDB7E0, eq + 24) == {13: 80, 11: 80, 17: 70}.get(kind, 60)
        assert "编辑装饰品" not in step(g, RIGHT)
        g.check([B, A, DOWN, A], "装备详情")
    assert g.snapshot()[3] == 1 and g.get(PLAYER + 36) == before
    material_rows = g.get(g.get(g.get(0x18583A8) + 28) + 108)
    for index, ident in enumerate([339, 586, 303, 344, 1085, 782]):
        g.cpu.mem_write(material_rows + 56 * ident + 14, b"\x63")
        count = 2 if ident == 586 else 4  # Just enough for one Attack Jewel.
        g.put(g.chest + 26 + 4 * index, ident | count << 16)
    step(g, L, L)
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
    focus(g, "输出与控制")
    check_offer(g, "攻击珠", right=True, dark=False, jewel_level=1)
    check_offer(g, "达人珠", right=True, dark=True, jewel_level=1)
    g.put(PLAYER + 36, 99)
    assert "金钱或素材不足" in step(g, A)
    focus(g, "攻击珠")
    check_offer(g, "攻击珠", right=False, dark=True, jewel_level=1)
    g.put(PLAYER + 36, before)
    step(g, DOWN, UP)
    check_offer(g, "攻击珠", right=False, dark=False, jewel_level=1)
    assert {"攻击 +1", "1 级孔"} <= set(g.draw_ui()), g.draw_ui()
    step(g, A, B)
    assert g.get(PLAYER + 36) == before
    step(g, A, A)
    assert g.get(PLAYER + 36) == before - 100, g.draw_ui()
    assert [g.run(0x54FE8C, i) for i in (339, 586, 303)] == [3, 0, 3]
    check_offer(g, "攻击珠", right=False, dark=True, jewel_level=1)
    g.save()
    save = unpack(g.files[FILE])
    assert save["version"] == 2 and save["decorations"] == {"attack_boost": 1}
    gifts = save["instances"]
    names = (
        "great_sword", "head", "chest", "arms", "waist", "legs",
        "long_sword", "sword_and_shield", "dual_blades", "hammer", "hunting_horn",
        "lance", "gunlance", "switch_axe", "charge_blade", "insect_glaive",
        "light_bowgun", "heavy_bowgun", "bow",
    )
    assert [(item["id"], item["equipment"]) for item in gifts] == [
        (i, f"bherna_{name}") for i, name in enumerate(names, 1)
    ]
    assert save["next_id"] == 20
    assert all(not item.get("sockets") for item in gifts)
    assert g.snapshot()[-3:] == (60, 10, 0)
    pages = [tuple(step(g, RIGHT)) for _ in range(4)]
    assert len(set(pages)) == 4
    for _ in range(15):
        if "挑战·体术珠" in step(g, RIGHT):
            break
    focus(g, "挑战·体术珠")
    assert {"挑战者 +1", "体术 +1", "4 级孔"} <= set(g.draw_ui())
    check_offer(g, "挑战·体术珠", right=False, dark=False, jewel_level=4)
    check_offer(g, "挑战·加护珠", right=False, dark=True, jewel_level=4)
    step(g, A, A)
    assert g.get(PLAYER + 36) == before - 4900
    assert "挑战·体术珠" in step(g, B, B, L)
    assert not any(r[:2] == ("path", MASK) for r in g.ui.commands)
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
    mouse.buttons = 0
    step(g, ZL, R)
    print("Bherna #01–19, 14 weapon swaps, six jewel categories and two purchases passed")

    # GU weaponCreateW00 row 65 and weaponProcessW00 rows 851–852.
    # Stock just the fixed materials, without any extra items for category points.
    route = [
        ("宝大剑之金属器", 87000, {1707: 5, 1708: 4, 1711: 3, 333: 3}),
        ("碑文大剑阿努比斯", 116000, {1710: 3, 474: 4}),
        ("真名･耐卜塔杰赛尔", 174000, {1714: 3, 1713: 1}),
    ]
    balance = sum(price for _, price, _ in route)
    g.put(PLAYER + 36, balance)
    stock = {k: n for _, _, cost in route for k, n in cost.items()}
    for index, (ident, n) in enumerate(stock.items()):
        g.cpu.mem_write(material_rows + 56 * ident + 14, b"\x63")
        g.put(g.chest + 26 + 4 * index, ident | n << 16)

    root = route[0][0]
    rows = great_sword(g, root)
    assert {"武器树 · 大剑", "直接生产", "阁螳螂的金壳"} <= set(rows), rows
    for level, (name, price, cost) in enumerate(route, 1):
        if level > 1:
            rows = step(g, RIGHT)
            assert any("派生" in s and "#20" in s for s in rows), rows
        attack = 300 + 10 * level
        assert {name, str(attack), f"{price} z", "镶嵌槽"} <= set(rows), rows
        if level == 2:
            step(g, A, B)
            assert g.snapshot()[-3] == 310 and g.get(PLAYER + 36) == balance
        result = step(g, A, A)
        if level == 1:
            assert f"{root} #20" in result and g.snapshot()[3] == 1, result
            step(g, LEFT, A)
        else:
            assert "是否立即穿戴？" not in result, result
        assert g.snapshot()[3:] == (20, 2, 3, 4, 5, 6, 0, attack, 70, 0), g.snapshot()
        balance -= price
        stock.update(dict.fromkeys(cost, 0))
        assert g.get(PLAYER + 36) == balance
        assert {k: g.run(0x54FE8C, k) for k in stock} == stock
        g.save()
        saved = unpack(g.files[FILE])
        assert saved["instances"][:-1] == gifts and saved["next_id"] == 21
        sword = saved["instances"][-1]
        assert (sword["id"], sword["equipment"]) == (20, f"g_0_111_{level}")
        assert "level" not in sword and "armor_level" not in sword

    # Back from the tree through the category's right and left columns, then Y into Slots.
    step(g, B, B, B, R, R, Y)
    small = step(g, DOWN, DOWN, A)
    assert "攻击珠" in small and not any("挑战" in s for s in small), small
    large = step(g, A, UP, UP, A)
    assert {"挑战·体术珠", "挑战者 +1", "体术 +1"} <= set(large), large
    step(g, A, B)
    active = g.snapshot()[3:]
    assert active == (20, 2, 3, 4, 5, 6, 0, 333, 70, 0), active
    native = fields(g, g.get(g.actor + 5060))
    assert native[0][0][:2] == (7, 111)
    packet = room.send()
    step(g, L)
    choose(g, "Classic")
    assert not step(g, A) and g.get(g.actor + 5060) == g.classic
    # Feed the committed Newtype packet back as a remote member while Classic.
    assert room.receive(packet, transport=True) == native
    frame, _ = roster(room)
    overview = frame()
    assert {route[-1][0], "333", "挑战者", "体术", "攻击"} <= set(overview), overview
    detail = frame(RIGHT)
    assert {"Lv.4", "Lv.2", "Lv.1", "攻击珠", "挑战·体术珠"} <= set(detail), detail
    for _ in range(5):
        part = frame(DOWN)
        assert part[part.index("防御力") + 1] == "2", part
        assert part[part.index("水耐性") + 1] == "+1", part
    assert not frame(B)
    g.check([X, DOWN, A, A], "更换装备")
    g.save()
    saved = unpack(g.files[FILE])
    assert not saved["decorations"] and saved["instances"][:-1] == gifts
    assert saved["instances"][-1]["sockets"] == {
        "1": "agitator_constitution", "3": "attack_boost"
    }
    assert saved["next_id"] == 21 and saved["equipped"]["weapon"] == 20
    g.select()
    assert g.snapshot()[3:] == active
    restored = room.send()
    assert restored[NATIVE:] == packet[NATIVE:]
    assert room.receive(restored, slot=2) == native
    print("G-rank #20 craft, both derivations, jewel fit, Classic roster and v1 reload passed")
    check_bowguns(g)


def branch(image, capture=None):
    """Replay both ways to obtain the first Lightbreak great sword."""
    g = Replay(image, ["sdk", "plugin"], fixtures=False)
    install_localized_tables(g)
    g.equip_file("bherna_great_sword")
    start_ui(g)

    # weaponProcessW00 rows 290 and 898. Stock one parent and two children.
    parent, child = "g_0_40_4", "g_0_122_1"
    base = {1841: 1, 1075: 4, 1085: 2, 1081: 4}
    cost = {1079: 2, 1082: 6, 1072: 2}
    stock = base | {k: 2 * n for k, n in cost.items()}
    g.put(PLAYER + 36, 64500 + 2 * 56000)
    records = g.get(g.get(g.get(0x18583A8) + 28) + 108)
    for i, (item, n) in enumerate(stock.items()):
        g.cpu.mem_write(records + 56 * item + 14, b"\x63")
        g.put(g.chest + 26 + 4 * i, item | n << 16)

    def check(balance, remaining, *weapons):
        assert g.get(PLAYER + 36) == balance
        have = {k: g.run(0x54FE8C, k) for k in stock}
        assert have == {k: remaining.get(k, 0) for k in stock}, have
        g.save()
        save = unpack(g.files[FILE])
        items = [(w["id"], w["equipment"]) for w in save["instances"]]
        assert items == list(enumerate(("bherna_great_sword", *weapons), 1)), items
        assert save["next_id"] == len(weapons) + 2
        active = g.snapshot()
        assert active[3] == save["equipped"]["weapon"]
        return active[3], active[-3]

    step(g, 0, L, L)
    direct = great_sword(g, "碎光击剑")
    assert {"武器树 · 大剑", "250", "直接生产", "56000 z", "ZL", "ZR"} <= set(direct), direct
    assert direct[direct.index("爆碎大剑") + 1] == "碎光击剑", direct
    missing = step(g, ZR)
    assert "需要  破岩爆破大剑" in missing and "A" not in missing, missing
    # Direct production still lights the node when its parent is missing.
    check_icon(g, 739, 567, 42, dark=False)
    assert step(g, A) == missing and step(g, ZL) == direct
    check(176500, stock)
    assert "碎光击剑 #02" in step(g, A, A)
    rows = step(g, B, LEFT)
    assert {"破岩爆破大剑", "270", "直接生产", "64500 z"} <= set(rows), rows
    check(120500, base | cost, child)
    assert "破岩爆破大剑 #03" in step(g, A, A)
    step(g, LEFT, A)
    assert "290" in step(g, RIGHT)  # Same row first, then down to the fork.
    direct = step(g, DOWN)
    assert {"碎光击剑", "250", "直接生产"} <= set(direct), direct
    assert step(g, B, A) == direct  # Category entry still prefers craft with #03 owned.
    offer = step(g, ZR)
    assert {"派生  破岩爆破大剑 #03", "碎龙的弹头壳", "6 / 6"} <= set(offer), offer
    assert offer[offer.index("费用") + 1] == "56000 z", offer
    if capture:
        capture("branch", g.ui.commands)
    assert step(g, ZL) == direct and step(g, ZR) == offer
    assert "派生 #03  破岩爆破大剑 → 碎光击剑" in step(g, A)
    assert step(g, B) == offer
    assert check(56000, cost, child, parent) == (3, 270)
    assert "是否立即穿戴？" not in step(g, A, A)
    check_icon(g, 739, 567, 42, dark=True, marker=GOLD)
    assert check(0, {}, child, child) == (3, 250)
    print("G-rank great sword: direct #02, missing parent, fork, cancel and derivation #03 passed")


def charms(image):
    """Use only base and skills. Forge the same dual-skill charm both ways."""
    from inspect_room_profile import Endpoint, roster

    room = Endpoint(image, ["sdk", "plugin"], fixtures=False, weapons=False)
    g = room.g
    install_localized_tables(g)
    g.equip_file("bherna_great_sword")
    records = g.get(g.get(g.get(0x18583A8) + 28) + 108)
    cost = {339: 5, 586: 3, 761: 2, 1427: 2}
    g.put(PLAYER + 36, 2 * 17100)
    for i, (item, n) in enumerate(cost.items()):
        g.cpu.mem_write(records + 56 * item + 14, b"\x63")
        g.put(g.chest + 26 + 4 * i, item | (2 * n) << 16)

    step(g, 0, L, L)
    first = choose(g, "生产护石")
    assert {"护石树", "攻击护石Ⅰ", "水光原珠", "狗龙的鳞", "300 z"} <= set(first)
    assert "攻击护石Ⅰ #02" in step(g, A, A)
    assert "1 → 2" in step(g, LEFT, A, RIGHT)
    assert g.snapshot()[9:11] == (2, 63)
    direct = step(g, A, A, RIGHT, DOWN)
    assert g.snapshot()[9:11] == (2, 66)
    assert {"无击护石", "无属性强化", "直接生产", "17100 z"} <= set(direct)
    assert {"派生  攻击护石Ⅱ #02", "14400 z"} <= set(step(g, ZR))
    assert "直接生产" in step(g, A, A)
    assert g.snapshot()[9:11] == (2, 69)
    assert g.get(PLAYER + 36) == 17100
    assert {k: g.run(0x54FE8C, k) for k in cost} == cost
    assert "无击护石 #03" in step(g, A, A)
    step(g, B)
    check_icon(g, 423, 235, 42, dark=True, marker=GOLD)
    assert not g.get(PLAYER + 36) and not any(g.run(0x54FE8C, k) for k in cost)
    g.save()
    saved = unpack(g.files[FILE])
    assert saved["version"] == 2 and saved["equipped"]["charm"] == 2
    assert saved["instances"][1:] == [
        {"id": i, "equipment": "charm_non_elemental_boost"} for i in (2, 3)
    ]
    g.select()
    assert g.snapshot()[9:11] == (2, 69)
    peer = Endpoint(image, ["plugin", "sdk"], fixtures=False, weapons=False)
    peer.receive(room.send(), transport=True)
    frame, _ = roster(peer)
    assert {"攻击", "无属性强化", "69"} <= set(frame())
    assert "无击护石" in frame(DOWN)
    print("Charms: craft, equipped fork, equal direct cost, reload and Classic peer passed")


def check_bowguns(g):
    # Ahtal-Ka's normal, pierce and pellet shots have a capacity and a special
    # firing mode even while GU's ordinary load flag is clear.
    # 0xDEE34 sets bit 3 for ordinary ammo, bit 1 for rapid fire, bit 2 for
    # siege and bit 0 only for unlocked rounds. 0xE7164 copies the final rows.
    for kind, model, first, flags, offset, bursts in (
        (6, 86, 1, 0x0A, 8, (3, 3, 2)),
        (4, 81, 2, 0x0C, 7, (15, 12, 12)),
    ):
        for stage, counts in enumerate(((9, 6, 6), (10, 6, 6), (12, 7, 7)), 1):
            key = f"g_{kind}_{model}_{stage}"
            eq = g.equip_file(key)
            assert (g.half(eq + 28) & 31, g.half(eq + 30)) == (kind + 7, model)
            g.run(0xE7164, eq + 4, 0, 0, 0)
            for table in (g.get(eq + 400), g.get(eq + 1060)):
                for i, (capacity, burst) in enumerate(zip(counts, bursts)):
                    ammo = g.cpu.mem_read(table + 12 * (first + 3 * i), 12)
                    assert (ammo[4], ammo[5], ammo[offset]) == (flags, capacity, burst), (
                        key, i, list(ammo)
                    )
    print("Ahtal-Ka light and heavy bowguns: six nodes, locked ammo and GU rapid/siege tables passed")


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

    tx = Endpoint(image, ["plugin", "sdk"], fixtures=False, weapons=False, before_select=gear())
    head = {
        "id": 2,
        "equipment": "gauge_head",
        "armor_level": 1,
        "sockets": {
            "1": "stamina_thief_attack_boost",
            "2": "attack_boost_2",
            "3": "handicraft",
            "4": "critical_boost",
            "5": "critical_boost",
            "6": "critical_boost",
            "7": "critical_eye_2",
            "8": "critical_eye_2",
        },
    }
    tx.g.equip_file("bherna_great_sword", extra=[head], armor={"head": 2})
    msg = tx.send()
    rx = Endpoint(image, ["sdk", "plugin"], fixtures=False, weapons=False, before_select=gear())
    g = rx.g
    before = g.snapshot(), g.files.copy()
    frame, native = roster(rx)
    assert not frame() and native
    rx.receive(msg, transport=True)
    page = frame()
    assert {"Lv.3", "69"} <= set(page)
    # Lv.4, capped Lv.3, uncapped Lv.3, and two equally ranked Lv.1 skills.
    start = page.index("发动技能") + 2
    assert page[start : start + 10 : 2] == ["看破", "超会心", "攻击", "匠", "夺取耐力"], page
    check_sharpness(g, 160)
    assert {"夺气·攻击珠", "攻击珠Ⅱ", "匠珠"} <= set(frame(DOWN))
    # Swap in compound jewels. A list that scrolls must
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
    tx.g.equip_file("bherna_great_sword", extra=[head], armor={"head": 2})
    rx.receive(tx.send(), transport=True)
    assert "1/13" in frame()
    assert "13/13" in frame(ZL)
    assert "1/13" in frame(ZR)
    assert (g.snapshot(), g.files) == before
    print("Classic peer saw resolved skills, sharpness and socketed jewels", len(msg))


GAUGES = {0xE1BBC, 0x2A490C, 0x2A451C, 0x29B7D4, 0x2A4324, 0x470E70, 0x64571C}


class Hunt(Replay):
    grid_hooks = Replay.grid_hooks | GAUGES
    inline_hooks = Replay.inline_hooks | GAUGES

    def __init__(self, image, jewels, weapon="bherna_great_sword"):
        super().__init__(image, ["sdk", "plugin"], fixtures=False, weapons=False, before_select=gear())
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
        self.stub(0x29CEC4, lambda *_: 0)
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
        self.hunter_clock(self.actor)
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
        assert 0x2A4804 not in g.hooks and (0x2A4824 in g.hooks) == bool(extra)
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
    import world_defiance
    import world_defense
    import world_impact
    import world_movement
    import world_series
    import world_sharing
    import world_utility
    import world_weapon

    checks = {
        "production": production,
        "branch": branch,
        "charms": charms,
        "party": party,
        "gauges": gauges,
        "notices": notices,
        "shots": shots,
        "condition": world_condition.verify,
        "defiance": world_defiance.verify,
        "defense": world_defense.verify,
        "impact": world_impact.verify,
        "movement": world_movement.verify,
        "series": world_series.verify,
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
