# python tools/make_themes.py  ->  docs/themes.webp
# Galería de los temas incluidos para el README: un After Effects en miniatura con cada paleta, mitad oscura y
# mitad clara. Los colores se leen de src/main.rs. Se dibuja al doble y se reduce.
import os
import re
from PIL import Image, ImageDraw, ImageFont

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
S = 2
W, H = 520, 300
GAP, LABEL = 24, 50
COLS = 3


def rgb(h):
    return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5))


def mix(a, b, t):
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def presets():
    src = open(os.path.join(ROOT, 'src', 'main.rs'), encoding='utf8').read()
    six = r'p\(' + ', '.join([r'"(#[0-9A-F]{6})"'] * 6) + r'\)'
    for m in re.finditer(r'\((?:t\()?"([^"]+)"(?:, "[^"]+"\))?, ' + six + ', ' + six + r'\)', src):
        g = m.groups()
        yield g[0], [rgb(c) for c in g[1:7]], [rgb(c) for c in g[7:13]]


def mini(pal):
    base, panel, frame, field, text, accent = pal
    im = Image.new('RGB', (W * S, H * S), base)
    d = ImageDraw.Draw(im)

    def box(x, y, w, h, c, r=5):
        d.rounded_rectangle([x * S, y * S, (x + w) * S - 1, (y + h) * S - 1], r * S, fill=c)

    soft = mix(panel, text, 0.45)
    # barra de título y menús
    d.rectangle([0, 0, W * S, 28 * S], fill=frame)
    box(12, 8, 12, 12, accent, 4)
    for x, w in ((36, 22), (68, 20), (98, 48), (156, 28), (194, 30), (234, 44)):
        box(x, 12, w, 5, mix(frame, text, 0.75), 2)
    # proyecto, composición y efectos
    box(8, 36, 124, 136, panel)
    box(18, 46, 44, 6, text, 3)
    box(18, 60, 104, 12, field, 3)
    for k, w in enumerate((62, 74, 50, 68)):
        if k == 1:
            box(14, 80 + 21 * k, 112, 16, mix(panel, accent, 0.45), 3)
        box(20, 85 + 21 * k, w, 5, text if k == 1 else soft, 2)
    box(140, 36, 240, 136, panel)
    box(148, 44, 224, 120, field, 4)
    box(190, 57, 140, 80, (0, 0, 0), 2)
    box(246, 148, 28, 6, accent, 3)
    box(388, 36, 124, 136, panel)
    box(398, 46, 66, 6, text, 3)
    for k, w in enumerate((70, 82, 58, 76, 64)):
        box(398, 64 + 20 * k, w, 5, soft, 2)
    # línea de tiempo
    box(8, 180, 504, 112, panel)
    box(18, 190, 64, 8, accent, 3)
    box(180, 188, 322, 7, mix(frame, text, 0.40), 3)
    for k, (x, w) in enumerate(((184, 250), (204, 208), (222, 178))):
        y = 212 + 26 * k
        if k == 0:
            box(14, y - 4, 158, 22, frame, 4)
        box(22, y + 4, 68 - 8 * k, 5, text if k == 0 else soft, 2)
        box(x, y, w, 15, mix(panel, accent, 0.72) if k == 0 else mix(panel, text, 0.30), 3)
    d.rectangle([331 * S, 198 * S, 333 * S - 1, 288 * S], fill=accent)
    box(326, 197, 12, 11, accent, 3)
    return im


def main():
    items = list(presets())
    assert len(items) == 15, len(items)
    rows = -(-len(items) // COLS)
    size = ((COLS * W + (COLS + 1) * GAP) * S, (rows * (H + LABEL) + GAP) * S)
    sheet = Image.new('RGBA', size, (0, 0, 0, 0))
    ImageDraw.Draw(sheet).rounded_rectangle([0, 0, size[0] - 1, size[1] - 1], 26 * S, fill=(17, 17, 27, 255))
    font = ImageFont.truetype(os.path.join(ROOT, 'docs', 'fonts', 'Inter-SemiBold.ttf'), 21 * S)
    # corte en diagonal: a la izquierda la paleta oscura, a la derecha la clara
    cut = Image.new('L', (W * S, H * S), 0)
    ImageDraw.Draw(cut).polygon([(W * S * 0.64, 0), (W * S, 0), (W * S, H * S), (W * S * 0.44, H * S)], fill=255)
    mask = Image.new('L', (W * S, H * S), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, W * S - 1, H * S - 1], 12 * S, fill=255)
    d = ImageDraw.Draw(sheet)
    for k, (name, dark, light) in enumerate(items):
        x, y = (GAP + (k % COLS) * (W + GAP)) * S, (GAP + (k // COLS) * (H + LABEL)) * S
        card = Image.composite(mini(light), mini(dark), cut)
        sheet.paste(card, (x, y), mask)
        d.rounded_rectangle([x, y, x + W * S - 1, y + H * S - 1], 12 * S, outline=(49, 50, 68, 255), width=S)
        d.text((x + W * S / 2, y + (H + 23) * S), name, font=font, fill=(186, 194, 222), anchor='mm')
    out = os.path.join(ROOT, 'docs', 'themes.webp')
    sheet.resize((size[0] // S, size[1] // S), Image.LANCZOS).save(out, quality=90, method=6)
    print(out, os.path.getsize(out) // 1024, 'KB')


main()
