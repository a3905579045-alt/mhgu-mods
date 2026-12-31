"""Compare family-146 detached clip calls to the ARM plugin and the converted HDE/HTS."""
import argparse
import ast
import math
import re
import struct
from pathlib import Path

from unicorn import UC_HOOK_CODE, arm_const as arm
from verify_identity import ROOT, SDK_NRO, Game, boot, member, load_attack_shapes
from verify_thunderbugs import ElfImage, bits, observe_particles
from monster_effect_routes import effect_routes
from verify_body_callbacks import machine, check_sdk_default, crossing


def source(emd, sdt):
    cpu = machine((ROOT / "research/mhfz/eboot.bin.elf").read_bytes())
    obj, actor, data, stack, stop = (0x1000000 + n for n in (0, 0x1000, 0xc000, 0x19000, 0x1a000))
    cpu.mem_map(obj, 0x60000)
    def put(p, kind, *v):
        cpu.mem_write(p, struct.pack("<" + kind, *v))
    def read(p, fmt):
        return struct.unpack("<" + fmt, cpu.mem_read(p, struct.calcsize("<" + fmt)))
    def reg(i):
        return cpu.reg_read(arm.UC_ARM_REG_R0 + i)
    def ret(v=0):
        cpu.reg_write(arm.UC_ARM_REG_R0, v)
        cpu.reg_write(arm.UC_ARM_REG_PC, cpu.reg_read(arm.UC_ARM_REG_LR))
    def hook(pc, f):
        cpu.hook_add(UC_HOOK_CODE, lambda *_: f(), begin=pc, end=pc)
    word = lambda p: struct.unpack_from("<I", emd, p)[0]
    first = word(word(12) + 192 * 146 + 176)
    cpu.mem_write(data, emd[first:first + 8000])
    table = 0x82b1f974
    for p, v in [(obj, table), (obj + 4, actor), (obj + 48, actor)]:
        put(p, "I", v)
    put(actor + 3, "B", 146)
    put(actor + 16, "B", 1)
    put(actor + 172, "3f", 123., 234., 345.)
    put(actor + 1800, "f", 456.)
    put(actor + 164, "I", 0x4000)
    put(actor + 2040, "H", 1)

    # Relocate family 146 in a private copy. Keep both shell factories and
    # their real SDT lookup, including the per-row pitch/scale and timer fields.
    word = lambda p: struct.unpack_from("<I", sdt, p)[0]
    half = lambda p: struct.unpack_from("<H", sdt, p)[0]
    family = next(p for p in range(0, len(sdt), 28) if half(p + 2) == 146)
    base = 0x1200000
    cpu.mem_map(base, (len(sdt) + 4095) & ~4095)
    cpu.mem_write(base, sdt)
    for offset in (8, 12, 16, 20):
        put(base + family + offset, "I", base + word(family + offset))
    for i in range(half(family + 6)):
        entry = word(family + 16) + i * 32
        put(base + entry, "I", base + word(entry))
    hook(0x81898a2c, lambda: ret(base + family))
    hook(0x823d2010, lambda: (cpu.mem_write(reg(0), bytes(cpu.mem_read(reg(1), reg(2)))), ret(reg(0))))

    def joint():
        j = reg(1)
        for k, v in enumerate((1000 + j, 2000 + j, 3000 + j)):
            cpu.reg_write(arm.UC_ARM_REG_S0 + k, bits(v))
        ret()
    hook(0x81d97404, joint)
    hook(0x81d935dc, lambda: ret(data + 40 * reg(2)))
    hook(0x81d97044, lambda: ret(int(cpu.reg_read(arm.UC_ARM_REG_S0) == bits(frame))))
    hook(0x816b0a9e, lambda: ret(int(reg(0) == 146 and reg(1) == variant)))
    hook(0x8183b51c, lambda: ret(1))
    # Freeze unrelated animation, audiovisual helpers and global pools.
    quest_flag = 0
    hook(0x811505e2, lambda: ret(quest_flag))
    for addr in (0x81d9711c, 0x81d9724e, 0x81f9d252,
                 0x81e1832c, 0x81e184a4, 0x81f49ab6, 0x81f49a36,
                 0x81f499a0, 0x81f49976, 0x818ddbb4, 0x816a141a, 0x81f499e8,
                 0x81677b1c, 0x817333aa, 0x81dbbf0e, 0x81ec73d0, 0x8182d3cc,
                 0x8182d3de, 0x81f1a0e4, 0x818ddd36, 0x818fe0be, 0x81ec5b28,
                 0x81ec5b3a, 0x81f495f4, 0x81f497fc, 0x81dbacbe, 0x816b2dd2,
                 0x818543d8, 0x8182b4aa, 0x8166d520, 0x820ea610, 0x820ea624,
                 0x81849b60, 0x81f1b5ce, 0x8194be34, 0x818dcf20):
        hook(addr, ret)
    hook(0x81919cae, lambda: ret(0xffffffff))
    hook(0x816f28ae, lambda: ret(1))
    hook(0x81706ef4, lambda: (put(reg(2) + 2, "H", 1), ret()))
    probes = []
    claw_terrain = False

    def floor():
        p = read(reg(0), "3f")
        probes.append(p)
        height = 456.
        if claw_terrain:
            height = -10. if p[0] == 123. else -30. if p[1] == 0. else -50.
        cpu.reg_write(arm.UC_ARM_REG_S0, bits(height))
        ret()
    hook(0x8170469e, floor)
    # Supply a free list and work arena. Let 81DBAD70 itself prepend each
    # shell and 81DBAC3E unlink it. pool records allocations, including reuse.
    pool, visits = [], []
    free = obj + 0x4000
    put(0x82c3b324, "I", obj + 0x3000)
    put(0x83a8ee30, "I", obj + 0x40000)
    hook(0x81dbadd2, lambda: pool.append(reg(5)))
    hook(0x81e1b136, lambda: visits.append(reg(0)))

    def reset_pool():
        pool.clear()
        cpu.mem_write(obj + 0x20000, bytes(0x40000))
        cpu.mem_write(0x843b96e0, bytes(2560))
        put(free, "256I", *(obj + 0x20000 + 512 * i for i in range(256)))
        put(0x83176c20, "II", 256, free)
        put(0x83ac1aa8, "I", 0)
    variant, frame = 11, 0

    def run(clip, sample, level=3):
        nonlocal frame
        frame = sample
        reset_pool()
        probes.clear()
        put(actor + 3268, "B", level)
        put(actor + 812, "H", 1000 + clip)
        cpu.reg_write(arm.UC_ARM_REG_SP, stack)
        cpu.reg_write(arm.UC_ARM_REG_LR, stop | 1)
        cpu.reg_write(arm.UC_ARM_REG_R0, obj)
        cpu.reg_write(arm.UC_ARM_REG_R1, actor)
        cpu.emu_start(0x81d97f39, stop, count=100000)
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == stop
        return [(read(p + 6, "H")[0], read(p + 56, "3f"), read(p + 106, "H")[0],
                 read(p + 236, "f")[0], read(p + 48, "I")[0])
                for p in pool if read(p + 6, "H")[0] not in (4, 12, 15, 19, 25)]

    samples = {19: range(100, 281, 20), 22: [22], 155: [84], 172: [110],
               175: [92], 178: [278], 181: [110]}
    expected = {}
    for clip, stamps in samples.items():
        for stamp in stamps:
            assert not run(clip, stamp - 1)
            expected[clip, stamp] = run(clip, stamp)
            assert expected[clip, stamp], (clip, stamp)
    assert sum(len(h) for (clip, _), h in expected.items() if clip == 19) == 19
    assert not run(155, 84, level=2)
    assert run(175, 92, level=2)[0][2:4] == (4, 12.)
    assert not run(150, 64) and not run(150, 114)
    inactive = run(176, 166)
    assert [(r, p, t, y) for r, p, t, _, y in inactive] == [
        (16, (1000 + j, 456., 3000 + j), 240, y)
        for j in (16, 9) for y in (0x4000, 0x5555, 0x2aab)]
    variant = 0
    assert not run(155, 84)
    assert sum(len(run(19, frame)) for frame in samples[19]) == 10
    for clip, stamp in ((22, 22), (172, 110), (178, 278), (181, 110)):
        assert run(clip, stamp, level=0)
    column_frames = [(row, struct.unpack_from("<f", emd, first + 40 * row + 16)[0])
                     for row in range(6, 25)]
    for variant in (0, 10, 11, 16):
        for quest_flag in (0, 1):
            enabled = variant in (10, 16) or (variant == 11 and quest_flag == 0)
            assert bool(run(155, 84)) == enabled
            for stamp in samples[19]:
                rows = [row for row, trigger in column_frames
                        if trigger == stamp and (enabled or row % 2 == 0)]
                assert len(run(19, stamp)) == len(rows), (variant, quest_flag, stamp, rows)
    scratch = obj + 0x17000
    def call(address, *args):
        for idx, arg in enumerate(args[:4]):
            cpu.reg_write(arm.UC_ARM_REG_R0 + idx, arg)
        if len(args) > 4:
            put(stack, "I" * (len(args) - 4), *args[4:])
        cpu.reg_write(arm.UC_ARM_REG_LR, stop | 1)
        cpu.reg_write(arm.UC_ARM_REG_SP, stack)
        try:
            cpu.emu_start(address | 1, stop, count=300000)
        except Exception as error:
            error.add_note(f"Vita {address:#x} pc={cpu.reg_read(arm.UC_ARM_REG_PC):#x} lr={cpu.reg_read(arm.UC_ARM_REG_LR):#x}")
            raise
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == stop
        return reg(0)

    def geometry(p, count=1):
        shapes, = read(p + 160, "I")
        result = []
        for idx in range(count):
            record = shapes + 40 * idx
            assert read(record, "H")[0] in (121, 127)
            put(scratch, "I", record)
            kind = call(0x81141b3c, p, actor, scratch, scratch + 64,
                        scratch + 128, scratch + 192, scratch + 256)
            assert kind in (0, 1)
            result.append(read(scratch + 64, "7f") if kind else read(scratch + 192, "4f"))
        assert read(shapes + 40 * count, "H") == (0xffff,)
        return result

    def contact(p, power, radius, height=0.):
        assert active(p) and read(p + 108, "H") == (power,)
        x, y, z = read(p + 56, "3f")
        ends = (x, y, z, x, y + height, z) if height else (x, y, z)
        shape, = geometry(p)
        assert math.dist(shape, (*ends, radius)) < .01, (read(p + 6, "H"), shape)

    variant, quest_flag = 11, 0

    # Execute the three real calls at 816D9DB0..BC. In 81733650 the hunter
    # clock (817336E6 -> 8181D558 -> 8181183E -> 817006A6) runs BEFORE
    # 8173384C visits the shells. 8170000E then calls 816FF410. Freeze
    # unrelated scene systems and stop at 816FE058, before intersection
    # and damage update the stationary hunter or its hit history.
    scene = obj + 0x5000
    put(0x82c3b320, "I", scene)
    cpu.mem_map(0x1100000, 0x30000)
    put(0x83a8edb8, "I", 0x1100000)
    put(scene + 9210, "B", 1)
    hunter = 0x83a28e70
    put(hunter, "BB", 1, 1)
    put(hunter + 2040, "H", 1)
    for addr in (0x816c0efe, 0x81900fc8, 0x816be932, 0x818d7cee, 0x818d9836,
                 0x818d6de4, 0x8181d1ee, 0x81150344, 0x8182dc90, 0x816e790e,
                 0x8182b488, 0x81818eec, 0x82016442, 0x8188f0b8, 0x816db476,
                 0x820ed0d8, 0x81580d28, 0x816e248a, 0x81153986, 0x818880c8,
                 0x8183cb1a, 0x818fae0e, 0x81919b9c, 0x8166f130, 0x81910d4a,
                 0x81f4102e, 0x81667c0a, 0x81714702, 0x81f81a80, 0x81ee36ee,
                 0x8194c498, 0x8194c37c, 0x818e7938, 0x8175d01a, 0x81f767dc,
                 0x818dc182, 0x81910df4, 0x81818bf8, 0x8186c630, 0x816f2f1e,
                 0x81dbbeb6, 0x81ddcf82, 0x81849b10, 0x816f2aea):
        hook(addr, ret)
    for addr in (0x8182b166, 0x8183b4f2, 0x816f377c):
        hook(addr, lambda: ret(1))
    hook(0x81164fa8, lambda: ret(obj + 0x9000))
    checked, order = [], []
    hook(0x816fe058, lambda: (checked.append(reg(0)), ret()))
    for addr in (0x817006a6, 0x81dbaeaa, 0x816ff410):
        hook(addr, lambda fn=addr: order.append(fn))

    def tick():
        visits.clear()
        checked.clear()
        order.clear()
        cpu.reg_write(arm.UC_ARM_REG_SP, stack)
        try:
            cpu.emu_start(0x816d9db1, 0x816d9dbc, count=500000)
        except Exception as error:
            error.add_note(f"pc={cpu.reg_read(arm.UC_ARM_REG_PC):#x} lr={cpu.reg_read(arm.UC_ARM_REG_LR):#x}")
            raise
        assert order == [0x817006a6, 0x81dbaeaa, 0x816ff410], order
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == 0x816d9dbc

    def active(p):
        return p in checked

    def window(p, first, end, shape, *, child=False):
        row, = read(p + 6, "H")
        ages = []
        for age in range(int(child), end + 1):
            tick()
            if child and age == 1:
                assert visits[0] == p and read(p + 8, "B") == (1,)
            if age == first - 1:
                assert read(p + 104, "H") == (0,) and read(p + 15, "B") == (1,)
            if age == first:
                contact(p, *shape)
            if active(p):
                ages.append(age)
        assert ages == list(range(first, end)), (row, ages, first, end)

    # 81DBAEAA follows +20 after the callback, never the new head at
    # 83AC1AA8. On the next tick the clock sees +15 still zero, then the
    # first dispatcher visit initializes it to 1 before the hunter pass.
    def child_window(parent, row, first, end, shape):
        p = pool[-1]
        assert read(0x83ac1aa8, "I") == (p,)
        assert read(p + 6, "H") == (row,) and p not in visits and parent in visits
        assert read(p + 8, "B") == read(p + 15, "B") == (0,)
        window(p, first, end, shape, child=True)

    # Use the real 81E190E4 initializer. Its half turn affects hit direction
    # at +240, not the yaw used to rotate the SDT 24 endpoints at +48.
    fan = {}
    for pitch in (0, 0x1800):
        put(actor + 160, "I", pitch)
        assert run(155, 84)[0][0] == 24
        tick()
        shell, = pool
        assert read(shell + 240, "H") == (0xc000,) and read(shell + 48, "I") == (0x4000,)
        fan[pitch] = geometry(shell, 9)
    put(actor + 160, "I", 0)
    print("Vita dispatcher: 25 contacts, charge and variant guards, empty b slot and native SDT 24 pitch/yaw")

    # 178:168 (vtable +0xae0). 81E18BA2 adds a four-tick windup and
    # spawns a harmless row 3. 81E194FA creates row 20 before moving.
    assert not run(178, 166) and not run(178, 170)
    assert [h[0] for h in run(178, 168)] == [2] * 18
    scatter = pool.copy()
    tick()
    assert [read(p + 6, "H")[0] for p in pool[18:]] == [3] * 18
    flights = [(read(p + 152, "H")[0] + 1, {1: read(p + 56, "3f")}) for p in scatter]
    impacts = []
    for age in range(1, max(life for life, _ in flights) + 2):
        landing = [read(p + 56, "3f") for p, (life, _) in zip(scatter, flights) if age == life - 3]
        offset = len(pool)
        tick()
        for p, (life, path) in zip(scatter, flights):
            if age < life:
                assert active(p) == (5 <= age < life - 1), (age, life, read(p + 104, "HH"))
            if age == 5:
                contact(p, 10, 120.)
            if age + 1 in (9, 41):
                path[age + 1] = read(p + 56, "3f")
        assert len(pool) == offset + len(landing)
        for p, (x, _, z) in zip(pool[offset:], reversed(landing)):
            assert read(p + 6, "HB") == (20, 0), (age, hex(p), read(p + 6, "HB"))
            assert read(p + 56, "3f") == (x, 456., z)
            impacts.append((age, p))
        for birth, p in impacts:
            if age == birth + 2:
                contact(p, 95, 350., 1000.)
            if age <= birth + 4:
                assert active(p) == (2 <= age - birth <= 3)
    assert len(impacts) == 18
    print("Vita 178: 18 SDT 2 flights active from age 5 through life-2, "
          "18 ground impacts (SDT 20) active at child ages 2..3")

    # 81E1854A produces a mode-8 shell with its own flight lifetime.
    reset_pool()
    put(scratch, "3f", 0., 900., 0.)
    put(scratch + 12, "3f", 0., 0., 200.)
    bug = call(0x81e1854a, actor, scratch, 120, scratch + 12, 0, 0)
    for age in range(120):
        tick()
        assert active(bug) == (1 <= age < 119), (age, read(bug + 15, "B"))
        if age == 1:
            contact(bug, 75, 100.)
    reset_pool()
    mine = call(0x81e18230, actor, 8, 9, actor + 172, 75, 0x4000)
    for age in range(75):
        tick()
        assert active(mine) == (1 <= age <= 3)
        assert len(pool) == (1 if age < 74 else 2)
    child_window(mine, 8, 7, 13, (120, 800., 1000.))
    assert run(19, 100)[0][0] == 21
    window(pool[0], 31, 37, (80, 350., 1000.))
    assert run(177, 314)[0][0] == 22
    window(pool[0], 5, 23, (0, 2000.))

    # SDT 13 receives different scale/lifetime pairs at each callback.
    # 173/195 store the tail point several poses before the aftershock.
    for clip in (128, 149):
        assert run(clip, 4)[0][:3] == (13, (1026., 456., 3026.), 6)
        window(pool[0], 1, 5, (90, 1000.))
    for clip, start, save, burst in ((173, 50, 146, 154), (195, 24, 122, 128)):
        for stamp in range(start, start + 21, 2):
            assert run(clip, stamp)[0][:3] == (14, (1009., 456., 3009.), 4)
            window(pool[0], 1, 3, (120, 450.))
        assert not run(clip, save)
        hit, = run(clip, burst)
        assert hit[0] == 13 and math.dist(hit[1], (1021., 456., 2921.)) < .01
        window(pool[0], 1, 3, (90, 575.))
    assert [h[0] for h in run(168, 76)] == [13, 23]
    flash, quake = pool
    tick()
    assert not active(flash) and not active(quake)
    tick()
    contact(flash, 90, 340.)
    contact(quake, 0, 600.)
    for p in (flash, quake):
        assert math.dist(read(p + 56, "3f"), (523., 456., 345.)) < .01
    put(actor + 812, "H", 1001)
    for age in range(2, 10):
        tick()
        assert active(flash) == (age < 9) and not active(quake)

    # 81E18E4A re-probes twice at the claw. The initial root floor is
    # clamped to zero in the pose callbacks, the shell's final Y is not.
    claw_terrain = True
    for clip, joint_id in ((130, 16), (165, 9)):
        x, z = 1000. + joint_id, 3000. + joint_id
        assert run(clip, 58)[0][:2] == (11, (x, 0., z))
        window(pool[0], 3, 5, (100, 400.))
        assert probes == [(123., 234., 345.), (x, 0., z), (x, -30., z)]
        assert read(pool[0] + 56, "3f") == (x, -50., z)
    put(actor + 3273, "B", 1)
    for clip, stamp in ((130, 58), (165, 58), (179, 102), (180, 102), (190, 38)):
        hit, = run(clip, stamp)
        assert hit[0] == 36 and hit[1][1] == (456. if clip in (179, 180) else 0.)
        window(pool[0], 2, 6, (100, 800.))
        assert len(probes) == int(clip not in (179, 180))
    put(actor + 3273, "B", 0)
    claw_terrain = False

    put(actor + 160, "I", 0x1800)
    assert len(run(191, 70)) == 36
    put(actor + 160, "I", 0)
    wall = pool[0]
    for age in range(106):
        tick()
        assert all(active(p) == (age >= 101) for p in pool)
    for index, p in enumerate(pool):
        assert read(p + 44, "II") == (0x1800, round(index * 65536 / 36))
        a, b = geometry(p, 2)
        assert a[3:6] == b[:3] and a[6] == b[6] == 200.
        assert abs(a[1] - (456. - 2070. * math.sin(3 * math.pi / 16))) < .01
    put(actor + 812, "H", 1192)
    put(actor + 476, "f", 19.)
    tick()
    assert active(wall)
    put(actor + 476, "f", 20.)
    tick()
    assert not active(wall)
    for clip, stamp, row in ((191, 286, 27), (191, 360, 28), (192, 20, 29)):
        assert run(clip, stamp)[0][:2] == (row, (123., 456., 345.))
        window(pool[0], 1, 4, (80, 2070.))

    # Track all four rays, including the four coincident contacts at wave
    # zero. Slots may be reused once the corresponding child has retired.
    for stamp, row, step, radius in ((110, 33, 350., 300.), (206, 35, 700., 500.)):
        assert run(199, stamp)[0][0] == row - 1
        controller = pool[0]
        assert read(controller + 152, "H") == (50,)
        waves = {}
        for age in range(55):
            offset = len(pool)
            tick()
            if age in range(1, 48, 2):
                children = pool[offset:]
                assert len(children) == 4 and controller in visits
                assert read(0x83ac1aa8, "I") == (children[-1],)
                for p, angle in zip(children, (-5461, -1820, 1821, 5462)):
                    assert read(p + 6, "HB") == (row, 0) and read(p + 15, "B") == (0,)
                    theta = (0x4000 + angle) * math.tau / 65536
                    d = step * (age // 2)
                    target = (423. + math.sin(theta) * d, 456., 345. + math.cos(theta) * d)
                    assert math.dist(read(p + 56, "3f"), target) < .03
                waves[age] = children
            else:
                assert len(pool) == offset
            for born, children in waves.items():
                elapsed = age - born
                if elapsed == 1:
                    assert visits[:4] == children[::-1]
                if elapsed in (1, 2):
                    assert all(read(p + 15, "B") == (1,) and read(p + 104, "H") == (2 - elapsed,)
                               for p in children)
                if elapsed == 3:
                    for p in children:
                        contact(p, 80, radius)
                if elapsed <= 7:
                    assert all(active(p) == (3 <= elapsed <= 6) for p in children), (row, age, born)
        assert len(waves) == 24

    # Clip 192: the first drop waits ten ticks. Its first integration is
    # still harmless. On impact the sphere is retired before the next pass.
    assert len(run(192, 80)) == 20
    bolt = pool[0]
    assert read(bolt + 6, "H") == (30,) and read(bolt + 152, "H") == (10,)
    x, y, z = read(bolt + 56, "3f")
    assert math.dist((x, y, z), (1223., 2956., 345.)) < .01
    for age in range(45):
        probes.clear()
        before = read(bolt + 56, "3f")
        tick()
        assert active(bolt) == (11 <= age < 44), age
        assert before in probes
        if age == 11:
            contact(bolt, 80, 200.)
        if age in (8, 9, 43, 44):
            assert read(bolt + 60, "f") == (456. + {8: 2500, 9: 2480, 43: 15, 44: 0}[age],)
    assert read(pool[-1] + 56, "3f") == (x, 456., z)
    child_window(bolt, 31, 2, 6, (80, 200.))

    # 81B45F54 creates controller 37 in the clip callback. Its first
    # 81E1A2B6 visit is immediate but the resulting 38 is a child.
    hook(0x81849a84, lambda: ret(100))
    def controller_origin():
        assert reg(0) == actor and reg(1) == 4
        put(reg(2), "3f", 1004., 2004., 3004.)
        ret()
    hook(0x8168caee, controller_origin)
    put(actor + 3272, "BB", 3, 0)
    put(hunter + 1040, "B", 2)
    put(hunter + 172, "3f", 1004., 2754., 3004.)
    # Check both sides of the 750-unit 3D range and eligibility gates.
    for field, fmt, value in ((hunter + 176, "f", 2755.), (hunter + 1040, "B", 0),
                              (hunter + 2040, "H", 2), (hunter + 1262, "H", 1),
                              (actor + 21, "B", 4), (actor + 21, "B", 5)):
        original, = read(field, fmt)
        put(field, fmt, value)
        assert [hit[0] for hit in run(177, 314)] == [22, 37]
        tick()
        assert len(pool) == 2 and read(pool[1] + 152, "H") == (0,)
        put(field, fmt, original)
    assert [hit[0] for hit in run(177, 314)] == [22, 37]
    guard = pool[1]
    tick()
    assert not active(guard)
    assert read(guard + 152, "H") == (30,)
    assert read(pool[-1] + 56, "3f") == read(hunter + 172, "3f")
    child_window(guard, 38, 2, 11, (120, 100., 1000.))
    for age in range(12, 31):
        tick()
        assert len(pool) == (3 if age < 30 else 4)
    child_window(guard, 38, 2, 11, (120, 100., 1000.))
    print("Vita 816FE058 checks from allocation (inclusive): 8=7..12, 11=3..4, "
          "21=31..36, 22=5..22, 26=101 until 192:20, 30(first)=11..43, "
          "31=2..5, 33/35=3..6, 36=2..5, 38=2..10")
    return expected, fan, flights


def guest(plugin, arc, bindings, sdk, source_data):
    expected, fan, flights = source_data
    g = Game((ROOT / "research/mhgu/main.elf").read_bytes())
    name = g.alloc(40)
    g.cpu.mem_write(name, b"uFestaEnemy\0")
    g.run(0x7aedcc, 0x18533f8, name, 0, 51904, 0, 1, 0)
    g.put(0x18533f8, 0x17351c4)
    image = lambda path: ElfImage(path) if path.read_bytes().startswith(b"\x7fELF") else path
    boot(g, image(sdk), 0x9000000)
    check_sdk_default(g)
    g.cpu.mem_write(name, b"mhgu::MonsterBehaviorV3\0")
    api = g.get(g.get(g.run(0x7aef68, g.run(0x7cbdb4, name, 0xffffffff) & 0x7fffffff) + 36))
    register = g.get(api)
    hooks = []
    g.cpu.hook_add(UC_HOOK_CODE, lambda c, *_: hooks.append(c.reg_read(arm.UC_ARM_REG_R1)), begin=register, end=register)
    base = 0xa000000
    program = image(plugin)
    boot(g, program, base)
    (registered,) = hooks
    tick = g.get(registered + 12)
    b = bindings.read_text()
    motions = ast.literal_eval(re.search(r"const MOTIONS:.*?= &(\[.*?\]);", b, re.S)[1])
    slot = next(i for i, m in enumerate(motions) if m[:2] == (151, 0))
    assert not {19, 22, 155, 172, 175, 176, 178, 181} & {m[0] for m in motions}
    motion_table = b"".join(struct.pack("<IHBB", start, clip, a, z) for clip, start, a, z in motions)
    copies = [base + match.start() + 8 * slot + 4 for match in re.finditer(re.escape(motion_table), program.read_bytes())]
    assert copies, "release image does not contain the matching generated motion table"

    actor, status, ctx, vt, get_dti, dti, joint = (g.alloc(n) for n in (52000, 24576, 8, 1400, 4, 64, 4))
    for at, value in [(ctx, actor), (ctx + 4, status), (actor + 5160, status), (actor, vt),
                      (vt + 20, get_dti), (vt + 208, joint), (actor + 46576, (11 << 8) | 57),
                      (status + 880, 8000), (status + 884, 8000), (status + 84, 0x4000)]:
        g.put(at, value)
    g.stub(get_dti, lambda *_: dti)
    noop = g.alloc(4)
    g.put(vt + 304, noop)
    g.put(vt + 988, noop)
    g.stub(noop, lambda *_: 0)
    matrix = g.alloc(64)
    def bone(_, index, *rest):
        g.cpu.mem_write(matrix + 48, struct.pack("<3f", 1000 + index, 2000 + index, 3000 + index))
        return matrix
    g.stub(joint, bone)
    g.put(actor + 1172, matrix)
    g.put(actor + 1176, g.alloc(256))
    g.cpu.mem_write(actor + 29728, bytes([1]))
    g.cpu.mem_write(status + 64, struct.pack("<3f", 123., 234., 345.))
    g.put(status + 1460, bits(456.))
    manager, roster = g.alloc(11000), g.alloc(256)
    g.put(0x1857830, manager)
    g.put(0x1851fe0, roster)
    g.put(roster + 28, actor)
    for addr in (0x7af3a0, 0x7af37c):
        g.stub(addr, g.alloc)
    for addr in (0x887648, 0x887660, 0x16ABAC, 0x7dc2c, 0x7e084):
        g.stub(addr, lambda *_: 0)
    g.stub(0x13efdc4, lambda dst, n, *_: g.cpu.mem_write(dst, bytes(n)) or dst)
    clock = g.alloc(128)
    g.put(0x2126764, clock)
    def terrain(*_):
        g.put(g.get(g.cpu.reg_read(arm.UC_ARM_REG_SP) + 4), bits(456.))
        return 1
    g.stub(0x18192c, terrain)
    emitted, stopped = observe_particles(g)
    routes = effect_routes(b)
    seen = []
    g.stub(0xaff40, lambda _, clip, *_rest: seen.append(clip))
    header = member(arc, r"enemy\hit_data\em057_11_attackdata")
    hde, raw = g.alloc(112), g.alloc(len(header))
    g.cpu.mem_write(raw, header)
    g.put(hde + 100, raw)
    g.put(hde + 104, raw + 16)
    g.put(actor + 30164, hde)
    g.put(actor + 30172, load_attack_shapes(g, member(arc, r"enemy\hit_data\em057_11_hitsize")))
    lmt = member(arc, r"enemy\em057\em057_11\mot\fz_pose")
    assert struct.unpack_from("<I", lmt, 8 + 176 * 4) == (0,)

    def sample(frame):
        g.put(actor + 1280, bits(frame))
        g.run(tick, ctx, 3 | ((128 + slot) << 8))

    def advance(frame, delta):
        g.put(clock + 104, bits(delta))
        sample(frame)
        g.put(clock + 104, 0)

    def begin(clip):
        assert struct.unpack_from("<I", lmt, 8 + clip * 4)[0]
        # Inject only a pose into the existing GU request in this guest. No AI
        # edit; its normal action hook, marker clock and HDE service still run.
        for copy in copies:
            g.cpu.mem_write(copy, struct.pack("<H", clip))
        g.cpu.mem_write(actor + 29664, bytes([3, 128 + slot]))
        g.cpu.mem_write(status + 417, bytes(1))
        g.cpu.mem_write(actor + 1206, bytes(1))
        sample(0)
        assert seen[-1] == clip, (seen, clip)

    def world(clear=False):
        g.put(manager + 8224, 0)
        g.run(g.hooks[0x16ABAC], manager)
        hit = g.get(manager + 8224)
        result = []
        while hit:
            if g.half(hit + 56) in (80, 90, 95):
                g.put(manager + 10288, 0)
                n = g.run(g.hooks[0x1696fc], hit)
                shapes = [struct.unpack("<B3x7f", g.cpu.mem_read(manager + 8240 + 32 * i, 32)) for i in range(n)]
                result.append((hit, g.half(hit + 56), *struct.unpack("<2f", g.cpu.mem_read(hit + 92, 8)), shapes))
            if clear:
                g.cpu.mem_write(hit + 5, bytes(1))
            hit = g.get(hit + 44)
        return result

    def check_fan(shapes, native):
        assert len(shapes) == len(native) == 9
        for (kind, radius, *ends), (*expected_ends, expected_radius) in zip(shapes, native):
            assert kind == 2 and radius == expected_radius
            assert math.dist(ends, expected_ends) < 0.03, (ends, expected_ends)

    for (clip, stamp), source_hits in expected.items():
        begin(clip)
        # A single source timeline may have overlapping pre-strikes from
        # earlier markers. Retire those before observing this next crossing.
        opening = crossing(clip, stamp)
        sample(opening - .125)
        if clip == 19:
            advance(opening - .125, 80.)
        world(True)
        first = len(emitted)
        sample(opening)
        sample(opening)
        if clip == 19:
            for key in ("1230_22", "1230_23"):
                for layer in routes[key]:
                    emitted_at = [p for _, k, p in emitted[first:] if k == layer]
                    assert len(emitted_at) == len(source_hits), (stamp, key, emitted_at)
                    assert all(math.dist(p, hit[1]) < .03 for p, hit in zip(emitted_at, source_hits))
            assert not world()
            advance(stamp, 60.)
        assert not world()
        advance(opening, 1.)
        assert not world()
        advance(opening, 1.)
        contacts = world()
        assert len(contacts) == len(source_hits), (clip, stamp, contacts)
        for row, pos, ticks, scale, yaw in source_hits:
            hit, power, delay, life, shapes = next(contact for contact in contacts
                if math.dist(contact[4][0][2:5], pos) < 0.03)
            assert power == {13: 90, 21: 80, 24: 95}[row] and g.get(hit + 64) & 0x40
            assert delay == 0. and abs(life - (ticks - 2) * 2) < 1e-4, (clip, delay, life)
            if row == 13:
                assert len(shapes) == 1 and shapes[0][:2] == (1, 100 * scale)
            elif row == 21:
                assert (delay, life) == (0., 12.)
                assert len(shapes) == 1 and shapes[0][:2] == (2, 350.)
                assert math.dist(shapes[0][5:], (pos[0], pos[1] + 1000., pos[2])) < 0.03
            else:
                assert len(shapes) == 9 and yaw == 0x4000
                check_fan(shapes, fan[0])
                g.put(status + 84, 0x9000)
                assert g.run(g.hooks[0x16DA88], manager, hit, 0, 0) == yaw ^ 0x8000
                g.put(status + 84, yaw)
        world(True)
    g.put(status + 80, 0x1800)
    begin(155)
    sample(82.5)
    advance(82.5, 2.)
    (contact,) = world(True)
    check_fan(contact[4], fan[0x1800])
    g.put(status + 80, 0)
    for clip, stamp, expiry in ((19, 280, 93), (22, 22, 48), (155, 84, 35), (178, 278, 8)):
        begin(clip)
        opening = crossing(clip, stamp)
        sample(opening - .125)
        world(True)
        sample(opening + expiry)
        assert not world(), (clip, stamp, expiry)
    # Let previous world effects expire, then check the 12-frame child clock.
    advance(0, 300.)
    begin(19)
    sample(99)
    first = len(emitted)
    sample(100)
    for age in (0, 11, 12, 24, 36, 48, 60):
        if age:
            advance(100, age - previous)
        previous = age
        for layer in routes["1230_23"]:
            count = sum(k == layer for _, k, _ in emitted[first:])
            assert count == 2 * min(5, 1 + age // 12), (age, layer, count)
    world(True)

    begin(178)
    sample(167)
    world(True)
    first = len(emitted)
    sample(168)
    sample(168)
    assert not world()
    per_layer = {k: [u for u, layer, _ in emitted[first:] if layer == k]
                 for key in ("1231_15", "1231_16") for k in routes[key]}
    assert all(len(units) == 18 for units in per_layer.values()), per_layer
    for age in range(1, max(life for life, _ in flights) + 1):
        if age > 1:
            advance(168, 2.)
        for units in per_layer.values():
            for i, (unit, (life, path)) in enumerate(zip(units, flights)):
                assert (unit in stopped) == (age >= life), (i, age, life)
                if age in path:
                    actual = struct.unpack("<3f", g.cpu.mem_read(unit + 304, 12))
                    assert math.dist(actual, path[age]) < .06, (i, age, actual, path[age])
    print("GU release: 19 columns, five pulses each, 18 scatter trails match Vita flight and retirement")
    print("GU release: all 25 detached contacts match Vita coordinates, lifetime, thunder, radii, 19 column delays and nine directed tail capsules at two pitches")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("emd", type=Path, help="decoded original mhfemd.bin")
    parser.add_argument("sdt", type=Path, help="decoded original mhfsdt.bin")
    parser.add_argument("plugin", type=Path)
    parser.add_argument("arc", type=Path)
    parser.add_argument("--bindings", type=Path)
    parser.add_argument("--sdk", type=Path, default=SDK_NRO)
    args = parser.parse_args()
    guest(args.plugin, args.arc, args.bindings or args.arc.with_suffix(".bindings.rs"),
          args.sdk, source(args.emd.read_bytes(), args.sdt.read_bytes()))
