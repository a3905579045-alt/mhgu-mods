"""Replay a monster world sweep through GU's native capsule and hit dispatch."""

import math
import struct
from pathlib import Path

from unicorn import arm_const as arm

from gu_replay import MANAGER, SDK_NRO, StrictGame as Game
from monster_network import MonsterLink
from verify_equipment_registry import find_service, install_fake_heap


ROOT = Path(__file__).resolve().parents[3]


def verify(elf):
    g = Game(elf)
    g.inline_hooks = g.inline_hooks | {0x16B15C, 0x16BB38}
    install_fake_heap(g)
    g.put(0x188A12C, g.run(0x7AA47C, 0))  # Shell base destructor's allocator.
    ex = g.load(SDK_NRO, 0x6000000)
    g.run(ex["forge_onLoad"], MANAGER)
    g.run(ex["forge_onInit"], MANAGER)
    world = find_service(g, b"mhgu::MonsterWorldV1", b"MWD1")
    world_api = g.get(world)
    api = g.get(world + 20)
    spawn, sweep, contact = struct.unpack("<3I", g.cpu.mem_read(api, 12))
    cancel = g.get(world_api + 4)

    def write(addr, fmt, *values):
        g.cpu.mem_write(addr, struct.pack(fmt, *values))

    def byte(addr):
        return g.cpu.mem_read(addr, 1)[0]

    manager, owner, status = (g.alloc(size) for size in (10400, 48000, 26000))
    g.put(0x1857830, manager)
    g.put(owner + 5160, status)
    g.put(status + 880, 1000)
    write(status + 900, "<f", 1.)
    write(owner + 29728, "<B", 1)
    roster = g.alloc(64)
    g.put(0x1851FE0, roster)
    g.put(roster + 28, owner)
    with MonsterLink(g, owner) as link:
        assert link.pack(128, registered=False)[152:170] == bytes(18)
    hts, header, groups, group, shapes, shape, methods = (
        g.alloc(size) for size in (128, 16, 4, 12, 4, 48, 80)
    )
    g.put(hts, methods)
    g.put(methods + 64, 0x16A4D8)
    g.put(methods + 68, 0x16A4E4)
    g.put(hts + 100, header)
    g.put(hts + 104, groups)
    g.put(header + 8, 1)
    g.put(groups, group)
    g.put(group + 4, 1)
    g.put(group + 8, shapes)
    g.put(shapes, shape)
    write(shape, "<HH", 0xFFFE, 0)

    target, armor, vtable, noop, ready = (g.alloc(n) for n in (16000, 1024, 2600, 4, 4))
    g.stub(noop, lambda *_: 0)
    g.stub(ready, lambda *_: 1)
    g.put(target, vtable)
    g.put(target + 5060, armor)
    g.put(target + 5068, 1)
    write(target + 5078, "<3H", 150, 150, 150)
    g.put(vtable + 136, ready)
    for offset in (148, 152, 176, 360, 432, 440, 520, 624, 1704):
        g.put(vtable + offset, noop)
    g.put(vtable + 1264, g.get(0x174A354 + 1264))
    for entry in (
        0x17260C, 0x258FFC, 0x5CEB4, 0x2A67F4, 0x2F0B08, 0x2F2BA0, 0x2F0998,
        0x17FC78, 0x2F331C, 0x2864C4, 0x2864D4, 0x2864E0, 0x27C8F8, 0x5CF90,
    ):
        g.stub(entry, lambda *_: 0)
    g.stub(0x276748, lambda _, i, *unused: target if i == 0 else 0)

    def scan(distance=0., used=0, reset_list=True):
        if reset_list:
            g.put(manager + 8224, 0)
        g.put(manager + 10288, used)
        write(manager + 28, "<B3x7f", 2, 2., 0., distance - 1., 0., 0., distance + 1., 0.)
        g.run(0x16B15C, manager)

    scan()
    assert g.get(manager + 10288) == 0 and 0x172BF0 not in g.hooks
    released = []
    g.put(0x2126A64, g.alloc(64))  # 887648 -> BC83A8 reads the cache lock flag.
    g.stub(0x887660, lambda res, *_: released.append(res) or 0)
    row = bytearray(56)
    struct.pack_into("<hBB", row, 4, 40, 33, 0)
    struct.pack_into("<I", row, 40, 0x3F800000)
    cfg, capsule = g.alloc(64), g.alloc(40)
    write(cfg, "<56sIBBBx", bytes(row), hts, 0, 1, 2)
    write(capsule, "<8fHHI", -260., 0., 0., 260., 0., 0., 100., 100., 40, 30, 2)
    # A guest must also submit its local hunter's collision, without running AI.
    write(owner + 29728, "<B", 0)
    identity = g.run(spawn, owner, cfg)
    assert identity != 0 and 0x172BF0 not in g.hooks
    assert g.run(sweep, owner, identity, capsule) == 1
    scan(used=64)
    assert g.get(manager + 10288) == 64 and g.run(contact, owner, identity) == 0xFFFFFFFF
    scan()
    assert g.get(manager + 10288) == 0 and 0x172BF0 not in g.hooks

    assert g.run(sweep, owner, identity, capsule) == 1
    scan(distance=120.)
    native = g.get(manager + 8224)
    serial = g.half(native + 52)
    assert g.run(contact, owner, identity) == 255
    assert byte(target + 12822) == 0

    # Reuse the same shot, supplying current per-pass power and poison.
    write(capsule + 32, "<HH", 20, 18)
    assert g.run(sweep, owner, identity, capsule) == 1
    scan()
    shape_data = struct.unpack("<B3x7f", g.cpu.mem_read(manager + 8240, 32))
    assert shape_data == (2, 100., 260., 0., 0., -260., 0., 0.)
    assert g.get(manager + 8224) == native and g.half(native + 52) == serial
    assert (byte(target + 12822), g.half(target + 12828), g.half(target + 12830)) == (33, 20, 18)
    assert g.run(contact, owner, identity) == 2
    assert 0x172BF0 in g.hooks
    write(owner + 29728, "<B", 1)
    scan()
    assert g.run(contact, owner, identity) == 0xFFFFFFFF

    assert g.run(sweep, owner, identity, capsule) == 1
    scan()
    g.run(cancel, owner, identity)
    scan(reset_list=False)
    assert not released
    scan()
    assert released == [hts]
    assert g.run(sweep, owner, identity, capsule) == 0

    # With only the SDK loaded, opt in explicitly to a tracked joint hit.
    # The boolean and tracked-handle entries live in MonsterWorldV1.
    simple = g.get(g.get(world + 8))
    tracked = g.get(g.get(world + 12))
    collect = 0x16abac
    g.stub(collect, lambda *_: 0)
    g.stub(0x887648, lambda *_: 0)
    g.stub(0x13EFDC4, lambda dst, n, *_: g.cpu.mem_write(dst, bytes(n)) or dst)
    # 168BE8 asks the owner for its type before binding the contact area.
    methods, get_type, descriptor = g.alloc(2048), g.alloc(4), g.alloc(20)
    g.put(owner, methods)
    g.put(methods + 20, get_type)
    g.put(descriptor + 4, g.get(0x1898674))
    g.stub(get_type, lambda *_: descriptor)
    write(cfg, "<HHH", 2, 24, 40)
    write(shape, "<H", 0)
    g.stub(0x70FFC, lambda *_: cfg)
    g.stub(0x7105C, lambda *_: hts)

    def collect_head():
        g.put(manager + 8224, 0)
        g.run(g.hooks[collect], manager)
        return g.get(manager + 8224)

    assert not collect_head()
    create = g.get(world_api)
    move = g.get(g.get(world + 16))
    trace = find_service(g, b"mhgu::MonsterWorldTraceV1", b"MWT1")
    sample = g.get(trace)
    resize = g.get(find_service(g, b"mhgu::MonsterWorldAttack::Radius", b"MWR1"))

    def set_radius(actor, handle, radius):
        return g.run(resize, actor, handle, struct.unpack("<I", struct.pack("<f", radius))[0])
    for off in (148, 152, 360, 432, 436, 440, 520, 528, 548, 624, 1704):
        g.put(methods + off, noop)
    write(cfg, "<32s", bytes(32))
    write(cfg, "<HHHB", 0, 24, 40, 2)
    write(shape, "<3H6xf", 0xffff, 0xffff, 0, 20.)
    arg = g.alloc(32)
    write(arg, "<HH3ffffI", 0, 0, -260., 0., 180., 1., 0., 0., 0)
    shot = g.run(create, owner, arg)
    assert shot and g.run(contact, owner, shot) == 0xffffffff
    assert not set_radius(target, shot, 50.)
    for radius in (0., -1., math.inf, math.nan):
        assert not set_radius(owner, shot, radius)
    for x, z in [(-260., 0.), (260., 0.), (260., 180.)]:
        write(arg, "<3f", x, 0., z)
        assert g.run(move, owner, shot, arg)
    first = collect_head()
    assert not set_radius(owner, shot, 80.)
    middle = g.get(first + 44)
    last = g.get(middle + 44)
    assert last and not g.get(last + 44)
    assert g.half(first + 52) == g.half(middle + 52) == g.half(last + 52)
    # The first and last legs miss. The middle leg alone intersects
    # the hunter at the bend, and must survive segment cleanup as a result.
    g.put(manager + 10288, 0)
    for leg in (first, middle, last):
        write(leg + 6, "<B", 255)  # 16919C reset omitted by the collect fixture
        assert g.run(g.hooks[0x1696FC], leg) == 1
    # Start an independent case. GU 17260C clears the per-pass flag,
    # but the 20-entry history normally survives into the next pass.
    write(target + 12768, "<164s", bytes(164))
    scan(used=3, reset_list=False)
    assert [byte(leg + 6) for leg in (first, middle, last)] == [255, 2, 255]
    assert g.run(contact, owner, shot) == 2
    assert g.run(contact, target, shot) == 0xffffffff
    assert collect_head() == last and not g.get(last + 44)
    g.put(manager + 10288, 0)
    write(last + 6, "<B", 255)
    assert g.run(g.hooks[0x1696FC], last) == 1
    write(target + 12768, "<164s", bytes(164))
    scan(used=1, reset_list=False)
    assert g.run(contact, owner, shot) == 255
    serial = g.half(last + 52)
    timing = bytes(g.cpu.mem_read(last + 92, 8))
    assert set_radius(owner, shot, 80.)
    assert collect_head() == last and g.half(last + 52) == serial
    assert bytes(g.cpu.mem_read(last + 92, 8)) == timing
    g.put(manager + 10288, 0)
    assert g.run(g.hooks[0x1696FC], last) == 1
    assert struct.unpack("<B3x4f", g.cpu.mem_read(manager + 8240, 20)) == (1, 80., 260., 0., 180.)
    # The same endpoints as the sweeping path must miss the hunter at
    # the origin when sampled discretely. Then hit on an intermediate sphere.
    assert not g.run(sample, target, shot, arg)
    for at, expected in ((-260., 255), (0., 2)):
        for x in (at, 260.):
            write(arg, "<3f", x, 0., 0.)
            assert g.run(sample, owner, shot, arg)
            assert g.run(sample, owner, shot, arg)
        assert not set_radius(owner, shot, 100.)
        first = collect_head()
        assert g.get(first + 44) == last and not g.get(last + 44)
        g.put(manager + 10288, 0)
        for i, leg in enumerate((first, last)):
            assert g.half(leg + 52) == serial
            write(leg + 6, "<B", 255)
            assert g.run(g.hooks[0x1696FC], leg) == 1
            shape_data = struct.unpack("<B3x4f", g.cpu.mem_read(manager + 8240 + i * 32, 20))
            assert shape_data == (1, 80., (at, 260.)[i], 0., 0.), shape_data
        write(target + 12768, "<164s", bytes(164))
        scan(used=2, reset_list=False)
        assert g.run(contact, owner, shot) == expected
        assert collect_head() == last and not g.get(last + 44)
    print("SDK only: discrete sphere samples, gap miss, intermediate hit and shared serial OK")
    g.run(cancel, owner, shot)
    assert not g.run(sample, owner, shot, arg)
    assert not set_radius(owner, shot, 80.)
    write(arg, "<HH3ffffI", 0, 0, 0., 0., 0., 1., 0., 0., 0)
    write(shape + 4, "<H", 1)
    capsule_id = g.run(create, owner, arg)
    assert capsule_id and not set_radius(owner, capsule_id, 80.)
    assert not g.run(sample, owner, capsule_id, arg)
    g.run(cancel, owner, capsule_id)
    write(shape + 4, "<H", 0)
    assert g.run(contact, owner, shot) == 0xffffffff
    assert not collect_head()
    print("SDK only: HDE contact on a middle segment, subsequent miss and cancellation OK")

    # Exercise 16B15C -> 16BB38 -> GU history, retaining it across passes.
    combat = find_service(g, b"mhgu::MonsterCombatV3", b"MCB3")
    enable = g.get(combat + 20)
    assert not g.run(enable, 0) and not g.run(enable, 0x1107)
    assert g.run(enable, 0x107)
    write(owner + 46576, "<H", 7)

    def evict(raw):
        serial = g.half(raw + 52)
        history = target + 12772
        assert g.run(0x16BA4C, manager, history, serial)
        for i in range(20):
            g.run(0x170758, manager, history, 30000 + i)
            assert bool(g.run(0x16BA4C, manager, history, serial)) == (i < 19)

    def hit_pass(raw, expected, distance=0.):
        write(target + 12768, "<B", 0)
        write(target + 12820, "<72s", bytes(72))
        cursor = byte(target + 12776)
        write(raw + 6, "<B", 255)
        g.put(manager + 8224, raw)
        scan(distance, used=1, reset_list=False)
        assert byte(target + 12776) == (cursor + expected) % 20, (hex(raw), cursor, expected)
        assert byte(raw + 6) == (2 if expected else 255)

    def expand_one():
        raw = collect_head()
        g.put(manager + 10288, 0)
        assert raw and g.run(g.hooks[0x1696FC], raw) == 1
        return raw

    def sphere():
        write(arg, "<HH3ffffI", 0, 0, 0., 0., 0., 1., 0., 0., 0)
        handle = g.run(create, owner, arg)
        assert handle
        return handle

    handle = sphere()
    raw = expand_one()
    hit_pass(raw, True)
    evict(raw)
    hit_pass(expand_one(), True)  # Same base ID, unregistered variant.
    g.run(cancel, owner, handle)
    write(owner + 46576, "<H", 0x107)
    handle = sphere()
    raw = expand_one()
    hit_pass(raw, False, 150.)
    g.put(vtable + 176, ready)  # GU invulnerability predicate.
    hit_pass(expand_one(), False)
    g.put(vtable + 176, noop)
    hit_pass(expand_one(), True)
    evict(raw)
    hit_pass(expand_one(), False)
    # The 276748 fixture returns the current target. The same strike may
    # hit a second hunter without forgetting the first one's acceptance.
    original = target
    target = g.alloc(16000)
    g.cpu.mem_write(target, bytes(g.cpu.mem_read(original, 16000)))
    hit_pass(expand_one(), True)
    evict(raw)
    hit_pass(expand_one(), False)
    target = original
    hit_pass(expand_one(), False)
    serial = g.half(raw + 52)
    g.run(cancel, owner, handle)
    handle = sphere()
    assert expand_one() == raw
    write(raw + 52, "<H", serial)  # Force reuse of both address and serial.
    hit_pass(raw, True)
    evict(raw)
    # All legs use the main slot even when the strike first connects on a
    # transient leg. Finish the scan, move back and try the main slot again.
    g.run(cancel, owner, handle)
    handle = sphere()
    for x in (100., 200.):
        write(arg, "<3f", x, 0., 0.)
        assert g.run(move, owner, handle, arg)
    first = expand_one()
    main = g.get(first + 44)
    assert main and main != first and g.half(main + 52) == g.half(first + 52)
    assert g.run(g.hooks[0x1696FC], main) == 1
    hit_pass(first, True)
    evict(main)
    write(arg, "<3f", 0., 0., 0.)
    assert g.run(move, owner, handle, arg)
    assert expand_one() == main
    hit_pass(main, False)
    # Reuse the resolved sphere as a native channel fixture. Each channel
    # is a separate lifetime, even with the same serial and same owner.
    record = g.get(g.get(combat + 12) + 4)
    for raw in (status + 2456, status + 2640):
        g.cpu.mem_write(raw, bytes(g.cpu.mem_read(main, 184)))
        hit_pass(raw, True)
        evict(raw)
        hit_pass(raw, False)
        g.run(record, owner, 0, raw)
        hit_pass(raw, True)
        evict(raw)
        write(raw + 5, "<B", 0)
    g.run(cancel, owner, handle)
    handle = g.run(tracked, owner, 0, 0)
    raw = collect_head()
    assert handle and raw
    # Provide a resolved HTS sphere. Keep the real independent HDE and GU dispatch.
    g.put(raw + 28, 0)
    write(manager + 8240, "<B3x7f", 1, 20., 0., 0., 0., 0., 0., 0.)
    hit_pass(raw, True)
    evict(raw)
    hit_pass(raw, False)
    g.run(cancel, owner, handle)
    print("SDK only: shared sweep lifetime, both native channels, reopens and attached HDE OK")
    print("SDK only: MCB3 exact species, miss, invulnerability, eviction, two hunters and slot reuse OK")
    write(cfg, "<HHH", 2, 24, 40)
    write(shape, "<H", 0)
    g.cpu.reg_write(arm.UC_ARM_REG_S0, 0)
    # Snapshot creation is opt-in and never registers a direction rule.
    snapshot = g.run(g.get(trace + 8), owner, 0, 0x4000)
    assert snapshot and collect_head() and 0x16DA88 not in g.hooks
    g.run(cancel, owner, snapshot)
    assert not collect_head()
    g.cpu.reg_write(arm.UC_ARM_REG_S0, 0)
    handle = g.run(tracked, owner, 0)
    assert not set_radius(owner, handle, 80.)
    assert not g.run(sample, owner, handle, arg)
    native = collect_head()
    assert handle and native and g.half(native + 56) == 40
    g.run(cancel, target, handle)
    assert collect_head() == native
    g.run(cancel, owner, handle)
    assert not collect_head()
    g.cpu.reg_write(arm.UC_ARM_REG_S0, 0)
    assert g.run(simple, owner, 0) == 1
    g.run(cancel, owner, handle)
    native = collect_head()
    assert native
    serial = g.half(native + 52)
    write(owner + 29728, "<B", 0)
    assert collect_head() == native and g.half(native + 52) == serial
    write(owner + 4180, "<B", 1)
    assert not collect_head()
    print("SDK only: guest sweep, joint hit opt-in, stale handle, AI handoff and area exit verified")


if __name__ == "__main__":
    verify((ROOT / "research/mhgu/main.elf").read_bytes())
    print("Monster world sweep: native scan, damage, poison, serial, capacity and release OK")
