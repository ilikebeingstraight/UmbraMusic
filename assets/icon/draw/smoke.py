"""The "Smoke" icon: a bold silver U in backlit smoke, with no tile behind it.

Redraws the ribbons of umbra_icon.png (only 320 px) as thicker shapes with new silky smoke
behind them, and draws separate, simpler ones for the small sizes.
Used by assets/umbra/make_assets.py. Needs Pillow and numpy.
"""
import numpy as np
from PIL import Image, ImageDraw

N = 1024
SS = 2
W = N * SS


def hexc(h):
    return np.array([int(h[i:i + 2], 16) for i in (1, 3, 5)], float) / 255


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def blur(img, sigma):
    """Gaussian blur through the FFT, padded so nothing wraps round."""
    p = int(min(sigma * 3 + 2, img.shape[0] // 2))
    a = np.pad(img, p)
    fy = np.fft.fftfreq(a.shape[0])[:, None]
    fx = np.fft.rfftfreq(a.shape[1])[None]
    k = np.exp(-2 * (np.pi * sigma) ** 2 * (fx * fx + fy * fy))
    out = np.fft.irfft2(np.fft.rfft2(a) * k, a.shape)
    return np.maximum(out[p:p + img.shape[0], p:p + img.shape[1]], 0)


def shift(img, dx, dy):
    return np.roll(np.roll(img, int(dx), 1), int(dy), 0)


# ---------------------------------------------------------------- ribbons

def path(*segs, n=900):
    """Beziers (4 points) and lines (2 points) resampled evenly by length."""
    p = np.concatenate([bez(s) for s in segs])
    d = np.r_[0, np.cumsum(np.hypot(*np.diff(p, axis=0).T))]
    u = np.linspace(0, d[-1], n)
    return np.c_[np.interp(u, d, p[:, 0]), np.interp(u, d, p[:, 1])]


def bez(s, n=300):
    s = np.array(s, float)
    t = np.linspace(0, 1, n)[:, None]
    if len(s) == 2:
        return s[0] + (s[1] - s[0]) * t
    return ((1 - t) ** 3 * s[0] + 3 * (1 - t) ** 2 * t * s[1]
            + 3 * (1 - t) * t * t * s[2] + t ** 3 * s[3])


def keys(t, *kv):
    """Smooth interpolation through (t, value) keys."""
    kt = np.array([k for k, _ in kv])
    kv_ = np.array([v for _, v in kv], float)
    i = np.clip(np.searchsorted(kt, t, side="right") - 1, 0, len(kt) - 2)
    f = np.clip((t - kt[i]) / (kt[i + 1] - kt[i]), 0, 1)
    f = f * f * (3 - 2 * f)
    return kv_[i] + (kv_[i + 1] - kv_[i]) * f


def nearest(q, p):
    j = np.empty(len(q), int)
    d = np.empty(len(q))
    for c in range(0, len(q), 20000):
        dd = ((q[c:c + 20000, None] - p[None]) ** 2).sum(2)
        j[c:c + 20000] = dd.argmin(1)
        d[c:c + 20000] = np.sqrt(dd.min(1))
    return j, d


def slim(p):
    """Draws the stems in a little, tips left alone, so the smoke has room."""
    k = 1 - .062 * smooth(40, 330, p[:, 1])
    return np.c_[N / 2 + (p[:, 0] - N / 2) * k, p[:, 1] * .960 + 12]


def ribbon(outer, inner):
    """A ribbon between two edges given as matching lists of segments.

    Returns its mask, how far along it a pixel is (0..1), how far across it
    (-1 at the outer edge, 1 at the inner) and the pixel distance to each edge.
    """
    o = slim(np.concatenate([bez(s) for s in outer]))
    i = slim(np.concatenate([bez(s) for s in inner]))
    k = 2
    im = Image.new("L", (W * k, W * k))
    ImageDraw.Draw(im).polygon([tuple(v * SS * k) for v in np.r_[o, i[::-1]]], fill=255)
    mask = np.asarray(im.resize((W, W), Image.BOX), float) / 255
    # Shading is smooth, so it is worked out at 1x and scaled up.
    small = mask.reshape(N, SS, N, SS).mean((1, 3))
    ys, xs = np.nonzero(blur(small, 1.5) > 1e-3)
    q = np.c_[xs + .5, ys + .5]
    mid = (o + i) / 2
    d = np.r_[0, np.cumsum(np.hypot(*np.diff(mid, axis=0).T))]
    j, _ = nearest(q, mid[::3])
    _, do = nearest(q, o[::2])
    _, di = nearest(q, i[::2])
    out = [np.zeros((N, N)) for _ in range(4)]
    out[0][ys, xs] = d[::3][j] / d[-1]
    out[1][ys, xs] = (do - di) / np.maximum(do + di, 1e-3)
    out[2][ys, xs] = do
    out[3][ys, xs] = di
    out[0] = blur(out[0], 2) / np.maximum(blur((out[0] > 0) * 1., 2), 1e-3)
    return [mask] + [up(v) if n else up(v) for n, v in enumerate(out)]


STEEL = np.array([hexc(c) for c in
                  ("#12151b", "#3a424e", "#75808f", "#a9b3c0", "#d9dfe7", "#ffffff")])


def metal(v):
    """Cool steel ramp: 0 is near black, 1 is white."""
    x = np.clip(v, 0, 1) * (len(STEEL) - 1)
    i = np.minimum(x.astype(int), len(STEEL) - 2)
    f = (x - i)[..., None]
    return STEEL[i] * (1 - f) + STEEL[i + 1] * f


# ------------------------------------------------------------------ smoke

def sheet(rng, p, width, folds, wander, soft=7, n=900_000, fade=(0.0, .12, .55, 1.0)):
    """One silky veil: a sheet of points folded about a path.

    Where the sheet turns back on itself the points pile up, which gives the
    bright thin edges that real smoke has.
    """
    u = rng.random(n)
    v = rng.random(n)
    ph = rng.random(6) * 2 * np.pi
    m = len(p)
    d = np.gradient(p, axis=0)
    d /= np.hypot(*d.T)[:, None]
    i = v * (m - 1)
    c = np.c_[np.interp(i, np.arange(m), p[:, 0]), np.interp(i, np.arange(m), p[:, 1])]
    nx = np.interp(i, np.arange(m), -d[:, 1])
    ny = np.interp(i, np.arange(m), d[:, 0])
    tau = 2 * np.pi
    off = (.62 * np.sin(tau * u * folds + ph[0] + wander * np.sin(tau * v * .8 + ph[1]))
           + .30 * np.sin(tau * u * folds * 1.9 + ph[2] + wander * 1.7 * v)
           + .22 * np.sin(tau * v * 1.6 + ph[3] + 2.2 * u))
    o = off * width(v)
    x = c[:, 0] + nx * o + 9 * np.sin(v * 9 + u * 5 + ph[4])
    y = c[:, 1] + ny * o + 9 * np.sin(v * 7 - u * 6 + ph[5])
    wt = smooth(fade[0], fade[1], v) * (1 - smooth(fade[2], fade[3], v))
    ix, iy = (x).astype(int), (y).astype(int)
    ok = (ix >= 0) & (iy >= 0) & (ix < N) & (iy < N)
    h = np.bincount(iy[ok] * N + ix[ok], wt[ok], N * N).reshape(N, N)
    h = .55 * blur(h, 2.2) + .45 * blur(h, soft)
    h = h / np.percentile(h[h > h.max() * .02], 90)
    return h / (1 + .45 * h)


def up(a):
    im = Image.fromarray(a.astype(np.float32), "F").resize((W, W), Image.BICUBIC)
    return np.maximum(np.asarray(im, float), 0)


def edge_fade():
    """Falls to zero at the canvas border so no smoke is cut by it."""
    g = np.arange(N) + .5
    x = smooth(2, 40, np.minimum(g, N - g))
    y = smooth(4, 64, g) * smooth(2, 48, N - g)
    return y[:, None] * x[None]


def noise(rng, scale, rough=2.0, rise=1.0):
    """Cloud noise, 0..1, features about `scale` px wide, `rise` times as tall."""
    fy = np.fft.fftfreq(N)[:, None]
    fx = np.fft.rfftfreq(N)[None]
    f = np.sqrt(fx * fx + (fy * rise) ** 2)
    k = 1 / (1 + (f * scale) ** rough)
    k[0, 0] = 0
    a = np.fft.irfft2(np.fft.rfft2(rng.standard_normal((N, N))) * k, (N, N))
    return np.clip(.5 + a / a.std() / 5, 0, 1)


def warp(a, dx, dy):
    """Samples `a` at a displaced position, bilinear."""
    yy, xx = np.mgrid[0:N, 0:N].astype(float)
    x = np.clip(xx + dx, 0, N - 1.001)
    y = np.clip(yy + dy, 0, N - 1.001)
    i, j = x.astype(int), y.astype(int)
    fx, fy = x - i, y - j
    return ((a[j, i] * (1 - fx) + a[j, i + 1] * fx) * (1 - fy)
            + (a[j + 1, i] * (1 - fx) + a[j + 1, i + 1] * fx) * fy)


class Canvas:
    """Premultiplied RGBA at 2x."""

    def __init__(self):
        self.rgb = np.zeros((W, W, 3))
        self.a = np.zeros((W, W))

    def over(self, rgb, a):
        a = np.clip(a, 0, 1)
        self.rgb = rgb * a[..., None] + self.rgb * (1 - a[..., None])
        self.a = a + self.a * (1 - a)

    def shade(self, k):
        """Darkens what is already there without adding coverage."""
        self.rgb *= (1 - np.clip(k, 0, 1))[..., None]

    def image(self, size=N):
        f = W // N
        rgb = self.rgb.reshape(N, f, N, f, 3).mean((1, 3))
        a = self.a.reshape(N, f, N, f).mean((1, 3))
        out = rgb / np.maximum(a, 1e-4)[..., None]
        arr = np.dstack([np.clip(out, 0, 1), np.clip(a, 0, 1)])
        return Image.fromarray((arr * 255 + .5).astype(np.uint8), "RGBA")


def lerp(a, b, k):
    return a + (b - a) * k[..., None]


def u_shape():
    """The three ribbons, traced from the original and made about twice as thick."""
    A = ribbon(
        [[(18, 30), (112, 62), (136, 190), (136, 350)], [(136, 350), (136, 540)],
         [(136, 540), (136, 730), (262, 848), (404, 848)],
         [(404, 848), (520, 848), (604, 790), (650, 700)]],
        [[(18, 30), (196, 26), (338, 160), (338, 350)], [(338, 350), (338, 500)],
         [(338, 500), (338, 610), (398, 690), (480, 722)],
         [(480, 722), (540, 744), (600, 736), (650, 700)]])
    B = ribbon(
        [[(12, 236), (58, 290), (62, 380), (62, 470)], [(62, 470), (62, 545)],
         [(62, 545), (62, 800), (250, 990), (480, 990)],
         [(480, 990), (712, 990), (888, 800), (888, 545)], [(888, 545), (888, 350)],
         [(888, 350), (888, 190), (912, 62), (1006, 30)]],
        [[(12, 236), (130, 262), (210, 350), (210, 470)], [(210, 470), (210, 545)],
         [(210, 545), (210, 690), (330, 786), (470, 786)],
         [(470, 786), (604, 786), (686, 690), (686, 530)], [(686, 530), (686, 350)],
         [(686, 350), (686, 160), (828, 26), (1006, 30)]])
    C = ribbon(
        [[(440, 978), (740, 1006), (962, 820), (962, 560)], [(962, 560), (962, 470)],
         [(962, 470), (962, 380), (968, 290), (1012, 236)]],
        [[(440, 978), (640, 950), (820, 800), (820, 560)], [(820, 560), (820, 470)],
         [(820, 470), (820, 350), (900, 262), (1012, 236)]])
    return A, B, C


def master():
    rng = np.random.default_rng(11)
    A, B, C = u_shape()
    solid = np.maximum(np.maximum(A[0], B[0]), C[0])
    body = solid.reshape(N, SS, N, SS).mean((1, 3))
    yy, xx = np.mgrid[0:N, 0:N] + .5

    # ---- smoke density at 1x
    wisp = lambda a, b: (lambda v: a + (b - a) * v)
    L, R = (lambda x: x), (lambda x: N - x)
    veils = []
    for m in (L, R):
        q = lambda *pts, m=m: [(m(x), y) for x, y in pts]
        veils += [
            # a broad veil from under the bowl, up the side and off the tip
            (path(q((490, 1000), (170, 1000), (44, 800), (66, 560)),
                  q((66, 560), (90, 380), (20, 250), (70, 40))), wisp(74, 58), .8, 1.0, 1.0, 12),
            # one that swings out into the corner
            (path(q((420, 950), (200, 930), (110, 820), (70, 680)),
                  q((70, 680), (30, 560), (60, 480), (30, 330))), wisp(70, 44), .7, .9, .9, 12),
            # one curling up behind the shoulder
            (path(q((190, 420), (30, 330), (110, 200), (60, 110)),
                  q((60, 110), (40, 60), (110, 30), (150, 0))), wisp(56, 50), .8, 1.1, .7, 10),
        ]
    veils += [
        (path([(560, 780), (430, 620), (640, 460), (520, 300)],
              [(520, 300), (440, 190), (600, 110), (560, 0)]), wisp(70, 105), .9, 1.5, .85, 7),
        (path([(430, 720), (380, 520), (470, 420), (410, 200)]), wisp(50, 74), 1.0, 1.3, .7, 7),
        (path([(610, 720), (660, 560), (570, 420), (640, 180)]), wisp(50, 74), 1.0, 1.3, .7, 7),
    ]
    dens = np.zeros((N, N))
    for p, w, f, wa_, g, so in veils:
        dens += g * sheet(rng, p, w, f, wa_, so)

    # Soft fog hugging the whole shape, its outer edge drifting in and out.
    rng = np.random.default_rng(105)
    n1, n2 = noise(rng, 260, 3.2), noise(rng, 260, 3.2)
    tex = warp(noise(rng, 120, 2.8, 2.3), (n1 - .5) * 170, (n2 - .5) * 110)
    near, wide, far = blur(body, 11), blur(body, 34), blur(body, 60)
    hollow = (smooth(300, 380, xx) * (1 - smooth(650, 730, xx))
              * smooth(70, 230, yy) * smooth(120, 500, yy + 380 * (tex - .5)) * (1 - smooth(780, 860, yy)))
    fog = smooth(.03, .34, far + .40 * (tex - .5) * smooth(0, .12, far))
    fog = np.maximum(fog, hollow * (.80 + .4 * tex))
    fade = edge_fade()
    fog = np.clip(fog, 0, 1) * fade
    dens = np.clip(dens, 0, 1.8) * fade * np.maximum(smooth(.01, .20, far), hollow)

    out = Canvas()
    # Backlit: a dark line against the ribbons, then silver, brightest at folds.
    contact = smooth(.12, .60, near)
    halo = smooth(.05, .40, .5 * wide + .5 * far + .22 * (tex - .5)) * (1 - hollow)
    glow = (halo * (.30 + .52 * tex) + hollow * (.04 + .34 * tex ** 2)
            + dens * (.16 + .25 * halo + .22 * hollow)) * (1 - .92 * contact)
    glow = lerp(np.clip(blur(glow, 5), 0, 1)[..., None], np.clip(glow, 0, 1)[..., None],
                np.clip(hollow + contact, 0, 1))[..., 0]
    # Thin smoke is slate, not black, or it would look like dirt on a light page.
    base = lerp(np.broadcast_to(hexc("#465062"), (N, N, 3)), hexc("#10141d"),
                smooth(.25, .95, np.maximum(fog, contact)))
    col = lerp(base, hexc("#5f6a7b"), smooth(0, .46, glow))
    col = lerp(col, hexc("#b9c3d1"), smooth(.40, .86, glow))
    col = lerp(col, hexc("#eef2f7"), smooth(.86, 1.15, glow))
    alpha = 1 - (1 - .97 * fog) * (1 - np.clip(dens * .62, 0, .92))
    alpha = np.maximum(alpha, contact * fade)
    out.over(np.dstack([up(col[..., i]) for i in range(3)]), up(alpha))

    # ---- ribbons
    def edges(r, lo, li, w=5.0):
        """A thin polished bevel along each side."""
        return (lo * np.exp(-((r[3] - 3) / w) ** 2) + li * np.exp(-((r[4] - 3) / w) ** 2))

    rib = Canvas()

    def lay(r, tone, drop, a=1.0):
        k = drop[0] * shift(blur(r[0], drop[1]), drop[2], drop[3])
        out.shade(k)
        rib.shade(k)
        rib.over(metal(tone), r[0] * a)

    m, t, s, *_ = C
    tone = keys(t, (0, .10), (.22, .22), (.45, .40), (.68, .60), (.86, .52), (1, .35))
    lay(C, tone - .10 * s + edges(C, .34, 0), (.5, 26, 0, 8), 1 - smooth(.93, 1, t))

    m, t, s, *_ = B
    tone = keys(t, (0, .30), (.08, .46), (.18, .40), (.30, .46), (.42, .70), (.53, .96),
                (.66, 1.0), (.78, 1.0), (.88, .80), (.96, .60), (1, .5))
    tone = tone + keys(t, (0, .12), (.35, .16), (.55, .10), (.8, .05), (.9, .18), (1, .1)) * s
    # Polished: a long soft reflection down the stem, falling off to its far side.
    stem = keys(t, (0, 0), (.42, 0), (.60, 1), (.86, 1), (.97, .3), (1, 0))
    tone = tone - stem * (.34 * smooth(.25, -1, s) + .11 * np.exp(-((s - .52) / .13) ** 2))
    lay(B, tone + edges(B, .22, .22), (.85, 24, 4, 6), smooth(0, .05, t) * (1 - smooth(.97, 1, t)))

    # A thin veil drifts over the two back ribbons and ties them to the smoke.
    veil = up(np.clip(dens, 0, 1.2) * smooth(.0, .9, tex + .2))
    back = np.clip(C[0] * (1 - B[0]) + B[0] * (1 - smooth(.10, .30, B[1])), 0, 1)
    rib.over(np.broadcast_to(hexc("#c9d2de"), (W, W, 3)), .30 * veil * back)

    m, t, s, *_ = A
    tone = keys(t, (0, .5), (.05, .60), (.15, .80), (.27, 1.0), (.45, 1.0), (.60, .86),
                (.74, .62), (.88, .44), (1, .34))
    stem = keys(t, (0, 0), (.10, .5), (.25, 1), (.50, 1), (.68, .2), (1, 0))
    tone = tone - stem * (.30 * smooth(-.25, 1, s) + .11 * np.exp(-((s + .50) / .13) ** 2))
    tone = tone + keys(t, (0, .1), (.12, .18), (.3, .04), (.55, .06), (.75, -.16), (1, -.1)) * s
    lay(A, tone + edges(A, .22, .22), (.9, 22, 2, 14), smooth(0, .03, t))
    return out.image(), rib.image()


# ------------------------------------------------------------ small sizes

# In pixels of the finished icon, so edges land on the pixel grid.
#   x: outer edge of the left stem      w: stem width      b: bottom edge
#   bt: thickness of the bowl           h: height of the flared tip
#   f: how far the tip leans out        dark, halo: the two rings of smoke
#   mist: how much of the real smoke is kept under it
SMALL = {
    16: dict(x=1, w=4, top=1, b=15, bt=4, h=5, f=.8, dark=.95, halo=.9, fold=0, mist=0),
    20: dict(x=1, w=6, top=1, b=19, bt=5, h=6, f=.8, dark=.95, halo=1.1, fold=0, mist=0),
    24: dict(x=2, w=6, top=1, b=23, bt=6, h=7, f=1.6, dark=.95, halo=1.2, fold=.7, mist=.5),
    32: dict(x=3, w=9, top=1, b=30, bt=8, h=10, f=2.4, dark=.95, halo=1.8, fold=.9, mist=.7),
    40: dict(x=4, w=11, top=1, b=38, bt=10, h=13, f=3.2, dark=.95, halo=2.2, fold=.95, mist=.8),
    48: dict(x=5, w=12, top=2, b=45, bt=11, h=15, f=4, dark=.9, halo=2.8, fold=1, mist=1),
}


def small(size, smoke):
    """The same U with fewer parts: one bold shape, a crease, two smoke rings."""
    c = SMALL[size]
    K = 960 // size
    M = size * K
    x, w, top, b, bt, h, f = (c[k] for k in ("x", "w", "top", "b", "bt", "h", "f"))
    cx = size / 2
    y0 = b - (cx - x) * 1.02          # where the outer bowl starts
    y1 = b - bt - (cx - x - w) * 1.05  # where the inner bowl starts
    k = .56

    def half(mirror):
        m = (lambda p: (size - p[0], p[1])) if mirror else (lambda p: p)
        o = np.concatenate([bez([m(p) for p in s]) for s in (
            [(x - f, top), (x - f * .35, top + h * .25), (x, top + h * .6), (x, top + h)],
            [(x, top + h), (x, y0)],
            [(x, y0), (x, y0 + (b - y0) * k), (cx - (cx - x) * k, b), (cx, b)])])
        i = np.concatenate([bez([m(p) for p in s]) for s in (
            [(x - f, top), (x + w * .55, top - .2), (x + w, top + h * .5), (x + w, top + h)],
            [(x + w, top + h), (x + w, y1)],
            [(x + w, y1), (x + w, y1 + (b - bt - y1) * k),
             (cx - (cx - x - w) * k, b - bt), (cx, b - bt)])])
        return o, i

    def fill(poly):
        im = Image.new("L", (M, M))
        ImageDraw.Draw(im).polygon([tuple(p) for p in poly * K], fill=255)
        return np.asarray(im, float) / 255

    lo, li = half(False)
    ro, ri = half(True)
    left, right = fill(np.r_[lo, li[::-1]]), fill(np.r_[ro, ri[::-1]])
    body = np.maximum(left, right)
    yy, xx = (np.mgrid[0:M, 0:M] + .5) / K
    hole = fill(np.r_[li, ri[::-1]])

    def grow(px):
        """The body fattened by about px, with a soft edge."""
        return smooth(.04, .42, blur(body, px * K * .75))

    e = np.minimum(np.minimum(xx, size - xx), np.minimum(yy, size - yy))
    ef = smooth(0, .9, e) if size > 20 else 1.0
    rgb = np.zeros((M, M, 3))
    a = np.zeros((M, M))

    def over(col, al):
        nonlocal rgb, a
        al = np.clip(al, 0, 1)
        rgb = col * al[..., None] + rgb * (1 - al[..., None])
        a = al + a * (1 - al)

    v = np.clip((yy - top) / (b - top), 0, 1)
    deep = smooth(-.04, .40 if size < 32 else .60, v)
    over(lerp(np.broadcast_to(hexc("#465062"), (M, M, 3)), hexc("#0f131b"), deep), hole * .94 * deep)
    if c["mist"]:
        k = np.asarray(smoke.resize((M, M), Image.BILINEAR), float) / 255
        over(np.clip(k[..., :3] * 1.25, 0, 1), k[..., 3] * c["mist"])
    over(np.broadcast_to(hexc("#76828f" if size < 20 else "#7d8998"), (M, M, 3)),
         .92 * grow(c["dark"] + c["halo"]) * ef * (1 - hole))
    over(np.broadcast_to(hexc("#12161e"), (M, M, 3)), np.clip(1.25 * grow(c["dark"]), 0, .95) * ef)

    # Metal: white stems, cooler bowl, the left ribbon folding over the right.
    tone = keys(v, (0, .84), (.20, .98), (.48, .97), (.78, .80), (1, .62))
    # Each stem rounds off a little to its right, so white is not flat on white.
    side = np.where(xx < cx, (xx - x) / w, (xx - (size - x - w)) / w)
    tone = tone - .13 * smooth(.35, 1.0, side) * (1 - smooth(.62, .85, v))
    over(metal(tone), body)
    if c["fold"]:
        # The front ribbon's lower edge sweeps from the left side to the crook.
        q = bez([(x, y0 - h * .1), (x + w * .15, b - bt * .55), (cx, b - bt * .1),
                 (size - x - w, y1 + (b - bt - y1) * .55)])
        front = fill(np.r_[q, [[size - x - w, 0], [x - f - 1, 0], [x - f - 1, y0 - h * .1]]])
        under = body * (1 - front)
        ang = smooth(x, size - x - w * .5, xx)
        over(metal((.42 + .54 * ang) - .10 * smooth(.35, 1, side) * (1 - smooth(.6, .85, v))),
             under * c["fold"])
        sh = blur(front * body, .6 * K * size / 32) * under * smooth(y1, b - bt, yy)
        over(np.broadcast_to(hexc("#12161e"), (M, M, 3)), 1.0 * sh * c["fold"])
        cool = smooth(.62, .95, v) * smooth(x + w * .6, cx, xx) * front * body
        over(metal(np.full((M, M), .60)), .7 * cool * c["fold"])
    f2 = lambda z: z.reshape(size, K, size, K, *z.shape[2:]).mean((1, 3))
    A_, C_ = f2(a), f2(rgb)
    out = np.dstack([np.clip(C_ / np.maximum(A_, 1e-4)[..., None], 0, 1), A_])
    return Image.fromarray((out * 255 + .5).astype(np.uint8), "RGBA")


def sharpen(im, k):
    """Light unsharp mask on colour only, for the plain reductions."""
    a = np.asarray(im, float) / 255
    p = a[..., :3] * a[..., 3:]
    b = np.dstack([blur(p[..., i], .8) for i in range(3)])
    ba = blur(a[..., 3], .8)
    rgb = np.clip(a[..., :3] + k * (a[..., :3] - b / np.maximum(ba, .02)[..., None]), 0, 1)
    return Image.fromarray((np.dstack([rgb, a[..., 3]]) * 255 + .5).astype(np.uint8), "RGBA")


def reduce_to(im, size):
    """Premultiplied Lanczos reduction."""
    a = np.asarray(im, np.float32) / 255
    a = np.dstack([a[..., :3] * a[..., 3:], a[..., 3]])
    ch = [np.asarray(Image.fromarray(a[..., i], "F").resize((size, size), Image.LANCZOS))
          for i in range(4)]
    al = np.clip(ch[3], 0, 1)
    rgb = [np.clip(c / np.maximum(al, 1e-3), 0, 1) for c in ch[:3]]
    return Image.fromarray((np.dstack(rgb + [al]) * 255 + .5).astype(np.uint8), "RGBA")


def calm(im, sigma):
    """The smoke with its fine threads smoothed away, for middling sizes."""
    a = np.asarray(im, float) / 255
    p = [blur(a[..., i] * a[..., 3], sigma) for i in range(3)]
    al = blur(a[..., 3], sigma)
    rgb = [np.clip(c / np.maximum(al, 1e-3), 0, 1) for c in p]
    return Image.fromarray((np.dstack(rgb + [np.clip(al, 0, 1)]) * 255 + .5).astype(np.uint8), "RGBA")


def versions(smoke, rib):
    out = {}
    for s, sig, k in ((256, 0, .3), (128, 2.5, .4), (64, 7, .3)):
        base = calm(smoke, sig) if sig else smoke
        out[s] = sharpen(reduce_to(Image.alpha_composite(base, rib), s), k)
    soft = calm(smoke, 9)
    out.update({s: small(s, soft) for s in SMALL})
    return out
