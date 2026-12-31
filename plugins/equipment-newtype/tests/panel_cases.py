"""Play actual edges into the GU controllers, then inspect the Forge draw list."""

from smithy_scene import DIM, verify_smithy_scene
from status_scene import check_abilities, verify_status
from vitals_scene import verify_vitals

A, B, X, Y = 0x2000, 0x4000, 0x1000, 0x8000
UP, RIGHT, DOWN, LEFT = 0x10, 0x20, 0x40, 0x80
L, R, ZL, ZR = 0x100, 0x200, 0x400, 0x800


def start_ui(g):
    """Initialize the real plugin font and run its first Forge render callback."""
    g.run(g.ui.init, 0, 0, 0)
    assert g.ui.font and not g.draw_ui()


def step(g, *keys):
    for button in keys:
        g.press(button)
    return g.draw_ui()


def focus(g, label):
    """Navigate using only the visible highlighted row from the release NRO."""
    seen = set()
    tried_col = False
    while True:
        # Unaffordable offers keep their dim text even under the cursor.
        active = [r[2:6] for r in g.ui.commands if r[:2] == ("rect", 0xEE296B69)]
        highlighted = tuple(
            r[-1]
            for r in g.ui.commands
            if r[0] == "text"
            and (
                r[1] == 0xFFA0FFF5
                or r[1] == DIM
                and any(x <= r[2] < x + w and y <= r[3] < y + h for x, y, w, h in active)
            )
            and (r[2] < 650 and 85 <= r[3] <= 644 or r[2] > 850 and 140 <= r[3] <= 644)
        )
        if label in highlighted:
            return
        if highlighted in seen and not tried_col:
            tried_col = True
            step(g, RIGHT)
            continue
        assert highlighted and highlighted not in seen, (
            label,
            highlighted,
            seen,
            g.draw_ui(),
        )
        seen.add(highlighted)
        step(g, DOWN)


def choose(g, label, *path):
    for target in (label, *path):
        focus(g, target)
        result = step(g, A)
    return result


def install_box_widgets(g):
    """Recreate 5C1CE0's two menu roots and GU's resident help widgets.
    Exercise the native visibility calls, including the recursive event walk.
    """
    from unicorn import UC_HOOK_CODE
    from unicorn.arm_const import UC_ARM_REG_R0

    for addr in (0x56DE60, 0x56DFAC, 0x65CB3C):
        g.cpu.hook_del(g.traps.pop(addr))
    # Keep the harness lookup for other scenes, use actual slots in this one.
    slots = g.alloc(4)
    g.put(g.owner + 48, 1)
    g.put(g.owner + 52, slots)
    g.put(slots, g.panel)
    g.put(g.panel + 12, g.sub)
    g.put(g.sub + 8, g.panel)
    sub_vt = g.alloc(112)
    g.cpu.mem_write(sub_vt, bytes(g.cpu.mem_read(g.get(g.sub), 112)))
    for offset in (24, 28, 64):
        g.put(sub_vt + offset, g.get(0x1771188 + offset))

    def setup(widget, vt, groups):
        g.put(widget, vt)
        g.put(widget + 24, 1)
        g.put(widget + 36, g.layout)
        g.put(widget + 68, len(groups))
        for index, group in enumerate(groups):
            g.put(widget + 40 + index * 4, group)

    setup(g.panel, 0x1771188, [0])
    setup(g.sub, sub_vt, [15])
    # Resident slots 4/5 have independent layouts in game. Supply distinct
    # unused group IDs in the fixture so their visibility can be observed.
    ui, resident, panels = g.alloc(512), g.alloc(64), g.alloc(32)
    g.put(0x1899458, ui)
    g.put(ui + 328, resident)
    g.put(resident + 48, 8)
    g.put(resident + 52, panels)
    for slot, vt, groups in [(4, 0x1777B48, [3]), (5, 0x1777C60, [4, 8])]:
        w = g.alloc(720)
        g.put(panels + 4 * slot, w)
        setup(w, vt, groups)
    g.stub(0x65CB3C, lambda owner, slot, *_: g.get(g.get(owner + 52) + 4 * slot))
    calls = []
    for pc, visible in [(0x56DC28, 1), (0x56DC88, 0)]:

        def record(cpu, *_, value=visible):
            if cpu.reg_read(UC_ARM_REG_R0) == g.panel:
                calls.append(value)

        g.cpu.hook_add(UC_HOOK_CODE, record, begin=pc, end=pc)
    return calls


