# python tools/make_og.py  ->  docs/og-card.png
# Tarjeta para compartir (og:image) de 1200x630 en Catppuccin Mocha con el acento de AeTint (#7A80C2). Se dibuja al doble y se reduce.
import numpy as np
import os
from PIL import Image, ImageDraw, ImageFont, ImageFilter

S = 2
W, H = 1200 * S, 630 * S
DOCS = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'docs')
F = os.path.join(DOCS, 'fonts')
OUT = os.path.join(DOCS, 'og-card.png')

crust = (17, 17, 27); text = (205, 214, 244); sub = (166, 173, 200); overlay = (127, 132, 156)
accent = (122, 128, 194); light = (160, 167, 228); green = (166, 227, 161)

yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
img = np.zeros((H, W, 3), np.float32) + np.array(crust, np.float32)


def glow(cx, cy, rx, ry, col, a):
    d = np.sqrt(((xx - cx) / rx) ** 2 + ((yy - cy) / ry) ** 2)
    k = np.clip(1 - d, 0, 1) ** 2 * a
    return k[..., None] * (np.array(col, np.float32) - img)


img += glow(-40 * S, -20 * S, 560 * S, 460 * S, accent, 0.42)
img += glow(1220 * S, 700 * S, 620 * S, 480 * S, light, 0.30)

# cuadrícula tenue que se desvanece desde arriba a la izquierda
grid = ((xx % (48 * S) < S) | (yy % (48 * S) < S)).astype(np.float32)
fade = np.clip(1 - np.sqrt(((xx - 260 * S) / (760 * S)) ** 2 + ((yy - 180 * S) / (520 * S)) ** 2), 0, 1)
img += (grid * fade * 0.06)[..., None] * (np.array(text, np.float32) - img)

# tramado fino para que los degradados no hagan bandas
img += (np.random.default_rng(1).random((H, W, 1)) - 0.5) * 2.0
base = Image.fromarray(np.clip(img, 0, 255).astype(np.uint8), 'RGB').convert('RGBA')

# ── captura de la app en un marco de vidrio, en perspectiva y saliendo por la derecha
shot = Image.open(os.path.join(DOCS, 'app-splash.png')).convert('RGBA')
# sin el número de versión, para que la tarjeta no envejezca con cada release
shot.paste(shot.crop((180, 16, 230, 38)), (127, 16))
fw = 900 * S
fh = int(fw * shot.height / shot.width)
pad = 10 * S
frame = Image.new('RGBA', (fw + 2 * pad, fh + 2 * pad), (0, 0, 0, 0))
fd = ImageDraw.Draw(frame)
fd.rounded_rectangle([0, 0, frame.width - 1, frame.height - 1], 24 * S, fill=(205, 214, 244, 26), outline=(205, 214, 244, 46), width=S)
sh = shot.resize((fw, fh), Image.LANCZOS)
m = Image.new('L', sh.size, 0)
ImageDraw.Draw(m).rounded_rectangle([0, 0, fw - 1, fh - 1], 15 * S, fill=255)
frame.paste(sh, (pad, pad), m)


def coeffs(src, dst):
    # coeficientes de Image.transform(PERSPECTIVE): de cada punto de destino al de origen
    A, B = [], []
    for (x, y), (u, v) in zip(dst, src):
        A += [[x, y, 1, 0, 0, 0, -u * x, -u * y], [0, 0, 0, x, y, 1, -v * x, -v * y]]
        B += [u, v]
    return np.linalg.solve(np.array(A, float), np.array(B, float)).tolist()


w0, h0 = frame.size
# lado izquierdo más alto que el derecho: gira hacia la derecha
dst = [(0, 0), (w0 * 0.86, h0 * 0.07), (w0 * 0.86, h0 * 0.93), (0, h0)]
out_w, out_h = int(w0 * 0.86) + 2, h0
persp = frame.transform((out_w, out_h), Image.PERSPECTIVE, coeffs([(0, 0), (w0, 0), (w0, h0), (0, h0)], dst), Image.BICUBIC)

ox, oy = 655 * S, 96 * S
# sombra y luz del acento detrás del marco
shadow = Image.new('RGBA', base.size, (0, 0, 0, 0))
sd = ImageDraw.Draw(shadow)
sd.rounded_rectangle([ox + 30 * S, oy + 60 * S, ox + out_w, oy + out_h + 40 * S], 30 * S, fill=(0, 0, 0, 200))
shadow = shadow.filter(ImageFilter.GaussianBlur(40 * S))
base = Image.alpha_composite(base, shadow)
halo = Image.new('RGBA', base.size, (0, 0, 0, 0))
ImageDraw.Draw(halo).ellipse([ox - 120 * S, oy + 40 * S, ox + 260 * S, oy + out_h], fill=accent + (90,))
halo = halo.filter(ImageFilter.GaussianBlur(70 * S))
base = Image.alpha_composite(base, halo)
base.alpha_composite(persp, (ox, oy))

