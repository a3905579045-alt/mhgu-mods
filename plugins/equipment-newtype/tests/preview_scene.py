"""Replay the packaged menu service, GU 1.4 viewer and preview equipment on ARM.

Run python3 -B plugins/equipment-newtype/tests/preview_scene.py after building
the SDK, equipment plugin and tonfa. All inventory and file data is in memory.
"""

import struct

from unicorn import UC_HOOK_CODE, UC_HOOK_MEM_WRITE
from unicorn.arm_const import UC_ARM_REG_R0

from verify_newtype import BOX, ROOT, Replay, find_service

BACKDROP = 6 * 432 + 76
A, B, DOWN, RIGHT = 0x2000, 0x4000, 0x40, 0x20
# Controller kind, update, destructor, root phase, viewer field.
FACILITIES = ((3, 0x6F1AE8, 0x6F02FC, 1, 12816), (2, 0x6E8558, 0x6E7C3C, 2, 2016))


class Scene(Replay):
    grid_hooks = Replay.grid_hooks | {
        0xE175C,
        0xDADF0,
        0xDAD24,
        0xE15F4,
        0xE14C8,
        0x276478,
    }
    inline_hooks = Replay.inline_hooks | grid_hooks

    def fixture(self):
        service = find_service(self, b"mhgu::EquipmentMenuV3", b"EQM3")
        self.submit = self.get(service + 20)
        equipment = find_service(self, b"mhgu::EquipmentSessionV3", b"EQS3")
        project = self.get(equipment + 28)
        self.projections = []
        self.cpu.hook_add(
            UC_HOOK_CODE,
            lambda c, *_: self.projections.append(c.reg_read(UC_ARM_REG_R0)),
            begin=project,
            end=project,
        )
        self.ticks = []
        self.cpu.hook_add(
            UC_HOOK_CODE,
            lambda c, *_: self.ticks.append(c.reg_read(UC_ARM_REG_R0)),
            begin=0x4AD0E8,
            end=0x4AD0E8,
        )
        self.cpu.hook_del(self.traps.pop(0x26E50C))  # Include real cEquip teardown.
        self.put(0x18A62EC, self.get(0x18A6308))  # GU new[] / delete[]
        self.stub(0x13EFF80, lambda ptr, *_: int(not self.get(ptr)))
        self.stub(0x13EFF8C, lambda ptr, *_: self.put(ptr, 1))
        self.clock = self.alloc(1024)
        self.put(0x188C56C, self.clock)
        self.put(self.clock + 104, 0x3F800000)
        self.render = self.alloc(4096)
        self.put(0x184D750, self.render)
        self.put(0x2126F48, self.alloc(512))
        self.scratch = self.manager + 12508
        self.run(0x26E354, self.scratch)
        self.put(self.actor, 0x1748D94)
        self.instances, self.retired, self.models = [], [], []
        self.resources, self.bound = {}, []
        self.put(self.classic + 1240, 0x05040001)
        self.put(self.classic + 1248, 0xCAFE0182)

        def function(callback):
            ptr = self.alloc(4)
            self.stub(ptr, callback)
            return ptr

        # Keep GU's per-sex armour validation, model lookup and table routing.
        armour = self.alloc(240)
        self.put(armour + 112, function(lambda *_: 1))
        self.put(armour + 232, function(lambda *_: 1))
        self.put(
            armour + 236, function(lambda row, *_: int(self.get(row + 4) % 1000 != 9))
        )
        self.put(armour + 48, function(lambda row, *_: self.get(row + 4)))
        for slot in range(1, 6):
            rows = self.get(self.tables + 28 + 4 * slot)
            for row in range(10):
                self.put(rows + row * 8, armour)
                self.put(rows + row * 8 + 4, slot * 1000 + row)
        charms = self.alloc(128)
        self.put(self.tables + 248, charms)
        self.put(charms + 100, 1)
        self.put(charms + 108, self.alloc(64))

        # Real 4AB9C0/4ABD14/4AD0E8, camera assignment, 275A68 slot dispatch,
        # 276478 and 26E964. Replace GPU work, unit allocation and stat math.
        vt = self.alloc(1024)
        self.cpu.mem_write(vt, bytes(self.cpu.mem_read(0x1748D94, 1024)))
        self.put(vt + 64, function(lambda actor, *_: self.retired.append(actor)))
        self.put(vt + 712, function(lambda *_: 0))

        def unit(ptr, *_):
            self.put(ptr, vt)
            self.put(ptr + 12, 2)
            return ptr

        def actor(ptr, *_):
            self.instances.append(ptr)
            self.ready(ptr, True)
            return unit(ptr)

        for alloc, ctor in (
            (0x2A3D4, 0x2A410),
            (0x928DD0, 0x928E10),
            (0x923288, 0x9232C8),
            (0x298B40, 0x298B7C),
        ):
            self.stub(alloc, self.alloc)
            self.stub(ctor, actor if ctor == 0x298B7C else unit)
        for addr in (
            0xC0838C,
            0xC067EC,
            0x2A440,
            0x288248,
            0x27ACD8,
            0x26FB00,
            0xDEE34,
            0xE1BBC,
            0xE1E7C,
            0xE1EEC,
            0xE1FE4,
            0x28A0E8,
        ):
            self.stub(self.trampolines.get(addr, addr), lambda *_: 0)
        self.stub(
            0x2899FC,
            lambda actor, slot, model, *_: (
                self.models.append((actor, slot, model)) or 1
            ),
        )
        # Real SDK resource cache and 307F18. Only the ARC dispatcher and
        # final draw binding are replaced. Keep each hand's path distinct.
        self.resource_state = 1

        def load(_, kind, name, flags):
            resource = self.alloc(560)
            self.put(resource + 80, self.resource_state)
            self.resources[resource] = self.string(name)
            return resource

        dispatch, loader = self.alloc(56), self.alloc(4)
        self.put(0x2126A64, loader)
        self.put(loader, dispatch)
        self.put(dispatch + 48, function(load))
        self.stub(0x306E98, lambda *_: 0)
        self.stub(
            self.trampolines[0x307F18],
            lambda part, args, *_: self.bound.append(
                (part, self.resources.get(self.get(args + 16)))
            ),
        )

    def ready(self, ptr, ready):
        self.put(ptr + 5072, 3)
        self.put(ptr + 9472, 0x200)
        self.put(ptr + 5076, int(ready))

    def tick(self, entry=BOX, owner=None):
        self.put(self.pad + 27644, 0)
        self.run(entry, owner or self.owner, count=45000000)

    def select_look(self, entry=BOX, owner=None, **params):
        # Use the same callback as game::preview. The next idle menu event
        # retains the last submitted outfit, just like a held cursor in GU.
        ptr = self.outfit(**params) if params else 0
        self.run(self.submit, ptr)
        if ptr:
            self.cpu.mem_write(ptr, bytes(348))  # call-scoped, must already be copied
        self.tick(entry, owner)

    def outfit(
        self,
        kind=7,
        row=1,
        armour=(1, 2, 3, 4, 5),
        skin=0,
        head=0,
        custom=(0, 0, 0),
        attack=999,
    ):
        # ARM repr(C) equipment_session::Loadout (348 bytes). WeaponData
        # starts at +124, modifications/insect/registered_kind at +126/127/152.
        data = bytearray(348)
        for i, model in enumerate((row, *armour, 0)):
            struct.pack_into("<HH", data, i * 4, i or kind, model)
        struct.pack_into("<h", data, 28, attack)
        struct.pack_into("<HH", data, 108, skin, head)
        data[250] = 16 if kind == 11 else 2
        data[251] = 1
        struct.pack_into("<3H", data, 276, *custom)
        ptr = self.alloc(len(data))
        self.cpu.mem_write(ptr, bytes(data))
        return ptr

    def camera_pose(self, viewer):
        camera = self.get(viewer + 4)

        def vector(offset):
            return struct.unpack("<3f", bytes(self.cpu.mem_read(camera + offset, 12)))

        return (
            vector(64),
            vector(96),
            struct.unpack("<f", bytes(self.cpu.mem_read(camera + 60, 4)))[0],
        )

    def check_framing(self):
        viewer = self.ticks[-1]
        assert self.get(viewer + 4) == self.get(self.render + 3560)
        assert self.get(self.render + BACKDROP + 8) == self.get(viewer + 4)
        assert self.get(self.render + BACKDROP) == 0xFF272C30
        pose = self.camera_pose(viewer)
        assert pose == ((0.0, 90.0, 280.0), (0.0, 90.0, 0.0), 50.0), pose

    def check_stick(self, entry=BOX, owner=None):
        viewer = self.ticks[-1]
        actor = self.get(self.manager + 44)
        yaw = self.half(actor + 4076)

        def move(held, delta, height):
            self.put(self.pad + 27636, held)
            self.tick(entry, owner)
            expected = (yaw + delta) & 0xFFFF
            assert (
                self.half(viewer + 168)
                == self.half(actor + 4076)
                == self.half(actor + 5280)
                == expected
            ), (self.half(actor + 4076), expected)
            eye, target, _ = self.camera_pose(viewer)
            assert eye == (0.0, height, 280.0) and target == (0.0, 90.0, 0.0), (
                eye,
                target,
            )

        move(0x20000, 512, 90.0)
        move(0x30000, 1024, 92.0)
        move(0, 1024, 92.0)
        move(0xC0000, 512, 90.0)
        move(0x80000, 0, 90.0)
        move(0, 0, 90.0)
        self.check_framing()

    def check_parts(self, kind, row, armour):
        eq = self.scratch
        actor = self.get(self.manager + 44)
        assert actor and actor == self.get(eq + 1292) and self.get(actor + 5060) == eq
        assert self.get(actor + 5064) == 2
        assert self.get(eq + 1240) == self.get(self.classic + 1240)
        assert self.get(eq + 1248) == self.get(self.classic + 1248)
        assert self.get(eq + 1236) & 255 == kind - 7
        assert self.cpu.mem_read(eq + 8, 14) == b"\xff" * 14
        self.models.clear()
        for slot, expected in enumerate((row, *armour)):
            record = eq + 24 + slot * 44
            assert self.half(record + 4) == (slot or kind)
            assert self.half(record + 6) == expected, (
                slot,
                self.half(record + 6),
                expected,
            )
            assert self.half(record + 8) == 0
            assert self.run(0x287454, actor, record)
        assert self.models[0] == (actor, 7, (kind - 7) * 100 + row)
        assert [entry[2] for entry in self.models[2:]] == [
            i * 1000 + piece for i, piece in enumerate(armour, 1)
        ]
        return actor

    def check_registered(self, actor, look):
        self.bound.clear()
        main, other = self.alloc(5200), self.alloc(5200)
        for index, part in enumerate((main, other)):
            self.put(actor + 9120 + index * 4, part)
            self.put(part + 48, actor)
            self.put(part + 1188, 2)
            self.put(part + 4980, 7 + index)
        self.put(actor + 9344, 0)
        self.run(0x307F18, main, self.alloc(40))
        registry = find_service(self, b"mhgu::WeaponRegistryV9", b"WPN9")
        path = self.string(self.run(self.get(registry + 32), look, 0))
        assert self.bound[0] == (main, path), self.bound
        assert self.bound[1][0] == other and self.bound[1][1].endswith("_off"), (
            self.bound
        )

    def facility(self, kind, phase, offset):
        owner = self.alloc(13000)
        self.put(owner + 56, kind)
        self.put(owner + 4, phase)
        self.put(owner + 12, 2)
        viewer = self.run(0x4AB9C0, self.run(0x4AB984, 1680, 16))
        self.put(owner + offset, viewer)
        self.run(0x4ABD14, viewer)
        return owner, viewer

    def closed(self):
        assert not self.get(self.manager + 44) and not self.get(self.render + 3560)
        assert not self.get(self.render + 6 * 432 + 52) & 255


