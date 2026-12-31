"""Compare FZ's sampled sheathe clock and GU's actual w07 blade transforms."""
import math
import struct
import zlib

from unicorn import arm_const as arm
from verify_port import MEM, NX, REPO, Machine
from verify_style import ENCODE, boot, character_save, hunters, load_registered_style, quest_arc, quest_entries
from gu_replay import motion_loader


def bits(value):
    return struct.unpack("<I", struct.pack("<f", value))[0]


def s0(cpu):
    return struct.unpack("<f", struct.pack("<I", cpu.reg_read(arm.UC_ARM_REG_S0)))[0]


def frontier():
    fz = Machine(REPO / "research/mhfz/eboot.bin.elf", True)
    actor, rig, joint = (MEM + i for i in (0x1000, 0x5000, 0x7000))
    fz.put(0x82C3B320, MEM + 0x10000)
    fz.c.mem_write(actor, b"\1\0\0\7")
    fz.c.mem_write(actor + 812, struct.pack("<H", 1003))
    fz.c.mem_write(actor + 834, struct.pack("<H", 1))
    fz.put(actor + 1656, rig)
    for offset in (36, 68):
        fz.put(rig + offset, joint)
    fz.put(joint + 208, joint)
    fz.trap(0x8182D384, lambda _, flag, *__: int(flag == 0x4000000))
    for pc in (0x8182D39E, 0x81007BCE):
        fz.trap(pc, lambda *_: 0)

    # Capture the sampler input, then let the Vita code advance its clock and choose the grip.
    poses = []
    fz.trap(0x81008020, lambda *_: poses.append(s0(fz.c)))
    fz.c.mem_write(actor + 476, struct.pack("<4f", 46, 2, 0, 66))
    trace = []
    for _ in range(4):
        fz.call(0x81732638, actor)
        clock, = struct.unpack("<f", fz.c.mem_read(actor + 476, 4))
        trace.append((poses[-1], clock, fz.call(0x819070E2, actor, 0, 0)))
    assert trace == [(46, 48, 0), (48, 50, 0), (50, 52, 2), (52, 54, 2)], trace
    print("FZ w07 1003 (sampled pose, clock, grip)", trace)


def skeleton(g, actor, sex):
    # Use GU's parent indices, bind translations and logical joint map for each body.
    arc = quest_arc("w07.arc").parents[1] / f"com/{sex}/719/body.arc"
    mod = next(zlib.decompress(raw) for _, kind, raw in quest_entries(arc) if kind == 0x58A15856)
    count, = struct.unpack_from("<H", mod, 6)
    bones, = struct.unpack_from("<I", mod, 0x24)
    remap = bones + count * (24 + 64 + 64)
    model, joints, order, mapping = (g.alloc(n) for n in (544, count * 160, count, 256))
    g.put(actor + 240, model)
    g.put(actor + 1168, count)
    g.put(actor + 1172, joints)
    g.put(actor + 1176, mapping)
    g.put(actor + 1180, order)
    g.put(actor + 1188, 1)
    g.put(actor + 1504, g.alloc(count * 52))
    g.put(actor + 3840, g.alloc(count * 64))
    g.cpu.mem_write(mapping, mod[remap:remap + 256])
    g.cpu.mem_write(order, bytes(range(count)))
    g.put(model + 104, count)
    g.put(model + 108, g.alloc(count * 24))
    g.cpu.mem_write(g.get(model + 108), mod[bones:bones + 24 * count])
    for i in range(count):
        bone = bones + i * 24
        j = joints + i * 160
        g.put(g.get(actor + 3840) + 64 * i, 0xFFFFFFFF)
        g.cpu.mem_write(j + 80, mod[bone + 12:bone + 24])
        g.cpu.mem_write(j + 96, struct.pack("<8f", 0, 0, 0, 1, 1, 1, 1, 0))
        g.cpu.mem_write(j + 145, mod[bone + 1:bone + 2])
    g.cpu.mem_write(actor + 176, struct.pack("<16f", 0, 0, -1, 0, 0, 1, 0, 0, 1, 0, 0, 0, 101, 5, 302, 1))


