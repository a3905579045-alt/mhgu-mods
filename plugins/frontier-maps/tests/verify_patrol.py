"""Check the m70 patrol XFS against the arena and replay GU's carrier lookup."""

import argparse
import math
import struct
import sys
import zlib
from pathlib import Path

PLUGIN = Path(__file__).resolve().parents[1]
ROOT = PLUGIN.parents[1]
NATIVE = PLUGIN / "dist/frontier-maps/romfs/nativeNX"
sys.path[:0] = [str(ROOT / "tools/tests"), str(ROOT / "plugins/mhgu-sdk-runtime/tests")]
from gu_replay import MANAGER, QUEST, SDK_NRO, StrictGame, arm
from monster_replay import member

PATROL = 0x0947F3C8
RESOURCE = r"enemy\area_patrol\_map70"


def routes(arc, romfs):
    original = member(romfs / "nativeNX/loc/arc/stage/map_com/m16.arc",
                      r"enemy\area_patrol\_map16", PATROL)
    data = member(arc, RESOURCE, PATROL)
    restored = bytearray(data)
    root = 24 + struct.unpack_from("<I", data, 20)[0]
    assert data[:4] == b"XFS\0" and struct.unpack_from("<I", data, root + 33)[0] == 3
    start = root + 37
    rows = {}
    for route, count in ((0, 4), (1, 3), (51, 1)):
        key = tuple(data[start + i] for i in (12, 17, 22))
        assert key == (16, 1, route), key
        assert struct.unpack_from("<I", data, start + 40)[0] == count
        points = []
        for i in range(count):
            pos = start + 44 + 52 * i + 12
            xyz = struct.unpack_from("<3f", data, pos)
            if route in (0, 1):
                x, _, z = struct.unpack_from("<3f", original, pos)
                assert math.dist((xyz[0], xyz[2]), (x * 2 / 3, z * 2 / 3)) < 0.001
                restored[pos:pos + 12] = original[pos:pos + 12]
            points.append(xyz)
        rows[key] = points
        start += 4 + struct.unpack_from("<I", data, start + 4)[0]
    assert start == len(data) and restored == original, "non-waypoint XFS data changed"
    return rows


def triangles(arc, suffix):
    sbc = member(arc, rf"stage\m70d\m70a01d\collision\m70a01d-a-{suffix}", 0x51FC779F)
    objects, _, pairs, faces, vertices = struct.unpack_from("<2H3I", sbc, 16)
    bvh = 84 + 80 * objects + 28 * pairs
    assert sbc[bvh:bvh + 4] == b"BVHC"
    face = bvh + 64 + 112 * struct.unpack_from("<I", sbc, bvh + 48)[0]
    verts = [struct.unpack_from("<3f", sbc, face + 32 * faces + 16 * i) for i in range(vertices)]
    for obj in range(objects):
        first, count, base = struct.unpack_from("<3I", sbc, 84 + obj * 80 + 52)
        for i in range(first, first + count):
            yield [verts[base + k] for k in struct.unpack_from("<3H", sbc, face + i * 32 + 12)]


def heights(ground, x, z):
    for (ax, ay, az), (bx, by, bz), (cx, cy, cz) in ground:
        det = (bz - cz) * (ax - cx) + (cx - bx) * (az - cz)
        if abs(det) < 1e-6:
            continue
        u = ((bz - cz) * (x - cx) + (cx - bx) * (z - cz)) / det
        v = ((cz - az) * (x - cx) + (ax - cx) * (z - cz)) / det
        if min(u, v, 1 - u - v) >= -1e-6:
            yield u * ay + v * by + (1 - u - v) * cy


def clearance(x, z, a, b):
    dx, dz = b[0] - a[0], b[2] - a[2]
    u = ((x - a[0]) * dx + (z - a[2]) * dz) / max(dx * dx + dz * dz, 1e-8)
    u = min(1, max(0, u))
    return math.hypot(x - a[0] - u * dx, z - a[2] - u * dz)


def check_arena(arc, rows):
    ground = list(triangles(arc, "g00"))
    walls = [t for t in triangles(arc, "w00")
             if min(p[1] for p in t) < 250 and max(p[1] for p in t) > 20]
    for route in (0, 1):
        points = rows[16, 1, route]
        for start, end in zip(points, points[1:] + points[:1]):
            # Include the closing leg and all intact pillar groups. With <=80
            # between samples the 400-unit margin covers the gaps as well.
            n = math.ceil(math.dist(start, end) / 80)
            assert n > 0
            for i in range(n):
                x, y, z = (a + (b - a) * i / n for a, b in zip(start, end))
                assert abs(max(heights(ground, x, z)) - y) < 0.1, (route, x, y, z)
                assert all(clearance(x, z, a, b) >= 400
                           for t in walls for a, b in zip(t, t[1:] + t[:1])), (route, x, z)


