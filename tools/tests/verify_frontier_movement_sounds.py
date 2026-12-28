"""Compare FZ movement cues with the actual GU hunter sound queue, before mixing."""
import argparse
from pathlib import Path
import struct
import sys
import zlib

from unicorn import UC_HOOK_CODE, arm_const as arm

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "plugins/mhgu-sdk-runtime/tests"))
from verify_climbing import ENCODE, PLUGINS, WEAPONS, quest_entries
from verify_slope import scene
from verify_sprint_restart import CASES as SPRINTS, brake_motion, custom
from verify_assets import Machine, MEM

# GU weapon -> FZ weapon, replacements for GU 5012/5013, (action or request, FZ clip).
MOVES = {
    0: (0, (1012, 1013), [(200, 1030)]),
    1: (4, (1420, 1421), [(53, 1448), (57, 1422), (0x10000 | 1419, 1419)]),
    7: (7, (1006, 1007), [(85, 1409)]),
    8: (12, (), [(103, 1479), (148, 1055), (36, 1013), (37, 1012)]),
    9: (9, (), [(82, 1030), (84, 1016), (85, 1014), (86, 1015), (106, 1016)]),
    11: (6, (1012, 1013), [(89, 1030)]),
}


def frontier(data):
    """Collect program calls and table rows independently of the converter."""
    m = Machine(REPO / "research/mhfz/eboot.bin.elf", True)
    player, root = MEM + 0x20000, MEM + 0x40000
    m.put(0x82BB48C0, root)
    m.put(0x82C3B320, MEM + 0x52000)
    directory, = struct.unpack_from("<I", data, 0x61C)
    m.put(root + 0x61C, directory)
    m.c.mem_write(player + 3394, b"\x03")
    for pc in (0x81818BF8, 0x8182B166, 0x8174B2E6, 0x8174AF1A, 0x8174B298, 0x820EA232):
        m.trap(pc, lambda *_: 0)
    m.trap(0x8183B4F2, lambda *_: 1)
    events = []

    def direct(kind, cue):
        frame, = struct.unpack("<f", struct.pack("<I", m.c.reg_read(arm.UC_ARM_REG_S0)))
        events.append((frame, kind, cue))

    def table(_, clip, row, __):
        assert row == directory + 8 * (m.c.mem_read(player + 3, 1)[0] + 1)
        count, records = struct.unpack_from("<II", data, row)
        for i in range(count):
            key, n, start = struct.unpack_from("<HHI", data, records + 8 * i)
            if key != clip:
                continue
            for j in range(n):
                frame, kind, condition, cue, *rest = struct.unpack_from("<11H", data, start + 22 * j)
                if kind in (1, 5):
                    assert not condition and not any(rest[2::2])
                    events.append((frame, kind, cue))

    m.trap(0x8174AEC6, lambda _, cue, *__: direct(1, cue))
    m.trap(0x8174AE7A, lambda _, cue, *__: direct(5, cue))
    m.trap(0x8174AF9E, table)

    def contacts(weapon, clip):
        events.clear()
        m.c.mem_write(player + 3, bytes([weapon]))
        m.c.mem_write(player + 1302, struct.pack("<H", clip))
        m.call(0x8174B8BE, player, player + 1296)
        assert events, (weapon, clip)
        return sorted(events)

    return contacts


def audio(g, actor, vt):
    """Run GU 4D5E90 and 4F0BE8 with two floor materials and distinct armour banks."""
    engine, system = g.alloc(7600), g.alloc(160)
    g.put(0x1896F5C, engine)
    g.put(0x188CA48, system)
    g.cpu.mem_write(system + 77, b"\x01")
    g.cpu.mem_write(actor + 4180, b"\x01")
    for material in (1, 2):
        g.put(engine + 6244 + 4 * material, material)
        g.put(engine + 6452 + 4 * material, material + 1)
    for field, request in ((9368, 14), (9360, 16), (9364, 14)):
        g.put(actor + field, request)
    ctrl = actor + 4380
    banks = {g.alloc(120): slot for slot in (5, 6, 8, 10, 11)}
    for resource, slot in banks.items():
        g.put(ctrl + 368 + 4 * slot, resource)
    for pc in (0x3F8634, g.get(vt + 784), g.get(vt + 212)):
        if pc not in g.traps:
            g.stub(pc, lambda *_: 0)

    # GU's unmodified forward roll still owns its MSS. Skip unrelated commands.
    data = next(zlib.decompress(raw) for name, _, raw in quest_entries("../com/com.arc")
                if name == rb"sound\call\pl\pl_cmn")
    bank, ptr = g.alloc(144), g.alloc(len(data))
    g.cpu.mem_write(ptr, data)
    g.put(bank + 100, ptr)
    g.put(bank + 108, ptr + 1040)
    g.put(actor + 12, 1)
    for field, value in ((4, 1), (8, 1), (336, bank), (356, actor)):
        g.put(ctrl + field, value)

    def contacts_only(cpu, *_):
        if g.half(cpu.reg_read(arm.UC_ARM_REG_R2)) not in (0x167, 0x168):
            cpu.reg_write(arm.UC_ARM_REG_PC, cpu.reg_read(arm.UC_ARM_REG_LR))

    g.cpu.hook_add(UC_HOOK_CODE, contacts_only, begin=0x4D74F8, end=0x4D74F8)

    def drain():
        g.run(0x4D5E90, ctrl)
        result = []
        for index in range(64):
            entry = engine + 236 + 36 * index
            if not g.get(entry):
                break
            assert g.get(entry + 20) == g.get(entry + 28) == actor
            result.append((banks[g.get(entry + 32)], g.get(entry + 16)))
            g.put(entry, 0)
        return sorted(result)

    return drain


