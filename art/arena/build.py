"""The Lantern Fair: builds art/arena/arena.blend and app/assets/models/arena.glb from arena.json."""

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
import festival as F  # noqa: E402
import landmarks as LM  # noqa: E402
import square as Q  # noqa: E402
import stalls as S  # noqa: E402

A = json.load(open(os.path.join(ROOT, "crates/sev-sim/assets/arena.json")))
BLOCKS = {b["id"]: b for b in A["blocks"]}
BX0, BZ0 = A["bounds"]["min"]
BX1, BZ1 = A["bounds"]["max"]
CR = A["bounds"]["corner_radius"]
rnd = random.Random(11)

# ------------------------------------------------------------------ palette
P = {
    "grout": col("#1c1932"), "square": col("#524c80"), "square_alt": col("#433e6e"), "medal": col("#6c6196"),
    "slab": col("#403c66"), "slab_cool": col("#384270"), "cobble": col("#453f6a"), "cobble_warm": col("#584560"),
    "moss": col("#3c5a5a"), "plank": col("#6d4850"), "plank_dk": col("#55394a"), "gate_slab": col("#514a7c"),
    "kerb": col("#837cae"), "outer": col("#1a1830"),
    "stone": col("#6f6a8e"), "stone_dk": col("#4a4668"), "stone_lt": col("#9b95b8"),
    "plaster": col("#a48a8c"), "plaster2": col("#8f7f98"), "plaster3": col("#9c8578"),
    "timber": col("#4b2b33"), "timber_lt": col("#7a4a3c"), "timber_dk": col("#2f1c28"),
    "tile": col("#31486b"), "tile_rib": col("#44628a"), "tile2": col("#453a68"), "tile2_rib": col("#5d4f86"),
    "tile3": col("#73324a"), "tile3_rib": col("#874056"), "ridge": col("#8089ab"), "eave": col("#b3a7bd"),
    "red": col("#a8323a"), "red_dk": col("#6e1f30"), "red_lt": col("#c4484a"), "gold": col("#d39a3e"),
    "bronze": col("#a8742f"), "bronze_lt": col("#d8a54c"), "cream": col("#d9c8a8"), "indigo": col("#2e3170"),
    "plum": col("#6b3568"), "teal": col("#2d6b72"), "iron": col("#2b2940"),
    "win": col("#ffb259", 0.55), "win_dim": col("#e58a4a", 0.32),
    "lamp": col("#ffab45", 1.0), "lamp_red": col("#ff6a3c", 0.9), "lamp_cap": col("#2a1a26"),
    "water": col("#17305a"), "ripple": col("#27487a"), "pit": col("#141a33"),
    "lily": col("#2f6a55"), "petal": col("#d98bb4"),
    "hedge": col("#1f3a3c"), "hedge_lt": col("#2a4c48"), "wall": col("#5c5376"),
    "pale": col("#cfc6e6"),
    "in_floor": col("#1e1828"), "in_mat": col("#2e2a48"), "in_mat2": col("#29263f"), "in_wood": col("#3a2430"),
    "in_teal": col("#28474e"), "in_plum": col("#46264a"), "in_ochre": col("#5c4430"), "in_lamp": col("#d98a48", 0.4),
}


def rrect_inside(x, z, grow=0.0):
    """Signed distance outside the rounded bounds (negative inside)."""
    hx, hz = BX1 + grow, BZ1 + grow
    r = CR + grow
    qx, qz = abs(x) - (hx - r), abs(z) - (hz - r)
    return math.hypot(max(qx, 0), max(qz, 0)) + min(max(qx, qz), 0) - r


def clamp_bounds(x, z, inset=0.0):
    r = CR - inset
    cx, cz = BX1 - CR, BZ1 - CR
    x = min(max(x, -BX1 + inset), BX1 - inset)
    z = min(max(z, -BZ1 + inset), BZ1 - inset)
    dx, dz = abs(x) - cx, abs(z) - cz
    if dx > 0 and dz > 0:
        d = math.hypot(dx, dz)
        if d > r:
            x = math.copysign(cx + dx * r / d, x)
            z = math.copysign(cz + dz * r / d, z)
    return x, z


def rrect_points(grow, n_corner=8, step=2.0):
    """Outline of the bounds grown by `grow`, as (x, z, nx, nz)."""
    r = CR + grow
    cx, cz = BX1 - CR, BZ1 - CR
    pts = []

    def line(a, b, nx, nz):
        L = math.dist(a, b)
        k = max(1, int(L / step))
        for i in range(k):
            t = i / k
            pts.append((a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, nx, nz))

    def arc(ccx, ccz, a0):
        for i in range(n_corner):
            a = a0 + math.pi / 2 * i / n_corner
            pts.append((ccx + r * math.cos(a), ccz + r * math.sin(a), math.cos(a), math.sin(a)))

    line((-cx, -cz - r), (cx, -cz - r), 0, -1)
    arc(cx, -cz, -math.pi / 2)
    line((cx + r, -cz), (cx + r, cz), 1, 0)
    arc(cx, cz, 0)
    line((cx, cz + r), (-cx, cz + r), 0, 1)
    arc(-cx, cz, math.pi / 2)
    line((-cx - r, cz), (-cx - r, -cz), -1, 0)
    arc(-cx, -cz, math.pi)
    return pts


# ------------------------------------------------------------------ ground
KERB = 0.18


def obstacles():
    """Rects the paving keeps clear of (grown by the kerb)."""
    for b in A["blocks"]:
        g = KERB if b["kind"] != "pond" else KERB
        yield (b["min"][0] - g, b["max"][0] + g, b["min"][1] - g, b["max"][1] + g)


def near_block(x0, x1, z0, z1, d=0.75):
    for b in A["blocks"] + A["barriers"]:
        if x0 < b["max"][0] + d and x1 > b["min"][0] - d and z0 < b["max"][1] + d and z1 > b["min"][1] - d:
            return True
    return False


def rect_stone(x0, x1, z0, z1, color, gap=0.022, mat="stone"):
    near = near_block(x0, x1, z0, z1)
    nu = max(1, int((x1 - x0) / 0.3 + 0.5)) if near else 1
    nv = max(1, int((z1 - z0) / 0.3 + 0.5)) if near else 1
    corner = max(abs(x0), abs(x1)) > BX1 - CR and max(abs(z0), abs(z1)) > BZ1 - CR
    if corner:
        nu, nv = max(nu, 4), max(nv, 4)
    add("static_ground", *H.patch(lambda u, v: (x0 + (x1 - x0) * u, z0 + (z1 - z0) * v), nu, nv,
                                   color, gap / (x1 - x0), gap / (z1 - z0), clamp=clamp_bounds), mat=mat)


def courses(x0, x1, z0, z1, sx, sz, color, vary=0.06, cuts=(), gap=0.018):
    """Staggered stones in rows running along x."""
    rows = max(1, round((z1 - z0) / sz))
    dz = (z1 - z0) / rows
    for j in range(rows):
        za, zb = z0 + j * dz, z0 + (j + 1) * dz
        x = x0 - rnd.random() * sx
        while x < x1:
            w = sx * rnd.uniform(0.82, 1.18)
            xa, xb = max(x, x0), min(x + w, x1)
            x += w
            if xb - xa < 0.12:
                continue
            c = color((xa + xb) / 2, (za + zb) / 2) if callable(color) else shade(color, 1 + rnd.uniform(-vary, vary))
            rs = [(xa, xb, za, zb)]
            for cut in cuts:
                rs = H.rect_sub(rs, cut)
            for r in rs:
                if rrect_inside((r[0] + r[1]) / 2, (r[2] + r[3]) / 2) < 0.6:
                    rect_stone(*r, c, gap=gap)


def lantern_square():
    """Broad flags inside a border course, with the painted crane over them."""
    e = 7.0
    edge = 0.86
    stones = []

    def lay(x0, x1, z0, z1, base, vary):
        mx, mz = (x0 + x1) / 2, (z0 + z1) / 2
        t = 1 + rnd.uniform(-vary, vary) + 0.09 * Q.trodden(mx, mz) - 0.10 * max(0.0, (max(abs(mx), abs(mz)) - 5.6) / 1.4)
        c = shade(base, t)
        rect_stone(x0, x1, z0, z1, c, gap=0.02)
        stones.append((x0, x1, z0, z1, c))

    inner = e - edge
    rows = 11
    dz = 2 * inner / rows
    for j in range(rows):
        x = -inner - (0.0 if j % 2 else 0.8)
        while x < inner - 0.01:
            w = 1.6 + rnd.uniform(-0.22, 0.22)
            x1 = x + w
            if inner - x1 < 0.5:
                x1 = inner
            lay(max(x, -inner), min(x1, inner), -inner + j * dz, -inner + (j + 1) * dz, Q.STONE, 0.05)
            x = x1
    n = 10
    for i in range(n):
        a, b = -e + (2 * e) * i / n, -e + (2 * e) * (i + 1) / n
        lay(a, b, -e + 0.14, -inner, Q.BORDER, 0.04)
        lay(a, b, inner, e - 0.14, Q.BORDER, 0.04)
        a, b = -inner + 2 * inner * i / n, -inner + 2 * inner * (i + 1) / n
        lay(-e + 0.14, -inner, a, b, Q.BORDER, 0.04)
        lay(inner, e - 0.14, a, b, Q.BORDER, 0.04)
    add("static_ground", Q.paint(stones, Q.crane(), scale=0.9, dx=-0.25, dy=-0.05))
    Q.litter()


DOORS = [(s["pos"][0], s["pos"][1]) for s in A["spawns"]]


def wear(x, z):
    """Brightness of a stone: polished where people come through, grimy along walls, with slow drifts between."""
    t = 0.93 + 0.14 * Q.noise(x, z, 3.1, 8)
    for dx, dz in DOORS:
        t += 0.17 * math.exp(-((x - dx) ** 2 + (z - dz) ** 2) / 5.0)
    d = 9.0
    for b in A["blocks"]:
        if b["kind"] != "pond":
            d = min(d, math.hypot(max(b["min"][0] - x, x - b["max"][0], 0), max(b["min"][1] - z, z - b["max"][1], 0)))
    t -= 0.17 * max(0.0, 1 - d / 0.8)
    return t - 0.12 * max(0.0, 1 + rrect_inside(x, z) / 1.2)


def lane_stone(x, z):
    """Market Lane: small warm cobbles, trodden pale along the middle, damp and mossy at the walls."""
    c = mix(P["cobble"], P["cobble_warm"], Q.noise(x, z, 1.4, 2))
    if abs(z) > 1.2 and Q.noise(x, z, 0.9, 6) > 0.62:
        c = mix(c, P["moss"], 0.45)
    return shade(c, 0.86 + 0.24 * math.exp(-(z / 1.0) ** 2) + rnd.uniform(-0.09, 0.09))


def plank(x0, x1, z0, z1):
    """A bridge board: timber browns, scuffed along the middle, with a pair of nails at each end."""
    mz = (z0 + z1) / 2
    c = mix(P["plank"], P["plank_dk"], rnd.random() * 0.8)
    c = shade(c, 0.9 + 0.22 * math.exp(-(mz / 1.1) ** 2) + rnd.uniform(-0.05, 0.05))
    rect_stone(x0, x1, z0, z1, c, gap=0.022, mat="wood")
    for x in (x0 + 0.12, x1 - 0.12):
        for z in (z0 + 0.14, z1 - 0.14):
            Q.flat("static_ground", [(x - 0.025, z - 0.025), (x + 0.025, z - 0.025), (x + 0.025, z + 0.025), (x - 0.025, z + 0.025)],
                   -0.002, P["timber_dk"], mat="wood")


