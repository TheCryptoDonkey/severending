"""The Snow Bell: builds art/arena/snow.blend and app/assets/models/snow.glb from snow.json.

A hilltop shrine at the end of a night. Deep snow, dark trodden paths, a great bronze bell in an open tower, and the
hill falling away to pines, stairs with red gates and, far below, the lantern fair and the Bathhouse roofs.
Everything solid in the layout is built to its exact footprint. SNOW_OUT=folder writes both files there instead.

The colours are albedo. The game lights an upward face by about (0.81, 0.97, 1.48) and adds the warm lantern pools on
top, so the snow here is painted a plain mid grey to come out blue-white, and darker again where a lantern falls on it.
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
from helpers import C, col, add, box, cyl, lathe, beam, solid, ball, shade, mix  # noqa: E402
import square as Q  # noqa: E402  (its noise, strokes and clipping; nothing of the fair's layout)

A = json.load(open(os.path.join(ROOT, "crates/sev-sim/assets/snow.json")))
BLOCKS = {b["id"]: b for b in A["blocks"]}
BARRIERS = {b["id"]: b for b in A["barriers"]}
POSTS = {p["id"]: p for p in A["posts"]}
BX, BZ = A["bounds"]["max"]
CR = A["bounds"]["corner_radius"]
PATHS = [(tuple(p["a"]), tuple(p["b"]), p["half_width"]) for p in A["paths"]]
rnd = random.Random(47)

P = {
    # snow: deliberately dull here, see above
    "snow": col("#9da2a5"), "snow_lt": col("#a9adad"), "snow_dk": col("#858d99"), "snow_deep": col("#737d8e"),
    "bank": col("#aaaeae"), "roof_snow": col("#8b929d"), "roof_snow2": col("#848c98"),
    # trodden ways
    "packed": col("#4d4444"), "packed_dk": col("#3c3538"), "slab": col("#605a60"), "slab_lt": col("#716862"),
    "slab_dk": col("#4a4650"),
    "rock": col("#4e474c"), "rock_lt": col("#68606a"), "earth": col("#4a3c36"), "grass": col("#8a7442"),
    "ice": col("#4a5c72"), "ice_lt": col("#5d7088"),
    "stone": col("#77747c"), "stone_dk": col("#514f58"), "stone_lt": col("#8c8890"), "moss": col("#49593f"),
    "red": col("#b3342a"), "red_dk": col("#7c241f"), "black": col("#1f1b22"),
    "wood": col("#6a432f"), "wood_lt": col("#96663f"), "wood_dk": col("#3a2620"), "endgrain": col("#b08a5c"),
    "plaster": col("#97907f"), "indigo": col("#343c74"), "rust": col("#8c4232"), "ochre": col("#97722f"),
    "plum": col("#61305e"), "teal_cloth": col("#2b6468"), "linen": col("#b7ab90"), "straw": col("#a08a50"),
    "pine": col("#1f4a41"), "pine2": col("#2b5a4a"), "pine_dk": col("#163833"), "trunk": col("#45302a"),
    "bronze": col("#8a5c2a"), "bronze_lt": col("#c08a3e", 0.06), "bronze_dk": col("#5a3a22"), "patina": col("#4f7e6c"),
    "iron": col("#343038"),
    "lamp": col("#ffb45a", 1.0), "lamp_rib": col("#c4762e", 0.8), "glow": col("#ff9c48", 0.5),
    "window": col("#ffb259", 0.35), "slate_tile": col("#2c3350"), "thatch": col("#6a5238"), "grey_tile": col("#56525a"),
    "pink": col("#e0849c"), "pink_dk": col("#8d5d86"), "haze": col("#3c3f6e"),
    "teal_roof": col("#2a6a6c"), "violet": col("#5a3c8c"), "gold": col("#c8963c", 0.15),
}

LAMPS = [(L["pos"][0], L["pos"][2], L["radius"], L["intensity"]) for L in A["lanterns"]]


def lamp_at(x, z):
    """The red channel of the game's lantern map (crates/sev-render/src/lightmap.rs), without its shadows."""
    s = 0.0
    for lx, lz, r, k in LAMPS:
        d = math.hypot(x - lx, z - lz) / r
        if d < 1:
            s += k * ((1 - d * d) ** 2 * 0.95 + (1 - min(d * 2.2, 1.0)) ** 2 * 0.45)
    return s / (1 + s * 0.28)


def calm(x, z, k=2.0):
    """How much darker to paint the floor here, so that a lantern does not burn the snow white."""
    return 1.0 / (1.0 + k * lamp_at(x, z))


def outside(x, z):
    qx, qz = abs(x) - (BX - CR), abs(z) - (BZ - CR)
    return math.hypot(max(qx, 0), max(qz, 0)) + min(max(qx, qz), 0) - CR


def seg_dist(x, z, a, b):
    ax, az = a
    dx, dz = b[0] - ax, b[1] - az
    t = max(0.0, min(1.0, ((x - ax) * dx + (z - az) * dz) / (dx * dx + dz * dz)))
    return math.hypot(x - ax - dx * t, z - az - dz * t)


def path_in(x, z):
    """Metres inside the nearest path (negative: out in the deep snow)."""
    return max(hw - seg_dist(x, z, a, b) for a, b, hw in PATHS)


def in_rects(x, z, m=0.0):
    return any(b["min"][0] - m < x < b["max"][0] + m and b["min"][1] - m < z < b["max"][1] + m
               for b in A["blocks"] + A["barriers"])


def near_post(x, z, m=0.0):
    return any(math.hypot(x - p["pos"][0], z - p["pos"][1]) < p["radius"] + m for p in A["posts"])


def flat_geo(node, pts3, color, light=None, mat=None, **kw):
    """One upward face."""
    g = H.Geo(pts3, [list(range(len(pts3)))], color)
    if g.face_normal(0).y < 0:
        g.faces = [g.faces[0][::-1]]
    g.flat, g.grad, g.occlude, g.ao, g.mat, g.solid = True, False, False, 0.0, mat, False
    g.light = light
    if kw:
        g.set(**kw)
    add(node, g)


def decal(node, pts, h, color, mat=None, k=1.6):
    """A flat shape [(x, z)] on the floor, darkened under lanterns like the floor itself."""
    pts = [(x, z) for x, z in pts if outside(x, z) < -0.05]
    if len(pts) < 3:
        return
    flat_geo(node, [(x, h, z) for x, z in pts], color, [calm(x, z, k) for x, z in pts], mat)


def oval(cx, cz, rx, rz, n=10, turn=0.0, jag=0.0):
    c, s = math.cos(turn), math.sin(turn)
    pts = []
    for i in range(n):
        a = 2 * math.pi * i / n
        k = 1 + (rnd.uniform(-jag, jag) if jag else 0)
        x, z = rx * k * math.cos(a), rz * k * math.sin(a)
        pts.append((cx + x * c - z * s, cz + x * s + z * c))
    return pts


# ------------------------------------------------------------------ the floor
def sheet(node, x0, x1, z0, z1, step, jitter, height, colour, keep, light=None, mat=None, whole=None):
    """A jittered triangle grid; every triangle a face of its own colour. Points are shared, so it has no cracks."""
    nx, nz = int(math.ceil((x1 - x0) / step)), int(math.ceil((z1 - z0) / step))
    sx, sz = (x1 - x0) / nx, (z1 - z0) / nz
    verts = []
    for j in range(nz + 1):
        for i in range(nx + 1):
            x = x0 + sx * i + (rnd.uniform(-jitter, jitter) * sx if 0 < i < nx else 0)
            z = z0 + sz * j + (rnd.uniform(-jitter, jitter) * sz if 0 < j < nz else 0)
            x, z = keep(x, z)
            verts.append((x, height(x, z), z))
    faces, cols = [], []
    for j in range(nz):
        for i in range(nx):
            a = j * (nx + 1) + i
            b, c, d = a + 1, a + nx + 2, a + nx + 1
            for tri in (((a, d, c), (a, c, b)) if (i + j) % 2 else ((a, d, b), (b, d, c))):
                p = [verts[t] for t in tri]
                area = (p[1][0] - p[0][0]) * (p[2][2] - p[0][2]) - (p[2][0] - p[0][0]) * (p[1][2] - p[0][2])
                if abs(area) < 1e-3:
                    continue
                cx, cz = sum(v[0] for v in p) / 3, sum(v[2] for v in p) / 3
                if whole and not whole(p):
                    continue
                k = colour(cx, cz)
                if k is None:
                    continue
                faces.append(list(tri) if area < 0 else list(tri)[::-1])
                cols.append(k)
    used = sorted({i for f in faces for i in f})
    remap = {o: n for n, o in enumerate(used)}
    g = H.Geo([verts[i] for i in used], [[remap[i] for i in f] for f in faces], P["snow"])
    g.colors = cols
    g.flat, g.grad, g.occlude, g.ao, g.mat, g.solid = True, False, False, 0.0, mat, False
    if light:
        g.light = [light(verts[i][0], verts[i][2]) for i in used]
    add(node, g)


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


def snow_colour(x, z):
    # broad drifts lying north-west to south-east, and slower patches under them
    u, v = x * 0.8 + z * 0.6, z * 0.8 - x * 0.6
    drift = Q.noise(u * 0.33, v, 1.7, 3)
    broad = Q.noise(x, z, 7.0, 11)
    c = mix(P["snow_dk"], P["snow"], min(1, max(0, (drift - 0.2) * 2.2)))
    c = mix(c, P["snow_lt"], max(0, drift - 0.62) * 2.2)
    c = mix(c, P["snow_deep"], max(0, 0.42 - broad) * 1.8)
    return shade(c, rnd.uniform(0.98, 1.015))


def drifts(x, z):
    """Long soft ridges of drifted snow, painted point by point so that no facet edge shows."""
    u, v = x * 0.8 + z * 0.6, z * 0.8 - x * 0.6
    return calm(x, z) * (0.87 + 0.22 * Q.noise(u * 0.4 + Q.noise(x, z, 3.0, 61) * 1.2, v * 1.25, 1.6, 62))


def ground():
    def height(x, z):
        if path_in(x, z) > -0.55:
            return 0.001
        return 0.002 + 0.016 * Q.noise(x, z, 1.5, 5)

    sheet("static_ground", -BX, BX, -BZ, BZ, 1.08, 0.34, height, snow_colour, clamp_bounds, light=drifts)


DRY = 0.0225  # decals on the snow


def clear_snow(x, z, m):
    return path_in(x, z) < -m and not in_rects(x, z, m) and not near_post(x, z, m) and outside(x, z) < -0.3 - m


def spots(n, m, tries=4000):
    out = []
    while len(out) < n and tries:
        tries -= 1
        x, z = rnd.uniform(-BX, BX), rnd.uniform(-BZ, BZ)
        if clear_snow(x, z, m) and all(math.hypot(x - a, z - b) > m * 2.2 for a, b in out):
            out.append((x, z))
    return out


def ripples():
    """Wind ripples: a few short curved hollows side by side, only a shade darker than the snow."""
    for x, z in spots(38, 1.0):
        a = math.atan2(0.6, 0.8) + rnd.uniform(-0.2, 0.2) + math.pi / 2
        ca, sa = math.cos(a), math.sin(a)
        tone = mix(snow_colour(x, z), P["snow_deep"], 0.75)
        for k in range(rnd.randint(2, 4)):
            off = k * 0.34 - 0.4
            L = rnd.uniform(0.5, 1.15)
            pts = [(u, off + 0.14 * math.sin(math.pi * (u / L + 0.5))) for u in (-L / 2, -L / 6, L / 6, L / 2)]
            pts = [(x + ca * u - sa * v, z + sa * u + ca * v) for u, v in pts]
            for quad in Q.stroke(pts, [0.01, 0.09, 0.08, 0.01]):
                if all(clear_snow(p, q, 0.15) for p, q in quad):
                    decal("static_ground", quad, DRY, tone)


