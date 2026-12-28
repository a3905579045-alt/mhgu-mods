"""Replay Newtype armor particle playback with GU's ARM32 PEL and EFL paths."""
import argparse
import math
import struct
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from unicorn import arm_const as arm

ROOT = Path(__file__).resolve().parents[3]
PLUGIN = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "plugins/mhgu-sdk-runtime/tests"))
from gu_replay import MANAGER, SDK_NRO, StrictGame, build_probe
from verify_equipment_registry import install_fake_heap

sys.path.insert(0, str(ROOT / "plugins/great-sword-extreme/tests"))
from verify_native_fx import binding_stack, model_renderer

SUSTAIN = "Wind Scales Dragon Shield Bubble Tempest Kirin Fury Haze Charge Cinder Rage Feather Frost".split()
PLAY = "Scales Shield Tempest Frost Gilt Gust Snow Gold Hunger Guard Hone Glare(1) Glare(2) Glare(3) Chain".split()
HIT = "Lead Thunder Bubble Feather Cinder Snow Blast Quake".split()
CUES = list(dict.fromkeys(SUSTAIN + PLAY + HIT))
POINT = (321.0, 207.0, -654.0)
PROBE = r'''#![no_std]
extern crate alloc;
#[path = "@FX@"]
mod fx;
use fx::{Fx::*, Player};
use mhgu_sdk::sync::Shared;

#[forge::entry]
fn start() {}

static PLAYERS: Shared<[Option<Player>; 2]> = Shared::new([None, None]);

#[unsafe(no_mangle)]
pub extern "C" fn step(slot: usize, actor: u32, op: u32, arg: u32) {
    PLAYERS.with(|p| {
        let player = p[slot].get_or_insert_with(Player::default);
        match op {
            0 => player.tick(actor, arg as f32 * 0.5),
            1 => player.clear(),
            _ => {
                let effect = [@CUES@][(op - 2) as usize];
                match arg {
                    4 => player.play(effect),
                    5 => player.hit(effect, [321., 207., -654.]),
                    6 => player.hit(effect, [f32::NAN, 1., 2.]),
                    _ => player.set(effect, arg as u8),
                }
            }
        }
    })
}
'''


def build(directory):
    source = PROBE.replace("@FX@", str(PLUGIN / "src/series/fx.rs")).replace("@CUES@", ", ".join(CUES))
    return build_probe(directory, "series-fx-probe", source)


def particle_scene(g, nx, actors):
    """Read the packaged banks with GU and capture units submitted by a real or test NRO."""
    g.inline_hooks = g.inline_hooks | {0xA956D8}
    def stub(fn):
        address = g.alloc(4)
        g.stub(address, fn)
        return address

    # GU parses the actual PEL stream and resolves the selector table.
    # Reuse the temporary 512 KiB reader buffer released by GU 826130.
    scratch = g.alloc(0x80000)
    heap = g.get(0x18A6308)
    g.put(g.get(heap) + 28, stub(lambda owner, n, *_: scratch if n == 0x80000 else g.calloc(1, n)))
    stream = g.alloc(4)
    g.put(stream, g.alloc(96))

    def read(_, dest, count, __):
        assert count >= len(data) and dest == scratch
        g.cpu.mem_write(dest, data)
        return len(data)

    def seek(_, delta, origin, __):
        assert delta == 0 and origin == 1
        return 0

    g.put(g.get(stream) + 52, stub(read))
    g.put(g.get(stream) + 80, stub(seek))
    banks, resident = {}, {}
    for path in sorted((nx / "effect/nt_armor").glob("*.pel")):
        name = path.relative_to(nx).with_suffix("").as_posix().replace("/", "\\")
        data = path.read_bytes()
        pel = resident[name] = g.alloc(176)
        g.run(0x322344, pel)
        assert g.run(0x322FD4, pel, stream) == 1
        assert not g.get(pel + 104) and not g.get(pel + 144)
        count, table = g.get(pel + 124), g.get(pel + 136)
        assert 0 < count <= 32
        records = banks[name] = []
        for i in range(count):
            rec = g.get(table + i * 4)
            assert g.get(rec + 8) == 1 and g.half(rec + 80) == i
            efl = nx / (g.string(g.get(rec + 20) + 8).replace("\\", "/") + ".efl")
            assert efl.is_file()
            records.append((efl, bytes(g.cpu.mem_read(rec + 32, 160))))
        g.put(pel + 72, 1)
        g.put(pel + 80, 1)
    assert len(banks) == 26

    # File lookup and the tail of the scene queue are substitutes. GU
    # 3268D8/3267D0/329308, 32A400 and the SDK release hook own the rest.
    resources, methods = g.alloc(128), g.alloc(64)
    g.put(0x2126A64, resources)
    g.put(resources, methods)
    g.put(methods + 60, 0xBC8414)

    def load(_, kind, path, mode):
        assert kind == 0x1889FDC and mode == 1
        pel = resident[g.string(path)]
        g.put(pel + 72, g.get(pel + 72) + 1)
        return pel

    g.put(methods + 48, stub(load))
    manager = g.alloc(160)
    g.put(0x188A0D4, manager)
    g.put(0x2126F48, g.alloc(128))
    g.put(manager + 92, 1)
    for off in (96, 100, 104, 108):
        g.put(manager + off, g.alloc(32))
    for off in (100, 108):
        g.put(g.get(manager + off) + 4, 0xFFFFFFFF)
    for actor in actors:
        vt = g.get(actor)
        g.put(vt + 304, 0x6BE88)
        g.put(vt + 208, 0x53AAD8)
        g.put(actor + 1172, g.alloc(160 * 20))
        mapping = g.alloc(256)
        g.put(actor + 1176, mapping)
        g.cpu.mem_write(mapping, bytes(range(20)) + b"\xff" * 236)
    units, reuse, failed = [], [], []

    def allocate(size, *_):
        if failed and failed.pop(0):
            return 0
        return reuse.pop() if reuse else g.alloc(size)

    g.stub(0xC067EC, lambda _, __, unit, ___: units.append(unit))
    g.stub(0x3288C4, allocate)
    return banks, resident, units, reuse, failed


