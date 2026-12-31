"""Read back the two m70 schedulers and all eight converted terrain models."""

import math
import struct
import sys
from collections import Counter
from pathlib import Path

PLUGIN = Path(__file__).resolve().parents[1]
REPO = PLUGIN.parents[1]
sys.path.insert(0, str(REPO / "tools"))
sys.path.insert(0, str(REPO / "plugins/mhgu-sdk-runtime/tests"))
from frontier_quest import members
from gu_replay import Game

CONSTANT, FOG = 0x23823D1B, 0x3C8994E1


def word(data, offset):
    return struct.unpack_from("<I", data, offset)[0]


def close(actual, expected):
    assert math.dist(actual, expected) < 1e-5, (actual, expected)


def read_scene(data):
    assert data[:6] == b"SDL\0\x16\0" and word(data, 8) == 0xE2316427
    count, = struct.unpack_from("<H", data, 6)
    strings = word(data, 20)
    names, props = [], {}
    for i in range(count):
        kind, ty, keys, parent, label, cls, time, value = struct.unpack_from(
            "<BBHIII8xII", data, 24 + 32 * i
        )
        name = data[strings + label:].split(b"\0", 1)[0].decode()
        names.append(name)
        if not keys:
            assert kind in (1, 2) and name not in props
            props[name] = {"class": cls, "id": i}
            continue
        assert keys == 1 and parent < i and 24 + count * 32 <= time < value < strings
        assert value % 16 == 0 and word(data, time) & 0xFFFFFF == 0
        obj = names[parent]
        assert name not in props[obj]
        if kind == 8:
            assert ty == (15 if obj == "MhFilter" else 21 if obj == "AmbientLight" else 20)
            props[obj][name] = struct.unpack_from("<4f", data, value)
        else:
            props[obj][name], = struct.unpack_from({6: "<I", 9: "<f", 11: "<B", 12: "<I"}[kind], data, value)
    return props


def check_scene(game, data, area):
    scene = read_scene(data)
    assert not {"MhFilter_top", "BloomFilter", "ColorCorrectFilter", "GodRaysFilter"} & scene.keys()
    fog = scene["ColorFog"]
    assert fog["Draw"] == fog["mDistanceType"] == fog["mDensity"] == 1
    assert (fog["mStart"], fog["mEnd"]) == (50, 70000)
    close(fog["mColor"], (238 / 255, 238 / 255, 1, 0))
    gradient = scene["MhFilter"]
    assert gradient["Draw"] == gradient["mBreandState"] == 1 and not gradient["mLensFlare"]
    assert (gradient["mTopPos"], gradient["mBottomPos"]) == (0, 256)
    for side in ("Front", "Back", "Near", "Far"):
        close(gradient["Top " + side], (228 / 255, 242 / 255, 1, 37 / 255))
        close(gradient["Btm " + side], (0, 0, 0, 0))
    assert scene["StableShadow"]["mpTargetLight"] == scene["PL01-InfiniteLight"]["id"]
    ambient = (145 / 255, 145 / 255, 147 / 255, 0)
    for who in ("PL", "EM"):
        hemi = scene[who + "03-HemiSphereLight"]
        close(hemi["mColor"], ambient)
        close(hemi["mRevColor"], ambient)
    assert scene["AmbientLight"]["mGroup"] == 4
    close(scene["AmbientLight"]["mColor"], ambient)
    # NSO daylight RGB and directions, independent of the Rust parser.
    colors = (((220, 220, 220), (175, 182, 182)), ((245, 250, 255), (10, 20, 20)))[area]
    for slot, direction in enumerate(((0.4, 1, 0.4), (-0.8, -1, -0.8))):
        unit = tuple(x / math.hypot(*direction) for x in direction)
        rgba = tuple(c / 255 for c in colors[slot]) + (0,)
        for preset in range(1, 4):
            close(scene["StageDataSet"][f"light{preset}-inf{slot+1}-Color"], rgba)
        for group, label in ((0, f"PL0{slot+1}"), (1, f"EM0{slot+1}"), (4, f"s{slot+2}")):
            light = scene[label + "-InfiniteLight"]
            assert light["mGroup"] == group and light["Draw"]
            if group == 0:
                assert light["mLightIndex"] == slot
            close(light["mColor"], rgba)
            close(light["mDir"], unit + (0,))
            # GU's actual infinite light packing, including mMode and mBalance.
            obj = game.alloc(1104)
            game.put(obj + 52, group)
            game.put(obj + 68, light["mMode"])
            for off, values in [(56, (light["mBalance"],)), (80, light["mColor"]), (960, light["mDir"])]:
                game.cpu.mem_write(obj + off, struct.pack(f"<{len(values)}f", *values))
            game.run(0x923650, obj)
            close(struct.unpack("<3f", game.cpu.mem_read(obj + 112, 12)), unit)
            close(struct.unpack("<3f", game.cpu.mem_read(obj + 128, 12)), rgba[:3])


