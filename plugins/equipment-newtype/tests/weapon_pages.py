"""Read the actual NRO draw lists, including resident extension callbacks."""

import subprocess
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
    choose,
    focus,
    step,
    start_ui,
    install_localized_tables,
)
from pack_source import CONTENT, definitions, read_pack, tuning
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
        g.equip_file(gear, look=look, tuning=tuning(*mods))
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
        eq = g.equip_file("iron_hh", look="steel_hh", tuning=tuning(*mods))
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

    g.equip_file("iron_ig", look="steel_ig", tuning=tuning("kinsect_2", "speed_12"))
    current = insect(2)
    summary = f"{current} Lv.4"
    assert summary in step(g, 0)
    stats = step(g, X)
    assert summary in stats and "< 1/2 >" in stats
    lines = show("kinsect", LEFT)
    assert "猎虫信息" in lines and insect(12) not in lines, lines
    after(lines, "当前猎虫", [current, "初始种", insect(1), "猎虫等级", "Lv.4"])
    after(lines, "力量", ["6", "耐力", "5", "速度", "12"])
    after(lines, "属性等级", list("火3水0雷2龙0冰0"))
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

    g.equip_file("iron_sa", look="steel_sa", tuning=tuning("sa_phial_2"))
    sa = show("sa", 0)
    assert "麻痹瓶 20" in sa and "灭龙瓶 30" not in sa, sa
    stats = step(g, X)
    assert "麻痹瓶 20" in stats and step(g, RIGHT) == stats
    g.equip_file("steel_cb", look="iron_cb")
    assert "强属性瓶" in step(g, 0)
    g.equip_file(
        "iron_lbg",
        look="rathalos_lbg",
        tuning=tuning("light_barrel_1", "scope_1", "rapid_2", "internal_6"),
    )
    lbg = show("lbg", 0)
    assert "消音器 · 瞄准镜" in lbg, lbg
    initial = g.snapshot()
    stats = show("light-mods", X)
    assert {"消音器", "瞄准镜", "已安装", "< 1/3 >"} <= set(stats), stats
    shots = show("light-shells", RIGHT)
    assert "弹种表" in shots and "散弹1" not in shots, shots
    assert shots[shots.index("通常弹2") + 1 : shots.index("通常弹2") + 3] == [
        "5发",
        "×3",
    ], shots
    assert step(g, L, R, ZL, ZR, A) == shots
    inside = show("light-internal", RIGHT)
    assert "内藏弹" in inside and "6发" in inside and "20" in inside, inside
    assert step(g, RIGHT) == stats and step(g, LEFT) == inside
    assert step(g, B) == lbg and g.snapshot() == initial
    g.equip_file("steel_hbg", look="iron_hbg")
    assert "盾牌 · 瞄准镜" in show("hbg", 0)
    hbg = show("heavy-shells", X, RIGHT)
    assert {"蹲射", "贯通弹2", "12发"} <= set(hbg) and "速射" not in hbg, hbg
    g.equip_file(
        "iron_bow",
        look="steel_bow",
        tuning=tuning(
            "bow_arc_2", "bow_level_4", "bow_shot_14", "poison_2", "power_1", "close_2"
        ),
    )
    assert "爆裂" in step(g, 0)
    overview = step(g, X, 0)
    assert "蓄力阶段" in overview and "枪口改造" not in overview
    mouse.wheel = "Wheel Down"
    arrows = show("arrows", 0)
    assert {"蓄力箭种", "贯穿 Lv.4", "蓄力 4"} <= set(arrows), arrows
    mouse.x, mouse.y, mouse.buttons = 909, 99, 1
    bottles = show("coatings", 0)
    assert {"可用瓶种", "接击瓶", "毒瓶", "强击瓶2"} <= set(bottles) and bottles.count(
        "强化"
    ) == 2, bottles
    mouse.buttons = 0
    assert step(g, 0, B, X) == overview

    # Tonfa and bow share numeric kind 17; extension pages are keyed by feature.
    content = definitions("extended")["equipment"]
    for kind, keys, check in [
        (16, ("magnet_cost_80", "magnet_gain_150"), "回复 150%"),
        (18, ("axe_cost_80", "axe_regen_150"), "油耗 80%"),
        (17, ("tonfa_ex_150", "tonfa_combo_125"), "EX 150%"),
    ]:
        name = next(k for k, e in content.items() if e["model"]["kind"] == kind)
        g.equip_file(name, tuning=tuning(*keys))
        summary = show("custom-" + str(kind), 0)
        assert check in summary and "曲射" not in summary, (summary, g.logs[-5:])
        assert check in step(g, X)
    custom = show("tonfa", RIGHT)
    assert {"穿龙棍 · 连携", "连携等级", "威力加成", "连携 125%", "EX 150%"} <= set(
        custom
    ), custom
    assert "蓄力箭种" not in custom
    # Exercise all 33 magazine slots without altering the shipped sample.
    g = replay(image, ["sdk", "plugin"], weapons=full_ammo_pack())
    start_ui(g)
    install_localized_tables(g)
    g.equip_file("iron_lbg")
    overview = step(g, 0, X)
    assert "< 1/5 >" in overview, overview
    capacities = []
    for page in (2, 3, 4):
        lines = show(f"full-{page}", RIGHT)
        assert f"< {page}/5 >" in lines and "弹种表" in lines, lines
        capacities.extend(
            int(s[:-1]) for s in lines if s.endswith("发") and s[:-1].isdigit()
        )
    assert capacities == list(range(1, 34)), capacities
    assert "内藏弹" in step(g, RIGHT) and step(g, RIGHT) == overview
    print(
        "Weapon panels: dual blade offhand, shelling, melodies, kinsects, phials, barrels, scopes, "
        "explicit rapid/siege, internal ammo, bow, extension UI and modal paging passed"
    )


def full_ammo_pack():
    pack = read_pack(CONTENT / "weapons.yaml")
    ammo = pack["definitions"]["equipment"]["iron_lbg"]["features"]["bowgun:ammo"]["ammo"]
    for i in range(33):
        key = {0: "normal_1", 1: "normal_2", 4: "pierce_2"}.get(i, f"shell_{i}")
        ammo[key] = {"capacity": i + 1}
    with tempfile.TemporaryDirectory() as tmp:
        source = Path(tmp) / "weapons.yaml"
        result = source.with_suffix(".ntc")
        source.write_text(
            yaml.safe_dump(pack, allow_unicode=True, sort_keys=False), encoding="utf-8"
        )
        subprocess.run(
            [
                "cargo",
                "run",
                "--quiet",
                "--manifest-path",
                "crates/equipment-newtype-core/Cargo.toml",
                "--example",
                "compile",
                "--",
                source,
                result,
            ],
            check=True,
            cwd=CONTENT.parents[2],
        )
        return result.read_bytes()
