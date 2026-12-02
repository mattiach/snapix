"""Draws assets/icon/snapix.png (256 px): rounded square, diagonal gradient, white viewfinder
corners around a dot. Needs Pillow. build.rs turns it into the .ico."""
from pathlib import Path
from PIL import Image, ImageDraw

S = 1024  # drawn large, then downscaled for smooth edges
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
grad = Image.new("RGBA", (S, S))
top, bottom = (124, 77, 255), (0, 176, 255)
px = grad.load()
for y in range(S):
    for x in range(S):
        t = (x + y) / (2 * (S - 1))
        px[x, y] = tuple(round(a + (b - a) * t) for a, b in zip(top, bottom)) + (255,)
mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle((32, 32, S - 32, S - 32), radius=220, fill=255)
img.paste(grad, (0, 0), mask)
d = ImageDraw.Draw(img)
m, L, w = 250, 170, 64  # margin, bracket length, stroke
for cx, cy, sx, sy in [(m, m, 1, 1), (S - m, m, -1, 1), (m, S - m, 1, -1), (S - m, S - m, -1, -1)]:
    for bw, bh in [(L, w), (w, L)]:  # horizontal and vertical arm of the bracket
        x0, x1 = sorted([cx, cx + sx * bw])
        y0, y1 = sorted([cy, cy + sy * bh])
        d.rounded_rectangle((x0, y0, x1, y1), radius=w // 2, fill="white")
r = 70
d.ellipse((S / 2 - r, S / 2 - r, S / 2 + r, S / 2 + r), fill="white")
img.resize((256, 256), Image.LANCZOS).save(Path(__file__).with_name("snapix.png"))
