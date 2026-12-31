"""Replay the Vita MOT loop reader and em130's charge over multiple laps."""

import struct

from unicorn import UC_HOOK_CODE, arm_const as arm


def verify_loops(cpu, run):
    actor, raw, motion = 0x1050000, 0x1051000, 0x1051100
    read, write = cpu.mem_read, cpu.mem_write
    reg, put = cpu.reg_read, cpu.reg_write

    def execute(start, end):
        cpu.emu_start(start | 1, end, count=100)
        assert reg(arm.UC_ARM_REG_PC) == end, hex(reg(arm.UC_ARM_REG_PC))

    # em130.pac member 2, MOT header +12..19 (identical on all three layers).
    def restart(fields):
        write(raw + 12, bytes.fromhex(fields))
        put(arm.UC_ARM_REG_R10, raw)
        put(arm.UC_ARM_REG_R5, motion)
        execute(0x8100118A, 0x810011B4)  # Build the runtime loop flag and sample.
        run(0x81007FFE, motion, actor + 484)
        if reg(arm.UC_ARM_REG_R0):
            return struct.unpack("<f", read(actor + 484, 4))[0]
        return None

    write(actor, bytes(3824))
    assert restart("01000000 00002041") == 10  # MOT 3
    first = restart("01000000 0000e442")  # MOT 17 at 0x9590
    assert first == 114
    assert restart("00000000 00000000") is None  # MOT 51
    assert restart("01000000 0000f442") == 122  # MOT 145

    def external(_, pc, *_args):
        if pc == 0x81DEEDFC:
            hits.append((tick, reg(arm.UC_ARM_REG_R2)))
        put(arm.UC_ARM_REG_PC, reg(arm.UC_ARM_REG_LR))

    # Only stub pose sampling and SDT submission. Run the actual 106 gate
    # (81733142) and single-precision MOT advance, including the wrap branch.
    for r in (
        arm.UC_ARM_REG_R4, arm.UC_ARM_REG_R7, arm.UC_ARM_REG_R8,
        arm.UC_ARM_REG_R10, arm.UC_ARM_REG_R11,
    ):
        put(r, actor)
    put(arm.UC_ARM_REG_R6, 0)
    put(arm.UC_ARM_REG_R9, 0)
    hooks = [
        cpu.hook_add(UC_HOOK_CODE, external, begin=pc, end=pc)
        for pc in (0x81008020, 0x81DEEDFC)
    ]
    try:
        for speed, ticks in ((1.0, [53, 137]), (1.1, [48, 124]), (1.2, [44, 114, 184])):
            write(actor + 2848, struct.pack("<f", speed))
            for loop, expected in ((first, ticks[:1]), (0, ticks)):
                write(actor + 476, struct.pack("<ffffI", 0, speed * 2, loop, 166, 1))
                hits, wraps = [], []
                sample = 0
                for tick in range(200):
                    execute(0x81AC2ED0, 0x81AC2EF0)
                    execute(0x8173233C, 0x81732274)
                    previous = sample
                    sample, = struct.unpack("<f", read(actor + 476, 4))
                    if sample < previous:
                        wraps.append(sample)
                assert len(wraps) >= 2 and set(wraps) == {loop}, (speed, loop, wraps)
                assert hits == [(t, 7) for t in expected], (speed, loop, hits)
    finally:
        for hook in hooks:
            cpu.hook_del(hook)
    print("Vita MOT 3/17/51/145: SDT 7 fires once at loop 114, repeats at loop 0")