def ground():
    # grout bed under everything walkable, leaving the ponds open
    ponds = [b for b in A["blocks"] if b["kind"] == "pond"]
    xs = sorted({BX0, BX1, -BX1 + CR, BX1 - CR} | {p[k][0] for p in ponds for k in ("min", "max")})
    zs = sorted({BZ0, BZ1, -BZ1 + CR, BZ1 - CR} | {p[k][1] for p in ponds for k in ("min", "max")})
    for i in range(len(xs) - 1):
        for j in range(len(zs) - 1):
            x0, x1, z0, z1 = xs[i], xs[i + 1], zs[j], zs[j + 1]
            mx, mz = (x0 + x1) / 2, (z0 + z1) / 2
            if any(p["min"][0] < mx < p["max"][0] and p["min"][1] < mz < p["max"][1] for p in ponds):
                continue
            n = 6 if abs(mx) > BX1 - CR and abs(mz) > BZ1 - CR else 1
            add("static_ground", *H.patch(lambda u, v: (x0 + (x1 - x0) * u, z0 + (z1 - z0) * v), n, n,
                                           P["grout"], 0, 0, clamp=clamp_bounds, top=-0.036, low=-0.04))

    cuts = list(obstacles())
    sq = (-7, 7, -7, 7)
    lane = (-19, -7, -2.2, 2.2)
    bridge = (7, 19, -2.2, 2.2)
    gate = (-2.5, 2.5, -12, -7)

    lantern_square()

    # market lane: narrow cobble strips along the lane
    courses(*lane, 0.62, 0.44, lane_stone, 0.0, gap=0.02, cuts=cuts)
    # drum bridge: long planks
    rows = 8
    for j in range(rows):
        z0, z1 = -2.2 + j * 4.4 / rows, -2.2 + (j + 1) * 4.4 / rows
        x = 7.0
        L = [3.6, 2.4, 3.0][j % 3]
        while x < 19:
            xb = min(x + L, 19)
            plank(x, xb, z0, z1)
            x, L = xb, rnd.uniform(3.0, 4.2)
    # bell gate: broad transverse bands leading through
    z = -12.0
    i = 0
    while z < -7.01:
        for xa, xb in ((-2.5 + KERB, -1.2), (-1.2, 1.2), (1.2, 2.5 - KERB)):
            c = P["kerb"] if (xa == -1.2 and i % 3 == 0) else P["gate_slab"]
            c = mix(P["gate_slab"], c, 0.38)
            zb = min(z + 0.71, -7.0)
            rect_stone(xa, xb, z, zb, shade(c, wear((xa + xb) / 2, (z + zb) / 2) + rnd.uniform(-0.03, 0.03)))
        z += 0.714
        i += 1

    # outer promenade and side courts: big slabs, laid across the way people walk, inside a course of small setts
    near = [sq, lane, bridge, gate] + cuts
    rows = 28
    dz = (BZ1 - BZ0) / rows
    for j in range(rows):
        za, zb = BZ0 + j * dz, BZ0 + (j + 1) * dz
        x = BX0 - rnd.random() * 1.8
        while x < BX1:
            w = rnd.uniform(1.6, 2.4)
            cell = (max(x, BX0), min(x + w, BX1), za, zb)
            x += w
            tone = rnd.uniform(-0.05, 0.05)
            base = mix(P["slab"], P["slab_cool"], rnd.random())
            rs = [cell] if cell[1] - cell[0] > 0.1 else []
            for cut in near:
                rs = H.rect_sub(rs, cut)
            for r in rs:
                mx, mz = (r[0] + r[1]) / 2, (r[2] + r[3]) / 2
                if rrect_inside(mx, mz) < 0.8:
                    rect_stone(*r, shade(base, wear(mx, mz) + tone))

    kerbs()


def kerb_line(x0, x1, z0, z1, color=None):
    """A run of kerb stones filling a thin rectangle."""
    color = color or P["kerb"]
    along_x = (x1 - x0) >= (z1 - z0)
    L = (x1 - x0) if along_x else (z1 - z0)
    n = max(1, round(L / 0.9))
    for i in range(n):
        a, b = i / n, (i + 1) / n
        if along_x:
            r = (x0 + L * a, x0 + L * b, z0, z1)
        else:
            r = (x0, x1, z0 + L * a, z0 + L * b)
        sub = max(1, round(L / n / 0.3))
        mx, mz = (r[0] + r[1]) / 2, (r[2] + r[3]) / 2
        worn = 0.84 + 0.26 * Q.noise(mx, mz, 1.6, 9) - (0.14 if Q._hash(int(mx * 7), int(mz * 7), 3) > 0.86 else 0.0)
        add("static_kerbs", *H.patch(lambda u, v, r=r: (r[0] + (r[1] - r[0]) * u, r[2] + (r[3] - r[2]) * v),
                                      sub if along_x else 1, 1 if along_x else sub,
                                      shade(color, worn + rnd.uniform(-0.04, 0.04)),
                                      0.012 / (r[1] - r[0]), 0.012 / (r[3] - r[2]),
                                      clamp=clamp_bounds, top=0.006))


def kerbs():
    rects = [(b["min"][0], b["max"][0], b["min"][1], b["max"][1]) for b in A["blocks"] + A["barriers"]]
    for x0, x1, z0, z1 in rects:
        k = KERB
        sides = [(x0 - k, x1 + k, z0 - k, z0), (x0 - k, x1 + k, z1, z1 + k),
                 (x0 - k, x0, z0, z1), (x1, x1 + k, z0, z1)]
        for s in sides:
            rs = [s]
            for o in rects:
                rs = H.rect_sub(rs, o)
            for r in rs:
                kerb_line(*r)
    # square edge, a quiet inlay
    for s in ((-7.0, 7.0, -7.0, -6.86), (-7.0, 7.0, 6.86, 7.0), (-7.0, -6.86, -6.86, 6.86), (6.86, 7.0, -6.86, 6.86)):
        kerb_line(*s, color=mix(P["square"], P["kerb"], 0.55))
    for p in A["posts"]:
        px, pz = p["pos"]
        add("static_kerbs", cyl(px, pz, -0.03, 0.008, p["radius"] + 0.12, seg=14, color=P["kerb"],
                                grad=False, occlude=False))
    # the bounds themselves
    outer = rrect_points(0.0, 10, 1.0)
    inner = rrect_points(-0.24, 10, 1.0)
    n = len(outer)
    for i in range(n):
        j = (i + 1) % n
        a, b, c, d = inner[i], outer[i], outer[j], inner[j]
        if len(inner) != n:
            break

        def f(u, v, a=a, b=b, c=c, d=d):
            x = (a[0] * (1 - u) + d[0] * u) * (1 - v) + (b[0] * (1 - u) + c[0] * u) * v
            z = (a[1] * (1 - u) + d[1] * u) * (1 - v) + (b[1] * (1 - u) + c[1] * u) * v
            return x, z

        add("static_kerbs", *H.patch(f, 1, 1, shade(P["kerb"], 0.92), 0.008, 0.02, top=0.006))


# ------------------------------------------------------------------ building kit
def stud(x, h, z, r, color):
    """A round tile end for eight triangles."""
    v = [(x + r, h, z), (x - r, h, z), (x, h + r, z), (x, h - r, z), (x, h, z + r), (x, h, z - r)]
    f = [[0, 2, 4], [2, 1, 4], [1, 3, 4], [3, 0, 4], [2, 0, 5], [1, 2, 5], [3, 1, 5], [0, 3, 5]]
    return H.Geo(v, f, color).set(ao=0.0, sharp=90)


def rib_strip(pts, across_x, w, color):
    """A tile rib without the faces nobody sees: top and two flanks."""
    ax = H.Vector((1, 0, 0)) if across_x else H.Vector((0, 0, 1))
    up = H.Vector((0, 1, 0))
    verts = []
    for p in pts:
        p = H.Vector(p)
        verts += [p - ax * (w / 2) - up * 0.05, p - ax * (w * 0.3) + up * 0.05,
                  p + ax * (w * 0.3) + up * 0.05, p + ax * (w / 2) - up * 0.05]
    faces = []
    for i in range(len(pts) - 1):
        for k, out in ((0, -ax), (1, up), (2, ax)):
            f = [i * 4 + k, i * 4 + k + 1, i * 4 + 4 + k + 1, i * 4 + 4 + k]
            n = (verts[f[1]] - verts[f[0]]).cross(verts[f[3]] - verts[f[0]])
            faces.append(f if n.dot(out) > 0 else f[::-1])
    return H.Geo(verts, faces, color).set(ao=0.3, sharp=30)


def side_frame(r, side):
    """A facade of rect r=(x0,x1,z0,z1): returns at(t, depth) -> (x, z), length, outward normal.
    t runs along the wall, depth is metres inward from the footprint edge."""
    x0, x1, z0, z1 = r
    if side == "s":
        return (lambda t, d: (x0 + t, z1 - d)), x1 - x0, (0, 1)
    if side == "n":
        return (lambda t, d: (x1 - t, z0 + d)), x1 - x0, (0, -1)
    if side == "e":
        return (lambda t, d: (x1 - d, z1 - t)), z1 - z0, (1, 0)
    return (lambda t, d: (x0 + d, z0 + t)), z1 - z0, (-1, 0)


def fbox(at, t0, t1, d0, d1, h0, h1, color, bevel=0.0, **kw):
    """Box in facade coordinates: d0 < d1 are depths inward (negative sticks out)."""
    ax, az = at(t0, d0)
    bx, bz = at(t1, d1)
    return box(min(ax, bx), max(ax, bx), h0, h1, min(az, bz), max(az, bz), color, bevel=bevel, **kw)


def roof(name, r, h_eave, h_ridge, tile, rib, over=0.18, ribs=0.48, finial=True):
    """A curved hip roof with tile ribs, eave board and ridge."""
    x0, x1, z0, z1 = r[0] - over, r[1] + over, r[2] - over, r[3] + over
    w, d = x1 - x0, z1 - z0
    half = min(w, d) / 2
    along_x = w >= d
    cx, cz = (x0 + x1) / 2, (z0 + z1) / 2
    rl = max(abs(w - d) / 2, 0.25) if abs(w - d) > 0.5 else 0.25

    def ring(t):
        """Rect at fraction t of the way from eave to ridge, with its height."""
        if along_x:
            hx = w / 2 + (rl - w / 2) * t
            hz = d / 2 * (1 - t) + 0.06 * t
        else:
            hz = d / 2 + (rl - d / 2) * t
            hx = w / 2 * (1 - t) + 0.06 * t
        h = h_eave + (h_ridge - h_eave) * (0.65 * t + 0.35 * t * t)
        return hx, hz, h

    ts = [0.0, 0.3, 0.65, 1.0]
    verts, faces = [], []
    for i, t in enumerate(ts):
        hx, hz, h = ring(t)
        lift = 0.0
        verts += [(cx - hx, h + lift, cz - hz), (cx - hx, h + lift, cz + hz),
                  (cx + hx, h + lift, cz + hz), (cx + hx, h + lift, cz - hz)]
    for i in range(3):
        a, b = i * 4, (i + 1) * 4
        for k in range(4):
            faces.append([a + k, a + (k + 1) % 4, b + (k + 1) % 4, b + k])
    faces.append([0, 1, 2, 3])
    faces.append([12, 13, 14, 15])
    g = solid(verts, faces, tile)
    add(name, g, ao=0.4)
    # ribs climbing each slope
    for side in range(4):
        hx0, hz0, _ = ring(0)
        length = 2 * (hx0 if side in (1, 3) else hz0)
        n = max(2, int(length / ribs))
        for i in range(n):
            s = (i + 0.5) / n * 2 - 1
            pos = s * (length / 2)
            pts = []
            for t in ts:
                hx, hz, h = ring(t)
                if side in (1, 3):  # south / north slopes run along x
                    if abs(pos) > hx + 1e-3:
                        break
                    z = cz + (hz if side == 1 else -hz)
                    pts.append((cx + pos, h + 0.045, z))
                else:
                    if abs(pos) > hz + 1e-3:
                        break
                    x = cx + (hx if side == 2 else -hx)
                    pts.append((x, h + 0.045, cz + pos))
            # finish exactly on the hip line
            if 0 < len(pts) < len(ts):
                k = len(pts)
                ha, hb = ring(ts[k - 1]), ring(ts[k])
                idx = 0 if side in (1, 3) else 1
                if ha[idx] - hb[idx] > 1e-5:
                    u = (ha[idx] - abs(pos)) / (ha[idx] - hb[idx])
                    t = ts[k - 1] + (ts[k] - ts[k - 1]) * u
                    hx, hz, h = ring(t)
                    if side in (1, 3):
                        pts.append((cx + pos, h + 0.045, cz + (hz if side == 1 else -hz)))
                    else:
                        pts.append((cx + (hx if side == 2 else -hx), h + 0.045, cz + pos))
            if len(pts) > 1:
                add(name, rib_strip(pts, side in (1, 3), 0.15, rib))
            if pts:  # round tile ends at the eave
                add(name, stud(pts[0][0], pts[0][1] - 0.01, pts[0][2], 0.1, P["ridge"]))
    # hips
    for sx, sz in ((-1, -1), (-1, 1), (1, 1), (1, -1)):
        pts = []
        for t in ts:
            hx, hz, h = ring(t)
            pts.append((cx + sx * hx, h + 0.09, cz + sz * hz))
        for a, b in zip(pts, pts[1:]):
            add(name, beam(a, b, 0.2, 0.14, P["ridge"]))
        e = pts[0]
        add(name, beam(e, (e[0] + sx * 0.02, e[1] + 0.2, e[2] + sz * 0.02), 0.13, 0.13, P["ridge"]))
    # eave board
    for s in ("n", "s", "e", "w"):
        at, L, _ = side_frame((x0, x1, z0, z1), s)
        add(name, fbox(at, 0, L, -0.01, 0.09, h_eave - 0.09, h_eave + 0.02, P["eave"]))
    # ridge
    hx, hz, h = ring(1.0)
    if along_x:
        add(name, box(cx - hx - 0.1, cx + hx + 0.1, h - 0.06, h + 0.2, cz - 0.13, cz + 0.13, P["ridge"], bevel=0.05))
        ends = [(cx - hx - 0.1, cz), (cx + hx + 0.1, cz)]
    else:
        add(name, box(cx - 0.13, cx + 0.13, h - 0.06, h + 0.2, cz - hz - 0.1, cz + hz + 0.1, P["ridge"], bevel=0.05))
        ends = [(cx, cz - hz - 0.1), (cx, cz + hz + 0.1)]
    if finial:
        for ex, ez in ends:
            add(name, lathe(ex, ez, [(0.16, h + 0.1), (0.2, h + 0.3), (0.07, h + 0.46), (0.015, h + 0.56)],
                            seg=8, color=P["gold"]))


