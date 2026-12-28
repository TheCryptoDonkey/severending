"""The Bathhouse: builds art/arena/bath.blend and app/assets/models/bath.glb from bath.json.

Seen from above with its roof off, at night. Teal tiles, brass, dark wood and warm low lamps. Everything that is solid in the layout
is built to its exact footprint; the floor between is kept dark, grey and quiet so that the four samurai stand out on it.
BATH_OUT=folder writes both files there instead.
"""

import json
import math
import os
import random
import sys
import time

T0 = time.time()

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))

import helpers as H  # noqa: E402
from helpers import C, col, add, box, cyl, lathe, beam, solid, plate, ball, shade, mix  # noqa: E402
import square as Q  # noqa: E402  (its noise, convex clipping and flat scraps; nothing of the fair's layout)

A = json.load(open(os.path.join(ROOT, "crates/sev-sim/assets/bath.json")))
BLOCKS = {b["id"]: b for b in A["blocks"]}
BX, BZ = A["bounds"]["max"]
CR = A["bounds"]["corner_radius"]
POOLS = [b for b in A["blocks"] if b["kind"] == "pool"]
PX0 = min(p["min"][0] for p in POOLS)
PX1 = max(p["max"][0] for p in POOLS)
PZ0 = min(p["min"][1] for p in POOLS)
PZ1 = max(p["max"][1] for p in POOLS)
BRIDGES = [p for p in A["passages"] if p["id"].endswith("bridge")]
rnd = random.Random(31)

P = {
    # the floor: two near shades of dark, greyed teal
    "grout": col("#101b1e"), "tile_a": col("#153739"), "tile_b": col("#194042"), "paint": col("#679290"),
    "wet": col("#122a31"), "kerb": col("#2c5a5a"),
    "coping": col("#738b8c"), "coping_dk": col("#4d6366"), "pit": col("#08191d"),
    "water": col("#0f3a44"), "curl": col("#3b6c73"), "mist": col("#6f989a"),
    # teal glaze, the key colour
    "teal": col("#1f7f7c"), "teal_lt": col("#35a39a"), "teal_dk": col("#155a5e"), "teal_grout": col("#0f3438"),
    "brass": col("#b88a3e"), "brass_lt": col("#e0b664"), "brass_dk": col("#7c5a2a"), "copper": col("#754332"),
    "wood": col("#6a4330"), "wood_lt": col("#94653f"), "wood_dk": col("#35221d"), "wood_red": col("#6e332a"),
    "plank": col("#46362f"), "plank_lt": col("#564238"), "bamboo": col("#8a8148"),
    "plaster": col("#8f8977"), "plaster_dk": col("#5f5b55"), "stone": col("#5f6f72"), "stone_dk": col("#384548"),
    "mat": col("#77694a"), "mat_dk": col("#5f543d"),
    "indigo": col("#323a72"), "rust": col("#8c4232"), "ochre": col("#96742f"), "plum": col("#613060"),
    "moss": col("#3f6440"), "slate": col("#48596a"), "linen": col("#cfc3a4"), "linen_dk": col("#9d9580"),
    "rose": col("#a0606c"),
    "lamp": col("#ffb45a", 1.0), "lamp_rib": col("#c4762e", 0.8), "glow": col("#e69a52", 0.3), "ember": col("#ff7a30", 0.85),
    "out": col("#0c1418"), "roof": col("#1b333a"), "roof_rib": col("#2a4950"), "roof2": col("#232c3c"),
    "roof2_rib": col("#38445a"), "house": col("#3a3b42"), "pine": col("#1c3f3a"),
}

MATS = {
    "stone": ("coping", "coping_dk", "kerb", "stone", "stone_dk"), "wood": ("wood", "wood_lt", "wood_dk", "plank", "plank_lt", "bamboo"),
    "cloth": ("indigo", "rust", "ochre", "plum", "moss", "slate", "linen", "linen_dk", "rose"),
    "lacquer": ("teal", "teal_lt", "teal_dk"), "steel": ("brass", "brass_lt", "brass_dk", "copper"),
}


def flat(name, pts, h, color, t=0.0, **kw):
    Q.flat(name, pts, h, color, t=t, **kw)


def rect(x0, x1, z0, z1):
    return [(x0, z0), (x1, z0), (x1, z1), (x0, z1)]


def clamp_bounds(x, z):
    cx, cz = BX - CR, BZ - CR
    x, z = min(max(x, -BX), BX), min(max(z, -BZ), BZ)
    dx, dz = abs(x) - cx, abs(z) - cz
    if dx > 0 and dz > 0:
        d = math.hypot(dx, dz)
        if d > CR:
            x = math.copysign(cx + dx * CR / d, x)
            z = math.copysign(cz + dz * CR / d, z)
    return x, z


class Face:
    """A vertical surface through (x, z) looking along (nx, nz). t runs to the viewer's right, h is height, d comes out of it."""

    def __init__(self, x, z, nx, nz):
        self.o, self.n, self.u = (x, z), (nx, nz), (nz, -nx)

    def p(self, t, h, d=0.0):
        return (self.o[0] + self.u[0] * t + self.n[0] * d, h, self.o[1] + self.u[1] * t + self.n[1] * d)

    def poly(self, name, pts, color, d=0.01, **kw):
        g = H.Geo([self.p(t, h, d) for t, h in Q.ccw(list(pts))], [list(range(len(pts)))], color)
        g.flat = True
        add(name, g.set(ao=0.0, grad=False, occlude=False, **kw))

    def quad(self, name, t0, t1, h0, h1, color, d=0.01, **kw):
        self.poly(name, [(t0, h0), (t1, h0), (t1, h1), (t0, h1)], color, d, **kw)

    def block(self, name, t0, t1, h0, h1, d0, d1, color, bevel=0.0, **kw):
        a, b = self.p(t0, h0, d0), self.p(t1, h1, d1)
        add(name, box(min(a[0], b[0]), max(a[0], b[0]), h0, h1, min(a[2], b[2]), max(a[2], b[2]), color, bevel=bevel, **kw))

    def disc(self, name, t, h, rt, rh, color, d=0.015, n=12, **kw):
        self.poly(name, [(t + rt * math.cos(2 * math.pi * i / n), h + rh * math.sin(2 * math.pi * i / n)) for i in range(n)],
                  color, d, **kw)

    def tiles(self, name, t0, t1, h0, h1, size=0.32, d=0.004):
        """Glazed tiles over a dark joint."""
        self.quad(name, t0, t1, h0, h1, P["teal_grout"], d)
        nt = max(1, round((t1 - t0) / size))
        nh = max(1, round((h1 - h0) / size))
        for j in range(nh):
            for i in range(nt):
                a, b = t0 + (t1 - t0) * i / nt, t0 + (t1 - t0) * (i + 1) / nt
                lo, hi = h0 + (h1 - h0) * j / nh, h0 + (h1 - h0) * (j + 1) / nh
                r = rnd.random()
                c = P["teal_lt"] if r > 0.9 else P["teal_dk"] if r < 0.22 else P["teal"]
                self.quad(name, a + 0.015, b - 0.015, lo + 0.015, hi - 0.015, shade(c, rnd.uniform(0.9, 1.08)), d + 0.004)


# ------------------------------------------------------------------ floor
TILES = []  # (x0, x1, z0, z1, colour): what paint is cut to
TILE = 1.8


def near_solid(x0, x1, z0, z1, d=0.7):
    return any(x0 < b["max"][0] + d and x1 > b["min"][0] - d and z0 < b["max"][1] + d and z1 > b["min"][1] - d
               for b in A["blocks"] + A["barriers"])


def stone(x0, x1, z0, z1, color, gap=0.02, mat="stone", top=0.0):
    near = near_solid(x0, x1, z0, z1)
    nu = max(1, int((x1 - x0) / 0.45 + 0.5)) if near else 1
    nv = max(1, int((z1 - z0) / 0.45 + 0.5)) if near else 1
    if max(abs(x0), abs(x1)) > BX - CR and max(abs(z0), abs(z1)) > BZ - CR:
        nu, nv = max(nu, 4), max(nv, 4)
    add("static_ground", *H.patch(lambda u, v: (x0 + (x1 - x0) * u, z0 + (z1 - z0) * v), nu, nv, color,
                                  gap / (x1 - x0), gap / (z1 - z0), clamp=clamp_bounds, top=top), mat=mat)


def outside(x, z):
    qx, qz = abs(x) - (BX - CR), abs(z) - (BZ - CR)
    return math.hypot(max(qx, 0), max(qz, 0)) + min(max(qx, qz), 0) - CR


def wear(x, z):
    t = 0.95 + 0.1 * Q.noise(x, z, 3.4, 8)
    for s in A["spawns"]:
        t += 0.09 * math.exp(-((x - s["pos"][0]) ** 2 + (z - s["pos"][1]) ** 2) / 5.0)
    return t - 0.08 * max(0.0, 1 + outside(x, z) / 1.2)


def ground():
    pools = [(p["min"][0], p["max"][0], p["min"][1], p["max"][1]) for p in POOLS]
    xs = sorted({-BX, BX, -BX + CR, BX - CR} | {v for p in pools for v in p[:2]})
    zs = sorted({-BZ, BZ, -BZ + CR, BZ - CR} | {v for p in pools for v in p[2:]})
    for x0, x1 in zip(xs, xs[1:]):
        for z0, z1 in zip(zs, zs[1:]):
            mx, mz = (x0 + x1) / 2, (z0 + z1) / 2
            if any(a < mx < b and c < mz < d for a, b, c, d in pools):
                continue
            n = 6 if abs(mx) > BX - CR and abs(mz) > BZ - CR else 1
            add("static_ground", *H.patch(lambda u, v: (x0 + (x1 - x0) * u, z0 + (z1 - z0) * v), n, n, P["grout"], 0, 0,
                                          clamp=clamp_bounds, top=-0.03, low=-0.035), mat="stone")
    cuts = list(pools)
    for b in A["blocks"] + A["barriers"]:
        if b.get("kind") != "pool":
            cuts.append((b["min"][0] - 0.1, b["max"][0] + 0.1, b["min"][1] - 0.1, b["max"][1] + 0.1))
    for p in BRIDGES:
        cuts.append((p["min"][0], p["max"][0], p["min"][1], p["max"][1]))
    nx, nz = math.ceil(BX * 2 / TILE), math.ceil(BZ * 2 / TILE)
    for j in range(nz):
        for i in range(nx):
            x0, z0 = -nx * TILE / 2 + i * TILE, -nz * TILE / 2 + j * TILE
            cell = (max(x0, -BX), min(x0 + TILE, BX), max(z0, -BZ), min(z0 + TILE, BZ))
            if cell[1] - cell[0] < 0.1 or cell[3] - cell[2] < 0.1:
                continue
            base = P["tile_a"] if (i + j) % 2 else P["tile_b"]
            tone = shade(base, rnd.uniform(0.96, 1.04) * wear(x0 + TILE / 2, z0 + TILE / 2))
            rs = [cell]
            for cut in cuts:
                rs = H.rect_sub(rs, cut)
            for r in rs:
                if outside((r[0] + r[1]) / 2, (r[2] + r[3]) / 2) < 0.6:
                    stone(*r, tone)
                    TILES.append((*r, tone))
    kerbs()
    bridge_decks()


