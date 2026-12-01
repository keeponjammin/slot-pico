"""Makes the PortMaster cart's label (crates/slot/assets/PortMaster.png) from
PortMaster's own icon, which is MIT licensed like the rest of PortMaster.

usage: python tools/portmaster_label.py ICON OUT

ICON is PortMaster/trimui/icon.png from PortMaster.zip (PortsMaster/PortMaster-GUI):
a 300x300 app icon, the crane ship and "PM" in a rounded square of sky over
sea. The label is a floppy's paper label at twice its size (FLOPPY_LABEL_W x
FLOPPY_LABEL_H in crates/slot-ui/src/floppy_cart.rs, 235x160): the icon in the
middle, its sky and sea carried on to both edges, so its rounded corners go."""
import sys
from PIL import Image, ImageFilter

ICON, OUT = sys.argv[1], sys.argv[2]
W, H = 470, 320

icon = Image.open(ICON).convert("RGBA")
icon = icon.crop(icon.getchannel("A").getbbox())
iw, ih = icon.size

# Sky and sea, read down the icon's middle-left, clear of the ship and sun.
x = iw // 20
column = [icon.getpixel((x, y)) for y in range(ih)]
opaque = [(y, p) for y, p in enumerate(column) if p[3] == 255]
sky = opaque[0][1][:3]
sea = opaque[-1][1][:3]
horizon = next(y for y, p in opaque if p[:3] != sky)

scale = H / ih
icon = icon.resize((round(iw * scale), H), Image.LANCZOS)
cut = round(horizon * scale)

label = Image.new("RGBA", (W, H), sky + (255,))
label.paste(Image.new("RGBA", (W, H - cut), sea + (255,)), (0, cut))
# The icon's rim, antialiased against nothing, would show as a faint outline:
# only what lies well inside it is pasted.
inside = icon.getchannel("A").point(lambda a: 255 if a == 255 else 0).filter(ImageFilter.MinFilter(9))
icon.putalpha(inside)
label.alpha_composite(icon, ((W - icon.width) // 2, 0))
label.convert("RGB").save(OUT, optimize=True)
print(f"{OUT}: {W}x{H}, sky {sky}, sea {sea}, horizon at {cut}")