def check_lookup(rows):
    g = StrictGame((ROOT / "research/mhgu/main.elf").read_bytes())
    g.inline_hooks |= {0x3A30F4, 0x3BD2A8, 0x3AD988, 0x15339C, 0x4FE9C0, 0x518C08,
                       0x61225C, 0x613170, 0x6135FC, 0x614778}
    for path, base in ((SDK_NRO, 0x6000000), (NATIVE / "plugins/frontier_maps.nro", 0x5100000)):
        exports = g.load(path, base)
        g.run(exports["forge_onLoad"], MANAGER)
        g.run(exports["forge_onInit"], MANAGER)

    # Supply a board entry with raw map 70. GU and the registered stage
    # service must derive the actor's map byte without a test override.
    desc, board, system, resource = (g.alloc(n) for n in (256, 4096, 256, 64))
    g.put(0x188AE38, board)
    g.put(0x188CA48, system)
    g.put(board + 3432, 11000001)
    g.stub(0x3BA50C, lambda m, q, *_: resource if m == board and q == 11000001 else 0)
    g.stub(0x39B848, lambda r, i, *_: desc if r == resource and i == 0 else 0)
    g.cpu.mem_write(desc + 16, bytes([70]))
    g.run(0x6C0364, until=0x6C0384)
    g.put(QUEST + 164, desc)
    assert g.run(0x3A30F4, QUEST) == 16
    actor, status = g.alloc(51904), g.alloc(24576)
    g.put(actor, 0x1734D44)  # CommonLarge vtable
    g.put(actor + 5160, status)
    g.cpu.reg_write(arm.UC_ARM_REG_R4, actor)
    g.cpu.reg_write(arm.UC_ARM_REG_R10, actor)
    g.run(0xACE98, until=0xACEB4)
    assert g.run(g.get(g.get(actor) + 156), actor) == 16
    g.run(g.get(g.get(actor) + 164), actor, 1)

    # Materialize the decoded XFS keys, not a copy of actor+4179.
    stage, table, array = g.alloc(1200), g.alloc(120), g.alloc(4 * len(rows))
    g.put(0x18977A0, stage)
    g.put(stage + 1184, table)
    g.put(actor + 30220, g.alloc(120))  # empty species table
    g.put(table + 104, len(rows))
    g.put(table + 116, array)
    for i, (key, points) in enumerate(rows.items()):
        row = g.alloc(28)
        g.put(array + 4 * i, row)
        g.cpu.mem_write(row + 4, bytes(key))
        entries = g.alloc(4 * len(points))
        g.put(row + 12, len(points))
        g.put(row + 24, entries)
        for j, xyz in enumerate(points):
            point = g.alloc(48)
            g.put(entries + 4 * j, point)
            g.cpu.mem_write(point + 16, struct.pack("<3f", *xyz))
        assert g.run(0x69E6F0, table, *key) == row
    assert not g.run(0x69E6F0, table, 70, 1, 0)
    assert not g.run(0x69E6F0, table, 16, 0, 0)

    cache, methods, lookup = g.alloc(4), g.alloc(64), g.alloc(4)
    g.put(0x2126A64, cache)
    g.put(cache, methods)
    g.put(methods + 56, lookup)
    crc = zlib.crc32(RESOURCE.encode()) ^ 0xFFFFFFFF
    g.stub(lookup, lambda _, __, h, k: table if (h, k) == (crc, PATROL) else 0)
    assert g.run(0x152960, 0, 55075 + 16) == table
    roster = g.alloc(12000)
    g.put(0x1851FE0, roster)
    for offset in (10804, 10812):
        g.put(roster + offset, 0xFFFF)
        g.put(roster + offset + 4, 0xFFFFFFFF)
    g.stub(0xC4354, lambda *_: 0)
    cmd = g.alloc(4)
    for route in (0, 1):
        # Register a second same-area slot to make GU pick route 3.
        g.cpu.mem_write(status + 438, struct.pack("<H", route))
        g.cpu.reg_write(arm.UC_ARM_REG_R5, actor + 5160)
        g.cpu.reg_write(arm.UC_ARM_REG_R6, actor)
        g.run(0xBA7D4, until=0xBA7F0)
        assert g.cpu.mem_read(status + 423, 1)[0] == 2 + route
        # EMC 96 invokes 8A7FC. Stop after it copies the selected waypoint.
        g.cpu.reg_write(arm.UC_ARM_REG_R8, actor)
        g.cpu.reg_write(arm.UC_ARM_REG_R9, cmd)
        g.run(0x8534C, until=0x8B054)
        assert g.get(actor + 29656) == g.get(array + 4 * route)
        assert struct.unpack("<3f", g.cpu.mem_read(actor + 47584, 12)) == rows[16, 1, route][0]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("romfs", type=Path)
    args = parser.parse_args()
    arc = NATIVE / "loc/arc/stage/map_com/m70.arc"
    rows = routes(arc, args.romfs)
    check_arena(arc, rows)
    check_lookup(rows)
    print("m70 patrol OK: carrier 16, area 1, 4 + 3 waypoints, special row preserved")
