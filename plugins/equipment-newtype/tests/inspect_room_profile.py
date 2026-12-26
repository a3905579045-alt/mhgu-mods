"""Inspect GU 1.4 equipment profiles in separate ARM instances, without networking.

Feed the same captured messages to GU, the SDK and Classic with Newtype loaded.
Actual transport remains untested.
"""

from unicorn import UC_HOOK_CODE
from unicorn.arm_const import UC_ARM_REG_R1
from verify_newtype import ROOT, Replay, StrictGame, install_fake_heap
from weapon_cases import tuning


class ProfileReplay(Replay):
    grid_hooks = Replay.grid_hooks | {0x202640, 0x202764, 0x202894, 0x274400, 0x9FC3D8}
    inline_hooks = Replay.inline_hooks | grid_hooks


def profile_procedure(g):
    # Register netPlData with GU's type name, allocator and field codecs.
    dti = 0x185B1F8
    g.run(0x7AEDCC, dti, 0x155A71A, 0, 1472, 0, 0, 0)
    g.put(dti, 0x17425A8)
    assert g.run(0x7AEF68, g.get(dti + 28)) == dti
    # Replace the shared descriptor pool. GU still builds the actual field list.
    g.stub(0x7BB638, lambda *_: g.alloc(56))
    g.stub(0x7BB7B8, lambda fields, *_: fields)
    g.net = g.alloc(0x16280)
    g.put(0x18843F0, g.net)
    procedure = g.alloc(76)
    g.put(procedure, 0x17432EC)
    g.put(procedure + 16, 1)
    g.put(procedure + 36, 0x12345678)  # Synthetic route shared by the two fixtures.
    return procedure


def weapon(g, eq):
    """GU weapon category, row, and first parameter word (bowgun parts)."""
    return g.half(eq + 28) & 31, g.half(eq + 30), g.get(eq + 40)


def receiver_for(image, modules):
    if modules:
        g = ProfileReplay(image, modules)
        assert 0x202894 in g.trampolines and 0x274400 in g.trampolines
        if "plugin" in modules:
            assert g.snapshot()[1] == 0
    else:
        g = StrictGame(image)
        install_fake_heap(g)
        g.manager = g.alloc(50000)
        g.put(0x1885B58, g.manager)
    procedure = profile_procedure(g)
    receiver, node = g.alloc(17504), g.alloc(32)
    g.put(0x21268DC, receiver)
    g.put(receiver + 44, node)
    g.put(node + 16, g.get(procedure + 36))
    g.put(node + 20, procedure)
    # Slot one is present. Omit the food manager, GUI and stat recalculation.
    g.stub(0x22D8B4, lambda _, slot, *_args: int(slot == 1))
    for addr in (0x26E580, 0x26FC24, 0x561F44):
        g.stub(addr, lambda *_: 0)
    food = g.alloc(16)
    g.stub(0x4D31E8, lambda *_: food)

    def copy_label(dst, src, n, _):
        value = bytes(g.cpu.mem_read(src, n)).split(b"\0", 1)[0]
        g.cpu.mem_write(dst, value.ljust(n, b"\0"))
        return dst

    g.stub(0x13EFE3C, copy_label)
    peer = g.manager + 7004 + 1376
    g.run(0x26E354, peer)
    streams, consumed = [], []

    def on_decode(cpu, *_):
        streams.append(cpu.reg_read(UC_ARM_REG_R1))

    def on_receive(*_):
        consumed.append(g.get(streams.pop() + 8))

    g.cpu.hook_add(UC_HOOK_CODE, on_decode, begin=0x1E4F84, end=0x1E4F84)
    original = g.trampolines.get(0x202894, 0x202894)
    g.cpu.hook_add(UC_HOOK_CODE, on_receive, begin=original, end=original)

    def receive(data):
        consumed.clear()
        buf = g.alloc(len(data))
        g.cpu.mem_write(buf, data)
        g.run(0xBB98EC, receiver, 1, buf, len(data), count=20000000)
        assert len(consumed) == 1 and not streams
        assert g.run(0x27617C, g.manager, 1) == peer
        return weapon(g, peer), consumed[0]

    return receive


