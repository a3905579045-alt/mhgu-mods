"""Regenerate the bundled OFL 1.1 face, independently of the plugin build.

    python3 plugins/equipment-newtype/fonts/generate.py SourceHanSans.ttc.zip

Uses fontTools 4.66.0 and Adobe Source Han Sans 2.004 (Super OTC, face 17).
Supply the original .ttc or its zip. The plugin only needs the resulting OTF.
"""

import argparse
import hashlib
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.t2CharStringPen import T2CharStringPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

HERE = Path(__file__).resolve().parent
TTC_SHA256 = "e7d21914e6426157fda3f40dbd53df643dd2e5b9bce6e58790d76d666d89a538"
POSTSCRIPT = "NewtypeSansSC-Medium"
FAMILY = "Newtype Sans SC"
FULL = FAMILY + " Medium"


def repertoire():
    # Include dynamic inventory names, not just the labels in one UI snapshot.
    for start, stop in [
        (0x20, 0x7F),
        (0xA0, 0x100),
        (0x370, 0x500),
        (0x2000, 0x2800),
        (0x3000, 0x3100),
        (0xFF01, 0xFFF0),
    ]:
        yield from range(start, stop)
    for c in range(0x4E00, 0xA000):
        if chr(c).encode("gb2312", "ignore"):
            yield c
    # The GU chS item table includes two characters outside GB 2312.
    yield from map(ord, "廻鲹")
    yield from map(
        ord,
        "龍獵裝備鍛造鐵劍鎚砲銃槍弓斬雙鋒銳護鎧飾鑲嵌會擊傷屬戰術發動體級狀態組變換選擇",
    )


def advance(c):
    # Match the canvas's full-width cells and three Latin widths.
    if c >= 128 or chr(c) in "WM@%":
        return 1000
    return 400 if chr(c) in " .,:il!|" else 600


def symbol(pen, c):
    # Two UI pictograms absent from the source face. Coordinates are in em/1000.
    if c == "✧":

        def star(radius, waist):
            points = []
            quadrant = [(0, radius), (waist, waist)]
            for _ in range(4):
                points.extend(quadrant)
                quadrant = [(y, -x) for x, y in quadrant]
            return points

        # Wind the counter in the opposite direction.
        paths = [star(450, 135), [(-x, y) for x, y in star(245, 78)]]
    else:  # ⛶
        corner = [(100, 400), (420, 400), (420, 80), (330, 80), (330, 310), (100, 310)]
        paths = []
        for _ in range(4):
            paths.append(corner)
            corner = [(y, -x) for x, y in corner]
    for path in paths:
        pen.moveTo((500 + path[0][0], 380 + path[0][1]))
        for x, y in path[1:]:
            pen.lineTo((500 + x, 380 + y))
        pen.closePath()
    return 50 if c == "✧" else 80


def generate(path):
    if path.suffix.lower() == ".zip":
        with ZipFile(path) as archive:
            data = archive.read("SourceHanSans.ttc")
    else:
        data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != TTC_SHA256:
        raise ValueError("expected Adobe SourceHanSans.ttc 2.004")
    src = TTFont(BytesIO(data), fontNumber=17, lazy=True)
    license_text = (HERE / "OFL.txt").read_text(encoding="utf-8")
    if not license_text.startswith(src["name"].getDebugName(0)):
        raise ValueError("copyright does not match the source font")

    # Flatten CID/subroutine outlines to a single CFF1 face for stb_truetype.
    glyphs = src.getGlyphSet()
    source = src.getBestCmap()
    cmap = {
        c: f"uni{c:04X}"
        for c in sorted(set(repertoire()))
        if c in source or chr(c) in "✧⛶"
    }
    outlines, metrics = {}, {}
    for c, name in [(0, ".notdef"), *cmap.items()]:
        width = advance(c) if c else 1000
        pen = T2CharStringPen(width, None)
        if chr(c) in "✧⛶":
            bearing = symbol(pen, chr(c))
        else:
            original = source[c] if c else ".notdef"
            old, left = src["hmtx"][original]
            scale = min(1, width / max(1, old))
            dx = (width - old * scale) / 2
            glyphs[original].draw(TransformPen(pen, (scale, 0, 0, 1, dx, 0)))
            bearing = round(left * scale + dx)
        outlines[name] = pen.getCharString()
        metrics[name] = width, bearing

    font = FontBuilder(1000, isTTF=False)
    font.font.recalcTimestamp = False
    font.setupHead(
        created=src["head"].created, modified=src["head"].modified, unitsPerEm=1000
    )
    font.setupGlyphOrder(list(outlines))
    font.setupCharacterMap(cmap)
    font.setupCFF(
        POSTSCRIPT,
        {"FullName": FULL, "FamilyName": FAMILY, "Weight": "Medium"},
        outlines,
        {},
    )
    font.setupHorizontalMetrics(metrics)
    # ImGui scales to hhea ascent minus descent. Use the source's 1000-unit
    # typographic line instead of its much taller 1448-unit default line.
    font.setupHorizontalHeader(ascent=880, descent=-120)
    font.setupOS2(
        sTypoAscender=880,
        sTypoDescender=-120,
        usWeightClass=500,
        usWinAscent=1160,
        usWinDescent=288,
        fsType=0,
    )
    font.setupNameTable(
        {
            0: src["name"].getDebugName(0),
            1: FAMILY,
            2: "Medium",
            3: "1.000;" + POSTSCRIPT,
            4: FULL,
            5: "Version 1.000",
            6: POSTSCRIPT,
            10: "Modified subset of Source Han Sans SC Medium 2.004 for Newtype.",
            13: license_text,
            14: src["name"].getDebugName(14),
        }
    )
    font.setupPost()
    output = HERE / (POSTSCRIPT + ".otf")
    font.save(output)
    print(f"{output.name}: {len(cmap)} characters, {output.stat().st_size} bytes")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    generate(parser.parse_args().source)
