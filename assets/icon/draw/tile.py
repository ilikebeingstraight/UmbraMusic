"""The Umbra tiles: a silver U on black fabric, and the same letter on other grounds.

`big` draws a tile at any size (meant to be shrunk), `small` one for its own pixels. The
ribbons are retraced from umbra_icon.png, which is only 320 px, so their edges stay sharp.
Used by assets/umbra/make_assets.py. Needs Pillow and numpy.
"""
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

ART = Path(__file__).resolve().parents[2] / "umbra"
F = np.float32

# ---------------------------------------------------------------- helpers

def box(a, r, axis):
    """Running mean of radius r (edges repeat)."""
    n = a.shape[axis]
    r = min(int(r), n - 1)
    if r < 1:
        return a
    pad = [(0, 0)] * a.ndim
    pad[axis] = (r + 1, r)
    c = np.cumsum(np.pad(a, pad, mode="edge"), axis=axis, dtype=np.float64)
    hi = np.take(c, np.arange(2 * r + 1, n + 2 * r + 1), axis=axis)
    lo = np.take(c, np.arange(0, n), axis=axis)
    return ((hi - lo) / (2 * r + 1)).astype(F)

def blur(a, sigma):
    """Three box passes, close enough to a gaussian."""
    if sigma < 0.4:
        return a
    w = np.sqrt(4 * sigma * sigma + 1)
    for r in (int((w - 1) / 2), int(round((w - 1) / 2)), int(np.ceil((w - 1) / 2))):
        a = box(box(a, r, 0), r, 1)
    return a

def guided(a, r, eps):
    """Smooths noise and 8-bit steps but keeps the fold edges."""
    f = lambda x: box(box(x, r, 0), r, 1)
    m = f(a); v = np.maximum(f(a * a) - m * m, 0)
    k = v / (v + eps)
    return f(k) * a + f(m - k * m)

def smooth(a, lo, hi):
    t = np.clip((a - lo) / (hi - lo), 0, 1)
    return t * t * (3 - 2 * t)

def resize(a, n):
    m = Image.fromarray(a.astype(F), "F") if a.ndim == 2 else None
    return np.asarray(m.resize((n, n), Image.BICUBIC), F)

def spline(p, n):
    """Catmull-Rom through the points, n samples spread evenly over the knots."""
    p = np.asarray(p, float)
    q = np.vstack([2 * p[0] - p[1], p, 2 * p[-1] - p[-2]])
    t = np.linspace(0, len(p) - 1 - 1e-9, n); i = t.astype(int); f = (t - i)[:, None]
    a, b, c, d = q[i], q[i + 1], q[i + 2], q[i + 3]
    s = 0.5 * (2 * b + (c - a) * f + (2 * a - 5 * b + 4 * c - d) * f**2 + (3 * b - a - 3 * c + d) * f**3)
    # iron out the small kinks of hand-placed points, leaving the two ends where they are
    r = int(n / (len(p) - 1) * .55)
    for _ in range(2):
        e = np.vstack([2 * s[0] - s[r:0:-1], s, 2 * s[-1] - s[-2:-r - 2:-1]])
        k = np.cumsum(np.vstack([np.zeros((1, 2)), e]), 0)
        s = (k[2 * r + 1:] - k[:-2 * r - 1]) / (2 * r + 1)
    return s

# ---------------------------------------------------------------- the emblem, traced from umbra_icon.png
# Every ribbon is a list of (left edge, right edge) pairs in the art's own 320 px space.
INNER = [((58,46.5),(58.5,46.3)),((68,55),(73,50)),((76,64),(84,55)),((84,76),(97,65)),((90,92),(109,82)),
  ((92.5,108),(115,98)),((92.5,125),(116,118)),((92.5,150),(116,150)),((92.5,184),(116,183)),((96,200),(119,200)),
  ((105,215),(128,214)),((118,228),(140,223.5)),((134,235),(153,227.5)),((150,236),(164,227.5)),((166,231.5),(172,226)),((180,222.5),(180,222.3))]