def footprints():
    """Trails of prints wandering off the paths."""
    for x, z in spots(20, 1.2):
        a = rnd.uniform(0, 2 * math.pi)
        for i in range(rnd.randint(5, 11)):
            a += rnd.uniform(-0.22, 0.22)
            x, z = x + 0.42 * math.cos(a), z + 0.42 * math.sin(a)
            side = 0.13 if i % 2 else -0.13
            px, pz = x - math.sin(a) * side, z + math.cos(a) * side
            if not clear_snow(px, pz, 0.1):
                break
            decal("static_ground", oval(px, pz, 0.15, 0.085, 6, a), DRY + 0.0005, P["snow_deep"])


def bare_things():
    st = "static_ground"
    for x, z in spots(17, 0.9):
        rx, turn = rnd.uniform(0.5, 1.1), rnd.uniform(0, 3.14)
        pts = oval(x, z, rx, rx * rnd.uniform(0.45, 0.75), 9, turn, 0.3)
        decal(st, pts, DRY + 0.0005, P["rock"], mat="stone")
        inner = [(x + (a - x) * 0.5 + 0.08, z + (b - z) * 0.5 - 0.05) for a, b in pts]
        decal(st, inner, DRY + 0.001, P["rock_lt"], mat="stone")
        for _ in range(2):
            decal(st, oval(x + rnd.uniform(-rx, rx), z + rnd.uniform(-rx, rx) * 0.6, 0.17, 0.12, 6, turn), DRY + 0.0012,
                  P["snow_dk"])
    for x, z in spots(13, 1.0):
        rx, turn = rnd.uniform(0.6, 1.05), rnd.uniform(-0.7, 0.7)
        pts = oval(x, z, rx, rx * 0.55, 12, turn, 0.16)
        decal(st, pts, DRY + 0.0006, P["ice"], mat="wet", k=0.6)
        decal(st, [(x + (a - x) * 0.45 - 0.14, z + (b - z) * 0.45 - 0.06) for a, b in pts], DRY + 0.0011, P["ice_lt"],
              mat="wet", k=0.6)
    for x, z in spots(40, 0.5):
        for _ in range(rnd.randint(3, 6)):
            a, L = rnd.uniform(-2.2, -0.9), rnd.uniform(0.14, 0.3)
            px, pz = x + rnd.uniform(-0.18, 0.18), z + rnd.uniform(-0.12, 0.12)
            decal(st, [(px - 0.025, pz), (px + 0.025, pz), (px + L * math.cos(a), pz + L * math.sin(a))], DRY + 0.0015,
                  P["grass"])
    # needles and cones under the pines
    for pid, p in POSTS.items():
        if pid.startswith("pine"):
            x, z = p["pos"]
            decal(st, oval(x, z, 1.25, 1.1, 12, 0.3, 0.2), DRY + 0.0017, mix(P["snow_deep"], P["earth"], 0.5))
            for _ in range(18):
                a, d = rnd.uniform(0, 6.28), rnd.uniform(0.5, 1.3)
                decal(st, oval(x + d * math.cos(a), z + d * math.sin(a), 0.11, 0.03, 4, rnd.uniform(0, 3.14)),
                      DRY + 0.0019, rnd.choice((P["pine_dk"], P["earth"])))


def path_bed():
    """The packed ground of the ways, its every point inside the layout's paths."""
    st = "static_paths"

    def keep(x, z):
        d = path_in(x, z)
        if -0.6 < d < 0.0:
            # pulled in to the edge of the nearest path
            a, b, hw = max(PATHS, key=lambda p: p[2] - seg_dist(x, z, p[0], p[1]))
            ax, az = a
            dx, dz = b[0] - ax, b[1] - az
            t = max(0.0, min(1.0, ((x - ax) * dx + (z - az) * dz) / (dx * dx + dz * dz)))
            cx, cz = ax + dx * t, az + dz * t
            L = math.hypot(x - cx, z - cz)
            x, z = cx + (x - cx) * (hw - 0.01) / L, cz + (z - cz) * (hw - 0.01) / L
        return clamp_bounds(x, z)

    def colour(x, z):
        d = path_in(x, z)
        if d < 0.01:
            return None
        c = mix(P["packed"], P["packed_dk"], max(0, Q.noise(x, z, 2.2, 21) - 0.4) * 1.2)
        if d < 0.62 and Q.noise(x, z, 0.5, 23) > 0.62:
            c = mix(c, P["snow_deep"], 0.4)
        return shade(c, rnd.uniform(0.97, 1.03))

    sheet(st, -BX, BX, -BZ, BZ, 0.55, 0.22, lambda x, z: 0.008, colour, keep, light=lambda x, z: calm(x, z, 1.0) * (0.68 + 0.32 * min(1.0, max(0.0, path_in(x, z) / 0.7))),
          mat="stone", whole=lambda p: all(path_in((a[0] + b[0]) / 2, (a[2] + b[2]) / 2) > -0.03 and path_in(a[0], a[2]) > -0.03
                                           for a, b in ((p[0], p[1]), (p[1], p[2]), (p[2], p[0]))))


def slabs():
    """Flagstones trodden into the ways, loosely laid and here and there lost under the snow."""
    st = "static_paths"

    def slab(cx, cz, w, d, turn, color):
        c, s = math.cos(turn), math.sin(turn)
        pts = []
        for u, v in ((-1, -0.7), (-0.7, -1), (0.75, -1), (1, -0.65), (1, 0.7), (0.7, 1), (-0.75, 1), (-1, 0.65)):
            u, v = u * w / 2 * rnd.uniform(0.9, 1.0), v * d / 2 * rnd.uniform(0.9, 1.0)
            pts.append((cx + u * c - v * s, cz + u * s + v * c))
        if any(path_in(x, z) < 0.3 or outside(x, z) > -0.1 for x, z in pts):
            return
        flat_geo(st, [(x, 0.0165 + rnd.uniform(-0.001, 0.001), z) for x, z in pts], color,
                 [calm(x, z, 1.0) for x, z in pts], "stone")

    j = 0
    z = -BZ + 0.4
    while z < BZ:
        x = -BX + (0.6 if j % 2 else 0.0)
        while x < BX:
            w = rnd.uniform(0.75, 1.15)
            cx, cz = x + w / 2, z + rnd.uniform(-0.05, 0.05)
            x += w + 0.14
            if abs(cx) < 1.8 and abs(cz) < 2.6:
                continue  # the tower has its own floor
            worn = Q.noise(cx, cz, 2.3, 31)
            if worn < 0.33 or rnd.random() < 0.08:
                continue
            c = P["slab_lt"] if rnd.random() < 0.15 else P["slab_dk"] if rnd.random() < 0.3 else P["slab"]
            slab(cx, cz, w, 0.68, rnd.uniform(-0.1, 0.1), shade(c, rnd.uniform(0.9, 1.08)))
        z += 0.84
        j += 1
    # under the bell: a regular floor of big stones round the plinth
    for i in range(4):
        for k in range(5):
            cx, cz = -1.35 + 0.9 * i, -2.0 + 1.0 * k
            slab(cx, cz, 0.8, 0.9, 0.0, shade(P["slab_lt"] if (i + k) % 2 else P["slab"], rnd.uniform(0.9, 1.05)))
    # prints in the trodden snow
    for _ in range(260):
        x, z = rnd.uniform(-BX, BX), rnd.uniform(-BZ, BZ)
        if path_in(x, z) > 0.4 and outside(x, z) < -0.3 and Q.noise(x, z, 2.3, 31) < 0.45:
            decal(st, oval(x, z, 0.14, 0.08, 6, rnd.uniform(0, 3.14)), 0.0175, rnd.choice((P["packed_dk"], P["slab_dk"])),
                  k=1.0)


def mound(node, x, z, rx, rz, h, color, turn=0.0, n=5, y0=-0.01, light=None, mat=None):
    """A low lump: a ring at the ground, a smaller ring at the top."""
    low = oval(x, z, rx, rz, n, turn, 0.18)
    top = [(x + (a - x) * 0.55 + rx * 0.05, z + (b - z) * 0.55) for a, b in low]
    v = [(a, y0, b) for a, b in low] + [(a, y0 + h * rnd.uniform(0.8, 1.0), b) for a, b in top]
    f = [[i, (i + 1) % n, n + (i + 1) % n, n + i] for i in range(n)] + [[n + i for i in range(n)]]
    g = solid(v, f + [list(range(n))[::-1]], color)
    g.flat, g.grad, g.occlude, g.ao, g.mat = True, False, False, 0.0, mat
    if light:
        g.light = [light(p[0], p[2]) for p in v]
    add(node, g)


def banks():
    """Snow thrown up along the ways, and the stones that mark them."""
    st = "static_kerbs"
    stones = []
    for a, b, hw in PATHS:
        L = math.dist(a, b)
        ux, uz = (b[0] - a[0]) / L, (b[1] - a[1]) / L
        for side in (-1, 1):
            s = rnd.uniform(0, 0.5)
            while s < L:
                off = hw + rnd.uniform(0.2, 0.32)
                x, z = a[0] + ux * s - uz * off * side, a[1] + uz * s + ux * off * side
                s += rnd.uniform(0.52, 0.82)
                if path_in(x, z) > -0.12 or in_rects(x, z, 0.35) or near_post(x, z, 0.3) or outside(x, z) > -0.5:
                    continue
                r = rnd.uniform(0.22, 0.4)
                mound(st, x, z, r * 1.55, r * 0.75, rnd.uniform(0.042, 0.058), shade(P["bank"], rnd.uniform(0.94, 1.02)),
                      math.atan2(uz, ux), light=calm)
            s = 2.2 if side > 0 else 4.4
            while s < L - 1:
                off = hw + 0.12
                x, z = a[0] + ux * s - uz * off * side, a[1] + uz * s + ux * off * side
                s += 4.6
                if (path_in(x, z) < 0.0 and not in_rects(x, z, 0.5) and not near_post(x, z, 0.6) and outside(x, z) < -0.6
                        and all(math.dist((x, z), q) > 2.0 for q in stones)):
                    stones.append((x, z))
    for x, z in stones:
        turn = rnd.uniform(-0.3, 0.3)
        k = calm(x, z, 1.0)
        g = box(x - 0.24, x + 0.24, -0.02, 0.05, z - 0.24, z + 0.24, shade(P["stone"], k), ao=0.0, grad=False)
        c, s = math.cos(turn), math.sin(turn)
        g.deform(lambda v: H.Vector((x + (v.x - x) * c - (v.z - z) * s, v.y, z + (v.x - x) * s + (v.z - z) * c)))
        g.mat = "stone"
        add(st, g)
        add(st, box(x - 0.11, x + 0.11, 0.04, 0.056, z - 0.11, z + 0.11, shade(P["stone_dk"], k), ao=0.0, grad=False, mat="stone"))
        mound(st, x + 0.17, z - 0.17, 0.15, 0.11, 0.06, P["snow"], turn, light=calm)


# ------------------------------------------------------------------ small parts used in many places
def snowcap(node, x0, x1, z0, z1, h, t=0.09, color=None):
    """Snow lying on a flat top."""
    color = color or P["roof_snow"]
    add(node, box(x0, x1, h, h + t, z0, z1, color, bevel=min(0.05, t * 0.4), taper=(0.9, 0.85), grad=False, ao=0.0))


