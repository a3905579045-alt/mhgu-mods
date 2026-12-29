"""Newtype text entry on Recomp, with GU's ARM driver and UTF-8 callbacks."""

from gu_replay import QUEST
from mouse_cases import Mouse
from panel_cases import A, B, DOWN, R, UP, X, Y, ZR, choose, start_ui, step


class InlineKeyboard:
    """Supply just the Switch keyboard imports used by GU 1.4's 862570."""

    def __init__(self, g):
        self.g = g
        self.driver = d = g.alloc(0x3F30)
        self.state = 1
        self.initial = None
        self.closes = 0
        g.put(0x191F6F8, d)
        g.put(d + 11976, 3)
        g.put(d + 36, 1)
        applets = g.alloc(1200)
        g.put(0x2120094, applets)
        g.put(applets + 1192, 1)
        g.stub(0x13F05D4, lambda *_: 0)  # MakePreset
        g.stub(0x13F0628, lambda *_: self.state)
        g.stub(0x13F0634, lambda *_: 0)  # UnsetUserWordInfo
        g.stub(0x13F0664, self.disappear)
        g.stub(0x13F0694, self.set_text)
        g.stub(0x13F06A0, self.input_text)
        g.stub(0x13F06AC, lambda *_: 0)  # cursor
        g.stub(0x13F06B8, lambda *_: 0)  # alpha
        g.stub(0x13F06C4, self.appear)

    def set_text(self, dest, src, *_):
        self.g.cpu.mem_write(dest, bytes(self.g.cpu.mem_read(src, 1000)))

    def input_text(self, keyboard, src, *_):
        assert keyboard == self.driver + 20
        self.initial = bytes(self.g.cpu.mem_read(src, 1000)).decode("utf-16-le").split("\0")[0]

    def appear(self, keyboard, args, *_):
        assert keyboard == self.driver + 20 and self.state == 1
        assert self.g.get(args) == 0 and self.g.get(args + 32) == 12
        self.state = 3

    def disappear(self, keyboard, *_):
        # GU also calls Disappear on a pending request cancelled before Appear.
        assert keyboard == self.driver + 20
        if self.state == 3:
            self.closes += 1
        self.state = 1

    def tick(self):
        self.g.run(0x862570, self.driver)

    def shown(self, initial):
        assert self.g.get(self.driver + 11976) == 4
        self.tick()
        assert self.state == 3 and self.initial == initial
        assert self.g.get(self.driver + 11976) == 8

    def reply(self, value, *, editing=False):
        g = self.g
        assert self.state == 3
        if value is None:
            g.run(0x863C4C)
        else:
            arg = g.alloc(0x800)
            g.cpu.mem_write(arg, value.encode() + b"\0")
            for field in range(0x7D4, 0x7E4, 4):
                g.put(arg + field, len(value))
            if editing:
                g.run(0x863A24, arg)
                g.run(0x863AC0, arg)
            else:
                g.run(0x863B54, arg)
        if not editing:
            self.state = 1
        self.tick()
        rows = step(g, 0)
        self.tick()
        return rows


def verify_keyboard(image, replay, file, unpack):
    for order in (["plugin", "sdk"], ["sdk", "plugin"]):
        mouse = Mouse()
        g = replay(image, order, mouse=mouse)
        start_ui(g)
        k = InlineKeyboard(g)
        step(g, X, DOWN, A, A, R, R, A)
        assert "登记当前配装" in g.draw_ui()
        # Never replace another pending entry or fall through to ShowKeyboard.
        g.put(k.driver + 11976, 8)
        assert "无法打开输入键盘" in step(g, Y)
        assert g.get(k.driver + 11976) == 8 and not k.closes
        g.put(k.driver + 11976, 3)
        assert "组合名称" in step(g, B, Y)
        # Cancel before GU has even called Appear. A queued request must
        # not come back next frame and steal input from the menu.
        assert "组合名称" not in step(g, B)
        k.tick()
        k.tick()
        assert k.state == 1 and k.initial is None
        assert "组合名称" in step(g, Y)
        k.shown("我的组合 01")
        # The driver completed, then another client opened a new entry
        # before our next poll. Dropping a stale editor must leave it alone.
        g.run(0x863C4C)
        k.state = 1
        k.tick()
        k.tick()
        g.run(0x863924, k.driver)
        g.run(0x863978, k.driver)
        k.shown("我的组合 01")
        assert "无法打开输入键盘" in step(g, A)
        assert k.state == 3 and not k.closes
        k.reply(None)
        assert "组合名称" in step(g, B, Y)
        k.shown("我的组合 01")
        assert "远行▏" in k.reply("远行", editing=True)
        assert "组合名称" in step(g, R, DOWN, X)
        assert "我的组合 01" in k.reply(None)
        assert "组合名称" in step(g, Y)
        k.shown("我的组合 01")
        assert "组合名称无效" in k.reply("甲" * 11 + "😀")
        assert "组合名称" in step(g, A, Y)
        k.shown("我的组合 01")
        assert "远行" in k.reply("远行")
        assert "远行" in step(g, A)
        dialog = choose(g, "远行", "修改名称")
        assert {"组合名称", "确认", "取消"} <= set(dialog)
        assert not any(
            key in label for label in dialog for key in ("Backspace", "Ctrl + V", "Enter", "Esc")
        )
        k.shown("远行")
        assert "4 / 12" in k.reply("远行 2", editing=True)
        mouse.x, mouse.y, mouse.buttons = 510, 430, 1
        assert "远行 2" in step(g, 0)
        assert k.state == 1 and k.closes == 1
        mouse.buttons = 0
        k.tick()
        k.tick()
        # A pending departure invalidates the editor even on a confirm edge.
        g.cpu.mem_write(g.net + 1598, b"\x01")
        g.put(g.scene + 76, 7)
        step(g, 0, R, R)
        choose(g, "远行 2", "修改名称")
        k.shown("远行 2")
        k.reply("过期", editing=True)
        g.put(QUEST + 164, g.alloc(300))
        assert "请先取消出发准备" in step(g, A)
        assert k.state == 1 and k.closes == 2
        k.tick()
        k.tick()
        g.put(QUEST + 164, 0)
        step(g, 0, R, R, R, A)
        choose(g, "初始头盔")
        step(g, UP, ZR)
        assert "组合名称" in choose(g, "保存当前搭配")
        k.shown("我的幻化 01")
        assert "春游" in k.reply("春游")
        assert "组合名称" in choose(g, "春游", "修改名称")
        k.shown("春游")
        assert "组合名称" in k.reply("未提交", editing=True)
        g.stub(g.trampolines[0x713CC4], lambda owner, *_: owner)
        g.run(0x713CC4, g.owner)
        assert not g.draw_ui() and k.state == 1 and k.closes == 3
        assert mouse.capture == [1, 0]
        g.save()
        data = unpack(g.files[file])
        assert [p["name"] for p in data["loadouts"]] == ["远行 2"]
        assert [p["name"] for p in data["armor_presets"]] == ["春游"]
    print("GU inline keyboard: prefill, edit, cancel, limits, click, forced close and saved names passed")
