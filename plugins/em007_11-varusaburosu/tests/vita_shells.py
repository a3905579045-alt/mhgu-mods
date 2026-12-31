"""Vita family 130 world shells. Ages count 30 Hz updates, starting at zero."""

import math
import struct
from contextlib import ExitStack

from unicorn import UC_HOOK_CODE, arm_const as arm


def verify_world(cpu, run, sdt, emd):
    """Replay the retail dispatcher, SDT callbacks and hunter eligibility pass."""
    with ExitStack() as cleanup:
        _replay(cpu, run, sdt, emd, cleanup)


def _replay(cpu, run, sdt, emd, cleanup):
    # Frame gates run here as ARM code, then under verify_attacks' block hook.
    cpu.ctl_flush_tb()
    cleanup.callback(cpu.ctl_flush_tb)
    read, write = cpu.mem_read, cpu.mem_write
    reg, put = cpu.reg_read, cpu.reg_write
    actor, scene, data, matrix = 0x1300000, 0x1302000, 0x1305000, 0x1307000
    hunter, head = 0x83A28E70, 0x83AC1AA8

    def store(p, fmt, *args):
        write(p, struct.pack("<" + fmt, *args))

    def get(p, fmt="H"):
        return struct.unpack("<" + fmt, read(p, struct.calcsize(fmt)))[0]

    def xyz(p):
        return struct.unpack("<3f", read(p, 12))

    # Relocate the one SDT family and its shape lists. The shared CPU also
    # runs verify_attacks after this check, so restore all borrowed globals.
    base = 0x1200000
    cpu.mem_map(base, 0x160000)
    cleanup.callback(cpu.mem_unmap, base, 0x160000)
    write(base, sdt)
    family = next(i for i in range(base, base + len(sdt), 28) if get(i + 2) == 130)
    for p in range(family + 8, family + 24, 4):
        store(p, "I", base + get(p, "I"))
    for i in range(get(family + 6)):
        p = get(family + 16, "I") + 32 * i
        store(p, "I", base + get(p, "I"))
    directory = struct.unpack_from("<I", emd, 12)[0]
    start = struct.unpack_from("<I", emd, directory + 192 * 130 + 176)[0]
    write(data, emd[start : start + 8000])
    for p, n in (
        (0x82C3B320, 8), (head, 4), (hunter, 4176), (0x83A8EDB8, 4),
        (0x83A8EE30, 4), (0x83176C20, 8), (0x843B96E0, 2560),
    ):
        cleanup.callback(write, p, bytes(read(p, n)))
    store(0x82C3B320, "II", scene, scene)
    store(0x83A8EDB8, "I", actor)
    store(0x83A8EE30, "I", 0x1340000)
    store(scene + 9210, "B", 1)
    write(hunter, bytes(4176))
    store(hunter, "BB", 1, 1)
    store(hunter + 2040, "H", 1)
    store(matrix, "16f", 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 10, 120, 300, 1)
    checked, events, warnings = [], [], []
    roll = age = 0

    def stub(_, pc, *args):
        r0, r1, r2 = (reg(arm.UC_ARM_REG_R0 + i) for i in range(3))
        value = 0
        if pc == 0x81898A2C:
            value = family
        elif pc == 0x823D2010:
            write(r0, bytes(read(r1, r2)))
            value = r0
        elif pc == 0x81D935DC:
            value = data + 40 * r2
        elif pc == 0x818FE0BE:
            value = roll
        elif pc == 0x8170469E:
            put(arm.UC_ARM_REG_S0, 0)
        elif pc == 0x8168CAEE:
            store(r2, "3f", 10 if r1 == 43 else 100 + r1, 120, 300)
        elif pc == 0x8168D532:
            assert r1 == 43
            value = matrix
        elif pc == 0x81DEEC6C:
            # Count every request. Simulate one member of each multi-shot
            # volley to stay within run's budget, skipping the melee rows.
            events.append((age, r2))
            duplicate = r2 in (4, 49, 96) and events.count((age, r2)) > 1
            if r2 not in (54, 55, 107) and not duplicate:
                return
        elif pc == 0x816FE058:
            checked.append(r0)
        elif pc == 0x818DDD36 and r1 == 60:
            warnings.append(age)
        elif pc == 0x81164FA8:
            value = scene + 256
        elif pc == 0x81919CAE:
            value = 0xFFFFFFFF
        elif pc in (0x8183B51C, 0x8183EF72, 0x8183B4B2, 0x816F377C, 0x8183B4F2):
            value = 1
        put(arm.UC_ARM_REG_R0, value)
        put(arm.UC_ARM_REG_PC, reg(arm.UC_ARM_REG_LR))

    for pc in (
        0x81898A2C, 0x823D2010, 0x81D935DC, 0x818FE0BE, 0x8170469E, 0x8168CAEE,
        0x8168D532, 0x81DEEC6C, 0x816FE058, 0x818DDD36,
        0x81919CAE, 0x8183B51C, 0x8183EF72, 0x8183B4B2, 0x816F377C, 0x8183B4F2,
        0x81DBBF0E, 0x81EC73D0, 0x81DBACBE, 0x81F1A0E4, 0x8166D520,
        0x820EA610, 0x820EA624, 0x81DBBEB6, 0x816F2F1E, 0x816A141A, 0x81677B1C,
        0x81EC5B28, 0x81EC5B3A, 0x81F497FC, 0x81F49976, 0x81677C66, 0x81702950,
        0x81164FA8, 0x8186C630, 0x816F2AEA, 0x81693396, 0x81AC486E, 0x81F98880,
    ):
        cleanup.callback(cpu.hook_del, cpu.hook_add(UC_HOOK_CODE, stub, begin=pc, end=pc))

    def reset(clip, speed=1.0):
        nonlocal age
        age = 0
        events.clear()
        warnings.clear()
        write(actor, bytes(3824))
        store(actor + 3, "B", 130)
        store(actor + 16, "B", 1)
        store(actor + 20, "BB", 3, 49)
        store(actor + 184, "3f", 1.2, 1.2, 1.2)
        store(actor + 476, "4f", 0, 2 * speed, 0, 1000)
        store(actor + 812, "H", 1000 + clip)
        store(actor + 2040, "H", 1)
        store(actor + 2848, "f", speed)
        store(hunter + 172, "3f", 10, 120, 6000)
        write(0x1320000, bytes(0x40000))
        write(0x843B96E0, bytes(2560))
        store(matrix + 256, "64I", *(0x1320000 + i * 512 for i in range(64)))
        store(0x83176C20, "II", 64, matrix + 256)
        store(head, "I", 0)

    def dispatch(sample):
        store(actor + 476, "f", sample)
        run(0x81ABEEEE, actor, actor + 1296)
        return get(head, "I")

    def tick(t, scan=True):
        nonlocal age
        age = t
        # Clock, live shell list, then hunter history before intersection.
        checked.clear()
        run(0x817006A6)
        run(0x81DBAEAA)
        if scan:
            run(0x816FF410)

    def radius(p):
        return get(get(p + 160, "I") + 12, "f") * get(p + 236, "f")

    # 81EC71DA checks the saved action and clip after the updater. Change
    # one at a time, then watch for both stale contacts and late children.
    for row, clip, sample, count, mask, first in (
        (4, 124, 218, 20, 2, 4),
        (96, 133, 320, 12, 6, 33),
        (40, 125, 190, 1, 4, 25),
        (42, 133, 154, 1, 4, 8),
    ):
        for change in (0, 2, 4):
            reset(clip)
            p = dispatch(sample)
            assert events.count((0, row)) == count and get(p + 6) == row
            events.clear()
            for t in range(4):
                tick(t)
            assert get(p + 344, "I") & 6 == mask, row
            if row == 4:
                assert checked == [p] and math.isclose(radius(p), 120, abs_tol=0.01)
            if change == 2:
                store(actor + 21, "B", 0)
            if change == 4:
                store(actor + 812, "H", 1065)
            cancelled = bool(mask & change)
            for t in range(4, first + 1):
                tick(t)
                if t == 4:
                    assert (get(p + 15, "B") == 0) == cancelled, (row, change)
                assert bool(checked) == (not cancelled and t == first), (row, change, t)
            if row == 96:
                assert events == ([] if cancelled else [(16, 43)]), events
            if row == 4:
                store(p + 60, "f", 0)
                tick(5)
                assert events == ([] if cancelled else [(5, 51)]), events

    # A shell can reach the hunter pass with zero radius. Check positive
    # damage windows separately from lifetime. Ages for 43 start at 96.
    for speed, tail, slam, crack, vent in (
        (1.0, (5, 7), (25, 26), (8, 9), 33),
        (1.1, (4, 7), (22, 23), (7, 8), 31),
        (1.2, (4, 6), (21, 21), (6, 7), 30),
    ):
        for row, clip, sample, (first, last) in (
            (39, 125, 124, tail), (40, 125, 190, slam),
            (42, 133, 154, crack), (43, 133, 320, (vent, 86)),
        ):
            reset(clip, speed)
            dispatch(sample)
            for t in range(last + 2):
                store(actor + 476, "f", sample + 2 * speed * t)
                if row == 43 and t == 18:  # Cut after 96 has already emitted 43.
                    store(actor + 21, "B", 0)
                    store(actor + 812, "H", 1065)
                tick(t)
                live = any(get(p + 6) == row and radius(p) > 0 for p in checked)
                assert live == (first <= t <= last), (row, speed, t)
            if row == 43:
                p = get(head, "I")
                for t in range(88, 123):
                    tick(t, scan=False)
                    assert (get(p + 110) == 82) == (t == 122), (speed, t)
                    assert (radius(p) > 0) == (t == 122), (speed, t)

    # 92 inserts each 38 at the list head. Child age 0 is allocation,
    # age 1 its first callback. All four must outlive the parent's clip.
    for speed, first, last, outer in (
        (1.0, 8, 81, 6000), (1.1, 7, 73, 5577.15), (1.2, 7, 67, 4952.35)
    ):
        reset(123, speed)
        parent = dispatch(220)
        tick(-1)
        assert get(parent + 6) == 92 and xyz(parent + 56) == (135, 0, 600)
        rings, serials = {}, {}
        births = [int(offset / (2 * speed)) for offset in (0, 40, 80, 120)]
        for t in range(births[-1] + last + 2):
            store(actor + 476, "f", 264 + 2 * speed * t)
            if t == births[-1] + 1:
                store(actor + 812, "H", 1065)
            tick(t)
            if t in births:
                p = get(head, "I")
                assert get(p + 6) == 38 and get(p + 8, "B") == 0
                rings[p] = t
            for p, born in rings.items():
                elapsed = t - born
                if elapsed == 1:
                    serials[p] = get(p + 220)
                if p in checked:
                    assert get(p + 220) == serials[p]
                assert (p in checked) == (first <= elapsed <= last), (speed, born, elapsed)
                if elapsed in (first, last):
                    expect = 256.608 if elapsed == first else outer
                    assert math.isclose(radius(p), expect, abs_tol=0.01), (speed, radius(p))
        assert len(set(serials.values())) == 4 and len(events) == 5, (serials, events)

    # Drive all 35 markers through the dispatcher. The full hunter loop
    # exceeds run's instruction budget at this density, so scan overlaps below.
    reset(127, 1.2)
    trails = {}
    for clip, start, count in ((127, 54, 10), (128, 4, 12), (129, 4, 13)):
        store(actor + 812, "H", 1000 + clip)
        for sample in range(start, start + count * 4, 4):
            p = dispatch(sample)
            tick(0, scan=False)
            assert get(p + 6) == 41 and xyz(p + 56) == (100, 0, 300)
            trails[p] = get(p + 220)
    tick(1, scan=False)
    assert len(set(trails.values())) == 35 and all(trails.values())
    assert all(get(p + 220) == serial and get(p + 106) == 200 for p, serial in trails.items())

    # 81DF3740. Mark just A in the hunter history. B still qualifies.
    for interrupt in (False, True):
        reset(129, 1.2)
        a, b = dispatch(4), dispatch(8)
        store(actor + 476, "f", 269)
        for t in range(3):
            tick(t)
        assert set(checked) == {a, b} and math.isclose(radius(a), 160, abs_tol=0.01)
        serial = get(a + 220)
        store(hunter + 1186, "H", serial)
        tick(3)
        assert checked == [b] and get(a + 106) == 200
        store(hunter + 1186, "H", 0)
        if interrupt:
            store(actor + 812, "H", 1065)
        else:
            store(actor + 476, "f", 270)
        for t in range(100):
            tick(t)
            if t == 0:
                store(actor + 812, "H", 1127)  # Re-entering cannot refresh old trails.
            assert set(checked) == ({a, b} if t < 99 else set()), (interrupt, t)
            assert get(a + 106) == (100 - t if t < 99 else 0), (interrupt, t)
            assert get(a + 220) == serial

    # 81DF1B08 subtracts roll % 20 before scaling. Supply a descending
    # projectile at t=10 and test the inclusive XZ trigger at a different Y.
    for roll, distance, burst in ((0, 201, 332), (19, 201, 316), (0, 200, 25)):
        reset(143, 1.2)
        p = dispatch(150)
        for t in range(burst + 1):
            if t == 10:
                store(p + 84, "f", -10)
                x, _, z = xyz(p + 56)
                store(hunter + 172, "3f", x + distance, 100, z)
            tick(t)
            if t == 10:
                assert get(p + 60, "f") == 10
            if t == 11:
                assert (get(p + 106) == 16) == (distance == 200)
        assert events == [(0, 49)] * 10 + [(burst, 50)], events

    # Joint 43 identity basis. Row 44 starts at local +Y, with a single
    # sphere behind the projectile tip. Row 40 never gets the 39/103 offset.
    reset(134)
    p = dispatch(260)
    tick(0)
    assert get(p + 6) == 44 and xyz(p + 56) == (10, 220, 300)
    assert math.isclose(math.hypot(*xyz(p + 80)), 200, abs_tol=0.01)
    shape = get(p + 160, "I")
    assert get(shape, "I") == 121 and radius(p) == 500 and xyz(shape + 16) == (0, 0, -500)
    for clip, x in ((125, 130), (126, -110)):
        for speed in (1.1, 1.2):
            reset(clip, speed)
            p = dispatch(124)
            assert events == [(0, 39), (0, 103)]
            expected = (x, 0, 420) if speed > 1.1 else (10, 0, 300)
            assert xyz(p + 56) == xyz(get(p + 20, "I") + 56)
            assert math.dist(xyz(p + 56), expected) < 0.001, (clip, speed, xyz(p + 56))
            slam = dispatch(190)
            assert get(slam + 6) == 40 and xyz(slam + 56) == (10, 0, 300)

    # 135@126 selects a secondary hunter by XZ. Follow until the first
    # warning, then keep the locked position through the 46 spawn.
    for speed, lock, burst in ((1.0, 24, 51), (1.1, 20, 45), (1.2, 18, 42)):
        reset(135, speed)
        store(actor + 1826, "b", -1)
        store(hunter + 172, "3f", 5000, 800, 0)
        p = dispatch(126)
        assert p and get(p + 6) == 45
        for t in range(burst + 1):
            store(hunter + 172, "f", 100 + t)
            tick(t)
            if t:
                assert xyz(p + 56) == (100 + min(t, lock), 0, 0), (speed, t)
        assert warnings == [lock + i for i in (1, 6, 11)], (speed, warnings)
        assert events == [(0, 45), (burst, 46)], events
        assert xyz(get(head, "I") + 56) == (100 + lock, 0, 0)
    print("Vita world shells: interruptions, rings, trails, mines, tail and burrow verified")