def box_groups(g):
    return [bool(g.get(g.nodes[i] + 84) & 2) for i in (0, 15, 3, 4, 8)]


def verify_box_visibility(image, replay):
    g = replay(image, ["sdk", "plugin"])
    start_ui(g)
    install_box_widgets(g)
    assert "切换装备系统" in step(g, UP, A)
    assert box_groups(g) == [False] * 5, box_groups(g)
    assert not step(g, B)
    assert box_groups(g) == [True] * 5 and g.get(g.owner + 132) == 6
    assert "装备详情" in step(g, A, DOWN, A, A)
    assert box_groups(g) == [False] * 5
    step(g, DOWN, DOWN, DOWN, DOWN, DOWN)
    assert box_groups(g) == [False] * 5
    assert not step(g, B)
    # GU returns to the main box here, so 5C2034 hides Null_sub again.
    assert g.get(g.owner + 88) == 0 and box_groups(g) == [
        True,
        False,
        True,
        True,
        True,
    ], box_groups(g)
    g.open_menu()
    g.run(0x54533C, g.layout, 4, 0)
    assert "装备详情" in step(g, 0)
    assert box_groups(g) == [False] * 5
    g.stub(g.trampolines[0x713CC4], lambda owner, *_: owner)
    g.run(0x713CC4, g.owner)
    # Only the resident controller survives destruction. Its previously
    # hidden key group must remain hidden.
    assert box_groups(g)[2:] == [True, False, True], box_groups(g)
    print(
        "Box: GU parent, submenu, resident help and prompts hide and restore together"
    )


def install_keyboard(g):
    """Run GU's keyboard constructor, limits, ShowKeyboard driver and teardown.
    Only the platform import boundary supplies system text input."""
    g.put(0x18A6320, g.get(0x18A6308))
    replies = []

    def header(config, text, *_):
        assert bytes(g.cpu.mem_read(text, 13)).decode() == "组合名称\0"

    def initial(args, text, *_):
        assert g.get(args + 940) == 12 and g.get(args) == 0
        expected = (replies[0][0] + "\0").encode("utf-16-le")
        assert g.cpu.mem_read(text, len(expected)) == expected

    def show(output, args, *_):
        assert g.get(args + 1016) and g.get(args + 1020) == 4096
        assert g.get(output) and g.get(output + 4) == 2048
        _, answer = replies.pop(0)
        if answer is None:
            return 0x29F
        g.cpu.mem_write(g.get(output), answer.encode() + b"\0")
        return 0

    for addr, callback in [
        (0x13F05D4, lambda *_: 0),
        (0x13F05E0, lambda *_: 4096),
        (0x13F05EC, lambda *_: 2048),
        (0x13F00F4, header),
        (0x13F05F8, initial),
        (0x13F0604, show),
    ]:
        g.stub(addr, callback)
    return replies


def verify_recovery(image, replay):
    g = replay(image, ["sdk", "plugin"])
    # Classic cannot enter a second equipment UI without the Forge callback.
    assert not g.draw_ui()
    assert "Newtype 界面不可用" in g.press(X)
    assert not any("切回 Classic" in text for text in g.labels.values())
    g.press(A)
    assert g.snapshot()[1] == 0
    g.equip_file("starter_blade")
    before = g.snapshot()[3:]
    assert any("切回 Classic" in text for text in g.press(0))
    g.press(DOWN)
    g.press(B)
    assert g.get(g.owner + 88) == 0 and g.snapshot()[1] == 1
    g.open_menu()
    g.cpu.mem_write(g.net + 1598, b"\x01")
    assert "暂时无法切换" in g.press(0)
    assert "暂时无法切换" in g.press(A)
    # The equipment is still active outside an editable online hub.
    assert g.snapshot()[1] == 1
    g.cpu.mem_write(g.net + 1598, b"\x00")
    assert g.snapshot()[3:] == before
    assert any("切回 Classic" in text for text in g.press(A))
    assert g.snapshot()[1] == 1
    start_ui(g)
    assert "装备详情" in step(g, A)
    assert g.snapshot()[3:] == before
    # A lost font while choosing an action must not convert that edge into
    # a switch, nor leave an invisible overlay consuming the next button.
    g.put(g.ui.io + 44, 0)
    g.run(g.ui.init, 0, 0, 0)
    assert any("切回 Classic" in text for text in g.press(A))
    assert not g.draw_ui() and g.snapshot()[1] == 1
    g.press(A)
    assert g.snapshot()[1] == 0 and g.get(g.actor + 5060) == g.classic
    print(
        "No renderer: Classic preserved, B exits, blocked switch, render recovery and explicit Classic return"
    )