def scene(sex, content):
    g = boot((REPO / "research/mhgu/main.elf").read_bytes(), character_save({7: 12}), ("registry",))
    if content:
        load_registered_style(g, NX / "plugins/long_sword_extreme.nro")
    actor, equipment, _ = hunters(g)
    g.put(actor, 0x174CF64)
    g.put(actor + 12, 1)
    g.cpu.mem_write(equipment + 1236, b"\7")
    g.cpu.mem_write(equipment + 1240, bytes([int(sex == "f")]))
    g.cpu.mem_write(actor + 9478, struct.pack("<H2xH", 1, 2))
    skeleton(g, actor, sex)
    for pc, fn in ((0x13EFDE8, math.sin), (0x13EFDF4, math.cos), (0x13EFDDC, math.sqrt)):
        def evaluate(*_, fn=fn):
            g.cpu.reg_write(arm.UC_ARM_REG_S0, bits(fn(s0(g.cpu))))
        g.stub(pc, evaluate)
    g.stub(0x13F0ED4, lambda lo, hi, *_: bits(lo + (hi << 32)))
    g.stub(0x13EFF80, lambda *_: 1)
    g.stub(0x13EFF8C, lambda p, *_: g.put(p, 1))
    g.stub(0x7AEDCC, lambda dti, *_: dti)  # uPlWeapon type registration
    for pc in (0x13EFDA0, 0x887648, 0x887660):
        g.stub(pc, lambda *_: 0)
    g.run(0x3094D4)  # GU's alternate carry rows
    g.cpu.mem_write(0x191EA70, struct.pack("<4f", 0, 0, 0, 1))
    g.cpu.mem_write(0x191E860, struct.pack("<4f", 1, 1, 1, 0))

    load = motion_loader(g)
    files = {}
    for group, bank in ((0, 15), (4, 14)):
        resource = load((NX / f"player/mot/frontier_ls/{group}.lmt").read_bytes())
        files[rf"player\mot\frontier_ls\{group}"] = resource
        g.put(actor + 3844 + 4 * bank, resource)
    retail = next(zlib.decompress(raw) for name, kind, raw in quest_entries("w07.arc")
                  if kind == 0x76820D81 and name.endswith(rb"\w07"))
    g.put(actor + 3844 + 5 * 4, load(retail))
    manager, vt, request = (g.alloc(n) for n in (4, 52, 4))
    g.put(0x2126A64, manager)
    g.put(manager, vt)
    g.put(vt + 48, request)
    g.stub(request, lambda _, kind, path, __: files.get(g.string(path), 0) if kind == 0x2125210 else 0)
    return g, actor


def part(g, actor, hand):
    p = g.alloc(5152)
    # 307698 sets the uPlWeapon vtable and clears only the Euler-order
    # halfword of the parent transform mode initialized by 8A7668.
    g.put(p, 0x1752088)
    g.put(p + 56, 0x30000)
    g.put(p + 12, 1)
    g.put(p + 48, actor)
    g.put(p + 240, g.alloc(128))
    g.put(p + 5072, g.run(0x277830, 0, 7, hand))
    return p


def play(g, actor, packed):
    g.put(actor + 1204, 0xFFFF)
    for reg, value in ((arm.UC_ARM_REG_S0, 0), (arm.UC_ARM_REG_S1, 0), (arm.UC_ARM_REG_S2, 1)):
        g.cpu.reg_write(reg, bits(value))
    g.run(0x954640, actor, 0, packed, 0)
    assert g.half(actor + 1204) == packed


def sample(g, actor, frame=None):
    if frame is not None:
        g.put(actor + 28, bits(1))
        g.put(actor + 1276, bits(frame))
    expected = g.get(actor + 1276)
    g.run(0x951168, actor)  # GU layer binding, compressed track sampling and clock
    g.run(0x94E2A4, actor, g.get(actor + 1180), g.get(actor + 1168), 0)
    g.run(0x280984, actor)  # equipment events
    assert g.get(actor + 1280) == expected
    return struct.unpack("<f", g.cpu.mem_read(actor + 1280, 4))[0]


def world(g, actor, p, *, native=False):
    pc = (g.originals if native else g.hooks)[0x3078B8]
    g.run(pc, p, actor, g.get(p + 5072))
    g.run(0x8A8384, p)  # part local pose
    g.run(0x8A8448, p)  # attach to the animated hunter joint and apply scale
    return struct.unpack("<16f", g.cpu.mem_read(p + 176, 64))


