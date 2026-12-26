"""Exercise the GU weapon readers with the release SDK and Newtype NROs."""

import json
import struct
from pathlib import Path

import yaml

from verify_equipment_registry import find_service
from panel_cases import A, B, X, Y, L, R, DOWN, RIGHT, ZL, ZR, choose, focus, start_ui, step

CONTENT = Path(__file__).resolve().parents[1] / "content"


def definitions(name):
    if name == "extended":
        result = {"equipment": {}, "recipes": {}, "groups": {}}
        for slug in ["magnet-spike", "tonfa", "accel-axe"]:
            source = CONTENT.parents[1] / slug / "newtype.yaml"
            pack = yaml.safe_load(source.read_bytes())["definitions"]
            for field in result:
                result[field].update(pack[field])
        return result
    return yaml.safe_load((CONTENT / f"{name}.yaml").read_bytes())["definitions"]


def tuning(*keys):
    source = {**definitions("weapons")["recipes"], **definitions("extended")["recipes"]}
    products = [source[k]["product"] for k in keys]
    return {p["group"]: p["modifiers"] for p in products}


def record(g, eq):
    base = g.run(0x13F03C, g.tables, eq + 24)
    level = g.run(0x127070, base, 0)
    assert base and level
    return base, level


def verify_weapons(g):
    assert not g.logs, g.logs[-5:]
    classic = bytes(g.cpu.mem_read(g.classic + 24, 308))
    mesh = []
    g.stub(0x2899FC, lambda actor, slot, model, *_: mesh.append((slot, model)))
    # These deliberately poisonous retail records would grant a deviant bonus
    # and chaotic affinity if the real private row were skipped.
    assert g.run(0xDBB98, g.classic + 24) == 1 and g.run(0xDE1C0, g.classic + 24) == 1
    for kind, key in [
        (7, "starter_blade"),
        (8, "iron_sns"),
        (9, "iron_hammer"),
        (10, "iron_lance"),
        (11, "iron_hbg"),
        (13, "iron_lbg"),
        (14, "iron_ls"),
        (15, "iron_sa"),
        (16, "iron_gl"),
        (17, "iron_bow"),
        (18, "iron_db"),
        (19, "iron_hh"),
        (20, "iron_ig"),
        (21, "iron_cb"),
    ]:
        look = {7: "rathalos_great_sword", 13: "rathalos_lbg"}.get(
            kind, key.replace("iron_", "steel_")
        )
        eq = g.equip_file(key, look=look)
        stats = eq + 4
        rec = eq + 24
        base, level = record(g, eq)
        native = g.run(0x13C208, g.tables, kind, 1)
        assert g.half(rec + 4) == kind and g.half(rec + 6) == 1 and native != base
        assert g.half(native + 8) == (kind - 7) * 100 + 1
        skin = {7: 27, 13: 36}.get(kind, 2)
        mesh.clear()
        assert g.run(0x287454, g.actor, rec)
        assert mesh[0] == (7, (kind - 7) * 100 + skin), (key, mesh)
        assert g.get(stats + 328) == kind - 7
        assert (
            g.run(0xDB7E0, rec)
            == g.half(stats + 332)
            == g.half(stats + 826)
            == (60 if kind == 7 else 120)
        )
        assert g.run(0xDB88C, rec) == 0
        assert g.run(0xDBB98, rec) == g.run(0xDE16C, rec) == g.run(0xDE1C0, rec) == 0
        assert not g.skill(eq, 30)
        if kind not in (11, 13, 17):
            expected = 0 if kind == 7 else 4
            assert (
                g.half(stats + 336)
                == g.run(0xDB900, rec)
                == g.half(stats + 824)
                == expected
            )
            curve = g.kire + 20 * (10 if kind == 7 else 12) + 4
            assert [g.run(0xF4724, level, i) for i in range(7)] == [
                g.half(curve + 2 * i) for i in range(7)
            ]
        fields = lambda offset, n: [g.half(stats + offset + 2 * i) for i in range(n)]
        if kind == 16:
            assert fields(358, 3) == [0, 1, 5], fields(358, 3)
        if kind in (15, 21):
            assert fields(358, 2) == [0, 0], fields(358, 2)
        if kind == 17:
            assert fields(358, 2) == [0, 3] and g.half(stats + 852) == 3
            assert [g.get(stats + 556 + 4 * i) for i in range(4)] == [1, 2, 3, 4]
            assert [g.half(stats + 1116 + 8 * i) for i in range(12)] == [
                1,
                0,
                1,
                0,
                1,
                1,
                0,
                1,
                0,
                0,
                1,
                1,
            ]
        if kind == 18:
            assert fields(338, 4) == [5, 6, 12, 10]
            assert [g.run(0xDB984, rec, i) for i in (0, 1)] == [5, 6]
            assert [g.run(0xDBA5C, rec, i) for i in (0, 1)] == [12, 10]
            # GU snapshots both settled amounts when the hunter starts an action.
            g.run(0xE6890, stats, g.actor)
            assert fields(800, 2) == [12, 10]
        if kind == 19:
            assert fields(358, 3) == [1, 3, 4]
        if kind == 20:
            assert bytes(g.cpu.mem_read(rec + 16, 10)) == bytes(
                [1, 3, 5, 4, 3, 3, 0, 2, 0, 0]
            )
            assert fields(358, 1) == [1] and fields(370, 4) == [0, 2, 3, 2], fields(
                358, 11
            )
        if kind in (11, 13):
            assert fields(358, 3) == [0, 5, 6], fields(358, 3)
            assert g.half(stats + 440) == 60
            assert g.get(stats + (400 if kind == 11 else 420)) == 1
            for at in [396, 1056]:
                rows = g.get(stats + at)
                assert bytes(g.cpu.mem_read(rows + 60 * 12 + 5, 2)) == bytes([4, 20])
                assert g.cpu.mem_read(rows + (7 if kind == 11 else 8), 1)[0] == (
                    15 if kind == 11 else 5
                )
        assert g.run(0x13F03C, g.tables, g.classic + 24) == g.run(
            0x13C208, g.tables, 7, 27
        )
        assert bytes(g.cpu.mem_read(g.classic + 24, 308)) == classic
    print(
        "14 GU classes: real model lookup, base and final stats, sharpness, songs, shells, phials, coatings and kinsect"
    )
    verify_tuning(g)