def capture(image):
    g = ProfileReplay(image, ["sdk", "plugin"])
    g.put(g.scene + 76, 7)
    procedure = profile_procedure(g)
    state = g.alloc(256)
    g.put(g.net + 520, state)
    g.put(state + 232, 2)
    g.put(g.net + 1052, procedure)
    g.put(0x21267D4, g.alloc(528))
    g.put(g.get(0x21267D4) + 520, g.net)
    g.put(0x21268DC, g.alloc(17504))
    sent = []
    g.stub(
        0xB2BF40,
        lambda _, buf, n, target: sent.append((target, bytes(g.cpu.mem_read(buf, n)))),
    )

    def sample(*mods, look=None):
        # Supply the live copy explicitly to isolate the codec from GU's
        # normal choice of source in 227D68. No writes to the Classic slots.
        eq = g.equip_file("iron_hbg", look=look, tuning=tuning(*mods))
        sent.clear()
        g.run(0x202764, procedure, eq, 0, 1, count=20000000)
        assert len(sent) == 1 and sent[0][0] == 1
        data = sent[0][1]
        base = g.run(0x13F03C, g.tables, eq + 24)
        capacity = g.cpu.mem_read(g.get(eq + 1060) + 60 * 12 + 5, 1)[0]
        print(
            "explicit",
            weapon(g, eq),
            "fixture model",
            g.half(base + 8),
            "magazine",
            capacity,
            "bytes",
            len(data),
        )
        return data

    bare = sample()
    tuned = sample("internal_6")
    styled = sample("internal_6", look="steel_hbg")
    modified = sample("internal_6", "scope_1", "heavy_barrel_1", look="steel_hbg")
    print(
        "identical after magazine / look / GU parts change",
        bare == tuned,
        tuned == styled,
        styled == modified,
    )

    # Observe the current implementation without making today's sender
    # mismatch a permanent expectation for future network support.
    g.cpu.mem_write(g.net + 1598, b"\x01")
    for addr in (0x276054, 0x25957C, 0x26FC24):
        g.stub(addr, lambda *_: 0)
    print(
        "actor",
        weapon(g, g.get(g.actor + 5060)),
        "GU source",
        weapon(g, g.run(0x275A30, g.manager)),
        "published active",
        g.snapshot()[1],
    )
    profiles = []
    for dst, expected in ((0xFFFFFFFF, 0xC0), (1, 1)):
        sent.clear()
        g.run(0x227D68, g.net, 0, dst, count=20000000)
        assert len(sent) == 1 and sent[0][0] == expected
        profiles.append(sent[0][1])
    return profiles, bare, modified


def inspect(image):
    profiles, bare, modified = capture(image)
    baseline = None
    for modules in ([], ["sdk"], ["sdk", "plugin"]):
        receive = receiver_for(image, modules)
        broadcast, unicast = map(receive, profiles)

        # Alternate the GU parts so a stale row cannot pass as a fresh receipt.
        # Extra bytes exist only in the receiving fixture, after transport.
        ordinary = receive(bare)
        parts = receive(modified)
        restored = receive(bare)
        assert ordinary[0] != parts[0] and restored == ordinary
        padded = modified + bytes(range(32))
        padded_parts = receive(padded)
        restored = receive(bare)
        assert padded_parts == parts and restored == ordinary
        result = broadcast, unicast, ordinary, parts
        if baseline is None:
            baseline = result
        assert result == baseline
        print("GU", *modules, "broadcast", broadcast, "unicast", unicast)
        print("parts", parts[0], "read", parts[1], "of", len(padded), "bytes once")
        print("next profile", restored[0])


if __name__ == "__main__":
    inspect((ROOT / "research/mhgu/main.elf").read_bytes())
