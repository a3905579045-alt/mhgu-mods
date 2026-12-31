"""Exercise the packaged SDK and Newtype through GU 1.4 room messages and roster."""

from pack_source import definitions, tuning
from panel_cases import (
    DOWN,
    LEFT,
    RIGHT,
    A,
    B,
    L,
    X,
    choose,
    focus,
    install_localized_tables,
    start_ui,
    step,
)
from room_transport import deliver
from status_scene import check_abilities
from unicorn import UC_HOOK_CODE
from unicorn import arm_const as arm
from verify_newtype import PLAYER, ROOT, Replay, StrictGame, install_fake_heap

NATIVE = 630  # This GU netPlData fixture, including type and route.
TAG = b"NTL\1"
DETAIL_HOOKS = {0x1E4D14, 0x1E4F84, 0xBB98EC, 0x794344, 0x672D98}


class ProfileReplay(Replay):
    grid_hooks = (
        Replay.grid_hooks
        | DETAIL_HOOKS
        | {
            0x202640,
            0x202764,
            0x202894,
            0x274400,
            0x2A8A88,  # A remote style can submit its own blade template.
            0x9FC3D8,
            0x2776D4,
            0x273BE0,
        }
    )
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


def fields(g, eq):
    # Native body rows, armor looks, weapon parameters, style, arts, SP and GU totals.
    return (
        [
            (
                g.half(eq + 28 + i * 44) & 31,
                g.half(eq + 30 + i * 44),
                g.half(eq + 32 + i * 44),
            )
            for i in range(7)
        ],
        bytes(g.cpu.mem_read(eq + 40, 10)),
        g.cpu.mem_read(eq + 1241, 1)[0],
        [g.half(eq + 576 + i * 2) for i in range(4)],
        [g.half(eq + 800 + i * 2) for i in (15, 21)],
    )


