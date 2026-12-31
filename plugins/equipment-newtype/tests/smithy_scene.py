"""Replay the GU facility dispatcher, root input, viewer and exit with verify_newtype.Replay."""

from unicorn import UC_HOOK_CODE


A, B, X, DOWN = 0x2000, 0x4000, 0x1000, 0x40
# ImGui captures ABGR (the canvas mask is 0xA0050403).
MASK, DIM, MINT, GOLD = 0xA0030405, 0xFF7C8C92, 0xFFD8F191, 0xFF8DCBEC
UI, HEAP = 0x1899458, 0x18A62EC
# kind, title, vtable, update, destructor, root, exit, cursor, viewer
FACILITIES = (
    (3, "铁匠工房", 0x177D988, 0x6F1AE8, 0x6F02FC, 1, 8, 8036, 12816),
    (2, "装备商店", 0x177D838, 0x6E8558, 0x6E7C3C, 2, 7, 92, 2016),
)


def check_icon(g, x, y, size, *, dark, marker=None):
    commands = g.ui.commands
    icon = (x, y, size, size)
    assert any(r[0] == "rect" and r[2:6] == icon for r in commands), icon
    mask = ("rect", MASK, x + 2, y + 2, size - 4, size - 4, MASK)
    assert commands.count(mask) == int(dark), (icon, dark)
    if marker is not None:
        # Equipped uses the gold E badge; owned uses the mint diamond above the mask.
        after = commands[commands.index(mask) + 1:]
        has_diamond = any(
            r[:2] == ("path", marker) and len(r[2]) == 4
            and x < r[2][0][0] < x + size and y < r[2][0][1] < y + size
            for r in after
        )
        has_equipped_badge = marker == GOLD and any(
            r[0] == "text" and r[-1] == "E"
            and x <= r[2] <= x + size + 10 and y - 10 <= r[3] <= y + size
            for r in after
        )
        assert has_diamond or has_equipped_badge, (icon, hex(marker))


def check_offer(g, name, *, right, dark, jewel_level=None):
    (row,) = (
        r for r in g.ui.commands
        if r[0] == "text" and r[1] != 0xB0000000 and r[-1] == name and (r[2] > 850) == right
    )
    y = row[3] + row[4] / 2
    (price,) = (
        r for r in g.ui.commands
        if r[0] == "text" and r[1] != 0xB0000000 and r[-1].endswith(" z")
        and (r[2] > 850) == right and abs(r[3] + r[4] / 2 - y) < 1
    )
    assert (row[1] == DIM) == (price[1] == DIM) == dark, (row, price)
    if jewel_level is None:
        check_icon(g, row[2] - 52, y - 20, 40, dark=dark)
        return
    # The jewel and each level mark are masked along their outlines.
    masks = [
        len(r[2]) for r in g.ui.commands
        if r[:2] == ("path", MASK) and row[2] - 56 < r[2][0][0] < row[2]
        and abs(r[2][0][1] - y) < 30
    ]
    assert len(masks) == (1 + jewel_level if dark else 0), (row, masks)
    assert masks.count(3) == (jewel_level if dark else 0), (row, masks)


