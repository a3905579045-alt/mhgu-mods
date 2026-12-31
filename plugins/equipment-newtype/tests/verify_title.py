"""GU 1.4 character selection using only in-memory saves and the release NROs."""

import json
import struct
import subprocess

from preview_scene import Scene
from unicorn import arm_const as arm
from verify_newtype import FILE, ROOT, UID, Replay, unpack

TITLE = 0x3E1208
CLASSIC = (7, 1, 3, 3, 3, 3, 3)
NEWTYPE = (7, 27, 1, 151, 1, 1, 1)
TONFA = (18, 1, 1, 1, 1, 1, 1)


def legacy(slot):
    weapon = {"id": 1, "equipment": "starter_blade", "weapon_appearance": "rathalos_great_sword"}
    if slot == 1:
        weapon.update(equipment="tonfa_4353", weapon_appearance="tonfa_4354")
    parts = ["head", "chest", "arms", "waist", "legs"]
    armor = {part: i for i, part in enumerate(parts, 2)}
    items = [
        {"id": i, "equipment": "starter_" + part, "armor_level": 1} for part, i in armor.items()
    ]
    # An earned affix and a removable customization must survive independently.
    items[0]["modifiers"] = [{"stat": "defense", "operations": [{"op": "Add", "value": 8}]}]
    items[0]["tuning"] = {"guard": [{"stat": "defense", "operations": [{"op": "Add", "value": 2}]}]}
    data = {
        "version": 1,
        "character_id": UID + slot,
        "generation": 7,
        "preferred_system": "classic" if slot == 2 else "newtype",
        "equipped": dict(armor, weapon=1),
        "style": 0,
        "arts": [],
        "sp": 0,
        "armor_appearances": {} if slot == 1 else {"chest": "rathalos_chest_beta"},
        "instances": [weapon, *items, {"id": 7, "equipment": "starter_blade"}],
        "next_id": 8,
        "decorations": {"attack": 4},
        "loadouts": [],
        "plugin_data": {"other": {"opaque": "preserve"}},
    }
    return subprocess.run(
        ["zstd", "-q", "-c", "--check"],
        input=json.dumps(data).encode(),
        capture_output=True,
        check=True,
    ).stdout


def filename(slot):
    return FILE.replace("-0.", f"-{slot}.")


def save_files(image):
    g = Replay(image, ["sdk", "plugin", "tonfa"])
    files = {}
    for slot in range(3):
        old = legacy(slot)
        g.files[FILE] = old
        g.select(UID + slot)
        assert g.snapshot()[1] == int(slot != 2), g.logs[-3:]
        g.save(False)
        assert g.files[FILE] == old
        g.save()
        saved = g.files[FILE]
        assert saved[0:4] == b"\x5e\x2a\x4d\x18", g.logs[-3:]
        assert g.files[FILE + ".bak"] == old
        decoded = unpack(saved)
        head = decoded["instances"][1]
        original = unpack(old)["instances"][1]
        assert decoded["version"] == 2 and "tuning" not in head
        assert head["modifiers"] == {"equipment:affixes": original["modifiers"], **original["tuning"]}
        assert decoded["generation"] == 8 and decoded["character_id"] == UID + slot
        assert (
            len(decoded["instances"]) == 7 and decoded["plugin_data"] == unpack(old)["plugin_data"]
        )
        before = g.files.copy()
        g.select(UID + slot)
        g.save()
        assert g.files == before
        files[filename(slot)] = saved
    print("Legacy v1, canceled save, one-time header upgrade, zstd CLI and clean re-save passed")
    return files


