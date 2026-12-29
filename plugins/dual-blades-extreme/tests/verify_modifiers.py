"""Exercise the packaged w06 gauge and polish through GU's HUD and recoil path."""
import struct
import sys
from pathlib import Path

from unicorn.arm_const import UC_ARM_REG_S0

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "mhgu-sdk-runtime/tests"))
from verify_weapon_arts import Scene, float_bits
from verify_gs_db_multiplayer import network_scene
from verify_style import api_for
import hit_lifecycle


def flame():
    s = Scene(11, "dual-blades", 0x174F2B4)
    g, a = s.g, s.actor
    s.stub(g.get(g.get(a) + 900), lambda *_: 0)
    s.stub(0x3A5ED0, lambda *_: 0)
    target = g.alloc(16)

    def advance(delta):
        g.put(a + 28, float_bits(delta))
        s.tick()
        return s.flame()

    for gain, timed, hit in ((0, 5, 60), (20, 6, 72)):
        g.cpu.mem_write(a + 5078, struct.pack("<3h", 200, 200, 200))
        with g.weapon_modifiers(a, charge=15, gain=gain, duration=40):
            s.activate_demon(2)
            s.action(1, 0)
            assert [advance(dt) for dt in (1, 1, 2, 2, 2)] == [0, 1, 2, 3, 4]
            # Advance 1448 through the last phase gate without resetting fractions.
            g.put(s.inputs, 1 << 27)
            s.action(16, 0x8000 + 68)
            advance(0)
            g.put(a + 1280, float_bits(63))
            assert advance(0) == 4 and s.demon_phase() == 3
            g.put(s.inputs, 0)
            g.run(s.suspend, a)
            s.action(1, 0)
            assert advance(2) == timed
            for index, offset in enumerate((12320, 12504), 1):
                g.put(a + offset + 12, a)
                g.run(0x169D44, a + offset, target, 1)
                assert s.flame() == timed + hit * index
            g.run(g.hooks[0x11C1454], a, 60, 0)
            assert advance(0) == timed + hit * 2 and g.get(a + 10112) == 0
            assert advance(7200) == 3600
            assert g.half(a + 5078) == 50  # Unchanged HP cost every 48 GU frames.
            packet = g.alloc(160)
            g.run(0x1FED90, packet, a, 0)
            assert g.get(packet + 16) >> 16 & 15 == 15
            s.activate_demon(0)
            assert s.flame() == 0

    with g.weapon_modifiers(a, gain=20):
        for delta, expected in ((9, 4), (1, 0), (2, 1)):
            s.activate_demon(2)
            s.action(1, 0)
            assert advance(delta) == expected
            s.activate_demon(0)
    print("DB: 30 Hz gains, both hands, phase changes, cap, reset and packet passed")


def polish():
    s = Scene(11, "dual-blades", 0x174F2B4)
    g, a = s.g, s.actor
    g.put(a + 5078, 100)
    s.stub(0x2AD288, lambda *_: 0)
    s.stub(hit_lifecycle.submit(g), lambda *_: 1)
    deflection = g.get(api_for(g, b"mhgu::BladeDeflectionV1", b"BDF1"))
    s.stub(deflection, lambda *_: int(contact))

    for owner, pct, lifetime in ((a, 0, 240), (a, 40, 336), (s.remote, 40, 240)):
        for elapsed in (lifetime - 1, lifetime):
            contact = False
            with g.weapon_modifiers(owner, duration=pct):
                g.put(a + 28, 0)
                s.action(16, 0x8000 + 24)
                g.put(a + 1280, 0)
                s.tick()
                g.put(a + 1280, float_bits(28))
                s.tick()
                s.tick()
            # The timer is held during polish and counts down outside the chain.
            s.action(1, 0)
            g.put(a + 28, float_bits(elapsed))
            s.tick()
            g.put(a + 28, 0)
            s.action(16, 0x8000)
            g.put(a + 1280, 0)
            s.tick()
            contact = True
            g.put(a + 1280, float_bits(16))
            s.tick()
            assert g.half(a + 9482) == 0x8000 + (11 if elapsed == lifetime else 0)
    print("DB: polish deflection protection uses the activating hunter's duration once")


def peer_polish():
    g, _, _, _, _, packet, local, peer, _, sender, _ = network_scene(
        11, "dual-blades-extreme", 0x174F2B4
    )
    g.stub(0x2AD288, lambda *_: 0)
    blade = peer + 12320
    g.put(blade + 12, peer)
    g.put(blade + 48, 0x20)

    def begin():
        g.cpu.mem_write(sender + 9478, struct.pack("<H2xH", 16, 0x8000 + 24))
        g.run(0x1FED90, packet, sender, 0)
        g.put(packet + 16, g.get(packet + 16) | 8 << 16)
        g.run(0x1FF308, packet, peer)
        g.put(peer + 1280, 0)
        g.run(0x282DA8, peer)

    for owner, expected in ((local, 1.), (peer, 1.05)):
        with g.weapon_modifiers(owner, duration=40):
            begin()
            g.put(peer + 1280, float_bits(28))
            g.run(0x282DA8, peer)
            g.cpu.mem_write(peer + 9478, struct.pack("<H2xH", 1, 0))
            g.put(peer + 28, float_bits(240))
            g.stub(g.originals[0x282DA8], lambda *_: 0)
            g.run(0x282DA8, local)
            g.cpu.hook_del(g.traps.pop(g.originals[0x282DA8]))
            # Leaving the chain clears stacks. Only live polish can make the
            # next prepared stack effective before the activation cue.
            begin()
            g.run(0x169548, blade)
            actual = g.cpu.reg_read(UC_ARM_REG_S0)
            assert actual == float_bits(expected), (owner, expected, hex(actual))
    print("DB peers: polish uses the receiving actor's own adjustment")


if __name__ == "__main__":
    flame()
    polish()
    peer_polish()