RIGHT = [((258,46.5),(258.5,47)),((244,50.5),(250,56.5)),((231,58),(242,67)),((219,70),(235,79)),((210,85),(230,93)),
  ((205,100),(228,108)),((204,118),(228,122)),((204,150),(228,150)),((204,186),(228,186)),((204,205),(227,204)),
  ((200,225),(221,226)),((191,245),(209,245)),((178,259),(193,259)),((160,268),(172,269))]
SWEEP = [((50,70),(50.5,70)),((51,84),(54,88)),((56,98),(66,102)),((64,111),(76,112)),((68.5,126),(85,126)),((69,145),(91,145)),
  ((69,170),(91,168)),((69,188),(91,186)),((72,207),(93,200)),((80,227),(97.5,213)),((92,245),(106.5,226.5)),((108,259),(119,238)),
  ((125,268),(135,244.6)),((143,271.5),(150,244)),((162,268),(164.5,238)),((180,257),(178,228.5)),((193,241),(189,217)),
  ((201,222),(198,204)),((204.6,204),(201.4,193)),((203.2,183),(203.0,183))]
# The sweep without its left arm: a crescent that starts at a point under the inner ribbon.
CRESCENT = [((87.5,204),(87.8,204)),((91.5,227),(97.5,220.5)),((102.5,248),(109.5,233.5)),((121,264.5),(128,242.5))] + SWEEP[13:]
OUTER = [((288,84),(288.3,84.5)),((281,97),(283,98)),((266,106),(272,105.5)),((252,115),(261,113.5)),((241,128),(254,125)),
  ((234,143),(251,138)),((229,162),(250.5,156)),((227,185),(250.5,182)),((226,204),(250,200)),((220,226),(245,219)),
  ((209,245),(234,239)),((193,259),(217,256)),((172,269),(194,267))]
BACK = [((270,74),(270.5,75)),((258,84),(268,88)),((246,93),(262,100)),((237,106),(255,112)),((231,124),(244,126)),((229,145),(236,145)),((228.5,165),(230,165))]

class Place:
    """Art space to pixels."""
    def __init__(s, n, scale, cx, cy):
        s.n, s.k = n, scale * n / 1024
        s.off = np.array([cx * n - 159 * s.k, cy * n - 160 * s.k])
    def __call__(s, p):
        return np.asarray(p, float) * s.k + s.off