def kerb(x0, x1, z0, z1):
    L = max(x1 - x0, z1 - z0)
    n = max(1, round(L / 1.2))
    for i in range(n):
        a, b = i / n, (i + 1) / n
        r = (x0 + (x1 - x0) * a, x0 + (x1 - x0) * b, z0, z1) if x1 - x0 >= z1 - z0 else (x0, x1, z0 + (z1 - z0) * a, z0 + (z1 - z0) * b)
        add("static_kerbs", *H.patch(lambda u, v, r=r: (r[0] + (r[1] - r[0]) * u, r[2] + (r[3] - r[2]) * v), 1, 1,
                                     shade(P["kerb"], rnd.uniform(0.88, 1.06)), 0.01 / (r[1] - r[0]), 0.01 / (r[3] - r[2]),
                                     clamp=clamp_bounds, top=0.006), mat="stone")


def kerbs():
    rects = [(b["min"][0], b["max"][0], b["min"][1], b["max"][1]) for b in A["blocks"] + A["barriers"]]
    k = 0.14
    for r in rects:
        x0, x1, z0, z1 = r
        for s in ((x0 - k, x1 + k, z0 - k, z0), (x0 - k, x1 + k, z1, z1 + k), (x0 - k, x0, z0, z1), (x1, x1 + k, z0, z1)):
            rs = [s]
            for o in rects + [(p["min"][0], p["max"][0], p["min"][1], p["max"][1]) for p in BRIDGES]:
                rs = H.rect_sub(rs, o)
            for piece in rs:
                kerb(*piece)
    for s in ((-BX + CR, BX - CR, -BZ, -BZ + 0.2), (-BX + CR, BX - CR, BZ - 0.2, BZ), (-BX, -BX + 0.2, -BZ + CR, BZ - CR),
              (BX - 0.2, BX, -BZ + CR, BZ - CR)):
        kerb(*s)


def bridge_decks():
    """Flat boards: the arch is in the rails and in the light along the planks, so that feet and attack marks stay on the floor."""
    for p in BRIDGES:
        x0, x1, z0, z1 = p["min"][0], p["max"][0], p["min"][1], p["max"][1]
        add("static_ground", *H.patch(lambda u, v: (x0 + (x1 - x0) * u, z0 + (z1 - z0) * v), 1, 1, P["wood_dk"], 0, 0,
                                      top=-0.028, low=-0.035), mat="wood")
        n = 24
        for i in range(n):
            a, b = z0 + (z1 - z0) * i / n, z0 + (z1 - z0) * (i + 1) / n
            crown = math.cos((a + b) / 2 / (z1 - z0) * math.pi)
            c = shade(mix(P["plank"], P["plank_lt"], crown), rnd.uniform(0.9, 1.08) * (0.82 + 0.3 * crown))
            stone(x0 + 0.04, x1 - 0.04, a, b, c, gap=0.02, mat="wood")
            for x in (x0 + 0.2, x1 - 0.2):
                flat("static_ground", rect(x - 0.03, x + 0.03, (a + b) / 2 - 0.03, (a + b) / 2 + 0.03), 0.004, P["brass_dk"], mat="steel")


# ------------------------------------------------------------------ paint and water on the floor
def paint(polys, strength=0.5, worn=0.66, seed=3):
    """Lay convex polygons [(x, z)] on the tiles, less what feet and water have taken off."""
    verts, faces, cols = [], [], []
    for poly in polys:
        poly = Q.ccw(list(poly))
        xs, zs = [p[0] for p in poly], [p[1] for p in poly]
        mx, mz = sum(xs) / len(xs), sum(zs) / len(zs)
        if Q.noise(mx, mz, 0.9, seed) > worn:
            continue
        k = strength * (0.7 + 0.5 * Q.noise(mx, mz, 1.6, seed + 1))
        for x0, x1, z0, z1, tone in TILES:
            if x1 <= min(xs) or x0 >= max(xs) or z1 <= min(zs) or z0 >= max(zs):
                continue
            cut = Q.clip_convex(poly, [(x0 + 0.02, z0 + 0.02), (x1 - 0.02, z0 + 0.02), (x1 - 0.02, z1 - 0.02), (x0 + 0.02, z1 - 0.02)])
            if len(cut) < 3 or Q.area(cut) < 0.002:
                continue
            base = len(verts)
            verts += [(x, 0.0035, z) for x, z in cut]
            faces.append([base + i for i in range(len(cut))][::-1])
            cols.append(mix(tone, P["paint"], k))
    g = H.Geo(verts, faces, P["paint"])
    g.colors = cols
    add("static_ground", g.set(ao=0.0, grad=False, occlude=False, flat=True, mat="stone"))


def arc(cx, cz, r0, r1, a0, a1, n=8):
    out = []
    for i in range(n):
        a, b = a0 + (a1 - a0) * i / n, a0 + (a1 - a0) * (i + 1) / n
        out.append([(cx + r * math.cos(t), cz + r * math.sin(t)) for r, t in ((r0, a), (r1, a), (r1, b), (r0, b))])
    return out


def oval(cx, cz, rx, rz, n=12, turn=0.0):
    c, s = math.cos(turn), math.sin(turn)
    pts = [(rx * math.cos(2 * math.pi * i / n), rz * math.sin(2 * math.pi * i / n)) for i in range(n)]
    return [(cx + x * c - z * s, cz + x * s + z * c) for x, z in pts]


def wave():
    """A painted wave running round the pool: curls with their backs to the floor."""
    polys = []
    step = 1.15
    skip = [(p["min"][0] - 0.9, p["max"][0] + 0.9) for p in BRIDGES]

    def side(a, b, nx, nz, along_x):
        L = math.dist(a, b)
        n = int(L / step)
        for i in range(n):
            t = (i + 0.5) / n
            x, z = a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t
            if along_x and any(lo < x < hi for lo, hi in skip):
                continue
            out = math.atan2(nz, nx)
            cx, cz = x + nx * 0.4, z + nz * 0.4
            for r in (0.56, 0.36):
                polys.extend(arc(cx, cz, r - 0.085, r, out - 1.45, out + 1.45))
            polys.append(oval(cx + nx * 0.08, cz + nz * 0.08, 0.1, 0.1, 8))

    side((PX0, PZ0), (PX1, PZ0), 0, -1, True)
    side((PX1, PZ1), (PX0, PZ1), 0, 1, True)
    side((PX0, PZ1), (PX0, PZ0), -1, 0, False)
    side((PX1, PZ0), (PX1, PZ1), 1, 0, False)
    paint(polys, strength=0.42, worn=0.68)


def crane_paving(cx, cz, s, look):
    """A crane in flight seen from above; `look` is -1 to fly north, 1 to fly south."""
    def m(x, y):
        return (cx + x * s * -look, cz + y * s * look)

    polys = [[m(*p) for p in oval(0, -0.05, 0.36, 0.68, 12)]]
    for side in (-1, 1):
        arm = [(side * 0.2, 0.1), (side * 0.8, 0.38), (side * 1.45, 0.3), (side * 2.0, -0.05)]
        polys += [[m(*p) for p in q] for q in Q.stroke(arm, [0.55, 0.5, 0.38, 0.12])]
        for i in range(5):
            t = i / 4
            rx, ry = side * (0.4 + 1.3 * t), 0.16 + 0.14 * math.sin(math.pi * t) - 0.2 * t * t
            tip = (rx + side * 0.3 * t, ry - 0.9 + 0.25 * t)
            polys += [[m(*p) for p in q] for q in Q.stroke([(rx, ry), ((rx + tip[0]) / 2, (ry + tip[1]) / 2), tip], [0.3, 0.27, 0.07])]
        polys += [[m(*p) for p in q] for q in Q.stroke([(side * 0.1, -0.65), (side * 0.15, -1.6)], [0.1, 0.07])]
    polys += [[m(*p) for p in q] for q in Q.stroke([(0, 0.45), (0.06, 0.85), (-0.03, 1.2), (0, 1.42)], [0.3, 0.2, 0.18, 0.24])]
    polys.append([m(*p) for p in oval(0, 1.48, 0.15, 0.17, 8)])
    polys.append([m(-0.07, 1.58), m(0.07, 1.58), m(0, 1.98)])
    paint(polys, strength=0.66, worn=0.93, seed=5)


def turtle_paving(cx, cz, s, look):
    def m(x, y):
        return (cx + x * s * -look, cz + y * s * look)

    polys = []

    def hexagon(x, y, r0, r1):
        for i in range(6):
            a, b = math.pi / 3 * i + math.pi / 6, math.pi / 3 * (i + 1) + math.pi / 6
            polys.append([m(x + r * math.cos(t), y + r * math.sin(t)) for r, t in ((r0, a), (r1, a), (r1, b), (r0, b))])

    hexagon(0, 0, 0.98, 1.17)
    polys.append([m(x, y) for x, y in oval(0, 0, 0.32, 0.32, 6, math.pi / 6)])
    for i in range(6):
        a = math.pi / 3 * i
        hexagon(0.66 * math.cos(a), 0.66 * math.sin(a), 0.18, 0.28)
    polys.append([m(x, y) for x, y in oval(0, 1.5, 0.25, 0.34, 10)])
    for sx, sy, turn in ((-1, 1, 0.7), (1, 1, -0.7), (-1, -1, -0.7), (1, -1, 0.7)):
        polys.append([m(x, y) for x, y in oval(sx * 1.14, sy * 0.86, 0.2, 0.46, 10, turn * 1.15 if sy > 0 else turn)])
    polys.append([m(-0.13, -1.1), m(0.13, -1.1), m(0, -1.55)])
    paint(polys, strength=0.6, worn=0.82, seed=7)


def puddle(cx, cz, rx, rz, turn, seed, color=None):
    n = 18
    c, s = math.cos(turn), math.sin(turn)
    pts = []
    for i in range(n):
        a = 2 * math.pi * i / n
        k = 0.55 + 0.8 * Q.noise(9 * seed + 1.3 * math.cos(a), 1.3 * math.sin(a), 0.9, seed)
        x, z = rx * k * math.cos(a), rz * k * math.sin(a)
        pts.append((cx + x * c - z * s, cz + x * s + z * c))
    flat("static_ground", pts, 0.006, color or P["wet"], mat="wet")


