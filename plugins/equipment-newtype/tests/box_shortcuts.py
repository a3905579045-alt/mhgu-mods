"""Hunter My Sets and Style are separate children of the GU item box."""
import struct

from unicorn import UC_HOOK_CODE, arm_const as arm

from panel_cases import A, B, DOWN, L, X, Y, ZR, choose, start_ui, step

SETS, STYLE = 0x714BE4, 0x714D00
APPLY, STORE, EDIT = 0x146560, 0x146CB8, 0x5490FC


def verify_shortcuts(image, replay, stub_hunter_factory):
    assert not {SETS, STYLE}.intersection(replay(image, ["sdk"]).hooks)
    for order in (["sdk", "plugin"], ["plugin", "sdk"]):
        g = replay(image, order)
        start_ui(g)
        g.put(g.scene + 76, 7)
        g.cpu.mem_write(g.net + 1598, b"\1")
        g.cpu.mem_write(g.classic + 1241, b"\2")
        g.put(g.classic + 576, 8)
        calls = []
        for pc in (SETS, STYLE, EDIT, STORE):
            g.stub(g.trampolines[pc], lambda *_, pc=pc: calls.append(pc) or 1)
        g.check([X, DOWN, A, A], "更换装备")
        g.press(B)
        assert g.get(g.classic + 1292) == 0
        entered = g.trampolines[APPLY]
        watch = g.cpu.hook_add(
            UC_HOOK_CODE, lambda *_: calls.append(APPLY), begin=entered, end=entered
        )
        assert not g.run(STORE, g.box, 0)
        assert not g.run(APPLY, g.box, 0)
        assert not g.run(EDIT, g.owner + 2308)
        g.cpu.hook_del(watch)
        for row, start, stop, title in (
            (6, 0x714514, 0x71451C, "尚未登记组合"),
            (7, 0x714528, 0x71453C, "选择风格"),
        ):
            g.put(g.owner + 112, row)
            g.put(g.owner + 116, row)
            g.cpu.reg_write(arm.UC_ARM_REG_R4, g.owner)
            g.run(start, until=stop)
            assert g.get(g.owner + 116) == 5 and not calls
            g.check([0], title)
            if row == 6:
                g.check([Y, A], "我的组合 01")
                g.check([A, A], "套用装备组合")
                g.check([A], "我的组合 01")
            else:
                step(g, ZR, DOWN, A)
                assert g.run(0x268818, g.actor) == 1
            g.press(B)
            assert g.get(g.owner + 88) == 0 and g.get(g.owner + 112) == row
        assert g.half(g.classic + 576) == 8 and g.cpu.mem_read(g.classic + 1241, 1) == b"\2"
        if order[0] == "sdk":
            verify_rebind(g, stub_hunter_factory)
        else:
            g.open_menu()
            g.check([0, L], "切换装备系统")
            choose(g, "Classic")
            step(g, A)
            assert g.get(g.actor + 5060) == g.classic
            for pc in (SETS, STYLE, EDIT, STORE):
                g.run(pc, g.owner if pc != STORE else 0, 0)
            assert calls == [SETS, STYLE, EDIT, STORE], calls
        print("Item box shortcuts, isolated Classic style and set writes passed", order)


def verify_rebind(g, stub_hunter_factory):
    # Bypass the UI and apply guard to replay the old failure. GU 146560
    # builds a stack copy, then 27697C copies that record into manager+124.
    # Simulate the part changes, allocation and destruction, not the copies.
    g.put(g.actor, 0x1748534)
    g.put(g.actor + 5068, 1)
    g.put(g.box + 32, 7 | (27 << 16))
    g.cpu.mem_write(g.box + 254028 + 42, struct.pack("<7H", 0, *[65535] * 6))
    for pc in (0x1453B0, 0xDB66C, 0x26E964, 0x26EAA8, 0x26F958, 0x27A858):
        g.stub(g.trampolines.get(pc, pc), lambda *_: 0)
    g.cpu.mem_write(g.get(0x1748534 + 64), struct.pack("<II", 0xE51FF004, 0x27A858))
    new = g.alloc(50000)
    g.put(new, 0x1748534)
    g.put(new + 5064, 1)
    g.put(new + 5068, 1)
    stub_hunter_factory(g, new)
    copied = []
    g.cpu.hook_add(
        UC_HOOK_CODE,
        lambda *_: copied.append(g.get(g.classic + 1292)),
        begin=0x276B94,
        end=0x276B94,
    )
    g.run(g.trampolines[APPLY], g.box, 0, until=0x275914)
    assert copied == [g.actor]
    eq = g.get(new + 5060)
    assert eq != g.classic and g.get(eq + 1292) == new
    assert not g.get(g.classic + 1292)
    # Even a queued native 227D68 send must finish 26FC24 without consulting
    # the retired actor (E2894 calls vtable +536). Omit unrelated table reads.
    g.put(g.actor, 0)
    for pc in (0xDEE34, 0xE1BBC, 0xE1E7C, 0xE1EEC):
        g.stub(g.trampolines.get(pc, pc), lambda *_: 0)
    g.run(0x227D68, g.net, 0, 0xFFFFFFFF, until=0x227D90)
    assert g.get(eq + 1292) == new
    print("Native My Set rebuild and pre-send attack calculation passed")