def lattice(name, at, t0, t1, d, h0, h1, lit=True, nx=3, nz=2, frame=None):
    """A paper window: glowing pane, dark frame and glazing bars, standing just proud of the wall at depth d."""
    frame = frame or P["timber_dk"]
    add(name, fbox(at, t0, t1, d - 0.03, d + 0.05, h0, h1, P["win"] if lit else P["win_dim"], ao=0.0, occlude=False))
    for a, b, c, e in ((t0 - 0.06, t1 + 0.06, h0 - 0.07, h0), (t0 - 0.06, t1 + 0.06, h1, h1 + 0.07),
                       (t0 - 0.06, t0, h0, h1), (t1, t1 + 0.06, h0, h1)):
        add(name, fbox(at, a, b, d - 0.07, d + 0.02, c, e, frame))
    for i in range(1, nx):
        t = t0 + (t1 - t0) * i / nx
        add(name, fbox(at, t - 0.018, t + 0.018, d - 0.05, d, h0, h1, frame, ao=0.0))
    for j in range(1, nz):
        h = h0 + (h1 - h0) * j / nz
        add(name, fbox(at, t0, t1, d - 0.05, d, h - 0.018, h + 0.018, frame, ao=0.0))


def noren(name, at, t0, t1, d, h_top, color, mark=True):
    """Split curtain hung on a rod, with a scalloped hem and a round crest."""
    add(name, fbox(at, t0 - 0.08, t1 + 0.08, d - 0.03, d + 0.03, h_top, h_top + 0.05, P["timber_dk"]))
    n = max(2, round((t1 - t0) / 0.45))
    w = (t1 - t0) / n
    for i in range(n):
        a, b = t0 + i * w + 0.02, t0 + (i + 1) * w - 0.02
        drop = 0.66 + 0.04 * (i % 2)
        add(name, fbox(at, a, b, d - 0.015, d + 0.015, h_top - drop, h_top, shade(color, 1.0 - 0.1 * (i % 2)),
                       ao=0.2))
        add(name, fbox(at, a, b, d - 0.022, d + 0.015, h_top - drop, h_top - drop + 0.08, P["cream"], ao=0.0))
    if mark:
        mx, mz = at((t0 + t1) / 2, d - 0.03)
        _, _, nrm = side_frame((0, 1, 0, 1), "s")
        add(name, ball(mx, h_top - 0.3, mz, 0.15 if at(1, 0)[0] != at(0, 0)[0] else 0.03, 0.15,
                       0.15 if at(1, 0)[1] != at(0, 0)[1] else 0.03, P["cream"], seg=10, rings=5, ao=0.0))


def goods(name, at, t0, t1, d_out):
    """A trestle of wares against the wall, kept inside the footprint."""
    add(name, fbox(at, t0, t1, d_out, d_out + 0.34, 0.46, 0.56, P["timber_lt"], bevel=0.015))
    for t in (t0 + 0.08, t1 - 0.14):
        add(name, fbox(at, t, t + 0.06, d_out + 0.04, d_out + 0.3, 0.0, 0.46, P["timber"]))
    t = t0 + 0.22
    while t < t1 - 0.15:
        k = rnd.randrange(3)
        x, z = at(t, d_out + 0.17)
        if k == 0:  # basket of fruit
            add(name, cyl(x, z, 0.56, 0.68, 0.13, 0.17, seg=8, color=P["timber_lt"]))
            fruit = rnd.choice([col("#e0772f"), col("#c94a52"), col("#d9b44a")])
            for dx, dz in ((-0.06, -0.04), (0.06, -0.03), (0.0, 0.06), (0.0, 0.0)):
                add(name, stud(x + dx, 0.71 + (0.04 if dx == dz == 0 else 0), z + dz, 0.075, fruit))
        elif k == 1:  # jars
            c = rnd.choice([P["teal"], P["plum"], P["indigo"], P["cream"]])
            add(name, lathe(x, z, [(0.08, 0.56), (0.13, 0.68), (0.1, 0.8), (0.05, 0.84), (0.07, 0.88)], seg=8, color=c))
        else:  # stacked boxes
            c = rnd.choice([P["red"], P["gold"], P["cream"]])
            add(name, box(x - 0.13, x + 0.13, 0.56, 0.7, z - 0.11, z + 0.11, c, bevel=0.012))
            add(name, box(x - 0.09, x + 0.09, 0.7, 0.8, z - 0.08, z + 0.08, shade(c, 0.8), bevel=0.012))
        t += 0.42


def awning(name, at, t0, t1, c1, c2, h=2.28, wall=0.3, out=-0.27):
    """Striped sloping cloth with a scalloped valance; reaches at most `-out` beyond the footprint."""
    n = max(3, round((t1 - t0) / 0.4))
    w = (t1 - t0) / n
    for i in range(n):
        a, b = t0 + i * w, t0 + (i + 1) * w
        c = c1 if i % 2 == 0 else c2
        pts = []
        for t in (a, b):
            for d, hh in ((wall, h + 0.34), (out, h - 0.04), (out, h - 0.1), (wall, h + 0.28)):
                x, z = at(t, d)
                pts.append((x, hh, z))
        f = [[0, 1, 2, 3], [7, 6, 5, 4], [0, 4, 5, 1], [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0]]
        add(name, solid(pts, f, c, ao=0.3))
        pts = []
        for d in (out, out + 0.03):
            for t, hh in ((a, h - 0.08), (b, h - 0.08), (b, h - 0.25), ((a + b) / 2, h - 0.36), (a, h - 0.25)):
                x, z = at(t, d)
                pts.append((x, hh, z))
        f = [[0, 1, 2, 3, 4], [9, 8, 7, 6, 5]]
        f += [[i2, i2 + 5, (i2 + 1) % 5 + 5, (i2 + 1) % 5] for i2 in range(5)]
        add(name, solid(pts, f, shade(c, 0.9), ao=0.0))


def interior(x0, x1, z0, z1):
    """Seen from above once the roof has faded: quiet, darker than any paving."""
    st = "static_walls"

    def put(a, b, h0, h1, c, d, color):
        add(st, box(a, b, h0, h1, c, d, color, ao=0.0, grad=False))

    put(x0, x1, 0.28, 0.32, z0, z1, P["in_floor"])
    w, d = x1 - x0, z1 - z0
    along_x = w >= d
    nx, nz = max(1, round(w / (2.6 if along_x else 1.6))), max(1, round(d / (1.6 if along_x else 2.6)))
    for i in range(nx):
        for j in range(nz):
            put(x0 + w * i / nx + 0.03, x0 + w * (i + 1) / nx - 0.03, 0.31, 0.34,
                z0 + d * j / nz + 0.03, z0 + d * (j + 1) / nz - 0.03, P["in_mat"] if (i + j) % 2 else P["in_mat2"])
    # shelves of wares along two walls
    for a, b, c, e in ((x0, x1, z0, z0 + 0.32), (x0, x0 + 0.32, z0 + 0.32, z1)):
        put(a, b, 0.34, 0.8, c, e, P["in_wood"])
        L = max(b - a, e - c)
        for i in range(int(L / 0.9)):
            t = 0.45 + i * 0.9
            x, z = (a + t, (c + e) / 2) if b - a > e - c else ((a + b) / 2, c + t)
            jar = [P["in_teal"], P["in_plum"], P["in_ochre"]][(i + int(abs(x))) % 3]
            add(st, cyl(x, z, 0.8, 0.98, 0.14, 0.08, seg=5, color=jar, ao=0.0, grad=False))
    # a low table with cushions and a lit lamp
    spots = [(0.5, 0.55)] if max(w, d) < 6 else [(0.3, 0.55), (0.7, 0.5)]
    for fx, fz in spots:
        cx, cz = x0 + w * fx, z0 + d * fz
        put(cx - 0.45, cx + 0.45, 0.5, 0.58, cz - 0.32, cz + 0.32, P["in_wood"])
        put(cx - 0.3, cx + 0.3, 0.34, 0.5, cz - 0.2, cz + 0.2, P["timber_dk"])
        for dx, dz in ((-0.72, 0), (0.72, 0), (0, 0.6)):
            put(cx + dx - 0.2, cx + dx + 0.2, 0.34, 0.42, cz + dz - 0.2, cz + dz + 0.2, P["in_plum"])
        put(cx - 0.11, cx + 0.11, 0.58, 0.82, cz - 0.11, cz + 0.11, P["in_lamp"])
        put(cx - 0.13, cx + 0.13, 0.82, 0.86, cz - 0.13, cz + 0.13, P["timber_dk"])
    # tie beams
    n = max(1, int((w if along_x else d) / 2.2))
    for i in range(1, n + 1):
        t = i / (n + 1)
        if along_x:
            put(x0 + w * t - 0.07, x0 + w * t + 0.07, 1.38, 1.52, z0, z1, P["timber_dk"])
        else:
            put(x0, x1, 1.38, 1.52, z0 + d * t - 0.07, z0 + d * t + 0.07, P["timber_dk"])


def base_and_walls(bid, r, h_wall, plaster, inset=0.32):
    """Plinth on the exact footprint, corner posts, and walls split at 1.6 m into static and fade."""
    x0, x1, z0, z1 = r
    st, fd = "static_walls", "fade_" + bid
    add(st, box(x0, x1, 0.0, 0.2, z0, z1, P["stone_dk"], bevel=0.035))
    add(st, box(x0 + 0.08, x1 - 0.08, 0.19, 0.3, z0 + 0.08, z1 - 0.08, P["stone"], bevel=0.02))
    ix0, ix1, iz0, iz1 = x0 + inset, x1 - inset, z0 + inset, z1 - inset
    T = 0.2
    for wx0, wx1, wz0, wz1 in ((ix0, ix1, iz0, iz0 + T), (ix0, ix1, iz1 - T, iz1),
                               (ix0, ix0 + T, iz0 + T, iz1 - T), (ix1 - T, ix1, iz0 + T, iz1 - T)):
        add(st, box(wx0, wx1, 0.28, 1.52, wz0, wz1, plaster, ao=0.6))
        add(st, box(wx0 - 0.02, wx1 + 0.02, 1.52, 1.6, wz0 - 0.02, wz1 + 0.02, P["timber_dk"], ao=0.0))
    interior(ix0 + T, ix1 - T, iz0 + T, iz1 - T)
    add(fd, box(ix0, ix1, 1.6, h_wall, iz0, iz1, plaster, ao=0.5))
    for px in (x0 + 0.01, x1 - 0.19):
        for pz in (z0 + 0.01, z1 - 0.19):
            add(st, box(px, px + 0.18, 0.2, 1.6, pz, pz + 0.18, P["timber"], bevel=0.025))
            add(fd, box(px, px + 0.18, 1.6, h_wall, pz, pz + 0.18, P["timber"], bevel=0.025))
    for s in "nsew":
        at, L, _ = side_frame(r, s)
        # wainscot boards and timber framing on every facade
        add(st, fbox(at, inset, L - inset, inset - 0.05, inset + 0.02, 0.3, 0.72, P["timber_lt"]))
        add(st, fbox(at, inset, L - inset, inset - 0.08, inset + 0.02, 0.72, 0.8, P["timber_dk"]))
        add(fd, fbox(at, 0.1, L - 0.1, 0.02, inset + 0.02, h_wall - 0.16, h_wall, P["timber"]))
        add(fd, fbox(at, inset, L - inset, inset - 0.06, inset + 0.02, 2.0, 2.1, P["timber_dk"]))
        n = max(2, round((L - 2 * inset) / 1.5))
        for i in range(1, n):
            t = inset + (L - 2 * inset) * i / n
            add(st, fbox(at, t - 0.07, t + 0.07, inset - 0.1, inset + 0.02, 0.3, 1.6, P["timber"]))
            add(fd, fbox(at, t - 0.07, t + 0.07, inset - 0.1, inset + 0.02, 1.6, h_wall, P["timber"]))
    return n


