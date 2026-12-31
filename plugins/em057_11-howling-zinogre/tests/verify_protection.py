"""Replay Howling Zinogre's incoming hits with the packaged GU and SDK code."""

import argparse
import struct
from pathlib import Path
from unittest.mock import patch

from verify_breaks import Vita, arm, gu
from verify_identity import (
    ENEMY, HOWLING, PLUGIN, SDK_NRO, Game, MonsterLink,
    initialize_ailments, load_attack_shapes, member,
)


def check(args):
    # The SDK dispatches the species reaction immediately before GU 9A828.
    # Include the real Forge trampoline when reusing the part-damage fixture.
    hooks = Game.grid_hooks | {0x9A828, 0x9D8B4}
    with (
        patch.object(Game, "grid_hooks", hooks),
        patch.object(Game, "inline_hooks", Game.inline_hooks | hooks),
    ):
        g, actor, status, _ = gu(args.arc, args.plugin, args.sdk)
    assert {0x9A828, 0x9D8B4} <= g.trampolines.keys()
    write = g.cpu.mem_write

    def stub(pc, fn):
        if pc in g.traps:
            g.cpu.hook_del(g.traps.pop(pc))
        g.stub(pc, fn)

    def byte(p):
        return g.cpu.mem_read(p, 1)[0]

    clips, requests = [], []
    stub(0xAFF40, lambda _, clip, *_rest: clips.append(clip))
    stub(0x76AFC, lambda _, group, slot, _mode: requests.append((group, slot)))
    clock = g.alloc(128)
    g.put(0x2126764, clock)
    for addr, size in ((0x18977A0, 1024), (0x188AE38, 65536), (0x18581C8, 88), (0x21270E0, 128)):
        g.put(addr, g.alloc(size))
    g.put(actor + 28, 0x3F800000)
    write(actor + 30288, struct.pack("<H", HOWLING))
    write(status + 560, b"\x07")
    write(status + 464, struct.pack("<3f", 0, 0, 500))
    for offset in (908, 916, 920):
        g.put(status + offset, 0x3F800000)
    param = g.run(0xBAAAC, actor, 2)
    for offset in (12, 20, 28):
        g.put(param + offset, 0x3F800000)
    g.run(0xBABF4, actor)
    g.run(0x9D1A8, actor, 7)
    g.run(0x9CE0C, actor)
    assert g.get(status + 936) == 0x22
    initialize_ailments(g, actor)
    initial = bytes(g.cpu.mem_read(actor, 51904)), bytes(g.cpu.mem_read(status, 24576))
    revision = 0

    def tick(frames=0, ended=False):
        write(clock + 104, struct.pack("<f", frames))
        write(actor + 1206, bytes([4 if ended else 0]))
        g.run(g.hooks[0xADB3C], actor)

    def enter(slot, group=3, frames=0):
        write(actor + 29664, bytes((group, slot)))
        write(status + 417, b"\0")
        tick(frames)

    def spawn(hp=3999):
        nonlocal revision
        revision += 1
        write(actor, initial[0])
        write(status, initial[1])
        write(status + 23744, bytes([revision]))
        g.put(status + 880, hp)
        clips.clear()
        requests.clear()

    def hit(part, power, cut=0):
        write(status + 1092, b"\1")
        g.run(0x9D6F8, actor, part, power, 0)
        if cut:
            g.run(0x9D8B4, actor, part, 1, cut, 0, 0)
        g.run(0x97DDC, actor)
        result = g.get(status + 880), g.half(status + 942)
        g.run(0x9D67C, actor)
        return result

    # 81B3A6A0 / 81B3C8E0 / 81B3C9CA and the 148/173 motion callbacks.
    # Each fresh spawn must drop the previous actor's +2731 timer.
    for slot, clip in ((173, 177), (149, 67), (150, 188), (151, 173), (152, 191),
                       (153, 192), (145, 148), (142, 173), (147, 173)):
        spawn()
        enter(slot)
        assert clips == [clip], (slot, clips)
        assert hit(0, 1300) == (2699, 0)
        assert g.run(0x9D428, actor, 0) == 1 and g.half(status + 958) == 1300
        assert hit(0, 1300) == (1399, 0)
        assert byte(status + 23742) == 2 and not requests  # horn still awarded
        assert hit(0, 1400) == (1, 0) and not requests
        spawn()
        enter(slot)
        assert hit(7, 2800, 2800) == (1199, 0)
        assert g.half(status + 1044) == 1 and not byte(status + 1041) and not requests

    # Unprotected 193, then a new 177 preceded by a turn on the same GU slot.
    spawn()
    enter(154)
    assert clips == [193] and hit(0, 1300) == (2699, 3) and requests == [(10, 7)]
    spawn()
    g.put(status + 84, 0x8000)
    enter(173)
    assert clips == [37] and hit(0, 1300) == (2699, 3) and requests == [(10, 7)]
    requests.clear()
    tick(ended=True)
    assert clips == [37, 177] and hit(0, 1300) == (1399, 0) and not requests

    # Four Vita ticks. Repeated frames cannot expire the protection, and
    # neither the buffered cut nor a fatal hit may fire on its own at expiry.
    spawn()
    enter(173)
    tick(12)  # an active 177 refreshes the timer even across a large step
    assert hit(7, 2799, 2799) == (1200, 0)
    enter(154, frames=7)
    tick()
    assert hit(7, 1, 1) == (1199, 0) and g.half(status + 1044) == 1
    tick(1)
    assert not requests and not byte(status + 1041)
    assert hit(7, 1, 1) == (1198, 14) and requests == [(10, 114)]
    assert byte(status + 1041) == 1
    spawn(100)
    enter(173)
    assert hit(0, 120) == (1, 0)
    enter(154, frames=8)
    assert g.get(status + 880) == 1 and not requests
    assert hit(0, 1) == (0, 1) and requests == [(11, 0)]

    # 8168A024 (sleep) and 81689CC2 (paralysis) set +2195 bits 1
    # and 3. Run the real species predicate, including 81D96FB0.
    vita = Vita([])
    for active, flags, allowed in ((0, 0, 1), (0, 1, 1), (0, 2, 0), (0, 4, 1),
                                  (0, 8, 0), (0, 16, 1), (1, 2, 1), (1, 8, 1)):
        vita.cpu.mem_write(vita.actor + 2194, bytes((active, flags)))
        vita.run(0x81B41A34, vita.obj)
        assert vita.cpu.reg_read(arm.UC_ARM_REG_R0) == allowed
    for channel, limit, slot in ((11, 500, 29), (13, 700, 31)):
        for offset in (-1, 0):
            spawn()
            enter(154)
            # Build up half on an earlier hit. GU queues the remaining
            # dose before calling the tail predicate on the cutting hit.
            g.run(0x9D8B4, actor, 0, channel, 0, limit, 0)
            assert hit(0, 1) == (3998, 0)
            g.run(0x9D8B4, actor, 7, channel, 0, limit + 2 * offset, 0)
            result = hit(7, 2800, 2800)
            if offset < 0:
                assert requests == [(10, 114)] and byte(status + 1041)
            else:
                assert requests == [(10, slot)], (channel, result, requests)
                assert not byte(status + 1041) and g.half(status + 1044) == 1
    print("Vita/GU: sleep and paralysis outrank severing only at their threshold.")

    # The secondary pool also has a separate pose veto (81B36CB8).
    spawn()
    enter(98, group=10)
    assert clips == [116]
    assert hit(7, 1, 2800) == (3998, 0) and g.half(status + 1044) == 1
    assert not requests and not byte(status + 1041)

    # At exactly 80% the gate skips both the turn and 177.
    stub(g.get(g.get(actor) + 988), lambda *_: 0)  # no EMC successor in this scene
    spawn(6400)
    enter(173)
    assert not clips and hit(0, 1300) == (5100, 3) and requests == [(10, 7)]

    # The sever reaction itself (4:7) writes +2731 as long as 111 plays.
    spawn()
    g.run(0xA3C94, actor, 1)
    write(status + 23755, bytes([7 << 3]))
    enter(114, group=10)
    assert clips == [111] and hit(0, 1300) == (2699, 0) and not requests

    # Only kind 3 is filtered. Native control reactions still reach 76AFC.
    for channel, dose, slot in ((11, 1000, 29), (13, 1400, 31)):
        spawn()
        enter(173)
        g.run(0x9D8B4, actor, 0, channel, 0, dose, 0)
        hit(0, 1)
        assert requests == [(10, slot)], (channel, requests)
    spawn()
    enter(173)
    g.run(0x9DB54, actor, 0, 0, 300)
    hit(0, 1)
    assert requests == [(10, 32)], requests
    print("Verified protected clips, pre-turn, part awards, sever, control and death boundaries.")

    # Load the converted BDD at the native resource offsets. HTS is a
    # single radius-1 hunter shot. Joint spacing isolates the head sphere.
    body = member(args.arc, r"enemy\hit_data\em057_11_bodydata")
    assert struct.unpack_from("<I", body, 8)[0] == 31
    gates = [struct.unpack_from("<H", body, 16 + 44 * i + 12)[0] for i in range(31)]
    assert gates == [0x400] * 30 + [0x401], gates
    spawn(8000)
    bdd, raw = g.alloc(112), g.alloc(len(body))
    write(raw, body)
    g.put(bdd, 0x1732D3C)
    g.put(bdd + 100, raw)
    g.put(bdd + 104, raw + 16)
    g.put(actor + 30156, bdd)
    g.put(0x18533F8 + 16, 0x1898670)
    write(actor + 46585, b"\1")
    write(actor + 30290, b"\1")
    collision, bones, mapping = g.alloc(10400), g.alloc(160 * 51), g.alloc(256)
    g.put(0x1857830, collision)
    g.put(actor + 1172, bones)
    g.put(actor + 1176, mapping)
    write(mapping, bytes(range(51)) + b"\xff" * 205)
    for i in range(51):
        write(bones + 160 * i + 16, struct.pack(
            "<16f", 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 400 * i, 0, 0, 1
        ))
    stub(0x5CEB4, lambda _, i, *_rest: actor if i == 0 else 0)
    for pc in (0x7AF3A0, 0x7AF37C):
        stub(pc, g.alloc)
    for pc in (0x276748, 0x258FFC, 0x1798CC, 0x18015C, 0x16DA88, 0x67254, 0x16DB68):
        stub(pc, lambda *_: 0)
    hunter, contact = g.alloc(16000), g.alloc(184)
    g.put(hunter + 5060, g.alloc(1024))
    g.put(hunter, g.alloc(2600))
    noop = g.alloc(4)
    stub(noop, lambda *_: 0)
    g.put(g.get(hunter) + 148, noop)
    shot = struct.pack("<4s5IHH8xf32x", b"HTS\0", 0x20131015, 1, 0, 1, 24, 0, 0xFFFF, 1.)
    g.put(contact + 132, load_attack_shapes(g, shot))
    g.put(contact + 28, 32)
    g.put(contact + 12, hunter)
    g.put(contact + 48, 1)
    g.put(contact + 56, 100)
    g.put(contact + 152, 0x3F800000)

    def shoot(expected):
        g.run(0x16ABAC, collision)
        assert g.get(collision + 8220) == 31
        write(collision + 8240 + 32 * 32, struct.pack("<B3x4f", 1, 1, 9200, 15, 20))
        before = g.get(status + 880)
        g.run(0x16C0C0, collision, contact, actor)
        assert g.half(status + 1160) == expected
        g.run(0x97DDC, actor)
        assert before - g.get(status + 880) == expected
        g.run(0x9D67C, actor)

    # A separate combat action uses the same hidden 182 without +1262.
    enter(162)
    assert clips == [182] and not g.half(status + 948)
    clips.clear()
    # Preserve an unrelated bit plus all three awards and the sever flag.
    g.run(0xA3C94, actor, 0x400F)
    enter(181)
    tick(18)
    assert clips == [182] and g.half(status + 948) == 0x440F
    shoot(0)
    assert g.half(status + 958) == 1300

    # 81B372D4 refreshes +1262 in 0:18. Move to 0:19 via a normal
    # controller notification, then take ownership during the hidden delay.
    def entry_notice(remaining):
        return struct.pack(
            "<I4x4BHBB4sHBBI3f8x", 0x1741604, 0, 1, 0, 9, g.half(status + 438),
            revision, 0, b"MRS1", HOWLING, byte(actor + 4180), 0, 0xD800 | (4 * remaining),
            0, 0, -1000,
        )

    with MonsterLink(g, actor) as link:
        link.owned(False)
        link.receive(entry_notice(40))
        tick()
        tick(3)
        assert g.half(status + 948) == 0x440F
        tick(1)
    assert clips == [182] and g.half(status + 948) == 0x400F
    shoot(17)
    assert g.half(status + 958) == 1283
    assert hit(0, 1283) == (6700, 0) and not requests

    # A late first snapshot skips the elapsed +1262 window. Replaying
    # the original countdown must not restore the body gate.
    spawn()
    enter(181)
    assert g.half(status + 948) == 0x400
    with MonsterLink(g, actor) as link:
        link.owned(False)
        link.receive(entry_notice(10))
        tick()
        assert g.half(status + 948) == 0
        link.receive(entry_notice(40))
        tick()
        assert g.half(status + 948) == 0
    print("Verified all 31 BDD gates and opening contact timing with a power-100 shot.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--arc", type=Path, default=ENEMY)
    parser.add_argument("--plugin", type=Path, default=PLUGIN)
    parser.add_argument("--sdk", type=Path, default=SDK_NRO)
    check(parser.parse_args())
