#!/usr/bin/env python3
"""Contact sheet: for each theme, its local reference images beside the render.

    sheet.py [theme ...]      -> scenes/_shots/sheet.png   (render first with tools/render.sh)
"""
import sys
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
W, H = 300, 188
themes = sys.argv[1:] or sorted(p.parent.name for p in ROOT.glob("*/scene.json"))
rows = []
for t in themes:
    row = Image.new("RGB", (W * 3 + 640 + 8, H * 2 + 12), "#202020")
    refs = sorted((ROOT / t / "reference").glob("*.jpg"))[:6]
    for i, f in enumerate(refs):
        row.paste(Image.open(f).convert("RGB").resize((W, H)), ((i % 3) * (W + 2) + 2, (i // 3) * (H + 2) + 2))
    shot = ROOT / "_shots" / f"{t}.png"
    if shot.exists():
        row.paste(Image.open(shot).convert("RGB").resize((640, 400)), (W * 3 + 8, 6))
    ImageDraw.Draw(row).text((8, 8), t, fill="white")
    rows.append(row)
sheet = Image.new("RGB", (rows[0].width, sum(r.height for r in rows)))
y = 0
for r in rows:
    sheet.paste(r, (0, y)); y += r.height
out = ROOT / "_shots" / "sheet.png"
sheet.save(out)
print(out)
