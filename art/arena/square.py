"""The middle of the fair: paving that carries one faded painted emblem, and what people dropped when they ran.

The emblem is a crane in flight with a paper lantern in its beak. It is painted on the stones: every shape is cut to the
stones it covers and to the patches where the paint has lasted, so joints stay open and feet have worn it away.
"""

import math
import random

import helpers as H
from helpers import add, col, mix, shade

HALF = 7.0
STONE = col("#4b4674")
BORDER = col("#565083")
CHALK = col("#aaa4cc")
SLATE = col("#7683bd")
BRICK = col("#8c6470")
PUDDLE = col("#54548a")


# ------------------------------------------------------------------ noise and wear
def _hash(i, j, seed=0):
    n = (i * 374761393 + j * 668265263 + seed * 974634749) & 0xFFFFFFFF
    n = ((n ^ (n >> 13)) * 1274126177) & 0xFFFFFFFF
    return ((n ^ (n >> 16)) & 0xFFFF) / 65535.0


def noise(x, z, scale=1.0, seed=0):
    x, z = x / scale, z / scale
    i, j = math.floor(x), math.floor(z)
    u, v = x - i, z - j
    u, v = u * u * (3 - 2 * u), v * v * (3 - 2 * v)
    a = _hash(i, j, seed) * (1 - u) + _hash(i + 1, j, seed) * u
    b = _hash(i, j + 1, seed) * (1 - u) + _hash(i + 1, j + 1, seed) * u
    return a * (1 - v) + b * v


def trodden(x, z):
    """How much feet pass here, 0 to 1: the ways between the exits."""
    lane = math.exp(-(z / 1.3) ** 2)
    gate = math.exp(-(x / 1.2) ** 2) * (1.0 if z < 0 else math.exp(-(z / 5.0) ** 2))
    return max(lane, gate)


# ------------------------------------------------------------------ the crane, x to the right and y up
def stroke(points, widths):
    """Quads along a curve of varying width."""
    n = len(points)
    left, right = [], []
    for i, (x, y) in enumerate(points):
        ax, ay = points[max(i - 1, 0)]
        bx, by = points[min(i + 1, n - 1)]
        L = math.hypot(bx - ax, by - ay)
        nx, ny = -(by - ay) / L, (bx - ax) / L
        w = widths[i] / 2
        left.append((x + nx * w, y + ny * w))
        right.append((x - nx * w, y - ny * w))
    return [[right[i], right[i + 1], left[i + 1], left[i]] for i in range(n - 1)]


def along(points, t):
    """Point at fraction t of a polyline, by its knots."""
    k = min(int(t * (len(points) - 1)), len(points) - 2)
    u = t * (len(points) - 1) - k
    return tuple(points[k][i] * (1 - u) + points[k + 1][i] * u for i in (0, 1))


def feather(root, angle, start, length, width, bend):
    """One long feather, round at its end, as quads from the root outwards."""
    pts = []
    for k in range(7):
        t = k / 6
        a = math.radians(angle + bend * t)
        r = start + (length - start) * t
        pts.append((root[0] + math.cos(a) * r, root[1] + math.sin(a) * r))
    return stroke(pts, [width * f for f in (0.62, 0.8, 0.94, 1.0, 0.98, 0.84, 0.3)])


def wing(arm, count, angles, lengths, bend, put):
    """Feathers fanned along an arm: a solid edge, a short row behind it, then the long ones with their tips dipped in colour."""
    put(stroke(arm, [0.42, 0.56, 0.6, 0.5, 0.16]), CHALK, 1)
    for i in range(count):
        t = i / (count - 1)
        root = along(arm, 0.04 + 0.92 * t)
        a = angles[0] + (angles[1] - angles[0]) * t
        L = lengths[0] + (lengths[1] - lengths[0]) * t / 0.55 if t < 0.55 else lengths[1] + (lengths[2] - lengths[1]) * (t - 0.55) / 0.45
        put(feather(root, a, 0.34, 0.98, 0.44, 0), CHALK)
        q = feather(root, a, 1.1, L, 0.46, bend)
        put(q[:4], CHALK)
        put(q[4:], SLATE)


