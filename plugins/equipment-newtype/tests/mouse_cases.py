"""Real NRO weak imports and synthetic Forge pointer samples driving the GU menus."""

import struct

from panel_cases import A, B, X, DOWN, start_ui, step, install_box_widgets
from smithy_scene import verify_smithy_scene
from status_scene import verify_status

READ = "forge_input_getMouse"
FREE = "forge_input_setMouseFree"
KEY = "forge_input_getKeyPressed"


def weak_imports(path):
    data = path.read_bytes()

    def word(offset):
        return struct.unpack_from("<I", data, offset)[0]

    mod = word(4)
    dyn = mod + word(mod + 4)
    tags = {}
    while word(dyn):
        tags[word(dyn)] = word(dyn + 4)
        dyn += 8
    weak = set()
    for i in range(word(tags[4] + 4)):
        sym = tags[6] + 16 * i
        name = data[tags[5] + word(sym) :].split(b"\0", 1)[0].decode()
        if name in (READ, FREE, KEY, "forge_input_getMouseMove"):
            assert data[sym + 12] >> 4 == 2 and data[sym + 14 : sym + 16] == bytes(2), (
                name
            )
            weak.add(name)
    assert {READ, FREE, KEY} <= weak


class Mouse:
    x, y, buttons, wheel, inside = 0, 0, 0, "", True

    def __init__(self, *present):
        self.present = present or (READ, FREE, KEY)
        self.capture = []
        self.samples = 0

    def imports(self, g):
        def read(x, y, buttons, *_):
            self.samples += 1
            assert self.capture[-1] == 1
            if not self.inside:
                return 0
            for addr, n in ((x, self.x), (y, self.y)):
                g.cpu.mem_write(addr, struct.pack("<f", n))
            g.put(buttons, self.buttons)
            return 1

        def key(out, size, *_):
            if not self.wheel:
                return 0
            data = self.wheel.encode() + bytes(1)
            assert len(data) <= size
            g.cpu.mem_write(out, data)
            self.wheel = ""
            return 1

        def free(enable, *_):
            assert enable == (len(self.capture) + 1) % 2
            self.capture.append(enable)

        return {
            name: f
            for name, f in [(READ, read), (FREE, free), (KEY, key)]
            if name in self.present
        }


