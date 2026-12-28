"""Build Newtype v1 G-rank armor and smithy recipes from local GU 1.4 tables."""

from itertools import accumulate
from os.path import commonprefix
from pathlib import Path
from struct import unpack_from

import yaml

from gu_tables import materials, messages, table

SLOTS = ("head", "chest", "arms", "waist", "legs")
ELEMENTS = ("fire", "water", "thunder", "ice", "dragon")


def _group_name(labels):
    # The first and last present parts also cover series with an unrelated
    # chest name, e.g. 海利亚发箍 / 蓝衣 / 海利亚靴.
    name = commonprefix((labels[0], labels[-1])).rstrip("【之的")
    if "･" in labels[0] and "･" not in name:
        name += "･" + labels[0].split("･", 1)[1]
    if "X" not in name and all("X" in label for label in labels):
        name += "套装X" if "套装X" in labels[-1] else "X"
    return name


def _fee(price, rarity, level, last):
    # GU 0x6F53E4 charges double the base price for Lv.1 armor. 0xCF5C8
    # quotes the upgrade from the previous level, rounded down to tens.
    if level == 1:
        return 2 * price
    if rarity == 11 and last == 15:
        # The original twelve deviants use the rarity-7 limit-break curve.
        step = (7 * price + 8 * ((25000 - price) // 7)) // 10
        amount = 27440 + (level - 10) ** 2 * step // 25
    else:
        base = price // 5 + 100
        cap = 3920 * min(rarity, 10)
        amount = base + (level - 1) ** 2 * (cap - base) // (last - 1) ** 2
    return amount // 10 * 10


def _blade_row(series, row, recipe):
    # mNo links up to four rows, sometimes interleaving male and female
    # models. Use the shared upgrade table even for models with no craft row.
    current = series[row]
    matches = [
        i
        for i in unpack_from("<4H", recipe)
        if i
        and series[i][15]
        and series[i][13:15] == current[13:15]
        and series[i][6:11] == current[6:11]
    ]
    if len(matches) != 1:
        raise ValueError(f"armor {row}: expected one matching blade row, got {matches}")
    return matches[0]


def armor_data(nx: Path, stats_dir: Path) -> dict:
    authored = {}
    for path in sorted(stats_dir.glob("*.yaml")):
        for key, stats in yaml.safe_load(path.read_text(encoding="utf-8")).items():
            if key in authored or stats.keys() - {"skills", "sockets"}:
                raise ValueError(f"{path}: duplicate armor or invalid stats for {key}")
            authored[key] = stats

    tables = nx / "table"
    series = table(tables / "armorSeriesData.asd", 127)
    curves = table(tables / "armorBuildData.abd", 20)
    # Five names then five descriptions per series, including absent parts.
    names = messages(nx / "chS/table/armorSeriesData_chS.gmd", 10 * len(series))
    create = {}
    for part in range(len(SLOTS)):
        for record in table(tables / f"armorCreateA{part:02}.acrd", 42):
            for row in unpack_from("<4H", record):
                if row:
                    create[row, part] = record
    process = {}
    for record in table(tables / "armorProcessA00.apd", 38):
        *rows, level = unpack_from("<5H", record)
        for row in rows:
            if row:
                process[row, level] = record

    groups, equipment, recipes = {}, {}, {}
    for row, model in enumerate(series):
        rare, normal, limit = model[103:106]
        rarity = rare + 1
        if not 8 <= rarity <= 11:
            continue
        last = normal + limit
        first = 11 if rarity == 11 and last == 15 else 1
        source = _blade_row(series, row, process[row, first + 1])
        base = series[source]
        blade, gunner = model[15:17]
        suffix = ""
        if blade != gunner:
            suffix = "α" if blade else "β"
        parts = [p for p, enabled in enumerate(model[6:11]) if enabled]
        group = f"a{row}"
        label = _group_name([names[10 * source + p] for p in parts])
        groups[group] = {"name": label + suffix, "order": unpack_from("<H", model, 4)[0]}

        # 0xCF4F0 sums the GU increments. v1 growth is cumulative relative
        # to the first retained level, including Lv.11 for old deviants.
        curve = curves[base[107]]
        defense = base[106] + sum(curve[: first - 1])
        growth = list(accumulate(curve[first - 1 : last - 1]))
        resists = unpack_from("<5b", base, 23)
        (price,) = unpack_from("<I", model, 17)
        for part in parts:
            key = f"{group}_{part}"
            stats = authored.pop(key)
            sockets = stats.get("sockets", {})
            if sockets.keys() != set(range(1, len(sockets) + 1)):
                raise ValueError(f"{key}: socket IDs must be consecutive from 1")
            equipment[key] = {
                "name": names[10 * source + part] + suffix,
                "group": group,
                "slot": SLOTS[part],
                "model": {"kind": part + 1, "row": row},
                "stats": {"defense": defense, "resistances": dict(zip(ELEMENTS, resists)), **stats},
                "armor_growth": [
                    [{"stat": "defense", "operations": [{"op": "Add", "value": delta}]}]
                    for delta in growth
                ],
            }
            # GU recipes use the target level. v1 upgrades use the current
            # level, so step zero crafts even when the GU source is Lv.11.
            for step, level in enumerate(range(first, last + 1)):
                if level == 1:
                    record = create.get((row, part))
                    if record is None:  # Missing GU production recipes are authored in YAML.
                        continue
                else:
                    record = process[row, level]
                items = materials(record, 10, 4 if level == 1 else 3)
                if not items:
                    raise ValueError(f"{key} GU Lv.{level}: no specified materials")
                if step:
                    product = {"kind": "upgrade_armor", "equipment": key, "level": step}
                else:
                    product = {"kind": "craft", "equipment": key}
                recipes[f"{key}_{step + 1}"] = {
                    "cost": {"money": _fee(price, rarity, level, last), "materials": items},
                    "product": product,
                }
    if authored:
        raise ValueError(f"unknown armor {next(iter(authored))}")
    return {"groups": groups, "equipment": equipment, "recipes": recipes}
