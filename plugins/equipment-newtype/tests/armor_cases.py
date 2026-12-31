"""Exercise the four release packs with GU's live armor rows and in-memory saves."""

import json
import struct
import subprocess

from panel_cases import (
    A, B, DOWN, L, LEFT, R, UP, X, ZL, ZR, choose, install_localized_tables, start_ui, step,
)


def verify_g_armor(image, replay, player, file, unpack, capture=None):
    from verify_armor_switch import armor_catalog

    g = replay(image, ["sdk", "plugin"], fixtures=False)
    install_localized_tables(g)
    raw = (g.rom_root / "table/armorSeriesData.asd").read_bytes()
    rows = [i for i in range(len(raw) // 127) if raw[8 + 127 * i + 103] >= 7]
    armor_catalog(g, raw, g.tables, [3, *rows])
    models = (916, 917, 866, 865, 866)
    levels = (5, 6, 7, 7, 7)
    gear = [
        dict(id=i + 2, equipment=f"a{row}_{i}", armor_level=levels[i])
        for i, row in enumerate(models)
    ]
    # The release helm has one level-2 socket. The chest has one level-3
    # socket. Simulate an older extra hole and a formerly level-4 chest.
    gear[0]["sockets"] = {"1": "weakness_exploit", "2": "attack_boost"}
    gear[1]["sockets"] = {"1": "attack_boost_2"}
    gear.append(dict(id=7, equipment="bherna_bow"))
    slots = ("head", "chest", "arms", "waist", "legs")
    g.equip_file("bherna_great_sword", armor=zip(slots, range(2, 7)), extra=gear)
    start_ui(g)

    def check(kind, defense):
        eq = g.get(g.actor + 5060)
        assert g.half(eq + 28) == kind
        assert g.snapshot()[4:9] == (2, 3, 4, 5, 6)
        assert struct.unpack("<6h", g.cpu.mem_read(eq + 350, 12)) == (defense, 11, 6, -7, -3, -8)
        for index, row in enumerate(models, 1):
            rec = eq + 24 + 44 * index
            assert g.half(rec + 6) == row and not g.run(0x26EC84, eq, rec)

    check(7, 762)
    g.put(player + 36, 999999)
    records = g.get(g.get(g.get(0x18583A8) + 28) + 108)
    for index, item in enumerate((352, 1215, 529, 1786, 524, 536, 1780, 1347, 349)):
        g.cpu.mem_write(records + 56 * item + 14, b"\x63")
        g.put(g.chest + 26 + 4 * index, item | 15 << 16)
    step(g, 0, A)
    swap = choose(g, "#07")
    assert "火龙 2/2" in swap and "将军镰蟹X 3/3" not in swap, swap
    check(17, 762)
    step(g, L, L)
    assert "贝鲁纳花箍" not in choose(g, "防具强化")
    preview = step(g, A)
    assert "防御力 148 → 158" in " ".join(preview), preview
    assert {"真铠玉", "火龙的天鳞", "35280 z"} <= set(preview), preview
    upgraded = step(g, A, A)
    assert {"Lv.6", "本体·痛击珠"} <= set(upgraded), upgraded
    check(17, 772)
    step(g, B, B)
    first = choose(g, "生产防具")
    assert {"1/69", "皮制Xα", "皮制Xβ"} <= set(first), first
    assert "贝鲁纳X头巾α" in step(g, DOWN, DOWN, DOWN, DOWN)
    if capture:
        capture("g-armor", g.ui.commands)
    assert "是否立即穿戴？" in step(g, A, A)
    step(g, B)
    last = step(g, ZL)
    assert {"69/69", "XX鏖魔外套β"} <= set(last), last
    assert "1/69" in step(g, ZR)
    deviant = step(g, UP, UP, UP, UP, *([ZL] * 6))
    assert {
        "白疾风头盔α", "白疾风狩猎之证11", "27720 z", "看破", "超会心",
        "白疾风", "1/3", "疾风Ⅰ", "1/5", "疾风Ⅱ",
    } <= set(deviant), deviant
    assert deviant.count("系列效果") == 1
    if capture:
        capture("g-armor-deviant", g.ui.commands)
    # Retain both ranks and the new series even with four materials and a warning.
    dense = step(g, ZL, ZL, ZL, LEFT)
    assert "红龙鞋子β" in dense, dense
    if capture:
        capture("g-armor-dense", g.ui.commands)
    for page in (dense, step(g, X)):
        assert {"属性解放／装填扩充", "跑者", "火场怪力强化", "1/3", "金钱或素材不足"} <= set(page), page
        assert page.count("+1") >= 2, page
    step(g, B)
    # GU grants these pieces via conversation. The private box obtains one
    # through an ordinary paid craft, then uses the native upgrade recipe.
    village = step(g, *([ZL] * 10), DOWN, DOWN, DOWN)
    assert {
        "贝鲁纳花箍", "虚心耳环", "切望耳环", "贝鲁纳票券G", "不屈之证",
        "斩龙的厚鳞", "24960 z",
    } <= set(village), village
    if capture:
        capture("g-armor-village", g.ui.commands)
    assert "是否立即穿戴？" in step(g, A, A)
    step(g, B, B)
    assert "贝鲁纳花箍" in choose(g, "防具强化")
    upgrade = step(g, A, DOWN, DOWN)
    assert {"贝鲁纳花箍 #09", "坚铠玉", "3900 z"} <= set(upgrade), upgrade
    step(g, A, A, B, B, B)
    check(17, 772)
    g.save()
    save = unpack(g.files[file])
    assert save["version"] == 2 and save["equipped"]["weapon"] == 7
    assert save["instances"][1] == dict(gear[0], armor_level=6, sockets={"1": "weakness_exploit"})
    assert "sockets" not in save["instances"][2]
    assert save["decorations"] == {"attack_boost": 1, "attack_boost_2": 1}
    assert save["instances"][7:] == [
        dict(id=8, equipment="a751_0", armor_level=1),
        dict(id=9, equipment="a1092_0", armor_level=2),
    ]
    assert g.get(player + 36) == 999999 - 35280 - 11880 - 24960 - 3900
    stock = [g.half(g.chest + 28 + 4 * i) for i in range(9)]
    assert stock == [14, 14, 13, 12, 13, 13, 14, 12, 14], stock
    g.cpu.mem_write(g.classic + 1240, b"\1")
    g.select()
    check(17, 772)
    g.open_menu()
    step(g, 0, L, L)
    female = choose(g, "生产防具")
    assert "1/71" in female, female
    step(g, B, B)

    # A previously saved appearance must still fit the hunter, even if the
    # target slot is now empty and GU won't be projecting it.
    del save["equipped"]["head"]
    save["instances"].append(dict(id=save["next_id"], equipment="a1034_0", armor_level=1))
    save["next_id"] += 1
    save["armor_presets"] = [dict(name="酒保", parts=dict(head="a1034_0"))]
    g.files[file] = subprocess.run(
        ["zstd", "-q", "-c", "--check"],
        input=json.dumps(save).encode(),
        capture_output=True,
        check=True,
    ).stdout
    g.select()
    g.open_menu()
    assert "选用组合" in step(g, 0, R, R, R, UP, ZR, A)
    assert "选用组合" in step(g, A)

    print("G armor: mixed models, bow, smithy pages, two set tiers, village craft, upgrades and reload")
