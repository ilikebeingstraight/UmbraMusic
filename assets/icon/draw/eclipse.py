"""The "Eclipse" icon: the silver U in front of a thin corona, on a black tile.

The U is the original emblem (assets/umbra/umbra_icon.png): its outline is retraced so it stays
sharp at 1024 px, its shading and smoke are the original pixels.
Used by assets/umbra/make_assets.py. Needs Pillow, numpy and scipy.
"""
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage as nd
from scipy.interpolate import splev, splprep

ART = Path(__file__).resolve().parents[2] / "umbra"
N = 1024
COOL = np.array([0.945, 0.965, 1.0])  # the silver's tint

# ---- the emblem's outline, in the original's 320 px coordinates ------------------------------
A_OUT = [(59, 49.6), (65, 53.6), (72, 60), (80.6, 70), (86.6, 80), (90.2, 90), (91.9, 100), (92.5, 111), (92.5, 145), (92.5, 179),
         (93.6, 190), (96.2, 200), (101, 210), (109, 220), (115, 224.9), (125, 230.4), (135, 234), (145, 235.6), (155, 234.6), (165, 231.5), (174, 227), (180, 223)]
A_IN = [(59, 49.4), (67, 49.2), (75, 51.2), (85, 55.9), (95, 63.8), (105, 75.4), (112.4, 90), (115, 100), (116, 111), (116, 145), (116, 179),
        (117, 190), (119.6, 200), (125, 210.6), (135, 221.2), (145, 226.4), (155, 228.3), (165, 228), (173, 226.1), (180, 223)]
B_TOP = [(96, 228.6), (105, 235), (115, 240.6), (125, 244.2), (135, 245.9), (145, 245.4), (155, 242.8), (165, 238.9), (175, 232.7), (185, 223.7),
         (194.6, 211), (200.6, 200), (203.4, 190), (204.4, 178)]
B_BOT = [(69, 178), (69.1, 190), (70.1, 200), (72.4, 210), (75.2, 219), (80.3, 230), (86.2, 240), (95, 249.8), (105, 258.4), (115, 264.4), (125, 268.6),
         (135, 271.2), (144, 272), (155, 270.4), (165, 266.8), (175, 260.6), (185, 251.8), (194.8, 239), (200.5, 228), (203.3, 218), (205, 206), (205.4, 190), (204.8, 178)]
C_IN = [(261, 49.2), (253, 48.9), (245, 51), (235, 55.6), (225, 63), (215, 75), (207.2, 90), (205, 99), (204.2, 111), (204.2, 145), (204.2, 180),
        (203.4, 200), (201, 215), (196, 230), (186, 246), (176, 257), (166, 264)]  # below the bend it runs on under B
C_OUT = [(261, 49.4), (255, 54.3), (245, 62.5), (240, 69), (235, 77), (229.8, 90), (228, 100), (227.3, 111), (227.4, 145), (227.5, 188),
         (227.1, 200), (225.3, 210), (222.4, 220), (218.5, 230), (212.8, 240), (204.6, 250), (195, 257.3), (184, 263.4), (166, 268.5)]
D_OUT = [(290, 84), (285.5, 93.4), (281, 99.6), (275, 104.6), (265, 111), (260, 116.4), (255, 124.8), (252.4, 133), (251, 142), (250.8, 160), (251, 185),
         (250.4, 198), (248.1, 210), (244.6, 220), (239.9, 230), (233.5, 240), (225, 250), (215, 257.2), (205, 262.7), (190, 268), (176, 271)]
D_IN = [(290, 84), (280, 96.5), (274, 101.5), (265, 106.2), (255, 112.2), (245, 121), (240, 128), (235.6, 138), (232.6, 148.6), (230.4, 160), (229, 175), (222, 200)]
E_OUT = [(50.6, 68), (50.4, 80), (51.6, 90), (55.2, 101), (60.4, 110), (65.2, 120), (68.4, 130), (69.1, 142), (69.1, 160), (69, 178),
         (69.1, 190), (70.1, 200), (72.4, 210), (75.2, 219), (80.3, 230), (86.2, 240), (95, 249.8), (105, 258.4), (115, 264.4), (125, 268.6)]