def verify_facilities(g):
    g.stub(0x65D9E8, lambda *_: 0)  # no other modal
    for kind, update, destroy, phase, offset in FACILITIES:
        g.stub(g.trampolines[destroy], lambda *_: 0)
        owner, viewer = g.facility(kind, phase, offset)
        original = g.camera_pose(viewer)
        assert g.get(viewer + 72) == 8 and g.get(viewer + 76) == 0
        g.ticks.clear()
        g.tick(update, owner)
        g.select_look(update, owner, skin=27, head=7)
        g.tick(update, owner)
        assert g.ticks == [viewer] * 3, g.ticks
        g.check_framing()
        assert g.get(viewer + 36) == 2 and g.get(viewer + 60) == 2
        g.check_parts(7, 27, (7, 2, 3, 4, 5))
        g.check_stick(update, owner)
        g.run(destroy, owner, count=45000000)
        g.closed()
        assert g.get(owner + offset) == viewer and g.get(viewer + 36) == 3
        assert g.get(viewer + 72) == 8 and g.get(viewer + 60) == 0
        assert g.get(g.render + BACKDROP) == 0 and g.get(viewer + 88) == 0
        assert g.camera_pose(viewer) == original, (original, g.camera_pose(viewer))
        g.run(0x4ABCE0, viewer)  # the owner frees the borrowed viewer

        # Forced teardown can already have released the viewer on return.
        owner, viewer = g.facility(kind, phase, offset)
        g.tick(update, owner)
        g.run(0x4ABCE0, viewer)
        g.put(owner + offset, 0)
        retired, ticks = len(g.retired), len(g.ticks)
        g.tick(update, owner)
        g.run(destroy, owner, count=45000000)
        assert len(g.retired) == retired and len(g.ticks) == ticks
        g.closed()
    print("GU: shop and smithy borrow, single tick, return and lost viewer")


