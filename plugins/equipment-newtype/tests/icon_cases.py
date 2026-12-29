"""Compare the panel's release NRO against the GU icon table, palette and weapon registry."""

import json
import struct
import subprocess

from panel_cases import A, B, DOWN, RIGHT, start_ui, step
from status_scene import verify_status
from verify_equipment_registry import find_service


def verify_icons(image, replay, file, uid, capture=None):
    def icon(game, kind, row=0, *, registered=False, rarity=0):
        service = find_service(game, b"mhgu::EquipmentMenuV3", b"EQM3")
        out = game.alloc(88)
        if not game.run(
            game.get(service + 36), kind | (row << 16), int(registered), rarity, out
        ):
            return None
        slot, actual, *crop, tint = struct.unpack(
            "<BB4H2xI", game.cpu.mem_read(out, 16)
        )
        # ImGui packs R first, Canvas packs A first.
        r, green, blue, alpha = game.run(0x560EF0, 0, actual - 1, 1).to_bytes(
            4, "little"
        )
        assert tint == int.from_bytes(bytes([alpha, r, green, blue]), "big")
        return slot, actual, crop, game.string(out + 16)

    def registered_name(game, kind):
        service = find_service(game, b"mhgu::EquipmentMenuV3", b"EQM3")
        name = game.run(game.get(service + 40), kind)
        return game.string(name) if name else None

    native = replay(image, ["sdk"])
    assert not registered_name(native, 17) and not icon(native, 17, registered=True)
    # 560C5C maps arms after waist and has a hole at kind 12.
    slots = {
        1: 70,
        2: 71,
        3: 73,
        4: 72,
        5: 74,
        6: 75,
        7: 55,
        8: 57,
        9: 59,
        10: 61,
        11: 65,
        13: 63,
        14: 56,
        15: 67,
        16: 62,
        17: 66,
        18: 58,
        19: 60,
        20: 68,
        21: 69,
    }
    for kind, expected in slots.items():
        slot, _, crop, path = icon(native, kind, 1)
        assert slot == expected == native.run(0x560C5C, 0, kind)
        x, y = (slot % 10) * 48, 416 + (slot // 10) * 48
        assert (
            crop == [x, y, x + 48, y + 48] and "app:/nativeNX/" + path in native.romfs
        )
    assert icon(native, 1, 150)[1] == 3 and icon(native, 3, 127)[1] == 2
    assert icon(native, 7, 1)[1] == 1 and icon(native, 7, 27)[1] == 3
    assert not icon(native, 12) and not icon(native, 7, 1, rarity=12)
    assert not icon(native, 18, 4865, registered=True)
    for grade in range(1, 12):
        assert icon(native, 6, rarity=grade)[1] == grade

    slots = ["weapon", "head", "chest", "arms", "waist", "legs"]
    items = [
        dict(id=i, equipment="starter_" + part, armor_level=1) for i, part in enumerate(slots[1:], 2)
    ]
    items += [
        dict(id=7, equipment="accel_axe_4865", sockets={"1": "eye"}),
        dict(id=8, equipment="accel_axe_4609"),
        dict(id=9, equipment="tonfa_4354"),
        dict(id=10, equipment="magnet_spike_4098"),
    ]
    state = dict(
        version=1,
        character_id=uid,
        generation=1,
        preferred_system="newtype",
        equipped=dict(zip(slots, (7, 2, 3, 4, 5, 6))),
        instances=items,
        armor_appearances={},
        next_id=11,
        decorations={},
        loadouts=[],
        plugin_data={},
    )
    packed = subprocess.run(
        ["zstd", "-q", "-c", "--check"],
        input=json.dumps(state).encode(),
        capture_output=True,
        check=True,
    ).stdout
    g = replay(
        image, ["sdk", "plugin", "tonfa", "magnet-spike", "accel-axe"], {file: packed}
    )
    for kind, row, expected, grade, path in [
        (18, 4865, 253, 7, "xr_accel_axe"),
        (18, 4609, 253, 1, "xr_accel_axe"),
        (17, 4354, 254, 10, "frontier_tonfa"),
        (16, 4098, 255, 9, "frontier_magnet_spike"),
    ]:
        assert icon(g, kind, row, registered=True) == (
            expected,
            grade,
            [0, 0, 64, 64],
            f"GUI/{path}/icon.tex",
        )
        assert icon(g, kind, registered=True) == (
            expected,
            1,
            [0, 0, 64, 64],
            f"GUI/{path}/icon.tex",
        )
    assert [registered_name(g, k) for k in (16, 17, 18)] == [
        "磁斩锤",
        "穿龙棍",
        "爆速斧",
    ]
    assert not icon(g, 17, 4865, registered=True)

    def pixels(x, y, side):
        return [
            (a - x, b - y, w, h, col)
            for op, col, a, b, w, h, _ in (r for r in g.ui.commands if r[0] == "rect")
            if x < a < x + side and y < b < y + side and w < side and h < side
        ]

    start_ui(g)
    rows = step(g, 0)
    assert "霸玉･冰牙爆速斧Ⅰ #07" in rows and g.snapshot()[3] == 7, rows
    original = pixels(48, 98, 42)
    assert original and any((c & 255) > ((c >> 16) & 255) * 2 for *_, c in original)
    assert any(
        r[0] == "rect" and r[1] == 0xFFDC6830 and r[5] == 13 for r in g.ui.commands
    )
    if capture:
        capture("accel-axe", g.ui.commands)
    assert not step(g, B)

    def status_icon(g):
        assert pixels(48, 98, 42) == original

    verify_status(g, on_open=status_icon)
    g.open_menu()
    step(g, 0, RIGHT, DOWN, A, DOWN, A)
    assert "试作型爆速斧Ⅰ" in step(g, RIGHT, DOWN, A)
    g.save()
    saved = json.loads(
        subprocess.run(
            ["zstd", "-qd", "-c"], input=g.files[file], capture_output=True, check=True
        ).stdout
    )
    assert saved["instances"][5]["weapon_appearance"] == "accel_axe_4609"
    step(g, B, B)
    assert pixels(48, 98, 42) == original
    step(g, A)
    symbols = [pixels(379, 146 + 72 * i, 40) for i in range(4)]
    assert all(symbols) and len({tuple(p) for p in symbols}) == 4
    if capture:
        capture("extension-icons", g.ui.commands)
    print(
        "GU icons: 14 weapon classes, 5 armor parts, charm, 11 grades, 3 registered textures, skin isolation and blue sharpness"
    )