E_IN = [(50.6, 68), (53, 82), (56, 91), (65, 102.6), (75, 109.4), (80, 116), (85.2, 126), (89.2, 137.5), (91.8, 150), (93, 170), (94, 190), (97, 203), (102, 214),
        (108, 224), (114, 236), (122, 246), (128, 256)]

# The same ribbon with its inner side tucked under the others: the original's own smoke fades it out there.
E_WIDE = E_IN[:9] + [(94, 178), (95.5, 192), (98.5, 203), (104, 213), (112, 222), (120, 228), (130, 232), (136, 240), (130, 252)]


def curve(pts, n=700):
    """A smooth line through the points; long straight runs get points of their own so they stay straight."""
    p = [pts[0]]
    for q in pts[1:]:
        k = int(np.hypot(q[0] - p[-1][0], q[1] - p[-1][1]) // 14) + 1
        a = p[-1]
        p += [(a[0] + (q[0] - a[0]) * i / k, a[1] + (q[1] - a[1]) * i / k) for i in range(1, k + 1)]
    p = np.array(p, float)
    d = np.r_[0, np.cumsum(np.hypot(*np.diff(p, axis=0).T))]
    tck, _ = splprep(p.T, u=d, s=len(p) * 0.035, k=3)
    return np.array(splev(np.linspace(0, d[-1], n), tck)).T


class View:
    """Where the emblem sits: `s` master pixels per original pixel, its centre at (cx, cy)."""

    def __init__(self, s, cx, cy, n=N, sy=None):
        self.s, self.cx, self.cy, self.n, self.sy = s, cx, cy, n, sy or s

    def to(self, p):
        return (np.asarray(p) - 160) * (self.s, self.sy) + (self.cx, self.cy)

    def mask(self, *edges, ss=4):
        """Coverage of the area between two edges."""
        pts = self.to(np.vstack([curve(edges[0]), curve(edges[1])[::-1]])) * ss
        im = Image.new("L", (self.n * ss,) * 2)
        ImageDraw.Draw(im).polygon([tuple(p) for p in pts], fill=255)
        return np.asarray(im.reduce(ss), np.float32) / 255

    def lift(self, a, order=3):
        """An original-sized plane, moved into this view."""
        m = self.n
        y, x = np.mgrid[0:m, 0:m].astype(np.float32)
        return nd.map_coordinates(a, [(y + 0.5 - self.cy) / self.s + 159.5, (x + 0.5 - self.cx) / self.s + 159.5], order=order, mode="constant").astype(np.float32)


def smooth(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0, 1)
    return t * t * (3 - 2 * t)


def blur(a, s):
    return nd.gaussian_filter(a, s, mode="constant")


def noise(n, cut, seed, tilt=2.2):
    """Tileable smooth noise, mean 0 and deviation 1; `cut` is the finest detail kept, in cycles per side."""
    r = np.random.default_rng(seed)
    f = np.hypot(*np.meshgrid(np.fft.fftfreq(n) * n, np.fft.fftfreq(n) * n))
    f[0, 0] = 1
    a = np.fft.ifft2(np.fft.fft2(r.standard_normal((n, n))) * f ** -tilt * np.exp(-(f / cut) ** 2) * (f >= 1.5)).real
    return ((a - a.mean()) / a.std()).astype(np.float32)


def around(theta, seed, lo, hi, tilt=1.0):
    """Smooth noise around the circle."""
    r = np.random.default_rng(seed)
    out = np.zeros_like(theta)
    for k in range(lo, hi):
        out += np.cos(k * theta + r.uniform(0, 7)) * r.normal() * k ** -tilt
    return out / out.std()


def tile(n, ss=4, radius=0.22, k=2.35):
    """Coverage of the rounded square, edge to edge; `k` over 2 eases its corners into the sides."""
    m = n * ss
    c = np.abs((np.arange(m) + 0.5) / m * 2 - 1).astype(np.float32)
    c = np.maximum(c - (1 - 2 * radius), 0) / (2 * radius)
    c = c ** k
    return ((c[None] + c[:, None]) <= 1).reshape(n, ss, n, ss).mean((1, 3)).astype(np.float32)


# ---- master ------------------------------------------------------------------------------------
R = 416.0
CX, CY = 512.0, 518.0
U = View(3.36, 512, 508)


def strength(th):
    """How much light passes the disc at each angle: most at the upper right, least at the lower left."""
    return 0.10 + 0.90 * smooth(-1.0, 1.0, np.cos(th - np.radians(-56))) ** 1.3


def corona():
    """The ring and its light (linear), its smoke, and the disc in front of the sun."""
    y, x = np.mgrid[0:N, 0:N].astype(np.float32)
    dx, dy = x + 0.5 - CX, y + 0.5 - CY
    r, th = np.hypot(dx, dy), np.arctan2(dy, dx)
    d = r - R
    power = strength(th)
    rays = around(th, 5, 3, 40, 0.8)
    fine = around(th, 11, 20, 150, 0.35)
    reach = np.clip(1 + 0.30 * rays + 0.07 * fine, 0.35, 2.4)
    out = np.maximum(d, 0)
    width = 2.0 + 3.4 * power
    light = np.exp(-(np.where(d < 0, d / 2.2, d / width)) ** 2) * (0.16 + 2.5 * power)
    on = smooth(-3, 1, d)
    light = light + on * np.exp(-out / (9 * reach)) * 0.50 * power
    light = light + on * np.exp(-out / (30 * reach)) * 0.17 * power
    light = light + on * np.exp(-out / 95) * 0.045 * power
    inner = np.exp(np.minimum(d, 0) / 14) * (d <= 0) * 0.05 * power
    return light, inner, d, th, power


def smoke(steps=120, dt=2.0, seed=33):
    """Smoke bleeding off the ring: the ring's light carried along a swirling wind."""
    psi = noise(N, 7, seed, 1.6) * 60 + noise(N, 16, seed + 1, 1.4) * 9
    vy, vx = np.gradient(psi)
    vx, vy = vy, -vx  # curl: no sources, only swirls
    k = 0.75 / np.sqrt((vx ** 2 + vy ** 2).mean())
    y, x = np.mgrid[0:N, 0:N].astype(np.float32)
    dx, dy = x - CX, y - CY
    r = np.hypot(dx, dy) + 1
    # Off the ring and round it, and a little up, as smoke goes.
    vx = vx * k + 0.50 * dx / r - 0.40 * dy / r
    vy = vy * k + 0.50 * dy / r + 0.40 * dx / r - 0.34
    grain = noise(N, 40, seed + 2, 1.0)
    # Soft enough to follow on every other pixel.
    px, py = x[::2, ::2] + 0.5, y[::2, ::2] + 0.5
    total = np.zeros_like(px)
    for i in range(steps):
        at = [py, px]
        ux, uy, g = (nd.map_coordinates(f, at, order=1, mode="nearest") for f in (vx, vy, grain))
        px, py = px - ux * dt, py - uy * dt
        q = np.hypot(px - CX, py - CY) - R
        lit = np.exp(-(q / 9.0) ** 2) * (0.25 + 0.75 * strength(np.arctan2(py - CY, px - CX)))
        total += lit * np.clip(0.55 + 0.75 * g, 0, 2.4) * np.exp(-i * dt / 100)
    total = nd.zoom(total, 2, order=1)
    total = blur(total / np.percentile(total, 99.3), 1.2)
    total = total ** 1.35
    return 1.4 * total / (0.40 + total)  # no lightning: the thickest strands stay smoke


def emblem(view):
    """The original's pixels in this view: (soft layer rgba, ribbons' own shading, masks)."""
    src = np.asarray(Image.open(ART / "umbra_icon.png").convert("RGBA"), np.float32) / 255
    rgb, a = src[..., :3], src[..., 3]
    lum = rgb @ np.array([0.3, 0.59, 0.11], np.float32)
    small = View(1, 160, 160, 320)
    parts = {"A": (A_OUT, A_IN), "B": (B_TOP, B_BOT), "C": (C_IN, C_OUT), "D": (D_IN, D_OUT), "E": (E_OUT, E_WIDE)}
    masks, shade, solid = {}, {}, {}
    for k, e in parts.items():
        masks[k] = view.mask(*e)
        core = nd.grey_erosion(small.mask(*e), 3)
        # Each ribbon's shading spread past its own edge, so the new sharp outline cuts clean colour.
        num, den = np.zeros_like(lum), np.zeros_like(lum)
        for s, w in ((2.4, 1), (5, 0.02), (11, 0.001)):
            num += w * blur(lum * core * a, s)
            den += w * blur(core * a, s)
        shade[k] = view.lift(num / np.maximum(den, 1e-6), 1)
        wide = blur(core, 1) + 1e-3 * blur(core, 4)
        solid[k] = np.clip(view.lift((blur(a * core, 1) + 1e-3 * blur(a * core, 4)) / np.maximum(wide, 1e-7), 1) * 1.03, 0, 1)
    soft_a, soft_l = np.clip(view.lift(a), 0, 1), np.clip(view.lift(lum * a), 0, 1)
    # The original's haze has the weave of its fabric in it: only what stands clear of that is smoke.
    soft_l = blur(soft_l * smooth(0.035, 0.15, blur(soft_l, 7)), 2.6)
    x = (np.mgrid[0:view.n, 0:view.n][1] + 0.5 - view.cx) / view.s + 160
    hard = dict(masks)
    masks["B"] = masks["B"] * smooth(86, 122, x)
    masks["C"] = masks["C"] * smooth(172, 194, x)
    masks["D"] = masks["D"] * smooth(184, 226, x)
    masks["E"] = masks["E"] * smooth(124, 104, x)
    return soft_a, soft_l, solid, masks, hard, shade


def edge(m, w):
    """1 at a mask's edge, falling to 0 `w` pixels inside it."""
    dist = nd.distance_transform_edt(m > 0.5)
    return np.exp(-(dist / w) ** 1.4) * m, dist


def master(square=False):
    """The tile at 1024 px, and its light and smoke with nothing in front, for `small`."""
    light, inner, d, th, power = corona()
    fumes = smoke()
    disc = smooth(1.5, -1.5, d)

    ground = 0.0045 * (1 - 0.7 * disc)

    soft_a, soft_l, alpha, M, H, S = emblem(U)
    front = np.clip(M["A"] + M["B"] + M["C"], 0, 1)
    body = np.clip(front + M["D"] + M["E"], 0, 1)

    # The U stands in front: it darkens the ring just around itself.
    shadow = np.clip(1.25 * blur(front, 9) + 0.7 * blur(body, 20), 0, 1)
    veil = 1 - 0.86 * shadow
    fum = fumes ** 1.6 * (0.015 + 0.19 * smooth(-34, 6, d)) * (0.18 + 0.82 * power)
    glow = (light + inner + fum) * veil + ground
    # Light spilling round the emblem from behind.
    halo = blur(front, 40) * 0.012

    lin = glow + halo
    img = lin[..., None] * COOL
    bare = np.clip((1 - np.exp(-(light + fum) * 1.75)) / 0.8262, 0, 1) ** (1 / 1.35)
    bare = Image.fromarray((bare * 255).astype(np.uint8))

    # The emblem's own smoke and rear ribbons, from the original.
    wisps = soft_l * (1 - body)
    img = img * (1 - 0.8 * (soft_a * (1 - body)))[..., None] + (wisps * 0.62)[..., None] * COOL
    for k, gain in (("E", 0.80), ("D", 0.80)):
        rim, _ = edge(H[k], 3.5)
        tone = S[k] * gain
        cover = M[k] * alpha[k]
        tone = tone * tone * 1.25 + 0.30 * rim * smooth(0.1, 0.5, tone)
        img = img * (1 - cover[..., None]) + (tone * cover)[..., None] * COOL

    # The front ribbons: the original's shading, deeper, with a lit bevel.
    behind = np.clip(blur(light, 30) * 3, 0, 1)
    y = np.mgrid[0:N, 0:N][0].astype(np.float32)
    for k in ("C", "A", "B"):
        rim, dist = edge(H[k], 3.2)
        hair = np.exp(-((dist - 2.2) / 1.6) ** 2)
        tone = np.clip(S[k], 0, 1) ** 2.0
        # Turned a little towards the light on one side and away from it on the other.
        gy, gx = np.gradient(blur(dist, 2.5))
        side = -(gx * 0.55 - gy * 0.83)
        tone = tone * (1 + 0.36 * side * np.exp(-dist / 13) + 0.20 * side * np.exp(-dist / 40))
        wide = np.clip(dist / 34, 0, 1)
        tone = tone * (0.80 + 0.08 * wide) + (0.22 + 0.5 * behind) * hair * smooth(0.12, 0.5, tone)
        cover = M[k] * np.where(y < U.to((0, 75))[1], alpha[k], 1)
        # Where one ribbon passes over another it casts a shadow on it.
        if k != "C":
            cast = np.clip(blur(M[k], 7) * 1.3, 0, 1) * (1 - M[k]) * front
            img = img * (1 - 0.62 * cast)[..., None]
        img = img * (1 - cover[..., None]) + (tone * cover)[..., None] * COOL

    # The ring shines over the edges it touches.
    img = img + (blur(light * veil, 14) * 0.10)[..., None] * COOL
    out = 1 - np.exp(-img * 1.75)
    out = out / (1 - np.exp(-1.75 * 1.0)) * 0.985
    out = np.clip(out, 0, 1) ** (1 / 1.35)
    return finish(out, N, square=square), bare


def finish(rgb, n, border=1.0, square=False):
    t = np.ones((n, n), np.float32) if square else tile(n)
    if border and not square:
        # A hairline of light on the tile's edge, stronger at the top.
        y = np.linspace(0, 1, n)[:, None]
        inside = nd.distance_transform_edt(np.pad(t > 0.5, 1))[1:-1, 1:-1]
        line = np.exp(-((inside - 1.5) / (n / 1024 * 3.0)) ** 2) if n > 64 else (inside > 0) * (inside < 1.5)
        line = line * (0.20 - 0.11 * y) * border
        rgb = rgb + (line[..., None]) * COOL
    px = np.dstack([np.clip(rgb, 0, 1), t])
    px = np.round(px * 255 + 0).astype(np.uint8)
    px[..., :3] = np.maximum(px[..., :3], 1)
    return Image.fromarray(px, "RGBA")


# ---- small sizes: drawn for their pixels, not shrunk ------------------------------------------
# half: half the U's mouth, w: its stems, both in whole pixels so every upright edge is crisp.
SMALL = {
    16: dict(half=2, w=3, bowl=2.8, flare=1.6, top=1.7, bottom=13.8, r=7.15, line=1.0, ring=0.56, gap=1.0),
    20: dict(half=3, w=3, bowl=3.0, flare=2.2, top=2.2, bottom=17.2, r=9.05, line=1.05, ring=0.66, gap=1.0),
    24: dict(half=4, w=4, bowl=3.9, flare=2.4, top=2.6, bottom=20.8, r=10.95, line=1.15, ring=0.74, gap=1.0),
    32: dict(half=6, w=4, top=3.4, bottom=27.8, r=14.5, line=1.3, ring=0.88, gap=1.0),
    40: dict(half=7, w=5, top=4.0, bottom=34.8, r=17.9, line=1.4, ring=0.92, gap=1.1),
    48: dict(half=9, w=5, top=4.6, bottom=41.8, r=21.2, line=1.5, ring=0.95, gap=1.2),
}


def plain_u(p, n, ss):
    """The emblem's outline boiled down for 24 px and less: two flared stems and a round bowl."""
    g, w, f, top, bot = p["half"], p["w"], p["flare"], p["top"], p["bottom"]
    knee = top + 1.15 * (w + f)
    yb = bot - (g + w) * 1.0
    t = np.linspace(0, np.pi / 2, 60)
    blunt = 0.42 * w
    inner = np.c_[g + (w + f) * (1 - np.sin(t[::-1])), knee - (knee - top) * np.cos(t[::-1])]
    outer = np.c_[g + w + f * (1 - np.sin(t[::-1])), knee - (knee - top - blunt) * np.cos(t[::-1])]
    bowl_out = np.c_[(g + w) * np.cos(t), yb + (bot - yb) * np.sin(t)]
    bowl_in = np.c_[g * np.cos(t), yb + (bot - p["bowl"] - yb) * np.sin(t)]
    # inner edge down from the tip, across the bowl, then the outer edge back up
    right_in = np.vstack([inner[::-1] if inner[0, 1] > inner[-1, 1] else inner, bowl_in])
    right_out = np.vstack([outer[::-1] if outer[0, 1] > outer[-1, 1] else outer, bowl_out])
    flip = lambda q: q[::-1] * (-1, 1)
    pts = np.vstack([right_in, flip(right_in), (right_out * (-1, 1)), right_out[::-1]])
    pts = (pts + (n / 2, 0)) * ss
    im = Image.new("L", (n * ss,) * 2)
    ImageDraw.Draw(im).polygon([tuple(q) for q in pts], fill=255)
    return np.asarray(im, np.float32) / 255


def small(n, light):
    """`light` is what `master` returned beside the tile."""
    p = SMALL[n]
    ss = 960 // n
    m = n * ss
    yy, xx = (np.mgrid[0:m, 0:m].astype(np.float32) + 0.5) / ss
    d = np.hypot(xx - n / 2, yy - n / 2) - p["r"]
    power = 0.26 + 0.74 * strength(np.arctan2(yy - n / 2, xx - n / 2))
    out = np.maximum(d, 0)
    img = 0.022 + (d > 0) * power * (0.34 * np.exp(-out / (0.035 * n)) + 0.15 * np.exp(-out / (0.12 * n)))
    h = (yy - p["top"]) / (p["bottom"] - p["top"])
    if n >= 32:
        img = np.maximum(img * 0.8, np.asarray(light.resize((m, m), Image.LANCZOS), np.float32) / 255 * smooth(0.5, 1.5, d) * 0.9)
    ring = smooth(p["line"] / 2 + 0.05, p["line"] / 2 - 0.05, np.abs(d)) * power * p["ring"]
    img = np.maximum(img, ring)
    if n >= 32:
        # The emblem itself, stretched so its stems land on whole pixels, and a little heavier.
        sx = (2 * p["half"] + p["w"]) / 111.55
        grow = max((p["w"] - 23.4 * sx) / 2, 0)
        sy = (p["bottom"] - p["top"] - 2 * grow) / (272 - 49)
        v = View(sx * ss, (n / 2 - 0.05 * sx) * ss, (p["top"] + grow + 111 * sy) * ss, m, sy * ss)
        M = {k: v.mask(*e, ss=1) for k, e in dict(A=(A_OUT, A_IN), B=(B_TOP, B_BOT), C=(C_IN, C_OUT), D=(D_IN, D_OUT), E=(E_OUT, E_IN)).items()}
        x, y = (xx * ss - v.cx) / v.s + 160, (yy * ss - v.cy) / v.sy + 160
        far = lambda a: nd.distance_transform_edt(a < 0.5) / ss
        layers = [("E", 0.31, smooth(262, 215, y)), ("D", 0.42, smooth(262, 200, y)), ("C", 0.96 - 0.62 * smooth(188, 262, y), 1),
                  ("A", 0.97 - 0.36 * smooth(185, 240, y), 1), ("B", 0.52 + 0.45 * smooth(95, 185, x), smooth(72, 100, x))]
        away = np.minimum.reduce([far(M["A"]), far(M["C"]), far(M["B"] * (x > 100))])
        img = img * (0.10 + 0.90 * smooth(grow + p["gap"] * 0.5, grow + p["gap"] * 1.2, away))
        for k, tone, solid in layers:
            q = far(M[k])
            if k in "ABC":
                img = img * (1 - 0.75 * smooth(grow + 0.55, grow, q) * solid)  # a dark line where ribbons cross
            g = grow if k in "ABC" else grow * 0.4
            cover = smooth(g + 0.02, g - 0.02, q) * solid
            tone = tone - 0.22 * smooth(0.16, 0.0, h) * (k in "AC")
            img = img * (1 - cover) + tone * cover
    else:
        u = plain_u(p, n, ss)
        away = nd.distance_transform_edt(u < 0.5) / ss
        img = img * (0.10 + 0.90 * smooth(p["gap"] * 0.55, p["gap"] * 1.25, away))
        side = xx / n
        tone = 0.985 - 0.30 * smooth(0.66, 0.95, h) * smooth(0.62, 0.30, side) - 0.14 * smooth(0.20, 0.0, h)
        img = img * (1 - u) + tone * u
    img = img.reshape(n, ss, n, ss).mean((1, 3))
    return finish(img[..., None] * COOL, n, 1.0 if n > 24 else 0.5)