def floor_dressing():
    wave()
    for i, p in enumerate(BRIDGES):
        x = (p["min"][0] + p["max"][0]) / 2
        for z, look in ((p["min"][1] - 1.95, 1), (p["max"][1] + 1.95, -1)):
            if i == 0:
                crane_paving(x, z, 0.82, look)
            else:
                turtle_paving(x, z, 0.95, look)
    k = 0
    for cx, cz, rx, rz, turn in (
            (-9.3, -3.0, 0.45, 1.1, 0.1), (-9.1, 2.6, 0.4, 0.8, -0.1), (9.3, -2.4, 0.42, 1.0, -0.12), (9.2, 3.3, 0.36, 0.7, 0.1),
            (0.3, -6.3, 1.2, 0.42, 0.05), (-1.0, 6.0, 0.75, 0.3, -0.1), (6.9, 6.1, 0.8, 0.34, 0.15), (-7.2, -6.3, 0.7, 0.3, -0.2),
            (-20.9, -5.0, 0.5, 1.3, 0.0), (-20.9, 6.8, 0.45, 1.0, 0.1), (21.0, -9.0, 0.45, 1.1, 0.0), (20.8, 5.6, 0.55, 1.2, -0.1),
            (-13.6, 14.8, 1.4, 0.45, 0.0), (2.4, 14.9, 1.1, 0.42, 0.1), (13.2, 14.7, 1.2, 0.4, -0.05), (-12.0, -14.8, 1.0, 0.36, 0.0),
            (3.4, -14.9, 0.9, 0.32, 0.08), (15.8, -2.6, 0.7, 0.4, 0.5), (-12.2, 2.2, 0.55, 0.4, 0.9), (11.8, -3.2, 0.8, 0.35, 0.3)):
        k += 1
        puddle(cx, cz, rx * 0.7, rz * 0.6, turn, k)
    # floor drains and dropped wooden sandals
    for x, z in ((-10.5, -5.6), (10.5, 5.7), (0, 6.9), (-17.5, -1.0), (17.5, 1.5), (-2, -14.0)):
        flat("static_ground", oval(x, z, 0.26, 0.26, 10), 0.008, P["brass_dk"], mat="steel")
        for i in range(-2, 3):
            w = math.sqrt(max(0.02, 0.2 ** 2 - (i * 0.07) ** 2))
            flat("static_ground", rect(x - w, x + w, z + i * 0.07 - 0.015, z + i * 0.07 + 0.015), 0.012, P["out"])
    for x, z, a in ((-7.6, 7.9, 0.3), (12.4, -6.4, 2.4), (-19.4, -2.9, 1.3)):
        for side in (-0.14, 0.14):
            ca, sa = math.cos(a), math.sin(a)
            u0, v0 = x - sa * side, z + ca * side
            flat("static_ground", [(u0 + ca * u - sa * v, v0 + sa * u + ca * v) for u, v in ((-0.16, -0.08), (0.16, -0.08), (0.16, 0.08), (-0.16, 0.08))],
                 0.016, P["wood_lt"], mat="wood")


# ------------------------------------------------------------------ pool and bridges
def pool():
    st = "static_pool"
    for b in POOLS:
        x0, x1, z0, z1 = b["min"][0], b["max"][0], b["min"][1], b["max"][1]
        add(st, box(x0, x1, -0.7, -0.45, z0, z1, P["pit"], grad=False, ao=0.0))
        bridge_w = any(abs(p["max"][0] - x0) < 0.01 for p in BRIDGES)
        bridge_e = any(abs(p["min"][0] - x1) < 0.01 for p in BRIDGES)
        # tiled walls under the water line; the far (north) one is what the camera looks at
        Face(x0, z0 + 0.02, 0, 1).tiles(st, 0.02, x1 - x0 - 0.02, -0.45, 0.0, 0.42)
        for f, length in ((Face(x0 + 0.02, z1, 1, 0), z1 - z0), (Face(x1 - 0.02, z0, -1, 0), z1 - z0)):
            f.tiles(st, 0.02, length - 0.02, -0.45, 0.0, 0.45)
        Face(x1, z1 - 0.02, 0, -1).quad(st, 0.02, x1 - x0 - 0.02, -0.45, 0.0, P["teal_dk"])
        # coping: a raised rim of pale stone to the very edge of the footprint
        W = 0.34
        sides = [(x0, x1, z0, z0 + W), (x0, x1, z1 - W, z1)]
        if not bridge_w:
            sides.append((x0, x0 + W, z0 + W, z1 - W))
        if not bridge_e:
            sides.append((x1 - W, x1, z0 + W, z1 - W))
        for r in sides:
            L = max(r[1] - r[0], r[3] - r[2])
            n = max(1, round(L / 0.95))
            for i in range(n):
                if r[1] - r[0] >= r[3] - r[2]:
                    a, c = r[0] + L * i / n, r[0] + L * (i + 1) / n
                    g = box(a + 0.004, c - 0.004, -0.06, 0.15, r[2], r[3], shade(P["teal"] if i % 2 else P["teal_lt"], rnd.uniform(0.82, 0.96)), bevel=0.035)
                else:
                    a, c = r[2] + L * i / n, r[2] + L * (i + 1) / n
                    g = box(r[0], r[1], -0.06, 0.15, a + 0.004, c - 0.004, shade(P["teal"] if i % 2 else P["teal_lt"], rnd.uniform(0.82, 0.96)), bevel=0.035)
                add(st, g, mat="stone")
        name = "static_water_" + b["id"][-1]
        H.node(name, ((x0 + x1) / 2, -0.12, (z0 + z1) / 2))
        add(name, H.Geo([(x0 + 0.02, -0.12, z0 + 0.02), (x0 + 0.02, -0.12, z1 - 0.02), (x1 - 0.02, -0.12, z1 - 0.02),
                         (x1 - 0.02, -0.12, z0 + 0.02)], [[0, 1, 2, 3]], P["water"]), ao=0.0, grad=False)
        # slow curls of warm water and the paler breath of steam lying on it
        for i in range(int((x1 - x0) * 2.6)):
            cx, cz = rnd.uniform(x0 + 0.8, x1 - 0.8), rnd.uniform(z0 + 0.9, z1 - 0.9)
            r = rnd.uniform(0.25, 0.6)
            a0 = rnd.random() * 6
            c = P["mist"] if i % 4 == 0 else P["curl"]
            pts = [(cx + (r - k * 0.025) * math.cos(a0 + k * 0.42), cz + (r - k * 0.025) * math.sin(a0 + k * 0.42) * 0.7) for k in range(9)]
            for q in Q.stroke(pts, [0.01, 0.04, 0.06, 0.07, 0.07, 0.06, 0.05, 0.03, 0.01]):
                add(name, H.Geo([(x, -0.114, z) for x, z in Q.ccw(q)[::-1]], [[0, 1, 2, 3]], c).set(ao=0.0, grad=False, occlude=False))
    # floating wooden pails and a little boat of soap, all well inside the water
    for x, z in ((-6.9, -2.3), (-0.9, 2.6), (1.7, -1.4), (6.6, 1.8), (-6.1, 3.2)):
        add(st, cyl(x, z, -0.2, 0.06, 0.24, 0.29, seg=10, color=P["wood_lt"]))
        add(st, lathe(x, z, [(0.285, -0.02), (0.3, 0.02), (0.285, 0.03)], seg=10, color=P["brass"]))
        flat(st, oval(x, z, 0.22, 0.22, 10), 0.062, P["mist"], mat="wet")
        add(st, box(x - 0.04, x + 0.04, 0.0, 0.22, z - 0.3, z - 0.22, P["wood"]))
    # a brass dragon-carp spout pouring from the far rim
    x, z = 0.0, PZ0 + 0.32
    add(st, box(x - 0.5, x + 0.5, 0.1, 0.42, PZ0, PZ0 + 0.4, P["coping_dk"], bevel=0.05))
    add(st, ball(x, 0.62, z, 0.3, 0.26, 0.26, P["brass"], seg=10, rings=6))
    add(st, ball(x, 0.55, z + 0.27, 0.17, 0.11, 0.2, P["brass_lt"], seg=8, rings=5))
    for s in (-1, 1):
        add(st, ball(x + s * 0.17, 0.83, z + 0.08, 0.08, 0.08, 0.08, P["brass_lt"], seg=6, rings=4))
        add(st, beam((x + s * 0.24, 0.72, z), (x + s * 0.52, 0.98, z - 0.1), 0.07, 0.07, P["brass"]))
    pts = [(x, 0.52, PZ0 + 0.62), (x, 0.44, PZ0 + 0.85), (x, 0.22, PZ0 + 1.02), (x, -0.1, PZ0 + 1.1)]
    for a, b in zip(pts, pts[1:]):
        add(st, beam(a, b, 0.2, 0.07, col("#8fc3c4", 0.18), ao=0.0, occlude=False))
    for r in (0.3, 0.52, 0.76):
        for q in arc(x, PZ0 + 1.15, r - 0.05, r, 0.1, math.pi - 0.1, 9):
            add("static_water_c", H.Geo([(a, -0.11, b) for a, b in Q.ccw(q)[::-1]], [[0, 1, 2, 3]], P["mist"]).set(ao=0.0, grad=False))


def bridges():
    st = "static_bridges"
    posts = {p["id"]: p for p in A["posts"]}
    for i, p in enumerate(BRIDGES):
        z0, z1 = p["min"][1], p["max"][1]
        for edge, out in ((p["min"][0], -1), (p["max"][0], 1)):
            xr = edge + out * 0.17
            # the beam the boards rest on, and an arched hand rail over the water
            add(st, box(min(edge, edge + out * 0.3), max(edge, edge + out * 0.3), -0.45, 0.13, z0, z1, P["wood_dk"], bevel=0.02))
            n = 10

            def h(t):
                return 0.5 + 0.34 * math.sin(math.pi * t)

            for k in range(n):
                a, b = k / n, (k + 1) / n
                za, zb = z0 + (z1 - z0) * a, z0 + (z1 - z0) * b
                add(st, beam((xr, h(a), za), (xr, h(b), zb), 0.16, 0.12, P["wood_red"]))
                add(st, beam((xr, h(a) - 0.27, za), (xr, h(b) - 0.27, zb), 0.07, 0.07, P["wood_dk"]))
                if k % 2 == 1:
                    add(st, box(xr - 0.065, xr + 0.065, 0.1, h(a), za - 0.065, za + 0.065, P["wood_red"], bevel=0.02))
                    add(st, lathe(xr, za, [(0.075, h(a) + 0.04), (0.1, h(a) + 0.1), (0.02, h(a) + 0.17)], seg=8, color=P["brass"]))
        for tag, post in posts.items():
            if not tag.startswith("bridge_" + ("w" if i == 0 else "e") + "_"):
                continue
            x, z = post["pos"]
            add(st, cyl(x, z, -0.1, 0.14, 0.2, seg=12, color=P["coping"]))
            add(st, cyl(x, z, 0.14, 0.78, 0.13, seg=10, color=P["wood_red"]))
            add(st, cyl(x, z, 0.78, 0.9, 0.2, seg=12, color=P["brass"]))
            (crane if i == 0 else turtle)(st, x, z, 1 if z > 0 else -1)


def crane(st, x, z, face):
    """A white crane on one leg, looking away from the bridge."""
    white, black, red = col("#e8e4d6"), col("#22232c"), col("#c0392b")
    add(st, cyl(x, z, 0.9, 1.08, 0.025, seg=5, color=P["brass_dk"]))
    add(st, ball(x, 1.17, z, 0.12, 0.13, 0.2, white, seg=10, rings=6))
    add(st, beam((x, 1.18, z - face * 0.12), (x, 1.12, z - face * 0.21), 0.1, 0.05, black))
    add(st, beam((x, 1.22, z + face * 0.14), (x, 1.46, z + face * 0.12), 0.06, 0.06, white))
    add(st, ball(x, 1.49, z + face * 0.14, 0.065, 0.06, 0.08, white, seg=8, rings=5))
    add(st, ball(x, 1.545, z + face * 0.13, 0.04, 0.03, 0.045, red, seg=6, rings=4))
    add(st, beam((x, 1.48, z + face * 0.18), (x, 1.44, z + face * 0.22), 0.03, 0.03, P["brass_lt"]))
    for s in (-1, 1):
        add(st, ball(x + s * 0.11, 1.19, z - face * 0.03, 0.05, 0.09, 0.17, white, seg=8, rings=5))