def crane():
    """[(convex polygon, colour, layer)]"""
    out = []

    def put(polys, color, layer=0):
        out.extend((p, color, layer) for p in polys)

    # the far wing is thrown up, the near one sweeps down; both trail their feathers behind a solid leading edge
    wing([(0.55, 0.75), (0.25, 1.9), (0.15, 3.0), (0.55, 4.2), (1.45, 5.35)], 9, (206, 118), (2.0, 3.5, 2.7), -10, put)
    wing([(0.95, 0.35), (1.75, -0.65), (2.35, -1.75), (2.6, -3.0), (2.45, -4.3)], 9, (222, 268), (1.7, 3.1, 2.1), 10, put)
    # body, tail, legs
    put(stroke([(-2.1, -1.35), (-1.5, -0.95), (-0.7, -0.4), (0.2, 0.2), (0.95, 0.72), (1.35, 1.05)],
               [0.25, 0.85, 1.3, 1.4, 1.0, 0.55]), CHALK, 1)
    for a, L in ((196, 1.5), (210, 1.75), (224, 1.5)):
        put(feather((-1.45, -0.95), a, 0.3, L, 0.4, 6), SLATE)
    for dy in (0.0, -0.3):
        put(stroke([(-1.7, -1.2 + dy * 0.5), (-3.2, -2.35 + dy), (-4.6, -3.2 + dy), (-5.1, -3.35 + dy)],
                   [0.15, 0.12, 0.12, 0.3]), SLATE, 1)
    # the neck in one long curve, then the head and the beak
    put(stroke([(1.2, 0.95), (1.85, 1.6), (2.3, 2.3), (2.75, 2.95), (3.35, 3.35), (3.9, 3.4)],
               [0.62, 0.44, 0.36, 0.34, 0.38, 0.44]), CHALK, 1)
    put([[(3.75, 3.17), (4.95, 3.08), (3.9, 3.48)]], SLATE, 2)
    put([[(3.3, 3.5), (3.6, 3.36), (4.02, 3.48), (3.9, 3.66), (3.55, 3.7)]], BRICK, 2)
    # the lantern it carries
    lx = 4.72
    put(stroke([(lx, 3.1), (lx, 2.2)], [0.08, 0.08]), SLATE, 1)
    put([[(lx - 0.35, 2.0), (lx + 0.35, 2.0), (lx + 0.35, 2.2), (lx - 0.35, 2.2)],
         [(lx - 0.35, 0.12), (lx + 0.35, 0.12), (lx + 0.35, 0.3), (lx - 0.35, 0.3)]], SLATE)
    for k in range(5):  # ribs show as gaps
        y0 = 0.36 + k * 0.33
        w0 = 0.82 * math.sqrt(max(0.05, 1 - ((y0 - 1.15) / 1.06) ** 2))
        w1 = 0.82 * math.sqrt(max(0.05, 1 - ((y0 + 0.27 - 1.15) / 1.06) ** 2))
        put([[(lx - w0, y0), (lx + w0, y0), (lx + w1, y0 + 0.27), (lx - w1, y0 + 0.27)]], BRICK)
    put(stroke([(lx, 0.12), (lx + 0.05, -0.35), (lx - 0.05, -0.75)], [0.14, 0.1, 0.22]), SLATE)
    return out


# ------------------------------------------------------------------ cutting paint to stones
def clip_convex(poly, clip):
    """Keep what lies inside a convex polygon given anticlockwise."""
    for i in range(len(clip)):
        ax, ay = clip[i]
        bx, by = clip[(i + 1) % len(clip)]
        out = []
        n = len(poly)
        side = [(bx - ax) * (p[1] - ay) - (by - ay) * (p[0] - ax) for p in poly]
        for k in range(n):
            p, q, sp, sq = poly[k], poly[(k + 1) % n], side[k], side[(k + 1) % n]
            if sp >= 0:
                out.append(p)
            if (sp > 0 > sq) or (sp < 0 < sq):
                t = sp / (sp - sq)
                out.append((p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t))
        poly = out
        if len(poly) < 3:
            return []
    return poly