def step_size(a, b):
    # Measure rotation independently of scale. Use the same point 230 units
    # along the blade's local Z axis on all models, not a model-specific vertex.
    def direction(m):
        return [x / math.hypot(*m[8:11]) for x in m[8:11]]

    def tip(m):
        return [m[i + 12] + 230 * m[i + 8] for i in range(3)]

    angle = math.degrees(2 * math.asin(math.dist(direction(a), direction(b)) / 2))
    return angle, math.dist(tip(a), tip(b))


def playback_rates(g, actor, blade, packed):
    # Let GU advance the playhead. At 30 Hz with Quick Sheathe the sampled
    # pose jumps directly from 47.6 to 50.4, never visiting the event frame.
    for delta, rate in ((1, 1), (2, 1), (1, 1.4), (2, 1.4), (1, 1.25)):
        play(g, actor, packed)
        g.put(actor + 28, bits(delta))
        g.put(actor + 1292, bits(rate))
        previous = None
        for _ in range(56):
            frame = sample(g, actor)
            if frame < 39:
                continue
            pose = world(g, actor, blade)
            assert g.get(blade + 52) == (12 if frame < 49 else 2), (frame, delta, rate)
            if previous:
                turn, travel = step_size(previous, pose)
                assert turn < 12 * delta * rate and travel < 43 * delta * rate, (frame, turn, travel)
                assert math.hypot(*pose[8:11]) <= math.hypot(*previous[8:11]) + .001
            previous = pose
            if frame >= 52:
                break
        else:
            raise AssertionError((delta, rate, frame))


def replay(sex, content=True):
    g, actor = scene(sex, content)
    blade, stock, sheath, reference = (part(g, actor, hand) for hand in (0, 0, 1, 1))
    g.put(actor + 9120, blade)
    g.put(actor + 9124, sheath)
    packed = g.run(ENCODE, actor, 5003)
    assert packed == (0xF03 if content else 0x503), hex(packed)
    for carry in (0, 1):
        for p in (blade, stock, sheath, reference):
            g.put(p + 5112, carry)
        play(g, actor, packed)
        before, after = {}, {}
        for f in range(39, 54):
            sample(g, actor, f)
            assert world(g, actor, sheath) == world(g, actor, reference, native=True)
            before[f] = world(g, actor, stock, native=True)
            after[f] = world(g, actor, blade)
            assert g.get(blade + 52) == (12 if f < 49 else 2)
            if not content or f <= 41 or f >= 49:
                assert after[f] == before[f], (sex, carry, f)
        if not content:
            continue
        old = step_size(before[48], before[49])
        new = step_size(after[48], after[49])
        assert old[0] > 23 and old[1] > 80 and new[0] < 7 and new[1] < 22, (old, new)
        playback_rates(g, actor, blade, packed)
        print(f"GU w07 {sex} carry {carry}, 48->49: {old[0]:.2f} -> {new[0]:.2f} degrees, "
              f"blade probe {old[1]:.2f} -> {new[1]:.2f}")
    if not content:
        print("GU w07 SDK alone matches both native carry types")
        return
    play(g, actor, packed)
    sample(g, actor, 48)
    # Force a hit interruption, equipment change, unmapped torso and a stale
    # primary part. Each must restore the native pose on that very update.
    for address, value in ((actor + 9478, struct.pack("<H2xH", 64, 6)),
                           (g.get(actor + 5060) + 1236, b"\0"),
                           (g.get(actor + 1176) + 2, b"\xff"),
                           (blade + 5072, struct.pack("<I", 10))):
        assert world(g, actor, blade) != world(g, actor, stock, native=True)
        original = bytes(g.cpu.mem_read(address, len(value)))
        g.cpu.mem_write(address, value)
        g.put(stock + 5072, g.get(blade + 5072))
        assert world(g, actor, blade) == world(g, actor, stock, native=True), hex(address)
        g.cpu.mem_write(address, original)
        g.put(stock + 5072, g.get(blade + 5072))
    sprint = g.run(ENCODE, actor, 0x10000 + 1412)
    assert sprint & 0xFF7F == 0xE0C
    for other in (0x503, sprint):
        play(g, actor, other)
        for f in (42, 48, 49, 50):
            sample(g, actor, f)
            assert world(g, actor, blade) == world(g, actor, stock, native=True)
    print("GU w07 30/60 Hz, faster playback, interrupted and unrelated sockets passed")


if __name__ == "__main__":
    frontier()
    replay("m", content=False)
    for sex in "mf":
        replay(sex)
