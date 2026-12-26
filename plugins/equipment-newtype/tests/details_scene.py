"""Exercise Equipment Details through the two real GU Start dispatchers."""

from mouse_cases import Mouse
from panel_cases import start_ui, install_localized_tables
from status_scene import LOBBY, QUEST, A, B, X, DOWN, RIGHT, ZL, ZR, L, R, DESTROY

UPDATE, CLOSE = 0x67443C, 0x674794


def verify_details(image, replay, capture):
    sdk = replay(image, ["sdk"])
    assert not {UPDATE, CLOSE}.intersection(sdk.hooks)
    del sdk
    mouse = Mouse()
    g = replay(image, ["sdk", "plugin"], mouse=mouse)
    assert {UPDATE, CLOSE} <= g.trampolines.keys()
    start_ui(g)
    install_localized_tables(g, weapons=True)
    native = []

    def initialize(owner, *_):
        native.append(owner)
        g.put(owner + 88, 1)

    # Stub only the stock widget builder, hint rendering and final free.
    g.stub(0x67450C, initialize)
    g.stub(0x65E794, lambda *_: 0)
    g.stub(0x65EB68, lambda hint, *_: hint)
    g.stub(g.trampolines[DESTROY], lambda owner, *_: owner)

    def frame(key=0):
        g.put(g.pad + 27644, key)
        return g.run(g.get(table + 104), owner, count=45000000)

    def enter():
        g.put(owner + 72, 0)
        g.put(owner + 88, 0)
        assert frame(A) == 0
        g.put(owner + 72, 3)

    def passthrough():
        enter()
        assert native == [owner] and not g.draw_ui()
        assert frame(B) == 2
        native.clear()

    def read(*keys):
        for key in keys:
            assert frame(key) == 0
        rows = g.draw_ui()
        assert not native and "装备详情" in rows, rows
        assert not {"操作", "更换装备", "人物状态", "风格与狩技", "镶嵌"}.intersection(
            rows
        )
        return rows

    for table, mode, location in ((LOBBY, 2, 1), (LOBBY, 2, 0), (QUEST, 5, 0)):
        owner = g.alloc(2048)
        g.put(owner, table)
        g.put(owner + 52, g.alloc(57 * 4))
        g.put(owner + 76, 10 if table == LOBBY else 8)
        g.put(g.scene + 28, mode)
        g.cpu.mem_write(g.scene + 76, bytes([location]))
        if location == 1:
            passthrough()  # Classic
            g.equip_file(
                "iron_hh",
                extra=[dict(id=2, equipment="starter_head", armor_level=1)],
                armor={"head": 2},
            )
            g.cpu.mem_write(g.manager + 40028, b"\x01")
            passthrough()
            g.cpu.mem_write(g.manager + 40028, b"\x00")
        before, files = g.snapshot(), g.files.copy()
        enter()
        weapon = read()
        assert {"狩猎笛", "音色"} <= set(weapon) and "攻击状态" not in weapon, weapon
        if capture and location == 1:
            capture("equipment-details", g.ui.commands)
        assert read(A, L, R) == weapon
        assert "旋律表" in read(X, RIGHT)
        assert read(B) == weapon
        head = read(DOWN)
        assert {"头部", "初始头盔"} <= set(head) and "音色" not in head
        overview = read(ZR)
        assert {"能力值", "武器专页", "狩猎风格"} <= set(overview)
        assert "旋律表" in read(X)
        assert read(B) == overview
        assert read(ZL) == head and read(DOWN) == weapon
        assert g.snapshot()[3:] == before[3:] and files == g.files
        if location == 1:
            mouse.buttons = 4
            assert frame() == 2 and g.get(g.pad + 27644) == 0
            mouse.buttons = 0
        else:
            assert frame(B) == 2
        assert not g.draw_ui()
        enter()
        assert read() == weapon
        g.run(g.get(table + 120), owner)
        assert not g.draw_ui()

    enter()
    g.cpu.mem_write(g.net + 1598, b"\x01")
    assert read(0) == weapon
    g.cpu.mem_write(g.manager + 40028, b"\1")
    assert frame() == 0 and native == [owner] and not g.draw_ui()
    assert frame(B) == 2
    native.clear()
    passthrough()
    g.cpu.mem_write(g.net + 1598, b"\x00")
    g.cpu.mem_write(g.manager + 40028, b"\0")
    enter()
    assert read() == weapon
    g.run(DESTROY, owner)
    assert not g.draw_ui()
    print(
        "Equipment details: both Start controllers, focus, weapon pages, native fallback and exit passed"
    )