def turtle(st, x, z, face):
    """A bronze-green turtle, its head up, looking away from the bridge."""
    shell, rim, skin = col("#4f7a4a"), P["brass"], col("#8fa05a")
    add(st, lathe(x, z, [(0.2, 0.92), (0.22, 0.97), (0.19, 1.03)], seg=12, color=rim))
    add(st, lathe(x, z, [(0.2, 1.02), (0.17, 1.14), (0.09, 1.22), (0.02, 1.24)], seg=8, color=shell, flat=True))
    add(st, lathe(x, z, [(0.07, 1.225), (0.05, 1.255)], seg=6, color=shade(shell, 1.4)))
    add(st, ball(x, 1.11, z + face * 0.15, 0.07, 0.07, 0.08, skin, seg=8, rings=5))
    for sx, sz in ((-1, -1), (-1, 1), (1, -1), (1, 1)):
        add(st, ball(x + sx * 0.12, 0.95, z + sz * 0.11, 0.06, 0.045, 0.065, skin, seg=6, rings=4))


# ------------------------------------------------------------------ rooms
def basket(st, x, z, h, r, cloth):
    add(st, lathe(x, z, [(r * 0.72, h), (r, h + r * 1.1), (r * 1.08, h + r * 1.2)], seg=9, color=P["bamboo"]))
    add(st, lathe(x, z, [(r * 0.99, h + r * 0.55), (r * 1.03, h + r * 0.68)], seg=9, color=P["wood"]))
    add(st, ball(x, h + r * 1.12, z, r * 0.86, r * 0.38, r * 0.8, cloth, seg=8, rings=4))


def curtain(st, f, t0, t1, h_top, h_bot, color, d=0.02, mark=True, folds=8):
    """A cloth hanging in ridges from a rod, split down the middle."""
    w = t1 - t0
    for i in range(folds):
        a, b = t0 + w * i / folds, t0 + w * (i + 1) / folds
        gap = 0.04 if i == folds // 2 else 0.0
        c = shade(color, 1.12 if i % 2 else 0.86)
        da, db = d + (0.07 if i % 2 else 0.0), d + (0.0 if i % 2 else 0.07)
        g = H.Geo([f.p(a + gap, h_bot, da), f.p(b, h_bot, db), f.p(b, h_top, db), f.p(a + gap, h_top, da)], [[0, 1, 2, 3]], c)
        g.flat = True
        add(st, g.set(ao=0.0, grad=False, occlude=False, mat="cloth"))
        add(st, H.Geo([f.p(a + gap, h_bot + 0.1, da + 0.004), f.p(b, h_bot + 0.1, db + 0.004), f.p(b, h_bot + 0.17, db + 0.004),
                       f.p(a + gap, h_bot + 0.17, da + 0.004)], [[0, 1, 2, 3]], P["linen"]).set(ao=0.0, grad=False, occlude=False, flat=True, mat="cloth"))
    f.block(st, t0 - 0.08, t1 + 0.08, h_top, h_top + 0.07, d - 0.01, d + 0.06, P["brass"])
    if mark:
        mid, h = (t0 + t1) / 2, (h_top + h_bot) / 2 + 0.08
        r = min(0.24, w * 0.18, (h_top - h_bot) * 0.25)
        f.disc(st, mid, h, r, r, P["linen"], d + 0.085)
        f.disc(st, mid, h, r * 0.5, r * 0.5, color, d + 0.09)


def room_shell(bid, front_openings, cloth, wall_h=1.5, back_h=None):
    """Plinth, tiled walls open to the sky, wooden floor, and upper posts that can fade."""
    b = BLOCKS[bid]
    x0, x1, z0, z1 = b["min"][0], b["max"][0], b["min"][1], b["max"][1]
    st, fd = "static_rooms", "fade_" + bid
    north = z1 < 0
    T = 0.26
    front_h = wall_h
    back_h = back_h or wall_h
    add(st, box(x0, x1, 0.0, 0.2, z0, z1, P["stone_dk"], bevel=0.04))
    # raised boards: plainly not a floor to run on
    n = int((x1 - x0 - 2 * T) / 0.42)
    for i in range(n):
        a = x0 + T + (x1 - x0 - 2 * T) * i / n
        add(st, box(a + 0.008, a + (x1 - x0 - 2 * T) / n - 0.008, 0.19, 0.3, z0 + T, z1 - T,
                    shade(P["wood_lt"], rnd.uniform(0.62, 0.8))))
    zf, zb = (z1, z0) if north else (z0, z1)
    nf = (0, 1) if north else (0, -1)
    faces = {
        "front": (Face(x0 if north else x1, zf, *nf), x1 - x0, front_h),
        "back": (Face(x1 if north else x0, zb, -nf[0], -nf[1]), x1 - x0, back_h),
        "west": (Face(x0, z0, -1, 0), z1 - z0, wall_h),
        "east": (Face(x1, z1, 1, 0), z1 - z0, wall_h),
    }
    for side, (f, L, h) in faces.items():
        holes = front_openings if side == "front" else []
        spans, at = [], 0.0
        for a, c in holes:
            spans.append((at, a))
            at = c
        spans.append((at, L))
        for a, c in spans:
            f.block(st, a, c, 0.18, h, -T, 0.0, P["plaster_dk"])
            f.tiles(st, a, c, 0.22, min(h - 0.18, 1.05), 0.34)
            if h > 1.3:
                f.quad(st, a, c, 1.07, h - 0.08, P["plaster"], 0.006)
        f.block(st, 0.0, L, h - 0.06, h + 0.04, -T - 0.02, 0.0, P["wood_dk"], bevel=0.02)
        for a, c in holes:
            f.block(st, a, c, 0.18, 0.32, -T, 0.0, P["wood"])
            curtain(st, f, a + 0.04, c - 0.04, h - 0.1, 0.42, cloth, d=-0.14, mark=True)
            for t in (a, c):
                f.block(st, t - 0.09, t + 0.09, 0.0, min(h + 0.08, 1.56), -T - 0.02, 0.0, P["wood"], bevel=0.02)
    # corner posts, and the bare posts of the roof that was
    top = min(b["height"] - 0.6, 2.3)
    for x in (x0 + 0.13, x1 - 0.13):
        for z in (z0 + 0.13, z1 - 0.13):
            add(st, box(x - 0.13, x + 0.13, 0.0, 1.62, z - 0.13, z + 0.13, P["wood"], bevel=0.03))
            add(fd, box(x - 0.1, x + 0.1, 1.62, top, z - 0.1, z + 0.1, P["wood"], bevel=0.025))
            add(fd, box(x - 0.14, x + 0.14, top + 0.07, top + 0.17, z - 0.14, z + 0.14, P["brass"], bevel=0.02))
    H.node(fd, ((x0 + x1) / 2, 0, (z0 + z1) / 2))
    return x0 + T, x1 - T, z0 + T, z1 - T


def cubbies(st, x0, x1, z, depth):
    """Open shelves with a basket in most holes, facing south."""
    add(st, box(x0, x1, 0.3, 1.18, z, z + 0.07, P["wood_dk"]))
    for h in (0.3, 0.72, 1.14):
        add(st, box(x0, x1, h, h + 0.06, z, z + depth, P["wood"]))
    n = max(1, round((x1 - x0) / 0.6))
    for i in range(n + 1):
        x = x0 + (x1 - x0) * i / n
        add(st, box(x - 0.03, x + 0.03, 0.3, 1.2, z, z + depth, P["wood"]))
    cloths = ("linen", "indigo", "rose", "moss", "linen_dk", "ochre")
    for i in range(n):
        x = x0 + (x1 - x0) * (i + 0.5) / n
        for h in (0.36, 0.78):
            if rnd.random() < 0.72:
                basket(st, x, z + depth * 0.55, h, 0.17, P[rnd.choice(cloths)])


def changing_room(bid, cloth, openings, sign):
    x0, x1, z0, z1 = room_shell(bid, openings, cloth)
    st = "static_rooms"
    north = z1 < 0
    cubbies(st, x0 + 0.3, x0 + (x1 - x0) * 0.55, z0 + 0.04, 0.5)
    # a rush mat, a low bench and baskets on the boards
    mx0, mx1 = x0 + (x1 - x0) * 0.6, x1 - 0.35
    for i in range(3):
        a = mx0 + (mx1 - mx0) * i / 3
        add(st, box(a + 0.02, a + (mx1 - mx0) / 3 - 0.02, 0.3, 0.33, z0 + 0.35, z1 - 0.35, P["mat"] if i % 2 else P["mat_dk"]))
    add(st, box(x0 + 0.5, x0 + (x1 - x0) * 0.5, 0.52, 0.62, z1 - 1.05 if north else z1 - 0.85, z1 - 0.6 if north else z1 - 0.4, P["wood_lt"], bevel=0.025))
    for x in (x0 + 0.65, x0 + (x1 - x0) * 0.5 - 0.15):
        add(st, box(x - 0.06, x + 0.06, 0.3, 0.52, z1 - 1.0 if north else z1 - 0.8, z1 - 0.66 if north else z1 - 0.46, P["wood_dk"]))
    cloths = ("linen", "indigo", "rose", "moss", "slate", "ochre")
    for i in range(6):
        x = mx0 + (mx1 - mx0) * ((i % 3) + 0.5) / 3 + rnd.uniform(-0.2, 0.2)
        z = z0 + (0.75 if i < 3 else z1 - z0 - 0.75) + rnd.uniform(-0.2, 0.2)
        basket(st, x, z, 0.32, rnd.uniform(0.24, 0.32), P[cloths[(i + sign) % len(cloths)]])
    if not north:
        curtain(st, Face(x0, z0 + (z1 - z0) * 0.55, 0, 1), 0.5, (x1 - x0) * 0.55, 1.38, 0.5, cloth, d=0.0, folds=12)
        for x in (x0 + 0.42, x0 + (x1 - x0) * 0.55 + 0.08):
            add(st, box(x - 0.06, x + 0.06, 0.3, 1.48, z0 + (z1 - z0) * 0.55 - 0.06, z0 + (z1 - z0) * 0.55 + 0.06, P["wood"]))
    # a folding screen
    zs = (z0 + z1) / 2
    for k in range(3):
        a = x0 + (x1 - x0) * 0.56 + k * 0.06
        za, zb = zs - 0.8 + k * 0.5, zs - 0.34 + k * 0.5
        add(st, beam((a, 0.8, za), (a + (0.14 if k % 2 else -0.14), 0.8, zb), 0.07, 0.95, P["linen_dk"]))
        add(st, beam((a, 1.3, za), (a + (0.14 if k % 2 else -0.14), 1.3, zb), 0.1, 0.07, P["wood_dk"]))