def shop(bid, style):
    b = BLOCKS[bid]
    r = (b["min"][0], b["max"][0], b["min"][1], b["max"][1])
    h = b["height"]
    plaster, tile, rib, c1, curtain = style
    h_eave = max(h - 1.05, 2.35)
    fd = "fade_" + bid
    H.node(fd, ((r[0] + r[1]) / 2, 0, (r[2] + r[3]) / 2))
    base_and_walls(bid, r, h_eave + 0.04, plaster)
    inset = 0.32
    wide = (r[1] - r[0]) > (r[3] - r[2])
    fronts = ("s",) if wide else ("s", "e", "w")
    for s in "nsew":
        at, L, _ = side_frame(r, s)
        n = max(2, round((L - 2 * inset) / 1.5))
        bw = (L - 2 * inset) / n
        for i in range(n):
            if bid == "shop_nc" and s == "e" and i == 0:
                continue  # a great mask hangs here
            a, c = inset + i * bw + 0.17, inset + (i + 1) * bw - 0.17
            kind = (i + "nsew".index(s)) % 3
            lit = rnd.random() > 0.3
            if s in fronts and kind != 2:
                lattice("static_walls", at, a, c, inset, 0.9, 1.52, lit=True, nx=2, nz=1)
                noren("static_walls", at, a, c, 0.16, 1.55, curtain, mark=i % 2 == 0)
                goods("static_props", at, a, c, 0.0)
            else:
                lattice("static_walls", at, a, c, inset, 0.9, 1.52, lit=lit)
                if kind == 2 and s in fronts:
                    goods("static_props", at, a, c, 0.0)
        if s in fronts:
            start = 1.22 if bid == "shop_nc" and s == "s" else 0.2  # room for the noodle stall's post
            awning(fd, at, start, L - 0.2, c1, P["cream"], h=max(2.02, h_eave - 0.3))
        elif h_eave > 2.3:
            for i in range(n):
                a = inset + i * bw + 0.3
                lattice(fd, at, a, a + bw - 0.6, inset, 2.18, h_eave - 0.22, lit=i % 2 == 0, nx=2, nz=1)
    roof(fd, r, h_eave, max(h + 0.05, h_eave + 0.85), tile, rib)
    sign_at, L, _ = side_frame(r, "s")
    mid = L / 2
    lift = max(h_eave, 2.34)
    back = 0.3 if lift > h_eave else 0.0
    add(fd, fbox(sign_at, mid - 0.95, mid + 0.95, back - 0.22, back - 0.08, lift + 0.04, lift + 0.62, P["timber_dk"], bevel=0.04))
    add(fd, fbox(sign_at, mid - 0.83, mid + 0.83, back - 0.25, back - 0.11, lift + 0.12, lift + 0.54, P["cream"], bevel=0.02))
    def dot(t, hh, rx, rh, c, d=-0.255):
        x, z = sign_at(mid + t, back + d)
        add(fd, ball(x, lift + hh, z, rx, rh, 0.035, c, seg=10, rings=5, ao=0.0))

    hh = 0.33
    if bid == "shop_nw":  # rising sun
        dot(0, hh, 0.17, 0.17, P["red"])
        for t in (-0.52, 0.52):
            dot(t, hh, 0.22, 0.045, curtain)
    elif bid == "shop_nc":  # sweets on a skewer
        dot(0, hh, 0.62, 0.02, P["timber"])
        for t, c in ((-0.33, P["plum"]), (0.0, P["teal"]), (0.33, P["red"])):
            dot(t, hh, 0.15, 0.15, c, -0.262)
    elif bid == "shops_ne":  # little fish
        for t in (-0.36, 0.36):
            dot(t - 0.05, hh, 0.21, 0.12, curtain)
            dot(t + 0.19, hh, 0.07, 0.15, curtain)
            dot(t - 0.15, hh + 0.02, 0.03, 0.03, P["cream"], -0.262)
    else:  # flower
        for i in range(5):
            a = i * 1.2566
            dot(0.14 * math.cos(a), hh + 0.12 * math.sin(a), 0.1, 0.09, P["red"])
        dot(0, hh, 0.07, 0.07, P["gold"], -0.262)


def teahouse():
    b = BLOCKS["teahouse"]
    r = (b["min"][0], b["max"][0], b["min"][1], b["max"][1])
    x0, x1, z0, z1 = r
    fd = "fade_teahouse"
    H.node(fd, ((x0 + x1) / 2, 0, (z0 + z1) / 2))
    base_and_walls("teahouse", r, 2.12, P["plaster3"], inset=0.36)
    for s in "nsew":
        at, L, _ = side_frame(r, s)
        n = max(2, round((L - 0.72) / 1.5))
        bw = (L - 0.72) / n
        for i in range(n):
            a, c = 0.36 + i * bw + 0.16, 0.36 + (i + 1) * bw - 0.16
            masked = s == "e" and i == n - 1
            if not masked:
                lattice("static_walls", at, a, c, 0.36, 0.86, 1.55, lit=True, nx=4, nz=2)
            if s in "ne" and i % 2 == 0 and not masked:
                noren("static_walls", at, a, c, 0.18, 1.55, P["plum"])
            if s in "sw" and i % 2 == 1:
                goods("static_props", at, a, c, 0.02)
    # lower pent roof skirting the whole house
    ov, inn = 0.18, 2.6
    ho, hi = 2.1, 2.86
    O = [(x0 - ov, z0 - ov), (x0 - ov, z1 + ov), (x1 + ov, z1 + ov), (x1 + ov, z0 - ov)]
    I = [(x0 + inn, z0 + inn), (x0 + inn, z1 - inn), (x1 - inn, z1 - inn), (x1 - inn, z0 + inn)]
    v = [(x, ho, z) for x, z in O] + [(x, hi, z) for x, z in I]
    f = [[k, (k + 1) % 4, 4 + (k + 1) % 4, 4 + k] for k in range(4)]
    f += [[0, 1, 2, 3], [4, 5, 6, 7]]
    add(fd, solid(v, f, shade(P["tile3"], 0.62), ao=0.4))
    for k in range(4):
        a, bb = O[k], O[(k + 1) % 4]
        ia, ib = I[k], I[(k + 1) % 4]
        L = math.dist(a, bb)
        n = int(L / 0.44)
        for i in range(n):
            t = (i + 0.5) / n
            e = (a[0] + (bb[0] - a[0]) * t, a[1] + (bb[1] - a[1]) * t)
            # climb square to the eave, stopping at the mitre
            d = min(t * L, (1 - t) * L, ov + inn)
            u = d / (ov + inn)
            nx = (ia[0] - a[0], ia[1] - a[1])
            ex, ez = (bb[0] - a[0]) / L, (bb[1] - a[1]) / L
            along = nx[0] * ex + nx[1] * ez
            px, pz = nx[0] - ex * along, nx[1] - ez * along
            top = (e[0] + px * u, ho + (hi - ho) * u + 0.05, e[1] + pz * u)
            add(fd, rib_strip([(e[0], ho + 0.05, e[1]), top], abs(ex) > abs(ez), 0.16, shade(P["tile3_rib"], 0.72)))
            add(fd, stud(e[0], ho + 0.03, e[1], 0.1, P["gold"]))
        add(fd, beam((a[0], ho - 0.03, a[1]), (bb[0], ho - 0.03, bb[1]), 0.1, 0.12, P["eave"]))
        add(fd, beam((a[0], ho + 0.1, a[1]), (ia[0], hi + 0.1, ia[1]), 0.22, 0.15, P["ridge"]))
    # upper storey with balcony
    ux0, ux1, uz0, uz1 = x0 + 2.85, x1 - 2.85, z0 + 2.75, z1 - 2.75
    add(fd, box(ux0, ux1, 2.7, 4.05, uz0, uz1, P["plaster"], ao=0.5))
    add(fd, box(ux0 - 0.55, ux1 + 0.55, 2.78, 2.92, uz0 - 0.55, uz1 + 0.55, P["timber_lt"], bevel=0.03))
    up = (ux0, ux1, uz0, uz1)
    for s in "nsew":
        at, L, _ = side_frame(up, s)
        n = max(2, round(L / 1.45))
        bw = L / n
        for i in range(n):
            lattice(fd, at, i * bw + 0.17, (i + 1) * bw - 0.17, 0.0, 3.2, 3.82, lit=True, nx=3, nz=1)
        for i in range(n + 1):
            add(fd, fbox(at, i * bw - 0.07, i * bw + 0.07, -0.07, 0.07, 2.85, 4.05, P["red_dk"]))
        bal = (ux0 - 0.55, ux1 + 0.55, uz0 - 0.55, uz1 + 0.55)
        bat, BL, _ = side_frame(bal, s)
        add(fd, fbox(bat, 0, BL, 0.0, 0.07, 3.22, 3.3, P["red_lt"], bevel=0.02))
        m = int(BL / 0.55)
        for i in range(m + 1):
            t = min(i * BL / m, BL - 0.07)
            add(fd, fbox(bat, t, t + 0.07, 0.0, 0.07, 2.92, 3.22, P["red"]))
    roof(fd, up, 4.03, 5.3, P["tile3"], P["tile3_rib"], over=0.3)
    # red paper lanterns strung under the upper eaves
    for s in "nsew":
        at, L, _ = side_frame(up, s)
        for i in range(int(L / 1.2) + 1):
            x, z = at(0.2 + i * 1.2, -0.42)
            add(fd, cyl(x, z, 3.8, 3.92, 0.05, seg=6, color=P["lamp_cap"]))
            add(fd, ball(x, 3.66, z, 0.13, 0.16, 0.13, P["lamp_red"], seg=8, rings=5, grad=False))
    # shop sign over the north face, towards the lane
    add(fd, box(-14.2, -11.8, 2.2, 2.62, z0 - 0.02, z0 + 0.12, P["red_lt"], bevel=0.04))
    add(fd, box(-14.08, -11.92, 2.27, 2.55, z0 - 0.06, z0 + 0.1, P["gold"], bevel=0.03))
    for i in range(3):
        add(fd, ball(-13.6 + i * 0.6, 2.41, z0 - 0.07, 0.11, 0.11, 0.04, P["red_dk"], seg=10, rings=5, ao=0.0))


def gatehouse(bid, mirror):
    b = BLOCKS[bid]
    r = (b["min"][0], b["max"][0], b["min"][1], b["max"][1])
    x0, x1, z0, z1 = r
    fd = "fade_" + bid
    H.node(fd, ((x0 + x1) / 2, 0, (z0 + z1) / 2))
    base_and_walls(bid, r, 2.3, P["plaster2"])
    for s in "nsew":
        at, L, _ = side_frame(r, s)
        inner = (s == "e" and mirror < 0) or (s == "w" and mirror > 0)
        n = max(2, round((L - 0.64) / 1.5))
        bw = (L - 0.64) / n
        for i in range(n):
            a, c = 0.32 + i * bw + 0.17, 0.32 + (i + 1) * bw - 0.17
            if inner:  # guardian alcoves with emblem boards facing the passage
                add("static_walls", fbox(at, a, c, 0.24, 0.36, 0.82, 1.55, P["red_dk"]))
                x, z = at((a + c) / 2, 0.22)
                add("static_walls", ball(x, 1.18, z, 0.04, 0.26, 0.26, P["gold"], seg=12, rings=6))
                add("static_walls", ball(x - 0.02 * mirror, 1.18, z, 0.05, 0.15, 0.15, P["red"], seg=10, rings=5))
            else:
                bell = s == "s" and i == (n - 1 if mirror < 0 else 0)
                if not bell:
                    lattice("static_walls", at, a, c, 0.32, 0.9, 1.52, lit=(i + (s in "ns")) % 2 == 0, nx=3, nz=2)
                if s == "s" and not bell:
                    noren("static_walls", at, a, c, 0.14, 1.55, P["indigo"])
    roof(fd, r, 2.32, 3.45, P["tile2"], P["tile2_rib"])


