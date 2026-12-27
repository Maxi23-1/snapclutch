"""Makes the icons in `app/icons` from `packaging/icon.svg`.

Needs `pip install skia-python pillow`. Run it from the root of the repository after the drawing changed.
"""

import io
from pathlib import Path

import skia
from PIL import Image

SOURCE = Path("packaging/icon.svg")
TARGET = Path("app/icons")


def draw(size: int) -> Image.Image:
    # Twice as large and then smaller again, which keeps thin lines even.
    large = size * 2
    surface = skia.Surface(large, large)
    canvas = surface.getCanvas()
    canvas.clear(skia.ColorTRANSPARENT)
    canvas.scale(large / 512, large / 512)
    drawing = skia.SVGDOM.MakeFromStream(skia.MemoryStream(SOURCE.read_bytes()))
    drawing.setContainerSize((512, 512))
    drawing.render(canvas)
    png = bytes(surface.makeImageSnapshot().encodeToData())
    return Image.open(io.BytesIO(png)).convert("RGBA").resize((size, size), Image.LANCZOS)


def main():
    TARGET.mkdir(exist_ok=True)
    for name, size in [("32x32", 32), ("128x128", 128), ("128x128@2x", 256), ("icon", 512)]:
        draw(size).save(TARGET / f"{name}.png", optimize=True)
    sizes = [16, 20, 24, 32, 40, 48, 64, 256]
    pictures = [draw(size) for size in sizes]
    pictures[-1].save(TARGET / "icon.ico", sizes=[(s, s) for s in sizes], append_images=pictures[:-1])
    draw(1024).save(TARGET / "icon.icns", append_images=[draw(s) for s in (16, 32, 64, 128, 256, 512)])


if __name__ == "__main__":
    main()
