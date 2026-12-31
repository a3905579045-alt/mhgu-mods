"""Replay Vita rear proximity, ordinary threat and a first hit before combat."""
import argparse
import struct
import sys
from pathlib import Path

from unicorn import UC_HOOK_CODE, arm_const as arm

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools/mhfz-monster-port"))
from trace_actions import machine


def check(emd):
    cpu = machine((ROOT / "research/mhfz/eboot.bin.elf").read_bytes())
    cpu.mem_map(0x1000000, 0x20000)
    actor, hit, environment, row = 0x1001000, 0x1003000, 0x1004000, 0x1009000
    hunter, stack, stop = 0x83A28E70, 0x101C000, 0x101E000

    def write(p, fmt, value):
        cpu.mem_write(p, struct.pack("<" + fmt, value))

    def read(p, fmt="B"):
        return struct.unpack("<" + fmt, cpu.mem_read(p, struct.calcsize("<" + fmt)))[0]

    def run(start, *args, end=stop):
        for i, value in enumerate(args):
            cpu.reg_write(arm.UC_ARM_REG_R0 + i, value)
        for register, value in ((arm.UC_ARM_REG_R9, actor), (arm.UC_ARM_REG_R4, actor),
                                (arm.UC_ARM_REG_R10, 0), (arm.UC_ARM_REG_SP, stack),
                                (arm.UC_ARM_REG_LR, stop | 1)):
            cpu.reg_write(register, value)
        cpu.emu_start(start | 1, end, count=10000)
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == end

    def stub(cpu, pc, size, result):
        cpu.reg_write(arm.UC_ARM_REG_R0, result)
        cpu.reg_write(arm.UC_ARM_REG_PC, cpu.reg_read(arm.UC_ARM_REG_LR))

    # Ordinary living actors, no skill or special-state overrides. Supply
    # a rear bearing to 8169C81C, leaving distance and sector tests native.
    for address in (
        0x81CC5438, 0x81BB1DB4, 0x8168C9F6, 0x817219DE, 0x816B0C24,
        0x812E9CE4, 0x816B0A9E, 0x8114690C, 0x81846E18, 0x81849CB6,
        0x816B04FC, 0x8182D384, 0x81900FB4, 0x8112DA4C, 0x816B008A,
        0x816B00EE, 0x816B02EA, 0x816B06E4, 0x816B0044, 0x8182B166,
    ):
        cpu.hook_add(UC_HOOK_CODE, stub, 0, begin=address, end=address)
    for address, result in (
        (0x81849A84, 9000), (0x8183EF72, 150), (0x8168D472, row),
        (0x81719FC4, 0xC000), (0x8168ED54, row + 256), (0x8183B51C, 1),
    ):
        cpu.hook_add(UC_HOOK_CODE, stub, result, begin=address, end=address)
    write(0x82C3B320, "I", environment)
    write(0x82C3B324, "I", row + 512)
    for p in (environment + 9210, environment + 9672, hunter):
        write(p, "B", 1)

    def reset(species):
        cpu.mem_write(actor, bytes(3824))
        cpu.mem_write(hit, bytes(256))
        for offset, value in ((0, 1), (3, species), (1045, 1), (1826, 255), (2822, 1)):
            write(actor + offset, "B", value)
        write(actor + 2248, "I", hit)
        write(actor + 2040, "H", 3)
        write(hunter + 2040, "H", 3)
        write(actor + 1968, "I", read(0x8257DDF4 + 40 * species + 12, "I"))
        run(0x8169C46A, actor, 0)

    for species, radius, near, far in ((95, 1000, 3000, 5000), (130, 300, 1000, 8000),
                                       (146, 1000, 700, 5000), (158, 300, 1200, 5000)):
        start = struct.unpack_from("<I", emd, 8)[0] + 52 * species
        cpu.mem_write(row, emd[start:start + 52])
        for distance, y in ((radius, 0), (radius + 1, 0), (radius, 100), (2000, 0)):
            reset(species)
            write(hunter + 180, "f", -distance)
            write(hunter + 176, "f", y)
            run(0x8169C81C, actor)
            assert read(actor + 2804, "H") == 0x8000
            assert read(actor + 2687) == int(distance == radius and y == 0)
            if distance == 2000:
                run(0x8168BBF0, end=0x8168BCA8)
                assert read(actor + 2680) == 1 and read(actor + 2678, "h") == 900
                assert read(actor + 2788, "i") == read(actor + 2824, "i") == 30000
                run(0x8169C81C, actor)
                assert read(actor + 2687) == 1 and read(actor + 2688, "h") == 1800
        for distance, delta in ((near, 10), (near + 1, 5), (far, 5), (far + 1, 0)):
            reset(species)
            write(hunter + 180, "f", -distance)
            run(0x8169C81C, actor)
            assert read(actor + 2824, "i") == delta, (species, distance, read(actor + 2824, "i"))
        for address, fmt, value in ((hunter + 2040, "H", 4), (hit + 12, "B", 255),
                                    (hit + 146, "B", 1), (actor + 2680, "B", 1)):
            reset(species)
            write(address, fmt, value)
            run(0x8168BBF0, end=0x8168BCA8)
            assert read(actor + 2824, "i") == 0
        reset(species)
        for count in range(1, 4):
            write(actor + 2124, "h", count)
            run(0x8169B88A, actor)
            assert read(actor + 2824, "i") == 3000 * count
            assert read(actor + 2687) == int(count == 3)
        print(f"Vita {species}: rear proximity, distance bands, first hit and ordinary threat verified")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("emd", type=Path)
    check(parser.parse_args().emd.read_bytes())
