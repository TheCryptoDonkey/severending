"""The four stalls that can be cut down: `stall_<id>` (tipped by the game about the foot of its post) and `static_stump_<id>`.

Modelled in the stall's own frame: y up the post, z away from the gap, x across. Tipped towards the gap, y becomes the length
along the ground and z the height above it. So everything that should show on the fallen stall is on the +z side, nothing
reaches more than 0.58 m out, and below head height all of it stays inside the post's circle.
"""

import math

import festival as F
import helpers as H
from helpers import ball, beam, box, col, cyl, lathe, shade

CUT = 0.34       # height of the slanting cut
SLANT = 0.35     # its slope across x
POST_Z = 0.1     # the post stands back from the pivot so that it lies on the ground, not in it


def fall(s):
    """How the game tips it: square along the long way of its gap. Returns the reach needed and the unit direction."""
    px, pz = s["post"]
    (x0, z0), (x1, z1) = s["min"], s["max"]
    if x1 - x0 > z1 - z0:
        d = math.copysign(1.0, (x0 + x1) / 2 - px)
        return ((x1 if d > 0 else x0) - px) * d - 0.03, (d, 0.0)
    d = math.copysign(1.0, (z0 + z1) / 2 - pz)
    return ((z1 if d > 0 else z0) - pz) * d - 0.03, (0.0, d)