def playback(elf, sdk, probe, nx):
    g = StrictGame(elf)
    install_fake_heap(g)
    g.inline_hooks = g.inline_hooks | {0xA956D8}
    g.originals = g.trampolines
    modules = [g.load(sdk, 0x6000000), g.load(probe, 0x6600000)]
    for name in ("forge_onLoad", "forge_onInit"):
        for module in modules:
            g.run(module[name], MANAGER)

    scene = g.alloc(256)
    g.put(0x188CA48, scene)
    g.put(scene + 28, 5)
    g.put(scene + 73, 3)
    actors = [g.alloc(16000), g.alloc(16000)]
    for actor in actors:
        vt = g.alloc(320)
        g.put(actor, vt)
        g.put(actor + 4180, 3)
    banks, resident, units, reuse, failed = particle_scene(g, nx, actors)
    seen = {}

    def step(effect=None, arg=2, slot=0):
        first = len(units)
        op = 0 if effect is None else 1 if effect == "clear" else CUES.index(effect) + 2
        g.run(modules[1]["step"], slot, actors[slot], op, arg)
        if op != 0:
            return []
        new = units[first:]
        for unit in new:
            path = next(k for k, v in resident.items() if v == g.get(unit + 52))
            i = g.get(unit + 68)
            efl, row = banks[path][i]
            at = unit + 128
            proof = bytes(g.cpu.mem_read(at, 208))
            if proof[70] == 3:
                assert struct.unpack_from("<3f", proof, 176) == POINT
                assert g.get(at + 192) == 0
            else:
                assert proof[70] == 0 and g.get(at + 192) == actors[slot] + 4048
                assert g.half(at + 66) == struct.unpack_from("<H", row, 50)[0]
            seen[efl] = (row, proof)
        return new

    def finish():
        step("clear")
        while units:
            unit = units.pop()
            assert g.get(unit + 48) & 255 == 2, hex(unit)
            g.run(g.hooks[0x32A104], unit)
            assert not g.get(unit + 52)
        assert all(g.get(p + 72) == 1 for p in resident.values())

    assert not step()
    for name in SUSTAIN:
        for stage in range(1, {"Rage": 3, "Feather": 2}.get(name, 1) + 1):
            step(name, stage)
            first = step()
            assert first, name
            step(name, stage)
            assert not step(), name
            assert step(arg=1200), name
            active = [g.get(u + 68) for u in first if g.get(u + 48) & 255 != 2]
            assert active == ([6] if (name, stage) == ("Feather", 2) else []), (name, stage, active)
        step(name, 0)
        step()
        finish()
    for action, names in ((4, PLAY), (5, HIT)):
        for name in names:
            step(name, action)
            assert step(), name
            assert not step()
            finish()
    # Fractional GU updates cross the 12-frame wind intro at 24 ticks.
    step("Wind", 1)
    assert len(step()) == 5
    assert not step(arg=47)
    assert [g.get(u + 68) for u in step(arg=1)] == list(range(5, 10))
    finish()

    # A missing skeleton cannot attach to a weapon or stale root. A PEL
    # which was unavailable throughout a hit cannot fire on a later frame.
    mapping = g.get(actors[0] + 1176)
    g.put(actors[0] + 1176, 0)
    step("Hone", 4)
    assert not step()
    g.put(actors[0] + 1176, mapping)
    assert len(step()) == 2
    finish()
    blast = resident[r"effect\nt_armor\blast"]
    g.put(blast + 80, 0x50)
    step("Blast", 5)
    assert not step()
    g.put(blast + 80, 1)
    assert not step(arg=14)
    finish()

    # One hand failed. Retry that slot only, without recreating its sibling.
    failed.extend([False, True])
    step("Hone", 4)
    left, = step()
    right, = step()
    assert [g.half(u + 194) for u in (left, right)] == [8, 12]
    assert not step()
    finish()

    # A naturally retired handle gets reused by a second player. Clearing
    # the old owner must not stop the second player's just-accepted unit.
    step("Guard", 4)
    u, = step()
    units.remove(u)
    g.run(g.hooks[0x32A104], u)
    reuse.append(u)
    step("Gilt", 4, 1)
    step("Gilt", 4, 1)
    assert step(slot=1) == [u]
    step("clear")
    assert g.get(u + 48) & 255 != 2
    step("clear", slot=1)
    finish()

    step("Lead", 5)
    warning, = step()
    step("Thunder", 5)
    assert g.get(warning + 48) & 255 != 2
    assert len(step()) == 1
    assert g.get(warning + 48) & 255 == 2
    step("Quake", 6)
    assert not step()
    finish()

    # Switching area discards world contacts. Returning resumes the steady
    # part of the aura, without a second initial discharge.
    step("Charge", 1)
    glow = step()
    assert len(glow) == 4
    g.put(scene + 73, 4)
    step("Blast", 5)
    assert not step() and all(g.get(u + 48) & 255 == 2 for u in glow)
    g.put(scene + 73, 3)
    assert [g.get(u + 68) for u in step()] == [4, 5]
    finish()
    expected = {efl for entries in banks.values() for efl, _ in entries}
    assert set(seen) == expected, expected - set(seen)
    plume = br"effect\nt_armor\feather\plume"
    binding_stack(g, [(4, plume), (5, plume)])
    return seen


