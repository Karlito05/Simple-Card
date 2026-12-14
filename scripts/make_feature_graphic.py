#!/usr/bin/env python3
"""Draws the Play Store feature graphic (1024x500) into icon/feature-graphic.png.

The left side shows the app icon, name and tagline; the right side a fanned
stack of loyalty cards, the front one with a barcode. Needs Pillow.
"""

import random
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
WIDTH, HEIGHT = 1024, 500
SCALE = 3  # Draw large and scale down, for smooth edges.

BACKGROUND = (0x00, 0x04, 0x04)
TEXT = (0xEC, 0xED, 0xF3)
TEXT_SECONDARY = (0xA4, 0xA7, 0xB5)
# Back to front.
CARDS = [
    ((0xFF, 0x8A, 0x3D), -22, (668, 250)),
    ((0x1D, 0xB9, 0x73), -9, (720, 238)),
    ((0x30, 0x44, 0xD6), 4, (772, 250)),
]
FRONT_CARD = (0x00, 0xB8, 0xFF)
CARD_SIZE = (300, 190)
CARD_RADIUS = 22


def s(value):
    return round(value * SCALE)


def font(name, size):
    return ImageFont.truetype(str(ROOT / "fonts" / name), s(size))


def card(color, barcode=False):
    """One card, drawn upright on a transparent layer with room for a shadow."""
    pad = 40
    w, h = CARD_SIZE
    layer = Image.new("RGBA", (s(w + 2 * pad), s(h + 2 * pad)), (0, 0, 0, 0))

    shadow = Image.new("RGBA", layer.size, (0, 0, 0, 0))
    ImageDraw.Draw(shadow).rounded_rectangle(
        (s(pad), s(pad + 10), s(pad + w), s(pad + h + 10)), s(CARD_RADIUS), fill=(0, 0, 0, 170)
    )
    layer.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(s(14))))

    draw = ImageDraw.Draw(layer)
    draw.rounded_rectangle((s(pad), s(pad), s(pad + w), s(pad + h)), s(CARD_RADIUS), fill=color + (255,))
    # A name stripe and a chip-like dot, so it reads as a card.
    draw.rounded_rectangle(
        (s(pad + 22), s(pad + 24), s(pad + 140), s(pad + 38)), s(7), fill=(255, 255, 255, 220)
    )
    draw.ellipse((s(pad + w - 52), s(pad + 20), s(pad + w - 24), s(pad + 48)), fill=(255, 255, 255, 140))

    if barcode:
        left, top, right, bottom = pad + 22, pad + 70, pad + w - 22, pad + h - 22
        draw.rounded_rectangle((s(left), s(top), s(right), s(bottom)), s(10), fill=(255, 255, 255, 255))
        rng = random.Random(7)
        x, end = left + 16, right - 16
        black = True
        while x < end:
            width = rng.choice((1.5, 1.5, 3, 4.5))
            width = min(width, end - x)
            if black:
                draw.rectangle((s(x), s(top + 14), s(x + width) - 1, s(bottom - 14)), fill=(0x17, 0x1B, 0x29, 255))
            x += width
            black = not black
    return layer


def main():
    image = Image.new("RGBA", (s(WIDTH), s(HEIGHT)), BACKGROUND + (255,))

    # A soft blue glow behind the cards.
    glow = Image.new("RGBA", image.size, (0, 0, 0, 0))
    ImageDraw.Draw(glow).ellipse((s(560), s(60), s(1000), s(460)), fill=(0x30, 0x44, 0xD6, 90))
    image.alpha_composite(glow.filter(ImageFilter.GaussianBlur(s(90))))

    for color, angle, (cx, cy) in CARDS + [(FRONT_CARD, 10, (800, 268))]:
        layer = card(color, barcode=color == FRONT_CARD).rotate(angle, resample=Image.BICUBIC, expand=True)
        image.alpha_composite(layer, (s(cx) - layer.width // 2, s(cy) - layer.height // 2))

    icon = Image.open(ROOT / "icon" / "foreground.png").convert("RGBA")
    # The artwork sits inside the central 620 px of the 1024 px foreground.
    icon = icon.crop((202, 202, 822, 822)).resize((s(110), s(110)), Image.LANCZOS)
    image.alpha_composite(icon, (s(72), s(118)))

    draw = ImageDraw.Draw(image)
    draw.text((s(72), s(250)), "Simple Card", font=font("inter-bold.ttf", 64), fill=TEXT)
    tagline = font("inter-semi-bold.ttf", 26)
    draw.text((s(74), s(336)), "All your loyalty cards.", font=tagline, fill=TEXT_SECONDARY)
    draw.text((s(74), s(372)), "Private. Offline. No ads.", font=tagline, fill=TEXT_SECONDARY)

    out = ROOT / "icon" / "feature-graphic.png"
    image.resize((WIDTH, HEIGHT), Image.LANCZOS).convert("RGB").save(out, optimize=True)
    print(f"Wrote {out}")


if __name__ == "__main__":
    main()
