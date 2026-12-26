"""Makes the fonts of the editor from those of the site.

A program that draws its own text needs plain TrueType files, one for each
weight, and the site has compressed ones with all weights in one. Needs
fonttools and brotli: python editor/assets/fonts/make.py
"""

from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

HERE = Path(__file__).resolve().parent
SITE = HERE.parents[2] / "site/fonts"
STYLES = {400: "Regular", 600: "SemiBold"}
FONTS = [("archivo", "Archivo", 400), ("archivo", "Archivo", 600), ("jetbrains-mono", "JetBrains Mono", 400)]

for source, family, weight in FONTS:
    font = TTFont(SITE / f"{source}.woff2", recalcTimestamp=False)
    font = instancer.instantiateVariableFont(font, {"wght": weight})
    font.flavor = None
    style = STYLES[weight]
    compact = family.replace(" ", "")
    names = font["name"]
    for record in list(names.names):
        if record.nameID in (16, 17, 21, 22, 25):
            names.removeNames(nameID=record.nameID)
    # Families with more than the four classic styles name the others apart.
    classic = family if weight == 400 else f"{family} {style}"
    texts = {1: classic, 2: "Regular", 4: f"{family} {style}", 6: f"{compact}-{style}"}
    if weight != 400:
        texts |= {16: family, 17: style}
    for number, text in texts.items():
        names.setName(text, number, 3, 1, 0x409)
    font["OS/2"].usWeightClass = weight
    # Text of a program should show the characters that are in it.
    if "GSUB" in font:
        for record in font["GSUB"].table.FeatureList.FeatureRecord:
            if record.FeatureTag in ("calt", "liga"):
                record.Feature.LookupListIndex = []
                record.Feature.LookupCount = 0
    path = HERE / f"{compact}-{style}.ttf"
    font.save(path)
    print(path.name, path.stat().st_size)
