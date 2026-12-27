"""Exercise the G-rank import against the same local GU tables used for packaging."""

import sys
import unittest
from collections import Counter
from pathlib import Path
from struct import iter_unpack, unpack_from

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from frontier_package import resource_root
from gu_weapons import KINDS, weapon_type


class Weapons(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        nx = resource_root(None, "MHGU_ROMFS") / "nativeNX"
        cls.tables = nx / "table"
        cls.weapons = {}
        cls.recipes = {}
        cls.groups = {}
        for kind in KINDS:
            data = weapon_type(nx, kind)
            cls.weapons.update(data["equipment"])
            cls.recipes.update(data["recipes"])
            cls.groups.update(data["groups"])

    def test_chains(self):
        groups = Counter()
        roots = Counter()
        children = Counter()
        for key, weapon in self.weapons.items():
            group = weapon["group"]
            groups[group] += 1
            recipe = self.recipes["make_" + key]
            cost = recipe["cost"]
            self.assertEqual(cost.keys(), {"money", "materials"})
            self.assertGreater(cost["money"], 0)
            self.assertTrue(1 <= len(cost["materials"]) <= 4)
            self.assertTrue(all(i > 0 and 1 <= q <= 99 for i, q in cost["materials"].items()))
            route = recipe["product"]
            if route["kind"] == "craft":
                self.assertEqual(route["equipment"], key)
                roots[group] += 1
            else:
                self.assertEqual(route["kind"], "derive")
                self.assertEqual(route["into"], key)
                parent = self.weapons[route["from"]]
                self.assertEqual(parent["group"], group)
                children[route["from"]] += 1
                for index, level in parent["stats"].get("sockets", {}).items():
                    self.assertGreaterEqual(weapon["stats"]["sockets"][index], level)
        self.assertEqual(len(self.weapons), 4502)
        self.assertEqual(Counter(groups.values()), {2: 674, 3: 701, 4: 14, 5: 199})
        self.assertEqual(roots, Counter(groups.keys()))
        self.assertEqual(len(children), 2914)

    def test_gu_branches(self):
        # Read the five original (unlock level, target) pairs independently
        # of the importer and check the corresponding G entry on both sides.
        entries = {}
        for key, piece in self.weapons.items():
            if self.recipes["make_" + key]["product"]["kind"] == "craft":
                model = piece["model"]
                entries[model["kind"] - 7, model["row"]] = key

        def order(key):
            return self.groups[self.weapons[key]["group"]]["order"]

        checked = skipped = 0
        for kind in KINDS:
            code = f"{kind:02}"
            base = (self.tables / f"weapon{code}BaseData.w{code}d").read_bytes()
            width = (len(base) - 8) // unpack_from("<I", base, 4)[0]
            rows = [r for (r,) in iter_unpack(f"<{width}s", base[8:])]
            process = (self.tables / f"weaponProcessW{code}.wpd").read_bytes()
            costs = {
                (model, level): {i: n for i, n in iter_unpack("<HB", items) if i}
                for model, level, items in iter_unpack("<HH12s16x", process[8:])
            }
            for parent, row in enumerate(rows):
                for unlock, target in iter_unpack("BB", row[-10:]):
                    if not target:
                        continue
                    if (kind, parent) not in entries:
                        self.assertEqual(row[10], 0)  # No G segment on rusted weapons.
                        skipped += 1
                        continue
                    source, dest = entries[kind, parent], entries[kind, target]
                    self.assertLess(unlock, int(source.rsplit("_", 1)[1]))
                    self.assertLess(order(source), order(dest))
                    level = int(dest.rsplit("_", 1)[1])
                    self.assertEqual(
                        self.recipes["branch_" + dest],
                        {
                            "product": {"kind": "derive", "from": source, "into": dest},
                            "cost": {
                                "money": unpack_from("<I", rows[target], 12)[0],
                                "materials": costs[target, level],
                            },
                        },
                    )
                    checked += 1
        self.assertEqual((checked, skipped), (790, 8))
        self.assertEqual(len(self.recipes), len(self.weapons) + checked)

    def test_entry_costs(self):
        # No category points, substitute materials, or Lv.1 forge surcharge on an upgrade.
        self.assertEqual(
            self.recipes["make_g_0_112_3"],
            {
                "cost": {"money": 52800, "materials": {474: 4}},
                "product": {"kind": "craft", "equipment": "g_0_112_3"},
            },
        )
        self.assertEqual(
            self.recipes["make_g_0_111_1"]["cost"],
            {
                "money": 87000,
                "materials": {1707: 5, 1708: 4, 1711: 3, 333: 3},
            },
        )
        self.assertEqual(
            self.recipes["make_g_0_111_3"]["cost"],
            {
                "money": 174000,
                "materials": {1714: 3, 1713: 1},
            },
        )
        self.assertNotIn("g_0_19_5", self.weapons)
        self.assertEqual(
            [self.weapons[f"g_0_19_{i}"]["stats"] for i in (6, 7, 8)],
            [
                {"attack": 240, "affinity": 35, "sockets": {1: 2, 2: 1}},
                {"attack": 260, "affinity": 40, "sockets": {1: 3, 2: 1}},
                {"attack": 290, "affinity": 40, "sockets": {1: 4, 2: 1}},
            ],
        )

    def test_native_features(self):
        dual = self.weapons["g_11_45_8"]
        self.assertEqual(dual["stats"]["element"], {"ice": 26})
        self.assertEqual(dual["features"]["dual_blades:offhand"], {"poison": 27})
        axe = self.weapons["g_8_39_5"]
        self.assertFalse({"element", "ailment"} & axe["stats"].keys())
        self.assertEqual(axe["features"]["switch_axe:phial"], {"type": 2, "value": 33})
        light = self.weapons["g_6_86_3"]["features"]
        self.assertEqual(light["bowgun:rapid"]["rows"], [2, 5, 7, 53, 27])
        self.assertEqual(light["bowgun:ammo"]["ammo"]["shell_1"], {"capacity": 12, "enabled": 0})
        self.assertEqual(self.weapons["g_0_123_3"]["features"]["native:special"]["skill"], 3)
        named = [w for w in self.weapons.values() if w["features"].get("native:special", {}).get("named")]
        self.assertEqual(len(named), 995)
        self.assertTrue(all("sockets" not in w["stats"] for w in named))

    def test_kinsects(self):
        insects = {
            key: w["features"]["insect_glaive:kinsect"]
            for key, w in self.weapons.items()
            if w["model"]["kind"] == 20
        }
        self.assertEqual(len(insects), 234)
        fixed = {
            58: (24, 17, 6, 8, 13, [0, 0, 0, 0, 0]),
            59: (23, 16, 7, 13, 7, [16, 0, 0, 0, 0]),
            60: (25, 18, 13, 6, 8, [0, 0, 20, 0, 0]),
        }
        for model, values in fixed.items():
            for level in (4, 5):
                insect = insects.pop(f"g_13_{model}_{level}")
                self.assertNotIn("id", insect)
                self.assertEqual(
                    tuple(
                        insect[k]
                        for k in (
                            "base",
                            "level",
                            "power",
                            "stamina",
                            "speed",
                            "elements",
                        )
                    ),
                    values,
                )
        for insect in insects.values():
            self.assertIn(insect["base"], (1, 12))
            self.assertEqual(insect["id"], insect["base"])
            self.assertEqual(insect["level"], 1)


if __name__ == "__main__":
    unittest.main()