class Title(Scene):
    grid_hooks = Scene.grid_hooks | {TITLE}
    inline_hooks = Scene.inline_hooks | grid_hooks

    def stub(self, address, fn):
        if address != 0x13F0448:
            return super().stub(address, fn)
        self.ranges = []

        def read(out, handle, offset, high):
            path, _ = self.opened[handle]
            if path.startswith("savedata:/equipment-newtype-"):
                sp = self.cpu.reg_read(arm.UC_ARM_REG_SP)
                self.ranges.append((path, offset, self.get(sp + 4)))
            return fn(out, handle, offset, high)

        super().stub(address, read)

    def setup_title(self):
        # Scene normally stores model numbers in the wrapper pointers. Keep
        # the live ASD data for the subsequent real character load instead.
        rows = [self.get(self.tables + 28 + 4 * i) for i in range(1, 6)]
        series = {p: self.get(p + 4) for row in rows for p in (row + 8, row + 24)}
        self.fixture()
        for p, data in series.items():
            self.put(p + 4, data)
        self.select_manager, self.system, self.eq = (
            self.alloc(200),
            self.alloc(0x4EB898),
            self.alloc(1376),
        )
        self.run(0x26E354, self.eq)
        self.put(self.select_manager + 40, self.system)
        self.put(self.system, 198)
        self.put(self.system + 8, 28)
        self.slots = []
        for slot in range(3):
            offset = 0x18CC78 + slot * 0x11F8C4
            start = self.system + offset
            self.slots.append(start)
            self.put(self.select_manager + 44 + 4 * slot, 1)
            self.cpu.mem_write(self.system + 4 + slot, b"\x01")
            self.put(self.system + 16 + 4 * slot, offset)
            self.cpu.mem_write(start + 0xC7A6D, struct.pack("<Q", UID + slot))
            self.put(start + 44, 0xFEED0000 + slot)
            self.put(start + 580, slot % 2)
            self.put(start + 268 + 4, 7 | 1 << 16)
            for i in range(1, 7):
                self.put(start + 268 + 44 * i + 4, i | ((3 if i != 6 else 0) << 16))
        # Give row 151 a male-only test wrapper. The active
        # hunter is female, the first slot male. GU must use the slot's sex.
        chest = rows[1] + 151 * 8
        wrapper, female = self.alloc(240), self.alloc(4)
        self.cpu.mem_write(wrapper, bytes(self.cpu.mem_read(self.get(rows[1] + 8), 240)))
        self.stub(female, lambda *_: 0)
        self.put(wrapper + 236, female)
        self.put(chest, wrapper)

    def inspect_slot(self, slot, expected, *, reads=True, count=100_000_000):
        before = self.files.copy()
        self.ranges.clear()
        self.projections.clear()
        hunter = self.get(self.actor + 5060)
        assert self.run(TITLE, self.select_manager, slot, self.eq, count=count)
        assert not self.projections and self.get(self.actor + 5060) == hunter
        assert before == self.files and not self.opened
        assert self.get(self.eq + 576) == 0xFEED0000 + slot
        self.run(0x274488, self.manager, self.eq)
        for eq in (self.eq, self.scratch):
            rows = (self.half(eq + 28) & 31, *(self.half(eq + 30 + 44 * i) for i in range(6)))
            assert rows == expected, (slot, rows, expected, self.ranges, self.logs[-3:])
            if expected == TONFA:
                assert self.run(0xDB7E0, eq + 24) == 280  # 4354, not 4353.
        if reads:
            path = filename(slot)
            data = self.files[path]
            length = struct.unpack_from("<I", data, 4)[0]
            assert self.ranges == [(path, 0, 8), (path, 8, length), (path, len(data) - 4, 4)]
        elif reads is False:
            assert not self.ranges, self.ranges


def before_select(g):
    g.setup_title()
    for slot, expected in [(0, NEWTYPE), (1, TONFA), (2, CLASSIC), (0, NEWTYPE)]:
        g.inspect_slot(slot, expected)
    print(
        "Before LOAD: three slots, weapon/armour skins, registered weapon, GU viewer copies and bounded reads passed"
    )


