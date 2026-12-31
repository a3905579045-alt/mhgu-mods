"""Read the release NRO draw lists using test weapon definitions."""

import tempfile
from pathlib import Path

import yaml

from panel_cases import (
    A,
    B,
    X,
    Y,
    LEFT,
    RIGHT,
    L,
    R,
    ZL,
    ZR,
    DOWN,
    choose,
    focus,
    step,
    start_ui,
    install_localized_tables,
)
from pack_source import FIXTURES, compile_pack, read_pack, tuning
from weapon_cases import record
from mouse_cases import Mouse


def verify_affixes(g, show):
    g.equip_file("iron_ls", look="steel_ls")
    step(g, 0, L, L)
    choose(g, "装备客制", "太刀", "#01")

    def traits(*names):
        lines = step(g, Y)
        assert not any(
            s.startswith(("二名加成", "固有效果", "负会心幅度")) for s in lines
        )
        expected = ["词条  " + " · ".join(names)] if names else []
        assert [s for s in lines if s.startswith("词条")] == expected, lines
        if len(names) == 2:
            show("affixes")
        step(g, B)

    def apply(label, change):
        focus(g, label)
        lines = g.draw_ui()
        assert change in lines and "负会心幅度" not in "".join(lines), lines
        undo = change.startswith("- ")
        assert ("撤销" in lines) == undo
        assert "撤销二名加成" not in lines and "撤销固有效果" not in lines
        result = step(g, A, A)
        assert ("撤销" in result) != undo and "操作未完成" not in result, result

    traits()
    focus(g, "锋利度等级 10")
    pending = show("augment", A, A)
    assert {"已客制", "撤销", "撤销后", "0 z"} <= set(pending), pending
    assert "撤销客制  锋利度等级 10" in step(g, A)
    assert step(g, B) == pending and step(g, Y, B) == pending
    focus(g, "锋利度等级 12")
    assert "锋利度等级 10 → 12" in " ".join(g.draw_ui())
    changed = step(g, A, A)
    assert changed.count("已客制") == 1 and "锋利度等级 12 → 4" in " ".join(changed), (
        changed
    )
    cleared = step(g, A, A)
    assert "已客制" not in cleared and "客制后" in cleared
    apply("二名狩技槽加成", "+ 二名狩技槽加成")
    traits("二名狩技槽加成")
    apply("回避回复锋利度", "+ 回避磨刀")
    traits("二名狩技槽加成", "回避磨刀")
    apply("狂龙双会心 -20%", "回避磨刀 → 狂龙双会心 -20%")
    traits("二名狩技槽加成", "狂龙双会心 -20%")
    apply("二名狩技槽加成", "- 二名狩技槽加成")
    traits("狂龙双会心 -20%")
    apply("狂龙双会心 -20%", "- 狂龙双会心 -20%")
    traits()
    print(
        "Weapon affixes: active only, grouped display, replacement and independent removal"
    )