def boiler_room():
    """North centre: where the water is heated, under the gong."""
    L = BLOCKS["room_nc"]["max"][0] - BLOCKS["room_nc"]["min"][0]
    x0, x1, z0, z1 = room_shell("room_nc", [(1.0, 2.6), (L - 2.6, L - 1.0)], P["indigo"], wall_h=1.45)
    st = "static_rooms"
    f = Face(BLOCKS["room_nc"]["min"][0], BLOCKS["room_nc"]["max"][1], 0, 1)
    # the keeper's counter front, brass lattice in a long panel
    f.quad(st, 3.0, L - 3.0, 0.3, 1.28, P["wood_dk"], 0.015)
    for i in range(19):
        t = 3.15 + (L - 6.3) * i / 18
        f.block(st, t - 0.025, t + 0.025, 0.36, 1.2, 0.0, 0.035, P["brass"])
    f.block(st, 2.85, L - 2.85, 0.76, 0.84, 0.0, 0.045, P["brass_lt"])
    # two copper boilers with brass pipes, and the firewood between
    for x in (-2.7, 2.7):
        z = (z0 + z1) / 2
        add(st, lathe(x, z, [(0.95, 0.3), (1.02, 0.8), (0.95, 1.15), (0.6, 1.4), (0.18, 1.52)], seg=14, color=P["copper"]))
        for h, r in ((0.55, 1.0), (1.05, 0.98)):
            add(st, lathe(x, z, [(r, h - 0.05), (r + 0.06, h), (r, h + 0.05)], seg=14, color=P["brass"]))
        add(st, cyl(x, z, 1.5, 1.58, 0.2, seg=10, color=P["brass_lt"]))
        add(st, box(x - 0.32, x + 0.32, 0.3, 0.62, z + 0.85, z1 + 0.05, P["out"]))
        add(st, box(x - 0.2, x + 0.2, 0.34, 0.52, z + 0.9, z1 + 0.07, P["ember"], ao=0.0))
        add(st, beam((x, 1.3, z), (x * 0.3, 1.3, z0 + 0.2), 0.16, 0.16, P["brass_dk"]))
    add(st, beam((-0.9, 1.3, z0 + 0.2), (0.9, 1.3, z0 + 0.2), 0.16, 0.16, P["brass_dk"]))
    for j in range(3):
        for i in range(7 - j):
            x = -0.9 + 0.3 * i + 0.15 * j
            add(st, beam((x, 0.44 + 0.24 * j, z0 + 0.35), (x, 0.44 + 0.24 * j, z1 - 0.3), 0.25, 0.25, shade(P["wood"], rnd.uniform(0.8, 1.2))))
            add(st, box(x - 0.09, x + 0.09, 0.36 + 0.24 * j, 0.52 + 0.24 * j, z1 - 0.3, z1 - 0.27, P["wood_lt"]))


def rooms():
    for i, (bid, cloth) in enumerate((("room_nw", "indigo"), ("room_ne", "rust"), ("room_sw", "moss"), ("room_se", "plum"))):
        b = BLOCKS[bid]
        L = b["max"][0] - b["min"][0]
        changing_room(bid, P[cloth], [(0.9, 3.1), (L / 2 - 1.1, L / 2 + 1.1), (L - 3.1, L - 0.9)], i)
    boiler_room()


# ------------------------------------------------------------------ tubs, benches, stools
def tub(st, x, z, h0, r, height, water=False):
    add(st, lathe(x, z, [(r * 0.86, h0), (r, h0 + height), (r * 0.93, h0 + height + 0.02)], seg=12, color=shade(P["wood_lt"], rnd.uniform(0.85, 1.12))))
    for k in (0.2, 0.78):
        rr = r * (0.86 + 0.14 * k)
        add(st, lathe(x, z, [(rr, h0 + height * k - 0.035), (rr + 0.03, h0 + height * k), (rr, h0 + height * k + 0.035)], seg=12, color=P["brass"]))
    top = h0 + height + 0.022
    flat(st, oval(x, z, r * 0.8, r * 0.8, 12), top + 0.001, P["curl"] if water else P["wood_dk"], mat="wet" if water else "wood")


def tubs():
    st = "static_furniture"
    for bid in ("tubs_w", "tubs_e"):
        b = BLOCKS[bid]
        x0, x1, z0, z1 = b["min"][0], b["max"][0], b["min"][1], b["max"][1]
        add(st, box(x0, x1, 0.0, 0.14, z0, z1, P["wood_dk"], bevel=0.03))
        for i in range(8):
            a = z0 + 0.08 + (z1 - z0 - 0.16) * i / 8
            add(st, box(x0 + 0.08, x1 - 0.08, 0.14, 0.18, a + 0.03, a + (z1 - z0 - 0.16) / 8 - 0.03, P["wood"]))
        r = 0.6
        cols, rows = (x0 + 0.66, x1 - 0.66), (z0 + 0.66, (z0 + z1) / 2, z1 - 0.66)
        for j, z in enumerate(rows):
            for i, x in enumerate(cols):
                tub(st, x, z, 0.18, r, 0.46, water=(i + j) % 3 == 0)
        for x, z in ((cols[0] + 0.1, rows[0] + 0.55), (cols[1], (rows[1] + rows[2]) / 2), ((x0 + x1) / 2, rows[1] - 0.25)):
            tub(st, x, z, 0.65, 0.5, 0.38, water=False)
        tub(st, x0 + 1.1, z1 - 1.0, 0.66, 0.34, 0.32, water=True)


def barriers():
    st = "static_furniture"
    for b in A["barriers"]:
        x0, x1, z0, z1 = b["min"][0], b["max"][0], b["min"][1], b["max"][1]
        if b["id"].startswith("stools"):
            add(st, box(x0, x1, 0.0, 0.1, z0, z1, P["wood_dk"], bevel=0.02))
            for x in (x0 + 0.24, x1 - 0.24):
                add(st, box(x - 0.2, x + 0.2, 0.34, 0.45, z0 + 0.05, z1 - 0.05, P["wood_lt"], bevel=0.025))
                for dx in (-0.14, 0.14):
                    add(st, box(x + dx - 0.04, x + dx + 0.04, 0.1, 0.34, z0 + 0.1, z1 - 0.1, P["wood"]))
            continue
        along_x = x1 - x0 > z1 - z0
        add(st, box(x0, x1, 0.36, 0.48, z0, z1, P["wood_lt"], bevel=0.03))
        L = (x1 - x0) if along_x else (z1 - z0)
        for i in range(3):
            t = 0.15 + i * (L - 0.5) / 2
            r = (x0 + t, x0 + t + 0.2, z0 + 0.04, z1 - 0.04) if along_x else (x0 + 0.04, x1 - 0.04, z0 + t, z0 + t + 0.2)
            add(st, box(r[0], r[1], 0.0, 0.38, r[2], r[3], P["wood_dk"], bevel=0.02))
        for k, c in ((0.25, "linen"), (0.7, "slate")):
            cx, cz = (x0 + L * k, (z0 + z1) / 2) if along_x else ((x0 + x1) / 2, z0 + L * k)
            add(st, box(cx - 0.22, cx + 0.22, 0.48, 0.56, cz - 0.19, cz + 0.19, P[c], bevel=0.035))
        cx, cz = (x0 + L * 0.48, (z0 + z1) / 2) if along_x else ((x0 + x1) / 2, z0 + L * 0.48)
        basket(st, cx, cz, 0.48, 0.19, P["indigo"])


# ------------------------------------------------------------------ outer walls, doors, taps, towels, the mountain
OFF = 0.62  # the wall face stands this far outside the bounds
HEAD = 1.6  # nothing solid and static inside this height may hide anybody; above it, things fade
DOOR_W = 2.7


def door_centres():
    out = []
    for s in A["spawns"]:
        fx, fz = s["facing"]
        x, z = s["pos"]
        out.append((math.copysign(BX + OFF, x), z) if fx else (x, math.copysign(BZ + OFF, z)))
    return out


def upper_of(f):
    name = "fade_wall_" + ("n" if f.n[1] > 0.7 else "w" if f.o[0] < 0 else "e")
    H.node(name, (math.copysign(BX + OFF, f.o[0]) if name[-1] != "n" else 0, 0, -BZ - OFF if name[-1] == "n" else 0))
    return name


def walls():
    st = "static_walls"
    wx, wz = BX + OFF, BZ + OFF
    cx, cz = BX - CR, BZ - CR
    doors = door_centres()

    def run(f, t0, t1, height):
        gaps = []
        for x, z in doors:
            dx, dz = x - f.o[0], z - f.o[1]
            if abs(dx * f.n[0] + dz * f.n[1]) < 0.05:
                t = dx * f.u[0] + dz * f.u[1]
                if t0 - 1 < t < t1 + 1:
                    gaps.append((t - DOOR_W / 2, t + DOOR_W / 2))
        at = t0
        for a, b in sorted(gaps) + [(t1, t1)]:
            if a - at > 0.05:
                wall(f, at, a, height)
            at = b

    def wall(f, a, b, height):
        upper = upper_of(f)

        def block(t0, t1, h0, h1, d0, d1, color, **kw):
            """What stands above head height goes into a node that can fade."""
            if h0 < HEAD:
                f.block(st, t0, t1, h0, min(h1, HEAD), d0, d1, color, **kw)
            if h1 > HEAD:
                f.block(upper, t0, t1, max(h0, HEAD), h1, d0, d1, color, **kw)

        block(a, b, 0.0, height, -0.35, 0.0, P["plaster_dk"])
        f.tiles(st, a, b, 0.05, min(1.02, height - 0.12), 0.48)
        if height > 1.3:
            block(a, b, 1.04, 1.12, 0.0, 0.05, P["brass"])
            f.quad(st, a, b, 1.14, min(height - 0.14, HEAD), P["plaster"], 0.008)
            if height - 0.14 > HEAD:
                f.quad(upper, a, b, HEAD, height - 0.14, P["plaster"], 0.008)
            n = max(1, round((b - a) / 3.4))
            for i in range(n + 1):
                t = a + (b - a) * i / n
                t = min(max(t, a + 0.1), b - 0.1)
                block(t - 0.1, t + 0.1, 0.0, height, 0.0, 0.07, P["wood_dk"])
        block(a, b, height - 0.12, height + 0.04, -0.4, 0.08, P["wood"], bevel=0.02)
        block(a, b, height + 0.03, height + 0.13, -0.45, 0.14, shade(P["teal_dk"], 0.85), bevel=0.02, mat="stone")

    north, south = Face(0, -wz, 0, 1), Face(0, wz, 0, -1)
    west, east = Face(-wx, 0, 1, 0), Face(wx, 0, -1, 0)
    run(north, -cx, cx, 2.7)
    run(south, -cx, cx, 0.95)
    run(west, -cz, cz, 2.1)
    run(east, -cz, cz, 2.1)
    r = CR + OFF
    for sx, sz in ((-1, -1), (1, -1), (-1, 1), (1, 1)):
        n = 6
        pts = []
        for i in range(n + 1):
            a = (math.pi / 2) * i / n
            pts.append((sx * (cx + r * math.sin(a)), sz * (cz + r * math.cos(a))))
        for i, (p, q) in enumerate(zip(pts, pts[1:])):
            L = math.dist(p, q)
            m = ((p[0] + q[0]) / 2, (p[1] + q[1]) / 2)
            inward = (sx * cx - m[0], sz * cz - m[1])
            d = math.hypot(*inward)
            f = Face(m[0], m[1], inward[0] / d, inward[1] / d)
            hn, hs = 2.7, 0.95
            end = hn if sz < 0 else hs
            u = (i + 0.5) / n
            wall(f, -L / 2 - 0.03, L / 2 + 0.03, end + (2.1 - end) * u)
    for (x, z), s in zip(doors, A["spawns"]):
        fx, fz = s["facing"]
        door(s["id"], Face(x, z, fx, fz), z > BZ)
    mountain(north)
    towel_rails(north)
    tap_row(west, -12.0, -3.0)
    tap_row(west, 3.0, 12.0)
    tap_row(east, -12.0, -3.0)
    tap_row(east, 3.0, 12.0)
    tap_row(south, -17.5, -10.5)
    tap_row(south, -4.0, 4.0)
    tap_row(south, 10.5, 17.5)


