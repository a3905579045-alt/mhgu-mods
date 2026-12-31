"""Replay the two release jewels against GU's rage, stat and reaction functions."""

from pack_source import affixes
from panel_cases import (
    A, B, DOWN, L, RIGHT, X, ZR, choose, focus, install_localized_tables, start_ui, step,
)
from smithy_scene import check_offer
from verify_newtype import FILE, PLAYER, QUEST, Replay, unpack
import world_condition as condition
import world_defense as defense


class Hunt(defense.Hunt):
    grid_hooks = defense.Hunt.grid_hooks | condition.HOOKS
    inline_hooks = defense.Hunt.inline_hooks | grid_hooks
    stats = condition.Hunt.stats
    recalc = condition.Hunt.recalc
    monster = condition.Hunt.monster

    def __init__(self, image, level, **skills):
        head = defense.armor(0)
        gems = ["defiance_3"] * (level // 3) + ["defiance"] * (level % 3)
        head["sockets"] = dict(enumerate(gems, 1))
        head["modifiers"] = affixes([
            {"stat": {"skill": name}, "operations": [{"op": "Add", "value": n}]}
            for name, n in skills.items()
        ])
        order = ["plugin", "sdk"] if level % 2 else ["sdk", "plugin"]
        super().__init__(image, 0, order, head=head)
        if level:
            assert defense.REACTIONS <= self.hooks.keys()
        if not skills:
            unrelated = (defense.DEFENSE - defense.REACTIONS) | defense.INLINE
            assert not unrelated.intersection(self.hooks)
        self.stub(0x29CEC4, lambda *_: 0)
        condition.Hunt.stat_slots(self, self.table)
        self.monsters = self.alloc(10000)
        self.put(0x1851FE0, self.monsters)
        self.byte(4180, 1)
        start_ui(self)
        self.tick(1)
        self.base = self.recalc()


def tiers(image):
    for level in range(1, 6):
        g = Hunt(image, level)
        a = g.actor
        monster, data = g.monster(0)
        g.put(data + 1304, 0)
        g.tick(1)
        assert not g.draw_ui()
        assert g.strike(37) == 80 and g.strike(4) == 2 and g.strike(18) == 21
        # First rage roar, before the hunter clock has sampled the new state.
        g.put(data + 1304, 1)
        assert g.strike(37) is None
        assert not g.draw_ui()
        g.tick(1)
        expected = g.base[-1] + (0, 0, 5, 10, 20, 30)[level]
        assert g.stats()[-1] == expected, (level, g.stats(), g.base)
        assert g.recalc()[:2] == g.base[:2] and g.recalc()[-1] == expected
        assert g.draw_ui() == ["「坚如磐石」发动"], g.draw_ui()
        # The same roaring predicate protects the mounted hunter. Pending HP
        # loss remains visible on every strike, including canceled reactions.
        for kind in range(37, 48):
            immune = kind < 42 or level >= 3
            assert g.run(0x2F1918, a, kind, 1, 1) == int(immune), (level, kind)
        for kind in (38, 41, 4, 5, 18):
            assert g.strike(kind) is None, (level, kind, g.changes)
        for kind, slot in ((42, 80), (47, 15), (6, 17), (19, 22)):
            assert g.strike(kind) == (slot if level < 3 else None), (level, kind, g.changes)
            if level < 3:
                speed = g.dispatch(slot)
                if kind == 19:
                    assert g.number(9512) == 160 / level
                else:
                    assert speed == level, (level, kind, speed)
        assert g.strike(7) == (18, 18, 18, 17, None)[level - 1], (level, g.changes)
        assert g.strike(1) == 0 and g.strike(2) in (4, 25)
        g.tick(180)
        assert not g.draw_ui()
        # Leaving rage and leaving the area must both remove immunity immediately.
        g.put(data + 1304, 0)
        assert g.strike(37) == 80
        g.tick(1)
        assert g.draw_ui() == ["「坚如磐石」效果结束"] and g.stats() == g.base
        g.put(data + 1304, 1)
        g.tick(1)
        g.put(monster + 4180, 2)
        assert g.strike(18) == 21 and g.strike(5) == 16 and g.strike(7) == 18
        g.tick(1)
        assert g.stats() == g.base
        g.run(0x27A858, a)
        assert not g.draw_ui()
        print("Defiance tier", level, "passed")


def combinations(image):
    # Shared activation edge, independent attack, affinity and defense. A
    # second enraged monster does not double the bonuses or post new notices.
    g = Hunt(image, 2, agitator=5, heroics=3, earplugs=4, windproof=4, tremor_resistance=2)
    g.health(30)
    g.tick(1)
    low = g.stats()
    g.monster(0)
    second, _ = g.monster(1)
    g.tick(1)
    assert g.stats()[-1] == low[-1] + 5
    g.health()
    g.tick(1)
    attack, affinity, *_, defense_value = g.stats()
    assert (attack, affinity, defense_value) == (g.base[0] + 20, g.base[1] + 10, g.base[-1] + 5)
    for skill in ("挑战者", "坚如磐石"):
        assert g.draw_ui().count(f"「{skill}」发动") == 1, g.draw_ui()
    for kind, reaction in ((42, 80), (6, 17), (19, 22)):
        assert g.strike(kind) == reaction
        speed = g.dispatch(reaction)
        if kind == 19:
            assert g.number(9512) == 80
        else:
            assert speed == 2
    g.put(g.monsters + 28, 0)
    g.tick(180)
    assert not g.draw_ui() and g.stats()[-1] == defense_value
    g.put(second + 4180, 2)
    g.tick(1)
    assert set(g.draw_ui()) == {"「挑战者」效果结束", "「坚如磐石」效果结束"}
    assert g.stats() == g.base
    assert g.strike(37) is None and g.strike(6) == 17 and g.dispatch(17) == 2

    g = Hunt(image, 1, earplugs=5, windproof=5, tremor_resistance=3)
    g.monster(0)
    assert all(g.strike(kind) is None for kind in (42, 6, 19))
    assert g.strike(7) == 18
    g = Hunt(image, 0, agitator=1)
    assert not defense.DEFENSE.intersection(g.hooks)
    g.monster(0)
    g.tick(1)
    assert g.draw_ui() == ["「挑战者」发动"] and g.stats()[-1] == g.base[-1]
    assert g.strike(37) == 80 and g.strike(5) == 16 and g.strike(18) == 21
    print("Defiance: shared rage, Heroics and strongest resistance passed")


def isolation(image):
    g = Hunt(image, 5)
    # E2F50 itself gives +30 defense at <=40% HP, including zero HP.
    # Compare against GU at the same health, not the healthy baseline.
    g.health(0)
    fainted = g.recalc()[-1]
    assert fainted == g.base[-1] + 30
    g.health()
    _, data = g.monster(0)
    g.tick(1)
    a = g.actor
    for address, other in (
        (g.eq + 1292, 0),
        (a + 5060, g.classic),
        (g.scene + 48, 1),
        (QUEST + 164, 0),
    ):
        old = g.get(address)
        g.put(address, other)
        assert g.strike(42) == 80 and g.strike(7) == 18 and g.strike(19) == 22
        g.put(address, old)
        assert g.strike(42) is None and g.strike(7) is None
    g.health(30)
    assert g.recalc()[-1] == fainted + 30
    g.health(0)
    assert g.run(0x2F2874, a, 7) == 7
    g.tick(1)
    assert g.stats()[-1] == g.recalc()[-1] == fainted
    assert "「坚如磐石」效果结束" in g.draw_ui()
    g.health()
    g.tick(1)
    assert g.stats()[-1] == g.base[-1] + 30
    # An immune roar must not spend item 249. Once calm, let GU consume it.
    used = []
    g.cpu.hook_del(g.traps.pop(0x19C21C))
    g.stub(0x19C21C, lambda _, item, *_args: int(item == 249))
    g.stub(0x19B7FC, lambda _, item, *_args: used.append(item))
    assert g.run(0x2F1918, a, 42, 0, 1) == 1 and not used
    g.put(data + 1304, 0)
    assert g.run(0x2F1918, a, 42, 0, 1) == 1 and used == [249]
    g.put(data + 1304, 1)
    g.run(0x27A858, a)
    assert not g.draw_ui() and g.run(0x2F2874, a, 7) == 7
    print("Defiance: Classic, slot, quest, faint and detach passed")


def workshop(image):
    g = Replay(image, ["plugin", "sdk"], fixtures=False, weapons=False)
    start_ui(g)
    install_localized_tables(g)
    step(g, X, DOWN, A, A)
    rows = g.get(g.get(g.get(0x18583A8) + 28) + 108)
    items = {342: 1, 1197: 2, 1236: 1, 344: 1, 1199: 1, 1201: 1, 1231: 1}
    for index, (item, count) in enumerate(items.items()):
        g.cpu.mem_write(rows + 56 * item + 14, b"\x63")
        g.put(g.chest + 26 + 4 * index, item | count << 16)
    g.put(PLAYER + 36, 6000)
    step(g, L, L)
    choose(g, "生产装饰品", "防御与耐性")
    for name, level, points, money in (("磐石珠", 1, 1, 4800), ("磐石珠Ⅲ", 4, 3, 0)):
        for _ in range(16):
            if name in g.draw_ui():
                break
            step(g, RIGHT)
        focus(g, name)
        check_offer(g, name, right=False, dark=False, jewel_level=level)
        assert {f"坚如磐石 +{points}", f"{level} 级孔"} <= set(g.draw_ui()), g.draw_ui()
        step(g, A, A)
        assert g.get(PLAYER + 36) == money, g.draw_ui()
        check_offer(g, name, right=False, dark=True, jewel_level=level)
    assert all(g.run(0x54FE8C, item) == 0 for item in items)
    g.save()
    assert unpack(g.files[FILE])["decorations"] == {"defiance": 1, "defiance_3": 1}
    step(g, B, B, L, ZR)
    labels = {f"Lv.{n}" for n in range(1, 6)}
    for _ in range(5):
        assert labels <= set(g.draw_ui()), g.draw_ui()
        text = "".join(g.draw_ui())
        if "防御力 +5。" in text:
            assert "减轻大咆哮、大风压和大震动。" in text and "减半" not in text, text
            break
        step(g, RIGHT)
    else:
        raise AssertionError(g.draw_ui())
    print("Defiance: both jewel recipes, GU debits, inventory and Lv2 text passed")


def verify(image):
    stock = defense.Hunt(image, 0, ["sdk"])
    assert not defense.DEFENSE.intersection(stock.hooks)
    assert stock.strike(37) == 80 and stock.strike(7) == 18 and stock.strike(19) == 22
    isolation(image)
    combinations(image)
    tiers(image)
    workshop(image)
