"""Replay GU's personal status dispatchers with an active verify_newtype.Replay."""

from unicorn import UC_HOOK_CODE

UPDATE, CLOSE, DESTROY = 0x672B98, 0x672DAC, 0x66E3AC
LOBBY, QUEST = 0x177E424, 0x177AEB8  # 78EFA0 and 677B48
A, B, X, Y = 0x2000, 0x4000, 0x1000, 0x8000
L, R, ZL, ZR = 0x100, 0x200, 0x400, 0x800
UP, RIGHT, DOWN, LEFT = 0x10, 0x20, 0x40, 0x80


def check_abilities(rows, *, peer=False):
    # The box tabs remain visible above the read-only equipment panel.
    rows = rows[rows.index("能力值") :]
    assert rows.index("攻击状态") < rows.index("防御状态") < rows.index("狩猎风格")
    for label in ("体力", "耐力"):
        assert (label in rows) == (not peer), rows
    assert not {"武器外观", "防具幻化", "显示本体"}.intersection(rows)
    assert rows.count("狩猎风格") == 1
    assert [key for key in rows if key.endswith("耐性")] == [
        "火耐性",
        "水耐性",
        "雷耐性",
        "冰耐性",
        "龙耐性",
    ], rows


def verify_quest_status(image, replay):
    """Run 677EE0 -> 672B98 with the real stock status and equipment copy."""
    from gu_replay import PLAYER
    from panel_cases import install_localized_tables, start_ui

    sdk = replay(image, ["sdk"])
    assert not {UPDATE, CLOSE}.intersection(sdk.hooks)
    del sdk
    g = replay(image, ["sdk", "plugin"])
    start_ui(g)
    owner, widgets, panel = g.alloc(2048), g.alloc(57 * 4), g.alloc(1512)
    g.put(owner, QUEST)
    g.put(owner + 52, widgets)
    g.put(owner + 76, 7)
    g.put(widgets + 8 * 4, panel)
    g.put(panel, 0x1776A88)
    companion = g.alloc(128)
    g.put(companion, 0x176D884)
    g.put(widgets + 9 * 4, companion)
    for offset in (324, 396):
        g.put(owner + offset, g.get(g.owner + 336))
    for offset in range(104, 132, 4):
        g.put(panel + offset, g.alloc(1536))
    copy = g.get(panel + 128) + 120
    g.put(copy + 396, g.alloc(1032))
    g.cpu.hook_del(g.traps.pop(0x65CB3C))
    # Stub leaf drawing, not 632EE8, 631430 or the copy at 26E600. Stop
    # just before GU would recalculate using the copied actor back-reference.
    for addr in (
        0x191688,
        0x632DEC,
        0x632C78,
        0x56E528,
        0x65E794,
        0x65EA14,
        0x65EB68,
        0x4D0720,
        0x62E258,
        0x62E910,
        0x545BCC,
        0x62FA28,
        0x630268,
        0x630DC4,
        0x6314C8,
        0x26E580,
        0x26FDE8,
    ):
        if addr not in g.traps:
            g.stub(addr, lambda *_: 0)
    recalcs = []
    g.stub(0x26FC24, lambda eq, *_: recalcs.append((eq, g.get(eq + 1292))))

    def frame(key):
        g.put(g.pad + 27644, key)
        return g.run(g.get(QUEST + 104), owner, count=45000000)

    g.put(g.scene + 28, 5)
    assert frame(A) == 0 and not g.draw_ui()
    assert recalcs == [(copy, g.actor)], recalcs
    assert frame(B) == 2
    recalcs.clear()
    g.put(g.scene + 28, 2)
    # Loading a different character needs the real equipment calculation.
    g.cpu.hook_del(g.traps.pop(0x26FC24))
    install_localized_tables(g, arts=True)
    g.put(PLAYER + 3364, (1 << 1) | (1 << 2))
    eq = g.equip_file("iron_gl", style=4, arts=[1, 0, 2], sp=5)
    g.stub(0x26FC24, lambda eq, *_: recalcs.append((eq, g.get(eq + 1292))))
    g.put(g.scene + 28, 5)
    g.put(g.actor + 5064, 0)
    retired = g.alloc(64)
    g.put(g.classic + 1292, retired)
    assert g.get(eq + 1292) == g.actor
    for _ in range(2):
        g.put(owner + 88, 0)
        g.put(owner + 140, 1)  # native input also refreshes on exit
        assert frame(A) == 0
        assert not recalcs, ("native status recalculated stale equipment", recalcs)
        overview = g.draw_ui()
        assert "人物状态" in overview and "炼金风格" not in overview
        hunting = overview[overview.index("狩猎风格") + 1 : overview.index("发动技能")]
        assert hunting == [
            "炼金",
            "狩技 1",
            "绝对闪避",
            "SP",
            "狩技 2",
            "空",
            "狩技 3",
            "绝对闪避【临战】",
            "SP",
        ], hunting
        check_abilities(overview)
        assert "X" not in overview and frame(X) == 0 and g.draw_ui() == overview
        assert frame(B | RIGHT) == 2
        assert not g.draw_ui() and not recalcs
    print(
        "Quest status: Classic recalculated its copy, private status never touched it"
    )