def door(sid, f, south):
    """A dark way in with short curtains; every one is framed and marked its own way."""
    st, fd = "static_walls", "fade_door_" + sid.replace("_door", "")
    H.node(fd, (f.o[0], 0, f.o[1]))
    w = DOOR_W / 2
    low = 0.95 if south else 1.6
    # the dark passage behind, with a warm floor at its far end
    f.block(st, -w, w, -0.05, 0.02, -1.5, 0.0, P["out"])
    f.block(st, -w, w, 0.0, low, -1.65, -1.5, P["out"])
    f.quad(st, -w * 0.7, w * 0.7, 0.05, 0.3, P["glow"], -1.49)
    a, b = f.p(-w + 0.15, 0.03, -0.1), f.p(w - 0.15, 0.03, -0.55)
    flat(st, rect(min(a[0], b[0]), max(a[0], b[0]), min(a[2], b[2]), max(a[2], b[2])), 0.025, col("#c88a52", 0.16))
    for s in (-1, 1):
        f.block(st, s * w - 0.06, s * w + 0.06, 0.0, low, -1.55, -0.1, P["out"])
    top, bot = 2.3, 1.68
    low = 1.6  # posts are solid to head height on every side
    name = sid.replace("_door", "")
    posts = {"west": "brass", "east": "wood_dk", "north_west": "bamboo", "north_east": "stone", "south_west": "wood_red", "south_east": "brass_dk"}
    pc = P[posts[name]]
    for s in (-1, 1):
        t = s * (w + 0.12)
        x, _, z = f.p(t, 0, 0.02)
        if name in ("north_west", "south_east"):
            for k in (-0.09, 0.09):
                px, _, pz = f.p(t + k, 0, 0.02)
                add(st, cyl(px, pz, 0.0, low, 0.09, seg=8, color=pc))
                add(fd, cyl(px, pz, low, 2.45, 0.09, seg=8, color=pc))
        else:
            add(st, box(x - 0.16, x + 0.16, 0.0, low, z - 0.16, z + 0.16, pc, bevel=0.04))
            add(fd, box(x - 0.14, x + 0.14, low, 2.45, z - 0.14, z + 0.14, pc, bevel=0.03))
        add(fd, ball(x, 2.62, z, 0.17, 0.17, 0.17, P["brass_lt"], seg=8, rings=5))
    cloth = {"west": "indigo", "east": "rust", "north_west": "moss", "north_east": "plum", "south_west": "ochre", "south_east": "slate"}[name]
    curtain(fd, f, -w + 0.05, w - 0.05, top, bot, P[cloth], d=0.02, mark=False, folds=10)
    ink, mid, h = P["linen"], 0.0, 2.02
    if name == "west":  # a moon, under a round arch of brass
        f.disc(fd, mid, h, 0.24, 0.24, ink, 0.11)
        f.disc(fd, mid + 0.11, h + 0.05, 0.2, 0.2, P[cloth], 0.115)
        pts = [f.p(-(w + 0.12) * math.cos(math.pi * i / 10), 2.4 + 0.62 * math.sin(math.pi * i / 10), 0.02) for i in range(11)]
        for p, q in zip(pts, pts[1:]):
            add(fd, beam(p, q, 0.18, 0.18, P["brass"]))
    elif name == "east":  # a sun, under a little tiled eave
        f.disc(fd, mid, h, 0.23, 0.23, ink, 0.11)
        f.block(fd, -w - 0.35, w + 0.35, 2.42, 2.55, -0.2, 0.2, P["wood_dk"])
        f.block(fd, -w - 0.55, w + 0.55, 2.55, 2.7, -0.35, 0.4, P["teal_dk"], bevel=0.04)
        f.block(fd, -w - 0.3, w + 0.3, 2.7, 2.82, -0.15, 0.15, P["teal_lt"], bevel=0.03)
    elif name == "north_west":  # three stripes, under two bamboo poles
        for t in (-0.45, 0.0, 0.45):
            f.quad(fd, t - 0.09, t + 0.09, 1.82, 2.24, ink, 0.11)
        for hh in (2.45, 2.72):
            add(fd, beam(f.p(-w - 0.5, hh, 0.02), f.p(w + 0.5, hh, 0.02), 0.13, 0.13, P["bamboo"]))
    elif name == "north_east":  # a diamond, under a stepped stone lintel
        f.poly(fd, [(0, 1.78), (0.28, 2.02), (0, 2.26), (-0.28, 2.02)], ink, 0.11)
        for k, (ww, hh) in enumerate(((w + 0.45, 2.42), (w * 0.72, 2.66), (w * 0.34, 2.9))):
            f.block(fd, -ww, ww, hh, hh + 0.24, -0.18, 0.18, P["stone"] if k % 2 else P["coping"], bevel=0.04)
    elif name == "south_west":  # waves, under a gate's two beams with upturned ends
        for hh in (1.92, 2.12):
            for i in range(6):
                t = -0.75 + 0.25 * i
                f.poly(fd, [(t, hh + (0.07 if i % 2 else -0.02)), (t + 0.25, hh + (-0.02 if i % 2 else 0.07)),
                            (t + 0.25, hh + (-0.09 if i % 2 else 0.0)), (t, hh + (0.0 if i % 2 else -0.09))], ink, 0.11)
        f.block(fd, -w - 0.35, w + 0.35, 2.4, 2.54, -0.1, 0.12, P["wood_red"])
        f.block(fd, -w - 0.55, w + 0.55, 2.66, 2.84, -0.16, 0.18, P["wood_dk"], bevel=0.04)
        for s in (-1, 1):
            add(fd, beam(f.p(s * (w + 0.45), 2.79, 0), f.p(s * (w + 0.95), 3.05, 0), 0.3, 0.14, P["wood_dk"]))
    else:  # a hexagon, under brass pipes with a valve wheel
        f.disc(fd, mid, h, 0.25, 0.25, ink, 0.11, n=6)
        f.disc(fd, mid, h, 0.12, 0.12, P[cloth], 0.115, n=6)
        add(fd, beam(f.p(-w - 0.4, 2.55, 0.02), f.p(w + 0.4, 2.55, 0.02), 0.2, 0.2, P["copper"]))
        add(fd, beam(f.p(0, 2.55, 0.02), f.p(0, 2.95, 0.02), 0.13, 0.13, P["copper"]))
        for i in range(8):
            a0, a1 = math.pi / 4 * i, math.pi / 4 * (i + 1)
            add(fd, beam(f.p(0.33 * math.cos(a0), 2.95 + 0.33 * math.sin(a0), 0.08), f.p(0.33 * math.cos(a1), 2.95 + 0.33 * math.sin(a1), 0.08),
                         0.07, 0.07, P["brass_lt"]))
    # a threshold stone, so that the way in reads from above
    f.block(st, -w, w, -0.04, 0.04, -0.3, 0.02, P["coping_dk"])


def mountain(f):
    """The great painting on the north wall."""
    st = "fade_painting"
    H.node(st, (0, 0, f.o[1]))
    W, lo, hi = 5.6, 1.16, 5.0
    # drawn from 1.16 up and squeezed into the space above head height
    f = Face(f.o[0], f.o[1], *f.n)
    flat_p = f.p
    f.p = lambda t, h, d=0.0: flat_p(t, HEAD + (h - lo) * (hi - HEAD) / (hi - lo) if h >= lo - 0.1 else h, d)
    sky, far, rock, rock_lt, snow, pine_c, sea, foam, sun = (
        col("#9fc7c3", 0.12), col("#5f97a0", 0.08), col("#2f5f7c", 0.08), col("#3f7890", 0.08), col("#f0ead8", 0.18),
        col("#1d4a45"), col("#1c6f7a", 0.08), col("#d8e6da", 0.15), col("#e89a6c", 0.25))
    f.block("static_walls", -W - 0.2, W + 0.2, 0.0, 1.0, -0.3, 0.03, P["wood_dk"])
    a, b = flat_p(-W - 0.2, 1.0, -0.3), flat_p(W + 0.2, HEAD, 0.03)
    add("static_walls", box(min(a[0], b[0]), max(a[0], b[0]), 1.0, HEAD, min(a[2], b[2]), max(a[2], b[2]), P["wood_dk"]))
    f.block(st, -W - 0.2, W + 0.2, HEAD, hi + 0.2, -0.3, 0.03, P["wood_dk"])
    f.quad(st, -W, W, lo, hi, sky, 0.04)
    f.disc(st, -3.6, 4.05, 0.55, 0.55, sun, 0.045, n=18)
    f.poly(st, [(-W, 1.9), (-4.4, 2.8), (-3.2, 2.3), (-1.8, 2.9), (-1.0, 2.4), (-1.0, lo), (-W, lo)], far, 0.05)
    f.poly(st, [(1.0, 2.5), (2.6, 3.1), (3.7, 2.4), (4.6, 2.75), (W, 2.2), (W, lo), (1.0, lo)], far, 0.05)
    f.poly(st, [(-4.6, lo), (-2.4, 2.5), (-0.55, 4.55), (0.1, 4.45), (0.65, 4.6), (2.3, 2.75), (4.7, lo)], rock, 0.06)
    f.poly(st, [(0.65, 4.6), (2.3, 2.75), (4.7, lo), (1.6, lo), (0.9, 2.6)], rock_lt, 0.065)
    f.poly(st, [(-1.62, 3.37), (-0.55, 4.55), (0.1, 4.45), (0.65, 4.6), (1.75, 3.37), (1.2, 3.55), (0.95, 3.0), (0.4, 3.6), (0.0, 3.1),
                (-0.5, 3.55), (-1.0, 3.15)], snow, 0.07)
    for t, h, s in ((-4.6, 1.55, 0.8), (-4.0, 1.75, 1.0), (-3.3, 1.5, 0.7), (2.9, 1.6, 0.85), (3.6, 1.85, 1.1), (4.4, 1.55, 0.8), (5.0, 1.7, 0.9)):
        for k in range(3):
            y = h + k * 0.27 * s
            f.poly(st, [(t - (0.4 - 0.09 * k) * s, y), (t + (0.4 - 0.09 * k) * s, y), (t, y + 0.45 * s)], pine_c, 0.08 + 0.002 * k)
    for row, (h, c, d) in enumerate(((1.6, sea, 0.09), (1.42, foam, 0.095), (1.34, sea, 0.1))):
        x = -W + (0.0 if row % 2 else 0.3)
        while x < W - 0.55:
            pts = [(x + 0.3 + 0.32 * math.cos(math.pi * i / 6), h - 0.05 + 0.17 * math.sin(math.pi * i / 6)) for i in range(7)]
            f.poly(st, pts + [(x, lo), (x + 0.62, lo)], c, d)
            x += 0.6
    for t, h, rx in ((-2.9, 3.55, 0.9), (-2.2, 3.4, 0.6), (3.0, 3.85, 1.0), (3.8, 3.7, 0.6)):
        f.disc(st, t, h, rx, 0.14, foam, 0.075 + 0.001 * rx, n=14)
    for t in (-W - 0.1, W + 0.1):
        a, b = flat_p(t - 0.14, 0.0, 0.0), flat_p(t + 0.14, HEAD, 0.14)
        add("static_walls", box(min(a[0], b[0]), max(a[0], b[0]), 0.0, HEAD, min(a[2], b[2]), max(a[2], b[2]), P["wood_red"]))
        f.block(st, t - 0.14, t + 0.14, HEAD, hi + 0.35, 0.0, 0.14, P["wood_red"])
    f.block(st, -W - 0.45, W + 0.45, hi + 0.1, hi + 0.3, -0.15, 0.2, P["wood_red"])
    f.block(st, -W - 0.6, W + 0.6, hi + 0.3, hi + 0.42, -0.3, 0.3, P["teal_dk"], bevel=0.04)
    a, b = flat_p(-W, 0, 0.0), flat_p(W, 0, 0.12)
    add("static_walls", box(min(a[0], b[0]), max(a[0], b[0]), HEAD - 0.1, HEAD, min(a[2], b[2]), max(a[2], b[2]), P["brass"]))