def verify_melee(g, show):
    install_localized_tables(g, weapons=True)

    def after(lines, key, expected):
        start = lines.index(key) + 1
        assert lines[start : start + len(expected)] == expected, lines

    g.equip_file("iron_db", look="steel_db")
    after(step(g, 0), "冰", ["12", "毒", "10"])
    labels = [
        r for r in g.ui.commands
        if r[0] == "text" and r[1] != 0xB0000000 and r[-1] in ("冰", "毒")
    ]
    assert len(labels) == 2 and labels[0][2] == labels[1][2], labels
    for _, _, x, y, _, label in labels:
        assert any(
            r[0] == "path" and not r[3]
            and all(x - 34 < px < x and y - 6 < py < y + 26 for px, py in r[2])
            for r in g.ui.commands
        ), label
    stats = show("offhand-abilities", X)
    after(stats, "冰", ["12", "毒", "10"])
    assert "冰耐性" in stats
    step(g, B, L, L)
    choose(g, "装备客制", "双剑", "#01")
    focus(g, "副手毒 +8")
    after(show("offhand", 0), "副手毒", ["10", "→", "18"])
    after(step(g, X), "冰", ["12", "毒", "18"])
    after(step(g, B, A, A), "副手毒", ["18", "→", "10"])
    assert "副手毒 18" in step(g, Y)
    rec = g.get(g.actor + 5060) + 24
    assert [g.run(0xDBA5C, rec, i) for i in (0, 1)] == [12, 18]
    step(g, B, A, A)
    rec = g.get(g.actor + 5060) + 24
    assert [g.run(0xDBA5C, rec, i) for i in (0, 1)] == [12, 10]

    for gear, look, mods, expected in [
        ("iron_gl", "steel_gl", (), "通常型 Lv.2"),
        ("steel_gl", "iron_gl", (), "扩散型 Lv.3"),
        ("iron_gl", "steel_gl", ("shell_type_2", "shell_level_5"), "放射型 Lv.5"),
    ]:
        g.equip_file(gear, look=look, modifiers=tuning(*mods))
        after(step(g, 0), "炮击", [expected])
        stats = show("gunlance-" + expected[-1], X)
        after(stats, "炮击", [expected])
        assert step(g, RIGHT) == stats

    def message(table, index):
        return g.string(g.run(0xB84114, g.get(table), index))

    scores = g.alloc(75 * 4)
    for song, mods, tones in [
        (0, (), "白红蓝"),
        (2, ("notes_2",), "紫红蓝"),
        (5, ("notes_5",), "白绿红"),
    ]:
        eq = g.equip_file("iron_hh", look="steel_hh", modifiers=tuning(*mods))
        _, level = record(g, eq)
        assert g.cpu.mem_read(level + 18, 1)[0] == song
        # Ask GU for the playable rows on the actual private weapon level.
        count = g.run(0x13F2C0, g.tables, level, scores)
        assert 0 < count <= 8
        expected = []
        for i in range(count):
            row = g.run(0x13F2B8, g.tables, g.get(scores + 4 * i))
            notes = g.cpu.mem_read(row + 4, 4)
            info = g.run(0x13F2B0, g.tables, g.cpu.mem_read(row + 8, 1)[0])
            sequence = ["?白紫红蓝绿黄青橙"[n] for n in reversed(notes) if n]
            expected.extend("→".join(sequence))
            expected.append(message(0x1856B60, 3 * g.get(info + 4)))
        after(step(g, 0), "音色", list(tones))
        stats = step(g, X)
        after(stats, "音色", list(tones))
        lines = show(f"melodies-{song}", RIGHT)
        assert {"旋律表", "吹奏顺序", "< 2/2 >"} <= set(lines), lines
        after(lines, "音色", list(tones))
        after(lines, "旋律效果", expected)
        assert step(g, RIGHT) == stats

    def insect(index):
        row = g.run(0x13F518, g.tables, index)
        return message(0x1856B64, g.get(row + 52))

    g.equip_file("iron_ig", look="steel_ig", modifiers=tuning("kinsect_2", "speed_12"))
    current = insect(2)
    summary = f"{current} Lv.4"
    assert summary in step(g, 0)
    stats = step(g, X)
    assert summary in stats and "< 1/2 >" in stats
    lines = show("kinsect", LEFT)
    assert "猎虫信息" in lines and insect(12) not in lines, lines
    after(lines, "当前猎虫", [current, "初始种", insect(1), "猎虫等级", "Lv.4"])
    after(lines, "力量", ["6", "耐力", "5", "速度", "12"])
    after(lines, "属性等级", list("火3水0雷2冰0龙0"))
    assert step(g, RIGHT) == stats


