"""Replay a peer's item action on the receiving console with in-memory saves."""

from pack_source import affixes
from inspect_room_profile import NATIVE, Endpoint, departure, roster
from verify_newtype import QUEST, ROOT, enter_quest, find_service
from world_utility import HOOKS, INLINE, SHARING_HOOKS, SHARING_INLINE, Hunt


def equip(g, wide, mushrooms=0):
    # Use the shipped equipment and skill definitions without a second registry.
    if not wide and not mushrooms:
        return g.equip_file("bherna_great_sword")
    head = {
        "id": 2,
        "equipment": "bherna_head",
        "armor_level": 1,
        "modifiers": affixes([
            {"stat": {"skill": name}, "operations": [{"op": "Add", "value": n}]}
            for name, n in (("wide_range", wide), ("mushroomancer", mushrooms))
            if n
        ]),
    }
    return g.equip_file("bherna_great_sword", armor={"head": 2}, extra=[head])


def messages(image):
    tx = Endpoint(image, ["plugin", "sdk"], fixtures=False, weapons=False)
    classic = tx.send(details=False)
    packets = []
    for level, mushrooms in enumerate((0, 0, 1, 2, 3, 3)):
        eq = equip(tx.g, level, mushrooms)
        assert tx.g.skill(eq, 219) == (level == 5)
        assert tx.g.skill(eq, 220) == (0 < level < 5)
        packets.append(tx.send())
    tx.limit = NATIVE
    return packets, classic, tx.send(details=False)


class Party(Endpoint):
    def __init__(self, image, *, local=None, modules=("sdk", "plugin")):
        super().__init__(image, modules, fixtures=False, weapons=False)
        g = self.g
        g.grid_hooks = g.grid_hooks | HOOKS
        g.inline_hooks = g.inline_hooks | HOOKS
        roster(self)  # Install the native roster leaves without opening a peer page.
        assert not (HOOKS | INLINE) & g.hooks.keys()
        if local is not None:
            equip(g, local)
            enter_quest(g)
        else:
            g.put(g.actor + 5064, 0)
        self.cat = cat = g.alloc(16000)
        Hunt.setup_hunters(g, companion=cat)
        g.put(cat, g.table)
        g.put(cat + 4180, 1)
        g.put(cat + 5078, 100)  # 1128730 rejects cures and seeds for a downed Palico.
        g.put(cat + 13096, g.alloc(1800))
        Hunt.callback(g, 344, lambda actor, *_: int(actor == cat))
        self.heals, self.cures = [], []
        g.stub(0x2A4804, lambda actor, n, *_: self.heals.append((actor, n)))
        Hunt.callback(g, 1264, lambda actor, n, *_: self.heals.append((actor, n)))
        Hunt.callback(g, 1440, lambda actor, *_: self.cures.append(actor))
        self.actors = [g.actor, g.other, g.alloc(50000), g.alloc(50000)]
        for slot, actor in enumerate(self.actors[1:], 1):
            g.put(g.manager + 28 + 4 * slot, actor)
            g.put(actor, g.table)
            g.put(actor + 12, 1)
            Hunt.write(g, actor + 4177, "B", slot)
            g.put(actor + 4180, 1)
            g.put(actor + 5068, 0)
        assert [g.run(0x27BCD0, a) for a in self.actors] == [1, 0, 0, 0]

    def freeze(self, *packets, active=True):
        g = self.g
        g.put(g.scene + 28, 2)
        old = {pc: g.trampolines[pc] for pc in SHARING_HOOKS if pc in g.trampolines}
        for slot, packet in enumerate(packets, 1):
            self.receive(packet, slot, transport=slot == 1)
        departure(self)
        assert all(g.trampolines[pc] == ptr for pc, ptr in old.items())
        if active:
            assert SHARING_HOOKS | SHARING_INLINE <= g.hooks.keys()
            for pc in SHARING_INLINE:
                g.put(pc + 4, 0xE7F000F0)
        else:
            assert not (HOOKS | INLINE) & g.hooks.keys()
        for slot, actor in enumerate(self.actors[1:], 1):
            eq = g.manager + 1500 + 1376 * slot
            g.put(actor + 5060, eq)
            g.run(0x26FD90, eq, actor)
            assert not any(g.skill(eq, skill) for skill in (219, 220, 232))

    def use(self, slot, item, distance=1, area=1):
        g, actor = self.g, self.actors[slot]
        self.heals.clear()
        self.cures.clear()
        g.put(actor + 4, 0)
        g.put(actor + 4180, area)
        Hunt.write(g, actor + 64, "f", distance)
        Hunt.write(g, actor + 9504, "HH", item, 25)
        # First frame of GU's use action, including 2FAFC4 and 277A1C.
        g.run(0x2D5F40, actor, 0)

    def potion(self, slot, amount, distance=1, area=1, *, item=9, full=30):
        self.use(slot, item, distance, area)
        expected = [(self.actors[slot], full)] if full else []
        if amount:
            expected.extend([(self.g.actor, amount), (self.cat, amount)])
        assert self.heals == expected, (
            slot,
            item,
            distance,
            area,
            self.heals,
            expected,
        )


