"""Replay both release NROs, GU box input and the native save lifecycle with in-memory files."""

import argparse
import json
import os
import re
import struct
import subprocess
import sys
from functools import partial
from pathlib import Path

from overlay_replay import Overlay
from panel_cases import A, B, X, Y, L, R, UP, DOWN, RIGHT, start_ui, step, focus, choose
from box_menu import GOLD, ROWS, redraw, setup_menu

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "plugins/mhgu-sdk-runtime/tests"))
sys.path.insert(0, str(ROOT / "plugins/great-sword-extreme/tests"))
from pack_source import CONTENT, FIXTURES, compile_pack, fixture_packs
from damage_target import damage_target
from gu_replay import MANAGER, PLAYER, QUEST, SDK_NRO, StrictGame
from unicorn import UC_HOOK_CODE
from unicorn import arm_const as arm
from verify_equipment_registry import find_service, install_fake_heap

NX = ROOT / "plugins/equipment-newtype/dist/equipment-newtype/romfs/nativeNX"
PLUGIN = NX / "plugins/equipment_newtype.nro"
FILE = "savedata:/equipment-newtype-0.json.zst"
SDK_FILE = "savedata:/mhgu-sdk-0.json"
BOX, DRAW, SAVE = 0x718084, 0x5C2034, 0x3E6434
UID = 0x1255337712345678
RUBY, ORE = 1214, 318
# Map release modules after the replay heap. The old area below StrictGame's
# stack at 0x07000000 only held eight NROs when using four MiB per module.
HEAP_START, HEAP_END = 0x9000000, 0x19000000
MODULE_STRIDE = 0x400000


def unpack(data):
    return json.loads(
        subprocess.run(
            ["zstd", "-qd", "-c"], input=data, capture_output=True, check=True
        ).stdout
    )