def verify_mouse(image, replay, plugin, player):
    weak_imports(plugin)
    # Incomplete extension: neither grab the pointer nor call a missing function.
    for present in (READ, FREE):
        m = Mouse(present)
        g = replay(image, ["sdk", "plugin"], mouse=m)
        start_ui(g)
        assert "切换装备系统" in step(g, X)
        assert not step(g, B)
        assert not m.capture and m.samples == 0

    # Reading the pointer and freeing it suffice, even without wheel reporting.
    m = Mouse(READ, FREE)
    g = replay(image, ["sdk", "plugin"], mouse=m)
    start_ui(g)
    step(g, X, 0)
    m.buttons = 4
    assert not step(g, 0)
    assert m.capture == [1, 0]

    m = Mouse()
    g = replay(image, ["plugin", "sdk"], mouse=m)
    start_ui(g)
    install_box_widgets(g)
    assert not m.capture

    def move(x, y, buttons=0, pad=0):
        m.x, m.y, m.buttons = x, y, buttons
        return step(g, pad)

    def click(x, y):
        move(x, y)
        return move(x, y, 1)

    def back():
        move(m.x, m.y)
        return move(m.x, m.y, 4)

    def cancel(frame):
        m.buttons = 0
        frame()
        m.buttons = 4
        result = frame()
        m.buttons = 0
        assert g.get(g.pad + 27644) == 0 and m.capture[-1] == 0
        return result

    assert "切换装备系统" in step(g, X)
    assert m.capture == [1]
    # Discard a held opening button. Hover and click use the actual drawn rows.
    move(115, 235, 1)
    assert "领取初始装备并切换至 Newtype" in click(120, 239)
    assert g.snapshot()[1] == 0
    assert "领取初始装备并切换至 Newtype" in move(450, 410, 1)
    assert "领取初始装备并切换至 Newtype" in click(90, 163)
    assert g.snapshot()[1] == 0
    assert "装备详情" in click(507, 418)
    assert g.snapshot()[1] == 1
    assert "更换武器" not in move(110, 184)
    assert "更换防具" in click(110, 184)
    assert "更换防具" in move(395, 185, 1)  # dragging across an open popover
    assert "更换防具" not in back()
    move(115, 120)
    assert "初始胸甲" in move(115, 120, pad=DOWN)
    assert "更换防具" in step(g, A)
    back()
    # An outside-window press cannot confirm when it re-enters.
    m.inside = False
    move(120, 118, 1)
    m.inside = True
    assert "更换武器" not in move(120, 118, 1)
    assert "完整能力值" in click(185, 690)
    assert "完整能力值" in click(861, 26)
    assert "完整能力值" not in back()
    # On a wider screen the host already reports centred HUD coordinates.
    g.ui.display(2560, 1080)
    g.draw_ui()
    assert "生产防具" in click(866, 31)
    g.ui.display(1280, 720)
    g.draw_ui()
    assert "火龙头盔α" in click(107, 238)
    assert "火龙胸甲β" in move(274, 267)
    money = g.get(player + 36)
    assert "确认" in click(274, 267)
    assert "确认" in click(210, 205)  # modal covers the row behind it
    assert g.get(player + 36) == money
    assert "确认" not in click(739, 413)
    click(274, 267)
    click(499, 413)
    assert g.get(player + 36) == money - 300 and g.ruby() == 8
    assert "是否立即穿戴？" in move(274, 267, 1)
    assert "是否立即穿戴？" not in click(739, 413)
    assert g.get(player + 36) == money - 300
    assert "生产武器" in back()
    assert "大剑" in click(100, 163)
    m.wheel = "Wheel Down"
    assert "< 2/2 >" in move(100, 163)
    m.wheel = "Wheel Up"
    assert "< 1/2 >" in move(100, 163)
    assert "查看" in move(1010, 165)
    assert "武器树 · 大剑" in click(1010, 165)
    assert "60" in move(286, 165)
    assert "180" in move(365, 248)
    assert "直接生产" in g.draw_ui()
    assert any("派生" in s for s in click(1219, 371))
    assert "查看" in back()
    assert "选择" in back()
    assert "生产防具" in back()
    # Hovering the right column starts a fitting. Only its click can stage
    # the appearance. Returning to the left column never applies the draft.
    assert "头部外观" in click(554, 31)
    assert "身体外观" in move(100, 243)
    assert "试穿" in move(1060, 222)
    assert "暂无剩余装饰品" in click(701, 31)
    reset = click(554, 31)
    assert "头部外观" in reset and "试穿" not in reset, reset
    assert "试穿" not in move(110, 243)
    assert "试穿" in click(1060, 222)
    assert "保存当前搭配" in move(130, 550)
    assert "头部外观" in move(100, 170)
    # Keep the fitting and the worn item separate while looking at a skill.
    assert "装备详情" in click(275, 28)
    assert "更换防具" in click(125, 281)
    assert "#07" in click(460, 290)
    assert "弱点特效" in move(485, 236)
    assert "技能来源" in move(1050, 152)
    assert "收起来源" in click(1050, 152)
    assert "穿戴" in move(455, 238)
    assert g.snapshot()[5] == 3
    assert "更换防具" in back()
    assert "操作" in back()
    assert not back()
    assert m.capture == [1, 0] and not g.get(g.pad + 27644)
    assert g.get(g.owner + 88) == 0
    m.buttons = 0
    g.open_menu()
    assert "装备详情" in step(g, 0)
    g.stub(g.trampolines[0x713CC4], lambda owner, *_: owner)
    assert g.run(0x713CC4, g.owner) == g.owner
    assert m.capture == [1, 0, 1, 0]
    verify_status(g, cancel)
    verify_smithy_scene(g, cancel=cancel)
    assert m.capture[-1] == 0
    print(
        "Weak imports, hover, modals, wheel, single purchase, native Back and forced release passed"
    )
