"""Build Newtype independently of Classic's equipment scanner and content packs."""

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from gu_weapons import write_weapons

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parents[1]
sys.path.insert(0, str(REPO / "tools"))
from frontier_package import build_forge, resource_root, stage_overlay


def compile_content(output: Path, romfs: Path):
    with tempfile.TemporaryDirectory() as tmp:
        content = shutil.copytree(ROOT / "content", Path(tmp) / "content")
        write_weapons(romfs, content / "weapons")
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

    return stage_overlay(ROOT / "dist/equipment-newtype", populate)


if __name__ == "__main__":
    print(package())
