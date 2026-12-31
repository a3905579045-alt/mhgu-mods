"""Build Newtype independently of Classic's equipment scanner and content packs."""

import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import yaml

from gu_armor import armor_data
from gu_weapons import KINDS, weapon_type

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parents[1]
sys.path.insert(0, str(REPO / "tools"))
from frontier_package import EFFECT, build_forge, resource_root, stage_overlay, unpack_arc


def write_definitions(path: Path, definitions: dict):
    with path.open("x", encoding="utf-8") as target:
        yaml.safe_dump(definitions, target, allow_unicode=True, sort_keys=False)


def compile_content(output: Path, romfs: Path):
    with tempfile.TemporaryDirectory() as tmp:
        content = shutil.copytree(ROOT / "content", Path(tmp) / "content")
        nx = romfs / "nativeNX"
        for kind in KINDS:
            write_definitions(content / f"weapons/g_{kind:02}.yaml", weapon_type(nx, kind))
        write_definitions(content / "armor/g.yaml", armor_data(nx, content / "armor/stats"))
        for source in sorted(content.glob("*.yaml")):
            subprocess.run(
                [
                    "cargo",
                    "run",
                    "--quiet",
                    "--manifest-path",
                    "crates/equipment-newtype-core/Cargo.toml",
                    "--example",
                    "compile",
                    "--",
                    source,
                    output / source.with_suffix(".ntc").name,
                ],
                check=True,
                cwd=REPO,
            )


def compile_armor_fx(nx: Path, romfs: Path):
    # Load only the equipped series. Loose PEL dependencies can be released
    # with their last GU unit, unlike a process-lifetime registered archive.
    with tempfile.TemporaryDirectory() as tmp:
        archive = Path(tmp) / "armor.arc"
        subprocess.run(
            [
                "cargo", "run", "--quiet", "--locked", "--release",
                "--manifest-path", "tools/mhgu-viewer/Cargo.toml",
                "--example", "armor_fx", "--", "--game", archive,
            ],
            check=True,
            cwd=REPO,
            env={**os.environ, "MHGU_ROMFS": str(romfs)},
        )
        unpack_arc(archive, nx, "effect/nt_armor/", EFFECT)


def stage_models(source: Path, nx: Path):
    # Only the provider's own namespace. Other plugins can supply their own
    # archives without copying them into this overlay.
    for archive in sorted((source / "arc/newtype").rglob("*.arc")):
        if archive.is_file():
            target = nx / archive.relative_to(source)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(archive, target)


def package():
    romfs = resource_root(None, "MHGU_ROMFS")
    build_forge(ROOT)

    def populate(nx):
        plugins = nx / "plugins"
        plugins.mkdir()
        shutil.copy2(ROOT / "equipment_newtype.nro", plugins / "equipment_newtype.nro")
        output = nx / "equipment-newtype"
        output.mkdir()
        compile_content(output, romfs)
        compile_armor_fx(nx, romfs)
        stage_models(ROOT, nx)

    return stage_overlay(ROOT / "dist/equipment-newtype", populate)


if __name__ == "__main__":
    print(package())
