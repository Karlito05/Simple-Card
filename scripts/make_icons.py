#!/usr/bin/env python3
"""Generate the Android launcher icons and the Play Store icon from icon/.

Inputs, in icon/:
  foreground.png   1024x1024, transparent background. Keep the artwork inside
                   the central circle 620 px across: launchers crop the rest.
  background.txt   The background color, such as #3044D6.
  monochrome.png   Optional. Like foreground.png, one color on transparent,
                   for Android 13+ themed icons.

Outputs:
  res/             Adaptive icon (Android 8+) and plain icons for older phones.
  icon/play-store-512.png   The icon to upload in Play Console.

Needs Pillow: python3 -m pip install pillow
"""

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
ICON = ROOT / "icon"
RES = ROOT / "res"

# Launcher icon sizes per screen density: 48 dp, and 108 dp for adaptive layers.
DENSITIES = {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}


def load_square(path: Path) -> Image.Image:
    image = Image.open(path).convert("RGBA")
    if image.width != image.height:
        raise SystemExit(f"{path.name} must be square, it is {image.width}x{image.height}")
    if image.width < 432:
        raise SystemExit(f"{path.name} must be at least 432x432, it is {image.width}x{image.height}")
    return image


def parse_color(text: str) -> tuple[int, int, int, int]:
    value = text.strip().lstrip("#")
    if len(value) != 6:
        raise SystemExit("background.txt must hold a color like #3044D6")
    return (int(value[0:2], 16), int(value[2:4], 16), int(value[4:6], 16), 255)


def flattened(foreground: Image.Image, background: tuple[int, int, int, int]) -> Image.Image:
    """The icon as a launcher shows it: the central 72 of the 108 dp."""
    full = Image.new("RGBA", foreground.size, background)
    full.alpha_composite(foreground)
    inset = round(foreground.width * 18 / 108)
    return full.crop((inset, inset, full.width - inset, full.height - inset))


def rounded(image: Image.Image, radius_fraction: float) -> Image.Image:
    mask = Image.new("L", image.size, 0)
    radius = round(image.width * radius_fraction)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, image.width - 1, image.height - 1), radius, fill=255)
    result = image.copy()
    result.putalpha(mask)
    return result


def main() -> None:
    foreground = load_square(ICON / "foreground.png")
    background = parse_color((ICON / "background.txt").read_text())
    monochrome_path = ICON / "monochrome.png"
    monochrome = load_square(monochrome_path) if monochrome_path.exists() else None

    plain = flattened(foreground, background)
    for name, scale in DENSITIES.items():
        folder = RES / f"mipmap-{name}"
        folder.mkdir(parents=True, exist_ok=True)
        layer = round(108 * scale)
        foreground.resize((layer, layer), Image.LANCZOS).save(folder / "ic_launcher_foreground.png")
        if monochrome is not None:
            monochrome.resize((layer, layer), Image.LANCZOS).save(folder / "ic_launcher_monochrome.png")
        else:
            (folder / "ic_launcher_monochrome.png").unlink(missing_ok=True)
        legacy = round(48 * scale)
        rounded(plain.resize((legacy, legacy), Image.LANCZOS), 0.22).save(folder / "ic_launcher.png")

    adaptive = RES / "mipmap-anydpi-v26"
    adaptive.mkdir(parents=True, exist_ok=True)
    monochrome_line = (
        '\n    <monochrome android:drawable="@mipmap/ic_launcher_monochrome" />' if monochrome else ""
    )
    (adaptive / "ic_launcher.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
        '    <background android:drawable="@color/ic_launcher_background" />\n'
        f'    <foreground android:drawable="@mipmap/ic_launcher_foreground" />{monochrome_line}\n'
        "</adaptive-icon>\n"
    )

    values = RES / "values"
    values.mkdir(parents=True, exist_ok=True)
    hex_color = "#{:02X}{:02X}{:02X}".format(*background[:3])
    (values / "ic_launcher_background.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        "<resources>\n"
        f'    <color name="ic_launcher_background">{hex_color}</color>\n'
        "</resources>\n"
    )

    # Play Console wants a full square: it rounds the corners itself.
    plain.resize((512, 512), Image.LANCZOS).convert("RGB").save(ICON / "play-store-512.png")
    print(f"Icons written to {RES.relative_to(ROOT)}/ and icon/play-store-512.png")


if __name__ == "__main__":
    main()