def check_simulation(rx):
    # Reserve an existing quest slot without clearing its frozen peer details.
    g, actor = rx.g, rx.actors[1]
    eq = g.get(actor + 5060)
    g.put(g.manager + 32, 0)
    rx.present.remove(1)
    g.run(0x26FD90, eq, 0)
    api = find_service(g, b"mhgu::HunterPartyV1", b"HPT1")
    g.grid_hooks = g.grid_hooks | {0x27BCD0, 0x27C97C}
    g.inline_hooks = g.inline_hooks | {0x27BCD0, 0x27C97C}
    assert g.run(g.get(api + 16), 1, eq, g.alloc(16))
    # Same factory stub as enter_quest, registering this actor in slot 1.
    create = g.alloc(44)
    Hunt.write(
        g,
        create,
        "11I",
        0xE92D4010,
        0xE59F4018,
        0xE5804020,
        0xE1A00003,
        0xE1A01004,
        0xE59FC00C,
        0xE12FFF3C,
        0xE1A00004,
        0xE8BD8010,
        actor,
        0x26FD90,
    )
    Hunt.write(g, g.trampolines[0x275A68], "II", 0xE51FF004, create)
    assert g.run(0x275A68, g.manager, 1, 0, eq) == actor
    members = g.alloc(52)
    g.run(g.get(api), members)
    assert g.cpu.mem_read(members + 12 + 9, 1)[0] == 2  # Role::Simulated
    rx.potion(1, 0)
    rx.potion(3, 20)


