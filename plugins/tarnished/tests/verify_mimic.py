"""Forge two Mimic Tears and follow each copy through the smithy, box and reload."""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "plugins/equipment-newtype/tests"))

from verify_newtype import FILE, PLAYER, PLUGIN, Replay, find_service, unpack
from keyboard_cases import InlineKeyboard
from mouse_cases import Mouse
from pack_source import read_pack
from panel_cases import A, B, X, DOWN, LEFT, RIGHT, L, R, choose, install_localized_tables, start_ui, step
from weapon_cases import mesh_binding

NAME = "仿身泪滴·穿龙棍"
MODEL_GROUP = "tarnished:mimic.model"
NAME_GROUP = "tarnished:mimic.name"


class MimicReplay(Replay):
    def load(self, path, base, host=None):
        if path == PLUGIN:
            # Newtype still forwards pointer events and sets the font for extension callbacks.
            for symbol in (
                "ImGuiIO_AddMousePosEvent",
                "ImGuiIO_AddMouseButtonEvent",
                "igPushFont",
                "igPopFont",
            ):
                host.setdefault(symbol, lambda *_: 0)
        return super().load(path, base, host)


def string_stat(stat, value):
    return [{"stat": stat, "operations": [{"op": "SetString", "value": value}]}]


def named_copy(item, name):
    return dict(item, modifiers={**item["modifiers"], NAME_GROUP: string_stat("name", name)})


def saved_copies(g):
    g.save()
    save = unpack(g.files[FILE])
    assert save["version"] == 2 and len(save["instances"]) == 3
    copies = {i["id"]: i for i in save["instances"] if i["equipment"] == "mimic_tonfa"}
    assert copies.keys() == {2, 3}, copies
    assert all("features" not in i and "tuning" not in i for i in copies.values())
    return copies[2], copies[3]


def check_groups(rows, item, name, infusion):
    assert {"装备客制", f"{name} #{item:02}", "赐名", "质变"} <= set(rows), rows
    assert not {"武器赐名", "确认", "操作未完成", "战灰", "优质", "费用"}.intersection(rows), rows
    # Each group draws its current value immediately after its label.
    assert rows[rows.index("赐名") + 1] == name, rows
    assert rows[rows.index("质变") + 1] == infusion, rows


def check_details(g, item, name, infusion):
    rows = step(g, 0)
    title = NAME if name != NAME else "仿身泪滴"
    summary = f"{title} · {infusion}"
    assert {f"{name} #{item:02}", summary} <= set(rows), rows
    assert "原名" not in rows and "质变" not in rows, rows
    assert summary in step(g, X)
    page = step(g, RIGHT)
    assert {"仿身泪滴", "原名", "质变"} <= set(page), page
    assert page[page.index("原名") + 1] == NAME, page
    assert page[page.index("质变") + 1] == infusion, page
    assert not {"战灰", "专属战技", "出血基础值"}.intersection(page), page
    step(g, B)


def rename(g, keyboard, item, infusion, initial, value):
    before = g.snapshot()
    rows = choose(g, "赐名")
    # Forge may issue the keyboard request during rendering, after GU has polled.
    for _ in range(2):
        if "武器赐名" in rows:
            break
        rows = step(g, 0)
    assert {"武器赐名", f"{initial}▏", "确认", "取消"} <= set(rows), rows
    keyboard.shown(initial)  # Checks GU's actual prefill and 12-unit limit.
    if value is None:
        draft = "月" * 10 + "🌙"
        rows = keyboard.reply(draft, editing=True)
        assert {"武器赐名", f"{draft}▏", "12 / 12"} <= set(rows), rows
    assert g.snapshot() == before

    # reply() runs one neutral frame. Allow one more for GU to consume the
    # extension's response, without a second confirmation.
    keyboard.reply(value)
    rows = step(g, 0)
    check_groups(rows, item, initial if value is None else value, infusion)
    assert (keyboard.state, g.get(keyboard.driver + 11976)) == (1, 3)
    # A successful rename changes only the revision in the public snapshot.
    expected = (*before[:2], before[2] + int(value is not None), *before[3:])
    actual = g.snapshot()
    assert actual == expected, (actual, expected)