def towel_rails(f):
    """Towels drying along the wall of Towel Lane, under the mountain, and at its ends."""
    st = "static_walls"
    cloths = ("linen", "indigo", "linen_dk", "rose", "linen", "moss", "slate", "linen_dk", "ochre", "linen")
    k = 0
    for a, b in ((-18.4, -8.6), (-5.3, -0.3), (0.3, 5.3), (8.6, 18.4)):
        for t in (a, (a + b) / 2, b):
            f.block(st, t - 0.04, t + 0.04, 0.0, 1.02, 0.1, 0.2, P["brass_dk"])
        f.block(st, a, b, 0.98, 1.04, 0.14, 0.22, P["brass_lt"])
        t = a + 0.25
        while t < b - 0.55:
            w = rnd.uniform(0.38, 0.55)
            c = P[cloths[k % len(cloths)]]
            f.block(st, t, t + w, 0.38 + rnd.uniform(-0.08, 0.14), 1.05, 0.17, 0.25, c)
            f.quad(st, t, t + w, 0.55, 0.62, shade(c, 0.6), 0.252)
            t += w + rnd.uniform(0.18, 0.4)
            k += 1


def tap_row(f, t0, t1):
    """Brass taps over a tiled ledge, a mirror for each, and a little stool and pail before it."""
    st = "static_furniture"
    f.block(st, t0, t1, 0.0, 0.3, 0.0, 0.2, P["coping_dk"])
    f.block(st, t0, t1, 0.3, 0.36, 0.0, 0.24, P["coping"], bevel=0.015)
    n = max(1, int((t1 - t0) / 1.5))
    for i in range(n):
        t = t0 + (t1 - t0) * (i + 0.5) / n
        high = f.n != (0, -1)
        if high:
            f.disc(st, t, 1.26, 0.27, 0.3, P["brass"], 0.085, n=10)
            f.disc(st, t, 1.26, 0.21, 0.24, col("#7fb4b8", 0.12), 0.09, n=10)
        f.block(st, t - 0.05, t + 0.05, 0.56, 0.66, 0.0, 0.2, P["brass_lt"])
        f.block(st, t - 0.035, t + 0.035, 0.48, 0.58, 0.14, 0.2, P["brass_lt"])
        f.block(st, t - 0.13, t + 0.13, 0.66, 0.71, 0.04, 0.12, P["brass"])
        x, _, z = f.p(t + rnd.uniform(-0.12, 0.12), 0, 0.42)
        add(st, cyl(x, z, 0.0, 0.2, 0.13, 0.15, seg=8, color=P["wood"]))
        add(st, cyl(x, z, 0.2, 0.27, 0.19, seg=8, color=P["wood_lt"]))
        if i % 2 == 0:
            x, _, z = f.p(t + 0.55, 0, 0.3)
            tub(st, x, z, 0.0, 0.17, 0.24, water=True)


# ------------------------------------------------------------------ lamps and the gong
def lamp(name, x, h, z, s=1.0):
    """Hook at (x, h, z); a warm paper lamp with brass caps hangs below it."""
    add(name, cyl(x, z, h - 0.12 * s, h, 0.015 * s, seg=4, color=P["brass_dk"], ao=0.0))
    add(name, lathe(x, z, [(0.2 * s, h - 0.22 * s), (0.17 * s, h - 0.17 * s), (0.04 * s, h - 0.11 * s)], seg=8, color=P["brass"], ao=0.0))
    g = lathe(x, z, [(0.17 * s, h - 0.64 * s), (0.25 * s, h - 0.53 * s), (0.25 * s, h - 0.33 * s), (0.17 * s, h - 0.22 * s)],
              seg=8, color=P["lamp"], ao=0.0, grad=False)
    g.flat = True
    add(name, g)
    add(name, lathe(x, z, [(0.245 * s, h - 0.45 * s), (0.265 * s, h - 0.43 * s), (0.245 * s, h - 0.41 * s)], seg=8, color=P["lamp_rib"], ao=0.0, grad=False))
    add(name, lathe(x, z, [(0.06 * s, h - 0.73 * s), (0.19 * s, h - 0.66 * s), (0.18 * s, h - 0.63 * s)], seg=8, color=P["brass"], ao=0.0))
    add(name, cyl(x, z, h - 0.86 * s, h - 0.72 * s, 0.05 * s, 0.015 * s, seg=5, color=P["rust"], ao=0.0))


def support(px, pz, x, h, z, h0=0.0, node="static_posts"):
    """A dark pole at (px, pz), inside something solid, with an arm to the lamp's hook."""
    st = node
    add(st, box(px - 0.06, px + 0.06, h0, h + 0.3, pz - 0.06, pz + 0.06, P["wood_dk"]))
    add(st, lathe(px, pz, [(0.09, h + 0.3), (0.11, h + 0.36), (0.02, h + 0.46)], seg=6, color=P["brass"]))
    add(st, beam((px, h + 0.1, pz), (x, h + 0.1, z), 0.07, 0.07, P["wood_dk"]))
    add(st, box(x - 0.02, x + 0.02, h, h + 0.1, z - 0.02, z + 0.02, P["brass_dk"]))


def lamps():
    for i, L in enumerate(A["lanterns"]):
        x, h, z = L["pos"]
        name = "lantern_%02d" % i
        H.node(name, (x, h, z))
        if abs(x) < 1 and abs(z + 9.0) < 0.3:  # a pair flanking the gong
            for dx in (-1.4, 1.4):
                lamp(name, x + dx, h, z + 0.05, 0.9)
            continue
        if abs(x) < 1 and z < -BZ + 1:  # a pair over the foot of the painting, close about their own hook
            for dx in (-1.3, 1.3):
                lamp(name, x + dx, h, z, 0.9)
                support(x + dx, -BZ - OFF + 0.1, x + dx, h, z, h0=1.5)
            continue
        lamp(name, x, h, z, min(1.0, (h - 1.65) / 0.86))
        if abs(x) > BX - 1:
            support(math.copysign(BX + OFF - 0.08, x), z, x, h, z, h0=1.9)
        elif abs(z) > BZ - 1:
            support(x, math.copysign(BZ + OFF - 0.08, z), x, h, z, h0=0.8 if z > 0 else 2.4)
        elif abs(abs(z) - 5.6) < 0.1:  # over the bridge mouths, from a pole standing in the water
            support(math.copysign(2.25, x), math.copysign(PZ1 - 0.2, z), x, h, z, h0=-0.3)
        elif abs(z + 8.2) < 0.1:
            support(math.copysign(8.95, x), -9.2, x, h, z, h0=1.5)
        elif abs(z - 8.6) < 0.1:
            support(math.copysign(10.25, x), 9.2, x, h, z, h0=1.5)
        elif abs(x) < 1:  # from a post standing in the south bench
            # a long bracket over the start: all of it above head height fades when it is in the way
            H.node("fade_start_lamp", (x, 0, 12.85))
            add("static_posts", box(x - 0.06, x + 0.06, 0.4, 1.6, 12.79, 12.91, P["wood_dk"]))
            support(x, 12.85, x, h, z, h0=1.6, node="fade_start_lamp")
        elif abs(abs(x) - 14) < 0.2:
            support(x, math.copysign(3.2, z), x, h, z, h0=0.14)
        else:
            raise RuntimeError("no support planned for lantern %d" % i)


def gong():
    bx, by, bz = A["bell"]
    front = BLOCKS["room_nc"]["max"][1]
    fd = "fade_gong"
    H.node(fd, (bx, 0, front))
    for s in (-1, 1):
        x = bx + s * 1.0
        add("static_rooms", box(x - 0.11, x + 0.11, 0.0, 1.62, front - 0.24, front - 0.02, P["wood_red"], bevel=0.02))
        add(fd, box(x - 0.1, x + 0.1, 1.62, by + 0.35, front - 0.23, front - 0.03, P["wood_red"], bevel=0.02))
        add(fd, beam((x, by + 0.2, front - 0.13), (x, by + 0.2, bz), 0.12, 0.12, P["wood_dk"]))
    add(fd, box(bx - 1.35, bx + 1.35, by + 0.12, by + 0.3, bz - 0.1, bz + 0.1, P["wood_red"], bevel=0.03))
    for x in (bx - 1.35, bx + 1.35):
        add(fd, ball(x, by + 0.21, bz, 0.12, 0.12, 0.12, P["brass_lt"], seg=8, rings=5))
    H.node("bell", (bx, by, bz))
    b = "bell"
    hc, R, lean = by - 0.74, 0.8, math.radians(32)
    for s in (-1, 1):
        add(b, beam((bx + s * 0.3, by + 0.12, bz), (bx + s * 0.42, hc + R * 0.6, bz - 0.25), 0.04, 0.04, P["brass_dk"], ao=0.0))
    seg = 18
    ca, sa = math.cos(lean), math.sin(lean)

    def p(t, h, d):
        """On the leaning disc: t across, h up its face, d out of it."""
        return (bx + t, hc + h * ca + d * sa, bz - h * sa + d * ca)

    ring = [(R * math.cos(2 * math.pi * i / seg), R * math.sin(2 * math.pi * i / seg)) for i in range(seg)]
    verts = [p(t, h, -0.09) for t, h in ring] + [p(t, h, 0.09) for t, h in ring]
    faces = [list(range(seg)), [seg + i for i in range(seg)]]
    faces += [[i, (i + 1) % seg, seg + (i + 1) % seg, seg + i] for i in range(seg)]
    add(b, solid(verts, faces, P["brass_dk"], mat="steel", ao=0.0))
    for r, c, d in ((0.72, col("#e2b45a", 0.12), 0.095), (0.52, P["brass_dk"], 0.105), (0.45, col("#d8a54c", 0.1), 0.115), (0.22, P["brass_lt"], 0.125)):
        g = H.Geo([p(r * math.cos(2 * math.pi * i / seg), r * math.sin(2 * math.pi * i / seg), d) for i in range(seg)], [list(range(seg))], c)
        add(b, g.set(mat="steel", ao=0.0, grad=False, flat=True))
    add(b, ball(*p(0, 0, 0.14), 0.13, 0.13, 0.09, col("#f6d58a", 0.3), seg=8, rings=5, ao=0.0))
    for i in range(10):
        a = 2 * math.pi * i / 10
        add(b, ball(*p(0.62 * math.cos(a), 0.62 * math.sin(a), 0.11), 0.05, 0.05, 0.05, P["brass_lt"], seg=5, rings=3, ao=0.0))


