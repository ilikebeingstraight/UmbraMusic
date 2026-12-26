"""Regenerates the app's Umbra assets from the original brand files in this folder.

Usage: python assets/umbra/make_assets.py [icons | path to 01-Shadow-to-Umbra.mp4]
`icons` makes only the app's icons, which takes a few minutes; then run
`cargo test --locked -- --ignored regenerate_the_bundle_icon` for macOS's.
Needs Pillow, numpy, scipy and fontTools; the reveal's frames also need PyAV and the video.
"""
import io
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageChops

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(ROOT / "assets/icon/draw"))


def no_zeros(img):
    """With no channel at 0: small icons with such pixels can show black patches."""
    r, g, b, a = img.convert("RGBA").split()
    return Image.merge("RGBA", [c.point(lambda v: max(v, 1)) for c in (r, g, b)] + [a])


def entry(img):
    """One ICO entry: a 32-bit bitmap with its mask up to 48 px, a PNG above."""
    size = img.width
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


SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def ico(images, path):
    """`images`: one for each size, each drawn for its own pixels."""
    sizes = sorted(images)
    data = [entry(images[s]) for s in sizes]
    offset = 6 + 16 * len(sizes)
    head = struct.pack("<HHH", 0, 1, len(sizes))
    for s, d in zip(sizes, data):
        head += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(d), offset)
        offset += len(d)
    path.write_bytes(head + b"".join(data))


def icons():
    """Settings › App icon: for each, an ICO and the square badge Discord cuts to a circle."""
    import eclipse
    import smoke
    import tile

    out = ROOT / "assets/icon"
    (out / "variants").mkdir(exist_ok=True)

    def save(name, images, badge):
        images = {s: no_zeros(im) for s, im in images.items()}
        ico(images, out / "icon.ico" if name == "classic" else out / f"variants/{name}.ico")
        if name == "classic":
            images[256].save(out / "icon.png")
        no_zeros(badge).convert("RGB").save(out / f"badge/{name}.png")

    for name, style in tile.STYLES.items():
        big = {256: tile.big(1024, style), **{s: tile.middling(s, name) for s in (128, 64, 48)}}
        images = {s: tile.png(tile.shrink(a, s)) for s, a in big.items()}
        images |= {s: tile.png(tile.small(s, name)) for s in SIZES if s < 48}
        # Drawn smaller, so the tips stay clear of the circle.
        badge = tile.big(1024, style, square=True, k=3.06, cy=.52, widen=1.52, smoke=style["smoke"] * .6)
        save(name, images, tile.png(tile.shrink(badge, 128)))

    full, light = eclipse.master()
    images = {s: eclipse.small(s, light) if s in eclipse.SMALL else smoke.reduce_to(full, s) for s in SIZES}
    save("eclipse", images, smoke.reduce_to(eclipse.master(square=True)[0], 128))

    haze, ribbons = smoke.master()
    ground = tile.png(tile.big(1024, tile.UMBRA, square=True, letter=False, smoke=0, haze=0, fold=0, lamp=.16))
    both = smoke.reduce_to(Image.alpha_composite(haze, ribbons), 704)
    ground.alpha_composite(both, (160, 150))
    save("smoke", smoke.versions(haze, ribbons), smoke.reduce_to(ground, 128))

    # macOS's menu size, with a clear pixel around it. (`regenerate_the_bundle_icon` in src/appicon.rs makes the large one.)
    menu = Image.new("RGBA", (16, 16))
    menu.paste(tile.png(tile.small(14, "classic")), (1, 1))
    no_zeros(menu).save(out / "icon-macos-16.png")
    android(tile)


def android(tile):
    """The launcher's layers, 432 px for xxxhdpi. A launcher shows the middle 288 px and may cut
    them to a circle; the letter keeps inside the middle 264 px, which none cuts."""
    out = HERE / "android"
    out.mkdir(exist_ok=True)
    at = dict(k=1.94, cy=.512, widen=1.46)
    letter = tile.big(1296, tile.UMBRA, ground=False, fold=0, lamp=0, lift=0, haze=0, bloom=0, **at)
    tile.png(tile.shrink(letter, 432)).save(out / "ic_launcher_foreground.png")
    cloth = tile.big(1296, tile.UMBRA, letter=False, square=True, smoke=0, haze=0)
    tile.png(tile.shrink(cloth, 432)).convert("RGB").save(out / "ic_launcher_background.png")
    mark = tile.mark(1296, at["k"], at["cy"])
    tile.png(tile.shrink(np.dstack([np.ones((1296, 1296, 3), np.float32), mark]), 432)).save(out / "ic_launcher_monochrome.png")
    # The store rounds the corners itself.
    store = tile.big(1024, tile.UMBRA, square=True, k=3.44, cy=.52)
    tile.png(tile.shrink(store, 512)).save(out / "play_store.png")


def fonts():
    from fontTools.ttLib import TTFont
    from fontTools.varLib import instancer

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


def emblem():
    """The app icon's U without its tile and smoke, for the collapsed sidebar."""
    lit = Image.open(HERE / "android/ic_launcher_foreground.png").convert("RGBA")
    shape = Image.open(HERE / "android/ic_launcher_monochrome.png").convert("RGBA").getchannel("A")
    lit.putalpha(ImageChops.multiply(lit.getchannel("A"), shape.point(lambda a: min(255, a * 2))))
    lit.crop(shape.getbbox()).save(HERE / "emblem.png")


def folds():
    # The original holds two poses of the fabric side by side.
    both = Image.open(HERE / "umbra-folds.webp").convert("RGB")
    half = both.width // 2
    both.crop((0, 0, half, both.height)).save(HERE / "folds-a.jpg", quality=92)
    both.crop((half, 0, both.width, both.height)).save(HERE / "folds-b.jpg", quality=92)


def cover():
    """The theme's card in Settings › Themes."""
    card = Image.open(HERE / "folds-a.jpg").resize((480, 460), Image.LANCZOS).crop((0, 110, 480, 410))
    mark = Image.open(HERE / "umbra_icon.png").convert("RGBA")
    mark = mark.crop(mark.getbbox())
    mark.thumbnail((150, 150), Image.LANCZOS)
    card.paste(mark, ((480 - mark.width) // 2, (300 - mark.height) // 2), mark)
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
    if sys.argv[1:] == ["icons"]:
        sys.exit()
    fonts()
    wordmark()
    emblem()
    folds()
    cover()
    if len(sys.argv) > 1:
        reveal(sys.argv[1])