class Endpoint:
    def __init__(self, image, modules=(), **options):
        if modules:
            g = ProfileReplay(image, modules, **options)
            assert {0x202894, 0x274400} <= g.trampolines.keys()
            if "plugin" in modules:
                assert DETAIL_HOOKS <= g.trampolines.keys()
                assert g.snapshot()[1] == 0
                start_ui(g)
            else:
                assert not DETAIL_HOOKS.intersection(g.hooks)
            g.put(g.scene + 76, 7)
            # GU recalculates the Classic source before entering 202640.
            # Supply a real level row and armor rows present in this fixture.
            levels = g.alloc(128)
            rows = g.alloc(20 * 60)
            g.put(g.tables + 136, levels)
            g.put(levels + 100, 60)
            g.put(levels + 108, rows)
            for i in range(60):
                g.run(0xF6F80, rows + 20 * i)
            for i in range(1, 6):
                g.put(g.classic + 28 + 44 * i, i | 127 << 16)
        else:
            g = StrictGame(image)
            install_fake_heap(g)
            g.manager = g.alloc(50000)
            g.put(0x1885B58, g.manager)
            g.stub(0x26E580, lambda *_: 0)
        self.g = g
        self.procedure = proc = profile_procedure(g)
        self.router = router = g.alloc(17504)
        g.put(0x21268DC, router)
        node = g.alloc(32)
        g.put(router + 44, node)
        g.put(node + 16, g.get(proc + 36))
        g.put(node + 20, proc)
        state = g.alloc(256)
        g.put(g.net + 520, state)
        g.put(state + 232, 2)
        g.put(g.net + 1052, proc)
        g.put(0x21267D4, g.alloc(528))
        g.put(g.get(0x21267D4) + 520, g.net)
        g.cpu.mem_write(g.net + 1598, b"\1")
        self.sent = []
        self.dirty = []
        self.limit = 2048
        self.attr = None

        def send(_, buf, n, target):
            flags = g.get(g.cpu.reg_read(arm.UC_ARM_REG_SP))
            self.sent.append((target, bytes(g.cpu.mem_read(buf, n)), flags))

        def capacity(cpu, *_):
            self.attr = g.get(cpu.reg_read(arm.UC_ARM_REG_R0) + 1400)
            stream = cpu.reg_read(arm.UC_ARM_REG_R1)
            assert g.get(stream + 12) == 2048
            g.put(stream + 12, self.limit)

        g.stub(0xB2BF40, send)
        g.cpu.hook_add(UC_HOOK_CODE, capacity, begin=0x1E4D14, end=0x1E4D14)
        g.cpu.hook_add(
            UC_HOOK_CODE, lambda *_: self.dirty.append(1), begin=0x22E474, end=0x22E474
        )
        # Omit the guild card, Palico, food and renderer.
        for addr in (0x276054, 0x25957C, 0x561F44):
            g.stub(addr, lambda *_: 0)
        self.present = {1, 2, 3}
        g.stub(0x22D8B4, lambda _, slot, *_args: int(slot in self.present))
        food = g.alloc(96)
        g.stub(0x4D31E8, lambda *_: food)
        for slot in self.present:
            g.run(0x26E354, self.room(slot))

        def skip_incomplete_tables(cpu, *_):
            eq = cpu.reg_read(arm.UC_ARM_REG_R0)
            # No live Classic actor vtable or remote stat tables. Exercise
            # both the detached source and the private send copy in Newtype.
            if eq == g.manager + 124 and g.get(eq + 1292) == 0:
                return
            if g.manager <= eq < g.manager + 12508:
                cpu.reg_write(arm.UC_ARM_REG_PC, cpu.reg_read(arm.UC_ARM_REG_LR))

        g.cpu.hook_add(
            UC_HOOK_CODE, skip_incomplete_tables, begin=0x26FC24, end=0x26FC24
        )

        def copy_label(dst, src, n, _):
            value = bytes(g.cpu.mem_read(src, n)).split(b"\0", 1)[0]
            g.cpu.mem_write(dst, value.ljust(n, b"\0"))
            return dst

        g.stub(0x13EFE3C, copy_label)
        self.consumed = []
        streams = []

        def decode(cpu, *_):
            streams.append(cpu.reg_read(arm.UC_ARM_REG_R1))

        def receive(*_):
            self.consumed.append(g.get(streams.pop() + 8))

        g.cpu.hook_add(UC_HOOK_CODE, decode, begin=0x1E4F84, end=0x1E4F84)
        original = g.trampolines.get(0x202894, 0x202894)
        g.cpu.hook_add(UC_HOOK_CODE, receive, begin=original, end=original)

    def room(self, slot=1):
        return self.g.manager + 7004 + 1376 * slot

    def send(self, target=-1, request=0, *, details=True):
        g = self.g
        before = bytes(g.cpu.mem_read(g.classic + 24, 44 * 7))
        assert g.run(0x275A30, g.manager) == g.classic
        self.sent.clear()
        g.run(0x227D68, g.net, request, target & 0xFFFFFFFF, count=30000000)
        assert bytes(g.cpu.mem_read(g.classic + 24, 44 * 7)) == before
        assert len(self.sent) == 1
        dest, data, flags = self.sent.pop()
        assert flags == 0x90 and dest == (0xC0 if target == -1 else target), (
            dest,
            flags,
        )
        if details:
            assert data[NATIVE : NATIVE + 4] == TAG, (len(data), g.logs[-4:])
            assert (
                int.from_bytes(data[NATIVE + 4 : NATIVE + 6], "little")
                == len(data) - NATIVE - 6
            )
            assert len(data) <= self.limit
        else:
            assert len(data) == NATIVE
        return data

    def receive(self, data, slot=1, *, transport=False):
        g = self.g
        self.consumed.clear()
        self.sent.clear()
        if transport:
            deliver(g, self.router, slot, data, 0x90)
        else:
            buf = g.alloc(len(data))
            g.cpu.mem_write(buf, data)
            g.run(0xBB98EC, self.router, slot, buf, len(data), count=30000000)
        assert self.consumed == [NATIVE], (self.consumed, g.logs[-3:])
        assert g.run(0x27617C, g.manager, slot) == self.room(slot)
        return fields(g, self.room(slot))


