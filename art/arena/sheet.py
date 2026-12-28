"""Joins a folder of preview shots into one sheet.png. Needs Pillow.

sheet.py folder
"""

import glob
import os
import sys

from PIL import Image

folder = sys.argv[1]
files = sorted(glob.glob(os.path.join(folder, "*_*.png")))
over = [f for f in files if f.endswith("_overview.png")]
rest = [f for f in files if f not in over]
W, H = 900, 405
big = [Image.open(f).convert("RGB") for f in over]
big = [im.resize((W * 2, im.height * W * 2 // im.width), Image.LANCZOS) for im in big]
rows = (len(rest) + 1) // 2
sheet = Image.new("RGB", (W * 2, rows * H + sum(im.height for im in big)), (8, 8, 20))
for i, f in enumerate(rest):
    sheet.paste(Image.open(f).convert("RGB").resize((W, H), Image.LANCZOS), ((i % 2) * W, (i // 2) * H))
y = rows * H
for im in big:
    sheet.paste(im, (0, y))
    y += im.height
sheet.save(os.path.join(folder, "sheet.png"), optimize=True)
print("SHEET", os.path.join(folder, "sheet.png"))
