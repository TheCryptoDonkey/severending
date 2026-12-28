"""Parts of the fair that are used more than once: masks, fans, drums, bells.

Every part is modelled in its own frame, x to its right as you look out of it, y up, z forwards (out of its face),
and placed with `stand` or `aim`. Both are pure rotations, so faces keep their winding.
"""

import math

import helpers as H
from helpers import Vector, ball, beam, box, col, cyl, lathe, mix, shade, solid

INK = col("#2a1c2e")
CREAM = col("#e6d8b8")
GOLD = col("#d8a347")
RED = col("#c0403c")
TEAL = col("#2f7f86")
INDIGO = col("#343a80")
PLUM = col("#7c4080")
STRAW = col("#cdb27a")
WOOD = col("#8a5a3c")
WOOD_DK = col("#4b2b33")
BRONZE = col("#a8742f")
BRONZE_LT = col("#dcab52")


def frame(origin, right, up, front):
    o, r, u, f = Vector(origin), Vector(right), Vector(up), Vector(front)
    return lambda v: o + r * v.x + u * v.y + f * v.z


def aim(geos, origin, front, roll=0.0, up=(0, 1, 0)):
    """Turn parts so that z looks along `front`, as upright as that allows, then roll them in their own plane."""
    f = Vector(front).normalized()
    r = Vector(up).cross(f).normalized()
    u = f.cross(r)
    c, s = math.cos(roll), math.sin(roll)
    r, u = r * c + u * s, u * c - r * s
    fn = frame(origin, r, u, f)
    for g in geos:
        g.verts = [fn(v) for v in g.verts]
    return geos


def slab(points, z0, z1, color, **kw):
    """Extrude an outline [(x, y)] along z."""
    n = len(points)
    v = [(x, y, z0) for x, y in points] + [(x, y, z1) for x, y in points]
    f = [list(range(n)), [n + i for i in range(n)][::-1]]
    f += [[i, n + i, n + (i + 1) % n, (i + 1) % n] for i in range(n)]
    return solid(v, f, color, **kw)


def oval(rx, ry, n=10, x=0.0, y=0.0, turn=0.0):
    out = []
    for i in range(n):
        a = 2 * math.pi * i / n
        px, py = rx * math.cos(a), ry * math.sin(a)
        out.append((x + px * math.cos(turn) - py * math.sin(turn), y + px * math.sin(turn) + py * math.cos(turn)))
    return out


# ------------------------------------------------------------------ masks
def _dome(outline, depth, color, rings=(1.0, 0.86, 0.55)):
    """A face: a closed shell bulging out of a flat back, over an outline [(x, y)]."""
    n = len(outline)
    cx = sum(p[0] for p in outline) / n
    cy = sum(p[1] for p in outline) / n
    v, f = [], []
    for t in rings:
        z = depth * math.sqrt(max(0.0, 1 - t * t)) + 0.03
        v += [(cx + (x - cx) * t, cy + (y - cy) * t, z) for x, y in outline]
    v.append((cx, cy, depth + 0.03))
    top = len(v) - 1
    for k in range(len(rings) - 1):
        a, b = k * n, (k + 1) * n
        f += [[a + i, a + (i + 1) % n, b + (i + 1) % n, b + i] for i in range(n)]
    last = (len(rings) - 1) * n
    f += [[last + i, last + (i + 1) % n, top] for i in range(n)]
    base = len(v)
    v += [(x, y, 0.0) for x, y in outline]
    f += [[i, base + i, base + (i + 1) % n, (i + 1) % n] for i in range(n)]
    f.append([base + i for i in range(n)][::-1])
    g = H.outward(H.Geo(v, f, color))
    g.sharp = 50
    return g


MASKS = ("fox", "ogre", "cat", "crow", "laugh")