def captures(image):
    base = Endpoint(image, ["plugin", "sdk"], fixtures=False)
    g = base.g
    stock = base.send(details=False)
    g.check([X, DOWN, A], "领取初始装备")
    assert not base.dirty and not base.sent
    g.press(B)
    assert not base.dirty and not base.sent
    g.check([A, A], "更换装备")
    assert base.dirty == [1] and not base.sent and g.cpu.mem_read(g.net + 0x1625A, 1)[0]
    g.press(B)
    eq = g.get(g.actor + 5060)
    assert not g.get(g.classic + 1292) and g.get(eq + 1292) == g.actor
    starter = fields(g, eq)
    assert starter[-1] == [60, 11] and weapon(g, eq)[:2] == (7, 1)
    assert [part[:2] for part in starter[0][1:6]] == [(i, 3) for i in range(1, 6)]
    message = base.send()
    # A late join or a request can occur while there is no live actor.
    g.put(g.manager + 28, 0)
    request = base.send(1, 1)
    assert message[NATIVE:] == request[NATIVE:]
    g.put(g.manager + 28, g.actor)
    g.open_menu()
    g.check([0, L], "切换装备系统")
    choose(g, "Classic")
    g.press(A)
    assert g.snapshot()[1] == 0 and base.dirty == [1, 1] and not base.sent
    assert g.get(g.classic + 1292) == g.actor
    classic = base.send(details=False)
    assert weapon(g, g.classic)[:2] == (7, 27)
    print(
        "Classic, committed starter, first message without an actor and Classic return",
        len(stock),
        len(message),
    )

    tx = Endpoint(image, ["sdk", "plugin", "great-sword-extreme"])
    g = tx.g
    g.cpu.mem_write(g.classic + 1300, "霜月".encode().ljust(32, b"\0"))
    results = {"starter": (starter, message)}
    for name, key, mods in (
        ("bare", "iron_hbg", ()),
        ("tuned", "iron_hbg", ("internal_6",)),
        ("heavy", "iron_hbg", ("internal_6", "heavy_barrel_1", "scope_1")),
        ("light", "iron_lbg", ("light_barrel_2", "scope_1")),
        ("insect", "iron_ig", ("kinsect_2",)),
    ):
        eq = g.equip_file(
            key, look="steel_hbg" if name == "heavy" else None, modifiers=tuning(*mods)
        )
        expected = fields(g, eq)
        data = tx.send()
        assert data[NATIVE:] == tx.send(1)[NATIVE:]
        results[name] = expected, data
        print(name, weapon(g, eq), expected[-1], len(data))
    assert results["bare"][0] == results["tuned"][0]
    assert results["bare"][1][NATIVE:] != results["tuned"][1][NATIVE:]
    tx.limit = len(results["insect"][1]) - 1
    small = tx.send(details=False)
    tx.limit = 2048

    eq = g.equip_file(
        "iron_db",
        armor={"head": 2, "chest": 3, "charm": 4, "legs": 5},
        extra=[
            {
                "id": 2,
                "equipment": "rathalos_head",
                "armor_level": 1,
                "sockets": {"1": "attack"},
            },
            {"id": 3, "equipment": "rathalos_chest", "armor_level": 2},
            {"id": 4, "equipment": "attack_charm"},
            {
                "id": 5,
                "equipment": "ceanataur_legs",
                "armor_level": 1,
                "sockets": {"1": "handicraft"},
            },
        ],
    )
    g.cpu.mem_write(g.classic + 1300, "猎人".encode() * 5 + b"A\0")
    results["dual"] = fields(g, eq), tx.send()
    # These loadouts have exactly the same attachment. GU carries the
    # native style, three Hunter Arts and SP, the SDK tags the extra style.
    g.put(PLAYER + 3364, (1 << 1) | (1 << 2) | (1 << 11))
    for key, style, arts, sp in (
        ("striker", 1, [11, 1, 2], 1),
        ("sp", 1, [11, 1, 2], 2),
        ("reordered", 1, [1, 11, 2], 2),
        ("alchemy", 4, [11, 0, 1], 5),
        ("valor", 5, [1], 0),
        ("extra", 10, [11, 1, 0], 2),
    ):
        eq = g.equip_file("starter_blade", style=style, arts=arts, sp=sp)
        data = tx.send()
        results[key] = fields(g, eq), data
        assert data[NATIVE:] == results["striker"][1][NATIVE:]
    base.receive(results["heavy"][1])
    frame, _ = roster(base)
    page = frame()
    assert page[0] == "队友装备    霜月", page
    assert "iron_hbg" in page and "120" in page and "盾牌" not in page, page
    assert not frame(B)
    return results, request, classic, small


