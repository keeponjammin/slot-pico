"""Cuts slot's floppy assets (assets/floppy_*.png, 300x314) out of the Gemini renders.

usage: python tools/floppy_cart.py SOURCES assets

SOURCES holds the 2016x2112 renders, on white, which are not kept in the repo:
"metal shutter.jpg", the closed floppy with a brushed-metal shutter; "without
shutter.jpg", the same with its shutter gone; and "floppy inside gen.jpg", the
floppy opened. The measurements below are theirs."""
import sys
from collections import deque
import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageFilter


SRC, OUT = sys.argv[1], sys.argv[2]
W, H = 300, 314
im = Image.open(f"{SRC}/metal shutter.jpg").convert("RGB")
SW, SH = im.size
s = W / SW

# Background: the white connected to the border.
L = im.convert("L")
lp = L.load()
bg = Image.new("L", (SW, SH), 0)
bp = bg.load()
# Seeded from the whole border: the notches in the top edge hold background too,
# walled off from the corners by the shell.
todo = deque([(x, 0) for x in range(SW)] + [(x, SH - 1) for x in range(SW)]
             + [(0, y) for y in range(SH)] + [(SW - 1, y) for y in range(SH)])
while todo:
    x, y = todo.popleft()
    if x < 0 or y < 0 or x >= SW or y >= SH or bp[x, y] or lp[x, y] < 246:
        continue
    bp[x, y] = 255
    todo.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)])
alpha = bg.point(lambda v: 255 - v)

# The shell: grey, the plastic brought to 128 (it is 141 here), for slot's overlay tint.
grey = L.point(lambda v: min(255, round(v * 128 / 141)))
neutral = Image.merge("RGBA", (grey, grey, grey, alpha)).resize((W, H), Image.LANCZOS)
neutral.save(f"{OUT}/floppy_neutral.png")

# The shutter: its rounded box less its hole, in its own metal colours.
SHUTTER = (500, 0, 1634, 678)
HOLE = (1212, 97, 1488, 618)
m = Image.new("L", (SW, SH), 0)
d = ImageDraw.Draw(m)
d.rounded_rectangle((SHUTTER[0], SHUTTER[1] - 60, SHUTTER[2], SHUTTER[3]), radius=40, fill=255)
d.rounded_rectangle(HOLE, radius=10, fill=0)
r, g, b = im.split()
# Never outside the disk: the background beside the shutter stays out.
m = ImageChops.multiply(m, alpha)
shutter = Image.merge("RGBA", (r, g, b, m)).resize((W, H), Image.LANCZOS)
shutter.save(f"{OUT}/floppy_shutter.png")

PAPER = (212, 935, 1806, 2021)
lab = [round(v * s) for v in PAPER]
print("label rect at 300x314: x", lab[0] + 1, "y", lab[1] + 1, "w", lab[2] - lab[0] - 2, "h", lab[3] - lab[1] - 2)
print("shutter box", [round(v * s) for v in SHUTTER], "hole", [round(v * s) for v in HOLE])

# The inside, from "floppy inside gen.jpg": Gemini's paint-over of the reference
# tools/floppy_reference.py draws, the floppy opened with its disk in its bottom
# half. Two layers: the bottom half in grey (slot tints it), shown when a floppy
# opens and behind a clear shell, and the disk over it on its own, which also
# shows through the opening as the shutter slides away.
DISK = (1005, 1012, 946)         # in the render: the cookie's centre and radius
inside = Image.open(f"{SRC}/floppy inside gen.jpg").convert("RGB")
assert inside.size == (SW, SH), inside.size
rgb = np.asarray(inside, np.float32)
# Gemini drew the shell a little small: its bottom edge at y 2028 and its right
# at x 1995, where the closed one's are at 2110 and 2016. Only the wall's outer
# ledge is stretched to meet them, below and right of the disk and its guide.
def ledge(n, start, edge, to):
    idx = np.arange(n, dtype=np.float32)
    past = idx > start
    idx[past] = start + (idx[past] - start) * (edge - start) / (to - start)
    return np.clip(idx.round().astype(int), 0, n - 1)
rgb = rgb[ledge(SH, 1975, 2028, 2110)][:, ledge(SW, 1960, 1995, 2016)]
lum = rgb.mean(axis=2)
ys, xs = np.mgrid[0:SH, 0:SW].astype(np.float32)
rr = np.hypot(xs - DISK[0], ys - DISK[1])
del xs, ys
# Its own outline as well as the closed one's: open, the shell is lower where
# the shutter stood, and its notches are its own. The hub's holes stay as painted, with the light behind
# them and the shadow of their walls.
own = Image.new("L", (SW, SH), 0)
op = own.load()
ip = Image.fromarray(lum.round().astype(np.uint8)).load()
todo = deque([(x, 0) for x in range(SW)] + [(x, SH - 1) for x in range(SW)]
             + [(0, y) for y in range(SH)] + [(SW - 1, y) for y in range(SH)])
while todo:
    x, y = todo.popleft()
    if x < 0 or y < 0 or x >= SW or y >= SH or op[x, y] or ip[x, y] < 200:
        continue
    op[x, y] = 255
    todo.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)])
own = np.asarray(own.filter(ImageFilter.MaxFilter(5)), np.float32) / 255
shape = np.asarray(alpha, np.float32) / 255 * (1 - own)

