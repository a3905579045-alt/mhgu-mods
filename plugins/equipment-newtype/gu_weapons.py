"""Build ordinary Newtype v1 weapon definitions from the local GU 1.4 tables."""

from pathlib import Path
from struct import unpack_from

from gu_tables import materials, messages, table

# GU file numbers. File 05 is not a hunter weapon.
KINDS = tuple(k for k in range(15) if k != 5)
HEAVY, LIGHT, AXE, GUNLANCE, BOW, DUAL, HORN, GLAIVE, CHARGE = 4, 6, 8, 9, 10, 11, 12, 13, 14
BOWGUNS = (HEAVY, LIGHT)
ATTRIBUTES = (None, "fire", "water", "thunder", "dragon", "ice", "poison", "paralysis", "sleep", "blast")

# Keep the source socket count. The columns are craft, intermediate and final.
SOCKETS = (
    ((), (), ()),
    ((1,), (2,), (3,)),
    ((2, 1), (3, 1), (4, 1)),
    ((2, 1, 1), (3, 2, 1), (4, 2, 1)),
)


def fee(base, level, first, craft):
    # 0x6F53E4 (Lv.1 production), 0x12711C/0x1272C4 (original processing step).
    (price,) = unpack_from("<I", base, 12)
    if craft:
        return price + price // 2
    if first == 1:
        return price * level
    normal = base[9]
    if base[16]:
        return price * (normal + 9 + 3 * (level - normal))
    return price * normal + (13 * price // 10) * (level - normal)


def bowgun(kind, row):
    # Keep dormant cartridges and their capacity, including Ahtal-Ka special shots.
    ammo = {
        f"shell_{slot}": {"capacity": count, "enabled": enabled}
        for slot, (count, enabled) in enumerate(zip(row[34::2], row[35::2]))
        if count
    }
    features = {
        "bowgun:mods": {},
        "bowgun:ammo": {
            "deviation": row[11],
            "reload_speed": row[12],
            "recoil": row[13],
            "ammo": ammo,
        },
        "bowgun:internal": {
            "shell": list(row[19:34:3]),
            "carry": list(row[20:34:3]),
            "capacity": list(row[21:34:3]),
        },
    }
    if any(row[14:19]):
        key = "bowgun:rapid" if kind == LIGHT else "bowgun:siege"
        features[key] = {"rows": list(row[14:19])}
    return features


def kinsect(insects, insect):
    # GU 0xDD7F4 reads the initial stats. 0x7038E4 advances three fixed
    # kinsects on entry to G rank (0x16500AE, converted to one-based rows).
    level, power, stamina, speed, element, value = unpack_from("<4BHH", insects[insect], 13)
    fixed = {
        23: (16, 7, 13, 7),
        24: (17, 6, 8, 13),
        25: (18, 13, 6, 8),
    }
    result = {"base": insect}
    if insect in fixed:
        level, power, stamina, speed = fixed[insect]
    else:
        level += 1
        result["id"] = insect
    elements = [0] * 5
    elements[element] = value
    result.update(level=level, power=power, stamina=stamina, speed=speed, elements=elements)
    return result


def equipment(kind, base, row, phase, insects):
    offset = 6 if kind in BOWGUNS or kind == BOW else 8
    attack, defense, affinity = unpack_from("<hBb", row, offset)
    stats = {"attack": attack}
    if defense:
        stats["defense"] = defense
    if affinity:
        stats["affinity"] = affinity
    # A raw amount without an attribute type is inert. Axe phials have their own value.
    if kind not in BOWGUNS and base[17]:
        (value,) = unpack_from("<h", row, offset + 4)
        stats["element" if base[17] <= 5 else "ailment"] = {ATTRIBUTES[base[17]]: value}

    if kind in BOWGUNS:
        count = row[10]
        features = bowgun(kind, row)
    elif kind == BOW:
        count = row[12]
        features = {
            "bow:charge": {"arc": row[13], "levels": row[14], "shots": list(row[15:19])},
            "bow:coating": {"bottles": list(row[19:31])},
        }
    else:
        count = row[-1]
        features = {"melee:sharpness": {"curve": row[6], "level": row[7]}}
        if kind == DUAL and base[18]:
            features["dual_blades:offhand"] = {ATTRIBUTES[base[18]]: unpack_from("<h", row, 14)[0]}
        elif kind == GUNLANCE:
            features["gunlance:shelling"] = {"type": base[18], "level": row[14] + 1}
        elif kind in (AXE, CHARGE):
            key = "switch_axe:phial" if kind == AXE else "charge_blade:phial"
            features[key] = {"type": base[18], "value": unpack_from("<h", row, 14)[0]}
        elif kind == HORN:
            features["hunting_horn:melody"] = {"song": row[14]}
        elif kind == GLAIVE:
            features["insect_glaive:kinsect"] = kinsect(insects, base[18])

    if count:
        stats["sockets"] = dict(enumerate(SOCKETS[count][phase], 1))
    named, skill = base[-12:-10]
    if named or skill:
        features["native:special"] = {"named": named, "skill": skill}
    return {
        "slot": "weapon",
        "model": {"kind": kind + 7, "row": row[4]},
        "stats": stats,
        "features": features,
    }


def weapon_type(nx: Path, kind: int):
    code = f"{kind:02}"
    stem = f"weapon{code}"
    tables = nx / "table"
    base_width, level_width = {
        HEAVY: (32, 100),
        LIGHT: (32, 100),
        AXE: (34, 17),
        GUNLANCE: (34, 16),
        BOW: (33, 31),
        DUAL: (34, 17),
        HORN: (33, 16),
        GLAIVE: (34, 15),
        CHARGE: (34, 17),
    }.get(kind, (33, 15))
    models = table(tables / f"{stem}BaseData.w{code}d", base_width)
    levels = table(tables / f"{stem}LevelData.w{code}d", level_width)
    insects = table(tables / "insectData.isd", 47) if kind == GLAIVE else None
    # Three (name, description) pairs per model, including model zero.
    labels = messages(nx / "chS/table" / f"{stem}MsgData_chS.gmd", 6 * len(models))[::2]
    create = {}
    for row in table(tables / f"weaponCreateW{code}.wcd", 38):
        level, model = unpack_from("<HH", row)
        create[model, level] = materials(row, 6, 4)
    process = {
        unpack_from("<HH", r): materials(r, 4, 3) for r in table(tables / f"weaponProcessW{code}.wpd", 32)
    }

    entries, weapons, recipes = {}, {}, {}
    for row in levels:
        model, level = row[4:6]
        if model == 0:
            continue
        base = models[model]
        normal, limit, rarity = base[9:12]
        end = normal + limit
        # Rare 8–10 and five-stage deviants start in G. Others enter after the cap.
        first = 1 if 7 <= rarity < 10 or (rarity == 10 and end == 5) else normal + 1
        if level < first:
            continue
        group = f"g_{kind}_{model}"
        key = f"{group}_{level}"
        if level == first:
            entries[model] = key, level
            product = {"kind": "craft", "equipment": key}
        else:
            product = {"kind": "derive", "from": f"{group}_{level - 1}", "into": key}
        phase = 0 if level == first else 2 if level == end else 1
        name = labels[3 * model + (2 if level == end else int(level >= normal))]
        weapons[key] = {"name": name, "group": group, **equipment(kind, base, row, phase, insects)}
        source = (model, level)
        direct = source in create
        recipes[f"make_{key}"] = {
            "cost": {
                "money": fee(base, level, first, direct),
                "materials": create[source] if direct else process[source],
            },
            "product": product,
        }

    # The last five (unlock level, target model) pairs branch before G rank.
    # Reconnect the first retained nodes, keeping each direct craft available.
    children = {m: [n for n in models[m][-9::2] if n] for m in entries}
    targets = {n for branch in children.values() for n in branch}
    groups = {}

    def add_line(model, parent=None):
        key, level = entries[model]
        group = weapons[key]["group"]
        groups[group] = {"name": labels[3 * model], "order": len(groups) + 1}
        if parent is not None:
            # GU charges the target's base price. Use G materials even when
            # the original branch led to a low- or high-rank weapon.
            (price,) = unpack_from("<I", models[model], 12)
            recipes[f"branch_{key}"] = {
                "cost": {"money": price, "materials": process[model, level]},
                "product": {"kind": "derive", "from": parent, "into": key},
            }
        # Keep descendants together so separate forks never share a lane.
        for child in children[model]:
            add_line(child, key)

    for model in entries:
        if model not in targets:
            add_line(model)
    return {"groups": groups, "equipment": weapons, "recipes": recipes}