def roster(rx):
    """Keep the real 794344 state machine, replacing its GUI leaves."""
    g = rx.g
    owner, table, noop = g.alloc(2048), g.alloc(232), g.alloc(4)
    g.put(owner, table)
    g.put(table + 208, noop)
    g.put(table + 228, noop)
    g.put(owner + 152, 3)
    g.cpu.mem_write(owner + 446, b"\4")
    g.cpu.mem_write(owner + 1718, b"\1")
    g.put(0x18979F0, g.alloc(512))
    native = []
    for addr in (
        noop,
        0x60E844,
        0x22E904,
        0x60E798,
        0x79842C,
        0x65D464,
        0x6754E4,
        0x675C50,
        0x672C88,
        0x65CC0C,
        0x65CBE8,
        0x558500,
        0x65E794,
        0x60E330,
        0x65EB68,
        0x790EFC,
        0x1A58C8,
        0x54EDEC,
        g.trampolines[0x2776D4],
        g.trampolines[0x273BE0],
    ):
        if addr not in g.traps:
            g.stub(addr, lambda *_: 0)
    g.stub(0x673ADC, lambda *_: native.append(1))
    companion = g.alloc(1400)
    g.stub(0x258EF0, lambda *_: companion)
    g.stub(0x26FE44, lambda *_: 1)

    def frame(key=0, slot=None):
        if slot is not None:
            g.put(owner + 152, 3)
            g.cpu.mem_write(owner + 1718, bytes([slot]))
        g.put(g.pad + 27644, key)
        g.run(0x794344, owner, count=50000000)
        return g.draw_ui()

    return frame, native


def departure(rx):
    g = rx.g
    for i in range(4):
        g.run(0x26E354, g.manager + 1500 + 1376 * i)
        g.put(g.net + 2704 + 4 * i, 3)
    for addr in (0x259550, 0x4D31D0, 0x4D31DC, 0x4D3200, 0x4D320C, 0x257514):
        dummy = g.alloc(96)
        g.stub(addr, lambda *_, p=dummy: p)
    g.run(0x27745C)
    g.put(g.scene + 28, 5)


def check_sharpness(g, expected):
    rects = [r for r in g.ui.commands if r[0] == "rect"]
    edge = next(r for r in rects if r[1] == 0xF106090A)
    width = sum(r[4] for r in rects if r[3] == edge[3] + 2 and r[5] == 13)
    assert width == (edge[4] - 4) * expected // 450, width


