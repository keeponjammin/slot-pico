"""Draws the reference Gemini paints the inside of a floppy from: the closed render
with its top half taken off, the disk lying in the bottom half, seen from straight
above. Same size and framing as the render, so what comes back cuts like it.

usage: python tools/floppy_reference.py SOURCES OUT.png

SOURCES holds "metal shutter.jpg", 2016x2112."""
import sys
from collections import deque

import numpy as np
from PIL import Image, ImageFilter

from floppy_disk import disk

SRC, OUT = sys.argv[1], sys.argv[2]
im = Image.open(f"{SRC}/metal shutter.jpg").convert("RGB")
SW, SH = im.size
k = SW / 300

# The outline: everything but the white connected to the border.
L = im.convert("L")
lp = L.load()
bg = Image.new("L", (SW, SH), 0)
bp = bg.load()
todo = deque([(x, 0) for x in range(SW)] + [(x, SH - 1) for x in range(SW)]
             + [(0, y) for y in range(SH)] + [(SW - 1, y) for y in range(SH)])
while todo:
    x, y = todo.popleft()
    if x < 0 or y < 0 or x >= SW or y >= SH or bp[x, y] or lp[x, y] < 246:
        continue
    bp[x, y] = 255
    todo.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)])
alpha = bg.point(lambda v: 255 - v)

# The shell's wall, about 2 mm thick, along the render's outline.
WALL = 6 * k
reach = np.asarray(alpha.filter(ImageFilter.BoxBlur(WALL)), np.float32) / 255
wall = np.clip((1 - reach) * 6, 0, 1)
wall = np.maximum(wall, 1 - np.asarray(alpha, np.float32) / 255)

# The floor: flat plastic in the render's own grey, a little darker than its
# top face, and in the wall's shadow along the top and left.
src = np.asarray(im, np.float32)
plastic = src[900:1500, 40:150].reshape(-1, 3).mean(axis=0)
floor = np.broadcast_to(plastic * 0.86, src.shape).copy()
shade = np.asarray(alpha.filter(ImageFilter.GaussianBlur(4 * k)), np.float32) / 255
shift = np.zeros_like(shade)
d = int(3 * k)
shift[d:, d:] = shade[:-d, :-d]
floor *= (0.78 + 0.22 * shift)[..., None]
# The wall's top face plain plastic, a little lighter than the floor (the render has
# the shutter there), and a crease where it meets the floor.
out = plastic * 1.08 * wall[..., None] + floor * (1 - wall[..., None])
crease = np.exp(-((wall - 0.5) ** 2) / 0.03)
out *= (1 - 0.3 * crease)[..., None]

# The disk on the floor, with a soft shadow under its bottom right.
dk = disk(SW, SH, k=k, SS=1)
da = np.asarray(dk, np.float32)[..., 3] / 255
drop = Image.fromarray((da * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(2 * k))
drop = np.asarray(drop, np.float32) / 255
ds = np.zeros_like(drop)
ds[d:, d:] = drop[:-d, :-d]
out *= (1 - 0.35 * ds)[..., None]
dc = np.asarray(dk, np.float32)[..., :3]
out = dc * da[..., None] + out * (1 - da[..., None])

a = np.asarray(alpha, np.float32)[..., None] / 255
out = out * a + 255 * (1 - a)
Image.fromarray(np.clip(out, 0, 255).round().astype(np.uint8), "RGB").save(OUT)
print("disk centre", (round(150 * k), round(150 * k)), "radius", round(142 * k))
