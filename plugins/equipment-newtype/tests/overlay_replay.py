"""Capture the packaged plugin's ImGui calls, in ARM32 calling convention."""

import math
import struct

from unicorn import arm_const as arm


class Overlay:
    def __init__(self, game):
        self.g = game
        self.io = game.alloc(2048)
        self.atlas = game.alloc(100)
        self.config = game.alloc(240)
        self.font = 0
        game.put(self.io + 44, self.atlas)
        self.display(1280, 720)
        self.commands = []
        self.host = {
            "igGetIO_Nil": lambda *_: self.io,
            "ImFontConfig_ImFontConfig": self.font_config,
            "ImFontConfig_destroy": self.destroy_config,
            "ImFontAtlas_AddFontFromMemoryTTF": self.add_font,
            "igGetBackgroundDrawList_Nil": lambda *_: self.io + 1024,
            "ImDrawList_AddText_FontPtr": self.text,
            "ImDrawList_AddRectFilled": self.fill,
            "ImDrawList_AddRectFilledMultiColor": self.gradient,
            "ImDrawList_AddPolyline": self.stroke,
            "ImDrawList_AddConvexPolyFilled": self.polygon,
            "ImDrawList_AddConcavePolyFilled": self.polygon,
        }

    def font_config(self, *_):
        self.g.cpu.mem_write(self.config + 48, b"\x01")
        return self.config

    def add_font(self, atlas, data, length, size):
        assert atlas == self.atlas and self.number(size) == 20
        assert bytes(self.g.cpu.mem_read(data, 4)) == b"OTTO" and length > 10000
        assert self.stack(0) == self.config and self.stack(4) == 0
        # The face lives in read-only NRO memory and may not be freed by ImGui.
        assert self.g.cpu.mem_read(self.config + 48, 1)[0] == 0
        self.font = self.g.alloc(80)
        return self.font

    def destroy_config(self, cfg, *_):
        assert cfg == self.config and self.font

    def display(self, width, height):
        self.width, self.height = width, height
        self.g.cpu.mem_write(
            self.io + 8, struct.pack("<5f", width, height, 1, 1, 1 / 60)
        )

    def stack(self, offset):
        return self.g.get(self.g.cpu.reg_read(arm.UC_ARM_REG_SP) + offset)

    @staticmethod
    def number(word):
        result = struct.unpack("<f", struct.pack("<I", word))[0]
        assert math.isfinite(result)
        return result

    def text(self, _, font, size, x):
        assert font == self.font
        y, color, start, end = (self.stack(n) for n in (0, 4, 8, 12))
        assert 0 < end - start <= 4096
        text = bytes(self.g.cpu.mem_read(start, end - start)).decode()
        x, y, size = map(self.number, (x, y, size))
        assert (
            0 <= x < self.width and 0 <= y < self.height and 0 < size <= self.height
        ), (text, x, y, size)
        self.commands.append(("text", color, x, y, size, text))

    def rectangle(self, x0, y0, x1, left, right):
        x, y, xx, yy = map(self.number, (x0, y0, x1, self.stack(0)))
        assert x < xx and y < yy
        self.commands.append(("rect", left, x, y, xx - x, yy - y, right))

    def fill(self, _, x, y, xx):
        self.rectangle(x, y, xx, self.stack(4), self.stack(4))

    def gradient(self, _, x, y, xx):
        self.rectangle(x, y, xx, self.stack(4), self.stack(8))

    def points(self, data, count):
        assert 2 <= count <= 32
        return list(struct.iter_unpack("<ff", self.g.cpu.mem_read(data, count * 8)))

    def stroke(self, _, data, count, color):
        self.commands.append(
            (
                "path",
                color,
                self.points(data, count),
                self.number(self.stack(0)),
                self.stack(4),
            )
        )

    def polygon(self, _, data, count, color):
        self.commands.append(("path", color, self.points(data, count), 0, 1))

    def draw(self):
        self.commands.clear()
        self.g.run(self.render, count=20000000)
        return [r[-1] for r in self.commands if r[0] == "text" and r[1] != 0xB0000000]
