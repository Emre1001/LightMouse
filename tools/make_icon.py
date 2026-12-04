"""Draws assets/icon.ico: a graphite tile with a mouse outline and a cyan light strip."""
from PIL import Image, ImageDraw
import sys, os

S = 1024  # supersampled canvas
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rounded_rectangle([40, 40, S - 40, S - 40], radius=220, fill=(18, 21, 26, 255))
d.rounded_rectangle([40, 40, S - 40, S - 40], radius=220, outline=(255, 255, 255, 22), width=8)
# mouse body
w, h = 400, 640
x0, y0 = (S - w) // 2, (S - h) // 2 + 10
d.rounded_rectangle([x0, y0, x0 + w, y0 + h], radius=w // 2, outline=(236, 239, 243, 255), width=44)
# wheel slit
d.line([S // 2, y0 + 30, S // 2, y0 + 230], fill=(236, 239, 243, 255), width=44)
# light strip (accent)
d.rounded_rectangle([x0 + 80, y0 + h - 190, x0 + w - 80, y0 + h - 150], radius=20, fill=(47, 212, 224, 255))
out = sys.argv[1]
sizes = [(16, 16), (20, 20), (24, 24), (32, 32), (40, 40), (48, 48), (64, 64), (128, 128), (256, 256)]
img.save(out, sizes=sizes)
img.resize((256, 256), Image.LANCZOS).save(os.path.splitext(out)[0] + ".png")