def verify_roster(rx, results, classic, request):
    g = rx.g
    before = g.snapshot(), g.files.copy()
    frame, native = roster(rx)
    assert not frame() and native
    rx.receive(results["dual"][1])
    page = frame()
    check_abilities(page, peer=True)
    assert page[0] == "队友装备    " + "猎人" * 5 + "A", page
    assert {"冰", "12", "毒", "10", "攻击护石Ⅰ", "Lv.4", "会心击【属性】", "火龙 2/2", "匠"} <= set(
        page
    ), page
    assert "铠裂 1/3" not in page
    # The gauge includes Handicraft once (Lv.4 + 1), even with a Classic viewer.
    check_sharpness(g, 275)
    assert "攻击珠" in frame(DOWN)
    assert "62" in frame(DOWN)
    assert not frame(B)
    assert "能力值" in frame(slot=1)
    bare, tuned, heavy = (results[n][1] for n in ("bare", "tuned", "heavy"))
    rx.receive(bare)
    assert frame()[0] == "队友装备    霜月"
    count = len(native)

    def magazine(n):
        page = frame(LEFT)
        assert "内藏弹" in page and f"{n}发" in page, page

    magazine(4)
    rx.receive(tuned)
    assert "能力值" in frame()
    magazine(6)
    assert count == len(native)
    rx.receive(heavy)
    assert "盾牌" in frame() and "钢制重弩" in frame(RIGHT)
    assert "弹种表" in frame(RIGHT)
    assert "未装备" in frame(DOWN)
    assert not frame(X) and "能力值" in frame(X)
    assert not frame(B)
    assert "能力值" in frame(slot=1)
    rx.receive(classic, slot=2)
    assert not frame(slot=2)
    assert not frame(slot=0)
    assert "能力值" in frame(slot=1)
    assert (g.snapshot(), g.files) == before and not g.snapshot()[1]

    # Unlocked arts belong to the sender. A Classic viewer may have none.
    install_localized_tables(g, arts=True)
    assert g.get(PLAYER + 3364) == 0

    def hunting(key):
        rx.receive(results[key][1])
        page = frame()
        return page[page.index("狩猎风格") + 1 : page.index("发动技能")]

    first = hunting("striker")
    assert first == [
        "强袭",
        "狩技 1",
        "拖刀斩Ⅰ",
        "SP",
        "狩技 2",
        "绝对闪避",
        "狩技 3",
        "绝对闪避【临战】",
    ], first
    moved = hunting("sp")
    assert (
        moved.count("SP") == 1 and moved.index("SP") == moved.index("绝对闪避") + 1
    ), moved
    reordered = hunting("reordered")
    assert reordered.index("绝对闪避") < reordered.index("拖刀斩Ⅰ")
    assert reordered.index("SP") == reordered.index("拖刀斩Ⅰ") + 1, reordered
    assert hunting("alchemy") == [
        "炼金",
        "狩技 1",
        "拖刀斩Ⅰ",
        "SP",
        "狩技 2",
        "空",
        "狩技 3",
        "绝对闪避",
        "SP",
    ]
    assert hunting("valor") == ["勇气", "狩技 1", "绝对闪避"]
    assert hunting("extra")[0] == "风格 #10"  # Missing plugin must not show Guild.
    print(
        "Native styles, locked arts, empty slots, SP-only changes and missing style passed"
    )

    # An accepted GU update replaces even a previously readable attachment.
    for bad in (
        heavy[:NATIVE],
        heavy[: NATIVE + 3],
        heavy[:-1],
        heavy[: NATIVE + 3] + b"\2" + heavy[NATIVE + 4 :],
        heavy[:-1] + bytes([heavy[-1] ^ 1]),
        heavy + bytes(2048 - len(heavy)),
    ):
        assert rx.receive(bad, transport=len(bad) == 2048) == results["heavy"][0]
        assert not frame()
        rx.receive(tuned)
        assert "能力值" in frame()
    print(
        "Classic viewer, same weapon 4/6, slots, Palico, B, invalid or over-budget details passed"
    )

    # GU copies all three remote slots. Even an empty departure stays empty.
    rx.receive(classic, slot=2)
    rx.receive(results["alchemy"][1], slot=3)
    departure(rx)
    rx.receive(bare)
    rx.receive(tuned, slot=2)
    rx.receive(classic, slot=3)
    assert not frame(slot=2)
    page = frame(slot=3)
    assert "炼金" in page and "拖刀斩Ⅰ" in page and page.count("SP") == 2, page
    assert page[0] == "队友装备    " + "猎人" * 5 + "A"
    assert "能力值" in frame(slot=1)
    magazine(6)
    desc = g.alloc(128)
    g.put(desc + 44, 3)
    g.put(g.get(0x188AD90) + 164, desc)
    assert not frame()  # Fixed arena equipment never borrows the normal departure.
    g.put(g.get(0x188AD90) + 164, 0)
    g.put(g.scene + 28, 2)
    assert "能力值" in frame()
    magazine(4)
    g.run(0x2776D4, g.manager, 1)
    assert not g.draw_ui() and not frame()
    rx.receive(classic)
    assert not frame()
    rx.receive(results["starter"][1])
    assert frame()[0] == "队友装备    2P"
    rx.receive(tuned)
    assert frame()[0] == "队友装备    霜月"
    g.run(0x273BE0, g.manager)
    assert not g.draw_ui() and not frame()
    print(
        "Four slots, frozen quest records, return, disconnect, slot reuse and manager reset passed"
    )

    # A request is answered once with our committed outfit, not the Classic carrier.
    g.equip_file("iron_hbg", modifiers=tuning("heavy_barrel_1", "scope_1", "internal_6"))
    local = g.snapshot(), g.files.copy()
    rx.receive(classic)
    assert not rx.sent and not frame()
    assert rx.receive(request) == results["starter"][0]
    assert len(rx.sent) == 1 and rx.sent[0][0] == 1
    _, reply, flags = rx.sent[0]
    assert flags == 0x90 and reply[NATIVE : NATIVE + 4] == TAG
    assert "能力值" in frame()
    assert rx.receive(reply, transport=True) == results["heavy"][0]
    assert not rx.sent and "盾牌" in frame()
    assert (g.snapshot(), g.files) == local
    print("Newtype viewer, one automatic reply, no echo or local mutations passed")


