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
    install_localized_tables,
    start_ui,
    step,
)
from weapon_cases import tuning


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

    # One stored copy has a scope and jewel. Deriving it must leave the
    # other copy, the actor's active weapon and the next free ID alone.
    g.equip_file(
        "iron_lbg",
        extra=[
            dict(
                id=2,
                equipment="iron_lbg",
                tuning=tuning("scope_1"),
                sockets={"1": "eye"},
            )
        ],
    )
    initial = g.snapshot()[3:]
    step(g, 0, L, L)
    choose(g, "生产武器", "轻弩")
    ls = step(g, RIGHT)
    assert "直接生产" in ls and "480 z" in ls and "70 / 3" in ls, ls
    assert any("铁制轻弩 #01" in r for r in step(g, ZR))
    other = step(g, ZR)
    assert any("铁制轻弩 #02" in r for r in other) and "300 z" in other, other
    assert "退还 1 颗装饰品" in other
    shot("source")
    assert "完整能力值" in step(g, X)
    assert step(g, B) == other
    assert any("派生 #02" in r for r in step(g, A))
    assert step(g, B) == other and stock() == (5000, 70, 10)
    assert "是否立即穿戴？" not in step(g, A, A)
    after = saved()
    a, b = after["instances"]
    assert a["equipment"] == "iron_lbg" and b["equipment"] == "rathalos_lbg"
    assert b["id"] == 2 and "level" not in b and "armor_level" not in b and after["next_id"] == 3
    assert not b.get("sockets") and after["decorations"] == {"eye": 1}
    assert b["tuning"] == tuning("scope_1") and g.snapshot()[3:] == initial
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
    g.equip_file("accel_axe_4609_ii", tuning=tuning("axe_cost_80"))
    rows = step(g, 0, L, L, A, LEFT, DOWN, DOWN, A)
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
    assert "level" not in weapon and "armor_level" not in weapon and weapon["tuning"] == tuning("axe_cost_80")
    assert g.snapshot()[-3] == 170 and stock() == (4120, 65, 9)
    # Same-group and cross-group links both use the tree's paid derive action.
    offer = step(g, RIGHT)
    assert "豪火爆速斧Ⅱ" in offer and "200 z" in offer and "派生" in offer, offer
    assert any("派生 #01" in line for line in step(g, A))
    assert step(g, B) == offer and stock() == (4120, 65, 9)
    step(g, A, A)
    assert g.snapshot()[-3] == 230 and stock() == (3920, 65, 8)
    upgraded = saved()["instances"]
    assert upgraded[0]["equipment"] == "accel_axe_4610_ii"
    assert upgraded[0]["tuning"] == tuning("axe_cost_80")
    assert "level" not in upgraded[0] and "armor_level" not in upgraded[0]
    locked = g.draw_ui()
    assert "A" not in locked and step(g, A) == locked
    assert stock() == (3920, 65, 8)

    # Scroll beyond column seven. Browsing a locked, unaffordable route
    # still shows its stats and required materials, without a pending debit.
    step(g, B, B)
    choose(g, "生产武器", "穿龙棍")
    lines = step(g, *([RIGHT] * 7))
    assert "武器树 · 穿龙棍" in lines and "试作型穿龙棍Ⅷ" in lines, lines
    assert "需要  试作型穿龙棍Ⅶ" in lines and "A" not in lines, lines
    assert step(g, A) == lines
    shot("scroll")
    step(g, *([LEFT] * 7), DOWN)
    costly = g.draw_ui()
    assert "750000 z" in costly and "280" in costly and "直接生产" in costly, costly
    assert "完整能力值" in step(g, X)
    assert step(g, B) == costly
    assert "操作未完成" in step(g, A)
    assert stock() == (3920, 65, 8)
    assert saved()["instances"] == upgraded
    print(
        "Newtype weapon trees: fork navigation, ZL/ZR copy, cancel, refund, tuning, direct production, same-group derivation and locked nodes passed"
    )
