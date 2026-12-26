"""Build Newtype independently of Classic's equipment scanner and content packs."""

import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parents[1]
sys.path.insert(0, str(REPO / "tools"))
from frontier_package import build_forge, stage_overlay


def package():
    build_forge(ROOT)

    def populate(nx):
        plugins = nx / "plugins"
        plugins.mkdir()
        shutil.copy2(ROOT / "equipment_newtype.nro", plugins / "equipment_newtype.nro")
        output = nx / "equipment-newtype"
        output.mkdir()
        for source in sorted((ROOT / "content").glob("*.yaml")):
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

    return stage_overlay(ROOT / "dist/equipment-newtype", populate)


if __name__ == "__main__":
    print(package())