def area(poly):
    return sum(poly[i][0] * poly[(i + 1) % len(poly)][1] - poly[(i + 1) % len(poly)][0] * poly[i][1]
               for i in range(len(poly))) / 2


def ccw(poly):
    return poly if area(poly) > 0 else poly[::-1]


def bounds(p):
    xs, ys = [a[0] for a in p], [a[1] for a in p]
    return min(xs), max(xs), min(ys), max(ys)


def paint(stones, pieces, turn=0.0, scale=1.0, dx=0.0, dy=0.0, worn=0.35, cell=0.42, strength=0.41):
    """Lay the pieces on the stones [(x0, x1, z0, z1, colour)], less what has worn off."""
    rnd = random.Random(5)
    c, s = math.cos(turn), math.sin(turn)
    shapes = []
    for poly, color, layer in pieces:
        p = [(dx + scale * (x * c - y * s), dy + scale * (x * s + y * c)) for x, y in poly]
        p = ccw([(x, -y) for x, y in p])  # y up on the drawing is north, -z
        shapes.append((p, bounds(p), color, layer))
    n = int(2 * HALF / cell) + 1
    knot = [[(-HALF + (i + rnd.uniform(-0.32, 0.32)) * cell, -HALF + (j + rnd.uniform(-0.32, 0.32)) * cell)
             for i in range(n + 1)] for j in range(n + 1)]
    flakes = []
    for j in range(n):
        for i in range(n):
            q = [knot[j][i], knot[j][i + 1], knot[j + 1][i + 1], knot[j + 1][i]]
            for tri in ((q[0], q[1], q[2]), (q[0], q[2], q[3])):
                mx, mz = sum(p[0] for p in tri) / 3, sum(p[1] for p in tri) / 3
                k = 0.62 * noise(mx, mz, 1.7, 3) + 0.38 * noise(mx, mz, 0.55, 4)
                k -= 0.07 * trodden(mx, mz)
                if k > worn:
                    flakes.append((ccw(list(tri)), bounds(tri), min(1.0, 0.55 + (k - worn) * 1.7)))
    verts, faces, cols = [], [], []
    gap = 0.03
    for x0, x1, z0, z1, tone in stones:
        rect = [(x0 + gap, z0 + gap), (x1 - gap, z0 + gap), (x1 - gap, z1 - gap), (x0 + gap, z1 - gap)]
        fade = 0.8 + 0.2 * rnd.random()
        near = [f for f in flakes if f[1][0] < x1 and f[1][1] > x0 and f[1][2] < z1 and f[1][3] > z0]
        for p, b, color, layer in shapes:
            if b[0] >= x1 or b[1] <= x0 or b[2] >= z1 or b[3] <= z0:
                continue
            on = clip_convex(p, rect)
            if not on:
                continue
            ob = bounds(on)
            for tri, tb, k in near:
                if tb[0] >= ob[1] or tb[1] <= ob[0] or tb[2] >= ob[3] or tb[3] <= ob[2]:
                    continue
                cut = clip_convex(on, tri)
                if len(cut) < 3 or area(cut) < 0.0025:
                    continue
                base = len(verts)
                verts += [(x, 0.003 + 0.0012 * layer, z) for x, z in cut]
                faces.append([base + i for i in range(len(cut))][::-1])
                cols.append(mix(tone, color, strength * k * fade))
    g = H.Geo(verts, faces, STONE)
    g.colors = cols
    return g.set(ao=0.0, grad=False, occlude=False, flat=True, mat="stone")


# ------------------------------------------------------------------ what was dropped
def flat(name, points, h, color, t=0.006, **kw):
    """A scrap lying on the floor: its top and nothing else. Attack marks are drawn at 0.025, so nothing may reach that."""
    pts = ccw(list(points))[::-1]
    g = H.Geo([(x, h + t, z) for x, z in pts], [list(range(len(pts)))], color)
    add(name, g.set(ao=0.0, grad=False, occlude=False, flat=True, **kw))