def verify_commit(image, results):
    tx = Endpoint(image, ["sdk", "plugin", "magnet-spike", "great-sword-extreme"])
    g = tx.g
    key, definition = next(iter(definitions("extended")["equipment"].items()))
    g.equip_file(key)
    registered = tx.send()
    assert tx.attr == 0x98000000 | definition["model"]["row"] << 1, hex(tx.attr)
    tx.receive(registered, transport=True)
    frame, _ = roster(tx)
    page = frame()
    assert definition["name"] in page and "极之型磁斩锤" in page and not frame(B), page
    tx.receive(results["extra"][1])
    page = frame(slot=1)
    assert "极之型大剑" in page and "狩技 3" in page and "#11" in page, page
    assert not frame(B)

    g.equip_file("iron_hbg")
    tx.dirty.clear()
    bare = tx.send()
    assert tx.attr == 0
    assert bare[NATIVE:] == results["bare"][1][NATIVE:]
    step(g, 0, L, L)
    choose(g, "装备客制", "重弩", "#01")
    focus(g, "内藏弹仓 6发")
    assert "确认" in step(g, A)
    assert tx.send()[NATIVE:] == bare[NATIVE:]
    assert not tx.dirty
    step(g, B)
    assert not tx.dirty and not tx.sent
    assert "已客制" in step(g, A, A)
    assert tx.dirty == [1] and not tx.sent
    assert tx.send(1)[NATIVE:] == results["tuned"][1][NATIVE:]
    step(g, A, A)
    assert tx.dirty == [1, 1] and not tx.sent
    assert tx.send()[NATIVE:] == bare[NATIVE:]
    print(
        "Registered identity, preview, cancellation, magazine-only commit and undo passed"
    )


def inspect(image):
    results, request, classic, small = captures(image)
    for modules in ([], ["sdk"], ["sdk", "plugin"]):
        rx = Endpoint(image, modules)
        for name, (expected, data) in results.items():
            actual = rx.receive(data, transport=True)
            assert actual == expected, (modules, name, expected, actual)
            assert not rx.sent
        assert rx.receive(small) == results["insect"][0]
        rx.receive(classic)
        assert weapon(rx.g, rx.room())[:2] == (7, 27)
        print(
            "GU",
            *modules,
            "broadcast, directed, reliable reassembly, native fallback passed",
        )
    verify_roster(rx, results, classic, request)
    verify_commit(image, results)


if __name__ == "__main__":
    inspect((ROOT / "research/mhgu/main.elf").read_bytes())