def mask(kind, w=1.0, depth=0.24, glow=0.05):
    """A festival face about `w` wide and 1.1 `w` high, centred on the origin, looking along z."""
    def c(h):
        return col(h, glow)

    out = []

    def surf(x, y):
        t = min(1.0, math.hypot(x / 0.5, y / 0.55))
        return depth * math.sqrt(max(0.0, 1 - t * t)) + 0.03

    def mark(points, color, lift=0.035, sink=0.05):
        """A painted feature, thick enough to follow the bulge of the face."""
        zs = [surf(x, y) for x, y in points]
        n = len(points)
        v = [(x, y, z - sink) for (x, y), z in zip(points, zs)] + [(x, y, z + lift) for (x, y), z in zip(points, zs)]
        f = [list(range(n)), [n + i for i in range(n)][::-1]]
        f += [[i, n + i, n + (i + 1) % n, (i + 1) % n] for i in range(n)]
        out.append(solid(v, f, color, ao=0.0, grad=False))

    def pair(points, color, **kw):
        mark(points, color, **kw)
        mark([(-x, y) for x, y in points][::-1], color, **kw)

    ink = c("#241826")
    if kind == "fox":
        face = c("#ece4d6")
        red = c("#c8443c")
        out.append(_dome([(0.0, -0.55), (0.2, -0.42), (0.42, -0.08), (0.48, 0.2), (0.36, 0.42), (0.0, 0.46),
                          (-0.36, 0.42), (-0.48, 0.2), (-0.42, -0.08), (-0.2, -0.42)], depth, face))
        for s in (-1, 1):
            ear = [(0.14 * s, 0.38), (0.48 * s, 0.26), (0.46 * s, 0.68)]
            out.append(slab(ear, 0.0, 0.1, face, ao=0.0))
            out.append(slab([(0.24 * s, 0.4), (0.42 * s, 0.34), (0.42 * s, 0.58)], 0.09, 0.125, red, ao=0.0))
        pair([(0.1, 0.05), (0.24, 0.17), (0.4, 0.2), (0.28, 0.05)], ink)
        pair([(0.14, 0.27), (0.3, 0.37), (0.38, 0.33), (0.2, 0.24)], red)
        mark([(-0.07, 0.42), (0.0, 0.2), (0.07, 0.42)], red)
        mark(oval(0.075, 0.05, 6, 0, -0.4), ink, lift=0.06)
        pair([(0.16, -0.16), (0.4, -0.02), (0.36, -0.1)], red)
        pair([(0.12, -0.26), (0.3, -0.18), (0.26, -0.25)], red)
    elif kind == "ogre":
        face = c("#c23a34")
        out.append(_dome([(0.0, -0.52), (0.26, -0.46), (0.46, -0.24), (0.5, 0.08), (0.42, 0.36), (0.18, 0.5),
                          (-0.18, 0.5), (-0.42, 0.36), (-0.5, 0.08), (-0.46, -0.24), (-0.26, -0.46)], depth, face))
        for s in (-1, 1):
            out.append(slab([(0.12 * s, 0.4), (0.38 * s, 0.34), (0.34 * s, 0.54), (0.42 * s, 0.74), (0.18 * s, 0.6)],
                            0.0, 0.14, c("#e0b452"), ao=0.0))
        pair([(0.07, 0.12), (0.4, 0.3), (0.42, 0.18), (0.12, 0.02)], ink, lift=0.06)
        pair(oval(0.1, 0.085, 7, 0.22, 0.03), c("#f2d264"))
        pair(oval(0.045, 0.045, 5, 0.2, 0.03), ink, lift=0.05)
        mark(oval(0.12, 0.08, 7, 0, -0.1), c("#8e2430"), lift=0.09)
        mark([(-0.3, -0.18), (0.3, -0.18), (0.26, -0.36), (-0.26, -0.36)], ink)
        for x in (-0.22, 0.22):
            mark([(x - 0.06, -0.36), (x + 0.06, -0.36), (x, -0.16)], c("#f2e8cc"), lift=0.06)
        mark([(-0.12, -0.18), (0.12, -0.18), (0.1, -0.26), (-0.1, -0.26)], c("#f2e8cc"), lift=0.05)
    elif kind == "cat":
        face = c("#e8c98a")
        out.append(_dome(oval(0.5, 0.45, 12, 0, -0.02), depth, face))
        for s in (-1, 1):
            out.append(slab([(0.1 * s, 0.32), (0.46 * s, 0.14), (0.42 * s, 0.56)], 0.0, 0.1, c("#7a4a4a"), ao=0.0))
        mark([(-0.1, 0.42), (0.1, 0.42), (0.05, 0.2), (-0.05, 0.2)], c("#7a4a4a"))
        pair(oval(0.1, 0.12, 8, 0.2, 0.06), ink)
        pair(oval(0.035, 0.045, 5, 0.17, 0.1), c("#f6eed8"), lift=0.05)
        mark([(-0.06, -0.08), (0.06, -0.08), (0.0, -0.15)], c("#d06a72"), lift=0.05)
        pair([(0.0, -0.15), (0.03, -0.2), (0.2, -0.26), (0.22, -0.2)], ink)
        for y in (-0.06, -0.15):
            pair([(0.3, y), (0.48, y + 0.05), (0.48, y + 0.02), (0.3, y - 0.035)], ink)
    elif kind == "crow":
        face = c("#3a5a9a")
        out.append(_dome([(0.0, -0.46), (0.3, -0.36), (0.48, -0.06), (0.46, 0.24), (0.26, 0.46), (0.0, 0.52),
                          (-0.26, 0.46), (-0.46, 0.24), (-0.48, -0.06), (-0.3, -0.36)], depth, face))
        for s in (-1, 1):
            for k in range(3):
                out.append(slab([(0.3 * s, 0.24 + 0.08 * k), (0.62 * s, 0.34 + 0.14 * k), (0.26 * s, 0.38 + 0.08 * k)],
                                0.0, 0.07, c("#5b84c4") if k % 2 else c("#2f4680"), ao=0.0))
        pair(oval(0.15, 0.15, 9, 0.2, 0.1), c("#efe6cc"))
        pair(oval(0.07, 0.08, 7, 0.18, 0.09), ink, lift=0.06)
        # beak: a wedge that stands out of the face
        v = [(-0.15, 0.04, 0.12), (0.15, 0.04, 0.12), (0.13, -0.2, 0.12), (-0.13, -0.2, 0.12), (0.0, -0.3, depth + 0.3 * w)]
        out.append(solid(v, [[0, 1, 2, 3], [0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]], c("#e2a83e"), ao=0.0))
    else:  # laugh
        face = c("#e0823e")
        out.append(_dome(oval(0.48, 0.52, 12), depth, face))
        out.append(slab([(-0.42, 0.26), (-0.3, 0.6), (0.0, 0.7), (0.3, 0.6), (0.42, 0.26), (0.0, 0.4)], 0.0, 0.17,
                        c("#3f8580"), ao=0.0))
        out.append(slab([(0.3, 0.4), (0.62, 0.5), (0.56, 0.3)], 0.02, 0.12, c("#3f8580"), ao=0.0))
        pair([(0.08, 0.05), (0.2, 0.15), (0.34, 0.05), (0.32, 0.0), (0.2, 0.08), (0.1, 0.0)], ink, lift=0.045)
        pair([(0.1, 0.22), (0.24, 0.29), (0.34, 0.24), (0.24, 0.24)], ink)
        pair(oval(0.09, 0.07, 7, 0.32, -0.12), c("#c8443c"))
        mark([(-0.24, -0.14), (0.24, -0.14), (0.16, -0.36), (-0.16, -0.36)], ink)
        mark([(-0.17, -0.14), (0.17, -0.14), (0.14, -0.21), (-0.14, -0.21)], c("#f2e8cc"), lift=0.05)
    for g in out:
        g.verts = [Vector((v.x * w, v.y * w, v.z * (1.0 if w > 0.7 else 0.8))) for v in g.verts]
        g.mat = "wood"
    return out


