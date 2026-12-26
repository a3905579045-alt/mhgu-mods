"""Newtype source manifests for the ARM replay fixtures."""

import subprocess
import tempfile
from functools import cache
from pathlib import Path

import yaml

CONTENT = Path(__file__).resolve().parents[1] / "content"
FIXTURES = Path(__file__).resolve().parent / "fixtures"
EXTENSIONS = ("magnet-spike", "tonfa", "accel-axe")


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


@cache
def compile_pack(source):
    with tempfile.TemporaryDirectory() as directory:
        result = Path(directory) / "pack.ntc"
        subprocess.run(
            [
                "cargo", "run", "--quiet", "--manifest-path",
                "crates/equipment-newtype-core/Cargo.toml", "--example", "compile",
                "--", source, result,
            ],
            check=True,
            cwd=CONTENT.parents[2],
            stdout=subprocess.DEVNULL,
        )
        return result.read_bytes()


def fixture_packs(plugins, weapons):
    yield compile_pack(FIXTURES / "base.yaml")
    if weapons:
        yield weapons if isinstance(weapons, bytes) else compile_pack(FIXTURES / "weapons.yaml")
    for slug in EXTENSIONS:
        if slug in plugins:
            yield compile_pack(FIXTURES / f"{slug}.yaml")


def definitions(name):
    if name == "extended":
        result = {"equipment": {}, "recipes": {}, "groups": {}}
        for slug in EXTENSIONS:
            pack = read_pack(FIXTURES / f"{slug}.yaml")["definitions"]
            for field in result:
                result[field].update(pack[field])
        return result
    pack = read_pack(CONTENT / f"{name}.yaml")["definitions"]
    for table, entries in read_pack(FIXTURES / f"{name}.yaml")["definitions"].items():
        pack.setdefault(table, {}).update(entries)
    return pack


def tuning(*keys):
    source = {**definitions("weapons")["recipes"], **definitions("extended")["recipes"]}
    products = [source[k]["product"] for k in keys]
    return {p["group"]: p["modifiers"] for p in products}