def gable(node, x0, x1, z0, z1, eave, ridge, along_x, tiles=None, snow=None, gable_c=None, patches=True):
    """A pitched roof under snow: two thick slopes, a dark eave, the gable ends, and a ridge."""
    tiles = tiles or P["black"]
    snow = snow or P["roof_snow"]
    gable_c = gable_c or P["red_dk"]
    if along_x:
        L0, L1, W0, W1 = x0, x1, z0, z1
    else:
        L0, L1, W0, W1 = z0, z1, x0, x1
    wm = (W0 + W1) / 2

    def p(l, h, w):
        return (l, h, w) if along_x else (w, h, l)

    for w_e in (W0, W1):
        sgn = 1 if w_e > wm else -1
        T = 0.12
        rise = ridge - eave

        def slope(l0, l1, k0, h0, t, c):
            """A slab lying on the slope from the fraction k0 of the way up to the ridge."""
            w = w_e + (wm - w_e) * k0
            v = [p(l0, h0 + rise * k0, w), p(l1, h0 + rise * k0, w), p(l1, h0 + rise, wm), p(l0, h0 + rise, wm)]
            v += [(a, b + t, c_) for a, b, c_ in v]
            f = [[0, 1, 2, 3], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]]
            add(node, solid(v, f, c, grad=False, ao=0.0))

        slope(L0, L1, 0.0, eave, T, tiles)
        l = L0 + 0.04
        while l < L1 - 0.1:
            seg = min(rnd.uniform(0.45, 1.1), L1 - 0.04 - l)
            if L1 - 0.04 - l - seg < 0.3:
                seg = L1 - 0.04 - l
            k0 = rnd.uniform(0.06, 0.5) if patches else 0.08
            slope(l, l + seg, k0, eave + T, T * rnd.uniform(0.6, 1.0), shade(snow, rnd.uniform(0.9, 1.04)))
            l += seg
        if patches:
            n = max(2, int((L1 - L0) / 0.42))
            for i in range(n):
                l = L0 + (L1 - L0) * (i + 0.5) / n
                a = p(l, eave + T + 0.03, w_e - sgn * 0.02)
                b = p(l, eave + T + 0.03 + rise * 0.5, w_e + (wm - w_e) * 0.5)
                add(node, beam(a, b, 0.11, 0.07, shade(tiles, 1.5), grad=False, ao=0.0))
    for l, d in ((L0 + 0.1, 1), (L1 - 0.1, -1)):
        v = [p(l, eave + 0.05, W0 + 0.12), p(l, eave + 0.05, W1 - 0.12), p(l, ridge, wm)]
        v += [p(l + d * 0.08, b[0], b[1]) for b in ((eave + 0.05, W0 + 0.12), (eave + 0.05, W1 - 0.12), (ridge, wm))]
        add(node, solid(v, [[0, 1, 2], [3, 4, 5], [0, 1, 4, 3], [1, 2, 5, 4], [2, 0, 3, 5]], gable_c, grad=False, ao=0.0))
    add(node, beam(p(L0, ridge + 0.24, wm), p(L1, ridge + 0.24, wm), 0.26, 0.18, tiles, grad=False, ao=0.0))
    add(node, beam(p(L0 + 0.1, ridge + 0.36, wm), p(L1 - 0.1, ridge + 0.36, wm), 0.17, 0.12, snow, grad=False, ao=0.0))
    for l in (L0 + 0.05, L1 - 0.05):
        a = p(l, ridge + 0.34, wm)
        add(node, ball(a[0], a[1], a[2], 0.13, 0.16, 0.13, P["bronze_lt"], seg=6, rings=4, ao=0.0))


def rock(node, x, y, z, r, capped=True, color=None):
    color = color or (P["rock"] if rnd.random() < 0.5 else P["rock_lt"])
    n = rnd.randint(5, 7)
    low = oval(x, z, r, r * rnd.uniform(0.6, 0.95), n, rnd.uniform(0, 3.14), 0.25)
    h = r * rnd.uniform(0.55, 1.0)
    top = [(x + (a - x) * 0.6, z + (b - z) * 0.6) for a, b in low]
    v = [(a, y - 0.2, b) for a, b in low] + [(a, y + h * rnd.uniform(0.6, 1.0), b) for a, b in top]
    f = [[i, (i + 1) % n, n + (i + 1) % n, n + i] for i in range(n)] + [[n + i for i in range(n)], list(range(n))[::-1]]
    add(node, solid(v, f, color, ao=0.6, grad=False, mat="stone"))
    if capped:
        mound(node, x, z, r * 0.55, r * 0.45, r * 0.3, P["snow"], rnd.uniform(0, 3), y0=y + h * 0.72)


def pine(node, x, y, z, s, trunk_h=0.8, tiers=3, snow=None, darken=1.0, seg=7):
    """A pine under snow: skirts of dark needles, each with a lighter load on it."""
    snow = snow or P["roof_snow2"]
    add(node, cyl(x, z, y - 0.2, y + trunk_h * s + 0.2, 0.17 * s, 0.11 * s, seg=5, color=shade(P["trunk"], darken), grad=False))
    c = rnd.choice((P["pine"], P["pine2"], P["pine_dk"]))
    for i in range(tiers):
        h0 = y + (trunk_h + i * 0.62) * s
        r = (1.15 - i * 0.27) * s
        turn = rnd.uniform(0, 6.28)
        ox, oz = rnd.uniform(-0.07, 0.07) * s, rnd.uniform(-0.07, 0.07) * s
        g = lathe(x + ox, z + oz, [(r, h0 + 0.02 * s), (r * 0.1, h0 + 0.95 * s)], seg=seg,
                  color=shade(c, darken * (0.9 + 0.12 * i)), grad=False, flat=True)
        g.rot("Y", math.degrees(turn), (x + ox, 0, z + oz))
        add(node, g)
        g = lathe(x + ox, z + oz, [(r * 0.72, h0 + 0.34 * s), (r * 0.04, h0 + 1.03 * s)], seg=seg,
                  color=shade(snow, darken * rnd.uniform(0.92, 1.04)), grad=False, flat=True, ao=0.0)
        g.rot("Y", math.degrees(turn) + 14, (x + ox, 0, z + oz))
        add(node, g)


def small_bell(node, x, top, z, s=1.0):
    """A little bronze bell on a red cord."""
    add(node, cyl(x, z, top - 0.14 * s, top + 0.05, 0.03 * s, seg=4, color=P["red"], ao=0.0))
    add(node, lathe(x, z, [(0.28 * s, top - 0.66 * s), (0.23 * s, top - 0.55 * s), (0.2 * s, top - 0.3 * s), (0.14 * s, top - 0.17 * s),
                           (0.03 * s, top - 0.13 * s)], seg=10, color=P["bronze"], ao=0.0, mat="steel", grad=False))
    add(node, lathe(x, z, [(0.245 * s, top - 0.62 * s), (0.275 * s, top - 0.59 * s), (0.23 * s, top - 0.55 * s)], seg=10,
                    color=P["bronze_lt"], ao=0.0, mat="steel", grad=False))


def toro(node, x, y, z, s=1.0, lit=True):
    """A tall stone lantern beyond the play area."""
    st = P["stone"]
    add(node, cyl(x, z, y - 0.3, y + 0.18 * s, 0.34 * s, seg=6, color=P["stone_dk"], grad=False, mat="stone"))
    add(node, cyl(x, z, y + 0.18 * s, y + 0.9 * s, 0.14 * s, 0.11 * s, seg=6, color=st, grad=False, mat="stone"))
    add(node, cyl(x, z, y + 0.9 * s, y + 1.02 * s, 0.24 * s, 0.3 * s, seg=6, color=st, grad=False, mat="stone"))
    add(node, box(x - 0.15 * s, x + 0.15 * s, y + 1.02 * s, y + 1.32 * s, z - 0.15 * s, z + 0.15 * s,
                  P["glow"] if lit else P["black"], ao=0.0, grad=False))
    for dx in (-0.17, 0.17):
        for dz in (-0.17, 0.17):
            add(node, box(x + (dx - 0.035) * s, x + (dx + 0.035) * s, y + 1.0 * s, y + 1.34 * s, z + (dz - 0.035) * s,
                          z + (dz + 0.035) * s, st, grad=False, ao=0.0, mat="stone"))
    add(node, lathe(x, z, [(0.42 * s, y + 1.32 * s), (0.38 * s, y + 1.39 * s), (0.08 * s, y + 1.6 * s)], seg=6, color=P["stone_dk"],
                    grad=False, flat=True, mat="stone"))
    add(node, lathe(x, z, [(0.3 * s, y + 1.45 * s), (0.04 * s, y + 1.66 * s)], seg=6, color=P["roof_snow"], grad=False, flat=True, ao=0.0))


def yukimi(node, x, y, z, s=1.0):
    """A low wide snow-viewing lantern on three feet."""
    for i in range(3):
        a = 2.1 * i + 0.4
        add(node, beam((x + 0.42 * s * math.cos(a), y - 0.1, z + 0.42 * s * math.sin(a)),
                       (x + 0.18 * s * math.cos(a), y + 0.5 * s, z + 0.18 * s * math.sin(a)), 0.13 * s, 0.13 * s, P["stone_dk"],
                       grad=False, mat="stone"))
    add(node, cyl(x, z, y + 0.46 * s, y + 0.56 * s, 0.32 * s, seg=6, color=P["stone"], grad=False, mat="stone"))
    add(node, cyl(x, z, y + 0.56 * s, y + 0.8 * s, 0.2 * s, seg=6, color=P["glow"], ao=0.0, grad=False))
    for i in range(6):
        a = math.pi / 3 * i + math.pi / 6
        px, pz = x + 0.22 * s * math.cos(a), z + 0.22 * s * math.sin(a)
        add(node, box(px - 0.03 * s, px + 0.03 * s, y + 0.55 * s, y + 0.82 * s, pz - 0.03 * s, pz + 0.03 * s, P["stone"], ao=0.0, mat="stone"))
    add(node, lathe(x, z, [(0.62 * s, y + 0.8 * s), (0.58 * s, y + 0.87 * s), (0.1 * s, y + 1.08 * s)], seg=8, color=P["stone"],
                    grad=False, flat=True, mat="stone"))
    add(node, lathe(x, z, [(0.46 * s, y + 0.93 * s), (0.1 * s, y + 1.15 * s), (0.02, y + 1.17 * s)], seg=8, color=P["roof_snow"],
                    grad=False, flat=True, ao=0.0))


def barrel(node, x, y, z, r, h, cloth):
    add(node, lathe(x, z, [(r * 0.86, y), (r, y + h * 0.5), (r * 0.86, y + h)], seg=10, color=P["straw"], grad=False))
    add(node, lathe(x, z, [(r * 0.995, y + h * 0.32), (r * 1.04, y + h * 0.5), (r * 0.995, y + h * 0.68)], seg=10, color=cloth,
                    grad=False, mat="cloth"))
    add(node, cyl(x, z, y + h, y + h + 0.03, r * 0.8, seg=10, color=P["wood_lt"], mat="wood", grad=False))


def bench(node, x, y, z, turn, cloth):
    c, s = math.cos(turn), math.sin(turn)

    def at(g):
        return g.deform(lambda v: H.Vector((x + (v.x) * c - v.z * s, y + v.y, z + v.x * s + v.z * c)))

    add(node, at(box(-0.8, 0.8, 0.36, 0.46, -0.28, 0.28, P["wood"], bevel=0.02, mat="wood")))
    for u in (-0.65, 0.65):
        add(node, at(box(u - 0.08, u + 0.08, -0.15, 0.36, -0.22, 0.22, P["wood_dk"], mat="wood")))
    add(node, at(box(-0.55, 0.5, 0.46, 0.5, -0.3, 0.3, cloth, mat="cloth", ao=0.0)))


def banner(node, x, y, z, color, h=2.6):
    """A plain cloth banner on a bamboo pole: stripes, no letters."""
    add(node, cyl(x, z, y - 0.2, y + h, 0.045, seg=5, color=P["straw"], grad=False))
    add(node, box(x - 0.02, x + 0.62, y + h - 0.06, y + h, z - 0.03, z + 0.03, P["wood_dk"]))
    add(node, box(x + 0.08, x + 0.58, y + 0.7, y + h - 0.08, z - 0.015, z + 0.015, color, mat="cloth", ao=0.0, grad=False))
    for hh in (h - 0.45, h - 0.62):
        add(node, box(x + 0.08, x + 0.58, y + hh - 0.05, y + hh + 0.03, z - 0.022, z + 0.022, P["linen"], mat="cloth", ao=0.0, grad=False))


