"""Regenerates the app's Umbra assets from the original brand files in this folder.

Usage: python assets/umbra/make_assets.py [path to 01-Shadow-to-Umbra.mp4]
Needs Pillow and fontTools; the reveal's frames also need PyAV and the video.
"""
import io
import struct
import sys
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from PIL import Image

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
CANVAS = (10, 11, 14)


def shrink(img, size):
    """At `size`, with no channel at 0: small icons with such pixels can show black patches."""
    img = img.resize((size, size), Image.LANCZOS)
    r, g, b, a = img.split()
    return Image.merge("RGBA", [c.point(lambda v: max(v, 1)) for c in (r, g, b)] + [a])


def entry(img, size):
    """One ICO entry: a 32-bit bitmap with its mask up to 48 px, a PNG above."""
    img = shrink(img, size)
    if size > 48:
        out = io.BytesIO()
        img.save(out, "PNG")
        return out.getvalue()
    px = img.load()
    colors, mask = bytearray(), bytearray()
    stride = (size + 31) // 32 * 4
    for y in range(size - 1, -1, -1):
        row = bytearray(stride)
        for x in range(size):
            r, g, b, a = px[x, y]
            colors += bytes((max(b, 1), max(g, 1), r, a))
            if not a:
                row[x // 8] |= 0x80 >> (x % 8)
        mask += row
    head = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, len(colors) + len(mask), 0, 0, 0, 0)
    return head + bytes(colors) + bytes(mask)


def ico(img, path):
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    data = [entry(img, s) for s in sizes]
    offset = 6 + 16 * len(sizes)
    head = struct.pack("<HHH", 0, 1, len(sizes))
    for s, d in zip(sizes, data):
        head += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(d), offset)
        offset += len(d)
    path.write_bytes(head + b"".join(data))


def icons():
    art = Image.open(HERE / "umbra_icon.png").convert("RGBA")
    # A square with the emblem filling it. Some viewers show the colour under clear pixels: no zeros.
    art = art.crop(art.getbbox())
    side = max(art.size)
    square = Image.new("RGBA", (side, side), (1, 1, 1, 0))
    square.paste(art, ((side - art.width) // 2, (side - art.height) // 2), art)
    square = shrink(square, 256)
    ico(square, ROOT / "assets/icon/icon.ico")
    square.save(ROOT / "assets/icon/icon.png")
    # macOS's menu size, with room around it. (`regenerate_the_bundle_icon` in src/appicon.rs makes the large one.)
    tiny = Image.new("RGBA", (256, 256), (1, 1, 1, 0))
    inner = shrink(square, 208)
    tiny.paste(inner, (24, 24), inner)
    shrink(tiny, 16).save(ROOT / "assets/icon/icon-macos-16.png")
    badge = Image.new("RGBA", (128, 128), CANVAS + (255,))
    small = square.resize((104, 104), Image.LANCZOS)
    badge.paste(small, (12, 12), small)
    badge.save(ROOT / "assets/icon/badge/classic.png")


def fonts():
    for name, wght in [("Regular", 400), ("Medium", 500), ("SemiBold", 600), ("Bold", 700)]:
        font = TTFont(HERE / "PlusJakartaSans-Var.ttf")
        instancer.instantiateVariableFont(font, {"wght": wght}, inplace=True)
        font.save(ROOT / f"assets/fonts/PlusJakartaSans-{name}.ttf")
    (ROOT / "assets/fonts/LICENSE-plusjakartasans.txt").write_bytes((HERE / "OFL.txt").read_bytes())


def wordmark():
    """The lit letters, lifted off the reveal's wordmark frame (the stencil fades out before their feet)."""
    box = (300, 246, 660, 330)
    frame = Image.open(HERE / "wordmark-frame.png").convert("RGB").crop(box)
    lum = frame.convert("L")
    out = Image.new("RGBA", frame.size)
    for y in range(frame.height):
        row = [lum.getpixel((x, y)) for x in range(frame.width)]
        ranked = sorted(row)
        # The letters' own brightness on this row, against the smoke behind them.
        lit, smoke = ranked[int(len(row) * 0.93)], ranked[int(len(row) * 0.4)]
        if lit - smoke < 38:
            continue
        for x, v in enumerate(row):
            a = (v - smoke - 0.18 * (lit - smoke)) / (0.62 * (lit - smoke))
            if a > 0:
                shade = max(lit, 120)
                out.putpixel((x, y), (min(shade, 250), min(shade + 2, 252), min(shade + 9, 255), round(255 * min(a, 1))))
    out.crop(out.getbbox()).save(HERE / "wordmark.png")


def folds():
    # The original holds two poses of the fabric side by side.
    both = Image.open(HERE / "umbra-folds.webp").convert("RGB")
    half = both.width // 2
    both.crop((0, 0, half, both.height)).save(HERE / "folds-a.jpg", quality=92)
    both.crop((half, 0, both.width, both.height)).save(HERE / "folds-b.jpg", quality=92)


def cover():
    """The theme's card in Settings › Themes."""
    card = Image.open(HERE / "folds-a.jpg").resize((480, 460), Image.LANCZOS).crop((0, 110, 480, 410))
    mark = Image.open(ROOT / "assets/icon/icon.png").resize((150, 150), Image.LANCZOS)
    card.paste(mark, (165, 75), mark)
    card.save(ROOT / "assets/themes/covers/umbra.jpg", quality=90)


def reveal(video, fps=30):
    import av

    out = HERE / "reveal"
    out.mkdir(exist_ok=True)
    for old in out.glob("*.jpg"):
        old.unlink()
    box = av.open(str(video))
    n = 0
    for frame in box.decode(video=0):
        if frame.time + 1e-6 < n / fps:
            continue
        frame.to_image().resize((960, 576), Image.LANCZOS).save(out / f"{n:03}.jpg", quality=78)
        n += 1
    print("reveal frames:", n, "bytes:", sum(p.stat().st_size for p in out.glob("*.jpg")))


if __name__ == "__main__":
    icons()
    fonts()
    wordmark()
    folds()
    cover()
    if len(sys.argv) > 1:
        reveal(sys.argv[1])