# ------------------------------------------------------------------ beyond the walls
HAZE = col("#0e1a22")


def hz(c, d):
    t = min(0.75, 0.08 + d * 0.035)
    out = mix(c, HAZE, t)
    return (out[0], out[1], out[2], c[3] * (1 - t * 0.6))


def bnode(x, z):
    if abs(z) > BZ + 1:
        return "static_backdrop_n" if z < 0 else "static_backdrop_s"
    return "static_backdrop_w" if x < 0 else "static_backdrop_e"


def bd(name, g):
    g.ao = 0.0
    g.occlude = False
    g.grad = False
    add(name, g)


def house(x, z, w, dp, d):
    name = bnode(x, z)
    h = min(rnd.uniform(1.0, 2.2), 0.7 + d * 0.3)
    tile, rib = (P["roof"], P["roof_rib"]) if rnd.random() < 0.65 else (P["roof2"], P["roof2_rib"])
    bd(name, box(x - w / 2, x + w / 2, 0.0, h, z - dp / 2, z + dp / 2, hz(P["house"], d)))
    o = 0.35
    x0, x1, z0, z1 = x - w / 2 - o, x + w / 2 + o, z - dp / 2 - o, z + dp / 2 + o
    top = h + rnd.uniform(0.8, 1.2)
    along = w >= dp
    if along:
        v = [(x0, h, z0), (x0, h, z1), (x1, h, z1), (x1, h, z0), (x0 + 0.6, top, z), (x1 - 0.6, top, z)]
    else:
        v = [(x0, h, z0), (x1, h, z0), (x1, h, z1), (x0, h, z1), (x, top, z0 + 0.6), (x, top, z1 - 0.6)]
    bd(name, solid(v, [[0, 1, 2, 3], [0, 1, 4], [2, 3, 5], [1, 2, 5, 4], [3, 0, 4, 5]], hz(tile, d)))
    bd(name, beam(v[4], v[5], 0.26, 0.2, hz(rib, d * 0.6)))
    n = int((w if along else dp) / 0.55)
    for i in range(n):
        u = (i + 0.5) / n
        for side in (-1, 1):
            if along:
                xx = x0 + 0.6 + (w + 2 * o - 1.2) * u
                bd(name, beam((xx, h + 0.04, z + side * (dp / 2 + o)), (xx, top + 0.03, z + side * 0.08), 0.13, 0.07, hz(rib, d)))
            else:
                zz = z0 + 0.6 + (dp + 2 * o - 1.2) * u
                bd(name, beam((x + side * (w / 2 + o), h + 0.04, zz), (x + side * 0.08, top + 0.03, zz), 0.13, 0.07, hz(rib, d)))
    if rnd.random() < 0.5:
        wz = z + dp / 2 + 0.02
        wx = x + rnd.uniform(-w / 3, w / 3)
        bd(name, box(wx - 0.3, wx + 0.3, h - 0.75, h - 0.3, wz - 0.02, wz + 0.02, hz(col("#ffb259", 0.4), d * 0.4)))


def pine(x, z, d):
    name = bnode(x, z)
    s = rnd.uniform(0.8, 1.2)
    bd(name, cyl(x, z, 0, 0.7 * s, 0.13 * s, seg=5, color=hz(P["wood_dk"], d)))
    for i in range(3):
        h0 = (0.5 + i * 0.65) * s
        bd(name, cyl(x, z, h0, h0 + 1.0 * s, (1.05 - i * 0.27) * s, 0.05, seg=6, color=hz(shade(P["pine"], 0.85 + 0.2 * i), d)))


def bamboo(x, z, d):
    name = bnode(x, z)
    for _ in range(6):
        px, pz = x + rnd.uniform(-0.6, 0.6), z + rnd.uniform(-0.6, 0.6)
        h = rnd.uniform(1.8, 3.0)
        lean = rnd.uniform(-0.25, 0.25)
        bd(name, beam((px, 0, pz), (px + lean, h, pz), 0.09, 0.09, hz(P["bamboo"], d + 3)))
        for k in range(4):
            a = rnd.random() * 6
            hh = h - 0.1 - k * 0.3
            bd(name, beam((px + lean, hh, pz), (px + lean + 0.5 * math.cos(a), hh - 0.18, pz + 0.5 * math.sin(a)), 0.14, 0.03,
                          hz(col("#3d6a42"), d + 1)))


def backdrop():
    # a dark ring of ground from the wall out
    def ring(g, n=8):
        r, cx, cz = CR + g, BX - CR, BZ - CR
        pts = []
        for ccx, ccz, a0 in ((cx, -cz, -math.pi / 2), (cx, cz, 0), (-cx, cz, math.pi / 2), (-cx, -cz, math.pi)):
            pts += [(ccx + r * math.cos(a0 + math.pi / 2 * i / n), ccz + r * math.sin(a0 + math.pi / 2 * i / n)) for i in range(n + 1)]
        return pts

    rings = [ring(g) for g in (0.0, OFF + 0.3, 6.0, 26.0)]
    cols = [P["teal_grout"], P["out"], shade(P["out"], 0.75)]
    for k in range(3):
        a, b = rings[k], rings[k + 1]
        for i in range(len(a)):
            j = (i + 1) % len(a)
            q = [(a[i][0], -0.06, a[i][1]), (a[j][0], -0.06, a[j][1]), (b[j][0], -0.06, b[j][1]), (b[i][0], -0.06, b[i][1])]
            g = H.Geo(q, [[0, 1, 2, 3]], cols[k])
            if g.face_normal(0).y < 0:
                g.faces = [[3, 2, 1, 0]]
            bd(bnode(a[i][0] * 1.02, a[i][1] * 1.02), g)
    # the roofs of the town, close packed, with the ways in left clear
    gates = [(x * 1.06, z * 1.08) for x, z in door_centres()]
    taken = []

    def free(x, z, rx, rz):
        if any(abs(x - a) < rx + c and abs(z - b) < rz + e for a, b, c, e in taken):
            return False
        if any(abs(x - a) < rx + 1.3 and abs(z - b) < rz + 1.3 for a, b in gates):
            return False
        taken.append((x, z, rx, rz))
        return True

    for count, lo, hi in ((60, 1.2, 4.0), (60, 4.0, 14.0)):
        done = tries = 0
        while done < count and tries < 4000:
            tries += 1
            x, z = rnd.uniform(-BX - hi, BX + hi), rnd.uniform(-BZ - hi, BZ + hi)
            d = outside(x, z) - OFF
            w, dp = rnd.uniform(2.6, 4.8), rnd.uniform(2.2, 3.2)
            if abs(x) > BX:
                w, dp = dp, w
            if abs(z + BZ + 2) < 3 and abs(x) < 8:
                continue  # leave the sky round the painting dark
            if lo <= d - min(w, dp) / 2 + 1.0 <= hi and outside(x, z) - math.hypot(w, dp) / 2 > 1.0 - 0.4 and free(x, z, w / 2 + 0.3, dp / 2 + 0.3):
                house(x, z, w, dp, max(d, 0.5))
                done += 1
    for count, fn, r in ((34, pine, 0.8), (16, bamboo, 0.7)):
        done = tries = 0
        while done < count and tries < 3000:
            tries += 1
            x, z = rnd.uniform(-BX - 9, BX + 9), rnd.uniform(-BZ - 9, BZ + 9)
            d = outside(x, z)
            if 1.9 < d < 11 and free(x, z, r, r):
                fn(x, z, d - OFF)
                done += 1
    # the bathhouse chimneys, breathing
    for x, z in ((-13.5, -BZ - 4.2), (15.0, -BZ - 5.0)):
        name = "static_backdrop_n"
        bd(name, box(x - 0.6, x + 0.6, 0, 5.2, z - 0.6, z + 0.6, hz(col("#6e4a42"), 3)))
        bd(name, box(x - 0.75, x + 0.75, 5.2, 5.5, z - 0.75, z + 0.75, hz(P["brass_dk"], 3)))
        for i, (dx, dh, r) in enumerate(((0.1, 6.1, 0.55), (0.6, 6.9, 0.75), (1.4, 7.7, 0.9))):
            bd(name, ball(x + dx, dh, z, r, r * 0.6, r, hz(col("#7e9698", 0.06), 4 + i * 4), seg=8, rings=5))


# ------------------------------------------------------------------ assemble
def cheap_ao():
    for name, n in H.NODES.items():
        for g in n.geos:
            xs, ys, zs = [v.x for v in g.verts], [v.y for v in g.verts], [v.z for v in g.verts]
            size = max(max(xs) - min(xs), max(ys) - min(ys), max(zs) - min(zs))
            if name in ("static_ground", "static_kerbs"):
                if not near_solid(min(xs), max(xs), min(zs), max(zs), 0.7):
                    g.ao = 0.0
            elif size < 0.45 or name.startswith(("lantern_", "static_backdrop", "static_water")):
                g.ao = 0.0


def surfaces():
    known = {tuple(round(v, 5) for v in P[k][:3]): mat for mat, keys in MATS.items() for k in keys}
    for name, node in H.NODES.items():
        if name.startswith(("static_backdrop", "static_water")):
            continue
        for g in node.geos:
            if getattr(g, "mat", None) is None:
                mat = known.get(tuple(round(v, 5) for v in g.colors[0][:3]))
                if mat:
                    g.mat = mat


def main():
    C.reset_scene()
    ground()
    floor_dressing()
    pool()
    bridges()
    rooms()
    tubs()
    barriers()
    walls()
    lamps()
    gong()
    backdrop()
    print("GEOMETRY", sum(len(g.verts) for n in H.NODES.values() for g in n.geos), "verts", time.time() - T0, flush=True)
    cheap_ao()
    surfaces()
    H.to_blender()
    objs = C.build(list(H.NODES.values()), grad=(0.0, 2.6, 0.8, 1.08), ao_dist=0.7, ao_strength=0.8, ao_rays=16, cull=False,
                   ground_ao=False)
    print("BUILT", time.time() - T0, flush=True)
    bpy = C.bpy
    total = 0
    for name in sorted(objs):
        ob = objs[name]
        if ob.type != "MESH":
            continue
        t = sum(p.loop_total - 2 for p in ob.data.polygons)
        total += t
        if not name.startswith("lantern_"):
            print("  %-28s %7d" % (name, t))
    print("TRIANGLES", total, "NODES", len(objs))
    trial = os.environ.get("BATH_OUT")
    out = os.path.join(ROOT, trial or "app/assets/models", "bath.glb")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    C.save_blend(os.path.join(ROOT, trial or "art/arena", "bath.blend"))
    C.export_glb(out, list(bpy.context.scene.objects))
    print("WROTE", out, os.path.getsize(out))


main()
