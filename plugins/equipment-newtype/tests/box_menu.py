"""Replay GU's native equipment list and cursor up to the final text widgets."""

import struct
from pathlib import Path

ROWS = (18, 19, 20, 21, 29, 30)
GOLD = 0xFF50FFFF


def setup_menu(g, sub, romfs):
    # Read the stock child tree and positions from menu_left.gui. No GUI
    # override or copy of the retail layout is part of the shipped plugin.
    nx = Path(romfs) / "nativeNX"
    gui = (nx / "eng/GUI/04_lobby/common/menu_left.gui").read_bytes()
    h = struct.unpack_from("<76I", gui)
    n, props, nodes, strings, values = h[17], h[45], h[47], h[65], h[68]
    records = [struct.unpack_from("<9I", gui, nodes + i * 36) for i in range(n)]
    names = [gui[strings + r[5] :].split(b"\0", 1)[0] for r in records]
    assert names[0] == b"Null_main" and names[15] == b"Null_sub"
    assert records[0][2] == 15  # siblings, so hiding group 0 alone leaves group 15
    assert names[17] == b"Null_mesS"
    row = records[17][3]
    for i, index in enumerate(ROWS):
        assert row == index and names[row] == f"Anm_mesS_{i:02d}".encode()
        row = records[row][2]
    assert row == 0xFFFFFFFF

    def value(i, prop):
        idx = records[i][7] + prop
        offset = struct.unpack_from("<I", gui, props + idx * 20 + 16)[0]
        return struct.unpack_from("<I", gui, values + offset)[0]

    # Use GU's own colour palette initializer, stubbing its unrelated OS and
    # type registration calls. The final colour passes through 550354 / 54700C.
    for addr in (0x13EFDA0, 0x7AEDCC):
        g.stub(addr, lambda a, *_: a)
    g.run(0x562060)
    for addr in (0x13EFDA0, 0x7AEDCC):
        g.cpu.hook_del(g.traps.pop(addr))
    assert g.get(0x18993E4 + 16) == GOLD
    msg = (nx / "chS/table/Lb_ItemBoxMsg_chS.gmd").read_bytes()
    labels = msg[-struct.unpack_from("<I", msg, 32)[0] :].split(b"\0")
    messages = {}
    for i in (17, 18, 19, 222, 20, 21):
        messages[i] = g.alloc(len(labels[i]) + 1)
        g.cpu.mem_write(messages[i], labels[i] + b"\0")
    g.stub(
        0x55BAC0,
        lambda _, kind, table, index: messages.get(index, 0) if table == 22 else 0,
    )
    # The engine loads and instantiates groups. The original 5451C4, 5450BC,
    # 548204, 545BCC and 5C5500 handle dynamic ownership, layout and height.
    layout, groups, extras = g.alloc(800), g.alloc(4 * n), g.alloc(64)
    g.layout, g.sub = layout, sub
    resource, data = g.alloc(128), g.alloc(128)
    g.put(layout + 240, resource)
    g.put(resource + 100, data)
    g.put(data + 68, n)
    g.put(layout + 248, groups)
    g.put(layout + 652, 16)
    g.put(layout + 660, extras)
    g.put(layout + 664, n)
    g.put(g.panel + 36, layout)
    for pos, val in (
        (36, layout),
        (84, g.owner + 336),
        (88, 0x42100000),
        (92, 6),
        (96, 5),
        (108, 16),
        (112, 0x1632934),
        (124, 24),
        (128, 0x163294C),
        (136, 28),
        (140, value(16, 14)),
        (144, g.get(0x5C1F7C)),
    ):
        g.put(sub + pos, val)

    vt, node_type, init, attach = g.alloc(116), g.alloc(4), g.alloc(4), g.alloc(4)
    types, text_widgets = {}, {}
    g.nodes = {}
    g.attachments = []
    g.colors = {}
    g.put(vt + 20, node_type)
    g.put(vt + 32, init)
    g.put(vt + 44, attach)
    g.stub(node_type, lambda node, *_: types[node])
    g.stub(init, lambda *_: 0)
    g.stub(attach, lambda parent, child, *_: g.attachments.append((parent, child)))
    for i, meta in enumerate((0x2123290, 0x1898B70, 0x2123508), 1):
        g.put(meta + 28, i)

    def node(i):
        o, parts, text = g.alloc(256), g.alloc(48), g.alloc(48)
        g.nodes[i] = o
        g.put(o, vt)
        g.put(o + 84, 3)
        g.put(o + 216, parts)
        g.put(parts + 4, text)
        g.put(text, vt)
        types[o] = 0x2123290 if i < n else 0x1898B70
        types[text] = 0x2123508
        text_widgets[text] = i
        if i < n:
            g.put(groups + 4 * i, o)
            if i in ROWS:
                for dest, prop in ((144, 10), (148, 11), (208, 17), (212, 18)):
                    g.put(o + dest, value(i, prop))
        return o

    for i in range(n):
        node(i)

    def factory(gui, kind, *_):
        assert gui == layout and kind == 0x1898B70
        o = node(n + g.get(layout + 648))
        g.put(o + 208, value(30, 17))
        return o

    def animation(o, template, *_):
        assert template == value(30, 18) and g.get(o + 208) == value(30, 17)
        g.put(o + 212, template)

    def set_text(o, text, length, *_):
        g.labels[text_widgets[o]] = bytes(g.cpu.mem_read(text, length)).decode()

    def set_color(o, color, *_):
        g.colors[text_widgets[o]] = g.get(color)

    g.stub(0x91B698, factory)
    g.stub(0xA38828, animation)
    g.stub(0xA537D0, set_text)
    g.stub(0xA530BC, set_color)
    for addr in (0xA344F4, 0xA47950, 0x56E538, 0x5C54BC, 0x56DE60, 0x56DFAC):
        g.stub(addr, lambda *_: 0)
    # Leave the unrelated parent actions empty. Only the nested menu is active.
    g.put(g.panel + 92, 0)
    g.stub(0x148880, lambda *_: 1)
    g.stub(0x142B5C, lambda *_: 2)
    g.stub(0x714E34, lambda *_: 1)
    g.stub(0x276278, lambda *_: g.actor)
    g.stub(0x525878, lambda *_: 0)


def redraw(g):
    g.labels.clear()
    g.colors.clear()
    # 56E2D8 dispatches the frame callback only to active widgets.
    if g.get(g.panel) == 0x1771188 and not g.cpu.mem_read(g.panel + 24, 1)[0]:
        return []
    g.run(0x5C1FA4, g.panel)
    g.run(0x5C56E8, g.sub)
    selected = [row for row, color in g.colors.items() if color == GOLD]
    assert len(selected) <= 1, (g.colors, g.labels)
    g.focus = selected[0] if selected else 0
    if g.focus:
        cursor = g.cpu.mem_read(g.owner + 349, 1)[0]
        assert (ROWS + (32,))[cursor] == g.focus, (cursor, g.focus, g.labels)
        offset = struct.unpack("<f", g.cpu.mem_read(g.nodes[28] + 148, 4))[0]
        assert offset == 36 * cursor, (offset, cursor)
    return [g.labels[k] for k in sorted(g.labels) if g.labels[k]]
