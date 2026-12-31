"""Check remote shelling and buff boundaries through GU action/position packets."""
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "mhgu-sdk-runtime/tests"))
from verify_sns_gl_multiplayer import WEAPON_DISPATCH, action, half, network_scene, number, replay_frame


def replay():
    vtable = 0x174E110
    g, _, _, manager, _, packet, local, peer, _, sender, _ = network_scene(
        9, "gunlance-extreme", vtable
    )
    matrix = g.alloc(64)
    g.cpu.mem_write(matrix, struct.pack("<16f", 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1))
    for actor in (sender, peer):
        equipment = g.get(actor + 5060)
        half(g, equipment + 336, 100)
        half(g, equipment + 856, 0)  # GU Lv.1
        half(g, equipment + 858, 5)
        g.put(actor + 12, 1)
        g.put(actor + 1172, matrix)
        g.put(actor + 1176, matrix)
        g.put(actor + 11140, 5)
    g.cpu.hook_del(g.traps.pop(0x27C708))
    g.cpu.hook_del(g.traps.pop(g.get(vtable + 508)))
    g.stub(g.get(vtable + 508), lambda *_: 4)
    g.stub(0xC1628, lambda *_: matrix)
    g.stub(0x53A058, lambda *_: 5001)
    g.stub(0x27E608, lambda *_: 0)
    shots = []

    def capture(hit, _, actor, row):
        assert actor == peer
        if hit - actor not in (12320, 12504):
            shots.append((hit, g.half(row + 4)))

    g.stub(0x168960, capture)

    def send(state, count, *, expert=False):
        g.put(manager + 28, sender)
        action(g, sender, 0x8000 + state)
        g.cpu.mem_write(sender + 11138, bytes([count]))
        g.run(0x1FED90, packet, sender, 0)
        assert g.get(packet + 16) >> 16 & 15 == 8 + (7 if expert else count)
        g.put(manager + 28, local)
        g.run(0x1FF308, packet, peer)
        g.cpu.mem_write(peer + 1206, bytes(1))
        replay_frame(g, peer, 0)
        assert g.cpu.mem_read(peer + 5, 1)[0] == 1
        return g.cpu.mem_read(peer + 11138, 1)[0]

    def advance(delta):
        number(g, peer + 28, delta)
        g.stub(g.originals[0x282DA8], lambda *_: 0)
        g.run(0x282DA8, local)
        g.cpu.hook_del(g.traps.pop(g.originals[0x282DA8]))
        number(g, peer + 28, 0)

    def fire():
        assert send(1, 2) == 1
        (hit, physical), = shots
        shots.clear()
        assert g.half(hit + 156) == 20
        return physical, g.half(hit + 80)

    for owner, buff, burst, normal, wyvern, cooldown in (
        (local, 460, 24, 27, 56, 2400), (peer, 644, 31, 35, 72, 1200),
    ):
        with g.weapon_modifiers(owner, duration=40, shelling=30, cooldown=50):
            send(30, 2)
            replay_frame(g, peer, 50)
            assert [(raw, g.half(hit + 80)) for hit, raw in shots] == [(burst, 4)] * 2
            shots.clear()
            for elapsed, expected in ((buff - 1, (int(normal * 1.5), 7)), (buff, (normal, 5))):
                assert send(39, 1) == 2
                g.cpu.mem_write(peer + 1206, bytes([4]))
                replay_frame(g, peer, 30)
                g.cpu.mem_write(peer + 1206, bytes(1))
                replay_frame(g, peer, 14)
                advance(elapsed)
                actual = fire()
                assert actual == expected, (owner, elapsed, actual)
                assert fire() == (normal, 5)
            send(59, 3)
            replay_frame(g, peer, 2)
            (hit, physical), = shots
            shots.clear()
            assert (physical, g.half(hit + 80), g.half(hit + 156)) == (wyvern, 12, 50)
            assert struct.unpack("<f", g.cpu.mem_read(peer + 13096, 4))[0] == cooldown
    print("GL peers: full burst, quick reload, Wyvern Fire and cooldown use the firing hunter")

    def ignite(actor):
        for _ in range(2):
            for end, frame in ((True, 147), (False, 0)):
                g.cpu.mem_write(actor + 1206, bytes([4 if end else 0]))
                number(g, actor + 1276, frame)
                number(g, actor + 1280, frame)
                g.run(WEAPON_DISPATCH, actor)
        assert g.half(actor + 1204) == 1428

    def check_expiry(lifetime):
        advance(lifetime - 1)
        assert fire() == (27, 15)
        advance(1)
        assert fire() == (27, 5)

    # Keep all three payload bits for Newtype ammo. Only Classic Artillery
    # Expert replaces the count with 7, even when both can play at 1.5x.
    for owner, cut, rate, count in (
        (local, 50, 1., 3), (peer, 15, 1.15, 0),
        (peer, 30, 1.30, 5), (peer, 50, 1.50, 6),
    ):
        with g.weapon_modifiers(owner, cooldown=cut, shells=1):
            assert send(28, count) == count
            assert g.half(peer + 1204) == 1427
            assert g.cpu.mem_read(peer + 5296, 4) == struct.pack("<f", rate)
            ignite(peer)
            assert g.cpu.mem_read(peer + 5296, 4) == struct.pack("<f", rate)
            advance(7200)
    g.cpu.hook_del(g.traps.pop(0x2864C4))
    g.stub(0x2864C4, lambda actor, skill, *_: int(actor == sender and skill == 175))
    assert send(28, 2, expert=True) == 6
    assert g.cpu.mem_read(peer + 5296, 4) == struct.pack("<f", 1.5)
    ignite(peer)
    advance(7200)
    g.cpu.hook_del(g.traps.pop(0x2864C4))
    g.stub(0x2864C4, lambda *_: 0)
    print("GL peers: ignition rates, six-shell ammo and Classic expert marker passed")

    for owner, lifetime in ((local, 7200), (peer, 10080)):
        with g.weapon_modifiers(owner, duration=40):
            send(28, 2)
            ignite(peer)
            check_expiry(lifetime)

    # The original 11-bit field saturates at 8188 frames. A packet must
    # not shorten a longer duration already started by the ignition cue.
    process, position = g.alloc(48), g.alloc(64)
    g.put(process + 36, 1)
    g.cpu.mem_write(process + 16, bytes([1]))
    g.put(0x18843F0, g.alloc(64))
    g.put(0x1897F78, g.alloc(17600))
    g.cpu.hook_del(g.traps.pop(0x227B3C))
    g.stub(0x227B3C, lambda _, kind, *__: process if kind == 6 else 0)
    g.stub(0x9FBA6C, lambda *_: 0)
    g.stub(g.originals[0x9FC3D8], lambda _, __, data, ___:
           g.cpu.mem_write(position, bytes(g.cpu.mem_read(data, 48))) or 1)
    for pc in (0x282850, 0x282870, 0x2A063C):
        g.stub(pc, lambda *_: 0)
    g.put(manager + 28, sender)
    with g.weapon_modifiers(sender, duration=40):
        action(g, sender, 0x8000 + 28)
        g.cpu.mem_write(sender + 5, bytes(1))
        number(g, sender + 28, 0)
        g.run(WEAPON_DISPATCH, sender)
        ignite(sender)
        first = g.alloc(48)
        g.cpu.mem_write(first, bytes(g.cpu.mem_read(position, 48)))
        flags = g.get(first + 44)
        assert flags >> 31 == 1 and (((flags >> 4) & 0x7f0) | (flags & 15)) == 2047
        number(g, sender + 28, 2400)
        g.run(WEAPON_DISPATCH, sender)
    g.put(manager + 28, local)
    with g.weapon_modifiers(peer, duration=40):
        send(28, 2)
        ignite(peer)
        g.run(0x1FFFF4, first, peer)
        check_expiry(10080)
        # Without the cue, recover the later unsaturated remainder once.
        g.run(0x1FFFF4, position, peer)
        advance(60)
        g.run(0x1FFFF4, position, peer)
        check_expiry(10080 - 2400 - 60)
    print("GL peers: ignition cue, extended timer recovery and duplicate packet rejection passed")


if __name__ == "__main__":
    replay()
