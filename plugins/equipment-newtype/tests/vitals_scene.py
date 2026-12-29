"""Compare the published ARM getters with GU's status window and incoming hits."""

import struct

from unicorn import arm_const as arm


def _armor_resistances(g):
    # CF8B4 constructs cArmor00Base. Its +336 method CF2D8 reads signed
    # mFireRes..mDragonRes from series+30..34 for ordinary (non-unique) armor.
    equipment, series = g.alloc(1376), g.alloc(140)
    stats = equipment + 4
    g.put(stats + 392, g.alloc(1032))
    g.put(equipment + 72, 1 | (1 << 16))  # head, series 1
    expected = (2, -4, 7, -11, 19)
    g.cpu.mem_write(series + 30, struct.pack("<5b", *expected))
    head = g.get(g.tables + 32) + 8
    saved = bytes(g.cpu.mem_read(head, 8))
    # Replay normally stubs armor resistances to zero.
    stub = g.traps.pop(0xDBF78, None)
    if stub is not None:
        g.cpu.hook_del(stub)
    try:
        g.run(0xCF8B4, head)
        g.put(head + 4, series)
        g.run(0xDEE34, stats)  # includes all five DBF78 queries
        assert struct.unpack("<5h", g.cpu.mem_read(stats + 348, 10)) == expected
        g.run(0xE3750, stats, 0, 0)
        # Both incoming-hit paths select a resistance from the contact mask.
        # Start at their first element test and stop just after the signed read.
        for mask, resistance in zip((4, 0x10, 0x40, 0x80, 0x20), expected):
            g.cpu.reg_write(arm.UC_ARM_REG_R8, mask)
            hit = g.run(0x1765A0, equipment, 0, 0, until=0x176638)
            g.cpu.reg_write(arm.UC_ARM_REG_R11, mask)
            other = g.run(0x179248, 0, 0, 0, equipment, until=0x1792E0)
            assert hit == other == (resistance & 0xFFFFFFFF), (mask, hit, other)
    finally:
        g.cpu.mem_write(head, saved)
        if stub is not None:
            g.stub(0xDBF78, lambda *_: 0)


def _status_values(g, getter, eq):
    # StatusValues is 12 signed halfwords. Guard both sides and require that
    # failure never publishes a partial or Classic result.
    buf = g.alloc(32)
    guard = b"\xa5" * 4

    def check(expected=None):
        g.cpu.mem_write(buf, guard * 8)
        assert g.run(getter, buf + 4) == int(expected is not None)
        data = guard * 6 if expected is None else struct.pack("<12h", *expected)
        assert bytes(g.cpu.mem_read(buf, 32)) == guard + data + guard

    assert g.run(getter, 0) == 0
    if "plugin" not in g.modules or not g.snapshot()[1]:
        check()
        return
    assert eq != g.classic
    g.cpu.mem_write(g.classic + 830, b"\x7f" * 24)
    # GU indices 15..26 put defense after both element channels.
    for index, n in enumerate((187, -23, 1, 5, 30, 14, 232, 2, -4, 7, -11, 19), 15):
        g.run(0xE174C, eq + 4, index, n & 0xFFFF)
    expected = (187, 232, -23, 1, 5, 30, 14, 2, -4, 7, -11, 19)
    check(expected)
    g.cpu.mem_write(g.scene + 76, b"\x00")
    check(expected)
    g.put(g.scene + 28, 5)
    g.put(g.actor + 5064, 0)
    g.run(0xE174C, eq + 4, 15, 193)
    check((193, *expected[1:]))  # Live modifier without a new projection.

    g.cpu.mem_write(g.net + 1598, b"\1")
    check((193, *expected[1:]))
    g.cpu.mem_write(g.net + 1598, b"\0")
    arena = g.alloc(128)
    g.put(arena + 44, 3)
    for address, replacement in (
        (g.actor + 5060, struct.pack("<I", g.classic)),
        (g.actor + 5060, bytes(4)),
        (eq + 1292, struct.pack("<I", g.get(g.manager + 28))),
        (g.actor + 4177, b"\x01"),
        (g.actor + 5064, struct.pack("<I", 2)),  # preview model
        (g.actor + 5068, b"\x08"),
        (g.manager + 36, bytes(4)),  # local actor left slot 2
        (g.scene + 48, struct.pack("<I", 4)),
        (g.manager + 40028, b"\x01"),
        (g.get(0x188AD90) + 164, struct.pack("<I", arena)),
    ):
        original = bytes(g.cpu.mem_read(address, len(replacement)))
        try:
            g.cpu.mem_write(address, replacement)
            check()
        finally:
            g.cpu.mem_write(address, original)
    check((193, *expected[1:]))