# ------------------------------------------------------------------ the bell tower
def tower():
    st = "static_tower"
    bx, by, bz = A["bell"]
    # a round stone on the bell's post: what is solid there, seen from above
    add(st, lathe(0, 0, [(0.5, 0.0), (0.49, 0.1), (0.4, 0.14), (0.38, 0.3), (0.3, 0.34)], seg=12, color=P["stone"], mat="stone", flat=True))
    add(st, lathe(0, 0, [(0.22, 0.34), (0.2, 0.36), (0.02, 0.36)], seg=12, color=P["black"], mat="stone", ao=0.0))
    for bid, sx in (("wall_w", -1), ("wall_e", 1)):
        b = BLOCKS[bid]
        x0, x1, z0, z1 = b["min"][0], b["max"][0], b["min"][1], b["max"][1]
        fd = "fade_" + bid
        H.node(fd, ((x0 + x1) / 2, 0, 0))
        # a footing of squared stones, in two courses, flush with the footprint
        for course, (h0, h1) in enumerate(((0.0, 0.34), (0.35, 0.66))):
            z = z0
            while z < z1 - 0.05:
                w = min(rnd.uniform(0.7, 1.2), z1 - z)
                if z1 - z - w < 0.45:
                    w = z1 - z
                add(st, box(x0, x1, h0, h1, z + 0.012, z + w - (0.0 if z + w >= z1 - 0.01 else 0.012),
                            shade(rnd.choice((P["stone"], P["stone_dk"], P["stone_lt"])), 0.92), bevel=0.04, mat="stone"))
                z += w
        # dark boards to head height, with red posts
        mx0, mx1 = x0 + 0.17, x1 - 0.17
        add(st, box(mx0, mx1, 0.66, 1.5, z0 + 0.1, z1 - 0.1, P["wood_dk"], mat="wood"))
        for i in range(10):
            z = z0 + 0.3 + i * (z1 - z0 - 0.6) / 9
            add(st, box(mx0 - 0.03, mx1 + 0.03, 0.72, 1.44, z - 0.09, z + 0.09, shade(P["wood"], rnd.uniform(0.85, 1.15)), mat="wood"))
        add(st, box(x0 + 0.04, x1 - 0.04, 1.44, 1.6, z0, z1, P["red_dk"], bevel=0.03, mat="lacquer"))
        for z in (z0 + 0.22, 0.0, z1 - 0.22):
            add(st, box((x0 + x1) / 2 - 0.22, (x0 + x1) / 2 + 0.22, 0.6, 1.6, z - 0.22, z + 0.22, P["red"], bevel=0.05, mat="lacquer"))
        # above: open timber frame, so that the bell shows through from any side
        xm = (x0 + x1) / 2
        for z in (z0 + 0.22, z1 - 0.22):
            add(fd, box(xm - 0.18, xm + 0.18, 1.6, 4.5, z - 0.18, z + 0.18, P["red"], bevel=0.05, mat="lacquer"))
            add(fd, box(xm - 0.24, xm + 0.24, 4.3, 4.45, z - 0.24, z + 0.24, P["bronze_dk"], bevel=0.02, mat="steel"))
        for h in (3.0, 4.5):
            add(fd, box(xm - 0.12, xm + 0.12, h - 0.1, h + 0.1, z0 - 0.15, z1 + 0.15, P["red_dk"], bevel=0.02, mat="lacquer"))
        for s in (-1, 1):
            add(fd, beam((xm, 3.7, s * (z1 - 0.3)), (xm, 4.45, s * (z1 - 1.0)), 0.14, 0.14, P["red_dk"], mat="lacquer"))
        # its own little roof; the middle of the tower stays open to the sky
        gable(fd, x0 - 0.14, x1 + 0.14, z0 - 0.14, z1 + 0.14, 4.6, 5.25, False)
    # a broad roof over the north side: it says "tower" and stands behind the bell, never in front of it
    fd = "fade_tower_roof"
    H.node(fd, (0, 0, -2.3))
    gable(fd, -2.55, 2.55, -3.0, -1.75, 4.75, 5.7, True, tiles=P["red_dk"])
    for x in (-1.2, 0.0, 1.2):
        small_bell(fd, x, 4.8, -1.75, 0.55)
    add(fd, box(-2.3, 2.3, 4.55, 4.75, -2.45, -2.2, P["red"], bevel=0.04, mat="lacquer"))
    # the beam the bell hangs from
    H.node("fade_tower_beam", (0, 0, 0))
    add("fade_tower_beam", box(-1.9, 1.9, 3.06, 3.32, -0.15, 0.15, P["wood_dk"], bevel=0.04, mat="wood"))
    for x in (-0.5, 0.5):
        add("fade_tower_beam", box(x - 0.07, x + 0.07, 3.03, 3.36, -0.18, 0.18, P["bronze_lt"], mat="steel", ao=0.0))
    great_bell()
    striker()


def great_bell():
    x, top, z = A["bell"]
    b = "bell"
    H.node(b, (x, top, z))
    first = len(H.NODES[b].geos)
    add(b, lathe(x, z, [(0.60, top - 2.02), (0.72, top - 2.05), (0.75, top - 1.97), (0.70, top - 1.88), (0.62, top - 1.72),
                        (0.575, top - 1.4), (0.56, top - 0.95), (0.53, top - 0.6), (0.45, top - 0.38), (0.3, top - 0.25),
                        (0.12, top - 0.19)], seg=20, color=P["bronze"], ao=0.25, mat="steel", grad=False))
    # bands and rows of bosses
    for d, r, c, w in ((1.92, 0.725, P["bronze_lt"], 0.055), (1.55, 0.6, P["patina"], 0.05), (1.02, 0.565, P["bronze_lt"], 0.035),
                       (0.55, 0.525, P["bronze_lt"], 0.035), (0.37, 0.452, P["patina"], 0.028), (0.245, 0.3, P["bronze_lt"], 0.025)):
        add(b, lathe(x, z, [(r - 0.02, top - d - w), (r + 0.035, top - d), (r - 0.03, top - d + w)], seg=20, color=c, ao=0.0, mat="steel", grad=False))
    for k in range(16):
        a = 2 * math.pi * k / 16
        for d, r in ((0.7, 0.548), (0.86, 0.56)):
            add(b, ball(x + r * math.cos(a), top - d, z + r * math.sin(a), 0.05, 0.05, 0.05, P["bronze_lt"], seg=5, rings=3, ao=0.0, mat="steel"))
    for k in range(4):  # ribs up the waist, and the bosses the beam strikes, east and west
        a = math.pi / 2 * k + math.pi / 4
        add(b, beam((x + 0.6 * math.cos(a), top - 1.55, z + 0.6 * math.sin(a)), (x + 0.55 * math.cos(a), top - 0.55, z + 0.55 * math.sin(a)),
                    0.07, 0.07, P["bronze_lt"], mat="steel", ao=0.0))
    for s in (-1, 1):
        add(b, ball(x + s * 0.57, top - 1.18, z, 0.07, 0.17, 0.17, P["bronze_lt"], seg=10, rings=5, ao=0.0, mat="steel"))
        add(b, ball(x + s * 0.63, top - 1.18, z, 0.05, 0.08, 0.08, P["gold"], seg=8, rings=4, ao=0.0, mat="steel"))
    # the crown it hangs by, and the dark inside of the mouth
    add(b, lathe(x, z, [(0.13, top - 0.2), (0.17, top - 0.13), (0.1, top - 0.07)], seg=10, color=P["bronze_dk"], ao=0.0, mat="steel"))
    for s in (-1, 1):
        add(b, beam((x + s * 0.13, top - 0.14, z), (x + s * 0.09, top, z), 0.09, 0.12, P["bronze"], mat="steel", ao=0.0))
    add(b, beam((x - 0.13, top - 0.005, z), (x + 0.13, top - 0.005, z), 0.12, 0.09, P["bronze"], mat="steel", ao=0.0))
    add(b, cyl(x, z, top - 2.045, top - 2.02, 0.56, seg=20, color=P["black"], ao=0.0))
    for g in H.NODES[b].geos[first:]:  # a size up, about its own axis
        g.deform(lambda v: H.Vector((x + (v.x - x) * 1.035, v.y, z + (v.z - z) * 1.035)))


STRIKER = (1.3, 3.1, 0.0)


def striker():
    """The log that strikes the bell, hung on two ropes beside it; it swings east and west."""
    s = "bell_striker"
    H.node(s, STRIKER)
    y = A["bell"][1] - 1.18
    add(s, beam((0.82, y, 0), (1.76, y, 0), 0.24, 0.24, P["wood_lt"], mat="wood"))
    add(s, beam((0.78, y, 0), (0.84, y, 0), 0.27, 0.27, P["endgrain"], mat="wood"))
    for x in (1.0, 1.62):
        add(s, beam((x - 0.05, y, 0), (x + 0.05, y, 0), 0.29, 0.29, P["red"], mat="lacquer"))
        add(s, beam((x, y + 0.12, 0), (x, STRIKER[1], 0), 0.05, 0.05, P["linen"], mat="cloth", ao=0.0))
    add(s, beam((0.95, STRIKER[1], 0), (1.68, STRIKER[1], 0), 0.09, 0.09, P["wood_dk"], mat="wood"))


# ------------------------------------------------------------------ the buildings of the layout
def lattice(st, x0, x1, z, h0, h1, face, glow=True):
    """A paper door with a dark lattice over it, facing +z or -z."""
    add(st, box(x0, x1, h0, h1, z - 0.02, z + 0.02, col("#d89a58", 0.22) if glow else P["black"], ao=0.0, grad=False))
    zf = z + 0.03 * face
    n = max(2, int((x1 - x0) / 0.3))
    for i in range(n + 1):
        x = x0 + (x1 - x0) * i / n
        add(st, box(x - 0.028, x + 0.028, h0, h1, zf - 0.015, zf + 0.015, P["wood_dk"], ao=0.0))
    for h in (h0, (h0 + h1) / 2, h1):
        add(st, box(x0, x1, h - 0.035, h + 0.035, zf - 0.02, zf + 0.02, P["wood_dk"], ao=0.0))


def shrine():
    st, fd = "static_blocks", "fade_shrine"
    b = BLOCKS["shrine"]
    x0, x1, z0, z1 = b["min"][0], b["max"][0], b["min"][1], b["max"][1]
    H.node(fd, ((x0 + x1) / 2, 0, (z0 + z1) / 2))
    for i in range(12):
        a = x0 + (x1 - x0) * i / 12
        add(st, box(a + (0.01 if i else 0), a + (x1 - x0) / 12 - (0.01 if i < 11 else 0), 0.0, 0.36, z0, z1,
                    shade(P["stone"] if i % 2 else P["stone_dk"], rnd.uniform(0.9, 1.05)), bevel=0.04, mat="stone"))
    add(st, box(x0 + 0.1, x1 - 0.1, 0.36, 0.46, z0 + 0.1, z1 - 0.1, P["wood"], mat="wood"))
    add(st, box(x0 + 0.55, x1 - 0.55, 0.46, 1.6, z0 + 0.55, z1 - 0.55, P["plaster"]))
    for z, face in ((z1 - 0.52, 1), (z0 + 0.52, -1)):
        for i, a in enumerate((-4.9, -2.9, -0.9, 1.1, 3.1)):
            lattice(st, a, a + 1.8, z, 0.5, 1.5, face, glow=i in (1, 2, 3))
    for x in [x0 + 0.2 + i * (x1 - x0 - 0.4) / 6 for i in range(7)]:
        for z in (z0 + 0.2, z1 - 0.2):
            add(st, box(x - 0.12, x + 0.12, 0.36, 1.6, z - 0.12, z + 0.12, P["red"], bevel=0.03, mat="lacquer"))
            add(fd, box(x - 0.11, x + 0.11, 1.6, 2.15, z - 0.11, z + 0.11, P["red"], bevel=0.02, mat="lacquer"))
    for z in (z0 + 0.2, z1 - 0.2):
        add(st, box(x0 + 0.1, x1 - 0.1, 1.02, 1.12, z - 0.05, z + 0.05, P["red_dk"], mat="lacquer"))
        add(fd, box(x0 + 0.05, x1 - 0.05, 2.0, 2.2, z - 0.1, z + 0.1, P["red_dk"], bevel=0.02, mat="lacquer"))
    add(fd, box(x0 + 0.55, x1 - 0.55, 1.6, 2.2, z0 + 0.55, z1 - 0.55, P["plaster"]))
    gable(fd, x0 - 0.14, x1 + 0.14, z0 - 0.14, z1 + 0.14, 2.2, 3.55, True, tiles=P["slate_tile"], snow=shade(P["roof_snow"], 0.84))
    # over the door: a smaller gable, a bell on a rope, plain hanging cloths
    gable(fd, -1.6, 1.6, z1 - 1.3, z1 + 0.14, 2.45, 3.3, False, gable_c=P["red"], patches=False)
    small_bell(fd, 0.0, 2.36, z1 - 0.04, 1.15)
    for x in (-3.9, -2.2, 2.2, 3.9):
        add(fd, box(x - 0.42, x + 0.42, 1.66, 2.04, z1 + 0.02, z1 + 0.07, P["indigo"], mat="cloth", ao=0.0))
        add(fd, box(x - 0.42, x + 0.42, 1.74, 1.8, z1 + 0.06, z1 + 0.09, P["linen"], mat="cloth", ao=0.0))