def verify_tuning(g):
    eq = g.equip_file(
        "iron_gl",
        look="steel_gl",
        tuning=tuning(
            "shell_level_5",
            "shell_type_2",
            "edge_fixed",
            "sharp_10",
            "scale",
            "deviant_1",
        ),
    )
    _, level = record(g, eq)
    assert [g.half(eq + 362 + 2 * i) for i in range(3)] == [2, 4, 3]
    assert g.run(0xDBB98, eq + 24) == 1 and g.run(0xDE16C, eq + 24) == 1
    assert [g.run(0xF4724, level, i) for i in range(7)] == [
        40,
        80,
        145,
        205,
        275,
        355,
        450,
    ]
    assert [g.run(0x29CDFC, g.actor, n) for n in (40, 41, 205, 206, 356, 449)] == [
        0,
        1,
        3,
        4,
        6,
        6,
    ]
    assert g.half(eq + 828) == 10
    # Handicraft +2 uses the same cumulative curve and the original level cap.
    skills = g.get(eq + 396)
    g.put(skills + 988 + 4 * (83 // 32), 1 << (83 % 32))
    g.run(0xE1EEC, eq + 4)
    assert g.half(eq + 828) == 12
    eq = g.equip_file(
        "iron_bow",
        look="steel_bow",
        tuning=tuning(
            "bow_arc_2", "bow_level_4", "bow_shot_14", "poison_2", "power_1", "close_2"
        ),
    )
    assert g.half(eq + 854) == 2 and g.half(eq + 856) == 4 and g.get(eq + 568) == 14
    assert [g.half(eq + 1120 + 8 * i) for i in range(12)] == [
        1,
        1,
        1,
        0,
        3,
        3,
        0,
        1,
        0,
        0,
        1,
        1,
    ]
    for key, mods, expected in [
        ("iron_sa", ["sa_phial_2"], [2, 20]),
        ("iron_cb", ["cb_phial_1"], [1, 0]),
        ("iron_hh", ["notes_5"], [1, 5, 3]),
        ("iron_ig", ["kinsect_2", "speed_12"], [2]),
    ]:
        eq = g.equip_file(key, look=key.replace("iron", "steel"), tuning=tuning(*mods))
        assert [g.half(eq + 362 + i * 2) for i in range(len(expected))] == expected, key
        if key == "iron_ig":
            assert (
                g.run(0xDCDEC, eq + 24)
                == g.half(eq + 370)
                == g.cpu.mem_read(g.run(0x13F528, g.tables, 11) + 10, 1)[0]
            )
    eq = g.equip_file("iron_ls", look="steel_ls", tuning=tuning("special_3"))
    assert g.run(0xDE1C0, eq + 24) and g.run(0xDE21C, eq + 24) == 20
    assert g.run(0xDE21C, g.classic + 24) == 45
    print(
        "Independent custom groups: 7 colour boundaries, Handicraft, special effects, 4 charge levels, enhanced coatings, class-specific upgrades"
    )
    for key, mods, bits, attack, recoil in [
        (
            "iron_lbg",
            ["light_barrel_1", "scope_1", "rapid_2", "internal_6"],
            10,
            120,
            5,
        ),
        ("iron_lbg", ["light_barrel_2", "scope_1"], 12, 126, 6),
        (
            "iron_hbg",
            ["heavy_barrel_1", "scope_1", "siege_2", "internal_6"],
            24,
            120,
            6,
        ),
        ("iron_hbg", ["heavy_barrel_2"], 4, 126, 6),
    ]:
        eq = g.equip_file(
            key,
            look="rathalos_lbg" if key == "iron_lbg" else "steel_hbg",
            tuning=tuning(*mods),
        )
        assert g.get(eq + 40) == bits
        for addr, mask in [(0x2864F0, 8), (0x286514, 2), (0x286538, 16), (0x28655C, 4)]:
            assert g.run(addr, g.actor) == int(bool(bits & mask))
        assert g.run(0xDB7E0, eq + 24) == g.half(eq + 830) == g.snapshot()[-3] == attack
        assert g.run(0xDC0CC, eq + 24) == g.half(eq + 366) == recoil
        if "internal_6" in mods:
            assert g.get(eq + (404 if key == "iron_hbg" else 424)) == 2
            assert g.cpu.mem_read(g.get(eq + 1060) + 60 * 12 + 5, 1)[0] == 6
    print(
        "GU modifications: scope, shield, suppressor, barrel +5% once, internal magazines, rapid fire and siege"
    )
    verify_smithy(g)


def verify_smithy(g):
    g.equip_file("iron_hbg", extra=[dict(id=2, equipment="steel_hbg")])
    start_ui(g)
    step(g, 0, L, L)
    choose(g, "装备客制", "重弩", "#01")
    g.check([RIGHT], "翻页")
    offer = choose(g, "动力枪管")
    assert "枪口改造 无 → 动力枪管" in offer and "攻击力 120 → 126" in " ".join(
        offer
    ), offer
    step(g, B)
    assert g.snapshot()[-3] == 120
    g.check([A, A], "已客制")
    assert g.snapshot()[-3] == 126
    step(g, RIGHT)
    choose(g, "安装瞄准镜")
    g.check([A, B, B, B, R, R, A, DOWN, A], "武器外观")
    choose(g, "钢制重弩")
    assert g.snapshot()[-3] == 126 and g.get(g.get(g.actor + 5060) + 40) == 12
    step(g, L, L)
    choose(g, "装备客制", "重弩", "#01")
    g.check([RIGHT], "翻页")
    choose(g, "盾牌")
    step(g, A)
    eq = g.get(g.actor + 5060)
    assert g.snapshot()[-3] == 120 and g.get(eq + 40) == 24
    assert g.half(record(g, eq)[0] + 8) == 402
    assert "撤销客制  盾牌" in choose(g, "盾牌")
    step(g, A)
    assert g.get(g.get(g.actor + 5060) + 40) == 8
    g.equip_file("iron_gl")
    step(g, 0, L, L)
    choose(g, "装备客制", "铳枪", "#01")
    focus(g, "七色锋利度")
    first = g.draw_ui()
    assert "1/2" in first and "紫色锋利度上限" not in " ".join(first), first
    g.check([ZR], "紫色锋利度上限")
    step(g, A, B)
    assert g.run(0xDB900, g.get(g.actor + 5060) + 24) == 4
    print(
        "Newtype smithy: replace and remove a barrel without touching the scope or skin, cancel a paged change"
    )


def verify_extended(g):
    registry = find_service(g, b"mhgu::WeaponRegistryV9", b"WPN9")
    styles = find_service(g, b"mhgu::StyleRegistryV4", b"SRG4")
    service = find_service(g, b"mhgu::EquipmentSessionV3", b"EQS3")
    registered, parameter = (g.get(service + offset) for offset in (36, 40))
    out = g.alloc(16)
    peer = g.alloc(5200)
    check_model = mesh_binding(g, registry)
    equipment = definitions("extended")["equipment"]
    assert len(equipment) == 42
    for key, w in equipment.items():
        model = w["model"]
        kind, ident = model["kind"], model["row"]
        assert g.run(registered, kind, ident, 0) == 3, (key, g.logs[-6:])
        assert "growth" not in w and "armor_growth" not in w
        keys = {
            16: ["magnet_cost_80", "magnet_gain_150"],
            17: ["tonfa_ex_150", "tonfa_combo_125"],
            18: ["axe_cost_80", "axe_regen_150"],
        }[kind]
        look = next(
            (
                k
                for k, d in equipment.items()
                if d["model"]["kind"] == kind and d["model"]["row"] != ident
            )
        )
        eq = g.equip_file(
            key, look=look, tuning=tuning(*keys, "sharp_10", "edge_fixed")
        )
        check_model(equipment[look]["model"]["row"])
        actual = g.run(g.get(registry + 4)), g.run(g.get(styles + 4), 0x10000 | kind)
        assert actual == (0x10000 | kind, kind), (
            key,
            hex(eq),
            actual,
            g.logs[-6:],
            g.run(parameter, g.actor, int.from_bytes(b"MGCT", "little"), out),
        )
        assert g.run(g.get(registry + 16), 0, out) == 0
        assert g.run(0xDB028, eq + 24) == 1
        assert g.run(0xDB900, eq + 24) == 10
        assert g.run(0x29CDFC, g.actor, 356) == 6
        # Newtype supplies one private row, regardless of Classic upgrades.
        expected = w["stats"]["attack"]
        assert g.run(0xDB7E0, eq + 24) == g.half(eq + 830) == expected, key
        slug = {16: "magnet-spike", 17: "tonfa", 18: "accel-axe"}[kind]
        classic = json.loads((CONTENT.parents[1] / slug / "equipment.json").read_text())
        base = next(i for i in classic["equipments"] if i["id"] == ident)
        last = len(base["levels"]) - 1
        assert g.run(registered, kind, ident, last+1) == 0xFFFFFFFF
        original = g.run(g.get(registry + 28), ident, last)
        assert g.half(original) == base["levels"][last]["attack"], key
        if key == "magnet_spike_4097_viii":
            assert expected == 300 and g.half(original) == 320
        for tag, value in {
            16: [("MGCT", 80), ("MGRG", 150)],
            17: [("TFEX", 150), ("TFCB", 125)],
            18: [("AXCT", 80), ("AXRG", 150)],
        }[kind]:
            code = int.from_bytes(tag.encode(), "little")
            assert g.run(parameter, g.actor, code, out) and g.get(out) == value
            assert not g.run(parameter, 0, code, out)
            assert not g.run(parameter, 0xDEAD0000, code, out)  # retired actor
            g.put(peer + 5060, eq)
            assert not g.run(parameter, peer, code, out)
            # The previous cEquip may still point back to this hunter during a swap.
            g.put(g.actor + 5060, g.classic)
            assert not g.run(parameter, g.actor, code, out)
            g.put(g.actor + 5060, eq)
            assert g.run(parameter, g.actor, code, out) and g.get(out) == value
    print(
        "42 independent nodes, 10 registered models, unchanged Classic rows, private stats and tuning"
    )
    g.put(0x2126A64, 0)
    verify_gauges(g)


def mesh_binding(g, registry):
    manager, vt, loader = g.alloc(4), g.alloc(56), g.alloc(4)
    g.put(0x2126A64, manager)
    g.put(manager, vt)
    g.put(vt + 48, loader)
    paths = {}

    def request(_, kind, path, flags):
        resource = g.alloc(560)
        g.put(resource + 80, 1)
        paths[resource] = g.string(path)
        return resource

    g.stub(loader, request)
    args = g.alloc(40)
    main, other = [g.alloc(5200) for _ in range(2)]
    for slot, part in enumerate([main, other]):
        g.put(g.actor + 9120 + 4 * slot, part)
        g.put(part + 48, g.actor)
        g.put(part + 1188, 2)
        g.put(part + 4980, 7 + slot)
    g.stub(0x306E98, lambda *_: 0)
    bindings = []
    g.stub(
        g.trampolines[0x307F18],
        lambda part, params, *_: bindings.append((part, paths.get(g.get(params + 16)))),
    )

    def check(look):
        bindings.clear()
        g.put(g.actor + 9344, 0)
        g.run(0x307F18, main, args)
        path = g.string(g.run(g.get(registry + 32), look, 0))
        assert bindings and bindings[0] == (main, path), (look, path, bindings)
        if look in (4353, 4354):
            assert bindings[1][0] == other and bindings[1][1].endswith("_off"), bindings

    return check


def verify_gauges(g):
    from verify_style import setup_controller, CHANGE_ACTION

    a = g.actor
    vt = g.alloc(2224)
    g.cpu.mem_write(vt, bytes(g.cpu.mem_read(0x174D838, 2224)))
    g.put(g.run(g.get(vt + 20)) + 16, 0x1886BB8)
    g.put(a, vt)
    g.put(a + 240, g.alloc(128))
    g.put(a + 5068, 1)
    g.put(a + 5078, 100)
    g.put(a + 5104, 1)
    g.put(a + 10068, 3)
    clock = g.alloc(128)
    g.put(0x2126764, clock)
    g.put(clock + 104, 0x40000000)
    g.put(a + 28, 0x40000000)
    set_action = setup_controller(g, a)
    for address in (
        0x2A8B34,
        0x27D5C4,
        0x3A5ED0,
        0x5584A0,
        0x27FE18,
        0x27DB78,
        0x887648,
        0x887660,
    ):
        g.stub(address, lambda *_: 0)
    g.stub(0x65FA04, lambda *_: 0x800)
    g.stub(CHANGE_ACTION, lambda owner, group, slot, *_: set_action(group, slot) or 1)
    meter = g.alloc(1024)
    controls = g.alloc(40)

    def start(slug, key, *mods):
        g.equip_file(key, tuning=tuning(*mods))
        g.put(a + 5064, 0)
        g.put(a + 10057, 1)
        g.put(a + 5108, 0)
        g.put(a + 5112, 0)
        g.put(a + 5088, 0x447A0000)
        set_action(1, 0)
        descriptor = g.callbacks[slug, "WeaponRegistryV9"]
        owner = g.get(descriptor + 20)
        update = g.get(owner)

        def tick():
            return g.run(update, a, controls)

        def charge():
            g.run(g.callbacks[slug, "WeaponMeter"], meter, a)
            return g.half(meter)

        return tick, charge

    tick, charge = start("tonfa", "tonfa_4353", "tonfa_ex_150", "tonfa_combo_125")
    tick()
    hit = g.alloc(64)
    g.put(hit + 8, 36)
    g.cpu.mem_write(hit + 10, bytes([45, 60, 35] * 2 + [0] * 18))
    g.cpu.mem_write(hit + 46, bytes([1]))
    g.run(g.callbacks["tonfa", "on_part"], a, hit)
    assert charge() == 60, charge()
    owner = g.get(g.callbacks["tonfa", "WeaponRegistryV9"] + 20)
    g.run(g.get(owner + 4), a, 5)
    tick, charge = start("tonfa", "tonfa_4353")
    tick()
    g.run(g.callbacks["tonfa", "on_part"], a, hit)
    assert charge() == 40, charge()
    print("Tonfa: the same real hit grants 60 with tuning and 40 without it")
    tick, charge = start("accel-axe", "accel_axe_4609", "axe_cost_80", "axe_regen_150")
    tick()
    assert charge() == 100, charge()
    g.put(a + 5108, 0x60)
    g.put(a + 5112, 0x20)
    for i in range(2):
        tick()
        if charge() != 100:
            break
    assert charge() == 92, (charge(), g.half(a + 9482))
    g.put(a + 5108, 0)
    g.put(a + 5112, 0)
    set_action(64, 0)
    for i in range(30):
        tick()
    assert charge() == 95, charge()
    print("Accel Axe: R+X costs 8 fuel, passive recovery enabled")
    tick, charge = start(
        "magnet-spike", "magnet_spike_4097", "magnet_cost_80", "magnet_gain_150"
    )
    tick()
    initial = charge()
    unit = g.half(meter + 2)
    set_action(16, 0x8000 + 11)
    tick()
    assert charge() == initial - (unit * 80 + 99) // 100, (initial, unit, charge())
    paid = charge()
    # The regular 30-tick grant is 200. Tuning changes only the grant.
    scene = g.alloc(32)
    g.put(scene, a)
    g.cpu.mem_write(clock + 104, struct.pack("<f", 60.0))
    g.run(g.callbacks["magnet-spike", "hurt_pass"], scene)
    assert charge() == paid + 300, (paid, charge())
    print("Magnet Spike: after a segment and one timed refill", initial, paid, charge())


def verify_registration(image, game, player, file, sdk_file, unpack):
    # Let the weapon queue its own embedded NTC while the provider is absent.
    g = game(image, ["tonfa", "sdk", "plugin"])
    start_ui(g)
    step(g, X, DOWN, A, A, L, L)
    choose(g, "生产武器", "穿龙棍")
    for _ in range(2):
        preview = choose(g, "试作型穿龙棍")
        assert "150 z" in preview, preview
        g.check([A], "是否立即穿戴？")
        g.check([B], "武器树 · 穿龙棍")
    assert g.get(player + 36) == 4700
    copies = g.check([B, B, R, R, A, A], "更换装备")
    assert copies.count("试作型穿龙棍Ⅰ") == 2 and "#07" in copies and "#08" in copies, (
        copies
    )
    choose(g, "#07")
    assert g.snapshot()[3] == 7
    step(g, L, L)
    choose(g, "生产武器", "穿龙棍")
    assert any("试作型穿龙棍Ⅰ #07" in line for line in step(g, RIGHT))
    assert any("试作型穿龙棍Ⅰ #08" in line for line in step(g, ZR))
    assert any("试作型穿龙棍Ⅰ #07" in line for line in step(g, ZL))
    step(g, A, A, B, B)
    assert g.snapshot()[-3] == 110, g.draw_ui()
    options = choose(g, "装备客制", "穿龙棍", "#07")
    assert "武器强化" not in options
    assert "武器客制" not in options and "武器特性" in options
    lines = choose(g, "EX 积蓄 150%")
    assert "100 → 150" in " ".join(lines), lines
    step(g, A)
    choose(g, "连携积蓄 125%")
    step(g, A)
    assert "撤销客制  连携积蓄 125%" in choose(g, "连携积蓄 125%")
    step(g, A, Y)
    focus(g, "EX 积蓄 % 150")
    assert "EX 150%" in step(g, B, B, B, B, R, R)
    assert "穿龙棍 · 连携" in step(g, X, RIGHT)
    step(g, B, A)
    lines = choose(g, "风格与狩技")
    assert any("专用风格" in line for line in lines), lines
    assert all(f"狩技 {i}" in lines for i in range(1, 4)) and lines.count("空") == 3
    assert "选择风格" not in lines and "公会" not in lines
    g.save()
    first, second = unpack(g.files[file])["instances"][-2:]
    assert first["equipment"] == "tonfa_4353_ii" and list(first["tuning"]) == ["tonfa_ex"]
    assert second["equipment"] == "tonfa_4353" and "tuning" not in second
    assert all("level" not in item and "armor_level" not in item for item in (first, second))
    if sdk_file in g.files:
        assert (
            not json.loads(g.files[sdk_file])["data"]
            .get("equipment_box", {})
            .get("instances")
        )
    missing = game(image, ["sdk", "plugin", "magnet-spike"], g.files)
    assert (
        missing.snapshot()[1] == 0
        and missing.get(missing.actor + 5060) == missing.classic
    )
    missing.save()
    assert missing.files[file] == g.files[file]
    restored = game(image, ["sdk", "plugin", "tonfa"], missing.files)
    assert restored.snapshot()[1] == 1 and restored.snapshot()[-3] == 110, restored.logs
    entry = find_service(restored, b"mhgu::EquipmentSessionV3", b"EQS3")
    value = restored.alloc(4)
    assert restored.run(
        restored.get(entry + 40),
        restored.actor,
        int.from_bytes(b"TFEX", "little"),
        value,
    )
    assert restored.get(value) == 150
    print(
        "Weapon-owned NTC: both startup orders, duplicate copies, forge, derive, independent groups, save, disabled plugin and re-enable"
    )
