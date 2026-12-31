"""Compare Vita thunderbug flights with GU's ARM world contacts and hunter receiver."""
import argparse
import math
import re
import struct
import ast
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from verify_identity import ROOT, Game, SDK_NRO, bind_atan2, boot, load_attack_shapes, member, observe_monster_audio
from monster_effect_routes import effect_routes
from monster_network import MonsterLink
from unicorn import UC_HOOK_CODE, arm_const as arm


def quest_game():
    g = Game((ROOT / "research/mhgu/main.elf").read_bytes())
    g.put(0x2126764, g.alloc(128))  # Model effect initialization reads the clock.
    # GU normally constructs the abstract uFestaEnemy DTI during startup.
    name = g.alloc(32)
    g.cpu.mem_write(name, b"uFestaEnemy\0")
    g.run(0x7AEDCC, 0x18533F8, name, 0, 51904, 0, 1, 0)
    g.put(0x18533F8, 0x17351C4)
    return g


def check_lightning_tiles(plugin, arc, sdk, core, children, dome):
    sys.path.insert(0, str(ROOT / "plugins/great-sword-extreme/tests"))
    from verify_native_fx import SUBMIT_MODEL, emit_model_layer, model_renderer

    g = quest_game()
    from verify_style import BIRTH_MODEL, ADVANCE_MODEL
    g.inline_hooks = g.inline_hooks | {SUBMIT_MODEL, BIRTH_MODEL, ADVANCE_MODEL}
    g.grid_hooks = g.grid_hooks | {BIRTH_MODEL, ADVANCE_MODEL}
    for path, address in ((sdk, 0x9000000), (plugin, 0xA000000)):
        boot(g, ElfImage(path) if path.read_bytes().startswith(b"\x7fELF") else path, address)
    # The monster must install Frontier model draws even in a monster-only setup.
    assert SUBMIT_MODEL in g.hooks, g.logs[-8:]
    g.originals = {SUBMIT_MODEL: g.trampolines[SUBMIT_MODEL]}
    with TemporaryDirectory() as directory:
        root = Path(directory)
        for name in (f"tile{children.start}", "m13", "m32827", "m33052",
                     "m25", "m29", "m34", "m35", "m36", "m37", "m32768"):
            mesh = root / f"effect/frontier_em057_11/{name}.mod"
            mesh.parent.mkdir(parents=True, exist_ok=True)
            mesh.write_bytes(member(arc, rf"effect\frontier_em057_11\{name}", 0x58A15856))
        tex = member(arc, rf"effect\frontier_em057_11\tile{children.start}", 0x241F5DEB)
        dimensions, = struct.unpack_from("<I", tex, 8)
        assert (dimensions >> 6 & 8191, dimensions >> 19, dimensions & 63) == (128, 128, 7)
        base = 20 + 7 * 4

        def coverage(x, y):
            bx, yy = x * 4, y % 8
            gob = (bx // 64) * 16 + y // 8
            index = (512 * gob + bx % 64 // 32 * 256 + yy // 2 * 64
                     + bx % 32 // 16 * 32 + yy % 2 * 16 + bx % 16)
            return tex[base + index + 3]

        # The source tiles have different alpha levels. Check the centers
        # against the four positions in the source map as well as the gutters.
        tiles = []
        centers = []
        for x, y in ((0, 0), (64, 0), (0, 64), (64, 64)):
            assert all(coverage(x + k, y) == coverage(x, y + k) == 0 for k in range(64))
            pixels = tuple(coverage(x + i, y + j) for j in range(2, 50) for i in range(2, 50))
            tiles.append(pixels)
            centers.append(coverage(x + 26, y + 26))
        assert len(set(tiles)) == 4
        assert centers == [240, 192, 90, 193], centers

        load, camera, draw = model_renderer(g, root, depth_scene=True)
        data = member(arc, rf"effect\frontier_em057_11\e{children.start}")
        expected = [(0., 0.), (.5, 0.), (.5, 0.), (0., .5),
                    (0., .5), (.5, .5), (.5, .5), (.5, .5)]
        for frame, uv in enumerate(expected, 1):
            packet, = draw(emit_model_layer(g, load, data, frame))
            assert math.dist(packet.uv, uv) < 1e-6, (frame, packet.uv, uv)
        target = g.alloc(672)
        depth = g.alloc(48)
        g.put(draw.context + 480, target)
        for layer in (*core, *children):
            data = member(arc, rf"effect\frontier_em057_11\e{layer}")
            gen = emit_model_layer(g, load, data, 6)
            g.put(target + 640, 0)
            packet, = draw(gen)
            assert packet.flags & 0x18 == 0 and packet.volume == 0, (layer, packet)
            g.put(target + 640, depth)
            soft, = draw(gen)
            assert soft.volume == 250 and soft._replace(volume=0, category=packet.category) == packet
        g.put(target + 640, 0)

        def moving_packets(layer, frames=18):
            data = member(arc, rf"effect\frontier_em057_11\e{layer}")
            unit = g.alloc(528)
            g.run(0x9B8DF8, unit)
            g.put(unit + 244, load(data))
            assert g.run(0x9BDA64, unit) == 1
            gen = g.get(unit + 496)
            g.put(unit + 272, 1)
            history = []
            for frame in range(1, frames + 1):
                g.cpu.mem_write(unit + 288, struct.pack(
                    "<16f", 1,0,0,0, 0,1,0,0, 0,0,1,0, 20. * frame,0,0,1))
                g.run(0x9B9668, unit)
                g.run(0xA5A48C, gen)
                g.run(0x9B975C, unit)
                g.run(0xA94C10, gen)
                history.append((frame, 20. * frame, draw(gen)))
            return history

        # Attached repeating child layers emit natively and track the moving uEffectUnit.
        prev_x = None
        for frame, x, packets in moving_packets(children.start):
            assert len(packets) == 1, (children.start, frame, len(packets))
            px = packets[0].position[0]
            assert abs(px - x) < 25., (children.start, frame, packets[0].position, x)
            if prev_x is not None:
                assert 18. < px - prev_x < 22., (frame, prev_x, px)
            prev_x = px
        for frame, x, packets in moving_packets(children.start + 1):
            expected_count = 2 if frame in (9, 10, 17, 18) else 1
            assert len(packets) == expected_count, (children.start + 1, frame, len(packets))
            assert all(abs(p.position[0] - x) < 25. for p in packets), (frame, packets, x)
        late = moving_packets(children.start + 3)
        for frame, _, packets in late[:4]:
            assert len(packets) == 0, (children.start + 3, frame, len(packets))
        for frame, x, packets in late[4:]:
            if frame <= 11 or frame >= 13:
                assert len(packets) >= 1, (children.start + 3, frame, len(packets))
            assert all(abs(p.position[0] - x) < 25. for p in packets), (frame, packets, x)
        # All 25 authored layers in 1233:0. Sample the same native unit
        # at two camera distances. Keep alpha, blend, depth and fog separate.
        g.put(target + 640, depth)
        assert len(dome) == 25
        seen, volumes, subtract = set(), 0, 0
        for layer in dome:
            data = member(arc, rf"effect\frontier_em057_11\e{layer}")
            model = 48 + (struct.unpack_from("<I", data, 52)[0] >> 8)
            mesh = int(data[model + 80:model + 116].split(b"\0")[0].split(b"\\m")[-1])
            wait, = struct.unpack_from("<I", data, 48 + struct.unpack_from("<I", data, 64)[0] + 100)
            gen = emit_model_layer(g, load, data, wait + 4)
            frames = []
            for distance in (500., 2400.):
                g.cpu.mem_write(camera + 56, struct.pack("<f", distance))
                g.cpu.mem_write(camera - 64 + 56, struct.pack("<f", -distance))
                packets = draw(gen)
                # The shared m0 is a transparent 6000-frame controller.
                assert bool(packets) == (mesh != 32768), (layer, mesh, distance)
                if mesh == 32768:
                    assert g.get(g.get(gen + 176) + 260) >> 24 == 0
                for packet in packets:
                    assert not packet.flags & 0x18
                    assert bool(packet.flags & 0x1000) == (mesh not in (29, 32768)), (mesh, packet)
                    assert packet.volume == (250 if mesh in (25, 29) else 0)
                    if packet.alpha == 255 and not packet.volume:
                        assert packet.category == 17
                frames.append([(p.rgb, p.alpha, p.blend, p.flags, p.volume) for p in packets])
            assert frames[0] == frames[1], (layer, mesh, frames)
            seen.add(mesh)
            if packets:
                volumes += bool(packets[0].volume)
                subtract += packets[0].blend == 6
        assert seen == {25, 29, 34, 35, 36, 37, 32768} and (volumes, subtract) == (8, 1)
        print("GU 1233:0 dome: 25 layers at 500/2400, 8 volumes, 1 reverse subtract and per-mesh fog passed")
    print("GU ARM shell 7: four isolated mipmapped tiles, repeating attached children, and one draw per authored layer")


def bits(f):
    return int.from_bytes(struct.pack("<f", f), "little")


class ElfImage:
    """Game.load opens a path with segments in virtual-address order and MOD0."""
    def __init__(self, elf):
        data = elf.read_bytes()
        image = bytearray()
        for i in range(struct.unpack_from("<H", data, 44)[0]):
            kind, offset, va, _, length, _, _, _ = struct.unpack_from("<8I", data, 52 + 32 * i)
            if kind == 1:
                image.extend(bytes(va - len(image)))
                image.extend(data[offset:offset + length])
        self.directory = TemporaryDirectory()
        self.path = Path(self.directory.name) / elf.stem
        self.path.write_bytes(image)

    def __fspath__(self):
        return str(self.path)

    def read_bytes(self):
        return self.path.read_bytes()


def observe_particles(g):
    emitted, stopped = [], []
    cache, methods, load, pel, handle = (g.alloc(256) for _ in range(5))
    g.put(0x188A0D4, g.alloc(128))
    g.put(0x2126F48, g.alloc(128))
    g.put(0x2126A64, cache)
    g.put(cache, methods)
    g.put(methods + 48, load)
    g.put(pel + 80, 1)
    g.stub(load, lambda *_: pel)
    g.stub(0x3268D8, lambda *_: handle)
    pool = 0xD000000
    # No particle recycling in this fixture. Keep addresses distinct for
    # parent/child release checks across all owner and guest passes.
    capacity = 0x1000000
    g.cpu.mem_map(pool, capacity)
    units = iter(range(pool, pool + capacity - 415, 416))
    g.stub(0x3288C4, lambda n, *_: next(units) if n == 416 else 0)
    for addr in (0x32A104, 0x328900, 0x326C78):
        g.stub(addr, lambda *_: 0)
    g.stub(0x32A400, lambda unit, mode, *_: stopped.append(unit) if mode == 1 else 0)

    def emit(_, unit, *unused):
        selector = g.get(g.cpu.reg_read(arm.UC_ARM_REG_SP))
        pos = struct.unpack("<3f", g.cpu.mem_read(unit + 304, 12))
        emitted.append((unit, selector, pos))
        return 1
    g.stub(0x3267D0, emit)
    return emitted, stopped


def vita_flights(emd, sdt):
    """Run the Vita pose callbacks, shell constructors, flight and active-window clocks."""
    from verify_body_callbacks import machine

    cpu = machine((ROOT / "research/mhfz/eboot.bin.elf").read_bytes())
    obj, actor, data, stack, stop, pool, table = (
        0x1000000 + off for off in (0, 0x1000, 0x3000, 0x8000, 0x9000, 0x10000, 0x40000))
    cpu.mem_map(obj, 0x40000 + ((len(sdt) + 4095) & ~4095))

    def read(p, fmt):
        return struct.unpack("<" + fmt, cpu.mem_read(p, struct.calcsize("<" + fmt)))

    def put(p, fmt, *args):
        cpu.mem_write(p, struct.pack("<" + fmt, *args))

    def reg(i):
        return cpu.reg_read(arm.UC_ARM_REG_R0 + i)

    def ret(value=0):
        cpu.reg_write(arm.UC_ARM_REG_R0, value)
        cpu.reg_write(arm.UC_ARM_REG_PC, cpu.reg_read(arm.UC_ARM_REG_LR))

    def hook(pc, fn):
        cpu.hook_add(UC_HOOK_CODE, lambda *_: fn(), begin=pc, end=pc)

    def call(pc, *args):
        for i, arg in enumerate(args):
            cpu.reg_write(arm.UC_ARM_REG_R0 + i, arg)
        cpu.reg_write(arm.UC_ARM_REG_SP, stack)
        cpu.reg_write(arm.UC_ARM_REG_LR, stop | 1)
        cpu.emu_start(pc | 1, stop, count=100000)
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == stop, (hex(pc), hex(cpu.reg_read(arm.UC_ARM_REG_PC)))

    def allocate():
        p = pool + 0x400 * len(shells)
        if clip in (156, 164):
            assert read(actor + 164, "I") == ({156: 7106, 164: 58417}[clip],)
        cpu.mem_write(p, bytes(0x400))
        put(p, "H", 1)
        put(p + 28, "I", p + 0x200)
        shells.append(p)
        ret(p)

    def joint():
        joints.append(reg(1))
        for i, v in enumerate((100., 200., 300.)):
            cpu.reg_write(arm.UC_ARM_REG_S0 + i, bits(v))
        ret()

    # Relocate just the family-146 directory, shape pointers and EMD action rows.
    word = lambda p: struct.unpack_from("<I", emd, p)[0]
    start = word(word(12) + 192 * 146 + 176)
    cpu.mem_write(data, emd[start:start + 8000])
    put(obj + 0x200 + 176, "I", data)
    hook(0x8189604A, lambda: ret(obj + 0x200))
    cpu.mem_write(table, sdt)
    family = next(p for p in range(table, table + len(sdt), 28) if read(p + 2, "H") == (146,))
    for offset in (8, 12, 16, 20):
        put(family + offset, "I", table + read(family + offset, "I")[0])
    for idx in (1, 5):
        ptr = read(family + 16, "I")[0] + 32 * idx
        put(ptr, "I", table + read(ptr, "I")[0])
    hook(0x81898A2C, lambda: ret(family))
    hook(0x81DBAD70, allocate)
    hook(0x823D2010, lambda: cpu.mem_write(reg(0), bytes(cpu.mem_read(reg(1), reg(2)))) or ret(reg(0)))
    hook(0x823D2000, lambda: cpu.mem_write(reg(0), bytes([reg(1)]) * reg(2)) or ret(reg(0)))
    hook(0x816B0A9E, lambda: ret(int(reg(0) == 146 and reg(1) == 11)))
    hook(0x81D97404, joint)
    hook(0x8170469E, lambda: (cpu.reg_write(arm.UC_ARM_REG_S0, bits(floor)), ret()))
    hook(0x81919D28, lambda: ret(0xffff))
    for pc in (0x811505E2, 0x81D96E4E, 0x81E1832C, 0x81E17EEC, 0x81E184A4, 0x81E186F4,
               0x81F49A36, 0x81F49AB6, 0x81677B1C, 0x816A141A, 0x818DDBB4, 0x818DDD36,
               0x81EC5B28, 0x81F495F4, 0x81F497FC, 0x81B35D7E, 0x818DCF20, 0x81F1A07C,
               0x81F1A0E4, 0x818543D8, 0x8166D520):
        hook(pc, ret)
    put(obj, "II", 0x82B1F974, actor)
    put(obj + 48, "II", actor, actor + 5)
    put(actor, "4B", 1, 1, 0, 146)
    put(actor + 16, "B", 1)
    put(actor + 2726, "B", 1)
    put(actor + 3268, "BB", 3, 100)
    hook(0x81699812, lambda: ret(obj + 0x300))
    for pc in (0x816A135C, 0x816A13D6):
        hook(pc, ret)
    put(actor + 3452, "I", obj)
    put(0x82C3B320, "I", obj + 0xa000)
    floor = 0.
    shells, joints = [], []

    # Stop at the hunter damage routine. Run 816FE058's real shape dispatch,
    # sphere/capsule math and history-independent eligibility checks.
    hunter = obj + 0xb000

    def hurtbox():
        x, y, z = probe
        put(reg(1), "7f", x, y - 3., z, x, y + 3., z, 2.)
        ret()

    hook(0x8182DDD4, hurtbox)
    hook(0x8182B166, ret)
    hook(0x816F3816, ret)
    hook(0x816F5B3E, lambda: cpu.reg_write(arm.UC_ARM_REG_PC, stop | 1) or hits.append(probe))

    def step(p):
        # 816D9DB0 main loop, independently covered by verify_detached:
        # hunter clock, shell update (including retirement), then hunter test.
        put(0x83AC1AA8, "I", p)
        call(0x817006A6)
        call(0x81E1B136, p)
        return read(p + 15, "B") == (2,)

    # Monster speed for the ordinary enraged case (+2929 = 0). Use the
    # actual pose increment in 816B4DD2 and the main layer's 817327EE
    # addition, outside blending and the optional map speed modifier.
    def block(start, end, r4):
        cpu.reg_write(arm.UC_ARM_REG_R4, r4)
        cpu.reg_write(arm.UC_ARM_REG_SP, stack)
        cpu.emu_start(start | 1, end, count=1000)
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == end

    # 81E19760 zero-extends -272 before converting to radians. Check
    # the exact Vita sinf/cosf used repeatedly on the clockwise paths.
    theta = struct.unpack("<f", struct.pack("<f", math.tau))[0] * 65264 / 65536
    for fn, value in ((0x81FFE1FA, 0xBCD59ACE), (0x81FFE204, 0x3F7FE9B8)):
        cpu.reg_write(arm.UC_ARM_REG_S0, bits(theta))
        call(fn)
        assert cpu.reg_read(arm.UC_ARM_REG_S0) == value
    traces = {}
    for clip, first, last in ((151, 0, 75), (156, 0, 110), (164, 0, 70),
                              (193, 0, 95), (193, 26, 95), (178, 0, 170)):
        shells.clear()
        put(actor + 812, "H", 1000 + clip)
        if clip != 164:
            put(actor + 164, "I", 0)
            put(obj + 86, "H", 0)
        launches = []
        put(actor + 476, "ffffI", first, 0., 0., 310., 0)
        cpu.reg_write(arm.UC_ARM_REG_R0, 146)
        cpu.reg_write(arm.UC_ARM_REG_R1, actor)
        block(0x81B4159E, 0x81B4160C, obj)
        assert read(actor + 2848, "f") == (1.25,)
        for i in range(1 + int((last - first) / 2.5)):
            block(0x816B4DA0, 0x816B4DE2, actor)
            now, stride = read(actor + 476, "ff")
            assert (now, stride) == (first + i * 2.5, 2.5)
            before = len(shells)
            call(0x81D97F38, obj, actor)
            if len(shells) != before:
                assert joints[-1] == {151: 25, 178: 1}.get(clip, 4)
                launches.extend([now] * (len(shells) - before))
                if clip in (156, 164, 178):
                    assert read(actor + 164, "I")[0] == {156: 7106, 164: 57124, 178: 48008}[clip]
                if clip == 178:
                    break
            block(0x817327EE, 0x8173280A, actor)
        assert len(launches) == {151: 8, 156: 12, 164: 12, 193: 30, 178: 18}[clip]
        if clip != 193:
            stamp = {151: 70., 156: 87.5, 164: 62.5, 178: 167.5}[clip]
            assert set(launches) == {stamp}
        if clip == 156:
            assert read(actor + 164, "I") == (9690,)
        if clip == 178:
            # verify_detached replays the full 2/20 windows. A shape pointer
            # alone does not make 81E18BA2's ground follower dangerous.
            parent = shells[0]
            assert not step(parent)
            child = shells[-1]
            assert read(child + 6, "H") == (3,) and not step(child)
            shape, = read(parent + 160, "I")
            assert shape and read(child + 160, "I") == (shape,)
            assert read(parent + 108, "H") == (10,)
            assert read(child + 106, "HH") == (0, 0) and read(child + 236, "f") == (0.,)
            continue
        paths = traces[clip, first] = []
        for index, (p, stamp) in enumerate(zip(shells, launches)):
            assert read(p + 344, "I")[0] & 0xe == 8
            assert read(p + 6, "H") == (7,)
            life = 150 if clip == 151 else 120
            assert read(p + 152, "H") == (life,)
            path = []
            paths.append((stamp, path))
            for age in range(life):
                active = step(p)
                remaining, = read(p + 152, "H")
                assert active == (age > 0 and remaining > 0), (clip, index, age, active, remaining)
                if not remaining:
                    break
                assert remaining == life - age - 1
                path.append(read(p + 56, "3f"))
                if age == 0:
                    assert read(p + 15, "B") == (1,)
                if age == 1:
                    assert read(p + 108, "HH") == (75, 2)
                    assert read(p + 119, "B") == (0x40,)
                    assert read(p + 236, "f") == (1.,)
                    shape, = read(p + 160, "I")
                    assert read(shape, "HH8xf") == (127, 0, 100.)
                    assert read(shape + 40, "H") == (0xffff,)
                if index == 0 and age == 1:
                    hits = []
                    put(p + 68, "3f", *path[0])
                    # Only 151 travels far enough to separate the two
                    # centers by more than the contact radius.
                    for probe in path if clip == 151 else path[1:]:
                        call(0x816FE058, p, actor, hunter)
                    assert hits == [path[1]], hits
            assert read(p + 8, "B") == (2,) and read(p + 152, "H") == (0,)
            if clip == 151:
                assert len(path) == (41 if index % 2 else 67)
            else:
                assert len(path) == (61 if path[0][1] < 150. else 119)
    print("Vita 146: 92 shell-7 paths, hunter sphere, 178 timing and harmless ground follower")
    return traces


def check(plugin, arc, sdk, bindings, vita=None):
    g = quest_game()
    bind_atan2(g)
    g.grid_hooks = g.grid_hooks | {0x178B00}
    g.inline_hooks |= {0x16B15C, 0x178B00}
    boot(g, ElfImage(sdk) if sdk.read_bytes().startswith(b"\x7fELF") else sdk, 0x9000000)
    label = g.alloc(40)
    g.cpu.mem_write(label, b"mhgu::MonsterBehaviorV3\0")
    service = g.run(0x7AEF68, g.run(0x7CBDB4, label, 0xFFFFFFFF) & 0x7FFFFFFF)
    api = g.get(g.get(service + 36))
    register = g.get(api)
    registered = []
    g.cpu.hook_add(UC_HOOK_CODE, lambda c, *_: registered.append(c.reg_read(arm.UC_ARM_REG_R1)),
                   begin=register, end=register)
    program = ElfImage(plugin) if plugin.read_bytes().startswith(b"\x7fELF") else plugin
    boot(g, program, 0xA000000)
    assert registered, (hex(service), hex(api), hex(register), g.logs[-6:])
    hooks, = registered
    action_tick = g.get(hooks + 12)
    actor, status, ctx = g.alloc(52000), g.alloc(24576), g.alloc(8)
    g.put(ctx, actor)
    g.put(ctx + 4, status)
    g.put(actor + 5160, status)
    g.cpu.mem_write(actor + 29728, b"\1")
    g.put(status + 880, 8000)
    g.put(status + 884, 8000)
    g.put(actor + 46576, (11 << 8) | 57)
    g.cpu.mem_write(actor + 46580, bytes([57, 11]))
    roster, clock, manager = g.alloc(256), g.alloc(128), g.alloc(11000)
    g.put(0x18581C8, g.alloc(88))  # Hunter damage tracking (1913D0).
    for cell, address in [(0x1851FE0, roster), (0x2126764, clock), (0x1857830, manager)]:
        g.put(cell, address)
    g.put(roster + 28, actor)
    methods, matrix, get_joint = g.alloc(1312), g.alloc(80), g.alloc(4)
    get_dti, dti = g.alloc(4), g.alloc(64)
    g.put(methods + 20, get_dti)
    g.stub(get_dti, lambda *_: dti)
    parent = g.alloc(4)
    g.put(methods + 304, parent)
    g.stub(parent, lambda *_: 0)
    g.put(actor, methods)
    g.put(methods + 208, get_joint)
    g.put(actor + 1172, matrix)
    g.put(actor + 1176, g.alloc(256))
    # Distinguish the launch joint from every other mapped bone. Keep
    # unrelated markers usable when testing effects and the dash.
    other_joint = g.alloc(80)
    expected_joint = None
    g.stub(get_joint, lambda actor, joint, *_: matrix if expected_joint in (None, joint) else other_joint)
    g.cpu.mem_write(matrix + 48, struct.pack("<3f", 100., 200., 300.))
    g.put(0x21270E0, g.alloc(64))
    floor = 0.
    floor_found = True
    blocked = False

    def terrain(*_):
        g.put(g.get(g.cpu.reg_read(arm.UC_ARM_REG_SP) + 4), bits(floor))
        return int(floor_found)
    g.stub(0x18192C, terrain)
    for clear in (0x13EFDC4, 0x13EFD7C, 0x13EFDAC):
        g.stub(clear, lambda dst, n, *_: g.cpu.mem_write(dst, bytes(n)) or dst)
    for addr in (0x7AF3A0, 0x7AF37C):
        g.stub(addr, g.alloc)
    for addr in (0x887648, 0x887660, 0x16ABAC):
        g.stub(addr, lambda *_: 0)
    hde = member(arc, r"enemy\hit_data\em057_11_attackdata")
    hit_data, rows = g.alloc(112), g.alloc(len(hde))
    g.cpu.mem_write(rows, hde)
    g.put(hit_data + 100, rows)
    g.put(hit_data + 104, rows + 16)
    g.put(actor + 30164, hit_data)
    g.put(actor + 30172, load_attack_shapes(g, member(arc, r"enemy\hit_data\em057_11_hitsize")))

    # Capture the concrete PEL selectors and the position written into each
    # native proof. The effect allocator and renderer are game-owned in a quest.
    binding = bindings.read_text()
    routes = effect_routes(binding)

    def selectors(bank, index):
        return routes[f"{bank}_{index}"]

    def layers(bank, selector):
        result = []
        for layer in selectors(bank, selector):
            efl = member(arc, rf"effect\frontier_em057_11\e{layer}")[48:]
            match = re.search(rb"effect\\frontier_em057_11\\(m|tile)(\d+)\x00", efl)
            mesh = int(match[2]) if match[1] == b"m" else f"tile{int(match[2])}"
            joint, = struct.unpack_from("<I", efl, 16)
            result.append((mesh, struct.unpack_from("<3f", efl, joint + 32),
                           struct.unpack_from("<I", efl, joint + 100)[0]))
        return result

    core, children = selectors(1230, 3), selectors(1230, 4)
    assert [m for m, _, _ in layers(1230, 3)] == [32768 + 59]
    assert [m for m, _, _ in layers(1230, 4)] == [
        f"tile{children.start}", 13, 32768 + 284, 32768 + 284
    ]
    # Moving controllers repeat in GU. World-space bursts must remain one-shot.
    for bank, selector, period in ((1230, 4, 8), (1231, 16, 8), (1233, 12, 10),
                                   (1230, 23, None), (1231, 14, None)):
        for layer in selectors(bank, selector):
            data = member(arc, rf"effect\frontier_em057_11\e{layer}")[48:]
            common = struct.unpack_from("<I", data)[0] >> 8
            loops, _, wait = struct.unpack_from("<3I", data, common + 76)
            assert (loops, wait) == ((0, period - 1) if period else (1, 0)), (bank, selector)
    assert layers(1231, 16)[0][0] == f"tile{selectors(1231, 16).start}"
    ground_children = layers(1231, 14)
    assert [m for m, _, _ in ground_children] == [16, 1, 2, 3, 1, 2, 3]
    assert [delay for _, _, delay in ground_children] == [20, 30, 30, 30, 30, 30, 30]
    for start in (1, 4):
        assert len({p for _, p, _ in ground_children[start:start + 3]}) == 1
    for bank, selector in ((1231, 23), (1233, 13), (1233, 14)):
        assert (22, (0., -50., 0.), 0) in layers(bank, selector)
    assert (41, (0., -100., 0.), 0) in layers(1233, 6)
    for bank, selector in ((1231, 26), (1231, 25), (1233, 7), (1230, 19), (1230, 2), (1230, 26)):
        route_layers = layers(bank, selector)
        assert any(m == 33190 and p == (0., -100., 0.) for m, p, _ in route_layers)
        assert any(m == 33191 and p == (0., -100., 0.) for m, p, _ in route_layers)
    assert layers(1231, 31) == [(25, (0., 100., 0.), 0)]
    emitted, stopped = observe_particles(g)

    def contacts(advance=False):
        g.put(manager + 8224, 0)
        g.run(g.hooks[0x16ABAC], manager)
        hit = g.get(manager + 8224)
        result = {}
        while hit:
            assert hit not in result
            if g.half(hit + 56) != 75:
                hit = g.get(hit + 44)
                continue
            if advance:
                g.run(0x16919C, hit)
            assert g.run(0x169328, hit), (hit, g.get(hit + 92))
            assert g.get(hit + 64) & 0x40
            g.put(manager + 10288, 0)
            assert g.run(g.hooks[0x1696FC], hit) == 1
            kind, radius, *points = struct.unpack("<B3x7f", g.cpu.mem_read(manager + 8240, 32))
            assert (kind, radius) == (1, 100.), (kind, radius)
            result[hit] = tuple(points[:3])
            hit = g.get(hit + 44)
        return result

    motions = ast.literal_eval("[" + re.search(r"const MOTIONS:.*?= &\[(.*?)\];", binding)[1] + "]")
    slots = {clip: next(i + 128 for i, motion in enumerate(motions) if motion[0] == clip)
             for clip in (151, 156, 193, 174, 182, 198, 194, 189, 126, 127)}
    g.stub(0xAFF40, lambda *_: 0)
    # Primary channel is tested separately; world attacks use GU's real HDE/HTS.
    g.stub(0x7DC2C, lambda *_: 0)
    g.stub(0x7E084, lambda *_: 0)
    g.stub(0x49C68, lambda *_: int(blocked))

    def action(group, slot):
        if bytes(g.cpu.mem_read(actor + 29664, 2)) != bytes((group, slot)):
            g.cpu.mem_write(actor + 29666, bytes(g.cpu.mem_read(actor + 29664, 2)))
        g.cpu.mem_write(actor + 29664, bytes((group, slot)))
        g.run(action_tick, ctx, group | slot << 8)

    def begin(clip):
        g.put(clock + 104, 0)
        g.cpu.mem_write(status + 417, b"\0")
        g.cpu.mem_write(actor + 1206, b"\0")
        action(3, slots[clip])

    def sample(clip, frame):
        g.put(actor + 1280, bits(frame))
        action(3, slots[clip])

    def volley(clip, frame):
        begin(clip)
        sample(clip, frame)

    def tick(delta):
        g.put(clock + 104, bits(delta))
        group, slot = g.cpu.mem_read(actor + 29664, 2)
        action(group, slot)

    def hit_floor():
        nonlocal floor
        floor = 10000.
        tick(2.)
        floor = 0.
        assert not contacts()

    worst = {}

    def compare(clip, first, sample, points):
        if vita is None:
            return
        actual = list(points)
        for stamp, path in vita[clip, first]:
            if stamp > sample:
                continue
            age = math.floor((sample - stamp) / 2.5)
            if age == 0 or age >= len(path):
                continue
            assert actual, (clip, first, stamp, age, path[age])
            point = min(actual, key=lambda p: math.dist(p, path[age]))
            error = math.dist(point, path[age])
            worst[clip] = max(worst.get(clip, 0.), error)
            assert error < .1, (clip, first, stamp, age, error, point, path[age])
            actual.remove(point)
        assert not actual, (clip, first, sample, actual)

    # 178 exists in em146_b but is not selected by this quest. Inject only
    # the pose in this guest, retaining GU's action and collision callbacks.
    motion_table = b"".join(struct.pack("<IHBB", start, clip, a, z) for clip, start, a, z in motions)
    copies = [0xA000000 + m.start() + 8 * (slots[151] - 128) + 4
              for m in re.finditer(re.escape(motion_table), program.read_bytes())]
    assert copies
    for address in copies:
        g.cpu.mem_write(address, struct.pack("<H", 178))
    slots[178] = slots[151]

    def scatter_contacts():
        g.put(manager + 8224, 0)
        g.run(g.hooks[0x16ABAC], manager)
        hit = g.get(manager + 8224)
        flying, bolts = {}, {}
        while hit:
            power = g.half(hit + 56)
            if power in (10, 95):
                g.run(0x16919C, hit)
                if g.run(0x169328, hit):
                    serial = g.half(hit + 52)
                    assert g.get(hit + 64) & 0x40 and g.get(hit + 92) == 0
                    g.put(manager + 10288, 0)
                    assert g.run(g.hooks[0x1696FC], hit) == 1
                    kind, radius, *p = struct.unpack("<B3x7f", g.cpu.mem_read(manager + 8240, 32))
                    if power == 10:
                        assert kind == 1 and abs(radius - 120.) < .001
                        flying.setdefault(serial, []).append(tuple(p[:3]))
                    else:
                        assert (kind, radius) == (2, 350.)
                        assert p[3:] == [p[0], p[1] + 1000., p[2]]
                        bolts[serial] = tuple(p[:3])
            hit = g.get(hit + 44)
        return flying, bolts

    expected_joint = 1
    volley(178, 167.25)
    assert not scatter_contacts()[0]
    g.put(status + 84, 48008)  # observed post-turn heading when 81E18BA2 runs
    before = len(emitted)
    sample(178, 167.5)
    sample(178, 167.5)
    units = [u for u, k, _ in emitted[before:] if k == selectors(1231, 15).start]
    assert len(units) == 18
    flights = ast.literal_eval("[" + re.search(r"SCATTER_FLIGHTS: .*?= &\[(.*?)\];", binding)[1] + "]")
    lives = [f[3] for f in flights]
    assert (len(lives), min(lives), max(lives)) == (18, 62, 84)
    impact_points, seen_bolts = {}, {}
    floor = 36.
    for age in range(max(lives) + 2):
        before = len(emitted)
        if age:
            tick(2.)
        else:
            g.put(clock + 104, bits(2.))
        flying, bolts = scatter_contacts()
        positions = [struct.unpack("<3f", g.cpu.mem_read(u + 304, 12)) for u in units]
        if age in (0, 5):
            steps = age + 1
            for p, (offset, speed, accel, _) in zip(positions, flights):
                distance = steps * speed + accel * steps * (steps + 1) / 2
                theta = (48008 + offset) * math.tau / 65536
                start = (100. + distance * math.sin(theta), 150., 300. + distance * math.cos(theta))
                assert math.dist(p, start) < .02, (age, p, start)
        live = [i for i, life in enumerate(lives) if 5 <= age < life - 1]
        assert len(flying) == len(live), (age, len(flying), len(live))
        if age == 5:
            ids = [min(flying, key=lambda key: math.dist(flying[key][0], p)) for p in positions]
            assert len(set(ids)) == 18
        for i in live:
            point, = flying[ids[i]]
            assert math.dist(point, positions[i]) < .02
            if age == lives[i] - 4:
                x, _, z = positions[i]
                impact_points[i] = (x, floor, z)
        # 81E194FA creates 20 at age life-3, using the preceding center.
        # 81DBAEAA first visits it at child age 1 (FX), then the hunter
        # can see it at child ages 2 and 3. It expires at child age 4.
        active = [i for i, life in enumerate(lives) if life - 1 <= age <= life]
        assert len(bolts) == len(active), (age, bolts, active)
        effects = [p for _, k, p in emitted[before:] if k == selectors(1231, 35).start]
        assert len(effects) == sum(age == life - 2 for life in lives)
        for i, life in enumerate(lives):
            if age == life - 2:
                assert impact_points[i] in effects
        for i in active:
            serial = min(bolts, key=lambda key: math.dist(bolts[key], impact_points[i]))
            assert math.dist(bolts[serial], impact_points[i]) < .02
            assert seen_bolts.setdefault(i, serial) == serial and serial not in ids
    assert len(set(seen_bolts.values())) == 18
    # A long frame crosses the warmup. Retain ages 5 and 6, with no
    # age-4 sphere. Then skip the first bolt's visual onset and reach its
    # final live tick, checking the ground pose and the last flying center.
    g.stub(0x17260C, lambda *_: 0)
    def finish_scan():
        g.put(manager + 8224, 0)
        g.run(0x16B15C, manager)

    floor = 0.
    volley(178, 167.5)
    floor = 36.
    tick(6.)
    assert scatter_contacts() == ({}, {})
    tick(6.)
    paths, bolts = scatter_contacts()
    assert len(paths) == 18 and all(len(p) == 2 for p in paths.values()) and not bolts
    finish_scan()
    for _ in range(6, 58):
        tick(2.)
    before = len(emitted)
    tick(6.)
    paths, bolts = scatter_contacts()
    assert sorted(map(len, paths.values())) == [2] + [3] * 17
    serial, = bolts
    finish_scan()
    tick(2.)
    _, bolts = scatter_contacts()
    assert list(bolts) == [serial]
    strike, = bolts.values()
    assert strike == impact_points[lives.index(62)]
    assert strike in [p for _, k, p in emitted[before:] if k == selectors(1231, 35).start]
    finish_scan()
    g.put(status + 880, 0)
    tick(2.)
    assert scatter_contacts() == ({}, {})
    g.put(status + 880, 8000)
    for address in copies:
        g.cpu.mem_write(address, struct.pack("<H", 151))
    floor = 0.
    g.put(status + 84, 0)
    print("GU 178: 18 moving spheres from age 5, 18 ground strikes with 1231:35 at age 1 and hits at 2..3")

    # Run the volley and GU's hunter HP checks on the non-AI console.
    g.cpu.mem_write(actor + 29728, b"\0")
    expected_joint = 25
    volley(151, 69.75)
    assert not contacts()
    g.put(status + 84, 0x4000)  # 151 keeps the heading captured on entry
    sample(151, 70.)
    sample(151, 70.)
    g.put(status + 84, 0)
    assert not contacts()
    # 81E1B136 moves on creation, after the hunter clock. Particles
    # first appear one movement before their contacts can hurt a hunter.
    origins = {u: p for u, k, p in emitted if k in core}
    assert len(origins) == 8 and {p[1] for p in origins.values()} == {195., 197.}
    for center in [(173.30, 197., 486.08), (143.33, 195., 495.25)]:
        assert any(math.dist(center, p) < .02 for p in origins.values())
    core_units = set(origins)
    child_units = {u for u, k, p in emitted if k in children and p in origins.values()}
    assert len(child_units) == 8 * len(children), (children, emitted[:16])
    before = len(emitted)
    tick(1.75)
    assert not contacts()
    tick(.25)
    launched = contacts()
    compare(151, 0, 72.5, launched.values())
    assert len(launched) == 8 and {p[1] for p in launched.values()} == {190., 194.}
    raw = next(iter(launched))
    serial = g.half(raw + 52)
    g.put(raw + 96, bits(8.))
    tick(1.)
    assert contacts() == launched and g.get(raw + 96) == bits(8.)
    tick(7.)
    samples = contacts()
    assert len(samples) == 8 * 4
    paths = {}
    for primary, origin in launched.items():
        steps = [hit for hit in samples if g.half(hit + 52) == g.half(primary + 52)]
        assert len(steps) == 4 and steps[-1] == primary
        point = origin
        for step in steps:
            assert 199 < math.dist(point, samples[step]) < 201
            point = samples[step]
        paths[primary] = steps
    assert g.half(raw + 52) == serial
    moved = {hit: samples[hit] for hit in launched}
    compare(151, 0, 82.5, moved.values())
    assert all(p[1] in (170., 182.) for p in moved.values())
    assert not any(k in children for _, k, _ in emitted[before:])
    for i, unit in enumerate(sorted(core_units)):
        turn = -272 if i % 2 else 273
        heading = (3641 - 1091 * i + 6 * turn) & 0xffff
        angles = struct.unpack("<3f", g.cpu.mem_read(unit + 160, 12))
        position = struct.unpack("<3f", g.cpu.mem_read(unit + 304, 12))
        assert math.isclose(angles[1], heading * 360 / 65536, abs_tol=0.001)
        assert any(math.dist(position, p) < 0.001 for p in moved.values())
        for child_unit in sorted(child_units)[i * len(children):(i + 1) * len(children)]:
            c_angles = struct.unpack("<3f", g.cpu.mem_read(child_unit + 160, 12))
            c_pos = struct.unpack("<3f", g.cpu.mem_read(child_unit + 304, 12))
            assert math.isclose(c_angles[1], heading * 360 / 65536, abs_tol=0.001)
            assert math.dist(c_pos, position) < 0.001
    for i in range(8):
        sign = -272 if i % 2 else 273
        angles = [(3641 - 1091 * i + sign * j) * math.tau / 65536 for j in range(1, 7)]
        expected = (100 + sum(200 * math.sin(a) for a in angles), 170 if i % 2 else 182,
                    300 + sum(200 * math.cos(a) for a in angles))
        assert any(math.dist(expected, p) < 0.12 for p in moved.values()), expected

    # Probe an intermediate center and the gap between two source spheres.
    # GU 16BB38 tests the expanded shape; 178B00
    # computes thunder damage and 2F0F04 commits the resulting HP change.
    g.put(manager + 10288, 0)
    assert g.run(g.hooks[0x1696FC], raw) == 1
    hunter, armor, virtuals, noop = g.alloc(16000), g.alloc(1024), g.alloc(2600), g.alloc(4)
    g.stub(noop, lambda *_: 0)
    g.put(g.get(actor) + 148, noop)
    g.put(g.get(actor) + 152, noop)
    g.put(hunter, virtuals)
    g.put(hunter + 5060, armor)
    g.put(hunter + 5068, 1)
    g.put(hunter + 12896, 31)
    g.put(status + 900, bits(1.))
    g.cpu.mem_write(hunter + 5078, struct.pack("<3H", 150, 150, 150))
    for off in (148, 152, 360, 432, 436, 440, 520, 528, 548, 624, 1704):
        g.put(virtuals + off, noop)
    g.put(virtuals + 1264, g.get(0x174A354 + 1264))
    for pc in (0x2F0B08, 0x2F2BA0, 0x2F0998, 0x17FC78, 0x2864C4,
               0x2864D4, 0x2864E0, 0x27C8F8, 0x2A9820, 0x5CF90):
        g.stub(pc, lambda *_: 0)
    g.stub(0x27BCD0, lambda *_: 1)
    def capsule(x, y, z):
        g.cpu.mem_write(manager + 28 + 32 * 31,
                        struct.pack("<B3x7f", 2, 2, x, y - 3, z, x, y + 3, z))
    step = paths[raw][1]
    a, b = samples[step], samples[paths[raw][2]]
    x, y, z = ((p + q) * .5 for p, q in zip(a, b))
    # Offset by 50 normal to a 200-unit step. A swept capsule would hit.
    capsule(x + (b[2] - a[2]) * .25, y, z - (b[0] - a[0]) * .25)
    for point in paths[raw]:
        g.put(manager + 10288, 0)
        assert g.run(g.hooks[0x1696FC], point) == 1
        g.run(0x16BB38, manager, point, hunter)
        assert g.half(hunter + 12828) == 0
    capsule(*a)
    g.put(manager + 10288, 0)
    assert g.run(g.hooks[0x1696FC], step) == 1
    for defense, resist, expected in [(0, 0, 75), (80, 25, 28)]:
        g.cpu.mem_write(armor + 842, struct.pack("<h", defense))
        g.cpu.mem_write(armor + 848, struct.pack("<h", resist))
        # Simulate a full shape pool on the second resolution. The hunter
        # resolver temporarily re-expands the intermediate sphere and restores it.
        if defense:
            g.put(step + 28, 64)
            g.put(manager + 10288, 64)
        saved = bytes(g.cpu.mem_read(manager + 8240, 32))
        g.run(g.hooks[0x16BB38], manager, step, hunter)
        assert g.half(hunter + 12828) == expected, g.half(hunter + 12828)
        assert g.run(0x16BA4C, 0, hunter + 12772, serial) != 0
        assert g.cpu.mem_read(hunter + 12822, 1) == b"\x02"
        ailments = (g.half(hunter + 12838), g.half(hunter + 12860))
        assert ailments == ((60, 0) if resist else (30, 41)), (resist, ailments)
        if defense:
            assert g.get(step + 28) == g.get(manager + 10288) == 64
            assert bytes(g.cpu.mem_read(manager + 8240, 32)) == saved
        hp = g.half(hunter + 5078)
        g.run(0x2F0F04, hunter, expected, g.alloc(4))
        assert g.half(hunter + 5078) == hp - expected
        assert (g.get(hunter + 10320) >> 4) & 3 == 2

    # The next pass must see the current sphere, without leaving a stale trail.
    finish_scan()
    assert contacts() == moved
    g.put(manager + 10288, 0)
    assert g.run(g.hooks[0x1696FC], raw) == 1
    g.cpu.mem_write(hunter + 12828, b"\0\0")
    g.run(0x16BB38, manager, raw, hunter)
    assert g.half(hunter + 12828) == 0

    # Scan the full volley with a fresh hunter history in player slot 1.
    # Only the outer shot overlaps. Changing AI owner must not hit twice.
    active = g.alloc(4)
    g.stub(active, lambda *_: 1)
    g.put(virtuals + 136, active)
    g.put(virtuals + 176, g.get(0x174A354 + 176))
    for pc in (0x258FFC, 0x5CEB4, 0x2A67F4):
        g.stub(pc, lambda *_: 0)
    g.stub(0x276748, lambda _, slot, *unused: hunter if slot == 1 else 0)
    g.cpu.mem_write(hunter + 12776, bytes(2) + b"\xff" * 40)
    outer = min(moved, key=lambda hit: moved[hit][0])
    x, y, z = moved[outer]
    capsule(x - 90., y, z)
    shot_serial = g.half(outer + 52)
    for owned, protection, expected in ((0, 1., 0), (0, 0., 28), (1, 0., 0)):
        g.cpu.mem_write(actor + 29728, bytes([owned]))
        g.put(hunter + 11072, bits(protection))
        g.cpu.mem_write(hunter + 12768, b"\0")
        g.cpu.mem_write(hunter + 12828, bytes(2))
        assert contacts() == moved and g.half(outer + 52) == shot_serial
        g.put(manager + 10288, 0)
        for hit in moved:
            assert g.run(g.hooks[0x1696FC], hit) == 1
        g.run(0x16B15C, manager)
        damage = g.half(hunter + 12828)
        assert damage == expected, (owned, protection, damage)
        assert g.run(0x16BA4C, manager, hunter + 12772, shot_serial) == int(not protection)
        if damage:
            hp = g.half(hunter + 5078)
            g.run(0x2F0F04, hunter, damage, g.alloc(4))
            assert g.half(hunter + 5078) == hp - expected
    print("GU slot 1: guest invulnerability, 28 HP loss and no second hit after AI handoff verified")

    # The owner can leave the launching action without cancelling a live shell.
    g.cpu.mem_write(actor + 29664, bytes((1, 6)))
    tick(0.)
    assert contacts() == moved and not ((core_units | child_units) & set(stopped))
    hit_floor()
    assert (core_units | child_units) <= set(stopped)
    # Cross launch and five more ticks in one real scene update. Omit
    # the creation center, then a second scan retains only
    # the last center. A late synchronized pose without this delta must
    # not replay old contacts.
    volley(151, 67.5)
    g.put(clock + 104, bits(12.))
    sample(151, 82.5)
    crossed = contacts()
    assert len(crossed) == 40
    for age in range(5):
        compare(151, 0, 72.5 + 2.5 * age, list(crossed.values())[age::5])
    finish_scan()
    assert len(contacts()) == 8
    hit_floor()
    # Jump from age 39 to 41. The fast descenders contribute their last
    # valid center at 40, then hit the ground. Keep no position from 41
    # for those four, and no stale samples in the next update.
    volley(151, 167.5)
    assert len(contacts()) == 8
    tick(4.)
    final = contacts()
    assert sorted(p[1] for p in final.values()) == [-5.] * 4 + [74.] * 4 + [77.] * 4
    finish_scan()
    tick(0.)
    assert len(contacts()) == 4
    hit_floor()
    # Simulate the optional service being unavailable on an older SDK.
    g.cpu.mem_write(label, b"mhgu::MonsterWorldTraceV1\0")
    service = g.run(0x7AEF68, g.run(0x7CBDB4, label, 0xFFFFFFFF) & 0x7FFFFFFF)
    assert bytes(g.cpu.mem_read(service + 32, 4)) == b"MWT1"
    g.put(service + 32, 0)
    try:
        volley(151, 72.5)
        initial = contacts()
        tick(8.)
        fallback = contacts()
        assert len(fallback) == 8 and fallback.keys() == initial.keys()
        assert all(any(math.dist(p, q) < .001 for q in moved.values()) for p in fallback.values())
        hit_floor()
    finally:
        g.cpu.mem_write(service + 32, b"MWT1")
    before = len(emitted)
    # A pose sync with no scene advance keeps only the current center.
    volley(151, 82.5)
    assert all(any(math.dist(p, q) < 0.001 for q in moved.values()) for p in contacts().values())
    assert len(contacts()) == 8
    late_core = {u for u, k, p in emitted[before:] if k in core}
    late_children = {u for u, k, p in emitted[before:] if k in children}
    assert len(late_core) == 8 and len(late_children) == 8 * len(children)
    assert all(p != (100., 200., 300.) for _, k, p in emitted[before:] if k in core or k in children)
    floor = 10000.
    tick(2.)
    assert not contacts() and (late_core | late_children) <= set(stopped)
    floor = 0.
    before = len(emitted)
    volley(151, 372)
    volley(151, 272)  # crossed terrain during catch-up
    assert not contacts() and not any(k in core or k in children for _, k, _ in emitted[before:])

    expected_joint = 4
    for clip, frame in [(156, 87.5), (164, 62.5)]:
        if clip == 156:
            g.put(status + 84, 0)
            begin(156)
            yaw = 7106
        else:
            g.put(clock + 104, 0)
            sample(156, 110)  # actual 156 -> 164 segment transition
            yaw = 58417  # 81B44B56 launches before 81B44C20 turns to 57124.
        sample(156, frame - .25)
        assert not contacts()
        sample(156, frame)
        sample(156, frame)
        assert not contacts()
        tick(2.)
        flying = contacts()
        compare(clip, 0, frame + 2.5, flying.values())
        back = (100. - 500. * math.sin(yaw * math.tau / 65536), 210.,
                300. - 500. * math.cos(yaw * math.tau / 65536))
        assert len(flying) == 12, (clip, frame, len(flying))
        rising = [p for p in flying.values() if p[1] == 210.]
        assert len(rising) == 4 and sum(p[1] == 145. for p in flying.values()) == 8
        chord = (165. if clip == 156 else 135.) * 2 * math.cos(math.radians(.75))
        assert all(abs(math.dist(p, back) - chord) < .05 for p in rising)
        tick(2.)
        next_positions = contacts()
        compare(clip, 0, frame + 5., next_positions.values())
        assert next_positions.keys() == flying.keys() and next_positions != flying
        hit_floor()
    g.put(status + 84, 0)
    # 81B3FB88 calls 817333AA before testing crossed markers.
    # Entry 0 reaches pairs 0..14. Entry 26 reaches pairs 1..15.
    for first, pattern, last, last_yaw in [(0, [4, 2, 2, 2], 90, 29128),
                                           (26, [2, 2, 4, 2], 91, 24577)]:
        slots[193] = next(i + 128 for i, m in enumerate(motions) if m[:2] == (193, first))
        volley(193, 59)
        assert not contacts()
        total = 0
        for i in range(12):
            frame = 60. + first % 2.5 + i * 2.5
            g.put(clock + 104, bits(1.75))
            sample(193, frame - .25)
            assert len(contacts()) == total
            g.put(clock + 104, bits(.25))
            sample(193, frame)
            g.put(clock + 104, 0)
            sample(193, frame)
            if i:
                total += pattern[(i - 1) % 4]
            assert len(contacts()) == total
        tick(2.)
        assert len(contacts()) == 30
        hit_floor()
        volley(193, last)
        pairs = contacts()
        compare(193, first, last, pairs.values())
        assert len(pairs) == 30 and (100., 150., 300.) not in pairs.values()
        angles = [(last_yaw - j * 272) * math.tau / 65536 for j in (1, 2)]
        expected = (100. + sum(75. * math.sin(a) for a in angles), 145.,
                    300. + sum(75. * math.cos(a) for a in angles))
        assert any(math.dist(p, expected) < .02 for p in pairs.values())
        sample(193, 90)
        sample(193, 90)
        assert len(contacts()) == 30
        if not first:
            hit_floor()
    g.put(status + 880, 0)
    tick(0.)
    assert not contacts()
    g.put(status + 880, 8000)
    volley(193, 63.5)
    assert len(contacts()) == 2
    g.cpu.mem_write(actor + 4180, bytes((2,)))
    tick(0.)
    sample(193, 90)  # a stale pose in the next area cannot restart the volley
    assert not contacts()
    expected_joint = None
    # The 194 windup moves after caching its origin. 182 must still start
    # its row there, and the controller keeps emitting 14 after the actor leaves.
    bugs = selectors(1231, 13)
    sparks = selectors(1231, 14)
    coords = lambda z: struct.pack("<3f", 0., 0., z)
    g.cpu.mem_write(status + 64, coords(0))
    g.cpu.mem_write(status + 464, coords(3000))
    g.put(status + 84, 0)
    begin(194)
    g.cpu.mem_write(status + 64, coords(1200))
    before = len(emitted)
    begin(182)
    assert bytes(g.cpu.mem_read(status + 64, 12)) == coords(1500)
    assert {p for _, k, p in emitted[before:] if k in bugs or k in sparks} == {(0., 0., 0.)}
    before = len(emitted)
    tick(10.)
    assert {p[2] for _, k, p in emitted[before:] if k in bugs} == {300., 600., 900., 1200.}
    assert any(k in sparks and p == (0., 0., 0.) for _, k, p in emitted[before:])

    # CB330 captures a pre-teleport position after the windup root has moved.
    # Feed that position and no further correction to the guest. A new target
    # or different terrain after serialization must not change either row.
    macros = ast.literal_eval("[" + re.search(r"SOURCE_MACROS: &\[u8\] = &\[(.*?)\];", binding)[1] + "]")
    # The guest has no EMC PC. Feed only the decoded action metadata and
    # no post-teleport position update. Both sides must submit identical contacts.
    with MonsterLink(g, actor) as link:
        bug_row = int(re.search(r"ATTACK_THUNDERBUG: .*?= \((\d+),", binding)[1])
        bolt_row = int(re.search(r"ATTACK_THUNDERBUG_BOLT: .*?= \((\d+),", binding)[1])
        for leaf, lead, count_expected, terrain_case in (
            (52, 174, 16, "flat"), (58, 174, 13, "flat"),
            (52, 198, 6, "flat"), (58, 198, 1, "flat"),
            (50, 194, 5, "flat"), (51, 189, 6, "flat"),
            (47, 126, 6, "flat"), (48, 127, 5, "flat"),
            (50, 194, 10, "wall"), (50, 194, 0, "no floor"),
        ):
            origin = 4000. if lead == 198 else 0.
            pre_jump = origin if lead in (174, 198) else 1200.
            for owned in (True, False):
                g.cpu.mem_write(actor + 4180, bytes([5 + int(owned)]))
                g.cpu.mem_write(actor + 29436, bytes((1, macros.index(leaf))) if owned else bytes(2))
                g.cpu.mem_write(status + 64, coords(origin))
                g.cpu.mem_write(status + 464, coords(3000))
                g.put(status + 84, 0x8000 if lead == 198 else 0)
                if owned:
                    windup = link.pack(slots[lead])
                else:
                    assert link.action(windup)
                begin(lead)
                g.cpu.mem_write(status + 64, coords(pre_jump))
                if owned:
                    blocked = terrain_case == "wall"
                    floor_found = terrain_case != "no floor"
                    landing = link.pack(slots[182])
                    blocked, floor_found = False, True
                else:
                    if terrain_case != "no floor":
                        invalid = bytearray(landing)
                        struct.pack_into("<f", invalid, 158, math.nan)
                        assert not link.action(bytes(invalid))
                    assert link.action(landing)
                    assert not link.action(landing) and not link.action(windup)
                    assert bytes(g.cpu.mem_read(status + 64, 12)) == coords(pre_jump)
                g.cpu.mem_write(status + 464, coords(6000))
                before = len(emitted)
                hits = []
                hook = g.cpu.hook_add(UC_HOOK_CODE, lambda c, *_: hits.append(c.reg_read(arm.UC_ARM_REG_R3)),
                                      begin=0x168BE8, end=0x168BE8)
                begin(182)
                # The native action pose is pre-jump. The transmitted destination
                # must move the monster itself, independently of the trail.
                flags, x, y, z = struct.unpack_from("<I3f", landing, 154)
                expected_pose = struct.pack("<3f", x, y, z) if flags & 0x100 else coords(pre_jump)
                assert bytes(g.cpu.mem_read(status + 64, 12)) == expected_pose, (leaf, lead, owned)
                for _ in range(107):
                    tick(2.)
                assert bytes(g.cpu.mem_read(status + 64, 12)) == expected_pose
                g.cpu.hook_del(hook)
                points = {p for _, k, p in emitted[before:] if k in bugs}
                assert len(points) == count_expected, (leaf, lead, terrain_case, owned, points)
                direction = -1 if lead == 198 else 1
                for i in range(count_expected):
                    expected = (0., 0., origin + i * direction * 300.)
                    assert any(math.dist(point, expected) < .01 for point in points)
                for row in (bug_row, bolt_row):
                    assert hits.count(rows + 16 + 32 * row) == count_expected
        # A late observer missed 194. The landing remains valid, but the
        # windup origin needed for the trail is unavailable.
        link.owned(True)
        g.cpu.mem_write(status + 64, coords(0))
        g.cpu.mem_write(status + 464, coords(3000))
        g.put(status + 84, 0)
        begin(194)
        landing = link.pack(slots[182])
        link.owned(False)
        begin(151)
        assert link.action(landing)
        before = len(emitted)
        begin(182)
        assert bytes(g.cpu.mem_read(status + 64, 12)) == coords(1500)
        tick(10.)
        assert not any(k in bugs for _, k, _ in emitted[before:])
    print("GU 182: matching points and strikes after all six windups, wall fallback and missing floor")
    for leaf, final in [(52, 2000.), (58, 3500.)]:
        g.cpu.mem_write(actor + 29436, bytes((1, macros.index(leaf))))
        g.cpu.mem_write(status + 64, coords(0))
        g.cpu.mem_write(status + 464, coords(3000))
        g.put(status + 84, 0)
        begin(174)
        begin(182)
        assert bytes(g.cpu.mem_read(status + 64, 12)) == coords(4000)
        begin(198)
        for f in range(2, 52, 2):
            sample(198, f)
        assert g.get(status + 84) == 0x8000
        begin(182)
        pos = struct.unpack("<3f", g.cpu.mem_read(status + 64, 12))
        assert math.dist(pos, (0., 0., final)) < 0.01, (leaf, final, pos)
    g.cpu.mem_write(status + 64, coords(4000))
    g.cpu.mem_write(status + 464, struct.pack("<3f", 1000., 0., 3000.))
    g.put(status + 84, 0)
    begin(198)
    for f in range(2, 52, 2):
        sample(198, f)
    assert g.get(status + 84) == 0x8000 - 17 * 364
    g.put(status + 84, 0)
    # Change zone with one live point and nineteen points still queued. A
    # late tick must retire the old PEL and must not open SDT 8 in the new zone.
    g.cpu.mem_write(actor + 29436, bytes((0, 3)))
    g.cpu.mem_write(status + 64, coords(0))
    g.cpu.mem_write(status + 464, coords(7500))
    begin(194)
    before = len(emitted)
    begin(182)
    first_point = {u for u, k, p in emitted[before:] if k in bugs}
    assert len(first_point) == len(bugs)
    spawned = []
    g.cpu.hook_add(UC_HOOK_CODE, lambda c, *_: spawned.append(c.reg_read(arm.UC_ARM_REG_R3)),
                   begin=0x168BE8, end=0x168BE8)
    before = len(emitted)
    g.cpu.mem_write(actor + 4180, bytes((3,)))
    tick(2.)
    tick(200.)
    assert first_point <= set(stopped)
    assert not any(k in sparks or k in bugs for _, k, _ in emitted[before:])
    bolt_row = int(re.search(r"ATTACK_THUNDERBUG_BOLT: .*?= \((\d+),", binding)[1])
    assert rows + 16 + 32 * bolt_row not in spawned
    # A charge-up interrupted by an area transition also drops its saved landing.
    g.cpu.mem_write(status + 64, coords(0))
    begin(194)
    g.cpu.mem_write(actor + 4180, bytes((4,)))
    before = len(emitted)
    begin(182)
    assert bytes(g.cpu.mem_read(status + 64, 12)) == coords(0)
    assert not any(k in bugs for _, k, _ in emitted[before:])
    # Cross-area sScene filtering suppresses BugBurst/Shot particles and stops live handles,
    # while SDT 9 spawn plays plus cue 31 in the same area.
    pel = g.alloc(256)
    g.put(pel + 80, 1)
    queued_cues, banks = observe_monster_audio(g, actor, pel)

    def shot_cues():
        shots = [c for bank, c in queued_cues if bank == banks["plus"] and c % 256 in (12, 13, 14)]
        assert all(c >= 256 for c in shots), shots  # 818DDD36 writes tags before coalescing.
        return [c - 256 for c in shots]

    scene_obj = g.alloc(96)
    try:
        g.cpu.mem_write(actor + 4180, bytes((1,)))
        g.put(0x188CA48, scene_obj)
        g.put(scene_obj + 28, 0)
        g.cpu.mem_write(scene_obj + 77, bytes((1,)))
        g.cpu.mem_write(actor + 29436, bytes((0, 3)))
        g.cpu.mem_write(status + 64, coords(0))
        g.cpu.mem_write(status + 464, coords(900))
        before = len(emitted)
        before_q = len(queued_cues)
        begin(194)
        begin(182)
        burst_units = {u for u, k, _ in emitted[before:] if k in bugs}
        assert len(burst_units) == len(bugs)
        assert (banks["plus"], 256 + 31) in queued_cues[before_q:], queued_cues[before_q:]
        volley(151, 72)
        sample(151, 72)
        assert shot_cues() == [12]
        tick(22.)
        assert shot_cues() == [12, 13]
        floor = 10000.
        tick(2.)
        tick(2.)
        assert shot_cues() == [12, 13, 14] and not contacts()
        floor = 0.
        queued_cues.clear()
        before = len(emitted)
        volley(151, 72)
        shot_core = {u for u, k, _ in emitted[before:] if k in core and u not in stopped}
        shot_children = {u for u, k, _ in emitted[before:] if k in children and u not in stopped}
        assert len(shot_core) == 8 and len(shot_children) == 8 * len(children)
        g.cpu.mem_write(scene_obj + 77, bytes((0,)))
        before = len(emitted)
        tick(10.)
        assert burst_units <= set(stopped) and (shot_core | shot_children) <= set(stopped)
        assert not any(k in sparks or k in bugs or k in core or k in children for _, k, _ in emitted[before:])
        assert len(contacts()) == 8 * 5
        tick(200.)
        assert shot_cues() == [12]
    finally:
        g.put(0x188CA48, 0)
        g.put(0x1896F5C, 0)
    if vita is not None:
        tick(300.)
        for (clip, first), flights in vita.items():
            slot = 156 if clip == 164 else clip
            if clip == 164:
                g.put(clock + 104, 0)
                sample(slot, 110)
            else:
                g.put(status + 84, 0)
                slots[clip] = next(i + 128 for i, m in enumerate(motions) if m[:2] == (clip, first))
                begin(slot)
            frame = min(stamp for stamp, _ in flights)
            end = max(stamp + 2.5 * len(path) for stamp, path in flights)
            sample(slot, frame - .25)
            assert not contacts()
            g.put(clock + 104, bits(2.))
            while frame <= end:
                # Freeze the pose after emission. Shell clocks keep advancing
                # at 30 Hz, including the tick on the floor and the last live tick.
                sample(slot, min(frame, flights[-1][0]))
                compare(clip, first, frame, contacts(advance=True).values())
                frame += 2.5
        print("Vita/GU: every active center and first inactive tick for all 92 flying shells, "
              "max distance", {k: round(v, 5) for k, v in worst.items()})
    print("GU ARM shell 9: saved 194 origin, 300-unit ground spacing, looping child, both 174/198 passes, pending trail and bolt discarded on area change")
    print("GU ARM shell 7: 8 / 12 / 12 / 30 shots, both 193 entries, plus 12/13/14, discrete radius-100 spheres sharing one serial per bug, 75/28 HP, late launch, floor, lifetime, interrupt, death and area retirement")
    check_lightning_tiles(plugin, arc, sdk, core, children, selectors(1233, 0))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plugin", type=Path, help="ARM release .so or packaged content NRO")
    parser.add_argument("arc", type=Path, help="converted em057_11 ARC")
    parser.add_argument("--sdk", type=Path, default=SDK_NRO)
    parser.add_argument("--bindings", type=Path, help="matching generated Rust bindings (defaults to the ARC sidecar)")
    parser.add_argument("--emd", type=Path, help="decoded Vita mhfemd.bin for the source comparison")
    parser.add_argument("--sdt", type=Path, help="decoded Vita mhfsdt.bin for the source comparison")
    args = parser.parse_args()
    if bool(args.emd) != bool(args.sdt):
        parser.error("supply both --emd and --sdt for the Vita comparison")
    vita = vita_flights(args.emd.read_bytes(), args.sdt.read_bytes()) if args.emd else None
    check(args.plugin, args.arc, args.sdk, args.bindings or args.arc.with_suffix(".bindings.rs"), vita)