def verify_status(g, cancel=None, *, on_open=None, capture=None):
    """Call after selecting Newtype. Add UPDATE, CLOSE, DESTROY to Replay.grid_hooks."""
    assert {UPDATE, CLOSE, DESTROY} <= g.trampolines.keys()
    before = g.snapshot()
    assert before[1] == 1
    stats = g.get(g.actor + 5060) + 4
    native = []
    seen = g.cpu.hook_add(
        UC_HOOK_CODE, lambda *_: native.append(1), begin=0x673ADC, end=0x673ADC
    )
    # Replace Replay's single box-panel lookup with GU's actual owner+52 array.
    box_lookup = g.traps.pop(0x65CB3C, None)
    if box_lookup is not None:
        g.cpu.hook_del(box_lookup)
    # The minimal box fixture ignores widget close. Roster and Prowler
    # exits need GU's actual hide event before the next personal opening.
    box_close = g.traps.pop(0x56DFAC, None)
    if box_close is not None:
        g.cpu.hook_del(box_close)
    existing = set(g.traps)
    saved = {
        p: bytes(g.cpu.mem_read(p, n))
        for p, n in (
            (g.scene + 28, 4),
            (g.scene + 48, 4),
            (g.scene + 76, 1),
            (g.actor + 4177, 1),
            (g.net + 1598, 1),
            (g.get(0x188AD90) + 164, 4),
            (g.pad + 27644, 4),
            (g.pad + 27700, 4),
        )
    }
    # Keep the stock path available for loss of projection and roster input.
    # verify_quest_status separately exercises the real 632EE8 equipment copy.
    for addr in (0x191688, 0x632DEC, 0x632C78, 0x56E528, 0x65E794, 0x65EA14):
        if addr not in existing:
            g.stub(addr, lambda *_: 0)
    g.stub(0x632EE8, lambda panel, *_: g.cpu.mem_write(panel + 81, b"\x04"))
    g.stub(0x65EB68, lambda hint, *_: hint)  # Echo the forced-close hint as a sentinel.
    g.stub(g.trampolines[DESTROY], lambda menu, *_: menu)

    def frame(key=0):
        g.put(g.pad + 27644, key)
        return g.run(g.get(g.get(owner) + 104), owner)

    def body():
        text = g.draw_ui()
        assert not {
            "更换装备",
            "装备组合",
            "铁匠工房",
            "切换系统",
            "风格与狩技",
            "Y",
            "L",
            "R",
        }.intersection(text), text
        assert all(s in text for s in ("人物状态", "攻击力", "防御力", "会心率")), text
        for key, index in (("攻击力", 15), ("防御力", 21)):
            assert text[text.index(key) + 1] == str(g.run(0xE173C, stats, index)), text

    def closed():
        assert not g.draw_ui()

    def enter():
        g.put(owner + 72, 0)
        g.put(owner + 88, 0)
        assert frame(A) == 0
        assert g.get(owner + 88) == 0
        assert not g.cpu.mem_read(panel + 24, 1)[0]
        g.put(owner + 72, 3)
        body()

    try:
        for table, mode, location, slot in (
            (LOBBY, 2, 1, 0),
            (LOBBY, 2, 0, 2),
            (QUEST, 5, 0, 1),
        ):
            g.put(g.scene + 28, mode)
            g.put(g.scene + 48, slot)
            g.cpu.mem_write(g.scene + 76, bytes([location]))
            g.cpu.mem_write(g.actor + 4177, bytes([slot]))
            owner, widgets, panel = g.alloc(2048), g.alloc(57 * 4), g.alloc(1512)
            g.put(owner, table)
            g.put(owner + 52, widgets)
            g.put(owner + 76, 9 if table == LOBBY else 7)
            for offset in (324, 396):
                g.put(owner + offset, g.get(g.owner + 336))
            g.put(widgets + 8 * 4, panel)
            # 672B98 also broadcasts the hide event to slot 9. Its leaf
            # only needs the GU base widget's +64 event and +28 hide method.
            companion = g.alloc(128)
            g.put(companion, 0x176D884)
            g.put(widgets + 9 * 4, companion)
            g.put(panel, 0x1776A88)  # 632828, methods +24/+28
            native.clear()
            enter()
            if on_open and location == 1:
                on_open(g)

            def show(name, location=location):
                if capture and location == 1:
                    capture(name, g.ui.commands)

            def press(*buttons):
                for key in buttons:
                    assert frame(key) == 0 and not native
                return g.draw_ui()

            def detail(rows):
                assert "装备详情" in rows and "攻击状态" not in rows, rows
                assert not {
                    "狩猎风格",
                    "操作",
                    "更换武器",
                    "风格与狩技",
                    "镶嵌",
                    "技能来源",
                    "收起来源",
                }.intersection(rows)
                return rows[rows.index("装备详情") + 2]

            # Use real equipment names and skip unoccupied slots, even on a
            # hunter with no skills. Status never accepts editing shortcuts.
            opened = g.snapshot()
            overview = g.draw_ui()
            assert {"ZL", "ZR"} <= set(overview), overview
            check_abilities(overview)
            show("status")
            for key in (Y, L, R):
                assert press(key) == overview
            has_skills = "暂无发动技能" not in overview
            assert ("技能来源" in overview) == has_skills
            if has_skills:
                assert "收起来源" in press(A, Y)
                show("status-sources")
            else:
                assert press(A) == overview
            body()
            weapon = detail(press(ZL, ZL))
            show("status-weapon")
            assert detail(press(A, Y, L, R)) == weapon
            head = detail(press(DOWN))
            assert head != weapon
            show("status-head")
            check_abilities(press(X))
            check_abilities(press(ZR, DOWN, A))
            assert detail(press(B)) == head
            check_abilities(press(ZR, ZR))
            assert detail(press(LEFT)) == head
            if location == 1:
                names = [weapon, head]
                for _ in range(6):
                    name = detail(press(DOWN))
                    if name == weapon:
                        break
                    names.append(name)
                assert name == weapon and len(names) == sum(
                    bool(i) for i in opened[3:10]
                ), names
                assert detail(press(UP)) == names[-1]
                if len(names) == 7:
                    show("status-charm")
            back = press(RIGHT)
            check_abilities(back)
            assert ("收起来源" in back) == has_skills
            assert g.snapshot() == opened
            # A temporary GU buff while the menu is open must appear without
            # any input, with no change to the loadout or its saved base stats.
            opened = g.snapshot()
            old = g.run(0xE173C, stats, 15)
            fire = g.run(0xE173C, stats, 22)
            g.run(0xE174C, stats, 15, old + 23)
            g.run(0xE174C, stats, 22, -7 & 0xFFFF)
            assert frame() == 0
            body()
            active = g.draw_ui()
            assert active[active.index("火耐性") + 1] == "-7", active
            assert g.snapshot() == opened
            g.run(0xE174C, stats, 15, old)
            g.run(0xE174C, stats, 22, fire)
            g.put(g.pad + 27700, 0x40)
            assert frame() == 0 and not native
            g.put(g.pad + 27700, 0)
            current = g.draw_ui()
            if "武器专页" in current:
                assert "攻击状态" not in press(X)
                assert press(B) == current
            else:
                assert "X" not in current and press(X) == current
            body()
            g.put(owner + 404, 1)
            assert (cancel(frame) if cancel else frame(B)) == 2 and not native
            assert g.get(owner + 404) == 0
            closed()

            # Forced Start-menu close uses +120, not the B handler.
            enter()
            assert g.run(g.get(table + 120), owner) == 255
            closed()

        # The roster uses 672D98 even for our own slot. A stale foreign
        # target in the personal dispatcher must also never claim the frame.
        g.put(g.pad + 27644, 0)
        g.run(0x672C88, owner, slot, 1, 1)
        assert g.get(owner + 88) == 1 and g.half(owner + 416) == 4
        native.clear()
        for target in (slot, 3):
            g.cpu.mem_write(panel + 80, bytes([target]))
            assert g.run(0x672D98, owner) == 0
        assert frame() == 0 and len(native) == 3
        closed()

        # The separate Prowler branch (673F30) still owns its B action.
        g.cpu.mem_write(panel + 80, bytes([slot]))
        g.put(owner + 112, 1)
        assert frame(B) == 2 and len(native) == 3
        closed()

        # Online retains the local page. A fixed arena loadout restores GU.
        enter()
        g.cpu.mem_write(g.net + 1598, b"\x01")
        assert frame() == 0
        body()
        desc = g.alloc(128)
        g.put(desc + 44, 3)
        g.put(g.get(0x188AD90) + 164, desc)
        assert frame() == 0 and g.cpu.mem_read(panel + 24, 1)[0] == 1
        assert g.get(owner + 88) == 1 and g.half(panel + 80) == ((4 << 8) | slot)
        closed()
        assert frame(B) == 2
        g.cpu.mem_write(g.net + 1598, b"\x00")
        g.put(g.get(0x188AD90) + 164, 0)
        enter()
        other = g.alloc(2048)
        assert g.run(DESTROY, other) == other
        body()
        assert g.run(g.get(table), owner) == owner
        closed()
    finally:
        for p, data in saved.items():
            g.cpu.mem_write(p, data)
        for addr in set(g.traps) - existing:
            g.cpu.hook_del(g.traps.pop(addr))
        if box_lookup is not None:
            g.stub(0x65CB3C, lambda *_: g.panel)
        if box_close is not None:
            g.stub(0x56DFAC, lambda *_: 0)
        g.cpu.hook_del(seen)
    # Session::set_place advances revision when moving between these scenes.
    after = g.snapshot()
    assert after[1] == 1 and after[3:] == before[3:]
    print(
        "Personal status: village, hub, quest, roster isolation and native exit passed"
    )