def bell_gate():
    fd = "fade_bell_gate"
    H.node(fd, (0, 0, -9.5))
    z = -9.5
    # great columns, standing on the gatehouses' inner corners, clear of the passage
    for sx in (-1, 1):
        x = sx * 2.92
        add(fd, cyl(x, z, 2.3, 5.05, 0.27, 0.23, seg=14, color=P["red"]))
        add(fd, cyl(x, z, 2.3, 3.55, 0.34, 0.3, seg=14, color=P["timber_dk"]))
        add(fd, cyl(x, z, 3.55, 3.66, 0.34, seg=14, color=P["gold"]))
        # brace brackets under the lintel
        add(fd, beam((x, 4.05, z), (x - sx * 0.8, 4.75, z), 0.16, 0.14, P["red_dk"]))
    add(fd, box(-3.45, 3.45, 4.66, 4.9, z - 0.13, z + 0.13, P["red"], bevel=0.04))
    add(fd, box(-0.3, 0.3, 4.9, 5.32, z - 0.09, z + 0.09, P["timber_dk"], bevel=0.04))
    add(fd, ball(0, 5.1, z + 0.1, 0.19, 0.19, 0.04, P["gold"], seg=12, rings=6))
    # kasagi: a sweeping lintel with a slim tile cap so the bell stays visible from above
    N = 14
    pts = []
    for i in range(N + 1):
        x = -4.15 + 8.3 * i / N
        pts.append((x, 5.36 + 0.42 * (abs(x) / 4.15) ** 3, z))
    for i, (a, b) in enumerate(zip(pts, pts[1:])):
        add(fd, beam(a, b, 0.3, 0.22, P["red"]))
        add(fd, beam((a[0], a[1] + 0.17, z), (b[0], b[1] + 0.17, z), 0.62, 0.13, P["tile"]))
        add(fd, beam((a[0], a[1] + 0.27, z), (b[0], b[1] + 0.27, z), 0.18, 0.1, P["ridge"]))
        mx = (a[0] + b[0]) / 2
        my = (a[1] + b[1]) / 2 + 0.25
        for dz in (-0.2, 0.2):
            add(fd, box(mx - 0.07, mx + 0.07, my - 0.04, my + 0.02, z + dz - 0.13, z + dz + 0.13, P["tile_rib"]))
    for e in (pts[0], pts[-1]):
        add(fd, ball(e[0], e[1] + 0.3, z, 0.2, 0.2, 0.2, P["gold"], seg=10, rings=6))

    LM.bell(A["bell"])

    # north threshold torii on the two gate posts
    for p in A["posts"][:2]:
        px, pz = p["pos"]
        rr = p["radius"]
        add("static_posts", cyl(px, pz, 0.0, 0.42, rr, rr * 0.96, seg=16, color=P["stone_lt"]))
        add("static_posts", cyl(px, pz, 0.42, 1.6, rr * 0.8, rr * 0.76, seg=14, color=P["red"]))
        add(fd, cyl(px, pz, 1.6, 3.95, rr * 0.76, rr * 0.68, seg=14, color=P["red"]))
        add(fd, cyl(px, pz, 3.02, 3.14, rr * 0.86, seg=14, color=P["gold"]))
    add(fd, box(-2.75, 2.75, 3.45, 3.66, -12.11, -11.89, P["red"], bevel=0.035))
    add(fd, box(-3.1, 3.1, 3.92, 4.13, -12.16, -11.84, P["red_dk"], bevel=0.045))
    add(fd, box(-3.18, 3.18, 4.12, 4.24, -12.22, -11.78, P["tile"], bevel=0.04))
    add(fd, box(-0.55, 0.55, 3.62, 3.95, -12.1, -11.9, P["timber_dk"], bevel=0.03))
    add(fd, box(-0.45, 0.45, 3.68, 3.89, -12.13, -11.87, P["gold"], bevel=0.02))


def stall(bid, variant):
    b = BLOCKS[bid]
    x0, x1 = b["min"][0], b["max"][0]
    z0, z1 = b["min"][1], b["max"][1]
    front_north = variant == 1  # stall_b faces the lane from the south side
    r = (x0, x1, z0, z1)
    at, L, _ = side_frame(r, "n" if front_north else "s")
    D = z1 - z0
    st = "static_props"
    cloth = P["red"] if variant == 0 else P["teal"]
    add(st, box(x0, x1, 0.0, 0.1, z0, z1, P["timber_dk"], bevel=0.025))
    add(st, box(x0 + 0.05, x1 - 0.05, 0.1, 0.72, z0 + 0.05, z1 - 0.05, P["timber"], bevel=0.02))
    n = 8
    for s, ln in (("n", L), ("s", L), ("e", D), ("w", D)):
        sat, sl, _ = side_frame(r, s)
        m = max(2, round(sl / 0.25))
        for i in range(m):
            add(st, fbox(sat, i * sl / m, (i + 1) * sl / m, 0.0, 0.07, 0.2, 0.74,
                         cloth if i % 2 == 0 else P["cream"], ao=0.3))
    add(st, box(x0, x1, 0.73, 0.84, z0, z1, P["timber_lt"], bevel=0.035))
    add(st, box(x0 + 0.02, x1 - 0.02, 0.83, 0.86, z0 + 0.02, z1 - 0.02, P["pale"], bevel=0.008))
    add(st, box(x0 + 0.08, x1 - 0.08, 0.84, 0.875, z0 + 0.08, z1 - 0.08, P["timber"]))
    # back board with masks
    add(st, fbox(at, 0.1, L - 0.1, D - 0.16, D - 0.08, 0.84, 1.24, P["indigo"], bevel=0.015))
    add(st, fbox(at, 0.02, L - 0.02, D - 0.2, D - 0.04, 1.22, 1.3, P["timber_dk"], bevel=0.015))
    for t in (0.04, L - 0.12):
        add(st, fbox(at, t, t + 0.08, D - 0.18, D - 0.06, 0.84, 1.24, P["timber"]))
    faces = [P["cream"], col("#d8574a"), col("#e6b95a"), col("#8fa7d8")]
    for i in range(4):
        x, z = at(0.34 + i * (L - 0.68) / 3, D - 0.2)
        c = faces[(i + variant) % 4]
        add(st, ball(x, 1.04, z, 0.14, 0.16, 0.05, c, seg=10, rings=6))
        for dx in (-0.055, 0.055):
            add(st, ball(x + dx, 1.07, z + (-0.05 if front_north else 0.05), 0.028, 0.018, 0.015, P["timber_dk"],
                         seg=5, rings=3, ao=0.0))
            add(st, ball(x + dx * 1.9, 1.17, z, 0.045, 0.07, 0.03, c, seg=6, rings=4))
    # pinwheels in a rack and a tray of treats
    for i in range(5):
        x, z = at(0.3 + i * (L - 0.6) / 4, 0.24 + 0.07 * (i % 2))
        add(st, cyl(x, z, 0.84, 1.12, 0.018, seg=3, color=P["timber_lt"]))
        pc = [col("#e2605c"), col("#e9c153"), col("#63b7c2"), col("#c77bc4"), P["cream"]][(i + variant * 2) % 5]
        for k in range(4):
            a = math.pi / 2 * k + 0.4
            tip = (x + 0.13 * math.cos(a), z + 0.13 * math.sin(a))
            side = (x + 0.09 * math.cos(a + 0.9), z + 0.09 * math.sin(a + 0.9))
            add(st, plate([(x, z), tip, side], 1.12, 1.135, pc if k % 2 == 0 else shade(pc, 0.75), ao=0.0))
        add(st, ball(x, 1.14, z, 0.025, 0.02, 0.025, P["gold"], seg=5, rings=3, ao=0.0))


def ponds():
    for bid, water, side in (("pond_n", "static_water_n", -1), ("pond_s", "static_water_s", 1)):
        b = BLOCKS[bid]
        x0, x1 = b["min"][0], b["max"][0]
        z0, z1 = b["min"][1], b["max"][1]
        r = (x0, x1, z0, z1)
        st = "static_ponds"
        add(st, box(x0, x1, -0.6, -0.36, z0, z1, P["pit"], grad=False, ao=0.0))
        for s in "nsew":
            at, L, _ = side_frame(r, s)
            bridge_side = (s == "s" and side < 0) or (s == "n" and side > 0)
            add(st, fbox(at, 0, L, 0.0, 0.16, -0.36, -0.02, P["timber_dk"] if bridge_side else P["stone_dk"],
                         grad=False))
            if bridge_side:
                continue
            n = max(1, round(L / 0.85))
            for i in range(n):
                add(st, fbox(at, i * L / n + 0.015, (i + 1) * L / n - 0.015, 0.0, 0.34, -0.06,
                             0.09 + rnd.uniform(-0.012, 0.012),
                             shade(P["stone"], 1 + rnd.uniform(-0.1, 0.1)), bevel=0.035))
        # water sheet with quiet ripple rings
        W = H.node(water, ((x0 + x1) / 2, -0.12, (z0 + z1) / 2))
        add(water, H.Geo([(x0 + 0.1, -0.12, z0 + 0.1), (x0 + 0.1, -0.12, z1 - 0.1), (x1 - 0.1, -0.12, z1 - 0.1),
                          (x1 - 0.1, -0.12, z0 + 0.1)], [[0, 1, 2, 3]], P["water"]), ao=0.0, grad=False)
        for _ in range(9):
            cx, cz = rnd.uniform(x0 + 1.2, x1 - 1.2), rnd.uniform(z0 + 1.2, z1 - 1.2)
            rr = rnd.uniform(0.3, 0.75)
            a0 = rnd.random() * 6
            for k in range(10):
                a, c = a0 + k * 0.3, a0 + (k + 1) * 0.3
                pts = [(cx + rr * math.cos(a), cz + rr * math.sin(a)),
                       (cx + rr * math.cos(c), cz + rr * math.sin(c)),
                       (cx + (rr - 0.05) * math.cos(c), cz + (rr - 0.05) * math.sin(c)),
                       (cx + (rr - 0.05) * math.cos(a), cz + (rr - 0.05) * math.sin(a))]
                add(water, plate(pts, -0.125, -0.112, P["ripple"], ao=0.0, grad=False, occlude=False))
        # lily pads in loose clusters
        for _ in range(6):
            cx, cz = rnd.uniform(x0 + 1.0, x1 - 1.0), rnd.uniform(z0 + 1.0, z1 - 1.0)
            for k in range(rnd.randint(2, 4)):
                px, pz = cx + rnd.uniform(-0.6, 0.6), cz + rnd.uniform(-0.6, 0.6)
                rr = rnd.uniform(0.18, 0.33)
                a0 = rnd.random() * 6
                pts = [(px, pz)] + [(px + rr * math.cos(a0 + i * 0.9), pz + rr * math.sin(a0 + i * 0.9))
                                    for i in range(7)]
                add(st, plate(pts, -0.115, -0.095 + 0.004 * k, shade(P["lily"], rnd.uniform(0.85, 1.15)),
                              ao=0.0, grad=False))
                if k == 0:
                    for q in range(5):
                        a = q * 1.256
                        add(st, stud(px + 0.07 * math.cos(a), -0.05, pz + 0.07 * math.sin(a), 0.065, P["petal"]))
                    add(st, stud(px, -0.02, pz, 0.045, P["gold"]))
        # floating lanterns
        for fx, fz in ((0.2, 0.55), (0.42, 0.25), (0.63, 0.7), (0.84, 0.4)):
            px = x0 + fx * (x1 - x0) + rnd.uniform(-0.5, 0.5)
            pz = z0 + fz * (z1 - z0) + rnd.uniform(-0.5, 0.5)
            add(st, box(px - 0.22, px + 0.22, -0.13, -0.07, pz - 0.22, pz + 0.22, P["timber_lt"], grad=False))
            add(st, box(px - 0.14, px + 0.14, -0.07, 0.19, pz - 0.14, pz + 0.14, col("#ff9a48", 0.75), bevel=0.03,
                        ao=0.0))
            add(st, box(px - 0.16, px + 0.16, 0.19, 0.22, pz - 0.16, pz + 0.16, P["lamp_cap"]))
        # red railing along the bridge side, inside the pond footprint
        zr = z1 - 0.1 if side < 0 else z0 + 0.1
        n = 10
        for i in range(n + 1):
            x = x0 + 0.45 + (x1 - x0 - 0.9) * i / n
            add(st, box(x - 0.075, x + 0.075, -0.36, 0.86, zr - 0.075, zr + 0.075, P["red"], bevel=0.02))
            add(st, lathe(x, zr, [(0.07, 0.86), (0.1, 0.93), (0.05, 1.0), (0.012, 1.05)], seg=8, color=P["gold"]))
        add(st, box(x0 + 0.3, x1 - 0.3, 0.68, 0.8, zr - 0.08, zr + 0.08, P["red_lt"], bevel=0.03))
        add(st, box(x0 + 0.3, x1 - 0.3, 0.34, 0.42, zr - 0.04, zr + 0.04, P["red_dk"], bevel=0.015))