def verify_panels(image, replay):
    native = replay(image, ["sdk"])
    verify_vitals(native)
    verify_smithy_scene(native)
    verify_recovery(image, replay)
    g = replay(image, ["sdk", "plugin"])
    start_ui(g)
    calls = install_box_widgets(g)
    assert "切换装备系统" in step(g, X)
    assert calls == [0]
    assert "领取初始装备并切换至 Newtype" in step(g, DOWN, A)
    rows = step(g, A)
    assert "装备详情" in rows and "初始大剑 #01" in rows and "锋利度" in rows, rows
    assert g.snapshot()[1] == 1
    overview = step(g, X)
    check_abilities(overview)
    assert "公会风格" not in overview and "公会" in overview
    assert "狩技 2" in overview and "狩技 3" not in overview
    assert step(g, R, DOWN, A) == overview
    assert "装备详情" in step(g, B)
    assert "更换装备" in step(g, A) and "穿戴" in g.draw_ui()
    assert step(g, B) == rows
    assert "更换武器" in step(g, RIGHT) and "风格与狩技" in g.draw_ui()
    assert "更换武器" in step(g, R)
    assert "人物状态" not in rows
    assert step(g, B, Y) == rows
    tabs = ["更换装备", "装备箱", "装备组合", "防具幻化", "装饰品", "铁匠工房", "切换系统"]
    for key, order in ((R, tabs[1:] + tabs[:1]), (L, list(reversed(tabs)))):
        for expected in order:
            assert "人物状态" not in step(g, key)
            selected = [
                r[-1]
                for r in g.ui.commands
                if r[0] == "text" and r[1] == 0xFFA0FFF5 and r[3] < 60
            ]
            assert selected == [expected], (expected, selected)
    assert not step(g, B)
    assert calls == [0, 1]
    g.open_menu()
    assert "装备详情" in step(g, 0)
    assert calls == [0, 1, 0]
    # Destroying another controller cannot close this overlay. A forced
    # close of its owner must return control even without a B edge.
    g.stub(g.trampolines[0x713CC4], lambda owner, *_: owner)
    other = g.alloc(64)
    assert g.run(0x713CC4, other) == other and g.draw_ui()
    assert g.run(0x713CC4, g.owner) == g.owner and not g.draw_ui()
    assert calls == [0, 1, 0]
    g.put(g.pad + 27644, 0)
    verify_vitals(g)
    verify_status(g)
    verify_smithy_scene(g)
    showcase(image, replay)


def install_localized_tables(g, *, arts=False, weapons=False):
    """Populate the native GMD lookup for stock materials and the Classic sword."""
    import os
    import struct
    from pathlib import Path

    root = Path(__file__).resolve().parents[3]
    folder = (
        Path(os.getenv("MHGU_ROMFS", root / "game_resources/mhgu"))
        / "nativeNX/chS/table"
    )
    tables = [(0x18583AC, "itemData"), (0x1856B20, "weapon00MsgData")]
    if weapons:
        tables.extend([(0x1856B60, "fueMusicInfData"), (0x1856B64, "insectData")])
    if arts:
        tables.append((0x1896B9C, "hunterArtsData"))
        data = (g.rom_root / "table/hunterArtsData.hta").read_bytes()
        count = struct.unpack_from("<I", data, 4)[0]
        width = (len(data) - 8) // count
        manager, table, records = g.alloc(32), g.alloc(112), g.alloc(32 * count)
        g.put(0x1896B98, manager)
        g.put(manager + 28, table)
        g.put(table + 100, count)
        g.put(table + 108, records)
        for i in range(count):
            g.cpu.mem_write(
                records + 32 * i + 4, data[8 + i * width : 8 + (i + 1) * width]
            )
    for offset, file in tables:
        data = (folder / (file + "_chS.gmd")).read_bytes()
        strings = data[-struct.unpack_from("<I", data, 32)[0] :]
        start = g.alloc(len(strings))
        g.cpu.mem_write(start, strings)
        rows = strings.split(b"\0")[:-1]
        gmd, indices = g.alloc(160), g.alloc(len(rows) * 4)
        g.put(offset, gmd)
        g.put(gmd + 136, len(rows))
        g.put(gmd + 152, indices)
        for j, entry in enumerate(rows):
            g.put(indices + j * 4, start)
            start += len(entry) + 1
    # GU 126DD8 -> 13F14C uses the localized w00m rows as the name index.
    data = (folder / "weapon00MsgData.w00m").read_bytes()
    count = struct.unpack_from("<I", data, 4)[0]
    table, records = g.alloc(128), g.alloc(8 * count)
    g.put(g.tables + 300, 1)
    g.put(g.tables + 192, table)
    g.put(table + 100, count)
    g.put(table + 108, records)
    for index in (0, 1, 27):
        record = records + index * 8
        g.run(0xF7B54, record)
        g.put(record + 4, struct.unpack_from("<I", data, 8 + index * 4)[0])
    g.cpu.hook_del(g.traps.pop(0xB84114))