# ── textos
d = ImageDraw.Draw(base)
f_brand = ImageFont.truetype(os.path.join(F, 'ArchivoExpanded-ExtraBold.ttf'), 30 * S)
f_h1 = ImageFont.truetype(os.path.join(F, 'ArchivoExpanded-ExtraBold.ttf'), 60 * S)
f_body = ImageFont.truetype(os.path.join(F, 'Inter-Medium.ttf'), 22 * S)
f_pill = ImageFont.truetype(os.path.join(F, 'Inter-Medium.ttf'), 17 * S)
X = 72 * S

# icono de la app, con su resplandor
L = 52 * S
lg = Image.open(os.path.join(DOCS, '..', 'brand', 'aetint-icon-1024.png')).convert('RGBA').resize((L, L), Image.LANCZOS)
gl = Image.new('RGBA', base.size, (0, 0, 0, 0))
ImageDraw.Draw(gl).rounded_rectangle([X, 66 * S, X + L, 66 * S + L], 14 * S, fill=accent + (150,))
gl = gl.filter(ImageFilter.GaussianBlur(18 * S))
base = Image.alpha_composite(base, gl)
base.alpha_composite(lg, (X, 62 * S))
d = ImageDraw.Draw(base)
d.text((X + L + 16 * S, 62 * S + L // 2), 'AeTint', font=f_brand, fill=text, anchor='lm')

# píldora: "Free & open source" en Archivo, con un punto del acento que brilla
py = 150 * S
f_tag = ImageFont.truetype(os.path.join(F, 'ArchivoExpanded-ExtraBold.ttf'), 15 * S)
label = 'Free & open source'
lw = d.textlength(label, font=f_tag)
pw = int(18 * S + 10 * S + 12 * S + lw + 20 * S)
glass = Image.new('RGBA', base.size, (0, 0, 0, 0))
gd = ImageDraw.Draw(glass)
gd.rounded_rectangle([X, py, X + pw, py + 38 * S], 19 * S, fill=accent + (40,), outline=light + (110,), width=S)
base = Image.alpha_composite(base, glass)
dot = Image.new('RGBA', base.size, (0, 0, 0, 0))
cx, cy = X + 18 * S + 5 * S, py + 19 * S
ImageDraw.Draw(dot).ellipse([cx - 9 * S, cy - 9 * S, cx + 9 * S, cy + 9 * S], fill=accent + (160,))
base = Image.alpha_composite(base, dot.filter(ImageFilter.GaussianBlur(6 * S)))
d = ImageDraw.Draw(base)
d.ellipse([cx - 5 * S, cy - 5 * S, cx + 5 * S, cy + 5 * S], fill=light)
d.text((X + 18 * S + 10 * S + 12 * S, py + 19 * S), label, font=f_tag, fill=(214, 218, 246), anchor='lm')

# título: tres líneas, la última con degradado del texto al acento
lines = ['Theme every', 'corner of', 'After Effects.']
ty = 214 * S
lh = 64 * S
for i, ln in enumerate(lines[:2]):
    d.text((X, ty + i * lh), ln, font=f_h1, fill=text)
gy = ty + 2 * lh
gw = int(d.textlength(lines[2], font=f_h1)) + 4 * S
mask = Image.new('L', (gw, lh + 20 * S), 0)
ImageDraw.Draw(mask).text((0, 0), lines[2], font=f_h1, fill=255)
gx = np.linspace(0, 1, gw, dtype=np.float32)[None, :, None]
stops = [(0, (190, 197, 243)), (0.55, light), (1, accent)]
grad = np.zeros((mask.height, gw, 3), np.float32)
for (p0, a0), (p1, a1) in zip(stops, stops[1:]):
    k = np.clip((gx - p0) / (p1 - p0), 0, 1)
    sel = (gx >= p0) & (gx <= p1)
    grad = np.where(sel, np.array(a0, np.float32) + (np.array(a1, np.float32) - np.array(a0, np.float32)) * k, grad)
gimg = Image.fromarray(np.clip(grad, 0, 255).astype(np.uint8), 'RGB').convert('RGBA')
gimg.putalpha(mask)
base.alpha_composite(gimg, (X, gy))
d = ImageDraw.Draw(base)

# texto
by = gy + lh + 30 * S
for i, ln in enumerate(['Panels, timeline, menus, title bar and', 'splash screen, recoloured from one palette.']):
    d.text((X, by + i * 32 * S), ln, font=f_body, fill=sub)

# datos al pie
fy = 630 * S - 58 * S
fx = X
for item in ['Windows 10 & 11', 'After Effects 2020–2027']:
    d.ellipse([fx, fy - 5 * S, fx + 10 * S, fy + 5 * S], fill=green)
    d.text((fx + 20 * S, fy), item, font=f_pill, fill=overlay, anchor='lm')
    fx += int(20 * S + d.textlength(item, font=f_pill) + 30 * S)

final = base.convert('RGB').resize((1200, 630), Image.LANCZOS)
final.save(OUT, optimize=True)
print(OUT, final.size)
