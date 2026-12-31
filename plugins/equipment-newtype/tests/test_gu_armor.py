"""Check v1 armor, including authored crafts and socket grades, against GU 1.4."""

import sys
import unittest
from collections import Counter
from itertools import accumulate
from pathlib import Path
from struct import iter_unpack, unpack_from

import yaml

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from frontier_package import resource_root
from gu_armor import armor_data

SLOTS = ("head", "chest", "arms", "waist", "legs")
ELEMENTS = ("fire", "water", "thunder", "ice", "dragon")
SUFFIXES = {(1, 0): "α", (0, 1): "β", (1, 1): ""}
EVENT_TICKETS = set(range(2900, 2977)) | {1834, 1835, 1836}


def price(row, target):
    # GU 6F53E4 and CF5C8. Target is the original one-based GU level.
    (base,) = unpack_from("<I", row, 17)
    if target == 1:
        return 2 * base
    if target > 10:
        # The twelve original deviants enter at the first limit-break step.
        scale = (7 * base + 8 * ((25000 - base) // 7)) // 10
        fee = 27440 + scale * (target - 10) ** 2 // 25
    else:
        start = 100 + base // 5
        end = 3920 * min(row[103] + 1, 10)
        fee = start + (end - start) * (target - 1) ** 2 // (row[104] + row[105] - 1) ** 2
    return fee // 10 * 10


class Armor(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        nx = resource_root(None, "MHGU_ROMFS") / "nativeNX"

        def rows(file, width):
            data = (nx / "table" / file).read_bytes()
            return [row for (row,) in iter_unpack(f"<{width}s", data[8:])]

        cls.series = rows("armorSeriesData.asd", 127)
        cls.curves = rows("armorBuildData.abd", 20)
        gmd = (nx / "chS/table/armorSeriesData_chS.gmd").read_bytes()
        # The GMD header is followed by the table name, then ten strings per series.
        cls.names = gmd[40:].decode().split("\0")[1:]
        cls.create = {
            (i, part): row
            for part in range(5)
            for row in rows(f"armorCreateA0{part}.acrd", 42)
            for i in unpack_from("<4H", row)
            if i
        }
        cls.process = {
            (i, unpack_from("<H", row, 8)[0]): row
            for row in rows("armorProcessA00.apd", 38)
            for i in unpack_from("<4H", row)
            if i
        }
        cls.parts = {
            f"a{i}_{part}": (i, part)
            for i, row in enumerate(cls.series)
            if 7 <= row[103] <= 10
            for part, enabled in enumerate(row[6:11])
            if enabled
        }

        content = Path(__file__).resolve().parents[1] / "content/armor"
        data = armor_data(nx, content / "stats")
        with (content / "recipes.yaml").open(encoding="utf-8") as source:
            authored = yaml.safe_load(source)["recipes"]
        if duplicates := data["recipes"].keys() & authored.keys():
            raise ValueError(f"duplicate armor recipes: {sorted(duplicates)}")
        cls.authored = set(authored)
        (cls.item_count,) = unpack_from("<I", (nx / "table/itemData.itm").read_bytes(), 4)
        cls.groups = data["groups"]
        cls.equipment = data["equipment"]
        cls.recipes = data["recipes"] | authored

    def test_pieces(self):
        self.assertEqual(len(self.parts), 2536)
        self.assertEqual(len(self.equipment), 2536)
        self.assertEqual(len(self.groups), 543)
        variants = Counter()
        sockets = Counter()
        for key, (i, part) in self.parts.items():
            row = self.series[i]
            # Use Lv.2 links when GU has no creation row for this part.
            # A record can link two pairs, e.g. 940 pairs with 938, not 939.
            links = self.create.get((i, part)) or self.process[i, 2]
            (blade,) = (
                j
                for j in unpack_from("<4H", links)
                if j and self.series[j][13:15] == row[13:15] and self.series[j][15]
            )
            source = self.series[blade]
            item = self.equipment[key]
            suffix = SUFFIXES[tuple(row[15:17])]
            variants[suffix] += 1
            self.assertEqual(item["name"], self.names[10 * blade + part] + suffix, key)
            self.assertEqual(item["slot"], SLOTS[part], key)
            self.assertEqual(item["model"], {"kind": part + 1, "row": i}, key)
            group = self.groups[item["group"]]
            self.assertEqual(group["order"], unpack_from("<H", row, 4)[0], key)
            self.assertEqual(group["name"], group["name"].rstrip("αβ") + suffix, key)

            last = source[104] + source[105]
            increments = self.curves[source[107]][: last - 1]
            levels = list(accumulate(increments, initial=source[106]))
            if last == 15:
                levels = levels[10:]
            stats = {
                "defense": levels[0],
                "resistances": dict(zip(ELEMENTS, unpack_from("<5b", source, 23))),
            }
            actual = item["stats"]
            self.assertEqual(actual["defense"], stats["defense"], key)
            self.assertEqual(actual["resistances"], stats["resistances"], key)
            holes = actual.get("sockets", {})
            sockets[len(holes)] += 1
            if row[103] == 10:  # Rarity 11 deviants have authored sockets.
                self.assertLessEqual(len(holes), 2, key)
                self.assertEqual(list(holes.values()), sorted(holes.values(), reverse=True), key)
            else:
                self.assertEqual(len(holes), row[108 + part], key)
            self.assertTrue(all(1 <= level <= 4 for level in holes.values()), key)
            self.assertLessEqual(list(holes.values()).count(4), 1, key)
            self.assertTrue(holes or actual.get("skills"), key)
            growth = [
                [{"stat": "defense", "operations": [{"op": "Add", "value": n - levels[0]}]}]
                for n in levels[1:]
            ]
            self.assertEqual(item["armor_growth"], growth, key)
        self.assertEqual(variants, {"α": 1255, "β": 1255, "": 26})
        self.assertEqual(sockets, {0: 491, 1: 1321, 2: 651, 3: 73})

    def test_recipes(self):
        self.assertEqual(len(self.authored), 36)
        self.assertEqual(
            Counter(r["product"]["kind"] for r in self.recipes.values()),
            {"craft": 2536, "upgrade_armor": 13706},
        )
        costs = {}
        for name, recipe in self.recipes.items():
            product = recipe["product"]
            key = product["equipment"]
            level = product.get("level", 0)
            expected = {"kind": "craft", "equipment": key}
            if level:
                expected = {"kind": "upgrade_armor", "equipment": key, "level": level}
            self.assertEqual(product, expected)
            authored = level == 0 and self.parts[key] not in self.create
            self.assertEqual(name in self.authored, authored, key)
            self.assertNotIn((key, level), costs)
            costs[key, level] = recipe["cost"]
        # GU ARM quotes for a normal set and both deviant entry paths.
        for key, fees in {
            "a917_0": [21600, 3580, 7540, 14140, 23390, 35280],
            "a628_0": [27720, 28590, 30020, 32040, 34630],
            "a1119_0": [24480, 4830, 11710, 23160, 39200],
        }.items():
            self.assertEqual([costs[key, n]["money"] for n in range(len(fees))], fees, key)

        counts = Counter()
        for key, (i, part) in self.parts.items():
            row = self.series[i]
            first = 11 if 617 <= i <= 640 else 1
            for level, target in enumerate(range(first, row[104] + row[105] + 1)):
                if target == 1 and (i, part) not in self.create:
                    cost = costs[key, 0]
                    self.assertEqual(cost.keys(), {"money", "materials"}, key)
                    self.assertEqual(cost["money"], price(row, 1), key)
                    materials = cost["materials"]
                    self.assertIsInstance(materials, dict, key)
                    self.assertTrue(1 <= len(materials) <= 4, key)
                    for item, qty in materials.items():
                        self.assertIs(type(item), int, key)
                        self.assertIs(type(qty), int, key)
                        self.assertIn(item, range(1, self.item_count), key)
                        self.assertIn(qty, range(1, 100), key)
                    counts["authored"] += 1
                    continue
                if target == 1:
                    slots = iter_unpack("<HBx", self.create[i, part][10:26])
                else:
                    slots = iter_unpack("<HB", self.process[i, target][10:22])
                materials = {item: qty for item, qty in slots if item}
                self.assertTrue(materials, (key, level))
                expected = {"materials": materials, "money": price(row, target)}
                self.assertEqual(costs.get((key, level)), expected, (key, level))
                if level:
                    continue
                if first == 11:
                    counts["old deviants"] += 1
                elif 1108 <= i <= 1119:
                    counts["new deviants"] += 1
                else:
                    counts["event" if EVENT_TICKETS & materials.keys() else "regular"] += 1
        self.assertEqual(
            counts,
            {
                "regular": 2220,
                "event": 100,
                "old deviants": 120,
                "new deviants": 60,
                "authored": 36,
            },
        )


if __name__ == "__main__":
    unittest.main()
