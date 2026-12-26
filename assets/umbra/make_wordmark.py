"""Draws wordmark-large.png: the reveal's UMBRA letters, traced as outlines so they stay sharp at any size.

wordmark.png is lifted off a video frame and only 339 px wide. The coordinates below are its letter
edges, in its own pixels, so the two match in shape and light.

    python assets/umbra/make_wordmark.py
"""

from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).parent
# The frame's lettering, in its pixels, and how much larger it is drawn.
WIDTH, HEIGHT = 339.2, 61.0
SCALE = 4
# Drawn this much larger again, then averaged down for smooth edges.
SMOOTH = 8

# How brightly the frame lights a row of the letters, from their tops to their feet.
LIGHT = [238, 236, 234, 230, 226, 220, 213, 204, 193, 182, 170, 158, 146, 134, 123, 112, 102, 93, 85, 78, 74]
# The feet stay this bright, to read on a near-black page.
FEET = 122


def curve(a, b, c, d, steps=48):
    """A cubic Bézier from a to d, without its first point."""
    out = []
    for i in range(1, steps + 1):
        t = i / steps
        u = 1 - t
        out.append(tuple(u**3 * p + 3 * u * u * t * q + 3 * u * t * t * r + t**3 * s for p, q, r, s in zip(a, b, c, d)))
    return out


def corner(a, b, ka=0.5523, kb=0.5523, flat_first=True):
    """A quarter turn from a to b, leaving a level (flat_first) or upright."""
    (x0, y0), (x1, y1) = a, b
    if flat_first:
        return curve(a, (x0 + (x1 - x0) * ka, y0), (x1, y1 - (y1 - y0) * kb), b)
    return curve(a, (x0, y0 + (y1 - y0) * ka), (x1 - (x1 - x0) * kb, y1), b)


def letters():
    """Every outline: (what it adds, points). False cuts a counter out of the letter before it."""
    u = [(0, 0), (15, 0), (15, 36.5)]
    u += corner((15, 36.5), (28.1, 48.8), flat_first=False) + corner((28.1, 48.8), (41.2, 36.5))
    u += [(41.2, 0), (56, 0), (56, 34)]
    u += corner((56, 34), (28, 61), flat_first=False) + corner((28, 61), (0, 34))

    m = [(67.1, 0), (79.8, 0), (102, 36.8), (124.2, 0), (136.9, 0), (136.9, 61), (123, 61), (123, 24.4)]
    m += [(104.9, 54.8), (99.1, 54.8), (81.2, 24.4), (81.2, 61), (67.1, 61)]

    b = [(149, 0), (183, 0)]
    b += corner((183, 0), (202.5, 16), 0.62, 0.5)
    b += curve((202.5, 16), (202.5, 21.4), (200, 25.7), (195.6, 28.4))
    b += curve((195.6, 28.4), (202, 30.6), (206.1, 35.6), (206.1, 42.8))
    b += corner((206.1, 42.8), (182.5, 61), 0.56, 0.52, flat_first=False)
    b += [(149, 61)]
    b_top = [(163.4, 11), (180.6, 11)] + corner((180.6, 11), (188.4, 17.4)) + corner((188.4, 17.4), (180.6, 23.9), flat_first=False) + [(163.4, 23.9)]
    b_low = [(163.4, 34.1), (182.4, 34.1)] + corner((182.4, 34.1), (191.2, 41.8)) + corner((191.2, 41.8), (182.4, 49.5), flat_first=False) + [(163.4, 49.5)]

    r = [(214, 0), (243, 0)]
    r += corner((243, 0), (266.4, 20.6), 0.58, 0.55)
    r += curve((266.4, 20.6), (266.4, 30.4), (262, 36.9), (254.2, 40.4))
    r += [(268, 61), (252.4, 61), (241.1, 43.2), (228.4, 43.2), (228.4, 61), (214, 61)]
    r_top = [(228.4, 11.4), (240.6, 11.4)] + corner((240.6, 11.4), (252.2, 21.4)) + corner((252.2, 21.4), (240.6, 31.4), flat_first=False) + [(228.4, 31.4)]

    a = [(297.2, 0), (312.3, 0), (339.1, 61), (323.9, 61), (318.6, 47.6), (290.8, 47.6), (285.5, 61), (270.3, 61)]
    a_in = [(304.6, 14.2), (314.1, 35.8), (295.1, 35.8)]

    return [(True, u), (True, m), (True, b), (False, b_top), (False, b_low), (True, r), (False, r_top), (True, a), (False, a_in)]


def light(y):
    """The letters' brightness `y` (0 to 1) of the way down."""
    at = min(max(y, 0), 1) * (len(LIGHT) - 1)
    i = min(int(at), len(LIGHT) - 2)
    v = LIGHT[i] + (LIGHT[i + 1] - LIGHT[i]) * (at - i)
    return FEET + (v - LIGHT[-1]) * (LIGHT[0] - FEET) / (LIGHT[0] - LIGHT[-1])


def make_wordmark(path=HERE / "wordmark-large.png"):
    size = (round(WIDTH * SCALE), round(HEIGHT * SCALE))
    big = SCALE * SMOOTH
    mask = Image.new("L", (size[0] * SMOOTH, size[1] * SMOOTH))
    draw = ImageDraw.Draw(mask)
    for add, points in letters():
        draw.polygon([(x * big, y * big) for x, y in points], fill=255 if add else 0)
    mask = mask.resize(size, Image.BOX)
    out = Image.new("RGBA", size)
    for y in range(size[1]):
        v = round(light((y + 0.5) / size[1]))
        # Silver: a little blue in it, as in the frame. Clear pixels have it too, so scaling leaves no dark rim.
        out.paste((min(v, 250), min(v + 2, 252), min(v + 9, 255), 255), (0, y, size[0], y + 1))
    out.putalpha(mask)
    out.save(path, optimize=True)
    return out


if __name__ == "__main__":
    make_wordmark()