def ribbon(pairs, at, widen=1.0, slim_from=None):
    """Coverage plus u (across, 0..1) and v (along, in knots) for one ribbon.

    From knot `slim_from` on, the widening tapers away, so the tip still lies along its neighbour.
    """
    n = at.n
    if slim_from:
        widen = 1 + (widen - 1) * (1 - smooth(np.linspace(0, len(pairs) - 1, 2400)[:, None], slim_from, slim_from + 4))
    L, R = spline([p[0] for p in pairs], 2400), spline([p[1] for p in pairs], 2400)
    mid, half = (L + R) / 2, (R - L) / 2 * widen
    L, R = at(mid - half), at(mid + half)
    k = 4
    im = Image.new("L", (n * k // 2, n * k // 2))
    ImageDraw.Draw(im).polygon([tuple(q) for q in np.vstack([L, R[::-1]]) * k / 2], fill=255)
    cov = np.asarray(im.resize((n, n), Image.BOX), F) / 255
    # scatter a dense (u, v) grid over the pixels, then fill the pinholes by a normalised blur
    m = int(max(np.hypot(*(R - L).T).max() * 1.6, 8))
    u = np.linspace(-0.04, 1.04, m)[None, :]
    v = np.linspace(0, len(pairs) - 1, 2400)[:, None]
    x = (L[:, :1] + (R - L)[:, :1] * u); y = (L[:, 1:] + (R - L)[:, 1:] * u)
    ix, iy = np.clip(x, 0, n - 1).astype(int), np.clip(y, 0, n - 1).astype(int)
    idx = (iy * n + ix).ravel()
    w = np.bincount(idx, minlength=n * n).reshape(n, n).astype(F)
    U = np.bincount(idx, np.broadcast_to(u, x.shape).ravel(), n * n).reshape(n, n).astype(F)
    V = np.bincount(idx, np.broadcast_to(v, x.shape).ravel(), n * n).reshape(n, n).astype(F)
    s = max(n / 1024, .5)
    w2, U2, V2 = blur(w, s), blur(U, s), blur(V, s)
    ok = w2 > 1e-4
    U2 = np.where(ok, U2 / np.maximum(w2, 1e-4), 0.5); V2 = np.where(ok, V2 / np.maximum(w2, 1e-4), 0)
    return cov, U2.astype(F), V2.astype(F)

def key(v, pts):
    x, y = zip(*pts)
    return np.interp(v, x, y).astype(F)

# ---------------------------------------------------------------- tile

def squircle(n, inset=0.0, r=0.235, p=2.6, aa=None):
    """Rounded square with continuous corners. Returns a signed distance-ish field in px (inside > 0)."""
    c = (np.arange(n, dtype=F) + .5) / n * 2 - 1
    x, y = np.abs(c)[None, :], np.abs(c)[:, None]
    R = r * 2
    qx, qy = np.maximum(x - (1 - R), 0), np.maximum(y - (1 - R), 0)
    corner = R - (qx**p + qy**p) ** (1 / p)
    edge = np.minimum(1 - x, 1 - y)
    d = np.where((qx > 0) & (qy > 0), corner, edge)
    return (d * n / 2 - inset).astype(F)

def fabric(n, crop, gain, gamma, src="folds-b.jpg", flip=False):
    im = Image.open(ART / src).convert("RGB")
    a = np.asarray(im, F).mean(2) / 255
    a = guided(a, 5, 2e-5)
    x, y, w = crop
    a = a[y:y + w, x:x + w]
    if flip:
        a = a[:, ::-1]
    a = resize(a, n)
    a = blur(np.maximum(a - 0.006, 0), n / 1024 * 1.2)
    return np.clip(a * gain, 0, 4) ** gamma

# ---------------------------------------------------------------- smoke

def field(n, cell, seed):
    """Curl of smooth noise: swirls that never bunch up."""
    g = np.random.default_rng(seed).standard_normal((n, n)).astype(F)
    k = np.fft.rfft2(g); fy = np.fft.fftfreq(n)[:, None]; fx = np.fft.rfftfreq(n)[None, :]
    f = np.sqrt(fx**2 + fy**2)
    s = np.fft.irfft2(k * np.exp(-(f * cell * 1.2) ** 2), (n, n))
    vy, vx = np.gradient(s)
    m = np.sqrt((vx**2 + vy**2).mean())
    return (vy / m).astype(F), (-vx / m).astype(F)

# Each wisp is a sheet of fine strands that follows a drawn path and folds over itself; where the
# sheet turns edge-on the strands crowd together, which is what makes real smoke look silky.
# path in art units, start and end half-width, folds, phase, strength
# They all lean the same way, as if one draught carried them; mirrored curls would look like horns.
WISPS = [
  ([(82,65),(70,54),(58,44),(52,32),(57,20),(70,12),(86,11),(100,6),(112,-6)], 3.5, 17, .9, .4, .72),
  ([(76,59),(62,48),(48,40),(40,28),(42,14),(52,2),(60,-10)], 3.0, 16, .8, 2.2, .34),
  ([(238,60),(250,51),(262,41),(268,28),(262,15),(266,3),(278,-8)], 3.5, 18, .9, 1.3, .72),
  ([(244,55),(258,46),(274,39),(288,29),(294,15),(304,4)], 3.0, 16, .8, 3.6, .36),
  ([(266,107),(281,98),(293,86),(299,71),(296,56),(304,42)], 2.5, 15, .8, 5.0, .34),
  ([(60,104),(52,90),(46,76),(38,64),(34,50),(40,36)], 2.5, 15, .8, .9, .26),
]

def smoke(at, n, strands=700, seed=5):
    rng = np.random.default_rng(7)
    out = np.zeros(n * n, F)
    fx, fy = field(512, 70, seed); gx, gy = field(512, 26, seed + 1)
    for path, w0, w1, folds, ph, power in WISPS:
        m = 2200 if n > 1024 else 1300
        base = spline(path, m)
        d = np.gradient(base, axis=0); d /= np.linalg.norm(d, axis=1, keepdims=True)
        nrm = np.stack([-d[:, 1], d[:, 0]], 1)
        t = np.linspace(0, 1, m)[:, None]
        q = np.linspace(-1, 1, strands)[None, :]
        q = q + rng.random((m, strands)) * 2 / strands
        turn = 2 * np.pi * folds * t + ph
        off = .62 * np.sin(q * 1.9 + turn) + .30 * np.sin(q * 4.3 - turn * 1.7 + 1) + .16 * np.sin(q * 8.5 + turn * 2.3)
        wide = w0 + (w1 - w0) * t ** 1.15
        p = base[:, None, :] + nrm[:, None, :] * (off * wide)[..., None]
        p = at(p) / at.n
        i = (np.clip(p[..., 1] * 512, 0, 511).astype(int), np.clip(p[..., 0] * 512, 0, 511).astype(int))
        px = (p[..., 0] + t * (.010 * fx[i] + .0035 * gx[i])) * n
        py = (p[..., 1] + t * (.010 * fy[i] + .0035 * gy[i])) * n
        w = np.broadcast_to(smooth(t, 0, .10) * (1 - smooth(t, .30, 1.0)) ** 1.1, px.shape)
        ok = (px > 1) & (py > 1) & (px < n - 2) & (py < n - 2)
        ix, iy = np.floor(px).astype(int), np.floor(py).astype(int); ax, ay = px - ix, py - iy
        for jx, wx in ((0, 1 - ax), (1, ax)):
            for jy, wy in ((0, 1 - ay), (1, ay)):
                k = (iy + jy)[ok] * n + (ix + jx)[ok]
                out += np.bincount(k, (w * wx * wy)[ok], n * n).astype(F) * power * (n * n / (m * strands))
    return out.reshape(n, n) / 90

# ---------------------------------------------------------------- the letter's metal and the grounds

def tint(v, c=(.945, .97, 1.015)):
    """A grey plane with a breath of blue in it."""
    return v[..., None] * np.array(c, F)


def silver(v):
    """Slate blue in the shadows, clean near-white in the light."""
    v = v[..., None]
    t = np.clip(v, 0, 1)
    return v * (np.array([.86, .935, 1.03], F) * (1 - t) + np.array([.965, .985, 1.0], F) * t)


def ink(v):
    """Polished black: the silver's light and dark, far down the scale."""
    v = np.clip(v, 0, 1)
    return tint(.015 + .30 * v ** 2.6, (.92, .97, 1.08))


def over(img, rgb, a):
    a = a[..., None]
    return img * (1 - a) + rgb * a


def screen(img, add):
    return 1 - (1 - np.clip(img, 0, 1)) * (1 - np.clip(add, 0, 1))


# k: pixels per original pixel at 1024. cy: the letter's middle. widen: how heavy the ribbons
# are. part: how far the sweeping ribbon's left arm fades, 1 for none. ghost: the rear ribbons.
UMBRA = dict(k=3.66, cy=.528, widen=1.30, part=0, smoke=.72, haze=.17, fold=.74, ghost=1.0, arm=.03, rim=6, rim_lit=.88,
             lamp=.27, lift=.055, bloom=1.0, cloth=(.95, .98, 1.03), light=(.90, .96, 1.05), metal=silver, bright=False)
STYLES = {
    "classic": UMBRA,
    # Dark blue satin.
    "midnight": {**UMBRA, "fold": 1.0, "lamp": .26, "lift": .07, "cloth": (.42, .55, 1.22), "light": (.46, .60, 1.22)},
    # A light tile with a black letter.
    "silver": {**UMBRA, "metal": ink, "bright": True, "smoke": .55, "haze": .10, "bloom": 0},
    # Only the letter, on black.
    "noir": {**UMBRA, "k": 3.80, "cy": .513, "widen": 1.34, "part": 1, "ghost": 0, "smoke": 0, "haze": 0, "fold": 0, "lamp": 0, "lift": 0,
             "bloom": 0, "rim": 5, "rim_lit": .34},
}


def big(n, style, square=False, letter=True, ground=True, **change):
    """The tile, n px, as floats 0..1 with alpha. `square` leaves its corners and rim out."""
    o = {**style, **change}
    s = n / 1024
    rng = np.random.default_rng(7)
    d = squircle(n)
    yy, xx = np.mgrid[0:n, 0:n].astype(F) / n
    at = Place(n, o["k"], .5, o["cy"])
    dark = not o["bright"]

    def glow(img, v, c):
        """Light on a dark tile; on a light one the same shape as shadow."""
        return screen(img, tint(v, c)) if dark else img * (1 - np.clip(v, 0, 1) * .9)[..., None]

    # The fabric is quieter inside the U, so the letter stays clean.
    f = fabric(n, (0, 0, 1060), 4.6, 1.32, flip=True) if o["fold"] else np.zeros((n, n), F)
    calm = 1 - .62 * np.exp(-((np.abs(xx - .5) / .17) ** 4 + (np.abs(yy - .50) / .24) ** 4))
    lit = (.62 + .55 * np.exp(-(((xx - .5) / .42) ** 2 + ((yy - .72) / .30) ** 2))) * calm
    halo = np.exp(-(((xx - .5) / .22) ** 2 + ((yy - .47) / .25) ** 2))
    wide = np.exp(-(((xx - .5) / .44) ** 2 + ((yy - .42) / .44) ** 2))
    if dark:
        img = tint((.012 if o["fold"] else 0) + o["lift"] * smooth(yy, .9, 0) + o["fold"] * f * lit, o["cloth"])
        img = screen(img, tint(o["lamp"] * (halo + .24 * wide), o["light"]))
    else:
        # The same folds in white satin: grey in the hollows, white on the ridges.
        ridge = np.clip(f, 0, 1) ** .55
        img = tint(np.clip(.60 + .22 * smooth(yy, 1, 0) + .34 * ridge * (.4 + .6 * calm) + .13 * halo, 0, 1), (.965, .985, 1.02))

    # Smoke off the four tips: dense at the metal, loose up in the air.
    sm = np.zeros((n, n), F)
    if o["smoke"]:
        raw = smoke(at, n)
        far = smooth(yy, at((0, 62))[1] / n, at((0, 8))[1] / n)
        sm = 1 - np.exp(-.85 * (blur(raw, 1.4 * s) * (1 - .75 * far) + blur(raw, 5 * s) * .85 * far))
        img = glow(img, np.clip(o["smoke"] * (sm + .95 * blur(sm, 16 * s)), 0, .9), (.92, .965, 1.02))
    # The art's own smoke, thin, in and around the U.
    if o["haze"]:
        art = Image.fromarray(np.asarray(Image.open(ART / "umbra_icon.png").getchannel("A"), F) / 255)
        k = at.k
        w = art.transform((n, n), Image.AFFINE, (1 / k, 0, -at.off[0] / k, 0, 1 / k, -at.off[1] / k), Image.BICUBIC)
        img = glow(img, np.clip(blur(np.asarray(w, F), 2.5 * s), 0, .6) * o["haze"], o["light"])

    whole = np.zeros((n, n), F)

    def lay(pairs, shade, alpha, cast=.75, rim=.5, glint=None, slim=None):
        nonlocal img, whole
        cov, u, v = ribbon(pairs, at, o["widen"], slim)
        a = cov * key(v, alpha)
        shadow = blur(np.roll(a, (int(7 * s), int(3 * s)), (0, 1)), 11 * s) * cast * (1 if dark else .55)
        img = img * (1 - np.clip(shadow, 0, 1))[..., None]
        # Satin metal: nearly flat across, one soft reflection sliding diagonally, hair-thin polished edges.
        val = key(v, shade) * (1.02 - .10 * smooth(u, .55, 1.0))
        val = val * (1 - .20 * np.exp(-((u - .62 - .30 * np.sin(v * .9 + .6)) / .20) ** 2))
        if glint:
            val += .17 * np.exp(-((v - glint - 1.6 * (u - .5)) / 1.25) ** 2)
        px = 1024 / 23.5 / at.k * s
        val += rim * np.exp(-((u - 1.6 * px) / (1.5 * px)) ** 2) * (.30 + .5 * val)
        val += .45 * rim * np.exp(-((u - 1 + px) / px) ** 2) * (.25 + .5 * val)
        img = over(img, o["metal"](np.clip(val, 0, 1)), a)
        whole = whole + a * (1 - whole)

    g, q, p = o["ghost"], o["arm"], o["part"]
    if letter:
        if g:
            b = g if dark else g * .35
            lay(BACK, [(0, .30), (2, .30), (4, .20), (6, .10)], [(0, 0), (1.5, .10 * b), (3.4, .55 * b), (6, .8 * b)], cast=.3, rim=.12)
            lay(OUTER, [(0, .7), (2.5, .74), (4, .62), (6, .44), (8, .38), (9.5, .30), (12, .12)],
                [(0, 0), (1.4, .75 * g), (2.5, g), (8.5, g), (10, .8 * g), (12, 0)], cast=.6 * g, rim=.30)
        lay(RIGHT, [(0, .58), (1.5, .68), (3.4, .82), (5, .85), (7, .84), (8, .72), (9, .50), (10, .33), (11, .22), (13, .10)],
            [(0, 0), (1.2, .8), (2, 1), (10.5, 1), (12, .75), (13, 0)], rim=.42, glint=4.3)
        if p == 1:
            lay(CRESCENT, [(0, .50), (2, .66), (4, .78), (6, .88), (8, .97), (10, .97)], [(0, 1), (10, 1)], rim=.36, slim=4)
        else:
            lay(SWEEP, [(0, .34 + q), (3, .44 + q), (4.5, .47 + q), (6.5, .33 + q), (8.5, .33 + q), (10.5, .50 + q * .6), (12, .66 + q * .3), (13.5, .78), (15, .88), (17, .97), (19, .97)],
                [(0, 0), (1.5, .45 * (1 - p)), (3, .85 * (1 - p)), (4, 1 - p), (6.5, 1 - p), (10.5, 1), (19, 1)], rim=.36, slim=13)
        lay(INNER, [(0, .58), (1.5, .68), (3.4, .80), (5, .85), (7, .84), (8.4, .70 + p * .14), (10, .55 + p * .24), (12, .43 + p * .24), (15, .55)],
            [(0, 0), (1.2, .8), (2, 1), (15, 1)], rim=.42, glint=4.9, slim=10)
        # Smoke drifting in front of the tips, so they dissolve instead of ending.
        if o["smoke"]:
            veil = np.clip(.55 * o["smoke"] * sm, 0, .6) * smooth(yy, .34, .16)
            img = screen(img, tint(veil * (1 if dark else .5), (.88, .94, 1.02)))
    if not ground:
        # Drawn on black: what isn't letter is light, so its own brightness is its alpha. Around it, its shadow.
        a = np.maximum(whole, np.clip(img, 0, 1).max(2))
        rgb = img / np.maximum(a, 1e-4)[..., None]
        shade = .55 * blur(np.roll(whole, int(8 * s), 0), 13 * s)
        b = 1 - (1 - a) * (1 - shade)
        return np.dstack([np.clip(rgb * (a / np.maximum(b, 1e-4))[..., None], 0, 1), b])

    if o["bloom"]:
        hot = np.clip(img.mean(2) - .72, 0, 1)
        img = screen(img, tint(o["bloom"] * (.50 * blur(hot, 12 * s) + .32 * blur(hot, 46 * s)), (.88, .95, 1.06)))

    a = np.ones((n, n), F)
    if not square:
        # Rim light: bright at the top left, a second kiss at the lower right.
        ang = np.clip(.5 + .5 * ((.5 - xx) * .75 + (.5 - yy) * 1.25) / .62, 0, 1)
        edge = .16 + .84 * ang ** 1.7 + .34 * smooth(xx + yy, 1.45, 1.95)
        w = o["rim"] * s
        line = 1 - smooth(d, w * .55, w * 1.15)
        if o["fold"]:
            img = img * (1 - (.5 if dark else .12) * np.exp(-((d - 2.4 * w) / (1.4 * w)) ** 2))[..., None]
        img = screen(img, tint(o["rim_lit"] * line * edge + .10 * np.exp(-np.maximum(d, 0) / (3.2 * w)) * edge * bool(o["fold"])))
        if not dark:
            img = img * (1 - .30 * line * (1 - ang))[..., None]
        a = np.clip(d + .5, 0, 1)
    # A little dither, so the dark gradients do not band.
    img = img + (rng.random((n, n, 1), F) - .5) / 255 * 1.6
    return np.dstack([np.clip(img, 0, 1), a])


def shrink(a, n):
    """Area average, weighed by alpha."""
    k = a.shape[0] // n
    p = a.copy()
    p[..., :3] *= p[..., 3:]
    p = p.reshape(n, k, n, k, 4).mean((1, 3))
    p[..., :3] /= np.maximum(p[..., 3:], 1e-6)
    return p


def mark(n, k, cy):
    """The letter as coverage alone, for icons the system colours itself."""
    at = Place(n, k, .5, cy)
    left = ribbon(INNER, at, 1.4, 10)[0]
    right = RIGHT[:-1] + [((164, 263), (164.3, 263))]  # to a point: there is no shading here to fade it
    front = np.maximum(ribbon(right, at, 1.4)[0], ribbon(CRESCENT, at, 1.4, 4)[0])
    rear = np.maximum(ribbon(OUTER, at, 1.3)[0], ribbon(SWEEP, at, 1.3, 13)[0])
    # A thin gap where one ribbon passes over another.
    gap = lambda a: 1 - np.clip(blur(a, 3.4 * n / 1024) * 8, 0, 1)
    front = np.maximum(front * gap(left), left)
    return np.maximum(rear * gap(front) * .55, front)


def png(a):
    return Image.fromarray((np.clip(a, 0, 1) * 255 + .5).astype(np.uint8))


# ---------------------------------------------------------------- small sizes, drawn for their pixels

def stroke(line, half, n):
    """Coverage of a stroke whose half width changes along it."""
    d = np.gradient(line, axis=0)
    d /= np.linalg.norm(d, axis=1, keepdims=True)
    nrm = np.stack([-d[:, 1], d[:, 0]], 1) * half[:, None]
    im = Image.new("L", (n, n))
    ImageDraw.Draw(im).polygon([tuple(q) for q in np.vstack([line + nrm, (line - nrm)[::-1]])], fill=255)
    return np.asarray(im, F) / 255


# In whole pixels where it matters: stem width, the letter's left and right, its top and
# bottom, how far the tips flick out, how far the shadow ribbons show.
SMALL = {
    14: (3.0, 2, 12, 1.6, 12.2, 1.2, 0),  # with a clear pixel around it, macOS's 16
    16: (3.0, 3, 13, 2.0, 14.0, 1.6, 0),
    20: (4.0, 3, 17, 2.4, 17.6, 1.8, 0),
    24: (5.0, 4, 20, 2.8, 21.2, 2.4, 0),
    32: (6.0, 6, 26, 3.6, 28.2, 3.8, 2.6),
    40: (7.0, 8, 32, 4.4, 35.4, 5.0, 3.6),
}
# Tile at the top and bottom, the lamp behind the letter, the letter's shadow ribbons.
GROUND = {
    "classic": dict(top=.235, bottom=.035, lamp=.13, tone=(.93, .97, 1.06), echo=.46, rim=.46),
    "midnight": dict(top=.26, bottom=.05, lamp=.13, tone=(.52, .68, 1.42), echo=.46, rim=.46),
    "silver": dict(top=.95, bottom=.66, lamp=.05, tone=(.965, .985, 1.02), echo=.80, rim=.30),
    "noir": dict(top=0, bottom=0, lamp=0, tone=(1, 1, 1), echo=0, rim=.30),
}


def small(size, name):
    c, metal = GROUND[name], STYLES[name]["metal"]
    k = 960 // size
    n = size * k
    w, l, r, top, bot, flick, echo = SMALL[size]
    yy, xx = (np.mgrid[0:n, 0:n].astype(F) + .5) / n
    d = squircle(n, r=.25) / k
    v = c["bottom"] + (c["top"] - c["bottom"]) * smooth(yy, 1.0, 0)
    v = v + c["lamp"] * np.exp(-(((xx - .5) / .30) ** 2 + ((yy - .45) / .30) ** 2))
    img = tint(v, c["tone"])
    radius = (r - l) / 2 - w / 2
    cx, cy = (l + r) / 2, bot - w / 2 - ((r - l) / 2 - w / 2)
    a = np.linspace(np.pi, 0, 400)
    arc = np.stack([cx + radius * np.cos(a), cy + radius * np.sin(a)], 1)
    t = np.linspace(1, 0, 300)[:, None]
    left = np.hstack([cx - radius - flick * np.clip((t - .25) / .75, 0, 1) ** 2.2, cy + (top - cy) * t])
    right = left[::-1].copy()
    right[:, 0] = 2 * cx - right[:, 0]
    line = np.vstack([left[:-1], arc, right[1:]]) * k
    s = np.r_[0, np.cumsum(np.hypot(*np.diff(line, axis=0).T))]
    s /= s[-1]
    end = np.minimum(s, 1 - s)
    u = stroke(line, w / 2 * k * (.28 + .72 * smooth(end, -.02, .13)), n)
    if echo and c["echo"]:
        # The shadow ribbons, half hidden behind.
        drop = int(size * .075 * k)
        g = np.maximum(np.roll(u, (drop, int(-echo * k)), (0, 1)) * (xx < .5), np.roll(u, (drop, int(echo * k)), (0, 1)) * (xx >= .5))
        g = g * smooth(yy, .95, .60) * smooth(yy, .20, .40)
        img = over(img, metal(c["echo"] - .12 * smooth(yy, .4, .9)), g * .9)
    img = img * (1 - (.6 if metal is silver else .25) * blur(np.roll(u, int(.5 * k), 0), .7 * k))[..., None]
    val = .86 + .14 * smooth(yy, .55, .25) - .20 * np.exp(-(((xx - .36) / .16) ** 2 + ((yy - .80) / .14) ** 2)) + .10 * smooth(xx + yy, 1.2, 1.45)
    if metal is ink:
        val = val - .25
    if size >= 32:
        # The seam where one ribbon tucks behind the other.
        a, q = np.linspace(np.pi * 1.02, np.pi * .27, 300), np.linspace(0, 1, 300)
        rad = radius + w * (.56 - 1.02 * smooth(q, .0, 1.0))
        g = stroke(np.stack([cx + rad * np.cos(a), cy + rad * np.sin(a)], 1) * k, .52 * k * size / 32 * np.sin(np.pi * np.clip(q * .9 + .08, 0, 1)) ** .6, n)
        edge = blur(np.roll(g, int(-.7 * k), 0), .8 * k)
        deep = 1 if metal is silver else -.5
        val = val * (1 - .34 * deep * edge * (1 - g)) * (1 - .62 * deep * blur(g, .12 * k))
    img = over(img, metal(np.clip(val, 0, 1)), u)
    # The rim: exactly one pixel.
    ang = np.clip(.5 + .5 * ((.5 - xx) * .6 + (.5 - yy) * 1.3) / .62, 0, 1)
    one = (d < 1).astype(F)
    img = screen(img, tint(one * (c["rim"] * (.32 + .68 * ang ** 1.5))))
    if metal is ink:
        img = img * (1 - .34 * one * (1 - ang))[..., None]
    return shrink(np.dstack([np.clip(img, 0, 1), np.clip(d * k + .5, 0, 1)]), size)


# What the middling sizes change, so the ribbons stay readable and the rim is about a pixel.
MID = {
    48: dict(k=3.82, cy=.528, widen=1.52, part=.55, smoke=.16, haze=.06, fold=.34, ghost=.55, arm=.06, rim=20, rim_lit=.62, lift=.17, bloom=.4),
    64: dict(k=3.76, cy=.528, widen=1.42, part=.2, smoke=.45, haze=.12, fold=.50, ghost=.85, arm=.09, rim=14.5, rim_lit=.68, lift=.12, bloom=.6),
    128: dict(widen=1.34, smoke=.64, rim=8, rim_lit=.76, lift=.075),
}


def middling(size, name):
    """48, 64 or 128 px. What a style leaves out altogether stays out."""
    style = STYLES[name]
    change = {k: v for k, v in MID[size].items() if style[k] or k == "rim"}
    if name == "noir":
        change = dict(rim=1024 / size, widen=1.38 + .12 * (size < 128) + .12 * (size < 64))
    return shrink(big(size * -(-1024 // size), style, **change), size)