def verify_personal_status(g):
    owner = g.alloc(2048)
    g.stub(0x65E794, lambda *_: 0)
    g.stub(g.trampolines[0x672DAC], lambda *_: 0)
    # Leave the live scene visible even with a valid local hunter and camera
    # resources. A null fitting request would still show the worn outfit.
    calls = []
    hooks = [
        g.cpu.hook_add(
            UC_HOOK_CODE, lambda cpu, pc, *_: calls.append(pc), begin=addr, end=addr
        )
        for addr in (g.submit, 0x4AB9C0, 0x4AD0E8)
    ]
    g.put(g.render + BACKDROP, 0xBBAA9988)
    g.put(g.pad + 27636, 0x30000)
    for key, label in ((0, "人物状态"), (0x400, "装备详情"), (0x1000, "攻击状态")):
        g.put(g.pad + 27644, key)
        g.run(0x672B98, owner, count=45000000)
        assert label in g.draw_ui()
        assert not any(
            r[0] == "rect" and r[2:6] == (0, 0, 1280, 720) for r in g.ui.commands
        )
        g.closed()
    g.put(g.pad + 27636, 0)
    g.put(g.pad + 27644, 0)
    g.run(0x672DAC, owner, count=45000000)
    g.closed()
    g.put(owner + 52, g.alloc(57 * 4))
    g.put(owner + 88, 0)
    g.run(0x67443C, owner, count=45000000)
    assert "装备详情" in g.draw_ui()
    assert not any(
        r[0] == "rect" and r[2:6] == (0, 0, 1280, 720) for r in g.ui.commands
    )
    g.closed()
    g.run(0x674794, owner, count=45000000)
    assert not g.draw_ui()
    assert not calls and g.get(g.render + BACKDROP) == 0xBBAA9988, calls
    for hook in hooks:
        g.cpu.hook_del(hook)
    print("GU: status and details leave the scene, camera and mannequin untouched")


