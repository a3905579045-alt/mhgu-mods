"""Check private equipment alongside high IDs, simulated slots and weapon plugins."""

import argparse
import json

from verify_newtype import (
    A, B, DOWN, FILE, L, PLAYER, RIGHT, ROOT, SDK_FILE, X, Replay, choose, enter_quest,
    focus, start_ui, step, unpack,
)
from verify_hunter_party import Party, vts
from verify_style import api_for, character_save
from verify_weapon_ids import HOOKS, entry

WEAPON = 60000
BASE = 0x13F03C


class Mixed(Replay):
    grid_hooks = Replay.grid_hooks.union(HOOKS)
    inline_hooks = Replay.inline_hooks.union(HOOKS)

    def setup_resources(self):
        super().setup_resources()
        path = "app:/nativeNX/table/equipment/weapon/w00.json"
        self.romfs[path] = json.dumps(
            dict(weapon=0, equipments=[entry(WEAPON, 223)])
        ).encode()

    def hook(self, ret, addr, detour, saved):
        if addr == BASE:
            assert addr not in self.hooks, "duplicate weapon base hook"
        return super().hook(ret, addr, detour, saved)


def verify(image):
    for order in (["sdk", "plugin"], ["plugin", "sdk"]):
        save = character_save({}, equipment=WEAPON, upgrade=1)
        g = Mixed(image, order, {SDK_FILE: save}, fixtures=False)
        start_ui(g)
        record = g.classic + 24
        row = g.run(BASE, g.tables, record)
        assert row and g.half(row + 4) == WEAPON, g.logs[-6:]
        assert g.run(0xDB7E0, record) == 230
        original = bytes(g.cpu.mem_read(record, 44 * 7))
        g.check([X, DOWN, A, A], "更换装备")
        private = g.get(g.actor + 5060) + 24
        assert private != record
        assert g.run(BASE, g.tables, private) not in (0, row)
        assert g.run(0xDB7E0, private) == 60
        assert g.run(BASE, g.tables, record) == row
        assert g.run(0xDB7E0, record) == 230
        g.check([L], "切换装备系统")
        choose(g, "Classic")
        assert not step(g, A)
        assert g.get(g.actor + 5060) == g.classic
        assert bytes(g.cpu.mem_read(record, 44 * 7)) == original
        assert g.run(BASE, g.tables, record) == row
        assert g.run(0xDB7E0, record) == 230
        assert g.files[SDK_FILE] == save
        print("One hook, Classic Lv.2 and private starter both preserved:", order)


def verify_party(image):
    g = Replay(image, ["sdk", "plugin"], fixtures=False)
    start_ui(g)
    g.check([X, DOWN, A, A], "更换装备")
    g.press(B)
    private = enter_quest(g)
    classic = g.classic
    assert g.half(private + 30) == 1 and g.half(classic + 30) == 27
    original = bytes(g.cpu.mem_read(classic + 24, 44 * 7))
    # The regular equipment fixture skips the quest actor vtable and DTI.
    g.put(g.actor, vts[0])
    g.put(g.run(g.get(vts[0] + 20)) + 16, 0x1886BB8)
    party = Party(g)
    dest = g.manager + 1500 + 1376
    g.run(0x26E354, dest)
    g.stub(0x22D8B4, lambda *_: 0)
    ticket = party.copy(1, g.actor)
    assert ticket and g.run(party.equipment, 1) == dest
    assert g.half(dest + 30) == 27
    assert g.get(dest + 1292) == 0
    assert g.run(party.cancel, ticket)
    assert not g.run(party.equipment, 1)
    assert g.get(g.actor + 5060) == private and g.half(private + 30) == 1
    assert bytes(g.cpu.mem_read(classic + 24, 44 * 7)) == original
    print("Simulated slot copies Classic, leaves active private equipment intact")