def tea_house():
    """West: a wooden tea house with cloths in its door and a stove pipe."""
    st, fd = "static_blocks", "fade_store_w"
    b = BLOCKS["store_w"]
    x0, x1, z0, z1 = b["min"][0], b["max"][0], b["min"][1], b["max"][1]
    H.node(fd, ((x0 + x1) / 2, 0, (z0 + z1) / 2))
    add(st, box(x0, x1, 0.0, 0.22, z0, z1, P["stone_dk"], bevel=0.04, mat="stone"))
    add(st, box(x0 + 0.12, x1 - 0.12, 0.22, 1.6, z0 + 0.12, z1 - 0.12, P["wood"], mat="wood"))
    add(fd, box(x0 + 0.12, x1 - 0.12, 1.6, 2.05, z0 + 0.12, z1 - 0.12, P["wood"], mat="wood"))
    for x in (x0 + 0.1, (x0 + x1) / 2 - 1.1, (x0 + x1) / 2 + 1.1, x1 - 0.1):
        for z in (z0 + 0.1, z1 - 0.1):
            add(st, box(x - 0.1, x + 0.1, 0.0, 1.6, z - 0.1, z + 0.1, P["wood_dk"], bevel=0.02, mat="wood"))
    lattice(st, x0 + 0.35, x0 + 1.75, z1 - 0.1, 0.62, 1.45, 1)
    lattice(st, x1 - 1.75, x1 - 0.35, z1 - 0.1, 0.62, 1.45, 1)
    add(st, box(x0 + 2.1, x1 - 2.1, 0.22, 1.55, z1 - 0.13, z1 - 0.1, P["black"], ao=0.0))
    for i in range(4):
        a = x0 + 2.12 + i * 0.45
        add(st, box(a, a + 0.41, 0.86 + 0.04 * (i % 2), 1.55, z1 - 0.09, z1 - 0.05, P["rust"], mat="cloth", ao=0.0))
    for z in (z0 + 0.8, z0 + 2.0, z0 + 3.2):
        for x, s in ((x0 + 0.1, -1), (x1 - 0.1, 1)):
            add(st, box(x - 0.04, x + 0.04, 0.5, 1.5, z - 0.3, z + 0.3, P["wood_dk"], ao=0.0))
    gable(fd, x0 - 0.14, x1 + 0.14, z0 - 0.14, z1 + 0.14, 2.0, 3.0, True, gable_c=P["wood"], tiles=P["thatch"], snow=P["snow_dk"])
    add(fd, box(x1 - 1.3, x1 - 0.85, 2.3, 3.45, z0 + 0.7, z0 + 1.15, P["iron"], mat="steel"))
    snowcap(fd, x1 - 1.38, x1 - 0.77, z0 + 0.62, z0 + 1.23, 3.45)


def storehouse():
    """East: a thick-walled white storehouse with an iron-bound door."""
    st, fd = "static_blocks", "fade_store_e"
    b = BLOCKS["store_e"]
    x0, x1, z0, z1 = b["min"][0], b["max"][0], b["min"][1], b["max"][1]
    H.node(fd, ((x0 + x1) / 2, 0, (z0 + z1) / 2))
    add(st, box(x0, x1, 0.0, 0.72, z0, z1, P["black"], bevel=0.05))
    # a chequer of pale raised tiles round the foot
    n = 9
    for i in range(n):
        a = x0 + (x1 - x0) * (i + 0.5) / n
        for z in (z1 - 0.02, z0 + 0.02):
            g = box(a - 0.2, a + 0.2, 0.16, 0.56, z - 0.02, z + 0.02, P["stone"], ao=0.0)
            g.rot("Z", 45, (a, 0.36, z))
            add(st, g)
    add(st, box(x0 + 0.1, x1 - 0.1, 0.72, 1.6, z0 + 0.1, z1 - 0.1, P["plaster"]))
    add(fd, box(x0 + 0.1, x1 - 0.1, 1.6, 2.2, z0 + 0.1, z1 - 0.1, P["plaster"]))
    mx = (x0 + x1) / 2
    add(st, box(mx - 0.75, mx + 0.75, 0.2, 1.55, z1 - 0.1, z1 - 0.04, P["iron"], mat="steel"))
    for x in (mx - 0.36, mx + 0.36):
        for h in (0.45, 0.95, 1.4):
            add(st, box(x - 0.3, x + 0.3, h - 0.035, h + 0.035, z1 - 0.06, z1 - 0.02, P["bronze_dk"], mat="steel", ao=0.0))
    for x in (mx - 2.1, mx + 2.1):
        add(st, box(x - 0.45, x + 0.45, 0.95, 1.45, z1 - 0.11, z1 - 0.06, P["iron"], mat="steel", ao=0.0))
        add(st, box(x - 0.32, x + 0.32, 1.06, 1.34, z1 - 0.07, z1 - 0.045, P["window"], ao=0.0))
    gable(fd, x0 - 0.14, x1 + 0.14, z0 - 0.14, z1 + 0.14, 2.15, 3.05, True, gable_c=P["plaster"], tiles=P["grey_tile"], snow=shade(P["roof_snow"], 0.93))


def woodpiles():
    st = "static_blocks"
    for bid, sx in (("woodpile_w", -1), ("woodpile_e", 1)):
        b = BLOCKS[bid]
        x0, x1, z0, z1 = b["min"][0], b["max"][0], b["min"][1], b["max"][1]
        add(st, box(x0, x1, 0.0, 0.12, z0, z1, P["wood_dk"], bevel=0.02, mat="wood"))
        for x in (x0 + 0.08, x1 - 0.08):
            for z in (z0 + 0.1, z1 - 0.1):
                add(st, box(x - 0.08, x + 0.08, 0.1, 1.3, z - 0.1, z + 0.1, P["wood_dk"], bevel=0.02, mat="wood"))
        r, h, row = 0.19, 0.31, 0
        while h < 1.2:
            x = x0 + 0.36 + (r if row % 2 else 0)
            while x < x1 - 0.36:
                rr = r * rnd.uniform(0.82, 1.08)
                if row < 3 or rnd.random() < 0.7:
                    za, zb = z0 + rnd.uniform(0.02, 0.18), z1 - rnd.uniform(0.02, 0.18)
                    add(st, beam((x, h, za), (x, h, zb), rr * 1.8, rr * 1.8, shade(P["wood"], rnd.uniform(0.75, 1.2)), mat="wood"))
                    for z, d in ((za, -1), (zb, 1)):
                        add(st, box(x - rr * 0.6, x + rr * 0.6, h - rr * 0.6, h + rr * 0.6, z + d * 0.02 - 0.015, z + d * 0.02 + 0.015,
                                    shade(P["endgrain"], rnd.uniform(0.75, 1.1)), mat="wood", ao=0.0))
                x += 2 * r
            h += r * 1.72
            row += 1
        for i in range(3):
            a = x0 + 0.3 + i * 1.3 + rnd.uniform(-0.1, 0.1)
            add(st, box(a, a + rnd.uniform(0.8, 1.1), h - 0.14, h - 0.02, z0 + 0.15, z1 - 0.15, P["roof_snow2"], bevel=0.05,
                        taper=(0.8, 0.7), ao=0.0, grad=False))
        ax = x0 + 1.0 if sx < 0 else x1 - 1.0
        add(st, box(ax - 0.14, ax + 0.14, h - 0.04, h + 0.06, z0 + 0.5, z0 + 0.72, P["iron"], mat="steel"))
        add(st, beam((ax, h + 0.02, z0 + 0.6), (ax + 0.55, h + 0.12, z0 + 1.0), 0.07, 0.07, P["wood_lt"], mat="wood"))


def barriers():
    st = "static_blocks"
    b = BARRIERS["sled"]
    x0, x1, z0, z1 = b["min"][0], b["max"][0], b["min"][1], b["max"][1]
    for z in (z0 + 0.05, z1 - 0.05):
        add(st, box(x0 + 0.14, x1, 0.0, 0.1, z - 0.05, z + 0.05, P["red_dk"], mat="lacquer"))
        add(st, beam((x0 + 0.04, 0.34, z), (x0 + 0.24, 0.05, z), 0.08, 0.09, P["red_dk"], mat="lacquer"))
        add(st, box(x0, x0 + 0.08, 0.3, 0.42, z - 0.05, z + 0.05, P["red_dk"], mat="lacquer"))
        for x in (x0 + 0.5, x0 + 1.15, x1 - 0.3):
            add(st, box(x - 0.05, x + 0.05, 0.08, 0.26, z - 0.04, z + 0.04, P["wood_dk"], mat="wood"))
    for i in range(5):
        z = z0 + i * (z1 - z0) / 5
        add(st, box(x0 + 0.3, x1, 0.24, 0.31, z + 0.008, z + (z1 - z0) / 5 - 0.008, shade(P["wood_lt"], rnd.uniform(0.85, 1.1)), mat="wood"))
    barrel(st, x0 + 0.72, 0.31, (z0 + z1) / 2, 0.24, 0.4, P["indigo"])
    add(st, box(x0 + 1.1, x0 + 1.65, 0.31, 0.62, z0 + 0.08, z1 - 0.1, P["straw"], bevel=0.08, mat="cloth"))
    add(st, box(x0 + 1.7, x1 - 0.05, 0.31, 0.52, z0 + 0.12, z1 - 0.05, P["rust"], bevel=0.06, mat="cloth"))
    for bid in ("snow_wall_w", "snow_wall_e"):
        b = BARRIERS[bid]
        x0, x1, z0, z1 = b["min"][0], b["max"][0], b["min"][1], b["max"][1]
        # a low dry-stone wall: two courses of rough stones, a little snow lying on some
        for h0, h1, lo, hi in ((0.0, 0.25, 0.5, 0.8), (0.25, 0.44, 0.35, 0.7)):
            z = z0
            while z < z1 - 0.05:
                w = rnd.uniform(lo, hi)
                if z1 - z - w < 0.3:
                    w = z1 - z
                top = h1 + (rnd.uniform(-0.04, 0.06) if h0 else 0.0)
                add(st, box(x0, x1, h0, top, z + 0.012 if z > z0 else z, z + w - 0.012 if z + w < z1 - 0.01 else z1,
                            shade(rnd.choice((P["stone"], P["stone_dk"], P["rock_lt"])), rnd.uniform(0.8, 1.0)), bevel=0.07,
                            grad=False, mat="stone"))
                if h0 and rnd.random() < 0.55:
                    add(st, box(x0 + 0.05, x1 - 0.05, top - 0.02, top + 0.07, z + 0.06, z + w - 0.06, P["snow_dk"],
                                bevel=0.05, taper=(0.6, 0.7), grad=False, ao=0.0))
                z += w
    b = BARRIERS["offering_box"]
    x0, x1, z0, z1 = b["min"][0], b["max"][0], b["min"][1], b["max"][1]
    add(st, box(x0 + 0.04, x1 - 0.04, 0.08, 0.42, z0 + 0.03, z1 - 0.03, P["wood"], mat="wood"))
    for x in (x0 + 0.07, x1 - 0.07):
        add(st, box(x - 0.07, x + 0.07, 0.0, 0.5, z0, z1, P["wood_dk"], bevel=0.02, mat="wood"))
    for i in range(11):
        x = x0 + 0.3 + i * (x1 - x0 - 0.6) / 10
        add(st, box(x - 0.045, x + 0.045, 0.42, 0.49, z0, z1, P["wood_lt"], mat="wood"))
        add(st, box(x - 0.03, x + 0.03, 0.1, 0.4, z0 - 0.0, z1, P["wood_dk"], mat="wood"))
    for x in (x0 + 0.55, x1 - 0.55):
        add(st, box(x - 0.09, x + 0.09, 0.14, 0.36, z1 - 0.03, z1, P["bronze_lt"], mat="steel", ao=0.0))