def verify_preview(image):
    stock = Scene(image, ["sdk"])
    stock.fixture()
    stock.tick()
    assert stock.native_calls == 1 and not stock.instances and not stock.ticks
    stock.closed()
    del stock

    g = Scene(image, ["sdk", "plugin", "tonfa"])
    eq = g.equip_file(
        "starter_blade", extra=[dict(id=2, equipment="rathalos_great_sword")]
    )
    g.fixture()
    g.run(g.ui.init, 0, 0, 0)
    assert not g.draw_ui()  # The first Forge render enables the overlay.
    g.put(0x184D750, 0)
    g.tick()
    assert "装备详情" in g.draw_ui()
    g.closed()
    g.put(0x184D750, g.render)
    snapshot, files = g.snapshot(), g.files.copy()
    # Catch transient writes as well as final differences. Protect Classic,
    # the private live cEquip, the real actor, their skills, box and guests.
    writes = []
    for ptr, size in (
        (g.actor, 50000),
        (eq, 1376),
        (g.classic, 1376),
        (g.get(g.classic + 396), 1032),
        (g.get(eq + 396), 1032),
        (g.box, 0x50000),
        (g.manager + 7004, 4 * 1376),
        (g.manager + 13884, 7 * 1376),
    ):
        assert ptr
        g.cpu.hook_add(
            UC_HOOK_MEM_WRITE,
            lambda cpu, access, addr, *args: writes.append(addr),
            begin=ptr,
            end=ptr + size - 1,
        )
    for bad in (
        dict(kind=12),
        dict(skin=54321),
        dict(head=9),
        dict(custom=(17, 4353, 4097)),
    ):
        g.select_look(**bad)
        g.closed()
    assert not g.instances
    g.put(g.render + 3560, g.panel)
    g.select_look()
    assert g.get(g.render + 3560) == g.panel and not g.instances
    g.put(g.render + 3560, 0)
    g.put(g.manager + 44, g.actor)
    g.select_look()
    assert g.get(g.manager + 44) == g.actor and not g.instances
    g.put(g.manager + 44, 0)
    g.select_look(skin=27, head=7)
    g.tick()
    g.check_framing()
    actor = g.check_parts(7, 27, (7, 2, 3, 4, 5))
    g.check_stick()
    g.select_look(skin=27, head=7, attack=111)
    assert g.get(g.manager + 44) == actor
    g.ready(actor, False)
    g.select_look(kind=11)
    g.check_framing()
    g.select_look(kind=13)
    g.select_look()  # cancel when still loading
    assert g.get(g.manager + 44) == actor
    g.ready(actor, True)
    g.tick()
    g.tick()
    g.check_parts(7, 1, (0, 0, 0, 0, 0))
    for kind in range(7, 22):
        if kind == 12:
            continue
        g.select_look(kind=kind, skin=2)
        g.tick()
        g.check_parts(kind, 2, (1, 2, 3, 4, 5))
        if kind in (11, 13, 20):
            assert g.get(g.scratch + 40) & 255 == {11: 16, 13: 2, 20: 1}[kind]
    print("GU: 14 weapon types, five armour parts, coalesced selections and cancel")
    g.resource_state = 0
    g.select_look(custom=(17, 4353, 4354))
    assert g.get(g.manager + 44) == g.instances[-1]
    for resource in g.resources:
        g.put(resource + 80, 1)
    g.resource_state = 1
    for look in (4354, 4353):
        g.select_look(custom=(17, 4353, look))
        g.tick()
        actor = g.check_parts(18, 1, (1, 2, 3, 4, 5))
        g.check_registered(actor, look)
    print("SDK: both registered weapon meshes follow only the fitting room")
    g.select_look(head=9)  # armour rejected by the actual sex check
    g.closed()
    assert all(not g.half(g.scratch + 30 + 44 * i) for i in range(7))
    g.select_look()
    g.put(0x1856B18, 0)
    g.tick()
    g.closed()
    g.put(0x1856B18, g.tables)
    g.tick()
    assert g.snapshot() == snapshot and not writes
    # Entering a quest while the room is open must release the mannequin.
    g.put(g.scene + 28, 5)
    g.tick()
    g.closed()
    g.put(g.scene + 28, 2)
    g.tick()
    g.tick()
    g.check_parts(7, 1, (0, 0, 0, 0, 0))
    assert g.snapshot()[3:] == snapshot[3:]
    snapshot = g.snapshot()  # set_place invalidates outstanding menu tickets.

    # Input submitted by the actual provider, not a synthetic service call.
    for key in (RIGHT, DOWN, A, DOWN, 0):
        g.press(key)
    assert "武器外观" in g.draw_ui()
    g.check_parts(7, 27, (0, 0, 0, 0, 0))
    assert g.snapshot() == snapshot and not writes
    g.press(B)
    g.tick()
    g.check_parts(7, 1, (0, 0, 0, 0, 0))
    g.press(B)
    g.press(B)
    g.closed()
    assert g.snapshot() == snapshot
    verify_facilities(g)
    verify_personal_status(g)
    assert g.get(g.actor + 5060) == eq and g.snapshot() == snapshot
    assert not g.projections, g.projections
    assert g.files == files and not writes, [hex(p) for p in writes[:10]]
    print(
        "GU: SDK-only passthrough, no project() calls or writes to actor, stats, inventory or saves"
    )


if __name__ == "__main__":
    verify_preview((ROOT / "research/mhgu/main.elf").read_bytes())