# ------------------------------------------------------------------ fans
def fan(r, c1, c2, spread=1.18, blades=7, z=0.0, thick=0.03, glow=0.0):
    """An open paper fan standing on its rivet at the origin, blades alternately light and dark."""
    out = []
    a0, a1 = math.pi / 2 - spread, math.pi / 2 + spread
    for i in range(blades):
        a, b = a0 + (a1 - a0) * i / blades, a0 + (a1 - a0) * (i + 1) / blades
        m = (a + b) / 2
        c = c1 if i % 2 == 0 else c2
        c = (c[0], c[1], c[2], glow)
        out.append(slab([(r * 0.34 * math.cos(a), r * 0.34 * math.sin(a)), (r * math.cos(a), r * math.sin(a)),
                         (r * 1.035 * math.cos(m), r * 1.035 * math.sin(m)), (r * math.cos(b), r * math.sin(b)),
                         (r * 0.34 * math.cos(b), r * 0.34 * math.sin(b))], z, z + thick, c, ao=0.0, grad=False, mat="paper"))
    for i in range(0, blades + 1, 2 if blades > 5 else 1):
        a = a0 + (a1 - a0) * i / blades
        d = 0.022 * r / 0.4
        nx, ny = -math.sin(a) * d / 2, math.cos(a) * d / 2
        out.append(slab([(-nx, -ny), (r * 0.98 * math.cos(a) - nx, r * 0.98 * math.sin(a) - ny),
                         (r * 0.98 * math.cos(a) + nx, r * 0.98 * math.sin(a) + ny), (nx, ny)],
                        z - 0.008, z + thick + 0.01, WOOD_DK, ao=0.0, grad=False, mat="wood"))
    out.append(slab(oval(0.05 * r / 0.4, 0.05 * r / 0.4, 6), z - 0.012, z + thick + 0.02, GOLD, ao=0.0, mat="wood"))
    return out