def verify_tarnished(image):
    # A real independent weapon with a V3 payload must survive a complete
    # switch, including a save while its Classic box is inactive.
    payload = json.loads(character_save({}, equipment=40000, upgrade=1))
    payload["version"] = 3
    payload["data"]["equipment_box"]["instances"]["1"]["parameters"] = {"custom": [1]}
    g = Replay(
        image, ["sdk", "plugin", "tarnished"],
        {SDK_FILE: json.dumps(payload).encode()}, fixtures=False,
    )
    start_ui(g)
    api = api_for(g, b"mhgu::WeaponCustomizationV2", b"WCM2")
    read_actor, read_instance = g.get(api + 4), g.get(api + 8)
    buf = g.alloc(8)

    def check_classic():
        assert g.run(read_actor, g.actor, buf)
        assert bytes(g.cpu.mem_read(buf, 8)) == bytes([1]) + bytes(7)
        assert g.run(0xDB7E0, g.classic + 24) == 115

    check_classic()
    g.check([X, DOWN, A, A], "更换装备")
    assert not g.run(read_actor, g.actor, buf)
    assert g.run(read_instance, 1, buf) and g.get(buf) == 1
    g.save()
    box = json.loads(g.files[SDK_FILE])["data"]["equipment_box"]
    assert box["instances"]["1"]["parameters"] == {"custom": [1]}
    assert box["equipped"] == 1
    g.check([L], "切换装备系统")
    choose(g, "Classic")
    assert not step(g, A)
    check_classic()
    print("Tarnished: V3 skill retained across private switch, save and return")


def verify_trials(image):
    """Forge each shipped trial with its plugin alone and show it to a Classic peer."""
    from inspect_room_profile import Endpoint, roster
    from pack_source import read_pack
    from panel_cases import LEFT, install_localized_tables

    rx = Endpoint(image, ["tonfa", "magnet-spike", "sdk", "plugin"], fixtures=False, weapons=False)
    frame, _ = roster(rx)
    for slug, label, row in (("tonfa", "穿龙棍", 4353), ("magnet-spike", "磁斩锤", 4097)):
        folder = ROOT / "plugins" / slug
        weapons = json.loads((folder / "equipment.json").read_bytes())["equipments"]
        levels = next(w["levels"] for w in weapons if w["id"] == row)
        pack = read_pack(folder / "newtype.yaml")["definitions"]
        nodes = sorted(pack["equipment"].items(), key=lambda pair: pair[1]["model"].get("variant", 0))
        costs = {}
        for recipe in pack["recipes"].values():
            product = recipe["product"]
            costs[product.get("equipment") or product["into"]] = recipe["cost"]
        assert len(nodes) == len(costs) == len(levels) == 8

        tx = Endpoint(image, ["sdk", "plugin", slug], fixtures=False, weapons=False)
        g = tx.g
        install_localized_tables(g)
        g.equip_file("bherna_great_sword")
        records = g.get(g.get(g.get(0x18583A8) + 28) + 108)
        balance = sum(cost["money"] for cost in costs.values())
        g.put(PLAYER + 36, balance)
        step(g, 0, L, L)
        for i, ((key, node), level) in enumerate(zip(nodes, levels)):
            cost = costs[key]
            assert node["model"]["row"] == row
            assert len(node["stats"].get("sockets", {})) == level["slots"]
            assert node["features"]["melee:sharpness"]["curve"] == level["sharpness_type"]
            for j, (item, qty) in enumerate(cost["materials"].items()):
                g.cpu.mem_write(records + 56 * item + 14, b"\x63")
                g.put(g.chest + 26 + j * 4, item | qty << 16)
            if i < 2:
                rows = choose(g, "生产武器", label)
                assert not any("仿身泪滴" in text for text in rows), rows
            if i:
                rows = step(g, RIGHT)
            assert node["name"] in rows and str(level["attack"]) in rows, rows
            step(g, A, A)
            balance -= cost["money"]
            assert g.get(PLAYER + 36) == balance
            assert all(not g.run(0x54FE8C, item) for item in cost["materials"])
            if not i:
                step(g, LEFT, A, B, B)  # Equip immediately and reopen the tree.
            record = g.get(g.actor + 5060) + 24
            assert g.run(0xDB7E0, record) == g.snapshot()[-3] == level["attack"]
            assert g.run(0xDB900, record) == level["sharpness_level"]
            rx.receive(tx.send(), transport=True)
            assert rx.g.run(0xDB028, rx.room() + 24) == i + 1
            assert rx.g.run(0xDB7E0, rx.room() + 24) == level["attack"]
        g.save()
        saved = unpack(g.files[FILE])
        assert saved["version"] == 2 and saved["next_id"] == 3
        assert saved["instances"][1] == dict(id=2, equipment=key)
        g.select()
        assert g.snapshot()[-3] == level["attack"] and rx.g.snapshot()[1] == 0
        assert node["name"] in frame()
        assert {"Lv.4", "Lv.2", "Lv.1"} <= set(frame(LEFT))
        print(label, "direct forge, seven derivations, costs, Classic peer and v2 reload passed")