def verify_customization(g, keyboard, first, second):
    rows = choose(g, "装备客制", "穿龙棍", "#02")
    check_groups(rows, 2, NAME, "标准")
    assert "厚重" not in rows and "质变 · 厚重" not in rows, rows
    rows = choose(g, "质变")
    assert {"装备客制 · 质变", "厚重", "锋利", "优质"} <= set(rows), rows
    assert "赐名" not in rows and "质变 · 厚重" not in rows, rows
    assert "确认" in choose(g, "厚重")
    step(g, B)
    assert g.snapshot()[-3] == 340
    step(g, A, A)
    assert g.snapshot()[-3] == 390
    check_groups(step(g, B), 2, NAME, "厚重")
    infused, untouched = saved_copies(g)
    assert untouched == second and "weapon_appearance" not in infused
    assert infused["modifiers"].keys() == {MODEL_GROUP, "mimic_infusion"}
    assert infused["modifiers"][MODEL_GROUP] == first["modifiers"][MODEL_GROUP]

    # Restoring the original name must remove only the name modifier.
    rename(g, keyboard, 2, "厚重", NAME, "月隐")
    rename(g, keyboard, 2, "厚重", "月隐", NAME)
    assert saved_copies(g) == (infused, second)

    # Leave the group, weapon list and category. Neither the equipped weapon's
    # action menu nor an individual box item should expose a direct rename.
    actions = step(g, B, B, B, R, R, RIGHT)
    assert {"风格与狩技", "武器外观"} <= set(actions) and "赐名" not in actions, actions
    menu = step(g, B, R, A)
    assert {f"{NAME} #02", "装备客制"} <= set(menu) and "赐名" not in menu, menu
    check_groups(choose(g, "装备客制"), 2, NAME, "厚重")
    rename(g, keyboard, 2, "厚重", NAME, "月隐")
    named = named_copy(infused, "月隐")

    # Equipped #02 sorts first, followed by trial #01 and spare #03.
    trial = step(g, B, B, RIGHT, A)
    assert "穿戴" in trial and "赐名" not in trial, trial
    menu = step(g, B, RIGHT, A)
    assert {f"{NAME} #03", "穿戴", "装备客制"} <= set(menu) and "赐名" not in menu, menu
    check_groups(choose(g, "装备客制"), 3, NAME, "标准")
    rename(g, keyboard, 3, "标准", NAME, None)
    assert saved_copies(g) == (named, second)

    rename(g, keyboard, 3, "标准", NAME, "星见")
    rename(g, keyboard, 3, "标准", "星见", None)
    assert saved_copies(g) == (named, named_copy(second, "星见"))
    rename(g, keyboard, 3, "标准", "星见", "流星")
    rename(g, keyboard, 3, "标准", "流星", NAME)
    assert saved_copies(g) == (named, second)
    return named