def posts():
    st = "static_blocks"
    for pid, p in POSTS.items():
        x, z = p["pos"]
        if pid.startswith("stone_lantern"):
            s = P["stone"]
            add(st, cyl(x, z, 0.0, 0.2, 0.34, seg=8, color=P["stone_dk"], mat="stone"))
            add(st, cyl(x, z, 0.2, 0.34, 0.26, 0.19, seg=8, color=s, mat="stone"))
            add(st, cyl(x, z, 0.34, 1.12, 0.15, 0.13, seg=8, color=s, mat="stone"))
            add(st, lathe(x, z, [(0.17, 1.08), (0.33, 1.3), (0.31, 1.4)], seg=8, color=s, mat="stone", flat=True))
            for dx in (-0.19, 0.19):
                for dz in (-0.19, 0.19):
                    add(st, box(x + dx - 0.045, x + dx + 0.045, 1.4, 1.82, z + dz - 0.045, z + dz + 0.045, s, mat="stone", ao=0.0))
            add(st, lathe(x, z, [(0.46, 1.82), (0.4, 1.9), (0.08, 2.14)], seg=8, color=P["stone_dk"], mat="stone", flat=True))
            add(st, lathe(x, z, [(0.34, 1.96), (0.12, 2.17), (0.02, 2.2)], seg=8, color=P["roof_snow"], flat=True, ao=0.0, grad=False))
            add(st, ball(x, 2.25, z, 0.07, 0.08, 0.07, s, seg=6, rings=4, mat="stone"))
        elif pid.startswith("pine"):
            add(st, cyl(x, z, 0.0, 0.18, 0.42, 0.27, seg=7, color=P["trunk"], mat="wood"))
            add(st, cyl(x, z, 0.18, 1.6, 0.27, 0.21, seg=7, color=P["trunk"], mat="wood"))
            add(st, lathe(x, z, [(0.29, 0.92), (0.31, 1.0), (0.29, 1.08)], seg=7, color=P["straw"], ao=0.0))
            for i in range(4):
                a = 1.6 * i + 0.3
                mound(st, x + 0.28 * math.cos(a), z + 0.28 * math.sin(a), 0.16, 0.13, 0.07, P["snow"], a, light=calm)
            fd = "fade_" + pid
            H.node(fd, (x, 0, z))
            add(fd, cyl(x, z, 1.6, 2.6, 0.2, 0.12, seg=6, color=P["trunk"], mat="wood"))
            for i in range(3):
                h0 = 1.95 + i * 0.6
                r = 1.08 - i * 0.24
                g = lathe(x, z, [(r * 0.5, h0 - 0.02), (r, h0 + 0.06), (r * 0.1, h0 + 0.85)], seg=9, color=shade(P["pine"], 0.95 + 0.12 * i), flat=True)
                g.rot("Y", 23 * i, (x, 0, z))
                add(fd, g)
                g = lathe(x, z, [(r * 0.72, h0 + 0.3), (r * 0.45, h0 + 0.57), (r * 0.05, h0 + 0.92)], seg=9, color=P["roof_snow2"], flat=True, ao=0.0, grad=False)
                g.rot("Y", 23 * i + 17, (x, 0, z))
                add(fd, g)


# ------------------------------------------------------------------ the gates, the stairs and the hill
GATE_W = 1.75


def land(x, z):
    """Height of the hill at a place outside the play area."""
    d = max(0.0, outside(x, z))
    y = -0.03 - min(8.0, max(0.0, d - 1.5) * 0.52)
    if d > 2.2:
        k = min(1.0, (d - 2.2) / 2.5)
        for s in A["spawns"]:
            fx, fz = s["facing"]
            px, pz = x - s["pos"][0], z - s["pos"][1]
            across = abs(px * fz - pz * fx)
            if px * fx + pz * fz < 0 and across < 3.0:
                k *= max(0.0, (across - 1.8) / 1.2)
        y += k * (Q.noise(x, z, 3.2, 41) - 0.5) * 1.6
    return y


def gate_frames():
    out = []
    for s in A["spawns"]:
        fx, fz = s["facing"]
        x, z = s["pos"]
        ex, ez = (math.copysign(BX, x), z) if fx else (x, math.copysign(BZ, z))
        out.append((s["id"], ex, ez, -fx, -fz))  # edge point and the way out
    return out


def torii(low, high, x, y, z, ox, oz, s=1.0, bell=False):
    """A red gate astride a way that runs along (ox, oz). `high` takes what stands above head height."""
    ax, az = -oz, ox  # across
    w = GATE_W * s
    top = y + 3.25 * s
    for k in (-1, 1):
        px, pz = x + ax * w * k, z + az * w * k
        add(low, cyl(px, pz, y - 1.2, y + 0.3, 0.25 * s, seg=8, color=P["black"], grad=False, mat="lacquer"))
        if low == high:
            add(low, cyl(px, pz, y + 0.3, top, 0.19 * s, 0.17 * s, seg=8, color=P["red"], grad=False, mat="lacquer"))
        else:
            add(low, cyl(px, pz, y + 0.3, 1.6, 0.19 * s, seg=8, color=P["red"], grad=False, mat="lacquer"))
            add(high, cyl(px, pz, 1.6, top, 0.19 * s, 0.17 * s, seg=8, color=P["red"], grad=False, mat="lacquer"))

    def bar(h, half, tw, th, color, up=0.0):
        pts = [(-half, h + up), (-half * 0.55, h), (half * 0.55, h), (half, h + up)]
        for (a, ha), (b, hb) in zip(pts, pts[1:]):
            add(high, beam((x + ax * a, ha, z + az * a), (x + ax * b, hb, z + az * b), tw, th, color, grad=False, mat="lacquer", ao=0.0))

    bar(top - 0.6 * s, w + 0.3 * s, 0.17 * s, 0.2 * s, P["red_dk"])
    bar(top + 0.06 * s, w + 0.55 * s, 0.3 * s, 0.2 * s, P["red"], 0.16 * s)
    bar(top + 0.24 * s, w + 0.68 * s, 0.4 * s, 0.14 * s, P["black"], 0.2 * s)
    bar(top + 0.36 * s, w + 0.5 * s, 0.3 * s, 0.1 * s, P["roof_snow"], 0.19 * s)
    add(high, beam((x, top - 0.55 * s, z), (x, top, z), 0.22 * s, 0.22 * s, P["red_dk"], mat="lacquer"))
    if bell:
        small_bell(high, x - ax * 0.85, top - 0.68 * s, z - az * 0.85, 1.25)


def gates_and_stairs():
    st = "static_gates"
    for sid, ex, ez, ox, oz in gate_frames():
        name = sid.replace("_torii", "")
        fd = "fade_door_" + name
        H.node(fd, (ex, 0, ez))
        torii(st, fd, ex + ox * 0.75, -0.02, ez + oz * 0.75, ox, oz, 1.0, bell=True)
        ax, az = -oz, ox
        south = oz > 0
        long_one = ox != 0
        n = 20 if long_one else 5 if south else 11
        for i in range(n):
            t = 0.1 + i * 0.72
            x, z = ex + ox * (t + 0.36), ez + oz * (t + 0.36)
            y = min(-0.03, land(ex + ox * t, ez + oz * t)) + 0.015
            y1 = land(ex + ox * (t + 0.72), ez + oz * (t + 0.72))
            top = max(y1, y - 0.42)
            hx, hz_ = abs(ax) * 1.55 + abs(ox) * 0.34, abs(az) * 1.55 + abs(oz) * 0.34
            add(st, box(x - hx, x + hx, top - 0.7, y, z - hz_, z + hz_, shade(P["stone_dk"] if i % 2 else P["stone"], 0.9), grad=False, mat="stone"))
            for k in (-1, 1):
                cx, cz = x + ax * 1.4 * k, z + az * 1.4 * k
                mound(st, cx, cz, 0.28, 0.24, 0.09 + rnd.random() * 0.06, P["snow_dk"], rnd.random(), y0=y - 0.01)
        # more red gates coming up the stair, smaller the farther they are
        steps = (3.6, 6.2, 8.8, 11.4, 14.0) if long_one else () if south else (3.8, 6.6)
        for j, t in enumerate(steps):
            x, z = ex + ox * t, ez + oz * t
            y = land(x, z)
            where = fd if t < 4 and y + 2.2 > 1.6 else st
            torii(st, where, x, y, z, ox, oz, 0.86 - 0.03 * j)
            if j % 2 == 0:
                for k in (-1, 1):
                    toro(st, x + ax * 2.35 * k, land(x + ax * 2.35 * k, z + az * 2.35 * k), z + az * 2.35 * k, 0.8)


def support(px, pz, x, h, z, h0=-0.1, node="static_props"):
    """A dark post at (px, pz), inside something solid or beyond the edge, with an arm to the lamp's hook."""
    add(node, box(px - 0.06, px + 0.06, h0, h + 0.3, pz - 0.06, pz + 0.06, P["wood_dk"], mat="wood"))
    add(node, lathe(px, pz, [(0.1, h + 0.3), (0.13, h + 0.36), (0.02, h + 0.46)], seg=6, color=P["roof_snow"], ao=0.0, grad=False))
    add(node, beam((px, h + 0.1, pz), (x, h + 0.1, z), 0.07, 0.07, P["wood_dk"], mat="wood"))
    add(node, box(x - 0.02, x + 0.02, h - 0.02, h + 0.1, z - 0.02, z + 0.02, P["iron"]))


def lamp(name, x, h, z, s=1.0, paper=None):
    """A warm paper lamp with dark caps, hanging from (x, h, z)."""
    paper = paper or P["lamp"]
    add(name, cyl(x, z, h - 0.12 * s, h, 0.015 * s, seg=4, color=P["iron"], ao=0.0))
    add(name, lathe(x, z, [(0.21 * s, h - 0.22 * s), (0.17 * s, h - 0.16 * s), (0.04 * s, h - 0.1 * s)], seg=8, color=P["black"], ao=0.0))
    g = lathe(x, z, [(0.16 * s, h - 0.66 * s), (0.25 * s, h - 0.53 * s), (0.25 * s, h - 0.33 * s), (0.17 * s, h - 0.22 * s)],
              seg=8, color=paper, ao=0.0, grad=False)
    g.flat = True
    add(name, g)
    add(name, lathe(x, z, [(0.245 * s, h - 0.45 * s), (0.265 * s, h - 0.43 * s), (0.245 * s, h - 0.41 * s)], seg=8, color=P["lamp_rib"], ao=0.0, grad=False))
    add(name, lathe(x, z, [(0.06 * s, h - 0.73 * s), (0.18 * s, h - 0.68 * s), (0.17 * s, h - 0.65 * s)], seg=8, color=P["black"], ao=0.0))