class Replay(StrictGame):
    grid_hooks = StrictGame.grid_hooks | {
        DRAW,
        0x714B20,
        0x714BE4,
        0x714D00,
        0x146560,
        0x146CB8,
        0x5490FC,
        0x27697C,
        0x713CC4,
        0x672B98,
        0x672DAC,
        0x67443C,
        0x674794,
        0x66E3AC,
        0x6E7C3C,
        0x6F02FC,
        0xDEE34,
        0x13F03C,
        0x127070,
        0xF4724,
        0xDB028,
        0xDB7E0,
        0xDB88C,
        0xDB900,
        0xDB984,
        0xDBA5C,
        0xDE1C0,
        0xDE21C,
        0xDE16C,
        0xDD4C4,
        0x29CDFC,
        0x27C7EC,
        0x307F18,
        0xE1FE4,
        0x26FD90,
        0x26E600,
        0x275A68,
        0x27A858,
        0x2A2560,
        0x17885C,
        0x170968,
        0x9D6F8,
        0x2F0670,
        0x2AD288,
    }
    inline_hooks = StrictGame.inline_hooks | grid_hooks

    def __init__(
        self, image, order, files=None, *, fixtures=True, weapons=True, before_select=None, mouse=None
    ):
        super().__init__(image)
        # The monotonic test heap retains the decoded packs, binding temporaries
        # and every Zstd workspace even after the NRO has freed them.
        self.cpu.mem_map(HEAP_START, HEAP_END - HEAP_START)
        self.next = HEAP_START
        self.files.update(files or {})
        # The packaged weapons.ntc also contains the entire G-rank tree.
        # Keep the small menu fixtures and the shared tuning recipes separate.
        prefix = "app:/nativeNX/equipment-newtype/"
        if "plugin" in order:
            if fixtures:
                self.romfs[prefix + "base.ntc"] = compile_pack(FIXTURES / "base.yaml")
                self.romfs[prefix + "weapons.ntc"] = compile_pack(CONTENT / "weapons.yaml")
            else:
                packs = ("base", "skills", "weapons", "armor") if weapons else ("base", "skills")
                for name in packs:
                    path = NX / "equipment-newtype" / f"{name}.ntc"
                    self.romfs[prefix + path.name] = path.read_bytes()
        self.rom_root = (
            Path(os.environ.get("MHGU_ROMFS", ROOT / "game_resources/mhgu"))
            / "nativeNX"
        )
        sheet = "eng/GUI/99_texture/HD_cmn_icon_GSM_NOMIP.tex"
        self.romfs["app:/nativeNX/" + sheet] = (self.rom_root / sheet).read_bytes()
        install_fake_heap(self)
        self.owner, self.panel, sub = self.alloc(4096), self.alloc(512), self.alloc(512)
        self.put(self.panel + 84, self.owner + 300)
        self.put(self.panel + 180, sub)
        cursor_table, get_cursor = self.alloc(112), self.alloc(4)
        position, state = self.alloc(4), self.alloc(4)
        self.put(sub, cursor_table)
        self.put(cursor_table + 100, get_cursor)
        self.stub(get_cursor, lambda *_: self.owner + 336)
        self.put(self.owner + 300, cursor_table)
        self.put(self.owner + 336, cursor_table)
        self.put(cursor_table + 28, state)
        self.put(cursor_table + 56, position)
        self.put(cursor_table + 52, position)
        size = self.alloc(4)
        self.put(cursor_table + 44, size)
        self.stub(size, lambda cursor, *_: self.cpu.mem_read(cursor + 14, 1)[0])
        self.stub(state, lambda cursor, *_: self.get(cursor + 4))
        self.stub(position, lambda cursor, *_: self.cpu.mem_read(cursor + 13, 1)[0])
        self.box, self.manager, self.guild = (
            self.alloc(0x50000),
            self.alloc(50000),
            self.alloc(6500),
        )
        self.pad, self.scene, self.net = (
            self.alloc(28000),
            self.alloc(5000),
            self.alloc(4096),
        )
        for addr, ptr in [
            (0x1856FE8, self.box),
            (0x1885B58, self.manager),
            (0x1857668, self.guild),
            (0x188C670, self.pad),
            (0x188CA48, self.scene),
            (0x18843F0, self.net),
            (0x1856B18, self.alloc(512)),
        ]:
            self.put(addr, ptr)
        self.put(self.scene + 28, 2)
        self.put(self.scene + 76, 1)
        self.put(MANAGER + 40, self.alloc(64))
        self.classic = self.manager + 124
        self.actor = self.alloc(50000)
        self.put(self.actor + 5060, self.classic)
        self.put(self.actor + 5064, 1)
        self.put(self.manager + 28, self.actor)
        self.put(self.classic + 1292, self.actor)
        self.put(self.classic + 396, self.alloc(1032))
        for i in range(7):
            self.put(
                self.classic + 28 + 44 * i,
                (7 | 27 << 16) if i == 0 else (i | (446 if i < 6 else 0) << 16),
            )
        self.stock_skills(self.get(self.classic + 396))
        self.labels = {}
        self.weapon_tables()
        self.native_calls = 0
        self.cpu.hook_del(self.traps.pop(0x65CB3C))
        self.stub(0x65CB3C, lambda *_: self.panel)
        setup_menu(
            self, sub, os.environ.get("MHGU_ROMFS", ROOT / "game_resources/mhgu")
        )
        self.focus = 0
        self.stub(0x54F260, lambda *_: 0)
        self.stub(0x4EEB78, lambda *_: 0)
        self.stub(0x55C4D4, lambda *_: 0)
        self.stub(0xB84114, lambda *_: 0)
        self.stub(0xDDD48, lambda *_: 0)
        self.setup_resources()
        self.modules = {}
        # Counting every instruction in Unicorn dominates the two full-catalog
        # passes. Bound those by elapsed time, keeping normal limits for gameplay.
        full = "plugin" in order and not fixtures and (weapons or "tarnished" in order)
        start = self.cpu.emu_start
        if full:
            self.cpu.emu_start = partial(start, timeout=120_000_000)
        for i, name in enumerate(order):
            nro = {"sdk": SDK_NRO, "plugin": PLUGIN}.get(name)
            if nro is None:
                nro = (
                    ROOT
                    / "plugins"
                    / name
                    / "dist"
                    / name
                    / "romfs/nativeNX/plugins"
                    / (name.replace("-", "_") + ".nro")
                )
                native = nro.parents[1]
                for path in native.glob("GUI/*/icon.tex"):
                    self.romfs[
                        "app:/nativeNX/" + path.relative_to(native).as_posix()
                    ] = path.read_bytes()
            style_hook = None
            if name == "great-sword-extreme" and "sdk" in self.modules:
                bind = self.get(find_service(self, b"mhgu::StyleRegistryV4", b"SRG4"))

                def capture(cpu, *_):
                    self.great_sword_style = cpu.reg_read(arm.UC_ARM_REG_R0)

                style_hook = self.cpu.hook_add(UC_HOOK_CODE, capture, begin=bind, end=bind)
            self.modules[name] = base = HEAP_END + i * MODULE_STRIDE
            if name == "plugin":
                self.ui = Overlay(self)
                if mouse:
                    self.ui.host.update(mouse.imports(self))
                ex = self.load(nro, base, self.ui.host)
                self.ui.init = ex["forge_onImGuiInit"]
                self.ui.render = ex["forge_onImGuiFreeRender"]
                self.draw_ui = self.ui.draw
            else:
                ex = self.load(nro, base)
            for call in ("forge_onLoad", "forge_onInit"):
                self.run(ex[call], MANAGER, count=0 if full else 60_000_000)
            if style_hook is not None:
                self.cpu.hook_del(style_hook)
        pc = self.trampolines[BOX]
        self.cpu.hook_add(UC_HOOK_CODE, self.native, begin=pc, end=pc)
        # Native DEE34 reads real weapon vtables and populates the class data.
        # Only supply stock skills, armour and unconnected character systems.
        self.stub(0xDF824, lambda stats, *_: self.stock_skills(self.get(stats + 392)))
        for addr in (0xDBE74, 0xDBF78, 0x28813C, 0x500818):
            self.stub(addr, lambda *_: 0)
        self.stub(0x26E50C, lambda *_: 0)
        if fixtures and "plugin" in order:
            service = find_service(self, b"equipment-newtype::RegistryV1", b"NTE1")
            for data in fixture_packs(order, weapons):
                ptr = self.alloc(len(data))
                self.cpu.mem_write(ptr, data)
                assert self.run(self.get(service + 4), ptr, len(data), count=60000000), self.logs
        if before_select:
            before_select(self)
        self.select(count=0 if full else 100_000_000)
        self.cpu.emu_start = start
        self.open_menu()

    def open_menu(self):
        self.run(0x714B20, self.owner)
        self.cpu.mem_write(self.owner + 336 + 32, b"\0")  # Cursor sound off.
        assert self.get(self.owner + 88) == 1 and self.get(self.panel + 156) == 3

    def alloc(self, n, *args):
        if self.next < HEAP_START:
            return super().alloc(n, *args)
        ptr = self.next
        self.next += (max(1, n) + 15) & ~15
        assert self.next < HEAP_END
        self.allocs[ptr] = n
        return ptr

    def native(self, *_):
        self.native_calls += 1

    def stock_skills(self, table):
        for i, skill in enumerate([30, 146]):
            self.cpu.mem_write(table + 928 + 2 * i, struct.pack("<H", skill))
            self.put(table + 988 + 4 * (skill // 32), 1 << (skill % 32))

    def weapon_tables(self):
        self.tables = self.get(0x1856B18)

        def table(offset, count, stride):
            obj = self.alloc(128)
            data = self.alloc(count * stride)
            self.put(self.tables + offset, obj)
            self.put(obj + 100, count)
            self.put(obj + 108, data)
            return data

        # GU D75FC expands ASD rarity at +103 into the series' +115.
        raw = (self.rom_root / "table/armorSeriesData.asd").read_bytes()
        series = table(60, 152, 140)
        for part, ctor in enumerate((0xCF8B4, 0xCFB60, 0xCFD4C, 0xCFF38, 0xD0124)):
            armors = self.alloc(8 * 152)
            self.put(self.tables + 32 + 4 * part, armors)
            for index in (1, 3, 127, 128, 150, 151):
                record = armors + index * 8
                row = series + index * 140
                self.run(ctor, record)
                self.put(record + 4, row)
                src = 8 + index * 127
                self.cpu.mem_write(row + 10, raw[src + 6:src + 11])
                self.cpu.mem_write(row + 18, raw[src + 13:src + 15])
                self.cpu.mem_write(row + 115, raw[src + 103:src + 104])
        source = (ROOT / "plugins/mhgu-sdk-runtime/src/equipment/tables.rs").read_text()
        layout = re.findall(
            r"WeaponTableDesc \{\s*kind: (\d+),\s*s_equip_slot: (\d+),[\s\S]*?base_fns: TableFns \{ stride: (\d+),[^}]*?ctor: (\w+)",
            source,
        )
        assert len(layout) == 14
        for kind, slot, stride, ctor in layout:
            kind, slot, stride = map(int, (kind, slot, stride))
            base = (
                self.rom_root / f"table/weapon{kind:02}BaseData.w{kind:02}d"
            ).read_bytes()
            count = struct.unpack_from("<I", base, 4)[0]
            size = (len(base) - 8) // count
            data = table(80 + 4 * slot, count, stride)
            for index in range(1, count):
                record = data + index * stride
                self.run(int(ctor, 16), record)
                self.put(record + 4, index)
                self.put(record + 8, index + 100 * kind)
                self.cpu.mem_write(record + 15, bytes([base[8 + index * size + 11]]))
                # Deliberately put unrelated ability bits on the referenced model.
                off = 24 if kind in (4, 6) else 26
                self.cpu.mem_write(record + off, bytes([1, 3]))
        self.blade = self.get(self.tables + 80)
        # GU wrappers supply the vtable prefix. Use the original indices and field
        # order from the player's local tables, without copying them into the repo.
        for offset, name, stride in [
            (252, "kireajiData", 20),
            (256, "rapidshotData", 8),
            (264, "squatshotData", 8),
            (452, "fueMusicData", 8),
            (456, "fueMusicInfData", 16),
            (460, "fueMusicScData", 12),
            (268, "insectData", 56),
            (272, "insectLevel", 16),
            (276, "insectParam", 16),
        ]:
            raw = next(
                (
                    Path(os.environ.get("MHGU_ROMFS", ROOT / "game_resources/mhgu"))
                    / "nativeNX/table"
                ).glob(name + ".*")
            ).read_bytes()
            count = struct.unpack_from("<I", raw, 4)[0]
            width = (len(raw) - 8) // count
            data = table(offset, count, stride)
            for i in range(count):
                row = raw[8 + i * width : 8 + (i + 1) * width]
                record = data + i * stride
                if name == "insectData":
                    # ED7D8 moves the leading message index to +52, aligns
                    # the second word and separates the four pairs of u16.
                    assert width == 47
                    self.cpu.mem_write(record + 52, row[:4])
                    self.cpu.mem_write(record + 4, row[4:9])
                    self.cpu.mem_write(record + 12, row[9:31])
                    for j in range(4):
                        pair = row[31 + 4 * j : 35 + 4 * j]
                        self.cpu.mem_write(record + 34 + 2 * j, pair[:2])
                        self.cpu.mem_write(record + 42 + 2 * j, pair[2:])
                else:
                    self.cpu.mem_write(record + 4, row)
        self.kire = self.get(self.get(self.tables + 252) + 108)

    def setup_resources(self):
        self.put(PLAYER + 36, 5000)
        self.chest, self.pouch = self.alloc(50000), self.alloc(512)
        table, items, records = self.alloc(4096), self.alloc(128), self.alloc(56 * 2991)
        for addr, ptr in [
            (0x1858438, self.chest),
            (0x18584B8, self.pouch),
            (0x18583A8, table),
            (table + 28, items),
            (items + 100, 2991),
            (items + 108, records),
        ]:
            self.put(addr, ptr)
        for index, (ident, qty) in enumerate([(RUBY, 10), (ORE, 70), (9, 10)]):
            self.cpu.mem_write(records + 56 * ident + 14, b"\x63")
            self.put(self.chest + 26 + 4 * index, ident | qty << 16)
        for addr in (0x1943A4, 0x1943D4, 0x3F8634, 0x3F8678):
            self.stub(addr, lambda *_: 0)

    def equip_file(
        self, name, *, look=None, modifiers=None, sockets=None, extra=(), armor=(), style=0, arts=(), sp=0
    ):
        weapon = dict(id=1, equipment=name, modifiers=modifiers or {})
        if sockets:
            weapon["sockets"] = sockets
        if look:
            weapon["weapon_appearance"] = look
        data = dict(
            version=2,
            character_id=UID,
            generation=1,
            preferred_system="newtype",
            equipped=dict(armor, weapon=1),
            style=style,
            arts=arts,
            sp=sp,
            armor_appearances={},
            instances=[weapon, *extra],
            next_id=2 + len(extra),
            decorations={},
            loadouts=[],
            plugin_data={},
        )
        self.files[FILE] = subprocess.run(
            ["zstd", "-q", "-c", "--check"],
            input=json.dumps(data).encode(),
            capture_output=True,
            check=True,
        ).stdout
        self.select()
        eq = self.get(self.actor + 5060)
        assert eq != self.classic and self.snapshot()[1] == 1, (name, self.logs[-4:])
        return eq

    def select(self, identity=UID, *, count=100_000_000):
        self.cpu.mem_write(self.guild + 2256, struct.pack("<Q", identity))
        self.put(MANAGER + 56, 1)
        self.put(MANAGER + 60, 14)
        self.put(MANAGER + 64, 0)
        self.run(self.hooks[SAVE], MANAGER, count=count)

    def save(self, success=True):
        self.write_success = success
        self.put(MANAGER + 56, 2)
        self.put(MANAGER + 60, 20)
        for _ in range(2):
            self.run(self.hooks[SAVE], MANAGER, count=140000000)

    def press(self, key):
        self.put(self.pad + 27644, key)
        self.run(BOX, self.owner, count=45000000)
        return redraw(self)

    def check(self, buttons, expected):
        lines = step(self, *buttons)
        assert any(expected in line for line in lines), (
            buttons,
            expected,
            lines,
            self.logs[-4:],
        )
        return lines

    def snapshot(self):
        service = find_service(self, b"equipment-newtype::RegistryV1", b"NTE1")
        data = self.alloc(96)
        assert self.run(self.get(service + 8), data, 96), self.logs
        return struct.unpack("<IIQ7Qiii", bytes(self.cpu.mem_read(data, 84)))

    def ordnance_params(self, actor):
        service = find_service(self, b"mhgu::EquipmentOrdnanceV1", b"EOR1")
        out = self.alloc(8)
        self.run(self.get(service), out, actor)
        return tuple(self.cpu.mem_read(out, 5))

    def skill(self, equipment, id):
        return self.run(0xE0DA0, equipment + 4, id)

    def ruby(self):
        return self.run(0x54FE8C, RUBY)


def verify(image):
    stock = Replay(image, ["sdk"])
    assert len(stock.press(X)) == 6 and not stock.attachments
    assert stock.native_calls == 1 and not {
        DRAW,
        0x714B20,
        0x714BE4,
        0x714D00,
        0x13F03C,
        0x127070,
        0x1772A0,
    }.intersection(stock.hooks)
    assert FILE not in stock.files
    print("SDK alone: unmodified equipment menu")
    for order in (["sdk", "plugin"], ["plugin", "sdk"]):
        g = Replay(image, order)
        start_ui(g)
        assert DRAW in g.hooks and 0x1772A0 not in g.hooks, g.logs
        assert g.snapshot()[1] == 0
        classic = bytes(g.cpu.mem_read(g.classic + 8, 324))
        assert all(g.skill(g.classic, i) for i in [30, 146])
        g.check([X], "切换装备系统")
        g.check([DOWN, A], "领取初始装备")
        g.press(B)
        assert g.snapshot()[1] == 0 and FILE not in g.files
        rows = g.get(g.blade + 100)
        g.put(g.blade + 100, 1)
        g.check([A, A], "模型")
        g.put(g.blade + 100, rows)
        assert g.snapshot()[1] == 0
        g.check([B, A, A], "更换装备")
        assert g.snapshot()[1] == 1 and g.snapshot()[-3:] == (60, 10, 0), g.snapshot()
        eq = g.get(g.actor + 5060)
        assert eq != g.classic and g.half(eq + 336) == 60
        assert not any(g.skill(eq, i) for i in [30, 146])
        assert bytes(g.cpu.mem_read(g.classic + 8, 324)) == classic
        g.check([L], "切换装备系统")
        assert any("恢复 Classic" in text for text in choose(g, "Classic"))
        assert not step(g, A)
        assert g.snapshot()[1] == 0 and g.get(g.actor + 5060) == g.classic
        assert all(g.skill(g.classic, i) for i in [30, 146])
        print(
            "Both switches, private cEquip, cancel, model rejection and skill isolation:",
            order,
        )
    return g


def verify_free_crafting(image):
    from panel_cases import install_localized_tables
    from smithy_scene import check_icon, check_offer

    # Click the actual Forge checkbox, including when GU has no pad input.
    class Workshop(Replay):
        def load(self, path, base, host=None):
            if path != PLUGIN:
                return super().load(path, base, host)

            def click(label, ptr, *_):
                assert self.string(label) == "Free crafting"
                self.cpu.mem_write(ptr, bytes([self.cpu.mem_read(ptr, 1)[0] ^ 1]))
                return 1

            host.update(
                igTreeNodeEx_Str=lambda label, *_: int(self.string(label) == "Newtype"),
                igTreePop=lambda *_: 0,
                igCheckbox=click,
            )
            exports = super().load(path, base, host)
            self.settings = exports["forge_onImGuiRender"]
            return exports

        def toggle(self):
            self.run(self.settings)
            return step(self, 0)

    g = Workshop(image, ["plugin", "sdk"])
    install_localized_tables(g)
    start_ui(g)
    g.equip_file("starter_blade")
    step(g, 0, L, L)
    g.put(PLAYER + 36, 0)
    g.put(g.chest + 26, RUBY)
    g.put(g.chest + 30, ORE)
    choose(g, "生产防具")
    paid = step(g, RIGHT)
    assert {"300 z", "0 / 2", "金钱或素材不足"} <= set(paid)
    check_icon(g, 250, 176, 46, dark=True)
    free = g.toggle()
    assert "生产" in free and "所需素材" not in free and "300 z" not in free
    check_icon(g, 250, 176, 46, dark=False)
    assert "确认" in step(g, A)
    assert g.toggle() == paid  # The free confirmation must no longer be valid.
    assert "操作未完成" in step(g, A)
    assert g.toggle() == free
    assert "是否立即穿戴？" in step(g, A, A)
    assert "是否立即穿戴？" in g.toggle()  # Already delivered.
    step(g, B)
    g.toggle()
    step(g, B)
    choose(g, "防具强化", "身体")
    assert "强化  Lv.2 → 3" in step(g, A, A)
    step(g, B, B)
    choose(g, "装备客制", "身体")
    assert "已客制" in step(g, A, A, A)
    step(g, B, B, B)
    choose(g, "生产护石")
    missing = step(g, RIGHT)
    assert "A" not in missing and step(g, A) == missing
    assert "是否立即穿戴？" in step(g, Y, A, A)
    assert "派生  攻击护石Ⅰ #03" in step(g, B, Y)
    step(g, A, A, B)
    choose(g, "生产武器", "大剑")
    assert "是否立即穿戴？" in step(g, A, A)
    step(g, B, B, B)
    choose(g, "生产装饰品")
    check_offer(g, "攻击珠", right=False, dark=False, jewel_level=1)
    assert "空闲 1  ·  已镶 0" in step(g, A, A)
    assert (g.get(PLAYER + 36), g.ruby(), g.half(g.chest + 32)) == (0, 0, 0)
    g.save()
    state = unpack(g.files[FILE])
    _, chest, charm, sword = state["instances"]
    assert chest["armor_level"] == 2 and chest["modifiers"]
    assert charm["equipment"] == "attack_charm_ii"
    assert sword["equipment"] == "rathalos_great_sword"
    assert state["version"] == 2 and state["decorations"] == {"attack": 1}

    # Sale income still uses the catalog. Turning off restores the normal debit.
    assert "出售装饰品" in step(g, B, L, A)
    step(g, A, R)
    assert g.get(PLAYER + 36) == 20
    choose(g, "生产装饰品")
    assert "100 z" in g.toggle()
    check_offer(g, "攻击珠", right=False, dark=True, jewel_level=1)
    g.put(PLAYER + 36, 300)
    g.put(g.chest + 30, ORE | 2 << 16)
    step(g, A, A)
    assert (g.get(PLAYER + 36), g.half(g.chest + 32)) == (200, 1)
    print("Forge checkbox, zero stock, recipe targets, live repricing, sales and normal debit passed")


def verify_trade_save(image, g):
    from panel_cases import install_localized_tables

    install_localized_tables(g)
    assert g.ruby() == 10
    assert g.run(0x54FF80, RUBY, 3) == 0 and g.ruby() == 7
    g.check([X, DOWN, A, A], "更换装备")
    step(g, L, L)
    choose(g, "生产防具")
    offer = step(g, RIGHT, A)
    assert "火龙胸甲α" in offer
    assert any("红玉" in row for row in offer), offer
    g.press(B)
    assert g.ruby() == 7 and g.get(PLAYER + 36) == 5000
    g.press(A)
    g.put(g.chest + 26, RUBY | 1 << 16)
    g.check([A], "素材不足")
    assert g.get(PLAYER + 36) == 5000 and g.ruby() == 1
    g.put(g.chest + 26, RUBY | 7 << 16)
    g.check([B, A, A], "是否立即穿戴？")
    assert "火龙胸甲α #07" in g.draw_ui()
    assert "是否立即穿戴？" not in step(g, B) and g.snapshot()[5] == 3
    assert g.ruby() == 5 and g.get(PLAYER + 36) == 4700
    g.check([B, R, R, DOWN, DOWN, RIGHT], "初始胸甲")
    assert "装备详情" in choose(g, "#07")
    assert g.snapshot()[5] == 7 and g.snapshot()[-2] == 68, g.snapshot()
    g.check([L], "切换装备系统")
    choose(g, "Classic")
    assert not step(g, A)
    assert g.snapshot()[1] == 0 and g.ruby() == 5
    g.save(False)
    assert FILE not in g.files and FILE + ".tmp" not in g.files
    g.defer_creates = True
    g.save()
    assert FILE in g.files, (g.files.keys(), g.logs[-5:])
    file = unpack(g.files[FILE])
    assert (file["preferred_system"], file["generation"], file["character_id"]) == (
        "classic",
        1,
        UID,
    )
    assert file["version"] == 2
    assert all("level" not in item for item in file["instances"])
    assert [i["id"] for i in file["instances"] if "armor_level" in i] == list(range(2, 8))
    assert file["equipped"]["chest"] == 7 and len(file["instances"]) == 7
    assert FILE + ".tmp" not in g.files and FILE + ".bak" not in g.files
    assert "newtype" not in g.files.get(SDK_FILE, b"").decode()
    print(
        "Real GU recipe debit 10 -> 7 -> 5, live inventory recheck, canceled and failed saves, zstd decode"
    )
    h = Replay(image, ["sdk", "plugin"], g.files)
    start_ui(h)
    assert h.snapshot()[1] == 0, h.logs[-4:]
    h.check([X, DOWN, A, A], "更换装备")
    assert h.snapshot()[5] == 7 and h.snapshot()[-2] == 68
    h.save()
    assert unpack(h.files[FILE])["preferred_system"] == "newtype"
    assert (
        unpack(h.files[FILE])["generation"] == 2
        and h.files[FILE + ".bak"] == g.files[FILE]
    )
    saved = dict(h.files)
    h.save()
    assert h.files == saved
    h.select(UID + 1)
    assert h.get(h.actor + 5060) == h.classic
    h.check([X], "无法读取")
    h.save()
    assert h.files[FILE] == saved[FILE]
    h.select()
    assert h.snapshot()[5] == 7, h.logs
    print(
        "Classic preference, Newtype restoration, clean save skip, backup, reused slot isolation"
    )
    return saved


def verify_interruptions(image, files):
    g = Replay(image, ["sdk", "plugin"], files)
    start_ui(g)
    g.check([0, L], "切换装备系统")
    choose(g, "Classic")
    assert not step(g, A)
    g.save(False)
    assert g.files == files
    # Replacing an existing backup must leave the main file intact if
    # retiring the old backup fails. The same batch can still be retried.
    g.fs_failures["delete"] = 0xE02
    g.save()
    staged = g.files[FILE + ".tmp"]
    assert g.files == {**files, FILE + ".tmp": staged}
    assert unpack(staged)["generation"] == 3
    g.fs_failures[("rename", FILE + ".tmp")] = 0x402
    g.save()
    assert FILE not in g.files and g.files[FILE + ".bak"] == files[FILE]
    assert g.files[FILE + ".tmp"] == staged
    g.check([X], "请再次正常保存")
    g.press(B)
    for damaged in [g.files, {**files, FILE: files[FILE][:-1]}]:
        h = Replay(image, ["sdk", "plugin"], damaged)
        start_ui(h)
        h.check([X], "无法读取")
        h.save()
        assert h.files == damaged
    g.save(False)
    assert g.files[FILE + ".tmp"] == staged
    g.save()
    assert g.files[FILE] == staged and g.files[FILE + ".bak"] == files[FILE]
    assert FILE + ".tmp" not in g.files
    g.check([X], "切换装备系统")
    h = Replay(image, ["sdk"], files)
    h.press(X)
    h.save()
    assert h.files == files
    print(
        "Rename failure, aborted retry, same generation, truncated input and disabled plugin"
    )


def verify_menu(image):
    g = Replay(image, ["sdk", "plugin"])
    start_ui(g)
    stock = ["选择装备", "选择护石", "穿脱装饰品", "猎虫交换", "替换", "出售装备"]
    entry = "切换装备系统"

    def visible():
        return g.get(g.nodes[32] + 84) & 3 == 3

    def number(node, offset):
        return struct.unpack("<f", g.cpu.mem_read(g.nodes[node] + offset, 4))[0]

    def focus(text):
        assert g.labels[g.focus] == "> " + text, (g.focus, g.labels)
        assert [i for i in g.labels if g.labels[i].startswith("> ")] == [g.focus]
        assert g.colors[g.focus] == GOLD

    def highlighted(label):
        assert any(
            r[0] == "text" and r[1] == 0xFFA0FFF5 and r[-1] == label
            for r in g.ui.commands
        ), (label, g.draw_ui())

    # First frame before any input. The seventh row belongs to the same
    # submenu, and the original six actions still occupy their own rows.
    assert redraw(g) == stock + [entry], g.labels
    assert visible() and g.focus == ROWS[0]
    assert g.attachments == [(g.nodes[17], g.nodes[32])]
    assert [number(i, 148) for i in (*ROWS, 32)] == [-5, 31, 67, 103, 139, 175, 211]
    assert g.get(g.sub + 100) == 7 and g.half(g.owner + 356) == 7
    height = number(16, 164)
    g.press(UP)
    focus(entry)
    assert g.press(DOWN) == stock + [entry] and g.focus == ROWS[0]
    # Run the original 718084 dispatch and 720F28 return on each stock
    # action, stopping at the individual submenu handlers (no transactions).
    calls = []
    g.stub(0x65CBA0, lambda *_: g.panel)
    g.stub(0x65CBC4, lambda *_: 0)
    g.stub(0x65CC0C, lambda *_: 0)
    dispatch = (
        (0x71F108, 0x7201CC),
        (0x71F4B8, 0x720FF8),
        (0x71F82C, 0x721A30),
        (0x71FA60, 0x723EA0),
        (0x71FCEC, 0x724C7C),
        (0x71FF44, 0x7254AC),
    )
    for i, (start, update) in enumerate(dispatch):
        g.stub(start, lambda *_, action=i: calls.append(action))
        g.stub(update, lambda *_: 0)
        if i:
            assert g.press(DOWN) == stock + [entry]
        assert g.get(g.owner + 132) == i and g.focus == ROWS[i]
        g.press(A)
        assert g.get(g.owner + 88) == 2 and calls == list(range(i + 1))
        assert not visible()
        assert g.press(B) == stock + [entry] and g.focus == ROWS[i]
        assert visible() and g.get(g.owner + 88) == 1
    # Key repeat may select, but must never immediately activate the entry.
    g.put(g.pad + 27700, DOWN)
    g.press(0)
    g.put(g.pad + 27700, 0)
    focus(entry)
    assert g.get(g.owner + 132) == 6
    before = g.native_calls
    g.check([A], "Classic")
    assert not visible() and g.get(g.sub + 100) == 6
    assert number(16, 164) < height and g.native_calls == before
    highlighted("Classic")
    guide = step(g, Y)
    shortcut_help = "装备组合、风格与狩技入口直接打开当前系统的对应页面"
    assert shortcut_help in guide
    assert {"操作说明", "贝鲁纳赠装", "生产武器", "生产护石", "队友装备"} <= set(guide)
    assert "不兼容的客制自动撤销，装不下的珠子退回库存" in guide
    assert step(g, L, R, DOWN, A) == guide and g.snapshot()[1] == 0
    assert "切换装备系统" in step(g, B)
    highlighted("Classic")
    g.press(B)
    focus(entry)
    assert visible() and number(16, 164) == height
    g.press(B)
    assert not visible() and g.get(g.owner + 88) == 0
    assert g.get(g.sub + 100) == 6 and g.half(g.owner + 356) == 6
    g.open_menu()
    assert redraw(g) == stock + [entry] and len(g.attachments) == 1
    g.press(DOWN)
    g.press(X)
    g.press(B)
    assert g.focus == ROWS[1] and g.get(g.owner + 132) == 1
    g.check([UP, UP, A, DOWN], "Newtype")
    highlighted("Newtype")
    g.check([A], "领取初始装备")
    highlighted("确认")
    step(g, DOWN)
    highlighted("取消")
    step(g, A)
    assert g.snapshot()[1] == 0 and FILE not in g.files
    g.check([A, A], "装备详情")
    highlighted("初始大剑 #01")
    g.check([UP], "护石")
    g.check([DOWN, L, Y], shortcut_help)
    g.check([Y, A], "恢复 Classic")
    assert not step(g, A)
    focus(entry)
    assert visible() and g.snapshot()[1] == 0
    assert g.get(g.layout + 648) == 1 and g.get(g.actor + 5060) == g.classic
    print(
        "Seven visible actions, six original GU actions and return paths, one reusable label at y=211, native cursor, gold marker, Forge focus, back and confirm"
    )


def verify_scenes(image):
    g = Replay(image, ["sdk", "plugin"])
    start_ui(g)
    for _ in range(5):
        g.press(DOWN)
    assert g.get(g.owner + 132) == 5 and g.native_calls == 5
    assert any("切换装备系统" in text for text in g.press(DOWN))
    assert g.focus == 32 and g.get(g.owner + 132) == 6
    g.check([A, DOWN, A], "领取初始装备")
    g.cpu.mem_write(g.net + 1598, b"\x01")
    # Online without a hub is not an editable scene. Joining the hub
    # invalidates the old confirmation, even if A was pressed in transition.
    g.check([A], "暂时无法切换")
    g.put(g.scene + 76, 7)
    g.check([A], "切换装备系统")
    assert g.snapshot()[1] == 0
    g.check([DOWN, A], "领取初始装备")
    g.put(QUEST + 164, g.alloc(300))
    g.check([A], "请先取消出发准备")
    g.press(B)
    assert g.snapshot()[1] == 0
    g.save()
    assert FILE not in g.files
    g.put(QUEST + 164, 0)
    g.check([X, DOWN, A], "领取初始装备")
    g.cpu.mem_write(g.net + 1598, b"\0")
    g.check([A], "切换装备系统")
    assert g.snapshot()[1] == 0
    g.check([DOWN, A], "领取初始装备")
    g.cpu.mem_write(g.net + 1598, b"\1")
    g.check([A], "切换装备系统")
    assert g.snapshot()[1] == 0
    g.check([DOWN, A, A], "更换装备")
    assert g.snapshot()[1] == 1
    g.press(B)
    assert g.get(g.owner + 88) == 0
    print("Online hub allowed, joining, leaving and preparing invalidate open confirmations")
    eq = g.get(g.actor + 5060)
    room = g.manager + 7004
    g.run(0x26E354, room)
    g.run(0x26E600, room, g.classic)
    g.run(0x26E600, room, eq)
    g.run(0x26E600, g.classic, eq)
    assert g.half(room + 30) == g.half(g.classic + 30) == 27
    assert g.half(eq + 30) == 1
    g.stub(g.trampolines[0x27A858], lambda *_: 0)
    g.run(0x27A858, g.actor)
    g.cpu.hook_del(g.traps.pop(0x276278))  # Resume GU's live slot lookup after despawn.
    g.put(g.manager + 28, 0)
    g.put(g.actor + 5060, 0)
    sources = []
    g.stub(
        g.trampolines[0x275A68], lambda _, slot, kind, source: sources.append(source)
    )

    def source_for(source, slot=0, kind=0):
        g.run(0x275A68, g.manager, slot, kind, source)
        return sources[-1]

    desc = g.alloc(300)
    g.put(QUEST + 164, desc)
    g.put(g.scene + 28, 5)
    g.put(desc + 44, 3)
    assert source_for(g.classic) == g.classic and g.snapshot()[1] == 0
    g.save()
    assert unpack(g.files[FILE])["preferred_system"] == "newtype"
    g.put(QUEST + 164, 0)
    g.put(g.scene + 28, 2)
    assert source_for(room, kind=1) != room and g.snapshot()[1] == 1
    other = g.manager + 8380
    assert source_for(other, slot=1, kind=1) == other
    assert source_for(g.classic, slot=1) == g.classic
    for local in range(4):
        g.put(g.scene + 48, local)
        for kind in (0, 1):
            assert source_for(g.classic, slot=local, kind=kind) != g.classic
            assert g.snapshot()[1] == 1
    g.put(g.scene + 48, 0)
    g.cpu.mem_write(g.net + 1598, b"\0")
    g.put(g.manager + 40028, 1)
    assert source_for(g.classic, kind=1) == g.classic and g.snapshot()[1] == 0
    g.put(g.manager + 40028, 0)
    assert source_for(g.classic) != g.classic and g.snapshot()[1] == 1
    # If a previously available GU body disappears, the rebuilt hunter
    # must not claim an active projection or lose the saved preference.
    rows = g.get(g.blade + 100)
    g.put(g.blade + 100, 1)
    assert source_for(g.classic) == g.classic and g.snapshot()[1] == 0
    g.save()
    assert unpack(g.files[FILE])["preferred_system"] == "newtype"
    g.put(g.blade + 100, rows)
    g.select()
    assert source_for(g.classic) != g.classic and g.snapshot()[1] == 1
    print("Copy-back, arena, Prowler, remote slot and unavailable model isolation passed")


def enter_quest(g):
    # Only actor allocation and vtable setup are simulated. Keep the real 26FD90 hook,
    # cEquip copy, release and projected stat handler on the way into the quest.
    actor = g.actor
    g.stub(g.trampolines[0x27A858], lambda *_: 0)
    g.run(0x27A858, actor)
    g.put(g.manager + 28, 0)
    g.put(actor + 5064, 0)
    g.put(g.scene + 28, 5)
    desc = g.alloc(300)
    g.put(QUEST + 164, desc)
    g.put(desc + 8, 1234)
    g.put(desc + 44, 2)
    stub_hunter_factory(g, actor)
    assert g.run(0x275A68, g.manager, 0, 0, g.classic) == actor
    eq = g.get(actor + 5060)
    assert eq != g.classic
    return eq


def stub_hunter_factory(g, actor):
    # push {r4,lr}; load actor; register in slot 0; bind r3 to actor; return actor
    create = g.alloc(48)
    g.cpu.mem_write(
        create,
        struct.pack(
            "<11I",
            0xE92D4010,
            0xE59F4018,
            0xE580401C,
            0xE1A00003,
            0xE1A01004,
            0xE59FC00C,
            0xE12FFF3C,
            0xE1A00004,
            0xE8BD8010,
            actor,
            0x26FD90,
        ),
    )
    g.cpu.mem_write(g.trampolines[0x275A68], struct.pack("<II", 0xE51FF004, create))


def verify_styles(image, capture=None):
    from panel_cases import ZL, ZR

    g = Replay(image, ["sdk", "plugin"])
    # Actual GU 524040 bitfield. 1 is common, 11 is Great Sword, 23 belongs to a different weapon.
    g.put(PLAYER + 3364, (1 << 1) | (1 << 11) | (1 << 23))
    g.put(g.classic + 576, 8)
    g.cpu.mem_write(g.classic + 1241, b"\x02")
    start_ui(g)
    step(g, X, DOWN, A, A, RIGHT)
    assert "选择风格" in choose(g, "风格与狩技")
    assert "装备详情" not in g.draw_ui()
    assert "应用" in step(g, ZR, DOWN)
    assert "更换" in step(g, ZL)
    assert g.run(0x268818, g.actor) == 0
    assert "狩技 3" in step(g, ZR, A)
    lines = step(g, DOWN, A)
    assert [name for name in lines if name.startswith("#")] == ["#1", "#11"], lines
    choose(g, "#11")
    assert "设为 SP" in g.draw_ui()
    assert "取消 SP" in step(g, X)
    assert "设为 SP" in step(g, X)
    assert "SP" in step(g, X)
    step(g, DOWN, A)
    assert not any(
        c[0] == "text" and c[2] > 850 and c[-1] == "#11" for c in g.ui.commands
    )
    choose(g, "#1")
    assert "卸下" in g.draw_ui()
    assert "卸下" not in step(g, Y)
    step(g, A, A, UP, UP, A)
    assert "将卸下不兼容的狩技" in choose(g, "勇气")
    assert "强袭风格" in step(g, B, B, B)
    assert "选择风格" in step(g, A)
    eq = g.get(g.actor + 5060)
    assert g.run(0x268818, g.actor) == 1
    assert [g.run(0xE79C8, eq + 4, i) for i in range(3)] == [11, 1, 0]
    assert g.run(0xE7A6C, eq + 4, 0) == 1
    assert g.half(g.classic + 576) == 8
    g.save()
    data = unpack(g.files[FILE])
    assert (data["style"], data["arts"], data["sp"]) == (1, [11, 1, 0], 1)
    g.select()
    eq = g.get(g.actor + 5060)
    assert g.run(0x268818, g.actor) == 1
    assert g.run(0xE79C8, eq + 4, 0) == 11 and g.run(0xE7A6C, eq + 4, 0)
    step(g, 0, L, L)
    choose(g, "生产武器", "轻弩")
    assert "火龙轻弩" in step(g, RIGHT)
    preview = step(g, X)
    start = preview.index("狩猎风格")
    assert preview[start : start + 8] == [
        "狩猎风格",
        "强袭",
        "狩技 1",
        "空",
        "狩技 2",
        "#1",
        "狩技 3",
        "空",
    ], preview
    assert "SP" not in preview
    assert g.run(0xE79C8, eq + 4, 0) == 11 and g.run(0xE7A6C, eq + 4, 0)
    step(g, B, A)
    g.check([A], "是否立即穿戴？将卸下不兼容的狩技")
    assert g.snapshot()[3] == 1 and g.run(0xE79C8, eq + 4, 0) == 11
    g.check([B, B, B, R, R, A], "更换装备")
    assert "将卸下不兼容的狩技" in choose(g, "#07")
    g.press(A)
    eq = g.get(g.actor + 5060)
    assert g.run(0xE79C8, eq + 4, 1) == 1 and not g.run(0xE79C8, eq + 4, 0)
    assert not g.run(0xE7A6C, eq + 4, 0)
    g.check([L], "切换装备系统")
    choose(g, "Classic")
    assert not step(g, A)
    assert g.run(0x268818, g.actor) == 2
    assert g.run(0xE79C8, g.classic + 4, 0) == 8
    print(
        "Native styles, unlocked arts, SP, replayed save, weapon compatibility, Classic isolation"
    )
    verify_extra_styles(image, capture)


def verify_extra_styles(image, capture):
    from panel_cases import install_localized_tables
    from mouse_cases import Mouse
    from verify_style import character_save, style_descriptor

    cases = [
        ("great-sword-extreme", "starter_blade", 0, 10, "极之型大剑"),
        ("dual-blades-extreme", "iron_db", 11, 11, "极之型双剑"),
        ("long-sword-extreme", "iron_ls", 7, 12, "极之型太刀"),
        ("switch-axe-extreme", "iron_sa", 8, 13, "极之型斩斧F"),
        ("sword-shield-extreme", "iron_sns", 1, 14, "极之型单手剑"),
        ("gunlance-extreme", "iron_gl", 9, 15, "极之型铳枪"),
    ]
    g = Replay(
        image,
        ["sdk", "plugin", *(s[0] for s in cases)],
        {SDK_FILE: character_save({0: 10})},
    )
    start_ui(g)
    install_localized_tables(g, arts=True)
    reg = find_service(g, b"mhgu::StyleRegistryV4", b"SRG4")

    def selected(weapon=0):
        return g.run(g.get(reg + 4), weapon)

    assert selected() == 10
    g.put(PLAYER + 3364, 0xFFFFFFFE)
    for _, item, weapon, style, label in reversed(cases):
        g.equip_file(
            item,
            extra=[
                dict(id=2, equipment="starter_blade"),
                dict(id=3, equipment="iron_lbg"),
            ],
        )
        assert selected(weapon) == 0
        assert "公会风格" in step(g, 0, RIGHT)
        assert "选择风格" in choose(g, "风格与狩技")
        lines = step(g, A, UP)
        assert [s for s in lines if s in [entry[-1] for entry in cases]] == [
            label,
            label,
        ], lines
        assert not selected(weapon)
        if capture and weapon == 0:
            capture("hunting_extreme", g.ui.commands)
        assert "狩技 3" in step(g, A)
        assert selected(weapon) == style and not selected(2)
        assert g.cpu.mem_read(g.get(g.actor + 5060) + 1241, 1) == b"\0"
    assert "精准防御成功不耗耐力与锋利度。" in g.draw_ui()
    lines = step(g, DOWN, A, RIGHT)
    assert "拖刀斩Ⅰ" in lines, lines
    focus(g, "拖刀斩Ⅰ")
    assert "将大剑在地面上拖行，" in g.draw_ui()
    if capture:
        capture("hunting_arts", g.ui.commands)
    step(g, A, X, DOWN, A, A)
    if capture:
        capture("hunting_sp", g.ui.commands)
    # B returns to the exact weapon action, then the original part.
    assert "极之型大剑" in step(g, B)
    if capture:
        capture("hunting_weapon", g.ui.commands)
    assert "选择风格" in step(g, A)
    assert "极之型大剑" in step(g, B, B)
    assert "风格与狩技" not in step(g, DOWN, A)
    assert "更换防具" in g.draw_ui()
    step(g, B, UP, R, R, A, A)
    g.save()
    saved = unpack(g.files[FILE])
    assert (saved["style"], saved["arts"], saved["sp"]) == (10, [11, 1, 0], 1), saved
    assert saved["loadouts"][0]["outfit"]["style"] == 10
    # Retain the extra style on another instance, drop it on a different class.
    step(g, L, L, A)
    choose(g, "#02")
    assert selected() == 10
    step(g, A)
    assert "将卸下不兼容的狩技" in choose(g, "#03")
    step(g, A)
    assert selected() == 0
    g.check([R, R, A, A], "套用装备组合")
    assert selected() == 0
    step(g, A)
    assert selected() == 10
    g.save()
    original = g.files[FILE]
    # Leave Classic on Guild so it cannot supply the quest's extra style.
    g.files[SDK_FILE] = character_save({})
    g.select()
    assert selected() == 10
    # A fresh quest cEquip must dispatch to the actual registered GS controller.
    a = g.actor
    eq = enter_quest(g)
    assert selected() == 10 and eq != g.classic
    assert [g.run(0xE79C8, eq + 4, i) for i in range(3)] == [11, 1, 0]
    assert g.run(0xE7A6C, eq + 4, 0)
    vt = 0x1749A88  # uPlayerQuest00
    g.put(g.run(g.get(vt + 20)) + 16, 0x1886BB8)
    g.put(a, vt)
    g.put(a + 240, g.alloc(128))
    g.put(a + 5068, 1)
    g.put(a + 5078, 100)
    g.put(a + 5104, 1)
    g.put(a + 10068, 3)
    clock = g.alloc(128)
    g.put(0x2126764, clock)
    g.put(clock + 104, 0x40000000)
    g.put(a + 28, 0x40000000)
    g.put(a + 9478, 1)
    g.put(a + 9482, 0)
    controller = g.get(g.great_sword_style + 20)
    update = g.get(controller)
    calls = []
    g.cpu.hook_add(
        UC_HOOK_CODE,
        lambda cpu, *_: calls.append(cpu.reg_read(arm.UC_ARM_REG_R0)),
        begin=update,
        end=update,
    )
    g.stub(0x282DA8, lambda *_: 0)
    g.run(g.hooks[0x282DA8], a)
    assert calls == [a]
    g.run(0x2A2560, a, 1)
    assert selected() == 10
    # Classic stays on Guild. The projected GS must still reject its three
    # native ground attacks after the draw event.
    g.stub(0x2AB670, lambda *_: calls.append("stock"))
    for slot in (19, 0, 1):
        g.run(g.hooks[0x2AB670], a, 16, slot, 0)
    assert calls == [a]

    mouse = Mouse()
    missing = Replay(image, ["plugin", "sdk"], {FILE: original}, mouse=mouse)
    assert missing.snapshot()[1] == 0 and missing.files[FILE] == original
    assert missing.get(missing.actor + 5060) == missing.classic
    # A style ID above 255 must not alias a native style.
    g = missing
    reg = find_service(g, b"mhgu::StyleRegistryV4", b"SRG4")
    style = style_descriptor(g, 0x1201, 0, art_slots=1)
    assert not g.run(g.get(reg), style, 0, 0)
    start_ui(g)
    g.equip_file("starter_blade")
    step(g, 0, RIGHT)
    choose(g, "风格与狩技")
    mouse.x, mouse.y = 1000, 598
    assert "应用" in step(g, 0) and selected() == 0
    mouse.x, mouse.y = 176, 279
    assert "选择狩技  1" in step(g, 0) and selected() == 0
    mouse.y = 220
    assert "选择风格" in step(g, 0)
    mouse.x, mouse.y, mouse.buttons = 1000, 598, 1
    assert "狩技 2" not in step(g, 0)
    assert selected() == 0x1201
    g.save()
    assert unpack(g.files[FILE])["style"] == 0x1201
    g.select()
    assert selected() == 0x1201
    print(
        "Newtype: 6 registered styles, localized details, preset, quest GS update, missing plugin and 16-bit ID"
    )


def verify_armor(image, capture=None):
    from verify_armor_switch import armor_catalog
    from panel_cases import LEFT, RIGHT, ZL, ZR, install_keyboard

    g = Replay(image, ["sdk", "plugin"])
    raw = (g.rom_root / "table/armorSeriesData.asd").read_bytes()
    armor_catalog(g, raw, g.tables, (1, 127, 128, 150, 151))
    slots = ("head", "chest", "arms", "waist", "legs")
    alpha = [
        "rathalos_head",
        "rathalos_chest",
        "ceanataur_arms",
        "ceanataur_waist",
        "ceanataur_legs",
    ]
    beta = [key + "_beta" for key in alpha]
    inventory = ["iron_lbg", "iron_hbg", "iron_bow", *alpha, *beta]
    actual = (5, 11, 7, 13, 9)
    g.equip_file(
        "starter_blade",
        armor=zip(slots, actual),
        extra=[
            dict(id=i, equipment=k, armor_level=1) if k in alpha + beta else dict(id=i, equipment=k)
            for i, k in enumerate(inventory, 2)
        ],
    )
    start_ui(g)
    models = []
    g.stub(0x28A0E8, lambda *_: 0)
    g.stub(0x2899FC, lambda actor, slot, model, *_: models.append((slot, model)) or 1)

    body = (150, 151, 127, 128, 127)

    def check(kind, skins=(0, 0, 0, 0, 0)):
        eq = g.get(g.actor + 5060)
        assert g.half(eq + 28) == kind
        assert g.snapshot()[4:9] == actual and g.snapshot()[-2] == 235
        assert g.skill(eq, 149)
        models.clear()
        for i, (base, skin) in enumerate(zip(body, skins, strict=True), 1):
            rec = eq + 24 + 44 * i
            assert (g.half(rec + 6), g.half(rec + 8)) == (base, skin)
            assert g.run(0x13F03C, g.tables, rec) == g.run(0x13C208, g.tables, i, base)
            assert g.run(0x26EC84, eq, rec) == 0
            assert g.run(0x287454, g.actor, rec)
        expected = [
            struct.unpack_from("<H", raw, 8 + 127 * (skin or base) + 11)[0]
            for base, skin in zip(body, skins, strict=True)
        ]
        assert models == list(zip((4, 0, 1, 2, 3), expected)), models

    def swap(number):
        step(g, A)
        rows = choose(g, f"#{number:02}")
        assert "火龙 2/2" in rows and "铠裂 3/3" in rows, rows

    step(g, 0)
    if capture:
        capture("armor-mixed", g.ui.commands)
    check(7)
    for number, kind in [(2, 13), (3, 11), (4, 17)]:
        swap(number)
        check(kind)
    replies = install_keyboard(g)
    rows = step(g, R, R, R)
    assert "头部外观" in rows and "幻化组合" in rows
    assert rows.count("显示本体") == 1 and "试穿预览" not in rows
    assert "保存当前搭配" not in rows and "全部还原" not in rows
    if capture:
        capture("armor-parts", g.ui.commands)
    assert "应用" in step(g, ZR)
    assert "尚未保存组合" in step(g, ZL, UP, ZR)
    step(g, B, DOWN, A)
    focus(g, "火龙头盔β")
    assert "试穿" not in step(g, ZL)
    assert "试穿" in step(g, ZR)
    assert any(
        r[0] == "text" and r[2] > 900 and r[1] == 0xFFA0FFF5 and r[-1] == "火龙头盔β"
        for r in g.ui.commands
    )
    if capture:
        capture("armor-try", g.ui.commands)
    # Selecting applies immediately!
    step(g, A)
    check(17, (151, 0, 0, 0, 0))
    step(g, UP, ZR)
    replies.extend([("我的幻化 01", None), ("我的幻化 01", "远行")])
    choose(g, "保存当前搭配")
    assert "远行" not in g.draw_ui()
    assert "远行" in step(g, A) and not replies
    check(17, (151, 0, 0, 0, 0))
    g.save()
    state = unpack(g.files[FILE])
    assert state["armor_presets"] == [{"name": "远行", "parts": {"head": beta[0]}}]
    assert state["armor_appearances"] == {"head": beta[0]} and not state["loadouts"]
    if capture:
        capture("armor-presets", g.ui.commands)
    step(g, B, DOWN, DOWN, A)
    choose(g, "火龙胸甲α")
    check(17, (151, 150, 0, 0, 0))
    step(g, UP, UP, ZR)
    choose(g, "远行")
    if capture:
        capture("armor-actions", g.ui.commands)
    replies.append(("远行", "旅途"))
    assert "旅途" in choose(g, "修改名称") and not replies
    choose(g, "旅途", "用当前搭配覆盖")
    assert "用当前搭配覆盖" in step(g, B)
    g.save()
    assert unpack(g.files[FILE])["armor_presets"] == [
        {"name": "旅途", "parts": {"head": beta[0]}}
    ]
    choose(g, "用当前搭配覆盖")
    step(g, A, B)
    check(17, (151, 150, 0, 0, 0))
    g.save()
    parts = {"head": beta[0], "chest": alpha[1]}
    assert unpack(g.files[FILE])["armor_presets"] == [{"name": "旅途", "parts": parts}]
    g.select()
    check(17, (151, 150, 0, 0, 0))
    step(g, 0, R, R, R, X)
    check(17)
    step(g, UP, ZR)
    assert "选用幻化组合「旅途」？" in choose(g, "旅途", "选用组合")
    step(g, A)
    check(17, (151, 150, 0, 0, 0))
    step(g, L, L, L)
    swap(1)
    check(7, (151, 150, 0, 0, 0))
    step(g, R, R, R, UP, ZR)
    choose(g, "旅途", "删除组合")
    step(g, B)
    assert "旅途" in g.draw_ui()
    choose(g, "删除组合")
    assert "旅途" not in step(g, A)
    g.save()
    state = unpack(g.files[FILE])
    assert not state.get("armor_presets") and state["armor_appearances"] == parts
    g.select()
    check(7, (151, 150, 0, 0, 0))

    # Equal parts do not identify a row. Keep the second-page selection
    # through the action menu, backing out and applying immediately on select.
    state["armor_appearances"] = {}
    state["armor_presets"] = [
        {"name": f"试穿 {i}", "parts": parts} for i in range(1, 9)
    ]
    data = subprocess.run(
        ["zstd", "-q", "-c", "--check"],
        input=json.dumps(state).encode(),
        capture_output=True,
        check=True,
    ).stdout
    g = Replay(image, ["sdk", "plugin"], {FILE: data})
    start_ui(g)
    rows = step(g, 0, R, R, R, UP, ZR)
    assert "试穿 1" in rows and "试穿 8" not in rows, rows
    rows = step(g, RIGHT)
    assert "试穿 8" in rows and "试穿 1" not in rows, rows
    assert "试穿 1" in step(g, LEFT)
    assert "选用组合" in step(g, RIGHT, A)
    assert "查看组合" in step(g, B, B)
    rows = step(g, ZR, RIGHT, A, A)
    assert "选用幻化组合「试穿 8」？" in rows, rows
    rows = step(g, A)
    assert "试穿 8" in rows and "试穿 1" not in rows and "全部还原" in rows, rows
    rows = step(g, ZR)
    assert "试穿 8" in rows and "试穿 1" not in rows and "< 2/2 >" in rows, rows
    print(
        "GU armor: four weapon classes, draft, keyboard, save, rename, overwrite, apply, delete, reload and paging"
    )


def verify_socket_update(image):
    # An older chest had a second level-2 hole and a third hole. Only its
    # first jewel still fits. The two saved requests own no extra copies.
    mounted = {"1": "tenderizer", "2": "tenderizer", "3": "eye"}
    equipped = {"weapon": 1, "chest": 2}
    plans = [
        dict(name=name, outfit=dict(equipped=equipped, style=0, arts=[], sp=0),
             sockets={"2": {**mounted, "3": "eye_2"}})
        for name in ("组合甲", "组合乙")
    ]
    for preferred, order in (("newtype", ["sdk", "plugin"]), ("classic", ["plugin", "sdk"])):
        data = dict(
            version=1, character_id=UID, generation=9, preferred_system=preferred,
            equipped=equipped, next_id=4,
            instances=[
                dict(id=1, equipment="starter_blade"),
                dict(id=2, equipment="rathalos_chest", armor_level=1, sockets=mounted),
                dict(id=3, equipment="rathalos_chest", armor_level=1, sockets={"2": "guard"}),
            ],
            decorations={"eye": 2}, loadouts=plans,
        )
        old = subprocess.run(
            ["zstd", "-q", "-c", "--check"], input=json.dumps(data).encode(),
            capture_output=True, check=True,
        ).stdout
        g = Replay(image, order, {FILE: old})
        start_ui(g)
        assert g.snapshot()[1] == (preferred == "newtype"), g.logs[-5:]
        if preferred == "classic":
            g.check([X, DOWN, A], "恢复 Newtype")
            g.check([B, A, A], "更换装备")
        else:
            g.check([0], "更换装备")
        assert g.snapshot()[1] == 1 and g.snapshot()[5] == 2
        assert g.files[FILE] == old
        g.save(False)
        assert g.files[FILE] == old and FILE + ".tmp" not in g.files
        g.save()
        assert g.files[FILE + ".bak"] == old
        updated = unpack(g.files[FILE])
        assert updated["generation"] == 10 and updated["preferred_system"] == "newtype"
        assert updated["instances"][1]["sockets"] == {"1": "tenderizer"}
        assert "sockets" not in updated["instances"][2]
        assert updated["decorations"] == {"eye": 3, "tenderizer": 1, "guard": 1}
        assert updated["loadouts"] == plans and updated["equipped"] == equipped
        g.select()
        g.save()
        assert unpack(g.files[FILE]) == updated
        g.check([0, R, R], "组合甲")
        g.check([A, A], "孔位不符，将跳过 2 颗装饰品")
        step(g, B, A, A)
        g.save()
        assert unpack(g.files[FILE]) == {**updated, "generation": 11}
    print("Updated sockets: auto-restore, Classic switch, single refunds, presets and backup passed")


def verify_wardrobe(image, capture=None):
    from panel_cases import ZR, install_localized_tables

    g = Replay(image, ["plugin", "sdk"])
    if capture:
        install_localized_tables(g)
    start_ui(g)
    step(g, X, DOWN, A, A, L, L)
    choose(g, "生产防具")
    step(g, RIGHT, A, A, B, A, A, B, B)
    choose(g, "生产装饰品", "痛击珠")
    step(g, A, A, A)
    g.check([B, R, R, DOWN, DOWN, RIGHT], "更换装备")
    choose(g, "#08")
    assert g.snapshot()[5] == 8

    def workshop():
        choose(g, "装备客制", "身体", "#08")

    step(g, L, L)
    choose(g, "防具强化", "身体")
    focus(g, "#08")
    offers = g.draw_ui()
    assert "强化" in offers and "②号孔 +1" not in offers
    step(g, A, A)
    assert g.snapshot()[-2] == 70
    step(g, B, B)
    workshop()
    assert "强化" not in g.draw_ui()
    choose(g, "②号孔 +1")
    step(g, A)
    before = g.get(PLAYER + 36)
    assert {"已客制", "撤销"} <= set(g.draw_ui()) and "Y" not in g.draw_ui()
    g.check([A], "撤销客制  ②号孔 +1")
    assert g.get(PLAYER + 36) == before
    g.check([B, B, B, B, R, R, DOWN, DOWN, Y], "镶嵌")
    for keys in ((A,), (DOWN, A)):
        step(g, *keys)
        assert "镶嵌" in choose(g, "痛击珠")
    lines = step(g, B, ZR, A)
    assert "弱点特效" in lines and "Lv.3" in lines and "50%" in "".join(lines), lines
    sources = " ".join(lines)
    assert all(
        source in sources for source in ("火龙胸甲α +2", "第1孔 +1", "第2孔 +1")
    ), lines
    g.check([R, R, Y, A], "我的组合 01")
    step(g, R, DOWN, A)
    choose(g, "初始胸甲")
    eq = g.get(g.actor + 5060)
    chest = eq + 24 + 2 * 44
    assert (
        g.half(chest + 6) == 150 and g.half(chest + 8) == 1 and g.snapshot()[-2] == 70
    )
    assert g.run(0x13F03C, g.tables, chest) == g.run(0x13C208, g.tables, 2, 150)
    assert g.run(0x13F060, g.tables, chest) == g.run(0x13C208, g.tables, 2, 1)
    step(g, R, R)
    workshop()
    focus(g, "②号孔 +1")
    preview = g.draw_ui()
    assert {"撤销", "已客制", "50 z", "退还 1 颗装饰品"} <= set(preview), preview
    if capture:
        capture("armor-reset", g.ui.commands)
    assert any("退还 1 颗装饰品" in row for row in step(g, A))
    step(g, B, A, A)
    g.save()
    initial = unpack(g.files[FILE])
    one, two = initial["instances"][-2:]
    assert one["id"] == 7 and one["armor_level"] == 1 and "sockets" not in one
    assert (
        two["id"] == 8 and two["armor_level"] == 2 and two["sockets"] == {"1": "tenderizer"}
    )
    assert initial["decorations"] == {"tenderizer": 1}
    assert initial["armor_appearances"]["chest"] == "starter_chest"
    assert initial["loadouts"][0]["sockets"]["8"]["2"] == "tenderizer"
    assert g.ruby() == 6 and g.get(PLAYER + 36) == 4000
    g.select()
    g.check([0, R, R], "我的组合 01")
    g.check([A, A], "孔位不符，将跳过 1 颗装饰品")
    step(g, B, B, L, L, L, L)
    workshop()
    choose(g, "②号孔 +1")
    g.check([A, B, B, B, R, R, R, R, A], "套用组合")
    assert "套用装备组合「我的组合 01」？" in step(g, A)
    step(g, A)
    g.save()
    restored = unpack(g.files[FILE])
    assert restored["decorations"] == {} and restored["armor_appearances"] == {
        "chest": "starter_chest"
    }
    assert restored["instances"][-1]["sockets"] == {
        "1": "tenderizer",
        "2": "tenderizer",
    }
    assert restored["instances"][-2] == one
    print(
        "Two copies, upgrade, capped skill sources, appearance, single refund and preset restoration"
    )


def verify_battle(image, files=None, level=1):
    # Flow uses a real compressed save. The standalone draw replay only needs
    # the chest and the five remaining pieces below.
    files = files or {}
    data = (
        unpack(files[FILE])
        if FILE in files
        else dict(
            version=1,
            character_id=UID,
            generation=1,
            preferred_system="newtype",
            equipped={"chest": 1},
            armor_appearances={},
            next_id=2,
            instances=[dict(id=1, equipment="rathalos_chest", armor_level=1)],
            decorations={},
            loadouts=[],
            plugin_data={},
        )
    )
    for part, item in [
        ("weapon", "rathalos_great_sword"),
        ("head", "rathalos_head"),
        ("arms", "ceanataur_arms"),
        ("waist", "ceanataur_waist"),
        ("legs", "ceanataur_legs"),
    ]:
        key = data["next_id"]
        data["next_id"] += 1
        instance = {"id": key, "equipment": item}
        if part != "weapon":
            instance["armor_level"] = 1
        data["instances"].append(instance)
        data["equipped"][part] = key
        if part == "weapon":
            data["instances"][-1]["sockets"] = {
                str(i): "draw_element" for i in range(1, level)
            }
    frame = subprocess.run(
        ["zstd", "-q", "-c", "--check"],
        input=json.dumps(data).encode(),
        capture_output=True,
        check=True,
    ).stdout
    cues = []

    def register_cues(g):
        service = find_service(g, b"equipment-newtype::RegistryV1", b"NTE1")
        register = g.get(service + 12)
        for key, kind in [
            ("aura", 1),
            ("glow", 3),
            ("pattern", 3),
            ("start", 2),
            ("end", 2),
        ]:
            ptr, play, stop, desc = g.alloc(32), g.alloc(4), g.alloc(4), g.alloc(20)
            ns = "rathalos" if key == "pattern" else "draw_element"
            g.cpu.mem_write(ptr, f"{ns}:{key}\0".encode())
            g.stub(play, lambda actor, *_, key=key: cues.append((key, actor, 0)) or 33)
            g.stub(
                stop,
                lambda actor, handle, *_, key=key: cues.append((key, actor, handle)),
            )
            g.cpu.mem_write(desc, struct.pack("<5I", 20, ptr, kind, play, stop))
            assert g.run(register, desc) and g.run(register, desc)
            g.cpu.mem_write(ptr, bytes(32))

    g = Replay(
        image, ["sdk", "plugin"], {**files, FILE: frame}, before_select=register_cues
    )
    assert not cues
    assert g.snapshot()[1] == 1, g.logs
    assert g.snapshot()[-3] == 186
    actor = g.actor
    eq = enter_quest(g)
    assert g.skill(eq, 149) and g.skill(eq, 169) and not g.skill(eq, 146)
    assert g.half(eq + 336) == 186 and g.half(eq + 346) == 30
    table = g.alloc(2400)
    g.put(actor, table)
    noop = g.alloc(4)
    g.stub(noop, lambda *_: 0)
    for i in range(0, 2400, 4):
        g.put(table + i, noop)
    # E23C8 multiplies by the hunter's final floating-point rate via vtable +512.
    rate = g.alloc(4)
    g.stub(rate, lambda *_: g.cpu.reg_write(arm.UC_ARM_REG_S0, 0x3F800000))
    g.put(table + 512, rate)
    assert g.half(eq + 830) == 186, g.half(eq + 830)
    charm = g.alloc(128)
    g.put(charm, 40 | 1 << 16)
    g.run(0xE1FE4, eq + 4, 0, 0, charm, 0)
    assert g.half(eq + 830) == 192, g.half(eq + 830)
    updates = []
    g.cpu.hook_add(
        UC_HOOK_CODE,
        lambda *_: updates.append(g.half(eq + 346)),
        begin=0xE1FE4,
        end=0xE1FE4,
    )
    assert 0x1772A0 in g.hooks
    g.put(0x1772A4, 0xE7F000F0)  # Switch Forge overwrites the second instruction too.
    g.stub(0x29CEC4, lambda *_: 0)

    def tick(elapsed, hunter=actor):
        g.cpu.mem_write(hunter + 28, struct.pack("<f", elapsed))
        g.hunter_clock(hunter)

    def stance(flag):
        g.run(0x2A2560, actor, flag)
        assert g.half(eq + 346) == 30 and g.half(eq + 838) == 30

    start = [("aura", actor, 0), ("glow", actor, 0), ("start", actor, 0)]
    stop = [("aura", actor, 33), ("glow", actor, 33), ("end", actor, 0)]
    base_cues = [("pattern", actor, 0)]
    for flag in (1, 1, 0, 0):
        stance(flag)
        assert g.half(eq + 830) == 192  # the separate native buff survived
    assert not updates and cues == base_cues + start + stop, (updates, cues)
    g.run(0xE1FE4, eq + 4, 0, 0, 0, 0)
    assert g.half(eq + 830) == 186
    updates.clear()
    cues.clear()

    g.put(table + 148, g.alloc(4))
    g.originals = g.trampolines
    target, status, _, part, manager, credit = damage_target(
        g, table, native_affinity=True
    )
    zone = g.run(0xBAB60, target, 0)
    g.put(actor + 11120, 100)
    g.put(target + 46576, 57)
    g.put(part + 8, 3)
    g.put(status + 904, 0x3F800000)
    for addr in (0x27C6F8, 0x27C90C, 0x2864E0):
        g.stub(addr, lambda *_: 0)
    g.cpu.hook_del(g.traps.pop(0x173944))
    g.stub(0x173944, lambda *_: 100)
    g.stub(0x169548, lambda *_: g.cpu.reg_write(arm.UC_ARM_REG_S0, 0x3F800000))
    hit, point = g.alloc(512), g.alloc(48)

    def strike(hitzone, roll, element=0, amount=0, projectile=False, owner=actor):
        g.cpu.mem_write(zone, bytes([hitzone, 40, 40]))
        g.cpu.mem_write(hit, bytes(512))
        if projectile:
            g.put(hit + 16, 1)
            g.put(hit + 112, owner)
        else:
            g.put(hit + 12, owner)
        g.put(hit + 48, 0x20020)
        g.put(hit + 72, element)
        g.put(hit + 80, amount)
        g.put(hit + 148, 0x3F800000)
        g.put(hit + 56, g.half(eq + 830))
        g.put(hit + 144, roll << 16)
        g.cpu.mem_write(hit + 109, b"\x01")
        before = g.half(status + 1166)
        g.run(0x170968, manager, hit, target, point, point + 16, point + 32, part, 0)
        assert g.get(hit + 144) == roll << 16
        return (g.half(status + 1166) - before) & 0xFFFF

    # The GU threshold uses the real hitzone, while the damage fixture keeps physical
    # scaling at 100 for a direct comparison of the single native affinity roll.
    damage = [strike(44, 29), strike(45, 29), strike(45, 30)]
    assert damage == [186, 232, 186], (damage, credit)
    print("GU 170968 -> 17885C -> 9D6F8: nonweak / weak / roll boundary", damage)
    # GU's physical part is 186, the element hitzone in this fixture is 100.
    # Observe the combined elemental channel before the independent status roll.
    elemental = []
    g.cpu.hook_add(
        UC_HOOK_CODE,
        lambda cpu, *_: elemental.append(
            struct.unpack("<f", struct.pack("<I", cpu.reg_read(arm.UC_ARM_REG_S20)))[0]
        ),
        begin=0x1772A8,
        end=0x1772A8,
    )

    def fire(**kw):
        return strike(44, 99, 0x10, 30, **kw)

    other = g.alloc(50000)
    g.cpu.mem_write(other, bytes(g.cpu.mem_read(actor, 50000)))
    buildup = []
    accumulate = g.alloc(4)
    g.put(g.get(target) + 1036, accumulate)
    g.stub(
        accumulate,
        lambda _, index, kind, value: buildup.append(
            (kind, g.get(g.cpu.reg_read(arm.UC_ARM_REG_SP)))
        ),
    )
    assert strike(44, 99, 1, 30) == 186 and buildup[-1][1] == 30, buildup
    normal_status = buildup[-1]
    assert fire() == 216, (credit, elemental)
    baseline_crit = strike(45, 29, 0x10, 30)
    native_element = elemental[-1]
    stance(1)
    assert cues == start, cues
    boost = 30 + 3 * level
    for flag in (0x10, 0x20, 0x40, 0x80, 0x200):
        actual = strike(44, 99, flag, 30)
        assert actual == 186 + boost, (flag, actual, elemental, credit)
    assert fire(projectile=True) == 186 + boost
    assert fire(owner=other) == 216
    assert fire(owner=other, projectile=True) == 216
    tick(300, other)
    assert fire() == 186 + boost
    buildup.clear()
    assert strike(44, 99, 1, 30) == 186 and buildup[-1] == normal_status, buildup
    assert strike(44, 99) == 186
    assert strike(45, 29, 0x10, 30) > baseline_crit
    assert abs(elemental[-1] - native_element * (1 + level / 10)) < 0.001
    tick(0)
    tick(298)
    tick(1)
    stance(1)
    assert fire() == 186 + boost and cues == start, (elemental, cues)
    tick(1)
    assert fire() == 216 and cues == start + stop, (elemental, cues)
    stance(1)
    assert fire() == 216 and cues == start + stop
    stance(0)
    stance(1)
    assert fire() == 186 + boost
    tick(25)
    stance(0)
    assert fire() == 216 and cues == (start + stop) * 2
    assert not updates
    print(
        "5s Draw Element",
        level,
        "element 30 ->",
        boost,
        "-> 30, physical 186, all five elements, projectile, crit and early sheathe",
    )
    cues.clear()
    # GU 2F2BA0 tests the actual guard bit and stamina. 2AD288 writes the
    # live sharpness field. GU resolves the private level and native colour curve.
    g.put(actor + 5068, 1)
    g.put(actor + 9488, 16)
    g.put(actor + 10100, 40)
    g.put(actor + 10104, 100)
    g.put(point, 0)
    g.put(actor + 5088, 0)
    assert g.run(0x2F0670, actor, 0, point, point + 4) == 0
    strike(44, 99)
    assert g.get(actor + 10100) == 40
    # A guard does not consume the draw window. Both counter hits below
    # receive the elemental bonus, but only the first restores sharpness.
    stance(1)
    tick(60)
    g.cpu.mem_write(actor + 5088, struct.pack("<f", 150.0))
    for _ in range(2):
        assert g.run(0x2F0670, actor, 0, point, point + 4) == 1
    assert g.get(actor + 10100) == 40
    tick(120)
    assert fire() == 186 + boost
    assert g.get(actor + 10100) == 45
    tick(60)
    assert fire() == 186 + boost
    assert g.get(actor + 10100) == 45
    g.run(0x27A858, actor)
    g.run(0x2A2560, actor, 1)
    assert not updates
    assert cues == start + [("pattern", actor, 33), *stop[:2]], cues
    print(
        "Two confirmed guards, two accepted hits: one restore; teardown clears the subscription"
    )


def verify_sale_cap(image):
    cap = 9_999_999
    g = Replay(image, ["sdk", "plugin"])
    start_ui(g)
    helmets = [dict(id=i, equipment="rathalos_head", armor_level=1, sockets={"1": "attack"})
               for i in range(2, 5)]
    g.equip_file("starter_blade", extra=helmets)
    step(g, 0, R, RIGHT)
    for room in (80, 1, 0):
        g.put(PLAYER + 36, cap - room)
        step(g, A)
        rows = choose(g, "出售装备")
        assert "退还 1 颗装饰品" in rows, rows
        assert not any("上限" in text or "实收" in text or "丢失" in text for text in rows)
        if room:
            assert f"收入 +{room} z    售后余额 {cap} z" in rows, rows
        step(g, A)
        assert g.get(PLAYER + 36) == cap
    g.save()
    state = unpack(g.files[FILE])
    assert [item["id"] for item in state["instances"]] == [1]
    assert state["decorations"] == {"attack": 3}
    # Sell the returned jewels through the same wallet, then sell all at the cap.
    g.put(PLAYER + 36, cap - 1)
    rows = step(g, R, R, R, A)
    assert {"出售装饰品", "+1 z", f"{cap} z"} <= set(rows), rows
    step(g, A)
    assert g.get(PLAYER + 36) == cap
    rows = step(g, A, X)
    assert {"<   2 / 2   >", "+0 z", f"{cap} z"} <= set(rows), rows
    step(g, B)
    g.save()
    assert unpack(g.files[FILE])["decorations"] == {"attack": 2}
    step(g, A, X, A)
    g.save()
    assert g.get(PLAYER + 36) == cap and not unpack(g.files[FILE])["decorations"]
    print("Equipment and jewel sales: exact cap, partial credit, cancel and sell-all at cap passed")


def verify_unequip(image, capture=None):
    from mouse_cases import Mouse
    from panel_cases import ZR

    mouse = Mouse()
    g = Replay(image, ["sdk", "plugin"], mouse=mouse)
    start_ui(g)
    extra = [
        dict(id=2, equipment="rathalos_head", armor_level=1, sockets={"1": "attack"}),
        dict(id=3, equipment="rathalos_chest", armor_level=1),
        dict(id=4, equipment="starter_arms", armor_level=1),
        dict(id=5, equipment="starter_waist", armor_level=1),
        dict(id=6, equipment="starter_legs", armor_level=1),
        dict(id=7, equipment="attack_charm"),
        dict(id=8, equipment="starter_head", armor_level=1),
    ]
    g.equip_file("starter_blade", extra=extra,
                 armor=dict(head=2, chest=3, arms=4, waist=5, legs=6, charm=7))
    step(g, 0)
    before = g.snapshot()
    assert before[3:10] == tuple(range(1, 8))
    assert "卸下防具" not in step(g, RIGHT)
    assert "卸下防具" not in step(g, B, A)
    root = step(g, B, DOWN)
    assert {"操作", "更换", "装备详情"} <= set(root), root
    assert not {"卸下预览", "卸下", "卸下防具"}.intersection(root), root
    if capture:
        capture("unequip-detail", g.ui.commands)
    actions = step(g, A)
    assert {"头部操作", "更换防具", "卸下防具", "选择"} <= set(actions), actions
    assert "卸下预览" not in actions and g.snapshot() == before
    if capture:
        capture("unequip-actions", g.ui.commands)
    choices = step(g, A)
    assert {"当前", "#02", "#08", "穿戴"} <= set(choices), choices
    assert "卸下防具" not in choices and g.snapshot() == before
    assert step(g, B) == actions
    rows = step(g, DOWN)
    assert {"卸下预览", "防御力", "选择"} <= set(rows), rows
    redundant = {"保留镶嵌", "1 颗", "装备留在箱内", "已登记的组合不变"}
    assert rows.count("卸下防具") == 1 and not redundant.intersection(rows), rows
    assert g.snapshot() == before, (before, g.snapshot())
    if capture:
        capture("unequip-helmet", g.ui.commands)
    assert "防御力" in step(g, X)
    assert step(g, B) == rows
    assert step(g, B) == root
    assert step(g, RIGHT) == choices
    sorted_rows = step(g, Y)
    assert "穿戴" in sorted_rows and "卸下防具" not in sorted_rows, sorted_rows
    assert step(g, B, A, DOWN) == rows
    assert g.snapshot() == before
    rows = step(g, A)
    assert {"未装备", "操作"} <= set(rows), rows
    assert g.snapshot()[4] == 0 and g.snapshot()[-2] == before[-2] - 40
    assert "卸下防具" not in step(g, A)
    choose(g, "更换防具", "#02")
    assert g.snapshot()[3:] == before[3:]
    # Pointer navigation uses the same operation menu as the pad.
    step(g, A)
    x, y = next(r[2:4] for r in g.ui.commands if r[0] == "text" and r[-1] == "卸下防具")
    mouse.x, mouse.y = x + 3, y + 3
    assert "卸下预览" in step(g, 0) and g.snapshot()[4] == 2
    mouse.buttons = 1
    assert "未装备" in step(g, 0)
    mouse.buttons = 0
    assert g.snapshot()[4] == 0
    rows = step(g, 0, R, ZR, ZR, ZR, ZR, ZR, ZR, ZR, A)
    assert {"卸下护石", "卸下预览"} <= set(rows), rows
    assert rows.count("卸下护石") == 1 and not redundant.intersection(rows), rows
    assert g.snapshot()[9] == 7
    if capture:
        capture("unequip-charm", g.ui.commands)
    assert "未装备" in step(g, A)
    assert g.snapshot()[9] == 0
    assert "卸下护石" not in step(g, A)
    assert "正在穿戴" in choose(g, "穿戴")
    assert "操作" in step(g, L, UP)
    rows = step(g, A)
    assert {"更换护石", "卸下护石"} <= set(rows) and "卸下预览" not in rows
    choose(g, "卸下护石")
    assert g.snapshot()[9] == 0
    for i in [5, 4, 3, 2]:
        assert "卸下防具" in step(g, UP, A)
        step(g, DOWN, A)
        assert g.snapshot()[3 + i] == 0
    assert g.snapshot()[3:10] == (1, 0, 0, 0, 0, 0, 0)
    g.save()
    data = unpack(g.files[FILE])
    assert data["equipped"] == {"weapon": 1}
    assert data["instances"][1:] == extra and not data["decorations"]
    g.select()
    assert g.snapshot()[3:10] == (1, 0, 0, 0, 0, 0, 0)
    print("Armor and charm unequip: pad, pointer, rollback, box, empty slots and mounted jewel reload passed")


def verify_ammo(image):
    g = Replay(image, ["plugin", "sdk"])
    start_ui(g)
    step(g, X, DOWN, A, A, L, L)
    choose(g, "生产武器", "轻弩")
    assert "火龙轻弩" in step(g, RIGHT)
    step(g, A)
    g.check([A, B, A, A, B, B, B, R, R], "装备详情")

    def equip(number, count):
        step(g, A)
        choose(g, f"#{number:02}")
        rows = step(g, X, RIGHT)
        assert rows[rows.index("通常弹2") + 1 : rows.index("通常弹2") + 3] == [
            f"{count}发",
            "×3",
        ], rows
        assert g.snapshot()[3] == number
        step(g, B)

    equip(7, 6)

    def capacity(normal, shot=(3, 80, 0)):
        eq = g.get(g.actor + 5060)
        assert g.half(eq + 28) == 13 and g.half(eq + 30) == 36
        assert g.get(eq + 332) == 6
        g.run(0xE7164, eq + 4, 0, 0, 0)
        for table in [g.get(eq + 400), g.get(eq + 1060)]:
            assert table
            assert bytes(g.cpu.mem_read(table + 12 + 4, 2)) == bytes([11, normal])
            assert bytes(g.cpu.mem_read(table + 12 + 8, 3)) == bytes(shot)
            assert bytes(g.cpu.mem_read(table + 48 + 4, 2)) == bytes([9, 4])

    capacity(6)
    step(g, L, L)
    choose(g, "装备客制", "轻弩", "#07")
    focus(g, "通常弹2 +2")
    lines = step(g, A)
    assert "通常弹2 6 → 8" in " ".join(lines) and "4 → 4" not in " ".join(lines), lines
    step(g, B)
    capacity(6)
    step(g, A, A)
    capacity(8)

    # X shows the fitting. Y and the two native tables read the committed item.
    focus(g, "通常弹2 四连发")
    for old, new in ((3, 4), (4, 3)):
        change = f"速射 通常弹2×{old} → 通常弹2×{new}"
        assert change in " ".join(g.draw_ui()), g.draw_ui()
        rows = step(g, X, RIGHT)
        i = rows.index("通常弹2")
        assert rows[i + 1 : i + 3] == ["8发", f"×{new}"], rows
        step(g, B)
        capacity(8, (old, 80 if old == 3 else 70, 0))
        rows = step(g, A, A, Y)
        assert f"通常弹2  8发 速射×{new}" in rows, rows
        capacity(8, (new, 80 if new == 3 else 70, 0))
        step(g, B)
    step(g, B, B, B, R, R)
    equip(8, 6)
    capacity(6)
    equip(7, 8)
    capacity(8)
    g.save()
    data = unpack(g.files[FILE])
    assert data["equipped"]["weapon"] == 7 and "modifiers" not in data["instances"][7]
    assert set(data["instances"][6]["modifiers"]) == {"default"}
    g.select()
    capacity(8)
    h = Replay(image, ["sdk", "plugin"], g.files, weapons=False)
    assert h.snapshot()[1] == 0
    h.save()
    assert h.files[FILE] == g.files[FILE]
    print(
        "GU E7164: independent 8/4 vs 6/4, rapid 3 -> 4 -> 3, X/Y pages, reload and missing pack fallback"
    )


if __name__ == "__main__":
    image = (ROOT / "research/mhgu/main.elf").read_bytes()

    from weapon_cases import verify_weapons, verify_extended, verify_registration

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--case",
        choices=[
            "flow",
            "free-crafting",
            "draw",
            "menu",
            "shortcuts",
            "panels",
            "mouse",
            "keyboard",
            "feedback",
            "showcase",
            "details",
            "status",
            "smithy",
            "tree",
            "icons",
            "scenes",
            "styles",
            "socket-update",
            "wardrobe",
            "armor",
            "g-armor",
            "ammo",
            "unequip",
            "sale-cap",
            "weapons",
            "weapon-pages",
            "ranged",
            "extended",
            "registration",
        ],
    )
    case = parser.parse_args().case

    def capture(name, commands):
        output = ROOT / "dist/newtype-replay"
        output.mkdir(exist_ok=True, parents=True)
        (output / (name + ".json")).write_text(json.dumps(commands, ensure_ascii=False))

    if case in (None, "sale-cap"):
        verify_sale_cap(image)

    if case in (None, "unequip"):
        verify_unequip(image, capture if case == "unequip" else None)

    if case in (None, "status"):
        from status_scene import verify_quest_status

        verify_quest_status(image, Replay)

    if case in (None, "details"):
        from details_scene import verify_details

        verify_details(image, Replay, capture if case == "details" else None)

    if case in (None, "ranged"):
        from weapon_pages import verify_ranged

        verify_ranged(image, Replay, capture if case == "ranged" else None)

    if case in (None, "weapon-pages"):
        from weapon_pages import verify_weapon_pages

        verify_weapon_pages(image, Replay, capture if case == "weapon-pages" else None)

    if case in (None, "feedback"):
        from feedback_cases import verify_feedback

        verify_feedback(image, Replay, PLAYER)

    if case in (None, "keyboard"):
        from keyboard_cases import verify_keyboard

        verify_keyboard(image, Replay, FILE, unpack)

    if case in (None, "mouse"):
        from mouse_cases import verify_mouse

        verify_mouse(image, Replay, PLUGIN, PLAYER)

    if case in (None, "icons"):
        from icon_cases import verify_icons

        verify_icons(image, Replay, FILE, UID, capture if case == "icons" else None)
    if case in (None, "tree"):
        from tree_cases import verify_tree

        verify_tree(
            image, Replay, PLAYER, FILE, unpack, capture if case == "tree" else None
        )
    if case in (None, "g-armor"):
        from armor_cases import verify_g_armor

        verify_g_armor(
            image, Replay, PLAYER, FILE, unpack, capture if case == "g-armor" else None
        )
    if case in (None, "smithy"):
        from smithy_scene import verify_categories

        verify_categories(
            image, Replay, PLAYER, FILE, unpack, capture if case == "smithy" else None
        )
    if case == "showcase":
        from panel_cases import showcase

        showcase(image, Replay, capture)
    if case in (None, "menu"):
        from panel_cases import verify_box_visibility

        verify_box_visibility(image, Replay)
    if case in (None, "shortcuts"):
        from box_shortcuts import verify_shortcuts

        verify_shortcuts(image, Replay, stub_hunter_factory)
    if case is None or case == "panels":
        from panel_cases import verify_panels

        verify_panels(image, Replay)
    if case == "draw":
        for level in (1, 2, 3):
            verify_battle(image, level=level)
    if case is None or case == "flow":
        files = verify_trade_save(image, verify(image))
        verify_battle(image, files)
        verify_interruptions(image, files)
    for name, check in [
        ("free-crafting", verify_free_crafting),
        ("menu", verify_menu),
        ("scenes", verify_scenes),
        ("socket-update", verify_socket_update),
        (
            "styles",
            lambda image: verify_styles(image, capture if case == "styles" else None),
        ),
        (
            "wardrobe",
            lambda image: verify_wardrobe(
                image, capture if case == "wardrobe" else None
            ),
        ),
        (
            "armor",
            lambda image: verify_armor(image, capture if case == "armor" else None),
        ),
        ("ammo", verify_ammo),
        (
            "registration",
            lambda image: verify_registration(
                image, Replay, PLAYER, FILE, SDK_FILE, unpack
            ),
        ),
        ("weapons", lambda image: verify_weapons(Replay(image, ["sdk", "plugin"]))),
        (
            "extended",
            lambda image: verify_extended(
                Replay(image, ["sdk", "plugin", "magnet-spike", "tonfa", "accel-axe"])
            ),
        ),
    ]:
        if case is None or case == name:
            check(image)