def taiko(x, z, facing):
    """Big drum on an X stand; its skins face along z, one towards the bridge."""
    st = "static_ponds"
    R, hc = 0.68, 0.86
    add(st, box(x - 0.9, x + 0.9, -0.4, 0.06, z - 0.55, z + 0.55, P["stone_dk"], bevel=0.05))
    for dz in (-0.3, 0.3):
        add(st, beam((x - 0.75, 0.0, z + dz), (x + 0.2, 0.55, z + dz), 0.13, 0.13, P["timber"]))
        add(st, beam((x + 0.75, 0.0, z + dz), (x - 0.2, 0.55, z + dz), 0.13, 0.13, P["timber"]))
    seg = 18
    prof = [(-0.45, R * 0.86), (-0.24, R), (0.24, R), (0.45, R * 0.86)]
    v, f = [], []
    for dz, rr in prof:
        for i in range(seg):
            a = 2 * math.pi * i / seg
            v.append((x + rr * math.cos(a), hc + rr * math.sin(a), z + dz))
    for j in range(3):
        for i in range(seg):
            a, b, k = j * seg, (j + 1) * seg, (i + 1) % seg
            f.append([a + i, a + k, b + k, b + i])
    f.append([i for i in range(seg)])
    f.append([3 * seg + i for i in range(seg)])
    g = solid(v, f, P["red"])
    g.flat = False
    add(st, g)
    for s in (-1, 1):
        zz = z + s * 0.45
        for rr, c, d in ((R * 0.82, P["cream"], 0.025), (R * 0.34, P["red_dk"], 0.04), (R * 0.2, P["cream"], 0.05)):
            pts = [(x + rr * math.cos(2 * math.pi * i / seg), hc + rr * math.sin(2 * math.pi * i / seg))
                   for i in range(seg)]
            vv = [(px, ph, zz) for px, ph in pts] + [(px, ph, zz + s * d) for px, ph in pts]
            ff = [list(range(seg)), [seg + i for i in range(seg)]]
            ff = [ff[0], ff[1][::-1]] + [[i, (i + 1) % seg, seg + (i + 1) % seg, seg + i] for i in range(seg)]
            add(st, solid(vv, ff, c, ao=0.0))
        for i in range(14):
            a = 2 * math.pi * i / 14
            add(st, stud(x + R * 0.88 * math.cos(a), hc + R * 0.88 * math.sin(a), z + s * 0.45, 0.055, P["gold"]))


def barriers():
    st = "static_barriers"
    for b in A["barriers"]:
        x0, x1 = b["min"][0], b["max"][0]
        z0, z1 = b["min"][1], b["max"][1]
        r = (x0, x1, z0, z1)
        along_x = (x1 - x0) > (z1 - z0)
        at, L, _ = side_frame(r, "s" if along_x else "e")
        D = (z1 - z0) if along_x else (x1 - x0)
        if b["id"] == "square_planter":
            add(st, box(x0, x1, 0.0, 0.34, z0, z1, P["timber"], bevel=0.04))
            for s in "nsew":
                sat, sl, _ = side_frame(r, s)
                add(st, fbox(sat, 0.0, sl, 0.0, 0.08, 0.34, 0.42, P["pale"], bevel=0.015))
            add(st, box(x0 + 0.08, x1 - 0.08, 0.3, 0.36, z0 + 0.08, z1 - 0.08, P["hedge"]))
            x = x0 + 0.2
            i = 0
            while x < x1 - 0.15:
                z = (z0 + z1) / 2 + (0.07 if i % 2 else -0.07)
                add(st, ball(x, 0.38, z, 0.15, 0.09, 0.14, P["hedge_lt"], seg=7, rings=4))
                fc = [P["petal"], col("#e8d08a"), col("#b9a0e8")][i % 3]
                add(st, stud(x + 0.03, 0.44, z + 0.03, 0.06, fc))
                add(st, stud(x - 0.08, 0.43, z - 0.06, 0.05, fc))
                x += 0.24
                i += 1
        elif b["id"] == "bridge_rail":
            n = 6
            for i in range(n + 1):
                t = i * (L - 0.2) / n
                add(st, fbox(at, t, t + 0.2, 0.03, D - 0.03, 0.0, 0.46, P["red"], bevel=0.035))
                add(st, fbox(at, t, t + 0.2, 0.0, D, 0.44, 0.5, P["pale"], bevel=0.015))
            add(st, fbox(at, 0.0, L, 0.06, D - 0.06, 0.34, 0.45, P["red_lt"], bevel=0.025))
            add(st, fbox(at, 0.05, L - 0.05, 0.09, D - 0.09, 0.44, 0.475, P["pale"], bevel=0.008))
            add(st, fbox(at, 0.0, L, 0.1, D - 0.1, 0.1, 0.17, P["red_dk"], bevel=0.015))
        else:  # benches
            for i in range(3):
                t = 0.12 + i * (L - 0.44) / 2
                add(st, fbox(at, t, t + 0.2, 0.05, D - 0.05, 0.0, 0.38, P["stone_dk"], bevel=0.03))
            add(st, fbox(at, 0.0, L, 0.0, D, 0.36, 0.46, P["timber_lt"], bevel=0.025))
            add(st, fbox(at, 0.0, L, 0.0, D, 0.45, 0.5, P["pale"], bevel=0.018))
            add(st, fbox(at, 0.08, L - 0.08, 0.1, D - 0.1, 0.495, 0.505, P["red_lt"]))


def posts():
    st = "static_posts"
    for p in A["posts"][2:]:
        x, z = p["pos"]
        r = p["radius"]
        if p["id"].startswith("sq"):
            add(st, cyl(x, z, 0.0, 0.16, r, seg=14, color=P["stone_lt"]))
            add(st, cyl(x, z, 0.16, 0.34, r * 0.82, r * 0.6, seg=10, color=P["stone"]))
            add(st, cyl(x, z, 0.34, 3.6, 0.09, 0.075, seg=8, color=P["timber"]))
            add(st, cyl(x, z, 1.0, 1.1, 0.12, seg=8, color=P["gold"]))
            add(st, ball(x, 3.66, z, 0.12, 0.12, 0.12, P["gold"], seg=8, rings=5))
        else:  # bridge end posts with onion caps
            add(st, cyl(x, z, 0.0, 0.14, r, seg=14, color=P["stone_lt"]))
            add(st, cyl(x, z, 0.14, 0.96, r * 0.74, seg=12, color=P["red"]))
            add(st, cyl(x, z, 0.82, 0.92, r * 0.86, seg=12, color=P["iron"]))
            add(st, lathe(x, z, [(r * 0.7, 0.96), (r * 0.95, 1.08), (r * 0.6, 1.2), (r * 0.12, 1.32)], seg=12,
                          color=P["gold"]))


# ------------------------------------------------------------------ lanterns
def paper_lantern(name, x, h, z, s=1.0, red=False):
    """Hook at (x, h, z); the lantern hangs below it."""
    body = P["lamp_red"] if red else P["lamp"]
    add(name, cyl(x, z, h - 0.12 * s, h, 0.015 * s, seg=4, color=P["iron"], ao=0.0))
    add(name, cyl(x, z, h - 0.19 * s, h - 0.11 * s, 0.13 * s, seg=10, color=P["lamp_cap"], ao=0.0))
    prof = [(0.13 * s, h - 0.19 * s), (0.23 * s, h - 0.27 * s), (0.27 * s, h - 0.42 * s),
            (0.23 * s, h - 0.57 * s), (0.13 * s, h - 0.65 * s)]
    g = lathe(x, z, prof, seg=10, color=body, ao=0.0, grad=False)
    g.flat = True
    add(name, g)
    for hh, rr in ((h - 0.31 * s, 0.252), (h - 0.53 * s, 0.252)):
        add(name, lathe(x, z, [(rr * s - 0.012, hh - 0.008), (rr * s + 0.004, hh), (rr * s - 0.012, hh + 0.008)],
                        seg=10, color=shade(body, 0.55), ao=0.0, grad=False))
    add(name, cyl(x, z, h - 0.72 * s, h - 0.64 * s, 0.12 * s, seg=10, color=P["lamp_cap"], ao=0.0))
    add(name, cyl(x, z, h - 0.86 * s, h - 0.72 * s, 0.045 * s, 0.015 * s, seg=6, color=P["red"], ao=0.0))


def rope(name, a, b, sag=0.0, n=8, t=0.028, color=None):
    color = color or P["iron"]
    pts = []
    for i in range(n + 1):
        u = i / n
        pts.append((a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u - sag * 4 * u * (1 - u),
                    a[2] + (b[2] - a[2]) * u))
    for p, q in zip(pts, pts[1:]):
        add(name, beam(p, q, t, t, color, ao=0.0, occlude=False))
    return pts


def pole(x, z, top, h0=0.0, r=0.08, name="static_posts"):
    add(name, cyl(x, z, h0, top, r, r * 0.85, seg=8, color=P["timber"]))
    add(name, ball(x, top + 0.04, z, r * 1.3, r * 1.3, r * 1.3, P["gold"], seg=8, rings=4))


def arm(px, pz, x, h, z, name="static_posts"):
    """A bracket from a pole at (px, pz) that carries a hook at (x, h, z)."""
    add(name, beam((px, h + 0.12, pz), (x, h + 0.12, z), 0.07, 0.07, P["timber_lt"]))
    add(name, beam((px, h - 0.35, pz), ((px + x) / 2, h + 0.1, (pz + z) / 2), 0.05, 0.05, P["timber_lt"]))
    add(name, box(x - 0.02, x + 0.02, h, h + 0.12, z - 0.02, z + 0.02, P["iron"]))


def lanterns():
    hung = set()
    for i, L in enumerate(A["lanterns"]):
        x, h, z = L["pos"]
        name = "lantern_%02d" % i
        H.node(name, (x, h, z))
        if h > 4:  # its hook is inside the bell, so it shows as a pair flanking the bell under the lintel
            for dx in (-1.25, 1.25):
                paper_lantern(name, x + dx, 4.66, z + 0.1, s=0.9)
            continue
        # bodies stay above 1.65 m
        paper_lantern(name, x, h, z, s=min(1.0, (h - 1.65) / 0.86))
        if any(abs(x - s["pos"][0]) <= 1.1 and abs(z - s["pos"][1]) < 0.8 for s in A["spawns"]):
            hung.add(i)  # hung from a torii crossbar, built with the gate
            continue
        if abs(x) > 23:
            px = math.copysign(24.32, x)
            pole(px, z, h + 0.45)
            arm(px, z, x, h, z)
        elif abs(z) > 15.5:
            pz = math.copysign(17.32, z)
            pole(x, pz, h + 0.45)
            arm(x, pz, x, h, z)
        elif abs(z + 12.6) < 0.01 and abs(x) < 3:
            arm(math.copysign(2.3, x), -12.0, x, h, z)
        elif abs(z + 5.8) < 0.01:
            add("static_posts", beam((x, h + 0.12, -6.9), (x, h + 0.12, z), 0.08, 0.08, P["timber_lt"]))
            add("static_posts", beam((x, h - 0.35, -7.3), (x, h + 0.1, -6.5), 0.06, 0.06, P["timber_lt"]))
            add("static_posts", box(x - 0.02, x + 0.02, h, h + 0.12, z - 0.02, z + 0.02, P["iron"]))
        elif abs(z - 6.6) < 0.01:
            arm(math.copysign(6.6, x), 7.4, x, h, z)
        elif (abs(z + 2.6) < 0.01 or abs(z + 11.6) < 0.01) and -14 < x < -11:
            rope("static_posts", (-14.3, h + 0.35, z), (x, h, z), n=5)
            rope("static_posts", (x, h, z), (-10.7, h + 0.35, z), n=5)
        elif x == -17:
            pole(-17.38, -1.6, h + 0.4, h0=0.8, r=0.05)
            arm(-17.38, -1.6, x, h, z)
        elif x == -9:
            pole(-9.85, 1.9, h + 0.4, h0=0.8, r=0.05)
            arm(-9.85, 1.9, x, h, z)
        elif x == -14.5:
            arm(x, 2.6, x, h, z)
        elif x > 6:
            pz = math.copysign(2.55, z)
            pole(x, pz, h + 0.4, h0=-0.4, r=0.065)
            arm(x, pz, x, h, z)
        else:
            raise RuntimeError("no support planned for lantern %d" % i)


def festoons():
    fd = "fade_festoons"
    H.node(fd, (0, 3.4, 0))

    def string(a, b, sag, step=1.0):
        L = math.dist(a, b)
        rope(fd, a, b, sag=sag, n=max(5, int(L / 1.4)), t=0.022)
        n = int(L / step)
        for i in range(1, n):
            u = i / n
            p = [a[k] + (b[k] - a[k]) * u for k in range(3)]
            p[1] -= sag * 4 * u * (1 - u)
            c = P["lamp_red"] if i % 3 == 0 else col("#ffc56a", 0.95)
            add(fd, cyl(p[0], p[2], p[1] - 0.06, p[1], 0.035, seg=6, color=P["lamp_cap"], ao=0.0))
            add(fd, ball(p[0], p[1] - 0.16, p[2], 0.085, 0.11, 0.085, c, seg=6, rings=4, ao=0.0, grad=False))

    string((-6.6, 3.62, 7.4), (6.6, 3.62, 7.4), 0.42)
    string((-14.1, 3.35, -5.5), (-10.9, 3.35, -5.5), 0.15, 0.6)
    string((-14.1, 3.35, -8.8), (-10.9, 3.35, -8.8), 0.15, 0.6)
    for z in (-8.88, 8.88):
        string((7.2, 3.1, z), (18.8, 3.1, z), 0.2)
        for x in (7.2, 18.8):
            pole(x, z, 3.1, h0=-0.4, r=0.06)
    string((-24.3, 3.5, -9.0), (-19.0, 3.4, -9.0), 0.25, 0.75)


