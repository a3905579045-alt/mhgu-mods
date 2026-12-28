"""Check the v1 series manifest against the design and local GU 1.4 armor rows."""

import json
import sys
import unittest
from collections import Counter, defaultdict

from pack_source import CONTENT, read_pack

ROOT = CONTENT.parents[2]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(CONTENT.parent))
from frontier_package import resource_root
from gu_armor import armor_data


class SeriesCatalog(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        html = (ROOT / "docs/design/newtype-armor-effects.html").read_text(encoding="utf-8")
        data = html.split('<script id="db" type="application/json">', 1)[1].split("</script>", 1)[0]
        cls.design = json.loads(data)
        cls.pack = read_pack(CONTENT / "armor.yaml")
        cls.series = cls.pack["definitions"]["series"]
        cls.skills = read_pack(CONTENT / "skills.yaml")["definitions"]["skills"]
        nx = resource_root(None, "MHGU_ROMFS") / "nativeNX"
        cls.armor = armor_data(nx, CONTENT / "armor/stats")

    def test_members(self):
        self.assertEqual(self.pack["manifest"], {"namespace": "armor", "version": 1})
        forms = defaultdict(list)
        equipment = self.armor["equipment"]
        for key, piece in equipment.items():
            label = self.armor["groups"][piece["group"]]["name"]
            # GU uses a half-width middle dot. Keep both sexes even for identical labels.
            forms[label.rstrip("αβ").replace("･", "·")].append(key)

        self.assertEqual(len(self.series), 48)
        seen = set()
        for row in self.design["single"] + self.design["double"]:
            name = row["name"]
            with self.subTest(series=name):
                scope = row.get("scope", name).split("、")
                self.assertFalse(set(scope) - forms.keys())
                expected = [key for form in scope for key in forms[form]]
                first = min(equipment[key]["model"]["row"] for key in expected)
                entry = self.series[f"s{first}"]
                self.assertEqual(entry["name"], name)
                self.assertCountEqual(entry["members"], expected)
                self.assertTrue(seen.isdisjoint(expected))
                seen.update(expected)
        self.assertEqual(len(seen), 800)

    def test_tiers(self):
        ordinary = {
            "火龙": {"critical_element": 1},
            "怒食恐暴龙": {"hasten_recovery": 1},
            "骸龙": {"heroics": 2, "guts": 1},
            "紫毒姬": {"critical_status": 1},
            "铠裂": {"razor_sharp": 1},
        }
        native = {"斩龙": 21, "巨兽": 20, "银火龙": 149, "金火龙": 148}
        bonuses = {entry["name"]: entry["bonuses"] for entry in self.series.values()}
        self.assertEqual(sum(map(len, bonuses.values())), 66)
        for row in self.design["single"] + self.design["double"]:
            name, skill = row["name"], row["skill"]
            with self.subTest(series=name):
                tiers = bonuses[name]
                if "n" in row:
                    self.assertEqual(set(tiers), {row["n"]})
                    self.assertEqual(tiers[row["n"]]["name"], skill)
                else:
                    self.assertEqual(set(tiers), {3, 5})
                    self.assertNotEqual(tiers[3]["description"], tiers[5]["description"])
                    for count, level in zip((3, 4, 5), "ⅠⅠⅡ"):
                        active = tiers[max(n for n in tiers if n <= count)]
                        self.assertEqual(active["name"], skill + level)
                # Only the highest matching tier applies. Each tier must stand on its own.
                for bonus in tiers.values():
                    self.assertTrue(bonus["description"].strip())
                    self.assertFalse(bonus.keys() - {"name", "description", "skills", "reward"})
                    expected = {"native_skills": [native[name]]} if name in native else {}
                    self.assertEqual(bonus.get("reward", {}), expected)
                    self.assertEqual(bonus.get("skills", {}), ordinary.get(name, {}))
                    for key, level in bonus.get("skills", {}).items():
                        self.assertLessEqual(level, self.skills[key]["cap"])

    def test_deviant_base_skills(self):
        self.assertEqual(len(self.design["double"]), 18)
        totals = defaultdict(Counter)
        for piece in self.armor["equipment"].values():
            label = self.armor["groups"][piece["group"]]["name"]
            totals[label].update(piece["stats"].get("skills", {}))

        for row in self.design["double"]:
            for suffix, base in zip("αβ", row["base"], strict=True):
                label = row["name"] + suffix
                with self.subTest(variant=label):
                    actual = [f"{self.skills[k]['name']} {n}" for k, n in totals[label].items()]
                    self.assertCountEqual(actual, base.split("、"))


if __name__ == "__main__":
    unittest.main()
