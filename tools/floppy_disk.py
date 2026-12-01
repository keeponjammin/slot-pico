"""The magnetic disk of a 3.5" floppy, drawn: the brown cookie and its steel hub.

Lengths are in pixels of the 300x314 floppy, times `k`: k=1 is slot's own
asset, k=6.72 the 2016x2112 renders Gemini works from."""
import numpy as np
from PIL import Image

# At 300x314: the disk's centre and radius, and the hub's.
CX, CY, R, HUB = 150.0, 150.0, 142.0, 40.0
# The spindle's square hole and the drive pin's slot, from the centre.
HOLES = [(-7, -7, 7, 7, 1.5), (13, -27, 25, -3, 1.5)]


def disk(W=300, H=314, k=1.0, SS=4, seed=7):
    rng = np.random.default_rng(seed)
    w, h = W * SS, H * SS
    ys, xs = np.mgrid[0:h, 0:w].astype(np.float32)
    x = (xs + 0.5) / SS - CX * k
    y = (ys + 0.5) / SS - CY * k
    r = np.hypot(x, y)
    th = np.arctan2(y, x)
    del xs, ys
    rgb = np.zeros((h, w, 3), np.float32)
    a = np.zeros((h, w), np.float32)
    Rk = R * k

    # The cookie: dark brown oxide, with the bow-tie sheen concentric tracks
    # throw back under a light from the top left, and faint rings.
    base = np.array([46, 36, 29], np.float32)
    lit = np.array([112, 92, 74], np.float32)
    sheen = np.cos(th - np.radians(-135)) ** 2
    sheen = sheen ** 6 * (0.35 + 0.65 * np.clip((r - 40 * k) / (90 * k), 0, 1))
    rings = rng.normal(0, 1, int(R * 4) + 8)
    rings = np.convolve(rings, np.ones(3) / 3, "same")
    ring = rings[np.clip((r * 4 / k).astype(int), 0, len(rings) - 1)] * 2.2
    kk = (sheen * 0.75)[..., None]
    cookie = base * (1 - kk) + lit * kk + ring[..., None]
    del sheen, kk, ring
    # The outer edge: a thin darker band, and the cut edge catching light.
    edge = np.clip((r - (Rk - 5 * k)) / (5 * k), 0, 1)[..., None]
    cookie = cookie * (1 - 0.35 * edge)
    rim = np.exp(-((r - (Rk - 0.8 * k)) ** 2) / (0.5 * k * k))[..., None] * 0.5
    cookie = cookie * (1 - rim) + np.array([120, 102, 86]) * rim
    on = r < Rk
    rgb[on] = cookie[on]
    a[on] = 1
    del cookie, edge, rim

    # The steel hub the cookie is glued to, seen through its centre hole.
    hub_on = r < HUB * k
    brushed = 168 + 34 * np.cos(2 * (th - np.radians(-45))) + rng.normal(0, 1, (h, w)) * 3
    # An embossed ring, lit on its top left, dark on its bottom right.
    bump = np.exp(-((r - 30 * k) ** 2) / (6.0 * k * k))
    side = np.cos(th - np.radians(-135))
    steel = brushed + bump * side * 30
    # The glue ring where the cookie meets the steel.
    glue = np.clip((r - (HUB - 3) * k) / (3 * k), 0, 1)
    steel = steel * (1 - 0.45 * glue)
    tint = np.array([1.0, 1.01, 1.04], np.float32)
    rgb[hub_on] = (steel[..., None] * tint)[hub_on]
    del brushed, bump, side, steel, glue

    def hole(x0, y0, x1, y1, rad):
        x0, y0, x1, y1, rad = (v * k for v in (x0, y0, x1, y1, rad))
        qx = np.maximum(np.maximum(x0 + rad - x, x - (x1 - rad)), 0)
        qy = np.maximum(np.maximum(y0 + rad - y, y - (y1 - rad)), 0)
        return np.hypot(qx, qy) - rad < 0

    # The spindle's hole and the drive pin's slot: a pressed edge, the hole
    # dark, and a sliver of light on its bottom right wall.
    for x0, y0, x1, y1, rad in HOLES:
        inside = hole(x0, y0, x1, y1, rad)
        lip = hole(x0 - 2, y0 - 2, x1 + 2, y1 + 2, rad + 2) & ~inside
        rgb[lip] = rgb[lip] * 0.72
        rgb[inside] = [24, 22, 21]
        a[inside] = 0.0
        wall = inside & ~hole(x0, y0, x1 - 1.5, y1 - 1.5, rad)
        rgb[wall] = [70, 68, 66]
        a[wall] = 1.0

    out = np.dstack([np.clip(rgb, 0, 255), a * 255]).astype(np.float32)
    # Premultiplied downsample, so edges do not pick up the black around them.
    out[..., :3] *= out[..., 3:4] / 255
    small = out.reshape(H, SS, W, SS, 4).mean(axis=(1, 3))
    al = small[..., 3:4]
    small[..., :3] = np.where(al > 0, small[..., :3] * 255 / np.maximum(al, 1e-6), 0)
    return Image.fromarray(np.clip(small, 0, 255).round().astype(np.uint8), "RGBA")