def lanterns():
    for i, L in enumerate(A["lanterns"]):
        x, h, z = L["pos"]
        name = "lantern_%02d" % i
        H.node(name, (x, h, z))
        if abs(x) < 1 and abs(z) < 1:  # two lamps inside the tower, clear of the bell
            for k in (-1, 1):
                lamp(name, x + 1.6 * k, h, z + 1.5, 0.85)
                add("fade_wall_w" if k < 0 else "fade_wall_e",
                    beam((k * 2.15, h + 0.05, z + 1.5), (k * 1.6, h + 0.02, z + 1.5), 0.08, 0.08, P["wood_dk"]))
        elif abs(h - 1.6) < 0.05:  # the flame in a stone lantern
            add(name, box(x - 0.14, x + 0.14, h - 0.19, h + 0.19, z - 0.14, z + 0.14, P["lamp"], ao=0.0, grad=False))
            for dx, dz in ((0.145, 0), (-0.145, 0), (0, 0.145), (0, -0.145)):
                add(name, box(x + dx - (0.008 if dx else 0.02), x + dx + (0.008 if dx else 0.02), h - 0.19, h + 0.19,
                              z + dz - (0.008 if dz else 0.02), z + dz + (0.008 if dz else 0.02), P["wood_dk"], ao=0.0))
        elif abs(z + 9.2) < 0.1:  # under the shrine eaves
            lamp(name, x, h, z, 0.95)
            support(x, -9.75, x, h, z, h0=h - 0.6)
        elif abs(z + 4.6) < 0.1:  # by the store doors
            lamp(name, x, h, z, 0.95)
            support(x, -5.12, x, h, z, h0=h - 0.7)
        elif abs(z - 7.6) < 0.1:  # from a post in the woodpile
            lamp(name, x, h, z, 0.42)
            support(x, 6.9, x, h, z, h0=0.1)
        elif abs(x) > BX - 1.5:
            lamp(name, x, h, z, 1.0)
            support(math.copysign(BX + 0.55, x), z, x, h, z)
        else:
            lamp(name, x, h, z, 1.0)
            support(x, math.copysign(BZ + 0.55, z), x, h, z)


TAKEN = []  # (x, z, r) beyond the edge


def free(x, z, r):
    for s in A["spawns"]:
        fx, fz = s["facing"]
        px, pz = x - s["pos"][0], z - s["pos"][1]
        if px * fx + pz * fz < 1.0 and abs(px * fz - pz * fx) < 2.7 + r and -(px * fx + pz * fz) < 16:
            return False
    if any(math.hypot(x - a, z - b) < r + c for a, b, c in TAKEN):
        return False
    TAKEN.append((x, z, r))
    return True


def bnode(x, z):
    if abs(z) > BZ - 2:
        return "static_backdrop_n" if z < 0 else "static_backdrop_s"
    return "static_backdrop_w" if x < 0 else "static_backdrop_e"


def terrain():
    """The hill: rings round the play area, falling away, paling to pink at the far rim."""
    st = "static_terrain"

    def ring(g, n):
        r, cx, cz = CR + g, BX - CR, BZ - CR
        out = []
        sides = [((-cx, -cz - r), (cx, -cz - r)), (cx, -cz, -math.pi / 2), ((cx + r, -cz), (cx + r, cz)), (cx, cz, 0),
                 ((cx, cz + r), (-cx, cz + r)), (-cx, cz, math.pi / 2), ((-cx - r, cz), (-cx - r, -cz)), (-cx, -cz, math.pi)]
        for k, sd in enumerate(sides):
            if len(sd) == 2:
                (ax, az), (bx, bz) = sd
                m = max(2, int(math.hypot(bx - ax, bz - az) / n))
                out += [(ax + (bx - ax) * i / m, az + (bz - az) * i / m) for i in range(m)]
            else:
                ccx, ccz, a0 = sd
                m = 8
                out += [(ccx + r * math.cos(a0 + math.pi / 2 * i / m), ccz + r * math.sin(a0 + math.pi / 2 * i / m)) for i in range(m)]
        return out

    offs = [0.0, 0.7, 1.5, 2.8, 4.3, 6.0, 8.0, 10.5, 13.5, 17.0, 22.0, 30.0]
    base = ring(0.0, 1.5)
    N = len(base)
    rings = []
    for g in offs:
        pts = ring(g, 1.5)
        # resample to N points so that neighbouring rings join up
        M = len(pts)
        res = []
        for i in range(N):
            t = i * M / N
            a, b = pts[int(t) % M], pts[(int(t) + 1) % M]
            f = t - int(t)
            x, z = a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f
            if g > 1:
                x += rnd.uniform(-0.35, 0.35)
                z += rnd.uniform(-0.35, 0.35)
            res.append((x, z))
        rings.append(res)

    def colour(x, z, d, steep):
        c = snow_colour(x, z)
        k = calm(x, z, 1.4)
        c = shade(c, k)
        if steep and Q.noise(x, z, 2.6, 51) > 0.64:
            c = mix(P["rock"], P["rock_lt"], Q.noise(x, z, 0.8, 52))
        fade = min(0.78, max(0.0, (d - 2.0) / 18.0))
        c = mix(c, P["haze"], fade)
        # the pink of the coming morning, on the far slopes to the north and east
        side = min(1.0, max(0.0, (-z - 12) / 12.0 + max(0.0, x - 20) / 14.0))
        pink = min(1.0, max(0.0, (d - 8.5) / 6.0)) * (0.35 + 0.65 * side)
        if pink > 0:
            tone = mix(P["pink_dk"], P["pink"], max(0.0, Q.noise(x, z, 3.0, 53) * 1.8 - 0.7))
            c = mix(c, (tone[0], tone[1], tone[2], 0.07), pink * 0.7)
        if steep and Q.noise(x, z, 4.5, 54) > 0.6:
            c = mix(c, P["pine_dk"], 0.55)  # woods too far off to tell tree from tree
        return c

    for j in range(len(offs) - 1):
        a, b = rings[j], rings[j + 1]
        for i in range(N):
            k = (i + 1) % N
            quad = [a[i], a[k], b[k], b[i]]
            for tri in ((quad[0], quad[1], quad[2]), (quad[0], quad[2], quad[3])):
                pts = [(x, land(x, z), z) for x, z in tri]
                cx, cz = sum(p[0] for p in tri) / 3, sum(p[1] for p in tri) / 3
                flat_geo(st, pts, colour(cx, cz, outside(cx, cz), j >= 3))


def bell_frame(x, z, turn):
    """A small bell of its own on an open frame: at each corner of the hill."""
    node = bnode(x, z)
    y = land(x, z)
    c, s = math.cos(turn), math.sin(turn)
    TAKEN.append((x, z, 1.7))
    add(node, box(x - 0.9, x + 0.9, y - 1.0, y + 0.14, z - 0.9, z + 0.9, P["stone_dk"], bevel=0.05, grad=False, mat="stone"))
    snowcap(node, x - 0.85, x + 0.85, z - 0.85, z + 0.85, y + 0.13, 0.05, P["snow_dk"])
    for k in (-1, 1):
        px, pz = x + c * 0.72 * k, z + s * 0.72 * k
        add(node, cyl(px, pz, y, y + 2.55, 0.12, seg=8, color=P["red"], grad=False, mat="lacquer"))
    a, b = (x - c * 1.05, y + 2.4, z - s * 1.05), (x + c * 1.05, y + 2.4, z + s * 1.05)
    add(node, beam(a, b, 0.14, 0.16, P["red_dk"], mat="lacquer"))
    add(node, beam((a[0], y + 2.62, a[2]), (b[0], y + 2.62, b[2]), 0.22, 0.13, P["black"], mat="lacquer"))
    add(node, beam((a[0], y + 2.73, a[2]), (b[0], y + 2.73, b[2]), 0.14, 0.09, P["roof_snow"], ao=0.0, grad=False))
    small_bell(node, x, y + 1.85, z, 2.1)
    add(node, cyl(x, z, y + 1.8, y + 2.35, 0.04, seg=4, color=P["red"], ao=0.0))


def hall(x, z, w, d, h, along_x=True, red=True):
    """A shrine building on a terrace below the summit."""
    node = bnode(x, z)
    y = min(land(x, z) + 0.5, -0.4)
    TAKEN.append((x, z, max(w, d) / 2 + 0.6))
    add(node, box(x - w / 2 - 0.4, x + w / 2 + 0.4, y - 4.0, y, z - d / 2 - 0.4, z + d / 2 + 0.4, P["stone_dk"], bevel=0.08, grad=False, mat="stone"))
    add(node, box(x - w / 2, x + w / 2, y, y + h, z - d / 2, z + d / 2, P["plaster"] if not red else P["wood"], grad=False))
    for i in range(int(w / 1.2) + 1):
        px = x - w / 2 + i * w / int(w / 1.2)
        add(node, box(px - 0.1, px + 0.1, y, y + h, z + d / 2 - 0.02, z + d / 2 + 0.12, P["red"], grad=False, mat="lacquer"))
    for i in range(int(w / 1.2)):
        px = x - w / 2 + (i + 0.5) * w / int(w / 1.2)
        if i % 3 != 1:
            add(node, box(px - 0.3, px + 0.3, y + 0.3, y + h - 0.35, z + d / 2 - 0.02, z + d / 2 + 0.04, P["window"], ao=0.0, grad=False))
    gable(node, x - w / 2 - 0.55, x + w / 2 + 0.55, z - d / 2 - 0.55, z + d / 2 + 0.55, y + h, y + h + 1.15, along_x)


