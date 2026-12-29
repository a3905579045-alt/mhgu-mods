"""Inspect actual GU system-bank requests. No sound device or player save."""

from panel_cases import A, B, X, Y, L, R, ZL, ZR, DOWN, UP, LEFT, start_ui, step
from mouse_cases import Mouse


def verify_feedback(image, replay, player):
    def audio(g):
        # Keep 54F260 -> 4EEB78, including the SDK trade hook. Only the
        # resource refcount and final device are outside the replay.
        for addr in (0x54F260, 0x4EEB78, 0x887648):
            if addr in g.traps:
                g.cpu.hook_del(g.traps.pop(addr))
        engine, bank = g.alloc(4096), g.alloc(64)
        g.put(0x1896F5C, engine)
        g.put(engine + 192, bank)
        g.stub(0x887648, lambda *_: 0)

        def cues():
            out = []
            for slot in range(64):
                row = engine + 236 + slot * 36
                if g.get(row) & 255:
                    assert g.get(row + 32) == bank
                    out.append(g.get(row + 16))
                    g.put(row, 0)
            return out

        return cues

    native = replay(image, ["sdk"])
    drain = audio(native)
    native.press(B)
    assert drain() == [2]

    mouse = Mouse()
    g = replay(image, ["plugin", "sdk"], mouse=mouse)
    start_ui(g)
    drain = audio(g)

    def press(key, sound=None):
        rows = step(g, key)
        actual = drain()
        assert actual == ([] if sound is None else [sound]), (key, sound, actual, rows)
        return rows

    press(X, 6)
    press(0)
    press(DOWN, 4)
    press(A, 1)
    press(R)
    press(B, 2)
    press(A, 1)
    press(A, 1)
    press(Y)
    press(LEFT)
    press(X, 1)
    press(DOWN)
    press(X, 2)
    press(R, 7)
    press(R, 7)
    press(R, 7)
    press(ZR, 4)
    press(ZR)
    press(ZL, 4)
    press(L, 7)
    press(L, 7)
    press(L, 7)
    mouse.x, mouse.y = 105, 190
    press(0, 4)
    mouse.x += 5
    press(0)
    mouse.buttons = 1
    press(0, 1)
    press(0)
    mouse.buttons = 0
    press(0)
    mouse.buttons = 4
    press(0, 2)
    mouse.buttons = 0
    press(0)
    press(L, 7)
    press(L, 7)
    press(DOWN, 4)
    press(A, 1)
    press(A, 1)
    g.put(player + 36, 0)
    assert "操作未完成" in press(A, 3)
    press(B, 2)
    g.put(player + 36, 300)
    press(B, 2)
    press(A, 1)
    press(A, 1)
    assert "是否立即穿戴？" in press(A, 1)
    assert "否" in press(R)
    press(LEFT, 4)
    assert "是否立即穿戴？" not in press(A, 1)
    assert g.snapshot()[4] == 7 and g.get(player + 36) == 0
    press(B, 2)
    # The second transaction may fail independently. Keep the new weapon
    # and the original hunter, and do not charge a second time.
    g.put(player + 36, 300)
    press(UP, 4)
    press(A, 1)
    press(A, 1)
    press(A, 1)
    assert "火龙大剑 #08" in press(A, 1)
    g.put(g.blade + 100, 2)  # Row 1 is valid, new row 27 is unavailable.
    press(LEFT, 4)
    assert "已入库" in "".join(press(A, 3))
    g.put(g.blade + 100, 28)
    assert g.snapshot()[3] == 1 and g.get(player + 36) == 0
    press(B, 2)
    press(B, 2)
    press(B, 2)
    # GU handles the final exit, the overlay must not add a second cue.
    press(B, 2)
    print(
        "GU audio queue: native exit, cursor, tabs, focus, modal, pointer, refusal and direct equip passed"
    )