# ------------------------------------------------------------------ drum
def drum(R=1.0, half=0.52, seg=22):
    """A great drum lying on its axis: its two skins look along +z and -z."""
    out = []
    prof = [(-half, R * 0.84), (-half * 0.5, R * 0.985), (0.0, R * 1.03), (half * 0.5, R * 0.985), (half, R * 0.84)]
    v, f = [], []
    for z, r in prof:
        v += [(r * math.cos(2 * math.pi * i / seg), r * math.sin(2 * math.pi * i / seg), z) for i in range(seg)]
    for j in range(len(prof) - 1):
        a, b = j * seg, (j + 1) * seg
        f += [[a + i, a + (i + 1) % seg, b + (i + 1) % seg, b + i] for i in range(seg)]
    f += [list(range(seg))[::-1], [(len(prof) - 1) * seg + i for i in range(seg)]]
    body = H.outward(H.Geo(v, f, col("#a8303a"))).set(ao=0.4, mat="wood", sharp=50)
    out.append(body)

    def disc(r, z0, z1, color, x=0.0, y=0.0, n=seg, **kw):
        out.append(slab(oval(r, r, n, x, y), min(z0, z1), max(z0, z1), color, ao=0.0, grad=False, **kw))

    for s in (-1, 1):
        z = s * half
        disc(R * 0.86, z - s * 0.02, z + s * 0.035, col("#8c796a"), mat="leather")
        for i in range(seg):
            a = 2 * math.pi * (i + 0.5) / seg
            x, y = R * 0.9 * math.cos(a), R * 0.9 * math.sin(a)
            out.append(slab(oval(0.05 * R, 0.05 * R, 5, x, y), min(z - s * 0.06, z + s * 0.05),
                            max(z - s * 0.06, z + s * 0.05), GOLD, ao=0.0, mat="wood"))
    # a pinwheel painted on the skin that faces the square
    z = half + 0.035
    for k in range(4):
        a = 2 * math.pi * k / 4
        pts = []
        for t, r, w in ((0.0, 0.16, 0.1), (0.3, 0.36, 0.36), (0.7, 0.56, 0.36), (1.2, 0.74, 0.02)):
            pts.append((t, r, w))
        lo = [(R * r * math.cos(a + t - w), R * r * math.sin(a + t - w)) for t, r, w in pts]
        hi = [(R * r * math.cos(a + t + w), R * r * math.sin(a + t + w)) for t, r, w in pts][::-1]
        out.append(slab(lo + hi, z - 0.01, z + 0.012, col("#2c2f66") if k % 2 else col("#8e2c34"), ao=0.0, grad=False))
    disc(R * 0.14, z - 0.01, z + 0.02, INK, n=12)
    return out


# ------------------------------------------------------------------ bell
def bell_shape(rx, h, rz, front=True, seg=12):
    """A half bell for a wall, its shoulder at y = 0 and its mouth at y = -h; the back is flat at z = 0."""
    prof = [(1.0, -h), (1.03, -h * 0.9), (0.86, -h * 0.78), (0.78, -h * 0.4), (0.66, -h * 0.16), (0.36, -0.01)]
    v, f = [], []
    for r, y in prof:
        v += [(rx * r * math.cos(math.pi * i / seg), y, rz * r * math.sin(math.pi * i / seg)) for i in range(seg + 1)]
    n = seg + 1
    for j in range(len(prof) - 1):
        a, b = j * n, (j + 1) * n
        f += [[a + i, a + i + 1, b + i + 1, b + i] for i in range(seg)]
        f.append([a, b, b + seg, a + seg])
    f += [list(range(n)), [(len(prof) - 1) * n + i for i in range(n)]]
    return [H.outward(H.Geo(v, f, col("#7c5226"))).set(ao=0.2, mat="wood", sharp=40)]