def puddle(cx, cz, rx, rz, turn, seed, name="static_ground"):
    """Water in a hollow: long and ragged, lying with the joints, so that it cannot be taken for a mark on the floor."""
    n = 20
    pts = []
    c, s = math.cos(turn), math.sin(turn)
    for i in range(n):
        a = 2 * math.pi * i / n
        k = 0.55 + 0.8 * noise(9 * seed + 1.3 * math.cos(a), 1.3 * math.sin(a), 0.9, seed)
        x, z = rx * k * math.cos(a), rz * k * math.sin(a)
        pts.append((cx + x * c - z * s, cz + x * s + z * c))
    flat(name, pts, 0.001, PUDDLE, mat="wet")


def scatter(rnd, cx, cz, spread, count, within):
    """Points about a spot, kept inside (x0, x1, z0, z1). `spread` is one number, or one each way."""
    sx, sz = spread if isinstance(spread, tuple) else (spread, spread)
    for _ in range(count):
        x, z = cx + rnd.gauss(0, sx), cz + rnd.gauss(0, sz)
        if within[0] < x < within[1] and within[2] < z < within[3]:
            yield x, z


INSIDE = (-HALF + 0.15, HALF - 0.15, -HALF + 0.15, HALF - 0.15)


def petals(rnd, cx, cz, spread, count, within=INSIDE, name="static_ground"):
    for x, z in scatter(rnd, cx, cz, spread, count, within):
        a, L = rnd.random() * math.pi, rnd.uniform(0.05, 0.085)
        w = L * 0.6
        c, s = math.cos(a), math.sin(a)
        flat(name, [(x + L * c, z + L * s), (x - w * s, z + w * c), (x - L * c, z - L * s), (x + w * s, z - w * c)],
             rnd.uniform(0.006, 0.014), shade(col("#b9799c"), rnd.uniform(0.7, 1.1)))