def verify_weapon_pages(image, replay, capture):
    # Each replay uses a monotonic heap. Release the melee fixture before
    # loading the extended weapon packs and their repeated save workspaces.
    g = replay(image, ["sdk", "plugin"])
    start_ui(g)

    def show(name, *keys):
        lines = step(g, *keys)
        if capture:
            capture("weapon-" + name, g.ui.commands)
        return lines

    verify_affixes(g, show)
    verify_melee(g, show)
    del g
    mouse = Mouse()
    g = replay(
        image, ["sdk", "plugin", "tonfa", "magnet-spike", "accel-axe"], mouse=mouse
    )
    start_ui(g)
    install_localized_tables(g)

    g.equip_file("iron_sa", look="steel_sa", modifiers=tuning("sa_phial_2"))
    sa = show("sa", 0)
    assert "麻痹瓶 20" in sa and "灭龙瓶 30" not in sa, sa
    stats = step(g, X)
    assert "麻痹瓶 20" in stats and step(g, RIGHT) == stats
    g.equip_file("steel_cb", look="iron_cb")
    assert "强属性瓶" in step(g, 0)
    g.equip_file(
        "iron_lbg",
        look="rathalos_lbg",
        modifiers=tuning("light_barrel_1", "scope_1", "rapid_2", "internal_6"),
    )
    lbg = show("lbg", 0)
    assert "消音器 · 瞄准镜" in lbg, lbg
    assert "弹种表  3种 · 内藏1种" in lbg, lbg
    assert not any("通常弹" in s or "速射" in s for s in lbg), lbg
    initial = g.snapshot()
    stats = show("light-mods", X)
    assert {"消音器", "瞄准镜", "已安装", "弹种表", "< 1/2 >"} <= set(stats), stats
    shots = show("light-shells", RIGHT)
    assert "弹种表" in shots and "散弹1" not in shots, shots
    assert shots[shots.index("通常弹2") + 1 : shots.index("通常弹2") + 3] == [
        "5发",
        "×3",
    ], shots
    assert step(g, L, R, ZL, ZR, A) == shots
    assert {"内藏弹", "6发", "20", "携带"} <= set(shots), shots
    assert step(g, RIGHT) == stats and step(g, LEFT) == shots
    assert step(g, B) == lbg and g.snapshot() == initial
    assert step(g, LEFT) == shots
    assert step(g, X) == lbg
    x, y = next(r[2:4] for r in g.ui.commands if r[0] == "text" and r[-1].startswith("弹种表  "))
    mouse.x, mouse.y, mouse.buttons = x + 3, y + 4, 1
    assert step(g, 0) == shots
    mouse.buttons = 0
    assert step(g, 0, B) == lbg
    g.equip_file("steel_hbg", look="iron_hbg")
    assert "盾牌 · 瞄准镜" in show("hbg", 0)
    hbg = show("heavy-shells", X, RIGHT)
    assert {"蹲射", "贯通弹2", "12发"} <= set(hbg) and "速射" not in hbg, hbg
    g.equip_file(
        "iron_bow",
        look="steel_bow",
        modifiers=tuning(
            "bow_arc_2", "bow_level_4", "bow_shot_14", "poison_2", "power_1", "close_2"
        ),
    )
    card = show("bow-card", 0)
    assert {"爆裂", "贯穿4", "4段", "蓄力箭种"} <= set(card), card
    overview = step(g, X, 0)
    assert "蓄力阶段" in overview and "枪口改造" not in overview
    mouse.wheel = "Wheel Down"
    arrows = show("arrows", 0)
    assert {"蓄力箭种", "贯穿 Lv.4", "蓄力 4"} <= set(arrows), arrows
    mouse.x, mouse.y, mouse.buttons = 909, 99, 1
    assert {"可用瓶种", "接击瓶", "毒瓶", "强击瓶2"} <= set(arrows) and arrows.count(
        "强化"
    ) == 2, arrows
    assert step(g, 0) == overview
    mouse.buttons = 0
    assert step(g, 0, B, X) == overview

    # Tonfa and bow share numeric kind 17. No plugin supplies an extra page.
    g.equip_file("tonfa_4353")
    step(g, 0)
    stats = step(g, X)
    assert "曲射" not in stats and "蓄力箭种" not in stats
    assert step(g, RIGHT) == stats
    # Exercise all 33 magazine slots without changing the fixture on disk.
    g = replay(image, ["sdk", "plugin"], weapons=full_ammo_pack())
    start_ui(g)
    install_localized_tables(g)
    g.equip_file("iron_lbg")
    overview = step(g, 0, X)
    assert "< 1/2 >" in overview, overview
    lines = show("full-ammo", RIGHT)
    assert {"< 2/2 >", "弹种表", "炼金狩技弹药", "内藏弹", "携带"} <= set(lines), lines
    capacities = [int(s[:-1]) for s in lines if s.endswith("发") and s[:-1].isdigit()]
    assert capacities == [*range(1, 34), 4, 3, 2, 5, 1], capacities
    assert step(g, RIGHT) == overview
    print(
        "Weapon panels: dual blade offhand, shelling, melodies, kinsects, phials, barrels, scopes, "
        "explicit rapid/siege, internal ammo, bow, registered weapons and modal paging passed"
    )


