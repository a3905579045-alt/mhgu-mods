"""Read skill and series cards from local, fitting and remote Newtype draw lists."""

from pack_source import affixes
from inspect_room_profile import ROOT, Endpoint, roster
from panel_cases import DOWN, RIGHT, ZL, ZR, A, B, step
from world_series import SLOTS, armor


def verify(image):
    options = {"fixtures": False, "weapons": False, "before_select": armor()}
    tx = Endpoint(image, ["sdk", "plugin"], **options)
    rx = Endpoint(image, ["plugin", "sdk"], **options)
    frame, _ = roster(rx)
    assert not frame()
    g = tx.g

    def wear(row, count, level=0):
        # Leave the other pieces in the box so a trial can cross a threshold
        # without changing the skill points on the helmet.
        pieces = [
            {"id": i + 2, "equipment": f"a{row}_{i}", "armor_level": 1}
            for i in range(5)
        ]
        if row == 635:
            pieces[0]["modifiers"] = affixes([
                {
                    "stat": {"skill": "latent_power"},
                    "operations": [{"op": "Add", "value": level}],
                }
            ])
        g.equip_file(
            "bherna_great_sword", extra=pieces, armor=zip(SLOTS, range(2, count + 2))
        )
        g.open_menu()
        rx.receive(tx.send(), transport=True)

    def card(lines, level, effect, trigger):
        # The focused ordinary card follows its unchanged level badge.
        start = lines.index(f"Lv.{level}/5") + 1
        text = "".join(lines[start : start + 4])
        assert effect in text and trigger in text, lines

    for row, count, level, effect, trigger, preview in [
        (
            1074,
            2,
            2,
            "体力不超过 35%",
            "攻击力 +5%，防御力 +50",
            ("体力不超过 45%", "防御力 +50"),
        ),
        (1074, 3, 2, "体力不超过 45%", "攻击力 +5%，防御力 +50", None),
        (635, 2, 1, "会心率 +10%", "耗耐 −30%", ("会心率 +30%", "耗耐 180 点")),
        (635, 3, 4, "会心率 +40%", "耗耐 180 点", None),
        (635, 4, 3, "会心率 +30%", "耗耐 180 点", ("会心率 +50%", "耗耐 120 点")),
        (635, 5, 3, "会心率 +50%", "耗耐 120 点", None),
    ]:
        wear(row, count, level)
        card(step(g, 0), level, effect, trigger)
        card(frame(), level, effect, trigger)
        assert f"a{row}_0 +{level}" in step(g, ZR, A)
        step(g, A, ZL)
        if preview:
            before = g.snapshot()
            lines = step(g, *([DOWN] * (count + 1)), RIGHT, ZR, DOWN)
            card(lines, level, *preview)
            card(step(g, ZL, B), level, effect, trigger)
            assert g.snapshot() == before
        step(g, B)
    for count in (2, 3, 4, 5):
        wear(1066, count)
        local = step(g, 0)
        for lines in (local, frame()):
            assert ("黄金织甲" in lines) == (count in (3, 4)), lines
            assert ("墟城" in lines) == (count == 5), lines
            if count in (3, 4):
                assert "最低为 10。免疫防御力下降" in "".join(lines), lines
            if count == 5:
                assert "保留黄金织甲" in "".join(lines), lines
        if count in (2, 4):
            before = g.snapshot()
            lines = step(g, *([DOWN] * (count + 1)), RIGHT)
            expected = "黄金织甲" if count == 2 else "墟城"
            assert expected in lines, lines
            assert expected not in step(g, B)
            assert g.snapshot() == before
        step(g, B)
    print(
        "Series-aware skill cards, unchanged contributions and cancelled fittings passed"
    )


if __name__ == "__main__":
    verify((ROOT / "research/mhgu/main.elf").read_bytes())