def garland(points, rnd, name="static_ground"):
    """A string of flags that came down."""
    paints = [col("#93444f"), col("#a99f98"), col("#3f7180"), col("#94793f")]
    for i, (p, q) in enumerate(zip(points, points[1:])):
        L = math.dist(p, q)
        ux, uz = (q[0] - p[0]) / L, (q[1] - p[1]) / L
        flat(name, [(p[0] - uz * 0.018, p[1] + ux * 0.018), (q[0] - uz * 0.018, q[1] + ux * 0.018),
                    (q[0] + uz * 0.018, q[1] - ux * 0.018), (p[0] + uz * 0.018, p[1] - ux * 0.018)], 0.016,
             col("#8d84a8"), mat="cloth")
        if i % 2 == 0:
            s = 1 if rnd.random() < 0.7 else -1
            lean = rnd.uniform(-0.1, 0.1)
            m = ((p[0] + q[0]) / 2, (p[1] + q[1]) / 2)
            flat(name, [(m[0] - ux * 0.13, m[1] - uz * 0.13), (m[0] + ux * 0.13, m[1] + uz * 0.13),
                        (m[0] - s * uz * 0.34 + ux * lean, m[1] + s * ux * 0.34 + uz * lean)], 0.010,
                 paints[(i // 2) % 4], mat="cloth")


def dropped_fan(cx, cz, r, turn, c1, c2, name="static_ground"):
    n = 9
    a0, a1 = turn - 1.15, turn + 1.15
    for i in range(n):
        a, b = a0 + (a1 - a0) * i / n, a0 + (a1 - a0) * (i + 1) / n
        flat(name, [(cx + r * f * math.cos(t), cz + r * f * math.sin(t)) for f, t in ((0.34, a), (1, a), (1, b), (0.34, b))],
             0.012, c1 if i % 2 else c2, mat="paper")
    for i in range(0, n + 1, 1):
        a = a0 + (a1 - a0) * i / n
        nx, nz = -math.sin(a) * 0.012, math.cos(a) * 0.012
        flat(name, [(cx + nx, cz + nz), (cx + r * 0.98 * math.cos(a) + nx, cz + r * 0.98 * math.sin(a) + nz),
                    (cx + r * 0.98 * math.cos(a) - nx, cz + r * 0.98 * math.sin(a) - nz), (cx - nx, cz - nz)], 0.016,
             col("#4b2b33"), mat="wood")


def scraps(rnd, cx, cz, spread, count, within=INSIDE, name="static_ground"):
    for x, z in scatter(rnd, cx, cz, spread, count, within):
        a, w, h = rnd.random() * 3, rnd.uniform(0.07, 0.13), rnd.uniform(0.05, 0.09)
        c, s = math.cos(a), math.sin(a)
        flat(name, [(x + c * u * w - s * v * h, z + s * u * w + c * v * h) for u, v in ((-1, -1), (1, -0.8), (0.9, 1), (-0.8, 0.9))],
             0.012, shade(col("#a69cb4"), rnd.uniform(0.75, 1.0)), mat="paper")


def litter():
    rnd = random.Random(23)
    for cx, cz, s, n in ((-6.1, -5.9, 0.55, 46), (6.0, 6.1, 0.6, 52), (6.1, -5.7, 0.5, 34), (-6.0, 6.0, 0.6, 44), (-3.2, 6.4, 0.7, 20),
                         (2.6, -6.5, 0.6, 16)):
        petals(rnd, cx, cz, s, n)
    for k, (cx, cz, rx, rz, turn) in enumerate((
            (-5.3, -4.7, 1.0, 0.42, 0.1), (-4.2, -5.9, 0.6, 0.24, -0.2), (5.3, -4.5, 0.42, 0.9, 0.15), (4.3, -5.9, 0.62, 0.26, 0.1),
            (-5.6, 4.9, 0.4, 0.95, -0.12), (-4.6, 6.1, 0.6, 0.25, 0.1), (5.6, 5.0, 0.42, 1.0, 0.1), (4.5, 6.1, 0.66, 0.26, -0.1))):
        puddle(cx, cz, rx, rz, turn, k + 1)
    garland([(-6.55, 6.5), (-6.2, 6.25), (-5.85, 6.1), (-5.5, 6.05), (-5.15, 6.1), (-4.8, 6.2), (-4.45, 6.25), (-4.1, 6.2), (-3.8, 6.05),
             (-3.55, 5.8), (-3.4, 5.5), (-3.4, 5.15)], rnd)
    dropped_fan(4.0, -4.2, 0.62, -0.5, col("#a99f98"), col("#4d7f8c"))
    dropped_fan(-4.3, 3.7, 0.5, 2.2, col("#a99f98"), col("#98505a"))
    for cx, cz, s, n in ((5.6, -3.9, 0.7, 6), (-5.2, -3.6, 0.6, 5), (4.6, 6.2, 0.6, 5), (-4.6, 4.9, 0.6, 5)):
        scraps(rnd, cx, cz, s, n)
    # blown about the rest of the fair, along the kerbs and in the corners where nobody walks
    lane, north, south = (-18.8, -7.2, -2.0, 2.0), (-20.0, 20.0, -15.8, -12.4), (-20.0, 20.0, 12.4, 15.8)
    for cx, cz, s, n, where in ((-9.0, -1.75, (1.2, 0.2), 22, lane), (-16.5, 1.8, (1.6, 0.2), 26, lane), (-13.0, 1.85, (0.9, 0.15), 12, lane),
                                (-15.0, 12.7, (2.0, 0.25), 24, south), (9.0, 12.7, (2.0, 0.25), 24, south),
                                (-9.0, -12.7, (2.2, 0.25), 26, north), (12.0, -12.7, (2.4, 0.25), 24, north)):
        petals(rnd, cx, cz, s, n, where)
    for cx, cz, s, n, where in ((-10.0, 1.4, (2.0, 0.5), 9, lane), (-6.0, 13.6, (3.0, 0.8), 8, south), (5.0, -13.6, (3.0, 0.8), 8, north)):
        scraps(rnd, cx, cz, s, n, where)
    puddle(-12.6, 1.5, 1.0, 0.3, 0.0, 11)
    puddle(-16.6, -0.9, 0.8, 0.28, 0.1, 12)
    puddle(-1.5, -12.9, 0.7, 0.3, 0.1, 13)