def village(cx, cz):
    """Far below: the fair of lanterns (west) and the Bathhouse's roofs with its chimneys (east), all very small."""
    node = bnode(cx, cz)
    fair = cx < 0
    base = land(cx, cz) + 0.35
    TAKEN.append((cx, cz, 4.6))
    add(node, cyl(cx, cz, base - 3.0, base, 4.3, seg=12, color=mix(P["snow_deep"], P["haze"], 0.55), grad=False, ao=0.0))
    if fair:
        for i in range(24):
            x, z = cx - 3.0 + 1.2 * (i % 6) + rnd.uniform(-0.2, 0.2), cz - 2.1 + 1.35 * (i // 6) + rnd.uniform(-0.2, 0.2)
            c = P["violet"] if i % 3 else P["gold"]
            add(node, box(x - 0.34, x + 0.34, base, base + 0.35, z - 0.28, z + 0.28, P["wood_dk"], grad=False, ao=0.0))
            add(node, box(x - 0.45, x + 0.45, base + 0.35, base + 0.65, z - 0.38, z + 0.38, c, taper=(0.3, 0.4), grad=False, ao=0.0, mat="cloth"))
        for i in range(34):
            x, z = cx + rnd.uniform(-3.6, 3.6), cz + rnd.uniform(-2.8, 2.8)
            add(node, box(x - 0.09, x + 0.09, base + 0.62, base + 0.82, z - 0.09, z + 0.09, P["lamp"], ao=0.0, grad=False))
        torii(node, node, cx, base, cz + 3.3, 0, 1, 0.38)
        add(node, box(cx - 0.35, cx + 0.35, base, base + 1.5, cz - 0.35, cz + 0.35, P["red_dk"], grad=False))
        add(node, lathe(cx, cz, [(0.75, base + 1.45), (0.05, base + 2.2)], seg=6, color=P["violet"], flat=True, grad=False))
    else:
        for x, z, w, d in ((-1.8, -1.0, 2.6, 1.7), (1.2, -1.5, 2.2, 1.5), (0.0, 0.7, 3.2, 1.6), (-2.4, 1.6, 1.6, 1.3), (2.6, 1.0, 1.5, 1.6)):
            x, z = cx + x, cz + z
            add(node, box(x - w / 2, x + w / 2, base, base + 0.6, z - d / 2, z + d / 2, P["plaster"], grad=False, ao=0.0))
            gable(node, x - w / 2 - 0.2, x + w / 2 + 0.2, z - d / 2 - 0.2, z + d / 2 + 0.2, base + 0.6, base + 1.2, True,
                  tiles=P["teal_roof"], snow=P["teal_roof"], gable_c=P["plaster"], patches=False)
            for k in (-0.3, 0.3):
                add(node, box(x + k * w - 0.12, x + k * w + 0.12, base + 0.15, base + 0.45, z + d / 2, z + d / 2 + 0.05, P["window"], ao=0.0, grad=False))
        for x, z in ((-0.4, -2.6), (2.9, -0.6)):
            add(node, box(cx + x - 0.22, cx + x + 0.22, base, base + 2.2, cz + z - 0.22, cz + z + 0.22, P["rust"], grad=False))
            for i, (dx, dh, r) in enumerate(((0.1, 2.6, 0.32), (0.4, 3.1, 0.45), (0.9, 3.6, 0.55))):
                add(node, ball(cx + x + dx, base + dh, cz + z, r, r * 0.6, r, mix(P["linen"], P["haze"], 0.35 + 0.15 * i), seg=7, rings=4, ao=0.0))


def scenery():
    # the four corners: a bell each
    for sx, sz in ((-1, -1), (1, -1), (-1, 1), (1, 1)):
        k = (CR + 1.7) * 0.7071
        bell_frame(sx * (BX - CR + k), sz * (BZ - CR + k), math.atan2(sx * sz * 0.7, 0.7) * -1)
    # halls below the north edge, and smaller ones to the sides
    hall(0.0, -23.6, 8.0, 3.6, 1.7)
    hall(-17.0, -23.0, 4.2, 2.8, 1.3, red=False)
    hall(17.5, -22.6, 4.6, 3.0, 1.4)
    hall(-30.0, -9.5, 3.2, 4.6, 1.3, along_x=False)
    hall(30.0, 9.5, 3.2, 4.2, 1.2, along_x=False, red=False)
    village(-33.0, -24.0)
    village(33.0, -23.0)
    # an edge to the summit: rail, stones and drifts
    edge_dressing()
    # things standing about, close to the edge where they are seen
    def place(n, r, d0, d1, make, south=True):
        done = tries = 0
        while done < n and tries < 6000:
            tries += 1
            x, z = rnd.uniform(-BX - d1, BX + d1), rnd.uniform(-BZ - d1, BZ + (d1 if south else 0))
            d = outside(x, z)
            if d0 < d < d1 and z < BZ + 6.0 and free(x, z, r):
                make(x, land(x, z), z, done)
                done += 1

    cloths = [P[k] for k in ("indigo", "rust", "ochre", "plum", "teal_cloth")]
    place(12, 0.8, 1.2, 4.0, lambda x, y, z, i: toro(bnode(x, z), x, y, z, rnd.uniform(0.85, 1.15)))
    place(8, 0.9, 1.3, 5.0, lambda x, y, z, i: yukimi(bnode(x, z), x, y, z, rnd.uniform(0.85, 1.2)))
    place(14, 0.6, 1.0, 4.5, lambda x, y, z, i: banner(bnode(x, z), x, y, z, cloths[i % 5], rnd.uniform(2.1, 2.9) if z < BZ else 1.7))

    def stack(x, y, z, i):
        node = bnode(x, z)
        add(node, box(x - 0.9, x + 0.9, y - 0.6, y + 0.1, z - 0.4, z + 0.4, P["wood_dk"], grad=False))
        for k in range(3):
            barrel(node, x - 0.58 + 0.58 * k, y + 0.1, z, 0.28, 0.5, cloths[(i + k) % 5])
        for k in range(2 if i % 2 else 1):
            barrel(node, x - 0.29 + 0.58 * k, y + 0.64, z, 0.28, 0.5, cloths[(i + k + 3) % 5])

    place(6, 1.2, 1.2, 4.0, stack)
    place(9, 1.0, 1.0, 3.5, lambda x, y, z, i: bench(bnode(x, z), x, y, z, rnd.uniform(-0.6, 0.6), cloths[(i + 2) % 5]))

    def trough(x, y, z, i):
        node = bnode(x, z)
        add(node, box(x - 0.75, x + 0.75, y - 0.3, y + 0.55, z - 0.45, z + 0.45, P["stone"], bevel=0.08, grad=False, mat="stone"))
        add(node, box(x - 0.6, x + 0.6, y + 0.5, y + 0.56, z - 0.3, z + 0.3, P["ice"], mat="wet", ao=0.0, grad=False))
        add(node, beam((x + 0.4, y + 0.9, z - 0.7), (x + 0.1, y + 0.75, z - 0.1), 0.1, 0.1, P["straw"]))
        add(node, beam((x - 0.5, y + 0.6, z), (x + 0.3, y + 0.6, z + 0.25), 0.05, 0.05, P["wood_lt"], mat="wood"))
        add(node, cyl(x - 0.5, z, y + 0.55, y + 0.72, 0.1, seg=7, color=P["wood_lt"], mat="wood"))

    place(4, 1.2, 1.2, 5.0, trough)

    def snowman(x, y, z, i):
        node = bnode(x, z)
        add(node, ball(x, y + 0.34, z, 0.45, 0.4, 0.45, P["snow"], seg=8, rings=5, ao=0.5))
        add(node, ball(x, y + 0.86, z, 0.29, 0.27, 0.29, P["snow_lt"], seg=8, rings=5, ao=0.5))
        add(node, cyl(x, z, y + 1.06, y + 1.2, 0.2, 0.16, seg=8, color=cloths[i % 5], mat="cloth"))
        for k in (-0.09, 0.09):
            add(node, box(x + k - 0.03, x + k + 0.03, y + 0.9, y + 0.96, z + 0.25, z + 0.3, P["black"], ao=0.0))

    place(3, 0.8, 1.0, 4.0, snowman)

    def cart(x, y, z, i):
        node = bnode(x, z)
        add(node, box(x - 0.8, x + 0.8, y + 0.42, y + 0.56, z - 0.45, z + 0.45, P["wood"], mat="wood"))
        for k in (-0.55, 0.55):
            g = cyl(x + 0.2, z, -0.06, 0.06, 0.42, seg=10, color=P["wood_dk"], mat="wood")
            g.rot("X", 90, (x + 0.2, 0, z))
            g.move((0, y + 0.42, k))
            add(node, g)
        add(node, beam((x - 0.8, y + 0.5, z), (x - 1.6, y + 0.1, z), 0.09, 0.09, P["wood_lt"], mat="wood"))
        for k in range(3):
            add(node, box(x - 0.65 + k * 0.45, x - 0.25 + k * 0.45, y + 0.56, y + 0.9 + 0.08 * (k % 2), z - 0.3, z + 0.3, P["straw"], bevel=0.1, mat="cloth"))

    place(3, 1.5, 1.2, 4.5, cart)
    place(32, 0.55, 0.9, 7.0, lambda x, y, z, i: rock(bnode(x, z), x, y, z, rnd.uniform(0.3, 0.9) * (0.6 if z > BZ else 1)))
    # pines, in clumps, thicker farther off
    place(38, 0.95, 1.8, 6.5, lambda x, y, z, i: pine(bnode(x, z), x, y, z, rnd.uniform(0.8, 1.35) * (0.6 if z > BZ else 1)), south=True)
    place(44, 0.9, 5.5, 17.0, lambda x, y, z, i: pine(bnode(x, z), x, y, z, rnd.uniform(0.9, 1.6), darken=max(0.55, 1 - outside(x, z) * 0.025),
                                                      tiers=2 if i % 3 == 0 else 3, seg=6))

    def drift(x, y, z, i):
        node = bnode(x, z)
        for k in range(rnd.randint(1, 3)):
            r = rnd.uniform(0.3, 0.8)
            mound(node, x + rnd.uniform(-0.5, 0.5), z + rnd.uniform(-0.5, 0.5), r, r * 0.7, r * 0.45, shade(P["snow"], calm(x, z, 1.4) * rnd.uniform(0.9, 1.0)), rnd.random() * 3, n=5, y0=y - 0.1)

    place(28, 0.45, 0.8, 8.0, drift)


def edge_dressing():
    """A low red rail with gaps, broken by rocks and drifts: where the flat summit ends."""
    def run(a, b):
        L = math.dist(a, b)
        ux, uz = (b[0] - a[0]) / L, (b[1] - a[1]) / L
        s = 0.3
        while s < L - 0.3:
            seg = rnd.uniform(2.2, 4.4)
            e = min(L, s + seg)
            mx, mz = a[0] + ux * (s + e) / 2, a[1] + uz * (s + e) / 2
            gate = any(math.hypot(a[0] + ux * t - ex, a[1] + uz * t - ez) < GATE_W + 1.0
                       for _, ex, ez, ox, oz in gate_frames() for t in (s, e, (s + e) / 2))
            kind = rnd.random()
            if not gate and e - s > 1.0:
                node = bnode(mx, mz)
                if kind < 0.62:
                    n = max(1, int((e - s) / 1.0))
                    for i in range(n + 1):
                        t = s + (e - s) * i / n
                        x, z = a[0] + ux * t, a[1] + uz * t
                        add(node, box(x - 0.08, x + 0.08, -0.4, 0.7, z - 0.08, z + 0.08, P["red"], mat="lacquer", grad=False))
                        add(node, box(x - 0.11, x + 0.11, 0.7, 0.78, z - 0.11, z + 0.11, P["roof_snow"], ao=0.0, grad=False))
                    for h in (0.34, 0.6):
                        add(node, beam((a[0] + ux * s, h, a[1] + uz * s), (a[0] + ux * e, h, a[1] + uz * e), 0.07, 0.1, P["red_dk"], mat="lacquer", grad=False))
                else:
                    t = s
                    while t < e:
                        rock(node, a[0] + ux * t + rnd.uniform(-0.1, 0.1), -0.05, a[1] + uz * t + rnd.uniform(-0.1, 0.1), rnd.uniform(0.3, 0.5))
                        t += 0.7
            s = e + rnd.uniform(0.2, 0.7)

    o = 0.68
    cx, cz = BX - CR, BZ - CR
    run((-cx, -BZ - o), (cx, -BZ - o))
    run((-cx, BZ + o), (cx, BZ + o))
    run((-BX - o, -cz), (-BX - o, cz))
    run((BX + o, -cz), (BX + o, cz))
    for sx, sz in ((-1, -1), (1, -1), (-1, 1), (1, 1)):
        r = CR + o
        pts = [(sx * (cx + r * math.sin(math.pi / 2 * i / 4)), sz * (cz + r * math.cos(math.pi / 2 * i / 4))) for i in range(5)]
        for p, q in zip(pts, pts[1:]):
            run(p, q)


# ------------------------------------------------------------------ assemble
MATS = {"wood": ("wood", "wood_lt", "wood_dk", "trunk", "endgrain"), "stone": ("stone", "stone_dk", "stone_lt", "rock", "rock_lt"),
        "lacquer": ("red", "red_dk"), "steel": ("bronze", "bronze_lt", "bronze_dk", "iron"),
        "cloth": ("indigo", "rust", "ochre", "plum", "teal_cloth", "linen", "straw")}


def surfaces():
    known = {tuple(round(v, 5) for v in P[k][:3]): mat for mat, keys in MATS.items() for k in keys}
    for name, node in H.NODES.items():
        if name in ("static_ground", "static_paths", "static_terrain") or name.startswith("static_backdrop"):
            continue
        for g in node.geos:
            if g.mat is None and g.colors:
                mat = known.get(tuple(round(v, 5) for v in g.colors[0][:3]))
                if mat:
                    g.mat = mat


def cheap_ao():
    for name, n in H.NODES.items():
        for g in n.geos:
            if not g.verts:
                continue
            xs, ys, zs = [v.x for v in g.verts], [v.y for v in g.verts], [v.z for v in g.verts]
            size = max(max(xs) - min(xs), max(ys) - min(ys), max(zs) - min(zs))
            if name.startswith(("lantern_", "static_backdrop", "static_terrain")) or size < 0.45:
                g.ao = 0.0


def main():
    C.reset_scene()
    ground()
    ripples()
    footprints()
    bare_things()
    path_bed()
    slabs()
    banks()
    tower()
    shrine()
    tea_house()
    storehouse()
    woodpiles()
    barriers()
    posts()
    gates_and_stairs()
    lanterns()
    terrain()
    scenery()
    print("GEOMETRY", sum(len(g.verts) for n in H.NODES.values() for g in n.geos), "verts", time.time() - T0, flush=True)
    cheap_ao()
    surfaces()
    H.to_blender()
    objs = C.build(list(H.NODES.values()), grad=(0.0, 2.6, 0.82, 1.06), ao_dist=0.7, ao_strength=0.75, ao_rays=14, cull=False,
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
    trial = os.environ.get("SNOW_OUT")
    out = os.path.join(ROOT, trial or "app/assets/models", "snow.glb")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    C.save_blend(os.path.join(ROOT, trial or "art/arena", "snow.blend"))
    C.export_glb(out, list(bpy.context.scene.objects))
    print("WROTE", out, os.path.getsize(out))


main()