def verify_release(image):
    from pack_source import CONTENT, read_pack
    from verify_armor_switch import armor_catalog

    models = (916, 917, 866, 865, 866)
    gear = [
        {"id": i + 2, "equipment": f"a{row}_{i}", "armor_level": 1} for i, row in enumerate(models)
    ]
    parts = ("head", "chest", "arms", "waist", "legs")

    def setup(g):
        g.setup_title()
        raw = (g.rom_root / "table/armorSeriesData.asd").read_bytes()
        armor_catalog(g, raw, g.tables, {0, 3, *models})
        # The sparse test loader puts each ASD row behind its real wrapper.
        # Also expose the first one for the title viewer's table-ready check.
        g.put(g.get(g.tables + 60) + 108, g.get(g.get(g.tables + 32) + 4))

    g = Title(image, ["sdk", "plugin"], fixtures=False)
    setup(g)
    defs = read_pack(CONTENT / "base.yaml")["definitions"]
    starter = defs["starter"]
    weapons = [starter["equipped"][0], *starter["box"]]
    assert len(weapons) == 14
    for name in weapons:
        model = defs["equipment"][name]["model"]
        g.equip_file(name, armor=zip(parts, range(2, 7)), extra=gear)
        g.save()
        g.inspect_slot(0, (model["kind"], model["row"], *models))
        assert g.get(g.eq + 1236) & 255 == model["kind"] - 7
    print("Release NTCs: 14 GU weapon types and five real G-rank armour rows passed")

    # The first valid header can arrive before the host has ever issued LOAD.
    def cold_start(first):
        setup(first)
        first.inspect_slot(0, (17, 1, *models), count=0)

    files = {FILE: g.files[FILE]}
    del g
    fresh = Title(image, ["plugin", "sdk"], files, fixtures=False, before_select=cold_start)
    assert fresh.snapshot()[1] == 1
    print("Release NTCs: first preview before a character load passed")


def verify(image):
    files = save_files(image)
    stock = Title(image, ["sdk"], files)
    stock.setup_title()
    stock.inspect_slot(0, CLASSIC, reads=False)
    del stock
    missing = Title(image, ["sdk", "plugin"], files)
    missing.setup_title()
    missing.inspect_slot(1, CLASSIC)
    del missing
    g = Title(image, ["plugin", "sdk", "tonfa"], files, before_select=before_select)
    state = g.snapshot()
    assert state[1] == 1
    g.inspect_slot(1, TONFA)
    assert g.snapshot() == state
    g.inspect_slot(0, NEWTYPE)
    start = g.slots[0]
    chest = g.get(g.tables + 36) + 8
    wrapper = g.get(chest)
    g.put(chest, 0)  # A valid skin cannot stand in for a missing base piece.
    g.inspect_slot(0, CLASSIC)
    g.put(chest, wrapper)
    g.put(g.system, 197)
    g.inspect_slot(0, CLASSIC, reads=False)
    g.put(g.system, 198)
    g.put(start + 580, 1)
    g.inspect_slot(0, CLASSIC)
    g.put(start + 580, 0)
    g.put(start + 576, 15)
    g.inspect_slot(0, CLASSIC, reads=False)
    g.put(start + 576, 0)
    g.put(start + 0xC7A6D, 1)
    g.inspect_slot(0, CLASSIC)
    g.cpu.mem_write(start + 0xC7A6D, struct.pack("<Q", UID))
    g.files[FILE + ".tmp"] = files[FILE]
    g.inspect_slot(0, CLASSIC, reads=False)
    del g.files[FILE + ".tmp"]
    del g.files[FILE]
    g.inspect_slot(0, CLASSIC, reads=False)
    g.files[FILE] = legacy(0)
    g.inspect_slot(0, CLASSIC, reads=None)
    assert g.ranges == [(FILE, 0, 8)]
    bad = bytearray(files[FILE])
    bad[22] ^= 1
    g.files[FILE] = bytes(bad)
    g.inspect_slot(0, CLASSIC, reads=None)
    assert len(g.ranges) == 2
    g.files[FILE] = files[FILE]
    g.inspect_slot(0, NEWTYPE)
    assert g.snapshot() == state and g.files == files
    damaged = bytearray(files[FILE])
    end = 8 + struct.unpack_from("<I", damaged, 4)[0]
    damaged[:end] = b"\xff" * end  # Lose the entire preview, including both lengths.
    g.files[FILE] = bytes(damaged)
    g.inspect_slot(0, CLASSIC, reads=None)
    assert g.ranges == [(FILE, 0, 8)]
    g.select()
    assert g.snapshot()[1] == 1
    assert g.files[FILE] == damaged
    g.save()
    assert g.files[FILE + ".bak"] == damaged
    assert unpack(g.files[FILE]) == dict(unpack(files[FILE]), generation=9)
    g.inspect_slot(0, NEWTYPE)
    print(
        "SDK-only, live hunter isolation, sex, Prowler, reused slot, interrupted, absent, legacy and damaged headers passed"
    )


if __name__ == "__main__":
    image = (ROOT / "research/mhgu/main.elf").read_bytes()
    verify(image)
    verify_release(image)