def verify_load_orders(image, tarnished):
    from panel_cases import UP, ZL, ZR
    from verify_weapon_styles import CASES

    content = [name + "-extreme" for name, *_ in CASES]
    content.extend(["magnet-spike", "accel-axe", "tonfa"])
    if tarnished:
        content.append("tarnished")
    filenames = {"sdk": "mhgu-sdk", "plugin": "equipment_newtype"}
    by_name = sorted(
        [*filenames, *content],
        key=lambda name: filenames.get(name, name.replace("-", "_")),
    )
    for order in (by_name, ["sdk", *content, "plugin"], ["plugin", *content, "sdk"]):
        g = Replay(image, order, fixtures=False)
        start_ui(g)
        g.check([X, DOWN, A, A], "更换装备")
        initial = g.snapshot()[3:]
        assert initial == (1, 2, 3, 4, 5, 6, 0, 60, 10, 0)
        step(g, L, L)
        categories = set(choose(g, "生产武器"))
        categories.update(step(g, RIGHT))
        categories.update(step(g, RIGHT))
        assert {
            "大剑", "太刀", "片手剑", "双剑", "大锤", "狩猎笛", "长枪",
            "铳枪", "斩斧", "盾斧", "操虫棍", "轻弩", "重弩", "弓",
            "磁斩锤", "穿龙棍",
        } <= categories, categories
        assert "爆速斧" not in categories
        # GU and registered kinds 16/17 must each list their own Mimic Tear.
        trials = {"磁斩锤": "试作型磁斩锤－αⅠ", "穿龙棍": "试作型穿龙棍Ⅰ"}
        for kind in ("铳枪", "弓", *trials):
            focus(g, kind)
            offers = step(g, ZR, UP)  # Wrap to the last page of direct recipes.
            mimics = [t for t in offers if t.startswith("仿身泪滴")]
            assert mimics == ([f"仿身泪滴·{kind}"] if tarnished else []), (kind, offers)
            if kind in trials:
                assert trials[kind] in offers and not any("死兆" in t or "幻影神威" in t for t in offers), offers
            step(g, ZL)
        assert ("褪色者" in categories) == tarnished
        if tarnished:
            focus(g, "褪色者")
            offers = g.draw_ui()
            assert {"碎星大剑Ⅰ", "遗迹大剑Ⅰ", "尸山血海Ⅰ"} <= set(offers)
            assert not any("仿身泪滴" in t for t in offers), offers
        step(g, B)
        tuning = set(choose(g, "装备客制"))
        assert {"操虫棍", "轻弩", "重弩"} <= tuning
        assert tuning.isdisjoint({"磁斩锤", "穿龙棍", "爆速斧"})
        step(g, B, B)
        g.save()
        saved = unpack(g.files[FILE])
        assert len(saved["instances"]) == 19 and not saved["decorations"]
        g.select()
        assert g.snapshot()[3:] == initial
        assert not [msg for _, msg in g.logs if "registration failed" in msg.lower()], g.logs
        print(f"{len(order)} NROs, Classic plugins, Bherna and G-rank smithy:", order)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tarnished", action="store_true")
    parser.add_argument("--all-weapons", action="store_true")
    args = parser.parse_args()
    image = (ROOT / "research/mhgu/main.elf").read_bytes()
    verify(image)
    verify_party(image)
    if args.tarnished:
        verify_tarnished(image)
    if args.all_weapons:
        verify_trials(image)
        verify_load_orders(image, args.tarnished)