def showcase(image, replay, capture=None):
    """Ten real craftable jewels and two copies of one weapon. No disk saves."""
    import json
    import subprocess

    from gu_replay import PLAYER
    from pack_source import definitions

    config = definitions("base")
    pieces = [
        "rathalos_great_sword",
        "rathalos_head",
        "rathalos_chest",
        "ceanataur_arms",
        "ceanataur_waist",
        "ceanataur_legs",
        "attack_charm",
        "rathalos_great_sword",
        "starter_blade",
        "starter_head",
        "starter_chest",
        "starter_arms",
        "starter_waist",
        "starter_legs",
        "rathalos_lbg",
        "rathalos_lbg",
    ]
    slots = ["weapon", "head", "chest", "arms", "waist", "legs", "charm"]
    items = [dict(id=i, equipment=k) for i, k in enumerate(pieces, 1)]
    for item in items:
        if config["equipment"].get(item["equipment"], {}).get("slot") in slots[1:6]:
            item["armor_level"] = 1
    items[0]["sockets"] = {"2": "eye"}
    items[7]["weapon_appearance"] = "starter_blade"
    # Nonzero mixed signs also detect swapped GU ice/dragon ordering.
    items[1]["modifiers"] = [
        {"stat": {"resistance": key}, "operations": [{"op": "Add", "value": n}]}
        for key, n in (("fire", 3), ("water", 6), ("thunder", -10), ("dragon", -3))
    ]
    state = dict(
        version=1,
        character_id=0x1255337712345678,
        generation=1,
        preferred_system="newtype",
        equipped=dict(zip(slots, range(1, 8))),
        instances=items,
        next_id=len(items) + 1,
        decorations=dict.fromkeys(config["decorations"], 2),
        loadouts=[],
        plugin_data={},
    )
    path = "savedata:/equipment-newtype-0.json.zst"
    packed = subprocess.run(
        ["zstd", "-q", "-c", "--check"],
        input=json.dumps(state).encode(),
        capture_output=True,
        check=True,
    ).stdout
    g = replay(image, ["plugin", "sdk"], {path: packed})
    install_localized_tables(g)
    start_ui(g)

    def take(name, *buttons):
        rows = step(g, *buttons)
        if capture:
            capture(name, g.ui.commands)
        return rows

    def saved():
        g.save()
        return json.loads(
            subprocess.run(
                ["zstd", "-qd", "-c"],
                input=g.files[path],
                capture_output=True,
                check=True,
            ).stdout
        )

    def active():
        return g.snapshot()[3:]

    def round_trip(next_tab, root):
        before = g.draw_ui()
        assert "L" in before and "R" in before, before
        step(g, R)
        assert any(
            r[0] == "text" and r[1] == 0xFFA0FFF5 and r[3] < 60 and r[-1] == next_tab
            for r in g.ui.commands
        ), g.draw_ui()
        returned = step(g, L)
        assert returned == root and active() == first, returned

    def piece_rows(*expected):
        # The picker and the skills pane can contain the same labels.
        lines = [
            r[-1]
            for r in g.ui.commands
            if r[0] == "text"
            and r[1] != 0xB0000000
            and 658 <= r[2] < 939
            and 74 <= r[3] < 644
        ]
        assert lines[lines.index("装备技能") + 1 :] == list(expected), lines

    rows = take("equipment", 0)
    assert all(
        t in rows
        for t in (
            "火龙大剑 #01",
            "装备详情",
            "拔刀术【属性】",
            "看破",
            "会心率提高 5%。",
            "锋利度回复",
            "火龙 2/2",
            "铠裂 3/3",
        )
    ), rows
    base = ("拔刀术【属性】 +1", "本体")
    eye = ("看破 +1", "达人珠")
    attack = ("攻击 +1", "攻击珠")
    piece_rows(*base, *eye)
    first = active()
    assert first[-3:] == (189, 235, 5), first
    for w, h in [(960, 540), (1920, 1080), (2400, 1080), (1024, 768)]:
        g.ui.display(w, h)
        assert g.draw_ui() == rows
        assert all(
            0 <= x <= w and 0 <= y <= h
            for r in g.ui.commands
            if r[0] == "path"
            for x, y in r[2]
        )
    g.ui.display(1280, 720)
    assert "技能来源" in step(g, ZR)
    sources = take("equipment-sources", A)
    assert "火龙头盔α +2" in "".join(sources) and "攻击护石Ⅰ +1" in "".join(sources), (
        sources
    )
    assert "Lv.2/3" in step(g, DOWN)  # Weakness Exploit precedes Critical Eye.
    assert "第2孔 +1" in "".join(step(g, DOWN))
    check_abilities(step(g, X, ZL))
    assert "第2孔 +1" in "".join(step(g, B))
    assert "收起来源" in step(g, ZL, ZR)
    round_trip("装备箱", rows)
    # Confirming a replacement returns to that part. Changing tabs resets it.
    step(g, DOWN, RIGHT)
    assert "装备详情" in choose(g, "#10") and active()[1] == 10
    assert "更换防具" in step(g, A)
    step(g, A)
    choose(g, "#02")
    assert active() == first
    round_trip("装备箱", rows)
    actions = take("actions", RIGHT)
    assert [
        s
        for s in actions
        if s in ("风格与狩技", "武器外观", "更换武器", "编辑装饰品", "全部卸下装饰品")
    ] == ["风格与狩技", "武器外观", "更换武器", "编辑装饰品", "全部卸下装饰品"]
    step(g, B)
    choices = take("replace", A)
    assert "#01" in choices and "#08" in choices and "当前" in choices
    # Verify MHW sort/filter in Replace.
    assert "更换 · 仅同类" in step(g, Y)
    assert "火龙轻弩" not in g.draw_ui()
    step(g, Y, Y, Y, Y)  # cycle back to default
    candidate = step(g, DOWN)
    assert "收起来源" in take("replace-sources", ZR, A)
    assert step(g, ZL) == candidate and active() == first
    step(g, ZR)
    round_trip("装备箱", rows)
    assert step(g, A) == choices
    step(g, B)
    # Shoulders are single edge only.
    g.put(g.pad + 27700, R)
    assert "装备详情" in step(g, 0)
    g.put(g.pad + 27700, 0)
    # Y opens unified cross-slot decoration editor directly!
    holes = step(g, Y)
    assert "镶嵌" in holes
    assert "收起来源" in step(g, ZR, A)
    assert step(g, B) == holes
    jewels = take("picker", A)
    assert "攻击珠Ⅱ" in jewels and "匠珠" in jewels and "拔属珠" in jewels, jewels
    piece_rows(*base, "攻击 +2", "攻击珠Ⅱ", *eye)
    assert "拔属珠" in jewels and jewels.count("拔刀术【属性】 +1") == 2, jewels
    # Preview a matching skill, equip it, then try a second copy in socket 2.
    focus(g, "拔属珠")
    two = take("draw-level-2", 0)
    piece_rows("拔刀术【属性】 +2", "本体·拔属珠", *eye)
    assert "属性伤害提高 20%。" in two, two
    trial = take("picker-sources", ZR, A)
    assert "第1孔 +1" in " ".join(trial) and "镶嵌" not in trial, trial
    assert step(g, DOWN, Y, DOWN, ZL) == two and active() == first
    step(g, ZR)
    round_trip("装备箱", rows)
    assert step(g, Y, A) == jewels
    focus(g, "拔属珠")
    step(g, A, DOWN, A)
    focus(g, "拔属珠")
    three = take("draw-level-3", 0)
    piece_rows("拔刀术【属性】 +3", "本体·拔属珠×2")
    assert "属性伤害提高 30%。" in three and "Lv.2 → 3" in three, three
    # A capped Lv.3 precedes an uncapped Lv.3. Lost skills stay above the series.
    skills = three[three.index("发动技能") + 2 : three.index("系列效果")]
    assert skills[::2] == ["拔刀术【属性】", "攻击", "弱点特效", "防御性能", "看破"], skills
    step(g, B)
    piece_rows("拔刀术【属性】 +2", "本体·拔属珠", *eye)
    # Y in Slots immediately removes the jewel from socket 1!
    step(g, UP, Y)
    piece_rows(*base, *eye)
    assert step(g, A) == jewels
    more = take("second", RIGHT)
    assert "2/2" in " ".join(more) and "痛击珠" in more and "攻击珠" in more and more != jewels
    assert active() == first
    values = take("ability", X)
    check_abilities(values)
    for label, value in [
        ("火耐性", "+3"),
        ("水耐性", "+6"),
        ("雷耐性", "-10"),
        ("冰耐性", "0"),
        ("龙耐性", "-3"),
    ]:
        assert values[values.index(label) + 1] == value, values
    assert step(g, B) == more
    small = take("small", B, DOWN, DOWN, A)
    assert "攻击珠" in small and all(
        j not in small for j in ("痛击珠", "铁壁珠", "匠珠", "攻击珠Ⅱ", "拔属珠")
    ), small
    piece_rows(*base, *eye, *attack)
    assert active() == first
    step(g, A)
    assert active()[-3:] == (192, 235, 10), active()
    data = saved()
    assert data["instances"][0]["sockets"] == {"2": "eye", "3": "attack"}
    assert data["decorations"]["attack"] == 1
    # Y in Jewels immediately removes the jewel!
    step(g, A, Y)
    assert active() == first
    assert saved()["decorations"]["attack"] == 2
    # Cross-slot navigation: move straight down to the leg's 3-grade hole!
    step(g, B, UP, UP, Y)
    rows = take("leg", A)
    assert "匠珠" in rows and "攻击珠Ⅱ" not in rows, rows
    assert any(
        r[0] == "rect" and r[2] == 354 and r[3] + r[5] == 644 for r in g.ui.commands
    )
    step(g, B, B, DOWN, DOWN)
    assert "装备详情" in g.draw_ui()
    # Independent weapon finish via RIGHT -> 武器外观; cancelling leaves model/stats untouched.
    assert "武器外观" in take("weapon", RIGHT, DOWN, A)
    step(g, DOWN, B)
    assert active() == first
    assert "weapon_appearance" not in saved()["instances"][0]
    step(g, A, DOWN, A)
    data = saved()
    assert data["instances"][0]["weapon_appearance"] == "starter_blade"
    assert active() == first
    # Equipment Box grid tab: browse, sort (persists across BoxMenu), filter, inspect actions, then move to Sets.
    box = take("box", R)
    assert "装备箱" in box and "卖价" in " ".join(box), box
    box_sorted = step(g, Y)
    assert any("按攻防" in s for s in box_sorted) and any(
        s.startswith("攻") or s.startswith("防") for s in box_sorted
    ), box_sorted
    box_menu_sorted = step(g, A)
    assert any("按攻防" in s for s in box_menu_sorted), box_menu_sorted
    assert any("按攻防" in s for s in step(g, B))
    # Cycle sort back to default (4 modes total: 1 -> 2 -> 3 -> 0).
    assert not any("按" in s for s in step(g, Y, Y, Y) if "件" in s)
    box_menu = take("box-menu", RIGHT, A)
    assert "穿戴" in box_menu and "出售装备" in box_menu and "武器外观" in box_menu, box_menu
    step(g, B)
    empty_sets = step(g, R)
    assert "装备组合" in empty_sets
    assert "登记当前配装" in step(g, A)
    replies = install_keyboard(g)
    title = "远行 7-B"
    replies.extend([("我的组合 01", None), ("我的组合 01", title), (title, None)])
    assert "收起来源" in step(g, ZR, A, Y)
    assert not saved()["loadouts"] and len(replies) == 3
    assert "我的组合 01" in step(g, ZL, Y)
    assert title in take("name", Y)
    assert title in step(g, Y) and not replies and not saved()["loadouts"]
    round_trip("防具幻化", empty_sets)
    assert "我的组合 01" in step(g, A)
    replies.append(("我的组合 01", title))
    assert title in step(g, Y) and not replies
    preset_rows = take("presets", A)
    assert title in preset_rows
    assert "收起来源" in take("preset-sources", ZR, A)
    assert step(g, B) == preset_rows
    preset = saved()["loadouts"][0]
    assert preset["name"] == title and "appearance" not in json.dumps(preset)
    replies.append(("我的组合 02", title))
    assert step(g, Y, Y, A).count(title) == 2
    assert any(
        r[0] == "text" and r[-1] == title and r[1] == 0xFFA0FFF5 and r[3] > 199
        for r in g.ui.commands
    ), g.draw_ui()
    assert saved()["loadouts"] == [preset, preset]
    assert "套用组合" in step(g, A)
    step(g, B, R)
    armor = take("armor", 0)
    assert "头部外观" in armor
    fitting = step(g, ZR, DOWN)
    assert "试穿" in fitting and step(g, ZL, ZR) == fitting
    round_trip("装饰品", armor)
    assert "试穿" not in step(g, ZR)
    assert step(g, B) == armor
    # Armor Layered applies immediately on A (no extra Apply step).
    for item in ("初始头盔", "初始胸甲", "初始腕甲", "初始腰甲", "初始腿甲"):
        step(g, A)
        choose(g, item)
        step(g, DOWN)
    assert len(saved()["armor_appearances"]) == 5
    # Row 5 is 整套外观, row 6 is 幻化组合.
    step(g, DOWN, ZR)
    replies.append(("我的幻化 01", "初行"))
    assert "初行" in choose(g, "保存当前搭配")
    step(g, B)
    assert len(saved()["armor_presets"][0]["parts"]) == 5
    # Clear all layered looks immediately with X, then re-apply from saved preset with confirm modal!
    step(g, X)
    assert not saved()["armor_appearances"]
    step(g, ZR)
    assert "选用幻化组合「初行」？" in choose(g, "初行", "选用组合")
    assert "选用组合" in step(g, B) and not saved()["armor_appearances"]
    assert "选用幻化组合「初行」？" in step(g, A)
    step(g, A)
    looks = saved()["armor_appearances"]
    assert len(looks) == 5, looks
    assert active() == first
    assert "套用装备组合「远行 7-B」？" in step(g, L, A, A)
    assert "套用组合" in step(g, B)
    step(g, A, A)
    assert saved()["armor_appearances"] == looks and active() == first
    bag = take("bag", R, R)
    assert "装饰品详情" in bag and "技能等级" in bag and "已镶嵌" in bag
    balance = g.get(PLAYER + 36)
    levels = take("stock-levels", ZR, DOWN, A)
    assert (
        "攻击力提高 6 点。" in levels
        and "出售" not in levels
        and "出售装饰品" not in levels
    ), levels
    assert "攻击力提高 3 点。" in step(g, LEFT)
    round_trip("铁匠工房", bag)
    # Y sorting in Stock must work even when focus is on the right skill-level pane,
    # and must persist across opening and closing the Sale dialog.
    stock_sorted = step(g, ZR, Y)
    assert any("按孔级" in s for s in stock_sorted), stock_sorted
    assert any("按孔级" in s for s in step(g, A))
    assert any("按孔级" in s for s in step(g, B))
    # Cycle back to default (7 modes: 1 -> 2 -> 3 -> 4 -> 5 -> 6 -> 0).
    assert step(g, Y, Y, Y, Y, Y, Y) == bag
    assert step(g, ZR, B) == bag and g.get(PLAYER + 36) == balance
    assert "出售装饰品" in take("sale", A, X)
    step(g, B)
    assert g.get(PLAYER + 36) == balance
    step(g, A, X, A)
    total = 2 * config["decorations"]["attack"]["sell_price"]
    assert g.get(PLAYER + 36) == balance + total
    assert "attack" not in saved()["decorations"]
    assert "攻击珠" not in g.draw_ui()
    if capture:
        # Capture the real Start-menu page separately from the box tabs.
        assert not step(g, B)
        verify_status(g, capture=capture)
        g.open_menu()
        assert "装饰品详情" in step(g, 0, R, R, R, R)
    forge = take("forge", R)
    assert {"装备客制", "防具强化"} <= set(forge)
    assert "出售装饰品" not in forge
    # All weapon categories fit in one single-screen 2-column MHW grid.
    cats = choose(g, "生产武器")
    assert "14 类" in cats and "弓" in cats, cats
    step(g, ZR)
    round_trip("切换系统", forge)
    choose(g, "生产武器")
    assert "太刀" in step(g, RIGHT)
    assert "大剑" in step(g, LEFT)
    step(g, B)
    # First equipment is an owned great sword. Open its tuning and cancel.
    assert "武器客制" not in choose(g, "装备客制", "大剑", "#01")
    choices = take("tuning")
    assert "费用" in choices
    previous = g.get(PLAYER + 36)
    step(g, A, B)
    assert g.get(PLAYER + 36) == previous and active() == first
    step(g, B, B, B)
    assert "攻击珠" in choose(g, "生产装饰品")
    price = config["recipes"]["make_attack"]["cost"]["money"]
    step(g, A, A)
    assert (
        g.get(PLAYER + 36) == previous - price and saved()["decorations"]["attack"] == 1
    )
    # Tune the second stored copy. A fitting, its confirmation and its reset
    # must all leave the current great sword and the first bowgun untouched.
    step(g, B)
    first_page = choose(g, "装备客制", "轻弩", "#16")
    assert {"翻页", "武器特性", "客制"} <= set(first_page)
    assert "部件" not in first_page and "客制预览" not in first_page
    assert step(g, RIGHT) != first_page and step(g, LEFT) == first_page
    focus(g, "长枪管")
    assert "攻击力 280 → 294" in " ".join(g.draw_ui()), g.draw_ui()
    focus(g, "安装瞄准镜")
    focus(g, "通常弹2 四连发")
    focus(g, "通常弹2 +2")
    rows = take("bowgun-tuning")
    assert "铁矿石" in rows, rows
    assert "通常弹2 6 → 8" in " ".join(rows) and "4 → 4" not in " ".join(rows), rows
    values = take("bowgun", X)
    assert "火龙轻弩 #16" in values and "瞄准镜" in values and "< 1/2 >" in values, (
        values
    )
    shells = take("bowgun-shells", RIGHT)
    i = shells.index("通常弹2")
    assert shells[i + 1 : i + 3] == ["8发", "×3"], shells
    assert "内藏弹" in shells and step(g, RIGHT) == values
    cost = g.get(PLAYER + 36)
    ore = g.half(g.chest + 32)
    step(g, B, A, B)
    assert (
        g.get(PLAYER + 36) == cost and g.half(g.chest + 32) == ore and active() == first
    )
    step(g, A, A)
    assert (
        g.get(PLAYER + 36) == cost - 100
        and g.half(g.chest + 32) == ore - 2
        and active() == first
    )
    items = saved()["instances"]
    assert not items[14].get("modifiers") and items[15]["modifiers"]["default"]
    removed = take("bowgun-reset")
    assert "通常弹2 8 → 6" in " ".join(removed) and "撤销" in removed, removed
    assert "撤销客制  通常弹2 +2" in step(g, A)
    step(g, A)
    assert not saved()["instances"][15].get("modifiers") and active() == first
    for index, n in (
        (12, 125),
        (13, 720),
        (15, 153),
        (16, -8),
        (21, 114),
        (25, -9),
        (26, 7),
    ):
        g.run(0xE174C, g.classic + 4, index, n & 0xFFFF)
    switching = take("switch", B, B, B, R)
    assert all(s in switching for s in ("切换装备系统", "火龙焰剑", "153", "114")), (
        switching
    )
    assert "技能来源" in step(g, DOWN, ZR)
    assert "收起来源" in take("system-sources", A)
    assert g.snapshot()[1] == 1 and step(g, B, UP) == switching
    guide = take("controls", Y)
    assert {"操作说明", "贝鲁纳赠装", "生产武器", "生产护石", "不兼容的客制自动撤销，装不下的珠子退回库存"} <= set(guide)
    assert step(g, B) == switching
    totals = take("classic", X)
    assert "狩猎风格" not in totals and "火龙焰剑" in totals, totals
    for field, value in (
        ("体力", "125"),
        ("耐力", "120"),
        ("会心率", "-8%"),
        ("冰耐性", "-9"),
        ("龙耐性", "+7"),
    ):
        assert totals[totals.index(field) + 1] == value, totals
    assert active() == first and step(g, B) == switching
    assert "恢复 Classic" in " ".join(step(g, A))
    assert not step(g, A) and g.snapshot()[1] == 0
    print(
        "Newtype panels: four grades, previews, skill descriptions, appearances, presets, smithy, shop, stock, payment and stored bowgun tuning passed"
    )