def full_ammo_pack():
    pack = read_pack(FIXTURES / "weapons.yaml")
    ammo = pack["definitions"]["equipment"]["iron_lbg"]["features"]["bowgun:ammo"]["ammo"]
    for i in range(33):
        key = {0: "normal_1", 1: "normal_2", 4: "pierce_2"}.get(i, f"shell_{i}")
        ammo[key] = {"capacity": i + 1}
    pack["definitions"]["equipment"]["iron_lbg"]["features"]["bowgun:internal"] = {
        "shell": [60, 33, 41, 44, 73], "carry": [20, 9, 12, 25, 8], "capacity": [4, 3, 2, 5, 1]
    }
    with tempfile.TemporaryDirectory() as tmp:
        source = Path(tmp) / "weapons.yaml"
        source.write_text(
            yaml.safe_dump(pack, allow_unicode=True, sort_keys=False), encoding="utf-8"
        )
        return compile_pack(source)


def verify_ranged(image, replay, capture):
    """Use the shipped G-rank nodes and actual weapon skills, not just test packs."""
    mouse = Mouse()
    g = replay(image, ["plugin", "sdk"], fixtures=False, mouse=mouse)
    start_ui(g)
    install_localized_tables(g)

    def show(name, *keys):
        rows = step(g, *keys)
        if capture:
            capture("ranged-" + name, g.ui.commands)
        return rows

    def link(title):
        x, y = next(r[2:4] for r in g.ui.commands if r[0] == "text"
                    and r[1] != 0xB0000000 and r[-1].startswith(title))
        mouse.x, mouse.y = x + 3, y + 4
        step(g, 0)
        mouse.buttons = 1
        rows = step(g, 0)
        mouse.buttons = 0
        step(g, 0)
        return rows

    # Magic Lamp fills every standard and internal slot. A spare Ice Bow
    # carries a Mighty Bow Jewel; a second copy has no charge skill.
    extra = [
        dict(id=2, equipment="g_10_35_7"),
        dict(id=3, equipment="g_10_35_7", sockets={"1": "bow_charge_plus"}),
        dict(id=4, equipment="g_4_64_5"),
        dict(id=5, equipment="g_6_86_3"),
    ]
    g.equip_file("g_6_52_6", extra=extra)
    detail = show("light", 0)
    original = g.snapshot()
    assert "弹种表  33种 · 内藏5种" in detail, detail
    assert not any("通常弹" in s or "速射" in s for s in detail), detail
    ammo = show("standard", LEFT)
    assert {"通常弹1", "炼金狩技弹药", "速射", "内藏弹", "携带"} <= set(ammo), ammo
    assert ammo.count("装填") == 4 and "蹲射" not in ammo
    assert step(g, B) == detail
    assert link("弹种表  ") == ammo
    step(g, B, A, DOWN)
    locked = show("bow-card", 0)
    assert {"连射3", "贯穿4", "重射5", "扩散4", "4段 锁"} <= set(locked), locked
    arrows = link("蓄力箭种  ")
    assert {"未解锁", "可用瓶种", "可用蓄力  3 段"} <= set(arrows), arrows
    for stage, name in enumerate(["连射 Lv.3", "贯穿 Lv.4", "重射 Lv.5", "扩散 Lv.4"], 1):
        assert arrows[arrows.index(f"蓄力 {stage}") + 1] == name, arrows
    show("bow", 0)
    assert step(g, B) == locked
    plus = show("bow-plus", DOWN, X, RIGHT)
    assert "可用蓄力  4 段" in plus and "未解锁" not in plus, plus
    heavy = show("heavy", B, DOWN, X, RIGHT)
    assert {"内藏弹", "蹲射", "携带"} <= set(heavy) and "速射" not in heavy, heavy
    # Ahtal-Ka has a rapid-fire record for Normal 2 but its load flag is off.
    limited = show("locked-ammo", B, DOWN, X, RIGHT)
    assert "通常弹2" not in limited and "可用弹药" in limited, limited
    step(g, B, B, R, RIGHT)
    assert "未解锁" in link("蓄力箭种  ")
    assert "可用蓄力  4 段" in step(g, B, RIGHT, X, RIGHT)
    # Even an unaffordable smithy node displays its own ammunition, not
    # the worn bowgun. Clicking the link must not commit the transaction.
    step(g, B, L, L, L)
    choose(g, "生产武器", "弓")
    tree = show("smithy", 0)
    assert "金钱或素材不足" in tree and any(s.startswith("蓄力箭种  ") for s in tree), tree
    assert "可用瓶种" in link("蓄力箭种  ")
    assert step(g, B) == tree
    assert g.snapshot() == original
    print("G-rank ranged pages: 33+5 shells, disabled ammo, siege, four shot families, charge skill, box and smithy passed")