def verify(image):
    packets, classic, overflow = messages(image)
    empty, one, two, three, four, five = packets
    rx = Party(image)
    g = rx.g
    before = g.snapshot(), g.files.copy()
    rx.freeze(classic, overflow, empty, active=False)
    rx.receive(one)
    assert not rx.heals
    rx.potion(1, 0)  # No mid-quest upgrade from a newly arrived peer page.
    rx.heals.clear()
    rx.freeze(one, two, three)
    assert not rx.heals and not (HOOKS - SHARING_HOOKS) & g.hooks.keys()
    for level, (amount, radius) in enumerate(((10, 1500), (10, 2500), (20, 2500)), 1):
        rx.potion(level, amount)
        rx.potion(level, amount, radius)
        rx.potion(level, 0, radius + 1)
        rx.potion(level, 0, 3000)
        rx.potion(level, 0, area=2)
    rx.receive(five, 1)
    rx.receive(classic, 2)
    rx.potion(1, 10)
    rx.potion(2, 10, item=292)
    rx.potion(1, 0, item=292, full=0)
    rx.potion(3, 20, item=292)
    rx.potion(3, 13, item=272, full=20)
    for slot, level in ((1, 0), (2, 1), (3, 2)):
        for item, minimum in ((292, 1), (295, 1), (293, 2), (296, 3)):
            assert g.run(0x54EBFC, item, rx.actors[slot]) == (level >= minimum)
    for dist, allowed in ((2500, True), (2501, False)):
        rx.use(3, 13, dist)
        assert rx.cures == [rx.actors[3]] + ([g.actor, rx.cat] if allowed else [])
        g.put(g.actor + 10320, 255)
        rx.use(3, 305, dist)
        assert g.get(g.actor + 10320) & 255 == (0 if allowed else 255)
    rx.use(3, 303)
    assert g.cpu.mem_read(g.actor + 10242, 1)[0] == 6
    assert g.cpu.mem_read(g.get(rx.cat + 13096) + 106, 1)[0] == 6
    rx.use(3, 304)
    assert Hunt.number(g, g.actor + 10244) == 13
    assert Hunt.number(g, g.get(rx.cat + 13096) + 108) == 13
    assert not any(
        g.run(0x2864C4, a, skill) for a in rx.actors[1:] for skill in (219, 220, 232)
    )
    rx.freeze(four, five, classic)
    for slot, amount in ((1, 20), (2, 30)):
        rx.potion(slot, amount, 3000)
        rx.potion(slot, amount, 3000, item=292)
        rx.potion(slot, 0, area=2)
    # Classic 220 remains half strength even after a later lobby update.
    rx.receive(five, 3)
    eq = g.get(rx.actors[3] + 5060)
    g.put(g.get(eq + 396) + 988 + 4 * (220 // 32), 1 << (220 % 32))
    rx.potion(3, 15, 3000)
    assert (g.snapshot(), g.files) == before
    print(
        "Classic receiver, five tiers, ranges, one hunter and one Palico, mushrooms and cures passed"
    )

    desc = g.alloc(300)
    g.put(desc + 44, 3)
    g.put(QUEST + 164, desc)
    rx.potion(1, 0)
    g.put(QUEST + 164, 0)
    g.run(0x2776D4, g.manager, 1)
    rx.receive(one, 1)
    rx.potion(1, 0)
    corrupt = five[:-1] + bytes([five[-1] ^ 1])
    rx.freeze(corrupt, overflow, empty)
    for slot in range(1, 4):
        rx.potion(slot, 0)
    rx.freeze(one, two, three)
    rx.potion(1, 10)
    actor = rx.actors[1]
    eq = g.get(actor + 5060)
    g.run(0x26FD90, eq, 0)
    rx.potion(1, 0)
    g.run(0x26FD90, eq, actor)
    rx.potion(1, 10)
    check_simulation(rx)
    g.run(0x273BE0, g.manager)
    rx.potion(3, 0)
    # Return to the hub and enable local utility after peer-only installation.
    old = {pc: g.trampolines[pc] for pc in SHARING_HOOKS}
    g.put(g.scene + 28, 2)
    g.put(g.actor + 5064, 1)
    equip(g, 1)
    assert HOOKS <= g.hooks.keys() and all(
        g.trampolines[pc] == ptr for pc, ptr in old.items()
    )
    print(
        "Frozen empty and invalid details, arena, disconnect, simulation and manager reset passed"
    )

    for local in (0, 1):
        rx = Party(image, local=local, modules=("plugin", "sdk"))
        rx.freeze(three, classic, empty)
        rx.potion(1, 20, 2000)
        rx.potion(2, 0)
        rx.use(0, 9)
        assert rx.heals == [(rx.g.actor, 30)] + ([(rx.cat, 10)] if local else [])
    stock = Party(image, modules=("sdk",))
    stock.freeze(one, two, three, active=False)
    stock.potion(1, 0)
    print(
        "Empty and separately equipped Newtype recipients, reverse load order and SDK alone passed"
    )


if __name__ == "__main__":
    verify((ROOT / "research/mhgu/main.elf").read_bytes())