def shrink(rgb, a):
    """To 300x314, premultiplied, so edges keep their own colour."""
    pm = np.dstack([rgb * a[..., None], a * 255]).astype(np.float32)
    small = np.asarray(Image.fromarray(pm[..., :3].clip(0, 255).round().astype(np.uint8)).resize((W, H), Image.LANCZOS), np.float32)
    sa = np.asarray(Image.fromarray(pm[..., 3].round().astype(np.uint8)).resize((W, H), Image.LANCZOS), np.float32)
    col = np.where(sa[..., None] > 0, small * 255 / np.maximum(sa[..., None], 1), 0)
    return Image.fromarray(np.dstack([col.clip(0, 255), sa]).round().astype(np.uint8), "RGBA")

# The bottom half in grey, its plastic brought to 112: a shade under the
# outside's 128, as the inside of a shell is in its own shadow.
plastic = (shape > 0.99) & (rr > DISK[2] + 60) & (lum > 90) & (lum < 200)
grey = lum * 112 / np.median(lum[plastic])
shrink(np.dstack([grey] * 3), shape).save(f"{OUT}/floppy_interior.png")

# The disk: inside its edge, in its own colours.
cut = np.clip(DISK[2] - rr + 0.5, 0, 1)
shrink(rgb, cut).save(f"{OUT}/floppy_disk.png")
print("disk at 300x314: centre", (round(DISK[0] * s, 1), round(DISK[1] * s, 1)), "radius", round(DISK[2] * s, 1))

# The shell with its shutter slid away, for the shutter's opening: from the
# render without a shutter, its track filled with plain plastic (its own
# opening was not one a disk has), and a clean opening cut where the
# shutter's hole lands once it has slid SLIDE to the left.
SLIDE = 46                       # at 300x314: the shutter's travel in its track
OPENING = (134, 14, 175, 90)     # at 300x314: under the closed shutter's metal
bare = Image.open(f"{SRC}/without shutter.jpg").convert("L")
bp2 = bare.load()
# Its own outline: the background over its track is a light grey, not white.
open_bg = Image.new("L", (SW, SH), 0)
ob = open_bg.load()
todo = deque([(x, 0) for x in range(SW)] + [(x, SH - 1) for x in range(SW)]
             + [(0, y) for y in range(SH)] + [(SW - 1, y) for y in range(SH)])
while todo:
    x, y = todo.popleft()
    if x < 0 or y < 0 or x >= SW or y >= SH or ob[x, y] or bp2[x, y] < 220:
        continue
    ob[x, y] = 255
    todo.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)])
open_alpha = open_bg.point(lambda v: 255 - v)
TRACK = (215, 30, 1680, 725)     # inside the track's edges, in the render
band = [sum(bp2[x, y] for x in range(1150, 1195)) / 45 for y in range(SH)]
for y in range(TRACK[1], TRACK[3]):
    v = round(band[y])
    for x in range(TRACK[0], TRACK[2]):
        bp2[x, y] = v
bare = bare.point(lambda v: min(255, round(v * 128 / 141)))
hole = Image.new("L", (SW, SH), 255)
hd = ImageDraw.Draw(hole)
ox0, oy0, ox1, oy1 = (round(v / s) for v in OPENING)
hd.rounded_rectangle((ox0, oy0, ox1, oy1), radius=16, fill=0)
rim = Image.new("L", (SW, SH), 0)
ImageDraw.Draw(rim).rounded_rectangle((ox0 - 10, oy0 - 10, ox1 + 10, oy1 + 10), radius=24, fill=255)
bare = Image.composite(bare.point(lambda v: round(v * 0.62)), bare, rim)
opened = Image.merge("RGBA", (bare, bare, bare, ImageChops.multiply(open_alpha, hole)))
opened.resize((W, H), Image.LANCZOS).save(f"{OUT}/floppy_open.png")
print("opening", OPENING, "slide", SLIDE)

# The drive's head, from "kop groen.jpg": Gemini's paint-over of
# voor-gemini/kop referentie.png, keyed off its green. Kept at twice slot's
# scale, its frame 52 wide, cropped to the arm and the head; slot shows as
# much of the arm as where the head is needs.
KOP_CROP = (840, 0, 1210, 1935)  # in the render: the arm and its head
KOP_GAP = (1025, 1756)           # in the render: the middle of the head's gap
KOP_SCALE = 52 / (1190 - 857)    # the frame, 333 across in the render, 52 here
kop = np.asarray(Image.open(f"{SRC}/kop groen.jpg").convert("RGB"), np.float32)
kr, kg, kb = kop[..., 0], kop[..., 1], kop[..., 2]
green = kg - np.maximum(kr, kb)
ka = np.clip(1 - (green - 30) / 90, 0, 1)
kop[..., 1] = np.minimum(kg, np.maximum(kr, kb))
x0, y0, x1, y1 = KOP_CROP
kop, ka = kop[y0:y1, x0:x1], ka[y0:y1, x0:x1]
kw, kh = round((x1 - x0) * KOP_SCALE), round((y1 - y0) * KOP_SCALE)
pm = Image.fromarray((kop * ka[..., None]).clip(0, 255).round().astype(np.uint8)).resize((kw, kh), Image.LANCZOS)
sa = np.asarray(Image.fromarray((ka * 255).round().astype(np.uint8)).resize((kw, kh), Image.LANCZOS), np.float32)
col = np.asarray(pm, np.float32) * 255 / np.maximum(sa[..., None], 1)
head = np.dstack([np.where(sa[..., None] > 0, col, 0).clip(0, 255), sa]).round().astype(np.uint8)
Image.fromarray(head, "RGBA").save(f"{OUT}/floppy_head.png")
print("head", (kw, kh), "gap at", (round((KOP_GAP[0] - x0) * KOP_SCALE, 1), round((KOP_GAP[1] - y0) * KOP_SCALE, 1)))
