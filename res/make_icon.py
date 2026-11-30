"""Regenerates mote.ico: a bright dot with an activity ring on a dark tile."""
from PIL import Image, ImageDraw

def draw(size):
    s = size * 4
    im = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle([s * 0.03, s * 0.03, s * 0.97, s * 0.97], radius=s * 0.22, fill=(32, 34, 40, 255))
    ring = [s * 0.2, s * 0.2, s * 0.8, s * 0.8]
    d.arc(ring, 0, 360, fill=(70, 76, 90, 255), width=max(1, int(s * 0.09)))
    d.arc(ring, -90, 160, fill=(96, 184, 255, 255), width=max(1, int(s * 0.09)))
    d.ellipse([s * 0.39, s * 0.39, s * 0.61, s * 0.61], fill=(245, 247, 250, 255))
    return im.resize((size, size), Image.LANCZOS)

sizes = [16, 20, 24, 32, 48, 64, 256]
images = [draw(n) for n in sizes]
images[-1].save("mote.ico", sizes=[(n, n) for n in sizes], append_images=images[:-1])