def verify(image, order):
    g = MimicReplay(image, order, fixtures=False, weapons=False, mouse=Mouse())
    start_ui(g)
    install_localized_tables(g)
    keyboard = InlineKeyboard(g)
    # A different owned Tonfa supplies the manual skin. Identical copies cannot.
    trials = read_pack(ROOT / "plugins/tonfa/newtype.yaml")["definitions"]["equipment"]
    g.equip_file("tonfa_trial_1")
    recipes = read_pack(Path(__file__).resolve().parents[1] / "newtype.yaml")["definitions"]["recipes"]
    cost = recipes["derive_er_40002_8"]["cost"]
    price, materials = cost["money"], cost["materials"]
    records = g.get(g.get(g.get(0x18583A8) + 28) + 108)
    g.put(PLAYER + 36, 2 * price)
    for index, (item, count) in enumerate(materials.items()):
        g.cpu.mem_write(records + 56 * item + 14, b"\x63")
        g.put(g.chest + 26 + index * 4, item | (2 * count) << 16)

    def stock():
        return {item: g.run(0x54FE8C, item) for item in materials}

    # Sample the wallet at the draw itself and select opposite ends of the model list.
    draws = []

    def roll(*_):
        draws.append(g.get(PLAYER + 36))
        return 0 if len(draws) == 1 else 0xFFFF

    g.stub(0x27C8F8, roll)
    step(g, 0, L, L)
    choose(g, "生产武器", "穿龙棍")
    rows = step(g, DOWN)
    assert {NAME, "340"} <= set(rows), rows
    assert {"确认", f"{price} z"} <= set(step(g, A))
    step(g, B)
    assert not draws and g.get(PLAYER + 36) == 2 * price
    assert "确认" in step(g, A)
    g.put(PLAYER + 36, price - 1)  # Invalidate an already quoted purchase.
    assert "金钱或素材不足" in step(g, A)
    assert not draws and g.get(PLAYER + 36) == price - 1
    assert stock() == {item: 2 * count for item, count in materials.items()}

    g.put(PLAYER + 36, 2 * price)
    assert {"是否立即穿戴？", f"{NAME} #02"} <= set(step(g, B, A, A))
    assert draws == [price] and stock() == materials
    step(g, LEFT, A)
    assert g.snapshot()[-3] == 340
    assert {"是否立即穿戴？", f"{NAME} #03"} <= set(step(g, A, A))
    assert draws == [price, 0] and not any(stock().values())
    step(g, B, B, B)  # Leave #03 in the box.
    first, second = saved_copies(g)
    # Several trial upgrades share the same mesh. Check the actual rolled key.
    key = first["modifiers"][MODEL_GROUP][0]["operations"][0]["value"]
    assert trials[key]["model"]["row"] == 4353, key
    assert first["modifiers"] == {MODEL_GROUP: string_stat("model", key)}
    assert second["modifiers"] == {MODEL_GROUP: string_stat("model", "mimic_tonfa")}
    assert "weapon_appearance" not in first and "weapon_appearance" not in second

    named = verify_customization(g, keyboard, first, second)

    # Observe GU's mesh bindings independently of the appearance menu labels.
    g.select()
    check_details(g, 2, "月隐", "厚重")
    assert g.snapshot()[-3] == 390
    check_model = mesh_binding(g, find_service(g, b"mhgu::WeaponRegistryV9", b"WPN9"))
    check_model(4353)
    step(g, RIGHT)
    rows = choose(g, "武器外观")
    assert "显示本体" in rows and NAME not in rows, rows
    step(g, B, B, A)
    assert f"{NAME} #03" in choose(g, "#03") and g.snapshot()[-3] == 340
    check_model(4354)

    # A manual override survives reload without replacing the rolled model.
    step(g, RIGHT)
    choose(g, "武器外观", trials["tonfa_trial_1"]["name"])
    check_model(4353)
    assert saved_copies(g) == (named, dict(second, weapon_appearance="tonfa_trial_1"))
    g.select()
    check_details(g, 3, NAME, "标准")
    assert g.snapshot()[-3] == 340
    check_model(4353)
    step(g, RIGHT)
    choose(g, "武器外观", "显示本体")
    check_model(4354)
    assert saved_copies(g) == (named, second)
    assert draws == [price, 0] and g.get(PLAYER + 36) == 0
    print("Tonfa: paid rolls, grouped infusion and GU naming, v2 reload and manual skins passed")


if __name__ == "__main__":
    image = (ROOT / "research/mhgu/main.elf").read_bytes()
    for order in (["sdk", "plugin", "tonfa", "tarnished"], ["sdk", "tonfa", "tarnished", "plugin"]):
        verify(image, order)