def verify_smithy_scene(g, visit=None, cancel=None):
    """Pass a Newtype Replay with draw_ui ready, or an SDK-only Replay for native input.

    Include 0x6E7C3C and 0x6F02FC in Replay.grid_hooks before loading the SDK.
    """
    active = "plugin" in g.modules
    before = g.snapshot() if active else None
    if active:
        assert before[1] == 1
    saved = {
        p: bytes(g.cpu.mem_read(p, n))
        for p, n in (
            (UI, 4),
            (HEAP, 4),
            (0x176FDF8, 4),
            (g.scene + 76, 1),
            (g.manager + 40028, 1),
            (g.net + 1598, 1),
            (g.pad + 27644, 4),
            (g.pad + 27700, 4),
        )
    }
    # Use GU's owner+52 panel array in place of Replay's box-only lookup.
    g.cpu.hook_del(g.traps.pop(0x65CB3C))
    existing = set(g.traps)
    seen, native, ticks, released = [], [], [], []

    def byte(p):
        return g.cpu.mem_read(p, 1)[0]

    def frame(key=0):
        g.put(g.pad + 27644, key)
        return g.run(g.get(g.get(owner) + 0x24), owner, count=45000000)

    def body():
        # Other screens include the smithy tab too. Require facility content.
        text = " ".join(g.draw_ui())
        assert "人物状态" not in text
        assert all(
            term in text
            for term in (
                title,
                "生产武器",
                "生产防具",
                "生产护石",
                "生产装饰品",
            )
        ), (title, text)
        assert ("出售装饰品" in text) == (kind == 2), text
        for label in ("防具强化", "装备客制"):
            assert (label in text) == (kind == 3), text
        assert not any(byte(p + 24) for p in panels)

    def enter(hub):
        ui = g.alloc(1024)
        g.put(UI, ui)
        g.cpu.mem_write(g.scene + 76, bytes([0 if hub else 1]))
        g.put(g.pad + 27644, A)
        if hub:
            # uUIArmsUtility, original two-choice counter. Its slot 0 selects
            # the smithy, slot 1 the shop. It waits on the child's +409 flag.
            parent = g.run(0x6EDADC, g.alloc(160))
            g.run(0x54EDEC, parent + 60, 2, 1, 0)
            g.run(0x6EDCD8, parent)
            if kind == 2:
                g.put(g.pad + 27644, DOWN)
                g.run(0x6EDCD8, parent)
                g.put(g.pad + 27644, A)
            g.run(0x6EDCD8, parent)
            assert byte(parent + 4) == 2 and byte(ui + 408) == 1
        else:
            # 6CE4B8 dialogue actions 3/4 dispatch facilities 2/3.
            parent = 0
            g.run(0x55E4F8, ui, kind, 0, 0, kind)
        obj = g.get(ui + 348)
        assert obj and g.get(obj) == table and byte(obj + 56) == kind
        assert byte(ui + 409) == 1
        # C07640 schedules group 24. Stand in for the resource loader, using
        # the real cUIOShopTopPanel, page and cUIOSignboard show/hide methods.
        g.put(obj + 12, (24 << 3) | 0x402)
        widgets = []
        for slot, vt in ((0, 0x176F384), (1, 0x176F45C), (4, 0x1775FE0)):
            panel = g.alloc(96)
            g.put(panel, vt)
            g.put(g.get(obj + 52) + 4 * slot, panel)
            g.run(0x65CB48, obj, slot)
            widgets.append(panel)
        viewer = g.alloc(1680)
        g.put(obj + viewer_offset, viewer)
        native.clear()
        ticks.clear()
        released.clear()
        return obj, widgets, viewer, parent

    try:
        g.put(HEAP, g.get(0x18A6308))  # install_fake_heap's new[] / delete
        g.put(g.pad + 27700, 0)
        # These two DTI allocators read PC-relative literals below 64 KiB,
        # which StrictGame deliberately protects. Keep both real constructors.
        for allocator in (0xDD8C, 0xDECC):
            g.stub(allocator, lambda size, *_: g.alloc(size))
        g.stub(0x3EA218, lambda *_: 1)  # no live unit scheduler
        g.stub(0x26E580, lambda *_: 0)  # preview hunter appearance setup
        g.stub(0x4AD0E8, lambda v, *_: ticks.append(v) or v)
        g.stub(0x4AF8A0, lambda v, *_: released.append(v))
        for vt in (0x176F384, 0x176F45C, 0x1775FE0):
            g.stub(g.get(vt + 4), lambda *_: 0)  # no backing .gui resources
        # Item shop, Palico smithy and parent must not acquire these hooks.
        for vt in (0x177DC7C, 0x177DFB0, 0x177D88C):
            assert g.get(vt + 0x24) not in g.hooks

        for facility in FACILITIES:
            (
                kind,
                title,
                table,
                update,
                destroy,
                root,
                exit_phase,
                cursor,
                viewer_offset,
            ) = facility
            assert g.get(table + 0x24) == update and g.get(table) == destroy
            assert (destroy in g.trampolines) == active
            if active:
                g.stub(g.trampolines[destroy], lambda obj, *_: obj)
            pc = update + 8  # past both instructions copied by Forge's trampoline
            seen.append(
                g.cpu.hook_add(
                    UC_HOOK_CODE, lambda *_: native.append(1), begin=pc, end=pc
                )
            )
            for hub in (False, True):
                owner, panels, viewer, parent = enter(hub)
                assert frame(A) == viewer and byte(owner + 4) == root
                assert ticks == [viewer] and len(native) == 1
                if active:
                    body()
                    assert frame(X) == viewer and "耐性" in " ".join(g.draw_ui())
                    assert frame(B) == viewer and len(native) == 1
                    assert ticks == [viewer] * 3
                    body()
                    if visit and hub:
                        visit(kind, frame)
                        body()
                    assert byte(owner + cursor + 13) == 0
                else:
                    assert frame(DOWN) == viewer and byte(owner + cursor + 13) == 1
                # The same B edge that dismisses the overlay must reach GU once.
                calls = len(native)
                assert (cancel(frame) if cancel else frame(B)) == viewer and len(
                    native
                ) == calls + 1
                assert byte(owner + 4) == exit_phase and not released
                assert all(byte(p + 24) for p in panels)
                assert not active or not g.draw_ui()
                assert frame() == 2 and (g.get(owner + 12) & 7) == 3
                assert released == [viewer] and not byte(g.get(UI) + 409)
                if parent:
                    g.run(0x6EDCD8, parent)
                    assert byte(parent + 4) == 1

            if active:
                # On font loss, the input meant for the overlay cannot open
                # a native shop action. The next frame returns control to GU.
                owner, panels, viewer, _ = enter(False)
                frame()
                body()
                g.put(g.ui.io + 44, 0)
                g.run(g.ui.init, 0, 0, 0)
                calls = len(native)
                assert frame(A) == viewer and len(native) == calls and not g.draw_ui()
                assert frame(DOWN) == viewer and byte(owner + cursor + 13) == 1
                assert all(byte(p + 24) for p in panels)
                assert frame(B) == viewer and byte(owner + 4) == exit_phase
                frame()
                g.put(g.ui.io + 44, g.ui.atlas)
                g.run(g.ui.init, 0, 0, 0)
                assert not g.draw_ui()

                # Invalidate a live projection. The native cursor must resume
                # on this very frame. Prowler equipment also bypasses the page.
                owner, panels, viewer, _ = enter(True)
                g.run(0x65CB74, owner, 1)  # an already-hidden page stays hidden
                frame()
                body()
                g.cpu.mem_write(g.net + 1598, b"\x01")
                assert frame() == viewer
                body()
                g.cpu.mem_write(g.manager + 40028, b"\x01")
                assert frame(DOWN) == viewer and byte(owner + cursor + 13) == 1
                assert [byte(p + 24) for p in panels] == [1, 0, 1] and not g.draw_ui()
                g.cpu.mem_write(g.net + 1598, b"\0")
                assert frame(B) == viewer and byte(owner + 4) == exit_phase
                assert not g.draw_ui()
                frame()
                g.cpu.mem_write(g.manager + 40028, b"\0")

                # No B on forced destruction. Only the owning controller closes.
                owner, panels, viewer, _ = enter(False)
                frame()
                if kind == 3:
                    # 65D9E8 sees a native modal in the resident UI's slot 7.
                    # Its B cannot also dismiss the underlying smithy.
                    resident, slots = g.alloc(64), g.alloc(32)
                    g.put(g.get(UI) + 328, resident)
                    g.put(resident + 52, slots)
                    g.put(slots + 7 * 4, g.alloc(80))
                    assert frame(B) == 1 and byte(owner + 4) == root
                    assert all(byte(p + 24) for p in panels) and not g.draw_ui()
                    g.put(g.get(UI) + 328, 0)
                    assert frame() == viewer
                assert g.run(destroy, g.alloc(12824)) != owner
                body()
                assert g.run(g.get(table), owner) == owner and not g.draw_ui()
    finally:
        for p, data in saved.items():
            g.cpu.mem_write(p, data)
        for hook in seen:
            g.cpu.hook_del(hook)
        for addr in set(g.traps) - existing:
            g.cpu.hook_del(g.traps.pop(addr))
        g.stub(0x65CB3C, lambda *_: g.panel)
    if active:
        # The village/hub transitions invalidate previews, advancing the
        # session revision. Neither the active outfit nor its stats change.
        after = g.snapshot()
        assert after[:2] == before[:2] and after[3:] == before[3:], (before, after)
        assert after[2] > before[2]
    mode = "Newtype" if active else "native"
    print(f"Village and hub smithy / arms shop ({mode}): input and exit passed")