def check_model(assets, path, counts, animations):
    model, mrl = assets[path, 0x58A15856](), assets[path, 0x2749C8A8]()
    tex, rows = struct.unpack_from("<II", mrl, 20)
    materials = []
    animated = 0
    for i in range(word(mrl, 8)):
        row = struct.unpack_from("<15I", mrl, rows + i * 60)
        assert row[0] in (CONSTANT, FOG)
        materials.append(row[0])
        animated += bool(row[12])
        cmds = [struct.unpack_from("<3I", mrl, row[13] + j * 12) for j in range(row[6] & 4095)]
        slots = {key: value for op, value, key in cmds if op & 15 == 3}
        assert slots.keys() == {0xCD06F371}
        slot = slots[0xCD06F371]
        assert 0 < slot <= word(mrl, 12)
        at = tex + 76 * (slot - 1) + 12
        name = mrl[at:at + 64].split(b"\0")[0].decode()
        assert (name, 0x241F5DEB) in assets and not name.endswith("_sp")
        globals_at = row[13] + next(v for _, v, key in cmds if key == 0x7B2C216D)
        close(struct.unpack_from("<4f", mrl, globals_at + 208), (1, 1, 1, 1))
        close(struct.unpack_from("<3f", mrl, globals_at + 176), (0, 0, 0))
        close(struct.unpack_from("<f", mrl, globals_at + 224), (0.3,))
    assert animated == animations
    draws = Counter()
    for i in range(struct.unpack_from("<H", model, 8)[0]):
        mesh = word(model, 48) + 48 * i
        assert word(model, mesh + 20) == 0x207D603B
        draws[materials[(word(model, mesh + 4) >> 12) & 4095]] += 1
    assert draws == counts, (path, draws)
    return model


def main():
    root = PLUGIN / "dist/frontier-maps/romfs/nativeNX/arc/stage/m70d"
    game = Game((REPO / "research/mhgu/main.elf").read_bytes())
    game.put(0x2126AD0, game.alloc(4096))
    # __aeabi_memcpy8 mirrors the light record into the alternate buffer.
    game.stub(0x13EFFF8, lambda dst, src, n, _: game.cpu.mem_write(dst, bytes(game.cpu.mem_read(src, n))))
    game.stub(0x922CD4, lambda *_: 0)
    for area in (0, 1, None):
        arc = root / ("m70d.arc" if area is None else f"a{area:02}.arc")
        assets = {(n, k): load for n, k, _, _, load in members(arc.read_bytes())}
        assert not any(n.endswith("_sp") for n, _ in assets)
        if area is None:
            for k, draws in enumerate((34, 32, 18, 14, 36, 24), 1):
                check_model(assets, rf"stage\m70d\m70a01d\m70a01d-k{k:02}m01", {FOG: draws}, 0)
            continue
        tag = f"m70a{area:02}d"
        prefix = rf"stage\m70d\{tag}"
        check_scene(game, assets[rf"{prefix}\sdl\{tag}-f", 0x4C0DB839](), area)
        counts = ({FOG: 84, CONSTANT: 12}, {FOG: 2, CONSTANT: 35})[area]
        model = check_model(assets, rf"{prefix}\{tag}", counts, (12, 6)[area])
        if area == 1:
            # sub[39] ground, opaque center and alpha-faded edge use the same RGB.
            mesh = word(model, 48)
            for draw in (4, 27):
                row = mesh + draw * 48
                assert struct.unpack_from("<H", model, row + 2)[0] == 1643
                first = word(model, 52) + word(model, row + 16)
                assert model[first + 20:first + 24] == bytes((117, 118, 119, 0))
    print("m70 daylight, native GU light packing, 291 draws, 18 animated materials and six pillars passed")


if __name__ == "__main__":
    main()
