"""Check the v1 series manifest against the design and local GU 1.4 armor rows."""

import json
import sys
import unittest
from collections import Counter, defaultdict
from itertools import product

from pack_source import CONTENT, read_pack

ROOT = CONTENT.parents[2]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(CONTENT.parent))
from frontier_package import resource_root
from gu_armor import SLOTS, armor_data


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
        native = {"斩龙": 21, "巨兽": 20, "银火龙": 149, "金火龙": 148, "阁螳螂": 23}
        bonuses = {entry["name"]: entry["bonuses"] for entry in self.series.values()}
        self.assertEqual(sum(map(len, bonuses.values())), 67)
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
                    labels = (skill, row["skill5"]) if "skill5" in row else (skill + "Ⅰ", skill + "Ⅱ")
                    for count, label in ((3, labels[0]), (4, labels[0]), (5, labels[1])):
                        active = tiers[max(n for n in tiers if n <= count)]
                        self.assertEqual(active["name"], label)
                # Only the highest matching tier applies. Each tier must stand on its own.
                for bonus in tiers.values():
                    self.assertTrue(bonus["description"].strip())
                    self.assertFalse(bonus.keys() - {"name", "description", "skills", "reward"})
                    expected = {"native_skills": [native[name]]} if name in native else {}
                    self.assertEqual(bonus.get("reward", {}), expected)
                    self.assertEqual(bonus.get("skills", {}), ordinary.get(name, {}))
                    for key, level in bonus.get("skills", {}).items():
                        self.assertLessEqual(level, self.skills[key]["cap"])

    def test_deviant_stats(self):
        deviants = [row for row in self.design["double"] if "beast" in row]
        self.assertEqual(len(deviants), 18)
        bonuses = {entry["name"]: entry["bonuses"] for entry in self.series.values()}
        bow_only = {"bow_charge_plus", "poison_coating", "blast_coating"}
        forms = defaultdict(dict)
        for piece in self.armor["equipment"].values():
            label = self.armor["groups"][piece["group"]]["name"]
            forms[label][piece["slot"]] = piece["stats"]

        for row in deviants:
            name = row["name"]
            for suffix, base in zip("αβ", row["base"], strict=True):
                label = name + suffix
                with self.subTest(variant=label):
                    totals = Counter()
                    layout = []
                    for part, slot in zip("头身腕腰脚", SLOTS, strict=True):
                        stats = forms[label][slot]
                        totals.update(stats["skills"])
                        levels = stats.get("sockets", {}).values()
                        layout.append(part + ("".join("—①②③④"[n] for n in levels) or "—"))
                    actual = [f"{self.skills[k]['name']} {n}" for k, n in totals.items()]
                    self.assertCountEqual(actual, base.split("、"))
                    self.assertFalse(totals.keys() & bow_only)
                    self.assertEqual(" ".join(layout), row["sockets"])

            # Any mix of the two variants must fit under the caps, including tier II.
            for mix in product("αβ", repeat=len(SLOTS)):
                totals = Counter(bonuses[name][5].get("skills", {}))
                for slot, suffix in zip(SLOTS, mix):
                    totals.update(forms[name + suffix][slot]["skills"])
                for skill, level in totals.items():
                    self.assertLessEqual(level, self.skills[skill]["cap"], (name, mix, skill))


if __name__ == "__main__":
    unittest.main()