def native(elf, nx, seen):
    g = StrictGame(elf)
    load, camera, draw = model_renderer(g, nx)

    def trig(fn, *registers):
        args = [struct.unpack("<f", struct.pack("<I", g.cpu.reg_read(r)))[0] for r in registers]
        g.cpu.reg_write(arm.UC_ARM_REG_S0, struct.unpack("<I", struct.pack("<f", fn(*args)))[0])

    g.stub(0x13EFD70, lambda *_: trig(math.atan2, arm.UC_ARM_REG_S0, arm.UC_ARM_REG_S1))
    g.stub(0x13F0190, lambda *_: trig(math.asin, arm.UC_ARM_REG_S0))
    g.put(0x2126764, g.alloc(128))
    g.put(0x2126504, g.alloc(1800))
    g.stub(0x9B90F8, lambda *_: 0)
    model, vt, bones, mapping, handle, handle_vt = (
        g.alloc(n) for n in (1328, 100, 3200, 256, 16, 8)
    )
    for address, value in (
        (model, vt), (model + 12, 1), (model + 240, handle), (model + 1172, bones),
        (model + 1176, mapping), (vt + 84, 0xC1628), (handle, handle_vt),
    ):
        g.put(address, value)
    g.cpu.mem_write(mapping, bytes(range(20)) + b"\xff" * 236)
    for offset, value in ((0, 1), (4, model)):
        callback = g.alloc(4)
        g.put(handle_vt + offset, callback)
        g.stub(callback, lambda *_, value=value: value)

    def pose(addr, x, yaw=0):
        c, s = math.cos(yaw), math.sin(yaw)
        g.cpu.mem_write(addr, struct.pack("<16f", c,0,-s,0, 0,1,0,0, s,0,c,0, x,50,-200,1))

    get_type = g.alloc(4)
    g.put(vt + 20, get_type)
    g.stub(get_type, lambda *_: 0x1886BB8)
    g.put(model + 56, 4)
    g.cpu.mem_write(model + 96, struct.pack("<3f", 1, 1, 1))
    g.put(model + 1292, 0x3F800000)
    pose(camera, 0)
    mark = g.next
    total = peak = 0
    for efl, (row, submitted) in sorted(seen.items()):
        g.cpu.mem_write(mark, bytes(g.next - mark))
        g.next = mark
        owner, proof, record, bank, table, desc, unit = (
            g.alloc(n) for n in (416, 256, 160, 144, 4, 32, 896)
        )
        g.run(0x328900, owner)
        for address, value in ((owner + 52, bank), (bank + 104, 1), (bank + 116, table), (table, desc)):
            g.put(address, value)
        g.cpu.mem_write(record, row)
        g.cpu.mem_write(proof + 48, submitted)
        world = submitted[70] == 3
        if not world:
            g.put(proof + 240, handle)
        g.run(0x32A548, owner, proof, record)
        g.run(0x3273F0, unit, owner, proof)
        raw = efl.read_bytes()
        count = struct.unpack_from("<H", raw, 16)[0]
        resource = load(raw)
        g.run(0x32AA44, owner, unit, resource, proof)
        assert g.get(unit + 244) == resource, efl
        assert 0 < g.half(unit + 480) == g.half(unit + 484) == count, efl
        total += count
        peak = max(peak, g.next - mark)
        g.put(unit + 272, 1)

        # First identity, then a quarter turn of the root and the opposite
        # turn of the joint. This distinguishes back pose from chest yaw.
        joint = struct.unpack_from("<h", row, 50)[0]
        for x, turn in ((100., 0.), (225., math.pi / 2)):
            pose(model + 176, x - 10, turn)
            g.cpu.mem_write(model + 80, struct.pack("<4f", 0., math.sin(turn/2), 0., math.cos(turn/2)))
            if joint >= 0:
                pose(bones + joint * 160 + 16, x, -turn)
            g.run(0x327948, unit)
            pos = struct.unpack("<3f", g.cpu.mem_read(unit + 64, 12))
            a, b, c, w = struct.unpack("<4f", g.cpu.mem_read(unit + 80, 16))
            forward = (2*(a*c+w*b), 2*(b*c-w*a), 1-2*(a*a+b*b))
            yaw = 0. if world or row[56] == 2 else turn if joint < 0 or row[56] == 1 else -turn
            if joint == 11:
                yaw += math.pi
            expected = POINT if world else ((x-10 if joint < 0 else x), 50, -200)
            if joint == 4:
                expected = (x-3.35*math.cos(turn)-11.7*math.sin(turn), 56.1,
                            -200-3.35*math.sin(turn)+11.7*math.cos(turn))
            assert math.dist(pos, expected) < .005, (efl, pos, expected)
            assert math.dist(forward, (math.sin(yaw), 0, math.cos(yaw))) < .005, (efl, forward, yaw)

        g.run(0x9B5254, unit)
        assert math.dist(struct.unpack("<3f", g.cpu.mem_read(unit + 336, 12)), expected) < .005, efl
        generators = []
        gen = g.get(unit + 496)
        while gen:
            generators.append(gen)
            gen = g.get(gen + 12)
        assert len(generators) == count
        # Move already-born particles with the hunter. The jump exceeds
        # twice the largest track extent (the bolt begins 448 units up).
        pending = set(generators)
        visible = set()
        moved = False
        for _ in range(241):
            if visible and not moved:
                pose(model + 176, x - 10 + 1024, turn)
                if joint >= 0:
                    pose(bones + joint * 160 + 16, x + 1024, -turn)
                g.run(0x327948, unit)
                g.run(0x9B5254, unit)
                if not world:
                    expected = (expected[0] + 1024, *expected[1:])
                moved = True
            g.run(0x9B9668, unit)
            for gen in pending:
                g.run(0xA5A48C, gen)
            g.run(0x9B975C, unit)
            for gen in tuple(pending):
                g.run(0xA94C10, gen)
                if not g.get(gen + 176):
                    continue
                for packet in draw(gen):
                    if packet.alpha:
                        assert all(map(math.isfinite, packet.position + packet.basis_x)), efl
                        assert math.dist(packet.position, expected) < 500, (efl, packet, expected)
                        visible.add(gen)
                        break
            if moved:
                pending -= visible
            if not pending:
                break
        assert not pending, (efl, [generators.index(g) for g in pending])
    assert peak < 2 * 1024 * 1024, peak
    print(f"GU EFL: {len(seen)} selectors, {total} generators, largest fixture {peak:,} bytes")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sdk", type=Path, default=SDK_NRO)
    parser.add_argument("--nx", type=Path, default=PLUGIN / "dist/equipment-newtype/romfs/nativeNX")
    args = parser.parse_args()
    elf = (ROOT / "research/mhgu/main.elf").read_bytes()
    with TemporaryDirectory() as directory:
        seen = playback(elf, args.sdk, build(Path(directory)), args.nx)
    native(elf, args.nx, seen)