def striped_post(top, c1, c2, seg=12, step=0.24):
    """A barber's pole from the cut to the top: each ring is turned a little against the last, so the stripes wind smoothly."""
    rows = max(4, round((top - CUT) / step))
    v, f, cols = [], [], []
    for j in range(rows + 1):
        t = j / rows
        r = 0.135 - 0.05 * t
        for i in range(seg):
            a = 2 * math.pi * (i / seg + j * 0.09)
            x, z = r * math.cos(a), r * math.sin(a)
            h = CUT + (top - CUT) * t + (SLANT * x if j == 0 else 0.0)
            v.append((x, h, POST_Z + z))
    for j in range(rows):
        for i in range(seg):
            k = (i + 1) % seg
            f.append([j * seg + i, (j + 1) * seg + i, (j + 1) * seg + k, j * seg + k])
            cols.append(c1 if (i // 3) % 2 == 0 else c2)
    f += [list(range(seg)), [rows * seg + i for i in range(seg)][::-1]]
    cols += [col("#e6cda0"), c1]
    g = H.Geo(v, f, c1)
    g.colors = cols
    return g.set(sharp=60, ao=0.3, mat="wood")


def rope_collar(h, r=0.15):
    """A straw rope with paper streamers: the place that asks for a blade."""
    out = []
    for k in range(3):
        out.append(lathe(0, POST_Z, [(r - 0.03, h + 0.07 * k - 0.035), (r + 0.012, h + 0.07 * k), (r - 0.03, h + 0.07 * k + 0.035)],
                         seg=10, color=shade(F.STRAW, 1.0 - 0.12 * (k % 2)), ao=0.0, mat="cloth"))
    for x in (-0.045, 0.045):  # folded paper, in one zigzag
        y, w = h - 0.03, 0.032
        left = [(x - w, y), (x - w, y - 0.12), (x - w - 0.03, y - 0.15), (x - w - 0.03, y - 0.27), (x - w, y - 0.3), (x - w, y - 0.4)]
        right = [(x + w, y - 0.44), (x + w, y - 0.26), (x + w - 0.03, y - 0.23), (x + w - 0.03, y - 0.11), (x + w, y - 0.08), (x + w, y)]
        out.append(F.slab(left + right, POST_Z + r - 0.03, POST_Z + r - 0.012, col("#f0e8d2", 0.05), ao=0.0, mat="paper"))
    return out


def furled_canopy(h0, h1, c1, c2, w, x0=0.0, seg=16):
    """The awning folded in about the post like a parasol: deep folds, striped, with a scalloped hem."""
    out = []
    v, f, cols = [], [], []
    rows = [(1.0, h0), (0.97, h0 + (h1 - h0) * 0.3), (0.74, h0 + (h1 - h0) * 0.66), (0.86, h0 + (h1 - h0) * 0.84), (0.3, h1)]
    for t, h in rows:
        for i in range(seg):
            a = 2 * math.pi * i / seg
            k = t * (1.0 if i % 2 == 0 else 0.8)
            # flat on the side it will lie on, deep on the other
            z = math.sin(a)
            z = POST_Z + 0.14 * t + z * (0.31 * k if z > 0 else 0.2 * k)
            x = x0 * min(1.0, t * 1.4) + w * k * math.cos(a)
            v.append((x, h - (0.1 if (t == 1.0 and i % 2 == 0) else 0.0), z))
    for j in range(len(rows) - 1):
        for i in range(seg):
            k = (i + 1) % seg
            f.append([j * seg + i, (j + 1) * seg + i, (j + 1) * seg + k, j * seg + k])
            cols.append(c1 if (i // 2) % 2 == 0 else c2)
    f += [list(range(seg)), [(len(rows) - 1) * seg + i for i in range(seg)][::-1]]
    cols += [shade(c1, 0.4), c1]
    g = H.Geo(v, f, c1)
    g.colors = cols
    g.flat = True
    out.append(H.outward(g).set(ao=0.4, mat="cloth"))
    # the cord that ties it, and the ends of the ribs
    hb = h0 + (h1 - h0) * 0.67
    out.append(lathe(x0 * 0.7, POST_Z + 0.09, [(w * 0.68, hb - 0.045), (w * 0.76, hb), (w * 0.68, hb + 0.045)], seg=10,
                     color=F.GOLD, ao=0.0, mat="cloth"))
    for x in (-0.8, -0.28, 0.28, 0.8):
        out.append(beam((x0 + x * w * 0.92, max(1.64, h0 - 0.38), POST_Z + 0.2 + 0.1 * (1 - abs(x))),
                        (x0 * 0.4 + x * w * 0.4, h0 + 0.5, POST_Z + 0.1), 0.035, 0.035, F.WOOD, ao=0.0, mat="wood"))
    return out


def rack(h0, h1, c, x0=0.0, w=0.27):
    """The counter, folded up against the post: a board and two shelves that carry the wares."""
    out = [box(x0 - w, x0 + w, h0, h1, 0.2, 0.26, F.WOOD, ao=0.4, mat="wood")]
    for h in (h0, (h0 + h1) / 2):
        out.append(box(x0 - w - 0.02, x0 + w + 0.02, h, h + 0.05, 0.22, 0.5, shade(F.WOOD, 1.15), ao=0.3, mat="wood"))
        out.append(box(x0 - w - 0.02, x0 + w + 0.02, h - 0.1, h + 0.02, 0.49, 0.52, c, ao=0.0, mat="cloth"))
    return out


# ------------------------------------------------------------------ what each of them sells
def masks(L):
    c1, c2 = col("#b8353a"), F.CREAM
    out = striped_post(L - 0.5, c1, c2), rope_collar(0.92), rack(1.72, 2.62, c1, w=0.31), furled_canopy(2.8, 4.0, c1, c2, 0.38, x0=0.03)
    out = [g for part in out for g in (part if isinstance(part, list) else [part])]
    for x, h, k in ((-0.16, 1.96, "cat"), (0.16, 1.94, "crow"), (-0.16, 2.43, "laugh"), (0.16, 2.44, "fox")):
        out += F.aim(F.mask(k, 0.31, 0.12), (x, h, 0.36), (0, 0.1, 1))
    out.append(box(-0.3, 0.3, 4.0, 4.12, 0.02, 0.28, F.WOOD_DK, bevel=0.03, ao=0.0, mat="wood"))
    # one laughs at the square, one scowls at the lane
    out += F.aim(F.mask("ogre", 0.82, 0.2, 0.07), (0, L - 0.63, 0.17), (0, 0.12, 1))
    out += F.aim(F.mask("laugh", 0.76, 0.14, 0.05), (0, L - 0.66, 0.02), (0, 0.55, -1))
    return out


def fans(L):
    c1, c2 = F.TEAL, F.CREAM
    out = [striped_post(L - 0.4, c1, c2)] + rope_collar(0.92) + rack(1.72, 2.62, c1, x0=0.03, w=0.35) + furled_canopy(2.8, 3.8, c1, c2, 0.41, x0=0.06)
    for i, x in enumerate((-0.24, -0.1, 0.04, 0.18, 0.31)):  # closed fans, standing in the shelves
        c = [col("#d8584c"), F.GOLD, col("#4a62b0"), F.CREAM, F.PLUM][i]
        for h in (1.77, 2.22):
            out.append(box(x - 0.04, x + 0.04, h, h + 0.33 + 0.03 * (i % 2), 0.32, 0.4, c if h < 2 else shade(c, 0.85),
                           taper=(1.5, 1.2), ao=0.0, mat="paper"))
    # four open fans climbing the top of the post, one facing each way at the crown
    paint = [(col("#3b9aa0"), F.CREAM), (col("#d8584c"), F.CREAM), (F.GOLD, col("#f0e4c4")), (col("#4a62b0"), F.CREAM)]
    for i, (h, r, z) in enumerate(((3.72, 0.40, 0.42), (4.04, 0.43, 0.34), (4.36, 0.44, 0.27), (L - 0.47, 0.45, 0.2))):
        out += F.aim(F.fan(r, *paint[i], blades=7, spread=1.3, glow=0.04), (0, h, z), (0, 0.12, 1))
    out += F.aim(F.fan(0.44, *paint[1], blades=7, spread=1.3, glow=0.04), (0, L - 0.5, 0.08), (0, 0, -1))
    return out


def charms(L):
    c1, c2 = F.PLUM, col("#d9c27a")
    out = [striped_post(L - 0.6, c1, F.CREAM)] + rope_collar(0.92) + rack(1.72, 2.62, c1, x0=0.02, w=0.35) + furled_canopy(2.86, 4.2, c1, c2, 0.41, x0=0.06)
    wares = [col("#d8584c"), col("#4f9a8c"), F.GOLD, col("#5a6cc0"), col("#d58ab0"), F.CREAM]
    for row, h in enumerate((2.02, 2.48)):  # little brocade pouches in rows
        for i, x in enumerate((-0.25, -0.07, 0.11, 0.29)):
            c = wares[(i + row * 3) % 6]
            out.append(box(x - 0.065, x + 0.065, h - 0.22, h - 0.04, 0.33, 0.44, c, taper=(0.75, 0.9), ao=0.0, mat="cloth"))
            out.append(box(x - 0.012, x + 0.012, h - 0.05, h + 0.08, 0.37, 0.39, F.CREAM, ao=0.0, mat="cloth"))
    # wooden wish plaques on two cords below the crown
    for h, n in ((4.36, 3), (4.62, 3)):
        out.append(beam((-0.4, h + 0.1, 0.3), (0.4, h + 0.1, 0.3), 0.025, 0.025, F.STRAW, ao=0.0, mat="cloth"))
        for i in range(n):
            x = (i - (n - 1) / 2) * 0.27
            pts = [(x - 0.1, h - 0.1), (x + 0.1, h - 0.1), (x + 0.1, h + 0.04), (x, h + 0.11), (x - 0.1, h + 0.04)]
            out.append(F.slab(pts, 0.28, 0.33, F.STRAW, ao=0.0, mat="wood"))
            out.append(F.slab(F.oval(0.045, 0.045, 6, x, h - 0.02), 0.325, 0.345, wares[(i + n) % 3], ao=0.0))
    # the crown: one great brocade charm, tied with a bow
    y = L - 1.0
    body = [(-0.4, y), (0.4, y), (0.4, y + 0.5), (0.24, y + 0.72), (-0.24, y + 0.72), (-0.4, y + 0.5)]
    out.append(F.slab(body, 0.03, 0.4, col("#8d4a94", 0.05), ao=0.0, mat="cloth"))
    for z0, z1 in ((0.0, 0.03), (0.4, 0.43)):
        out.append(F.slab([(-0.4, y + 0.06), (0.4, y + 0.06), (0.4, y + 0.14), (-0.4, y + 0.14)], z0, z1, F.GOLD, ao=0.0))
        star = [(0.24 * (1 if i % 2 == 0 else 0.42) * math.sin(math.pi * i / 4), y + 0.4 + 0.24 * (1 if i % 2 == 0 else 0.42)
                 * math.cos(math.pi * i / 4)) for i in range(8)]
        out.append(F.slab(star, z0, z1, col("#ecd27a", 0.06), ao=0.0))
    for s in (-1, 1):
        out.append(F.slab(F.oval(0.17, 0.09, 8, 0.15 * s, y + 0.84, 0.45 * s), 0.14, 0.28, col("#d8584c"), ao=0.0, mat="cloth"))
    out.append(ball(0, y + 0.78, 0.21, 0.08, 0.08, 0.1, F.GOLD, seg=6, rings=4, ao=0.0))
    return out


def noodles(L):
    x0 = -0.1  # leans out from under the shop's eaves
    c1, c2 = F.INDIGO, F.CREAM
    out = [striped_post(L - 0.55, c1, c2)] + rope_collar(0.92)
    out += rack(1.72, 2.16, c1, x0=-0.15, w=0.27) + furled_canopy(2.2, 3.02, c1, c2, 0.34, x0=x0)
    for x, c in ((-0.24, col("#d8584c")), (-0.05, F.CREAM), (0.13, col("#d8584c"))):  # stacked bowls
        for k in range(2):
            h = 1.77 + k * 0.08
            out.append(lathe(x0 + x, 0.37, [(0.04, h), (0.09, h + 0.09)], seg=8, color=shade(c, 1 - 0.12 * k), ao=0.0, mat="wood"))
    # the crown: a bowl as wide as the stall, heaped, with chopsticks
    y = L - 0.72
    bowl = [(0.14, y), (0.2, y + 0.05), (0.36, y + 0.2), (0.42, y + 0.4), (0.38, y + 0.4), (0.3, y + 0.34)]
    red = col("#c8443c", 0.05)
    zs = 0.62

    def squash(g):
        g.verts = [H.Vector((x0 * 0.6 + v.x, v.y, 0.27 + v.z * zs)) for v in g.verts]
        return g

    out.append(squash(lathe(0, 0, bowl, seg=16, color=red, ao=0.0, mat="wood")))
    out.append(squash(lathe(0, 0, [(0.415, y + 0.29), (0.43, y + 0.34), (0.415, y + 0.36)], seg=16, color=F.CREAM, ao=0.0)))
    heap = col("#f0d58c", 0.08)
    for i in range(9):  # loops of noodle
        a = 2.4 * i
        r = 0.05 + 0.025 * i
        cx, cz = r * math.cos(a), r * math.sin(a)
        pts = [(cx + 0.13 * math.cos(b), y + 0.4 + 0.1 * math.sin(b * 0.5) ** 2, cz + 0.13 * math.sin(b))
               for b in [k * math.pi / 3 + a for k in range(7)]]
        for p, q in zip(pts, pts[1:]):
            out.append(squash(beam(p, q, 0.055, 0.05, shade(heap, 0.88 + 0.05 * (i % 4)), ao=0.0)))
    out.append(squash(ball(0.14, y + 0.5, 0.12, 0.12, 0.05, 0.12, col("#f4ead0", 0.05), seg=8, rings=4, ao=0.0)))
    out.append(squash(ball(0.14, y + 0.54, 0.12, 0.055, 0.04, 0.055, col("#e8a33a", 0.05), seg=6, rings=4, ao=0.0)))
    for dx in (0.0, 0.07):
        out.append(squash(beam((-0.05 + dx, y + 0.36, 0.05), (-0.34 + dx, L + 0.0, 0.2), 0.03, 0.03, F.WOOD_DK, ao=0.0, mat="wood")))
    return out


KINDS = {"mask_stall": masks, "fan_stall": fans, "bell_stall": charms, "noodle_stall": noodles}
WOODS = {"mask_stall": col("#b8353a"), "fan_stall": F.TEAL, "bell_stall": F.PLUM, "noodle_stall": F.INDIGO}


def stump(c):
    """What stays: a stone foot and the end of the post, with the pale slanting cut on top."""
    out = [cyl(0, 0, 0.0, 0.1, 0.25, 0.235, seg=14, color=col("#9b95b8"), ao=0.4, mat="stone"),
           cyl(0, POST_Z * 0.6, 0.1, 0.17, 0.17, 0.16, seg=10, color=F.WOOD_DK, ao=0.2, mat="wood")]
    seg, r = 10, 0.14
    v = [(r * math.cos(2 * math.pi * i / seg), 0.1, POST_Z + r * math.sin(2 * math.pi * i / seg)) for i in range(seg)]
    v += [(x, CUT - 0.004 + SLANT * x, z) for x, _, z in v]
    f = [[i, seg + i, seg + (i + 1) % seg, (i + 1) % seg] for i in range(seg)]
    f += [list(range(seg)), [seg + i for i in range(seg)][::-1]]
    g = H.Geo(v, f, c)
    g.colors = [c if (i % seg) < seg // 2 else F.CREAM for i in range(seg)] + [c, col("#f0d9a8", 0.05)]
    out.append(H.outward(g).set(ao=0.0, sharp=50, mat="wood"))
    return out


def add_all(arena):
    for s in arena["stalls"]:
        sid = s["id"]
        L, (dx, dz) = fall(s)
        foot = (s["post"][0], 0, s["post"][1])
        # The post stands to one side of its gap: the top leans over to the middle of it, clear of the eaves further down.
        cx, cz = (s["min"][0] + s["max"][0]) / 2 - foot[0], (s["min"][1] + s["max"][1]) / 2 - foot[2]
        off = (cz * dx - cx * dz) if sid != "noodle_stall" else 0.0  # that one is modelled off centre all the way up
        standing = KINDS[sid](L)
        for g in standing:
            g.verts = [H.Vector((v.x + off * min(1.0, max(0.0, (v.y - 2.65) / 1.35)), v.y, v.z)) for v in g.verts]
        for name, geos in (("stall_" + sid, standing), ("static_stump_" + sid, stump(WOODS[sid]))):
            H.node(name, foot).add(*F.aim(geos, foot, (-dx, 0, -dz)))
