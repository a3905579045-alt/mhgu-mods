"""Newtype source manifests for the ARM replay fixtures."""

from pathlib import Path

import yaml

CONTENT = Path(__file__).resolve().parents[1] / "content"


def read_pack(source):
    """Load the YAML inputs used to construct and edit replay fixtures."""
    pack = yaml.safe_load(source.read_bytes())
    for path in sorted(source.with_suffix("").glob("*.yaml")):
        if not path.is_file():
            continue
        for table, entries in yaml.safe_load(path.read_bytes()).items():
            dest = pack["definitions"].setdefault(table, {})
            if duplicates := dest.keys() & entries.keys():
                raise ValueError(f"{path}: duplicate {table} IDs {sorted(duplicates)}")
            dest.update(entries)
    return pack


def definitions(name):
    if name == "extended":
        result = {"equipment": {}, "recipes": {}, "groups": {}}
        for slug in ["magnet-spike", "tonfa", "accel-axe"]:
            source = CONTENT.parents[1] / slug / "newtype.yaml"
            pack = read_pack(source)["definitions"]
            for field in result:
                result[field].update(pack[field])
        return result
    return read_pack(CONTENT / f"{name}.yaml")["definitions"]


def tuning(*keys):
    source = {**definitions("weapons")["recipes"], **definitions("extended")["recipes"]}
    products = [source[k]["product"] for k in keys]
    return {p["group"]: p["modifiers"] for p in products}
