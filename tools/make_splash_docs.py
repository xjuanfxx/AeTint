# python tools/make_splash_docs.py carpeta  ->  docs/splash/*.webp y docs/splash-designs.webp
# La carpeta es la salida de la prueba `splash_render` (AETINT_SPLASH_OUT) con AETINT_SPLASH_DUO=1 y la imagen de
# make_splash_art.py. Las muestras que ya existen no se tocan: para rehacer una, bórrala antes.
import glob
import os
import sys
from PIL import Image, ImageDraw, ImageFont

DOCS = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'docs')
PANEL, CRUST, TEXT, SUB = (30, 30, 46), (17, 17, 27), (205, 214, 244), (166, 173, 200)
SETS = [
    ('Simple', ['fade:Fade', 'full:Full', 'slant:Slant', 'curve:Curve', 'wave:Wave', 'torn:Torn paper']),
    ('Frames', ['frame:Frame', 'photos:Photos', 'neon:Neon', 'arch:Arch', 'fold:Fold', 'film:Film strip', 'crt:CRT']),
    ('Shapes', ['echo:Echo', 'slats:Slats', 'louvers:Louvers', 'capsules:Capsules', 'pixels:Pixels', 'halftone:Halftone', 'hexagons:Hexagons']),
    ('Effects', ['glass:Liquid glass', 'frosted:Frosted', 'prism:Prism', 'speed:Speed', 'glitch:Glitch', 'dither:Dither']),
]


def card(style):
    """la tarjeta del splash más grande, sin la sombra de alrededor"""
    im = Image.open(max(glob.glob(os.path.join(sys.argv[1], f'*-{style}.png')), key=lambda p: Image.open(p).width)).convert('RGBA')
    box = im.getchannel('A').point(lambda v: 255 if v > 250 else 0).getbbox()
    flat = Image.new('RGB', im.size, PANEL)
    flat.paste(im, (0, 0), im)
    return flat.crop(box)


W, H, GAP, LABEL, HEAD = 480, 320, 24, 52, 84
sheet = Image.new('RGB', (4 * W + 5 * GAP, HEAD + 7 * (H + LABEL) + GAP), CRUST)
d = ImageDraw.Draw(sheet)
head = ImageFont.truetype(os.path.join(DOCS, 'fonts', 'ArchivoExpanded-ExtraBold.ttf'), 26)
label = ImageFont.truetype(os.path.join(DOCS, 'fonts', 'Inter-Medium.ttf'), 22)
mask = Image.new('L', (W * 4, H * 4), 0)
ImageDraw.Draw(mask).rounded_rectangle((0, 0, W * 4 - 1, H * 4 - 1), 56, fill=255)
mask = mask.resize((W, H), Image.LANCZOS)
for c, (name, looks) in enumerate(SETS):
    x = GAP + c * (W + GAP)
    d.text((x + W / 2, HEAD / 2 + 4), name.upper(), font=head, fill=TEXT, anchor='mm')
    for r, (style, title) in enumerate(l.split(':') for l in looks):
        im = card(style)
        for suffix, size in (('', (1200, 800)), ('-s', (348, 232))):
            out = os.path.join(DOCS, 'splash', style + suffix + '.webp')
            if not os.path.exists(out):
                im.resize(size, Image.LANCZOS).save(out, quality=86, method=6)
        y = HEAD + r * (H + LABEL)
        sheet.paste(im.resize((W, H), Image.LANCZOS), (x, y), mask)
        d.text((x + W / 2, y + H + 24), title, font=label, fill=SUB, anchor='mm')
sheet.save(os.path.join(DOCS, 'splash-designs.webp'), quality=86, method=6)