def verify_vitals(g):
    """Use a loaded hunter. Works with SDK alone and with a private loadout."""
    from verify_equipment_registry import find_service

    service = find_service(g, b"mhgu::EquipmentMenuV3", b"EQM3")
    vitals = g.get(service + 24)  # MenuService::vitals, seventh ARM32 entry.
    status = g.get(service + 28)
    eq = g.get(g.actor + 5060)
    assert eq and vitals and status
    if "plugin" not in g.modules:
        _armor_resistances(g)
    panel, meal = g.alloc(112), g.alloc(64)
    saved = {
        p: bytes(g.cpu.mem_read(p, n))
        for p, n in (
            (g.scene + 28, 4),
            (g.scene + 48, 4),
            (g.scene + 76, 1),
            (g.manager + 28, 16),
            (g.manager + 40028, 1),
            (g.actor + 4177, 1),
            (g.actor + 5064, 4),
            (g.actor + 5078, 18),
            (eq + 824, 4),
            (eq + 830, 24),
            (eq + 936, 8),
            (g.classic + 824, 4),
            (g.classic + 830, 24),
            (0x188CA48, 4),
            (0x1885B58, 4),
        )
    }
    # The box fixture normally pins the actor and reports a non-quest scene.
    # Exercise GU's actual slot lookup and mode predicate for this comparison.
    previous = {}
    for addr, default in ((0x276278, lambda *_: g.actor), (0x3F8634, lambda *_: 0)):
        if addr in g.traps:
            g.cpu.hook_del(g.traps.pop(addr))
            previous[addr] = default
    drawn = {}

    def number(_, group, part, value):
        assert group == 0x28 and part in (1, 2)
        drawn[part] = value

    def check(health, stamina, source=eq):
        drawn.clear()
        g.cpu.mem_write(panel, bytes(112))
        # Stop at the attack block after both possible writes of HP and stamina.
        g.run(0x62EB04, panel, source, until=0x62EC74)
        assert drawn == {1: health, 2: stamina}, drawn
        word = g.run(vitals)
        assert (word & 0xFFFF, word >> 16) == (health, stamina), hex(word)

    g.stub(0x56FDE0, number)
    try:
        # Slot 0 has unrelated gauges. Local hunter in slot 2 has lost HP
        # and spent stamina. GU's status screen still shows the two maxima.
        g.put(g.manager + 28, g.alloc(5200))
        g.put(g.manager + 36, g.actor)
        g.put(g.scene + 48, 2)
        g.cpu.mem_write(g.actor + 4177, b"\x02")
        g.cpu.mem_write(g.actor + 5078, struct.pack("<hh", 37, 143))
        g.cpu.mem_write(g.actor + 5088, struct.pack("<ff", 181.0, 787.25))
        g.put(g.scene + 28, 2)
        g.cpu.mem_write(g.scene + 76, b"\x01")
        # Run the original meal calculations. E1BBC also applies HP skills.
        g.cpu.mem_write(meal + 4, struct.pack("<bb", 13, 27))
        g.run(0xE1BBC, eq + 4, 0, meal)
        g.run(0xE1E7C, eq + 4, 0, meal)
        check(g.run(0xE173C, eq + 4, 12), 127)
        _status_values(g, status, eq)
        g.run(0xE174C, eq + 4, 12, 121)
        g.run(0xE174C, eq + 4, 13, 719)
        for mode, location in ((2, 1), (2, 0), (3, 7), (4, 6)):
            g.put(g.scene + 28, mode)
            g.cpu.mem_write(g.scene + 76, bytes([location]))
            check(121, 119)
        for mode in (5, 6, 8):
            g.put(g.scene + 28, mode)
            check(143, 131)
        g.cpu.mem_write(g.actor + 5092, struct.pack("<f", 450.0))
        check(143, 75)
        for raw in (0.0, -1.0, float("nan"), float("inf")):
            g.cpu.mem_write(g.actor + 5092, struct.pack("<f", raw))
            assert g.run(vitals) == 0

        # When the actor is absent GU leaves the personal cEquip values up.
        g.put(g.manager + 36, 0)
        g.run(0xE174C, g.classic + 4, 12, 112)
        g.run(0xE174C, g.classic + 4, 13, 606)
        check(112, 101, g.classic)
        g.cpu.mem_write(g.manager + 40028, b"\x01")
        assert g.run(vitals) == 0  # Prowler
        g.cpu.mem_write(g.manager + 40028, b"\x00")
        g.put(g.scene + 48, 4)
        assert g.run(vitals) == 0
        g.put(g.scene + 48, 2)
        g.put(0x1885B58, 0)
        assert g.run(vitals) == 0
        g.put(0x1885B58, g.manager)
        g.put(0x188CA48, 0)
        assert g.run(vitals) == 0
    finally:
        for p, data in saved.items():
            g.cpu.mem_write(p, data)
        g.cpu.hook_del(g.traps.pop(0x56FDE0))
        for addr, default in previous.items():
            g.stub(addr, default)
    print("GU vitals, signed status values and projection isolation passed")
