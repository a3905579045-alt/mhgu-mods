"""Use the release controller and GU wallet, including duplicate weapon IDs."""

from panel_cases import (
    A,
    B,
    DOWN,
    L,
    LEFT,
    RIGHT,
    UP,
    X,
    ZL,
    ZR,
    choose,
    focus,
    install_localized_tables,
    start_ui,
    step,
)
from pack_source import tuning
from smithy_scene import GOLD, check_icon, check_offer


def verify_tree(image, replay, player, file, unpack, capture=None):
    g = replay(image, ["sdk", "plugin", "magnet-spike", "tonfa", "accel-axe"])
    install_localized_tables(g)
    start_ui(g)

    def shot(name):
        # A short tree and a scrolled one keep the same frame as a full fork.
        rectangles = [r[2:6] for r in g.ui.commands if r[0] == "rect"]
        assert (24, 74, 789, 570) in rectangles and (845, 74, 411, 570) in rectangles
        if capture:
            capture("weapon-tree-" + name, g.ui.commands)

    def stock():
        return g.get(player + 36), g.half(g.chest + 32), g.half(g.chest + 36)

    def saved():
        g.save()
        return unpack(g.files[file])

    # The target has neither the pellet slot nor the jewel socket. The
    # scope and regular rapid-fire tuning are still valid on the new node.
    kept = tuning("scope_1", "rapid_2")
    original = tuning("scope_1", "rapid_2", "gun_enable_1")
    g.equip_file(
        "iron_lbg",
        modifiers=tuning("light_barrel_1"),
        extra=[
            dict(
                id=2,
                equipment="iron_lbg",
                modifiers=original,
                sockets={"1": "eye"},
            )
        ],
    )
    initial = g.snapshot()[3:]
    step(g, 0, L, L)
    choose(g, "生产武器")
    focus(g, "轻弩")
    # The list quotes direct production (480 z). Either iron copy can
    # still fund a derivation at 300 z, even with the direct route selected.
    g.put(player + 36, 300)
    step(g, ZR, DOWN)
    check_offer(g, "火龙轻弩", right=True, dark=True)
    ls = step(g, A)
    assert "直接生产" in ls and "480 z" in ls and "70 / 3" in ls, ls
    check_icon(g, 344, 235, 42, dark=False)
    g.put(player + 36, 299)
    first = step(g, ZR)
    assert any("铁制轻弩 #01" in r for r in first)
    check_icon(g, 344, 235, 42, dark=True)
    assert "自动撤销" not in " ".join(first)
    g.put(player + 36, 5000)
    other = step(g, ZR)
    check_icon(g, 344, 235, 42, dark=False)
    assert any("铁制轻弩 #02" in r for r in other) and "300 z" in other, other
    note = "自动撤销 1 组客制  退还 1 颗装饰品"
    assert note in other, other
    shot("source")
    assert "攻击状态" in step(g, X)
    assert step(g, B) == other
    confirm = step(g, A)
    assert any("派生 #02" in r for r in confirm) and confirm.count(note) == 2, confirm
    shot("confirm")
    assert step(g, B) == other and stock() == (5000, 70, 10)
    cancelled = saved()
    assert cancelled["instances"][1]["modifiers"] == original
    assert cancelled["instances"][1]["sockets"] == {"1": "eye"}
    assert not cancelled["decorations"]
    assert "是否立即穿戴？" not in step(g, A, A)
    after = saved()
    a, b = after["instances"]
    assert a["equipment"] == "iron_lbg" and b["equipment"] == "rathalos_lbg"
    assert b["id"] == 2 and "level" not in b and "armor_level" not in b and after["next_id"] == 3
    assert not b.get("sockets") and after["decorations"] == {"eye": 1}
    assert b["modifiers"] == kept and g.snapshot()[3:] == initial
    assert a == cancelled["instances"][0], (a, cancelled["instances"][0])
    assert stock() == (4700, 68, 10)
    assert "直接生产" in step(g, ZR, ZL)
    offer = step(g, A, A)
    assert "是否立即穿戴？" in offer and "火龙轻弩 #03" in offer, offer
    assert g.snapshot()[3] == 1
    shot("wear")
    assert "是否立即穿戴？" not in step(g, LEFT, A)
    assert g.snapshot()[3] == 3 and saved()["equipped"]["weapon"] == 3
    assert saved()["instances"][-1]["id"] == 3 and stock() == (4220, 65, 10)

    # Actual fork. The first vertical move lands on a short, deeper row;
    # the next one still targets the beginning of the intended branch.
    g.equip_file("accel_axe_4609_ii", modifiers=tuning("axe_cost_80"))
    step(g, 0, L, L)
    rows = choose(g, "生产武器", "爆速斧")
    assert "武器树 · 爆速斧" in rows, rows
    assert "直接生产" in step(g, RIGHT, DOWN, DOWN)
    ls = step(g, ZR)
    assert "豪火爆速斧Ⅰ" in ls and "170" in ls and "100 z" in ls, ls
    assert any("试作型爆速斧Ⅱ #01" in r for r in ls), ls
    shot("fork")
    assert "140" in step(g, LEFT)
    assert step(g, DOWN, DOWN, ZR) == ls
    assert "派生 #01" in " ".join(step(g, A))
    assert stock() == (4220, 65, 10)
    step(g, A)
    new = saved()
    weapon = new["instances"][0]
    assert new["equipped"]["weapon"] == 1 and weapon["equipment"] == "accel_axe_4610"
    assert "level" not in weapon and "armor_level" not in weapon and weapon["modifiers"] == tuning("axe_cost_80")
    assert g.snapshot()[-3] == 170 and stock() == (4120, 65, 9)
    # Same-group and cross-group links both use the tree's paid derive action.
    offer = step(g, RIGHT)
    assert "豪火爆速斧Ⅱ" in offer and "200 z" in offer and "派生" in offer, offer
    check_icon(g, 502, 318, 42, dark=False)
    assert any("派生 #01" in line for line in step(g, A))
    assert step(g, B) == offer and stock() == (4120, 65, 9)
    step(g, A, A)
    assert g.snapshot()[-3] == 230 and stock() == (3920, 65, 8)
    upgraded = saved()["instances"]
    assert upgraded[0]["equipment"] == "accel_axe_4610_ii"
    assert upgraded[0]["modifiers"] == tuning("axe_cost_80")
    assert "level" not in upgraded[0] and "armor_level" not in upgraded[0]
    locked = g.draw_ui()
    # Upgrading consumed the only prerequisite, even though II is equipped.
    check_icon(g, 502, 318, 42, dark=True, marker=GOLD)
    assert "A" not in locked and step(g, A) == locked
    assert stock() == (3920, 65, 8)

    # Scroll beyond column seven. Browsing a locked, unaffordable route
    # still shows its stats and required materials, without a pending debit.
    step(g, B, B)
    choose(g, "生产武器", "穿龙棍")
    lines = step(g, *([RIGHT] * 7))
    assert "武器树 · 穿龙棍" in lines and "试作型穿龙棍Ⅷ" in lines, lines
    assert "需要  试作型穿龙棍Ⅶ" in lines and "A" not in lines, lines
    check_icon(g, 739, 152, 42, dark=True)
    assert step(g, A) == lines
    shot("scroll")
    step(g, *([LEFT] * 7), DOWN)
    costly = g.draw_ui()
    assert "750000 z" in costly and "280" in costly and "直接生产" in costly, costly
    assert "攻击状态" in step(g, X)
    assert step(g, B) == costly
    assert "操作未完成" in step(g, A)
    assert stock() == (3920, 65, 8)
    assert saved()["instances"] == upgraded
    print(
        "Newtype weapon trees: fork navigation, ZL/ZR copy, cancel, jewel refund, automatic tuning removal, direct production, same-group derivation and locked nodes passed"
    )