# ------------------------------------------------------------------ torii and perimeter
def torii(spawn, kind):
    sid = spawn["id"]
    sx, sz = spawn["pos"]
    fx, fz = spawn["facing"]
    # gate plane sits outside the bounds; columns never stand on playable ground
    gx = sx - fx * 0.98 if fx else sx
    gz = sz - fz * 0.98 if fz else sz
    ux, uz = (0, 1) if fx else (1, 0)
    fd = "fade_torii_" + sid.replace("_torii", "")
    H.node(fd, (gx, 0, gz))

    def p(t, h, d=0.0):
        return (gx + ux * t + fx * d, h, gz + uz * t + fz * d)

    def bar(t0, t1, h0, h1, dep, c, name=fd, bevel=0.035, d=0.0):
        a, b = p(t0, h0, d - dep / 2), p(t1, h1, d + dep / 2)
        add(name, box(min(a[0], b[0]), max(a[0], b[0]), h0, h1, min(a[2], b[2]), max(a[2], b[2]), c, bevel=bevel))

    for s in (-1, 1):
        x, _, z = p(s * 1.55, 0)
        add("static_perimeter", cyl(x, z, 0.0, 0.3, 0.32, 0.29, seg=12, color=P["stone"]))
        add("static_perimeter", cyl(x, z, 0.3, 1.6, 0.21, 0.2, seg=12, color=P["red"]))
        add(fd, cyl(x, z, 1.6, 3.6, 0.2, 0.18, seg=12, color=P["red"]))
    bar(-1.95, 1.95, 3.06, 3.24, 0.2, P["red"])
    bar(-2.2, 2.2, 3.52, 3.74, 0.34, P["red_dk"])
    bar(-2.32, 2.32, 3.73, 3.86, 0.5, P["tile2"])
    for s in (-1, 1):
        add(fd, beam(p(s * 1.9, 3.8), p(s * 2.55, 4.04), 0.34, 0.17, P["tile2"]))
    bar(-0.12, 0.12, 3.24, 3.52, 0.16, P["timber_dk"])
    # threshold: a dim glow on the sill says "they come from here"
    bar(-1.3, 1.3, 0.0, 0.05, 0.3, col("#7b56b8", 0.14), name="static_perimeter", bevel=0.0, d=0.1)
    # lanterns that hang here
    for L in A["lanterns"]:
        lx, lh, lz = L["pos"]
        if abs(lx - sx) <= 1.1 and abs(lz - sz) < 0.8:
            t = (lx - gx) * ux + (lz - gz) * uz
            add(fd, beam(p(t, 3.15), p(t, 3.15, (lx - gx) * fx + (lz - gz) * fz), 0.07, 0.07, P["timber_lt"]))
            add(fd, box(lx - 0.02, lx + 0.02, lh, lh + 0.14, lz - 0.02, lz + 0.02, P["iron"]))

    # topper: a flat emblem lying on top, readable from any camera heading; a different shape for every gate
    cx, cz = p(0, 0, 0.0)[0], p(0, 0, 0.0)[2]
    add(fd, cyl(cx, cz, 3.86, 4.22, 0.09, seg=8, color=P["timber_dk"]))

    def emblem(outline, color, h=4.22, t=0.14, name=fd):
        pts = [(cx + a, cz + b) for a, b in outline]
        add(name, plate(pts, h, h + t, color, ao=0.0))

    def circle(r, n=18, ox=0.0, oz=0.0):
        return [(ox + r * math.cos(2 * math.pi * i / n), oz + r * math.sin(2 * math.pi * i / n)) for i in range(n)]

    if kind == "moon":
        # two arcs meeting in sharp horns
        half = math.radians(52)
        tip = (0.82 * math.cos(half), 0.82 * math.sin(half))
        cx2 = 0.62
        r2 = math.hypot(tip[0] - cx2, tip[1])
        a2 = math.atan2(tip[1], tip[0] - cx2)
        pts = [(0.82 * math.cos(a), 0.82 * math.sin(a))
               for a in [half + i * (2 * math.pi - 2 * half) / 18 for i in range(19)]]
        pts += [(cx2 + r2 * math.cos(a), r2 * math.sin(a))
                for a in [(2 * math.pi - a2) - i * (2 * math.pi - 2 * a2) / 14 for i in range(1, 14)]]
        emblem(pts, col("#d9a94a", 0.08))
    elif kind == "sun":
        emblem(circle(0.44), col("#e4553f", 0.25))
        for i in range(8):
            a = i * math.pi / 4
            emblem([(0.54 * math.cos(a - 0.2), 0.54 * math.sin(a - 0.2)), (0.86 * math.cos(a), 0.86 * math.sin(a)),
                    (0.54 * math.cos(a + 0.2), 0.54 * math.sin(a + 0.2))], col("#f08a3c", 0.25))
    elif kind == "star":
        o = [((0.85 if i % 2 == 0 else 0.37) * math.cos(-math.pi / 2 + i * math.pi / 5),
              (0.85 if i % 2 == 0 else 0.37) * math.sin(-math.pi / 2 + i * math.pi / 5)) for i in range(10)]
        emblem(o, col("#f4ead0", 0.3))
    elif kind == "fish":
        body = [(0.62 * math.cos(a) - 0.18, 0.4 * math.sin(a))
                for a in [0.35 + i * (2 * math.pi - 0.7) / 14 for i in range(15)]]
        emblem(body, col("#dfe8f4", 0.15))
        emblem([(0.34, 0.0), (0.82, -0.45), (0.66, 0.0), (0.82, 0.45)], col("#e8604c", 0.2))
        emblem(circle(0.09, 8, -0.5, -0.08), P["timber_dk"], h=4.36, t=0.03)
    elif kind == "fan":
        pts = [(0.0, 0.5)] + [(1.0 * math.cos(a), 0.5 + 1.0 * math.sin(a))
                              for a in [math.pi * (1.17 + 0.66 * i / 10) for i in range(11)]]
        emblem(pts, col("#4fb4b0", 0.2))
        for i in range(5):
            a = math.pi * (1.24 + 0.13 * i)
            emblem([(0.0, 0.5), (0.95 * math.cos(a - 0.025), 0.5 + 0.95 * math.sin(a - 0.025)),
                    (0.95 * math.cos(a + 0.025), 0.5 + 0.95 * math.sin(a + 0.025))], P["cream"], h=4.36, t=0.03)
    else:  # blossom
        for i in range(5):
            a = 2 * math.pi * i / 5 - math.pi / 2
            emblem(circle(0.34, 12, 0.48 * math.cos(a), 0.48 * math.sin(a)), col("#e08ac0", 0.2))
        emblem(circle(0.24, 10), col("#f4c95a", 0.3), h=4.3, t=0.14)


def perimeter():
    st = "static_perimeter"
    gates = []
    for s in A["spawns"]:
        fx, fz = s["facing"]
        gates.append((s["pos"][0] - fx * 0.98, s["pos"][1] - fz * 0.98))

    def near_gate(x, z, d):
        return any(math.hypot(x - a, z - b) < d for a, b in gates)

    pts = rrect_points(0.5, 10, 1.6)
    n = len(pts)
    for i in range(n):
        a, b = pts[i], pts[(i + 1) % n]
        L = math.dist(a[:2], b[:2])
        k = max(1, round(L / 0.5))
        run = []
        for j in range(k + 1):
            u = j / k
            run.append((a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u))
        keep = [(p, q) for p, q in zip(run, run[1:]) if not near_gate((p[0] + q[0]) / 2, (p[1] + q[1]) / 2, 2.0)]
        if not keep:
            continue
        p, q = keep[0][0], keep[-1][1]
        add(st, beam((p[0], 0.35, p[1]), (q[0], 0.35, q[1]), 0.34, 0.8, P["wall"], ao=0.5))
        add(st, beam((p[0], 0.8, p[1]), (q[0], 0.8, q[1]), 0.5, 0.12, P["tile2"]))
        add(st, beam((p[0], 0.9, p[1]), (q[0], 0.9, q[1]), 0.16, 0.1, P["ridge"]))
        if i % 2 == 0:
            add(st, box(p[0] - 0.16, p[0] + 0.16, 0.0, 1.05, p[1] - 0.16, p[1] + 0.16, P["timber"]))
            add(st, stud(p[0], 1.14, p[1], 0.15, P["stone_lt"]))
    # hedges
    pts = rrect_points(1.35, 10, 1.05)
    for i, (x, z, nx, nz) in enumerate(pts):
        if near_gate(x, z, 2.4):
            continue
        rr = rnd.uniform(0.58, 0.74)
        add(st, ball(x, 0.42, z, rr, rnd.uniform(0.55, 0.8), rr,
                     P["hedge"] if i % 3 else P["hedge_lt"], seg=6, rings=3, ao=0.6))


# ------------------------------------------------------------------ backdrop
HAZE = col("#1d1a3a")


def hz(c, d):
    """Push a colour into the dusk haze with distance outside the bounds."""
    t = min(0.78, 0.16 + d * 0.028)
    out = mix(c, HAZE, t)
    return (out[0], out[1], out[2], c[3] * (1 - t * 0.6))


def bnode(x, z):
    if abs(z) > 17:
        return "static_backdrop_n" if z < 0 else "static_backdrop_s"
    return "static_backdrop_w" if x < 0 else "static_backdrop_e"


def bd(name, g):
    g.ao = 0.0
    g.occlude = False
    g.grad = False
    add(name, g)


def house(x, z, d, turn):
    name = bnode(x, z)
    w, dp = rnd.uniform(2.6, 4.6), rnd.uniform(2.2, 3.2)
    if turn:
        w, dp = dp, w
    h = min(rnd.uniform(1.4, 2.8), 0.6 + d * 0.5)
    wall = hz(rnd.choice([P["plaster"], P["plaster2"], P["plaster3"]]), d + 3)
    tile = hz(rnd.choice([P["tile"], P["tile2"], P["tile3"]]), d)
    bd(name, box(x - w / 2, x + w / 2, 0.0, h, z - dp / 2, z + dp / 2, wall))
    o = 0.3
    x0, x1, z0, z1 = x - w / 2 - o, x + w / 2 + o, z - dp / 2 - o, z + dp / 2 + o
    top = h + rnd.uniform(0.8, 1.25)
    if w >= dp:
        v = [(x0, h, z0), (x0, h, z1), (x1, h, z1), (x1, h, z0), (x0 + 0.45, top, z), (x1 - 0.45, top, z)]
    else:
        v = [(x0, h, z0), (x1, h, z0), (x1, h, z1), (x0, h, z1), (x, top, z0 + 0.45), (x, top, z1 - 0.45)]
    f = [[0, 1, 2, 3], [0, 1, 4], [2, 3, 5], [1, 2, 5, 4], [3, 0, 4, 5]]
    bd(name, solid(v, f, tile))
    ridge = hz(P["ridge"], d)
    bd(name, beam(v[4], v[5], 0.22, 0.18, ridge))
    # lit windows
    for _ in range(rnd.randint(1, 2)):
        s = rnd.choice([(-1, 0), (1, 0), (0, -1), (0, 1)])
        wx = x + s[0] * (w / 2 + 0.01) + (0 if s[0] else rnd.uniform(-w / 3, w / 3))
        wz = z + s[1] * (dp / 2 + 0.01) + (0 if s[1] else rnd.uniform(-dp / 3, dp / 3))
        ex, ez = (0.02, 0.28) if s[0] else (0.28, 0.02)
        lit = col("#ffb259", 0.45)
        bd(name, box(wx - ex, wx + ex, h - 0.9, h - 0.4, wz - ez, wz + ez, hz(lit, d * 0.5)))


def pine(x, z, d):
    name = bnode(x, z)
    s = min(rnd.uniform(0.8, 1.35), 0.55 + d * 0.16)
    c = hz(col("#24564e"), d)
    bd(name, cyl(x, z, 0, 0.8 * s, 0.13 * s, seg=5, color=hz(P["timber"], d)))
    for i in range(3):
        h0 = (0.6 + i * 0.75) * s
        r = (1.15 - i * 0.28) * s
        bd(name, cyl(x, z, h0, h0 + 1.15 * s, r, 0.05, seg=6, color=shade(c, 0.85 + 0.17 * i)))