def replay(elf, plugin, weapon, vt, contacts):
    g, actor, change, update = scene(elf, plugin, weapon, vt)
    inputs, clock = g.alloc(40), g.alloc(128)
    g.put(0x2126764, clock)
    drain = audio(g, actor, vt)

    def load(_, kind, path, flags):
        if kind != 0x2125210:
            return 0
        nx = PLUGINS / plugin / "dist" / plugin / "romfs/nativeNX"
        data = (nx / (g.string(path).replace("\\", "/") + ".lmt")).read_bytes()
        size = 8 + 4 * struct.unpack_from("<H", data, 6)[0]
        resource, head = g.alloc(112), g.alloc(size)
        g.cpu.mem_write(head, data[:size])
        g.put(resource + 80, 1)
        g.put(resource + 100, head)
        return resource

    manager, table, loader = (g.alloc(n) for n in (16, 52, 4))
    g.put(0x2126A64, manager)
    g.put(manager, table)
    g.put(table + 48, loader)
    g.stub(loader, load)
    for pc in (0x27E608, 0x53A06C):
        g.cpu.hook_del(g.traps.pop(pc))
    g.stub(0x27E608, lambda *_: int(g.half(actor + 5136) >= 48))
    g.stub(0x957400, lambda model, r, index, _: g.put(model + 3844 + 4 * index, r))
    g.stub(0x954640, lambda model, layer, packed, _: g.put(model + 1204, packed) or 1)

    def tick(frame, last):
        g.cpu.mem_write(actor + 1276, struct.pack("<3f", frame + dt, frame, last))
        if update:
            g.run(update, actor, inputs)
        return drain()

    for dt in (1, 2):
        for field in (actor + 28, clock + 104):
            g.cpu.mem_write(field, struct.pack("<f", dt))
        change(1, 0)
        g.put(actor + 1204, 0)
        assert not tick(0, 60)
        change(1, 6)
        g.cpu.mem_write(actor + 5, b"\x02")
        g.put(actor + 4192, 1)
        g.put(actor + 1204, g.run(ENCODE, actor, 28))
        assert g.half(actor + 1204) == 28, (plugin, dt, hex(g.half(actor + 1204)))
        assert [(f, q) for f in range(0, 54, dt) if (q := tick(f, 60))] == [
            (4, [(10, 23)]), (20, [(5, 14)]), (46, [(10, 20)]), (52, [(5, 14)])]
        if not plugin:
            continue
        source, sides, actions = MOVES[weapon]
        moves = [(5004, 1004), *enumerate(sides, 5012), *actions]
        moves.extend((brake, clip) for brake, clip, _, _ in SPRINTS[plugin])
        for request, clip in moves:
            lmt, last = brake_motion(plugin, clip)
            offset, = struct.unpack_from("<I", lmt, 8 + 4 * (clip % 100))
            loop, = struct.unpack_from("<i", lmt, offset + 12)
            events = contacts(source, clip)
            change(1, 0)
            g.put(actor + 1204, 0)
            assert not tick(0, last)
            g.put(actor + 4192, 1)
            if request >= 5000:
                change(*((2, 0) if request == 5004 else (1, 6)))
                g.cpu.mem_write(actor + 5, b"\x02")
                g.put(actor + 1204, g.run(ENCODE, actor, request))
            else:
                change(*custom(request))
                g.put(actor + 5136, 100)
                g.cpu.mem_write(inputs + 34, struct.pack("<H", 100))
                if weapon == 8:
                    g.put(actor + 13100, 100)
            for start, material in [(0, 1)] + ([(loop, 2)] if loop >= 0 else []):
                g.put(actor + 4192, material)
                previous = start - 1
                for f in range(start, last, dt):
                    queue = tick(f, last)
                    context = (plugin, dt, clip, f, material)
                    packed = g.half(actor + 1204)
                    assert packed >= 0x800 and packed & 127 == clip % 100, (context, hex(packed))
                    expected = sorted(
                        (9 + material, 10 * (material + 1) + cue) if kind == 1
                        else {0: (5, 14), 3: (8, 16), 4: (6, 14)}[cue]
                        for time, kind, cue in events if previous < time <= f
                    )
                    assert queue == expected, (context, queue, expected)
                    if queue and request == 5004:
                        assert not tick(f, last), context
                    previous = f
            g.put(actor + 5136, 0)
            g.cpu.mem_write(inputs + 34, bytes(2))
    print(plugin or "SDK alone", "GU contact queue and native roll passed at 30/60 Hz")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mhfdat", type=Path, help="decoded mhfdat.bin")
    contacts = frontier(parser.parse_args().mhfdat.read_bytes())
    elf = (REPO / "research/mhgu/main.elf").read_bytes()
    for plugin, weapon, vt in WEAPONS:
        if not plugin or plugin.endswith("-extreme"):
            replay(elf, plugin, weapon, vt, contacts)
