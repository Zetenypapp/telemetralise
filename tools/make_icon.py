"""Draws the logo (a white pulse line led by a lime dot, on near-black) into assets/icon.png and icon.ico.

    python tools/make_icon.py        (needs Pillow; keep the mark in src/app/mod.rs `rail` the same)
"""
import math
import os
from PIL import Image, ImageDraw

ASSETS = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'assets')
INK, WHITE, LIME = '#0f1114', '#ffffff', '#c8f53c'
# On a 100 x 100 tile.
PULSE = [(15, 56), (31, 56), (42, 26), (55, 78), (64, 56), (66, 56)]
WIDTH, DOT = 10, (84, 56, 8.5)

def icon(px):
    n = max(1024, px * 4)
    k = n / 100
    img = Image.new('RGBA', (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([0, 0, n - 1, n - 1], radius=int(n * 0.22), fill=INK)
    # Small ones get a bigger mark, or it's lost in the taskbar.
    zoom = 1.14 if px <= 48 else 1.0
    at = lambda x, y: ((50 + (x - 51.5) * zoom) * k, (50 + (y - 52) * zoom) * k)
    disc = lambda x, y, r, fill: d.ellipse([at(x, y)[0] - r * zoom * k, at(x, y)[1] - r * zoom * k, at(x, y)[0] + r * zoom * k, at(x, y)[1] + r * zoom * k], fill=fill)
    for a, b in zip(PULSE, PULSE[1:]):
        # By hand: Pillow's thick lines come out thinner than their round corners.
        long = math.dist(a, b)
        sx, sy = (a[1] - b[1]) / long * WIDTH / 2, (b[0] - a[0]) / long * WIDTH / 2
        d.polygon([at(a[0] + sx, a[1] + sy), at(b[0] + sx, b[1] + sy), at(b[0] - sx, b[1] - sy), at(a[0] - sx, a[1] - sy)], fill=WHITE)
    for p in PULSE:
        disc(*p, WIDTH / 2, WHITE)
    disc(*DOT, LIME)
    return img.resize((px, px), Image.LANCZOS)

if __name__ == '__main__':
    icon(64).save(os.path.join(ASSETS, 'icon.png'))
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    icon(256).save(os.path.join(ASSETS, 'icon.ico'), sizes=[(s, s) for s in sizes], append_images=[icon(s) for s in sizes[:-1]])