def sakura(x, z, d):
    name = bnode(x, z)
    s = min(rnd.uniform(0.85, 1.3), 0.55 + d * 0.14)
    trunk = hz(P["timber"], d)
    bd(name, cyl(x, z, 0, 1.4 * s, 0.2 * s, 0.13 * s, seg=6, color=trunk))
    pink = hz(col("#c9789f"), 3 + d)
    for dx, dh, dz, r in ((0, 2.15, 0, 0.95), (-0.8, 1.75, 0.2, 0.68), (0.75, 1.82, -0.25, 0.72), (0.1, 1.8, 0.7, 0.66)):
        bd(name, beam((x, 1.1 * s, z), (x + dx * s, dh * s, z + dz * s), 0.09 * s, 0.09 * s, trunk))
        g = ball(x + dx * s, dh * s, z + dz * s, r * s, r * 0.68 * s, r * s,
                 shade(pink, rnd.uniform(0.78, 1.22)), seg=7, rings=4)
        g.flat = True
        bd(name, g)
    for _ in range(4):
        px, pz = x + rnd.uniform(-1.7, 1.7), z + rnd.uniform(-1.7, 1.7)
        if rrect_inside(px, pz) > 0.3:
            bd(name, plate([(px - 0.07, pz), (px, pz + 0.05), (px + 0.07, pz), (px, pz - 0.05)], 0.0, 0.015,
                           shade(pink, 1.1)))


def carp(x, z, d):
    name = bnode(x, z)
    top = min(5.2, 2.0 + d * 0.8)
    bd(name, cyl(x, z, 0, top, 0.08, 0.05, seg=6, color=hz(P["timber_lt"], d)))
    bd(name, ball(x, top + 0.1, z, 0.14, 0.14, 0.14, hz(P["gold"], d), seg=6, rings=4))
    for k, c in enumerate((col("#c9495a"), col("#4f78b8"), col("#d9a548"))):
        h = top - 0.25 - k * 0.62
        L = 1.7 - k * 0.3
        pts = [(x + 0.1 + L * i / 4, h - 0.16 * (i / 4) ** 2 + 0.07 * math.sin(i * 1.7), z + 0.12 * math.sin(i * 1.3))
               for i in range(5)]
        rad = [0.2, 0.23, 0.18, 0.11, 0.07]
        for i in range(4):
            g = C.tube([(0, 0, 0), (1, 0, 0)], 1, seg=6, round_ends=(False, False))
            a, b = H.Vector(pts[i]), H.Vector(pts[i + 1])
            ring = []
            for p, r in ((a, rad[i]), (b, rad[i + 1])):
                for j in range(6):
                    q = 2 * math.pi * j / 6
                    ring.append((p.x, p.y + r * math.sin(q), p.z + r * 0.55 * math.cos(q)))
            f = [[j, (j + 1) % 6, 6 + (j + 1) % 6, 6 + j] for j in range(6)]
            f += [list(range(6)), [6 + j for j in range(6)]]
            bd(name, solid(ring, f, hz(c if i % 2 == 0 else shade(c, 1.3), d)))
        e = pts[4]
        bd(name, solid([(e[0], e[1], e[2] - 0.02), (e[0] + 0.3, e[1] + 0.16, e[2]), (e[0] + 0.3, e[1] - 0.16, e[2]),
                        (e[0], e[1], e[2] + 0.02)], [[0, 1, 2], [3, 2, 1], [0, 3, 1], [0, 2, 3]], hz(c, d)))


def big_wheel(x, z):
    name = "static_backdrop_n"
    d = 17
    R, hub = 6.2, 7.0
    steel = hz(col("#8a86c0"), d - 6)
    for zz in (-0.5, 0.5):
        prev = None
        for i in range(21):
            a = 2 * math.pi * i / 20
            p = (x + R * math.cos(a), hub + R * math.sin(a), z + zz)
            if prev:
                bd(name, beam(prev, p, 0.18, 0.18, steel))
            prev = p
        for i in range(10):
            a = 2 * math.pi * i / 10
            bd(name, beam((x, hub, z + zz), (x + R * math.cos(a), hub + R * math.sin(a), z + zz), 0.09, 0.09, steel))
    for i in range(10):
        a = 2 * math.pi * i / 10
        p = (x + R * math.cos(a), hub + R * math.sin(a))
        c = hz([col("#e0685c"), col("#e8bc58"), col("#62b4bd")][i % 3], d - 9)
        bd(name, cyl(p[0], z, p[1] - 1.0, p[1] - 0.35, 0.5, 0.55, seg=8, color=c))
        bd(name, cyl(p[0], z, p[1] - 0.35, p[1] - 0.05, 0.62, 0.1, seg=8, color=shade(c, 0.7)))
    for i in range(20):
        a = 2 * math.pi * i / 20
        bd(name, ball(x + R * math.cos(a), hub + R * math.sin(a), z + 0.65, 0.12, 0.12, 0.12,
                      col("#ffc978", 0.8), seg=5, rings=3))
    for s in (-1, 1):
        bd(name, beam((x + s * 3.4, 0, z), (x, hub, z), 0.4, 0.4, steel))
    bd(name, ball(x, hub, z, 0.6, 0.6, 0.8, hz(P["gold"], d - 8), seg=8, rings=5))


def backdrop():
    # dark ground ring from just inside the wall line to the far hills
    inner = rrect_points(0.0, 12, 4.0)
    n = len(inner)

    def grow(pts, g):
        return [(x + nx * g, z + nz * g) for x, z, nx, nz in pts]

    rings = [grow(inner, g) for g in (0.0, 3.0, 9.0, 27.0)]
    cols = [P["outer"], shade(P["outer"], 0.85), shade(P["outer"], 0.7)]
    for k in range(3):
        for i in range(n):
            j = (i + 1) % n
            a, b, c, d = rings[k][i], rings[k + 1][i], rings[k + 1][j], rings[k][j]
            h = -0.02 - k * 0.001
            q = [(a[0], h, a[1]), (d[0], h, d[1]), (c[0], h, c[1]), (b[0], h, b[1])]
            g = H.Geo(q, [[0, 1, 2, 3]], cols[k])
            if g.face_normal(0).y < 0:
                g.faces = [[3, 2, 1, 0]]
            bd(bnode(a[0] * 1.01, a[1] * 1.01), g)

    gates = [(s["pos"][0] - s["facing"][0] * 0.98, s["pos"][1] - s["facing"][1] * 0.98) for s in A["spawns"]]
    taken = []

    def free(x, z, r):
        if any(math.hypot(x - a, z - b) < r + q for a, b, q in taken):
            return False
        # keep a clear lane in front of every gate so arrivals read
        if any(math.hypot(x - a, z - b) < 4.0 + r for a, b in gates):
            return False
        taken.append((x, z, r))
        return True

    def scatter(count, d0, d1, r, fn):
        done = tries = 0
        while done < count and tries < count * 60:
            tries += 1
            x, z = rnd.uniform(-BX1 - d1, BX1 + d1), rnd.uniform(-BZ1 - d1, BZ1 + d1)
            d = rrect_inside(x, z)
            if d0 <= d <= d1 and free(x, z, r):
                fn(x, z, d)
                done += 1

    for cx, cz, d in ((-29.5, -13, 5.5), (29.0, 14, 5), (-12, 21.5, 4.5), (25, -21, 5.5), (-30, 8, 6)):
        carp(cx, cz, d)
        taken.append((cx, cz, 1.6))
    big_wheel(21.0, -35.0)
    taken.append((21.0, -35.0, 7.0))
    scatter(16, 2.6, 6.0, 1.7, sakura)
    scatter(16, 2.4, 6.5, 1.0, pine)
    scatter(30, 4.5, 14.0, 2.5, lambda x, z, d: house(x, z, d, abs(x) > BX1))
    scatter(9, 9.0, 19.0, 1.5, sakura)
    scatter(18, 10.0, 22.0, 1.1, pine)
    for i in range(30):
        a = 2 * math.pi * i / 30 + rnd.uniform(-0.05, 0.05)
        x, z = 49 * math.cos(a), 42 * math.sin(a)
        r = rnd.uniform(5.5, 9)
        g = ball(x, -0.5, z, r, rnd.uniform(2.5, 5.5), r, shade(col("#27214a"), rnd.uniform(0.85, 1.15)),
                 seg=10, rings=5)
        g.flat = True
        bd(bnode(x, z), g)
    # pale paper lamps among the stalls of the outer streets
    for _ in range(36):
        x, z = rnd.uniform(-BX1 - 9, BX1 + 9), rnd.uniform(-BZ1 - 9, BZ1 + 9)
        d = rrect_inside(x, z)
        if 2.2 < d < 9:
            name = bnode(x, z)
            bd(name, cyl(x, z, 0, 1.3, 0.05, seg=4, color=hz(P["timber"], d)))
            bd(name, ball(x, 1.45, z, 0.17, 0.22, 0.17, col("#ff9a50", 0.6), seg=6, rings=4))


# ------------------------------------------------------------------ assemble
def cheap_ao():
    """Bake AO only where it shows: not on small trinkets, nor on paving away from walls."""
    for name, n in H.NODES.items():
        for g in n.geos:
            xs, ys, zs = [v.x for v in g.verts], [v.y for v in g.verts], [v.z for v in g.verts]
            size = max(max(xs) - min(xs), max(ys) - min(ys), max(zs) - min(zs))
            if name in ("static_ground", "static_kerbs"):
                if not near_block(min(xs), max(xs), min(zs), max(zs), 0.8):
                    g.ao = 0.0
            elif size < 0.45 or name.startswith(("lantern_", "static_backdrop")):
                g.ao = 0.0


SURFACES = {
    "stone": ("stone", "stone_dk", "stone_lt", "kerb", "slab", "slab_cool", "cobble", "cobble_warm", "gate_slab", "tile", "tile_rib",
              "tile2", "tile2_rib", "tile3", "tile3_rib", "ridge", "wall"),
    "wood": ("timber", "timber_lt", "timber_dk", "plank", "plank_dk", "in_wood"),
    "steel": ("iron",),
    "cloth": ("indigo", "plum", "teal", "cream"), "paper": ("win", "win_dim", "lamp", "lamp_red"),
    # red timber and gilding stay matt: a gloss on so much of them washes their colour out under the lanterns
    None: ("red", "red_dk", "red_lt", "gold", "bronze", "bronze_lt", "plaster", "plaster2", "plaster3", "petal", "lily", "water", "ripple", "hedge", "hedge_lt", "in_floor", "eave", "pale"),
}


def surfaces():
    """Name the surface of everything that has none yet, judged by the palette colour it was painted with."""
    def hue(c):
        m = max(c[0], c[1], c[2], 1e-6)
        return c[0] / m, c[1] / m, c[2] / m

    known = [(hue(P[k]), mat) for mat, keys in SURFACES.items() for k in keys]
    for name, node in H.NODES.items():
        if name.startswith(("static_backdrop", "static_water")):
            continue
        for g in node.geos:
            if getattr(g, "mat", None) is None:
                h = hue(g.colors[0])
                d, mat = min((math.dist(h, k), str(m)) for k, m in known)
                if d < 0.03 and mat != "None":
                    g.mat = mat


def main():
    C.reset_scene()
    ground()
    for bid, style in (("shop_nw", (P["plaster"], P["tile"], P["tile_rib"], P["red"], P["indigo"])),
                       ("shop_nc", (P["plaster3"], P["tile2"], P["tile2_rib"], P["teal"], P["red_dk"])),
                       ("shops_ne", (P["plaster2"], P["tile"], P["tile_rib"], P["plum"], P["teal"])),
                       ("shops_se", (P["plaster"], P["tile2"], P["tile2_rib"], P["red"], P["indigo"]))):
        shop(bid, style)
    teahouse()
    gatehouse("gate_w", -1)
    gatehouse("gate_e", 1)
    bell_gate()
    stall("stall_a", 0)
    stall("stall_b", 1)
    ponds()
    LM.drums()
    taiko(17.7, 3.6, -1)
    LM.mask_row()
    LM.bell_signs()
    barriers()
    posts()
    lanterns()
    festoons()
    kinds = {"west_torii": "moon", "east_torii": "sun", "north_torii": "star", "south_west_torii": "fish",
             "south_east_torii": "fan", "north_east_torii": "blossom"}
    for s in A["spawns"]:
        torii(s, kinds[s["id"]])
    perimeter()
    backdrop()
    S.add_all(A)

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
    # ARENA_OUT puts both files in a folder of its own, to try something without touching the game's model
    trial = os.environ.get("ARENA_OUT")
    out = os.path.join(ROOT, trial or "app/assets/models", "arena.glb")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    C.save_blend(os.path.join(ROOT, trial or "art/arena", "arena.blend"))
    C.export_glb(out, list(bpy.context.scene.objects))
    print("WROTE", out, os.path.getsize(out))


main()