def verify_categories(image, replay, player, file, unpack, capture=None):
    """Drive the actual hub counters and compare their rows with the loaded packs."""
    from collections import defaultdict
    from panel_cases import (
        LEFT,
        RIGHT,
        UP,
        ZL,
        ZR,
        install_localized_tables,
        start_ui,
        step,
    )
    from pack_source import CONTENT, EXTENSIONS, definitions, read_pack

    g = replay(image, ["sdk", "plugin", *EXTENSIONS])
    install_localized_tables(g)
    start_ui(g)
    assert "装备详情" in step(g, X, DOWN, A, A)
    assert not step(g, B)
    expected = defaultdict(list)
    groups = defaultdict(dict)
    # The replay adds its fixtures alongside the packs embedded in the weapon NROs.
    packs = [definitions(source) for source in ("base", "weapons", "extended")]
    for slug in EXTENSIONS:
        source = CONTENT.parents[1] / slug / "newtype.yaml"
        if source.is_file():
            packs.append(read_pack(source)["definitions"])
    for pack in packs:
        for piece in pack["equipment"].values():
            if piece["slot"] == "weapon":
                model = piece["model"]
                key = model.get("registered", False), model["kind"]
                group = piece["group"]
                info = pack["groups"][group]
                groups[key][(info["order"],group)] = info["name"]
        for recipe in pack["recipes"].values():
            product = recipe["product"]
            if product["kind"] != "craft":
                continue
            item = pack["equipment"][product["equipment"]]
            key = item["slot"]
            if key == "weapon":
                model = item["model"]
                key = model.get("registered", False), model["kind"]
            expected[key].append(item["name"])

    def names(right=False):
        return [
            r[-1]
            for r in g.ui.commands
            if r[0] == "text"
            and r[1] != 0xB0000000
            and 128 < r[3] < 644
            and (850 < r[2] < 1100 if right else r[2] < 300)
        ]

    def shot(tag):
        if capture:
            capture("smithy-" + tag, g.ui.commands)

    def visit(kind, frame):
        def go(*keys):
            for key in keys:
                frame(key)
            return g.draw_ui()

        def buy(label):
            assert label in names()
            assert label in go(A)
            result = go(A)
            assert "操作未完成" not in result
            if label == "攻击护石Ⅰ":
                assert "是否立即穿戴？" in result
                assert "是否立即穿戴？" not in go(A)
            else:
                assert "是否立即穿戴？" not in result

        def focus_cat(label):
            seen = set()
            tried_col = False
            while True:
                highlighted = tuple(
                    r[-1]
                    for r in g.ui.commands
                    if r[0] == "text"
                    and r[1] == 0xFFA0FFF5
                    and r[2] < 460
                    and 120 <= r[3] <= 644
                )
                if label in highlighted:
                    return
                if highlighted in seen and not tried_col:
                    tried_col = True
                    go(RIGHT)
                    continue
                assert highlighted and highlighted not in seen, (label, highlighted, seen)
                seen.add(highlighted)
                go(DOWN)

        if kind == 2:
            # Weapon categories use a single-screen 2-column grid.
            cats = go(A)
            assert "轻弩" in cats and "17 类" in cats, cats
            focus_cat("铳枪")
            offers = names(True)
            assert offers == ["铁制铳枪", "钢制铳枪"], offers
            money = g.get(player + 36)
            g.put(player + 36, 180)  # Only the iron gunlance is affordable.
            assert "查看" in go(ZR, DOWN)
            check_offer(g, offers[1], right=True, dark=True)
            assert {"生产武器 · 铳枪", "金钱或素材不足"} <= set(go(A))
            check_offer(g, offers[0], right=False, dark=False)
            check_offer(g, offers[1], right=False, dark=True)
            g.put(player + 36, money)
            go(UP, DOWN)
            check_offer(g, offers[1], right=False, dark=False)
            assert any(
                r[0] == "text" and r[1] == 0xFFA0FFF5 and r[-1] == offers[1]
                for r in g.ui.commands
            )
            assert "查看" in go(B)
            go(ZL)
            # With no money, X must still show the selected bow, not the
            # equipped melee weapon. Viewing a page never authorizes a sale.
            focus_cat("弓")
            g.put(player + 36, 0)
            blocked = go(A)
            assert "金钱或素材不足" in blocked and any(s.startswith("蓄力箭种  ") for s in blocked), blocked
            shot("shop-bow")
            assert {"蓄力箭种", "可用瓶种"} <= set(go(X, RIGHT))
            assert "操作未完成" in go(B, A)
            go(B, B)
            g.put(player + 36, money)
            focus_cat("轻弩")
            gun = go(A)
            assert any(s.startswith("弹种表  ") for s in gun), gun
            assert not any("通常弹" in s or "速射" in s for s in gun), gun
            assert {"可用弹药", "速射"} <= set(go(X, RIGHT))
            assert go(B) == gun
            go(B)
            assert "火龙胸甲α" in go(B, DOWN, A, RIGHT)
            assert "火龙胸甲β" in go(DOWN)
            check_icon(g, 250, 242, 46, dark=False)
            # No material: inspect the candidate without granting it or paying.
            stash = g.get(g.chest + 26)
            g.put(g.chest + 26, stash & 0xFFFF | 1 << 16)
            blocked = go(UP)
            assert "火龙胸甲α" in blocked and "金钱或素材不足" in blocked
            assert "生产" not in blocked and "镶嵌槽" in blocked
            check_icon(g, 250, 176, 46, dark=True)
            check_icon(g, 250, 242, 46, dark=True, marker=MINT)
            shot("armor-missing")
            assert "攻击状态" in go(X)
            assert "68" in g.draw_ui()
            g.put(g.chest + 26, stash)
            assert "火龙胸甲β" in go(B, DOWN)
            check_icon(g, 250, 242, 46, dark=False)
            assert "攻击护石Ⅰ" in go(B, DOWN, A) and "护石树" not in g.draw_ui()
            go(B)
            return
        shot("home")
        cats = go(A)
        assert "初始大剑" not in cats and "17 类" in cats
        shot("weapons")
        focus_cat("爆速斧")
        shot("extended")
        price = (g.get(player + 36), g.ruby())
        selected = names(True)[3]
        assert "查看" in go(ZR, DOWN, DOWN, DOWN)
        shot("focus")
        assert "武器树 · 爆速斧" in go(A)
        assert any(
            r[0] == "text" and r[2] > 830 and r[-1] == selected for r in g.ui.commands
        ), g.draw_ui()
        assert "查看" in go(B)
        assert "选择" in go(B)
        assert (g.get(player + 36), g.ruby()) == price
        all_categories = [
            (False, "大剑", 7),
            (False, "太刀", 14),
            (False, "片手剑", 8),
            (False, "双剑", 18),
            (False, "大锤", 9),
            (False, "狩猎笛", 19),
            (False, "长枪", 10),
            (False, "铳枪", 16),
            (False, "斩斧", 15),
            (False, "盾斧", 21),
            (False, "操虫棍", 20),
            (False, "轻弩", 13),
            (False, "重弩", 11),
            (False, "弓", 17),
            (True, "磁斩锤", 16),
            (True, "穿龙棍", 17),
            (True, "爆速斧", 18),
        ]
        for registered, label, category in all_categories:
            focus_cat(label)
            items = sorted(expected[registered, category])
            assert items and sorted(names(True)) == items, (
                label,
                names(True),
                items,
            )
            assert "武器树 · " + label in go(A)
            lanes = [
                r[-1]
                for r in g.ui.commands
                if r[0] == "text"
                and r[1] != 0xB0000000
                and 128 < r[3] < 644
                and r[2] < 240
            ]
            expected_rows = [
                name for _, name in sorted(groups[registered, category].items())
            ]
            assert lanes == expected_rows, (label, lanes, expected_rows)
            assert "17 类" in go(B)
            assert sorted(names(True)) == items

        def craft(label):
            assert label in g.draw_ui()
            assert label in go(A)
            assert "是否立即穿戴？" in go(A)
            if label == "火龙头盔α":
                shot("wear")
            assert label in go(B)

        # All five columns stay aligned, even for incomplete families.
        grid = go(B, DOWN, A)
        slots = ["head", "chest", "arms", "waist", "legs"]
        labels = ["头部", "身体", "腕部", "腰部", "脚部"]
        assert all(
            label in grid for label in [*labels, "火龙 α", "火龙 β", "铠裂 α", "铠裂 β"]
        ), grid
        assert "火龙头盔α" in grid
        shot("armor")
        seen = set()
        for row in [
            ("head", "chest"),
            ("head", "chest"),
            ("arms", "waist", "legs"),
            ("arms", "waist", "legs"),
        ]:
            for slot in row:
                (item,) = set(g.draw_ui()).intersection(expected[slot])
                seen.add(item)
                go(RIGHT)
            go(DOWN)
        assert seen == {name for slot in slots for name in expected[slot]}
        assert "火龙头盔α" in go(LEFT)
        craft("火龙头盔α")
        assert "火龙胸甲α" in go(RIGHT)
        assert {"弱点特效", "系列效果", "火龙", "1/2"} <= set(g.draw_ui())
        before = g.get(player + 36), g.ruby()
        go(A, B)
        assert before == (g.get(player + 36), g.ruby())
        assert "火龙胸甲β" in go(DOWN)
        assert "铠裂腕甲α" in go(DOWN)
        assert "火龙胸甲β" in go(UP)  # restore the preferred column
        assert "攻击状态" in go(X)
        shot("armor-stats")
        assert "火龙胸甲β" in go(B)
        shot("chest")
        craft("火龙胸甲β")
        go(DOWN)
        craft("铠裂腕甲α")
        go(RIGHT)
        craft("铠裂腰甲α")
        go(RIGHT)
        craft("铠裂腿甲α")
        shot("armor-owned")
        charm = go(B, DOWN, A)
        assert {"护石树", "攻击护石", "攻击护石Ⅰ", "直接生产"} <= set(charm), charm
        assert not {"Ⅰ", "Ⅱ", "Lv.1", "Lv.2"}.intersection(charm)
        shot("charm")
        assert "攻击护石Ⅰ" in go(A)
        assert "是否立即穿戴？" in go(A)
        go(B)
        offer = go(RIGHT)
        assert "攻击护石Ⅱ" in offer and "1 → 2" in offer and "攻击" in offer, offer
        assert "派生  攻击护石Ⅰ #12" in offer
        shot("charm-derive")
        wallet = g.get(player + 36), g.half(g.chest + 32)
        assert go(A, B) == offer and wallet == (
            g.get(player + 36),
            g.half(g.chest + 32),
        )
        result = go(A, A)
        assert "是否立即穿戴？" not in result and "攻击护石Ⅱ" in result
        assert "A" not in result and go(A) == result
        assert (g.get(player + 36), g.half(g.chest + 32)) == (
            wallet[0] - 100,
            wallet[1] - 2,
        )
        go(B, DOWN, A)
        assert names() == labels, names()
        go(DOWN)
        assert names(True) == ["初始胸甲", "火龙胸甲β"]
        shot("owned")
        assert "查看" in go(ZR, DOWN)
        assert "强化  Lv.1 → 2" in go(A)
        assert any(
            r[0] == "text" and r[1] == 0xFFA0FFF5 and r[-1] == "#08"
            for r in g.ui.commands
        )
        assert "选择" in go(B, ZL)
        assert "#03" in go(A)
        assert "#08" in go(DOWN)
        assert "强化" in g.draw_ui() and "②号孔 +1" not in g.draw_ui()
        go(B, B, DOWN, A)
        assert "护石" not in names() and "身体" in names(), names()
        go(B, DOWN, A)
        assert "< 2/2 >" in go(RIGHT)
        assert "< 1/2 >" in go(LEFT)
        shot("jewel")
        buy("攻击珠")
        go(B)
        assert (
            g.get(player + 36) == 3000 and g.ruby() == 8 and g.half(g.chest + 32) == 52
        )

    verify_smithy_scene(g, visit)
    g.save()
    state = unpack(g.files[file])
    assert [item["equipment"] for item in state["instances"][6:]] == [
        "rathalos_head",
        "rathalos_chest_beta",
        "ceanataur_arms",
        "ceanataur_waist",
        "ceanataur_legs",
        "attack_charm_ii",
    ]
    charm = state["instances"][-1]
    assert charm["id"] == 12 and "level" not in charm and "armor_level" not in charm
    assert state["decorations"] == {"attack": 1}
    assert state["equipped"] == dict(
        zip(("weapon", "head", "chest", "arms", "waist", "legs"), range(1, 7))
    )
    print(
        "Hub smithy and shop: 17 weapon types, armor groups and 5 part columns, charm tree, owned copies, payment and inventory passed"
    )
