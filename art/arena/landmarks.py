"""One landmark for each way out of the square, each in its own shape and colour so that it is known at a glance:
a row of great masks over Market Lane, two great drums beside the bridge, the great bell in the gate.
Supports stand inside block footprints; whatever hangs over a way through is well above head height and can fade."""

import math

import festival as F
import helpers as H
from helpers import add, ball, beam, box, col, cyl, lathe, shade

RED = col("#a8323a")
RED_DK = col("#6e1f30")
RED_LT = col("#c4484a")
STONE_DK = col("#4a4668")
TILE = col("#31486b")
RIDGE = col("#8089ab")


def mask_row():
    fd = "fade_mask_row"
    x = -7.62
    H.node(fd, (x, 0, 0))
    for z in (-2.38, 2.38):
        add("static_posts", cyl(x, z, 0.0, 1.6, 0.1, seg=10, color=RED, mat="wood"))
        add(fd, cyl(x, z, 1.6, 4.05, 0.1, 0.085, seg=10, color=RED, mat="wood"),
            cyl(x, z, 3.5, 3.6, 0.13, seg=10, color=F.GOLD, ao=0.0, mat="wood"))
    n = 8  # a lintel with a slight sweep, as over the gates
    pts = [(x, 4.02 + 0.16 * abs(2 * i / n - 1) ** 3, -2.85 + 5.7 * i / n) for i in range(n + 1)]
    for a, b in zip(pts, pts[1:]):
        add(fd, beam(a, b, 0.15, 0.2, RED, mat="wood"))
        add(fd, beam((a[0], a[1] + 0.13, a[2]), (b[0], b[1] + 0.13, b[2]), 0.21, 0.06, RED_DK, ao=0.0, mat="wood"))
    for e in (pts[0], pts[-1]):
        add(fd, ball(e[0], e[1] + 0.05, e[2], 0.15, 0.15, 0.1, F.GOLD, seg=8, rings=5, ao=0.0, mat="wood"))
    lean = math.radians(38)
    for i, kind in enumerate(("cat", "ogre", "fox", "crow", "laugh")):
        z = (i - 2) * 0.93
        h = 3.36 + (0.1 if i % 2 == 0 else -0.04)
        add(fd, *F.aim(F.mask(kind, 0.96, 0.26, 0.09), (x + 0.16, h, z), (math.cos(lean), math.sin(lean), 0),
                       roll=(-0.07, 0.05, 0.0, -0.05, 0.07)[i]))
        for s in (-1, 1):
            add(fd, beam((x - 0.02, h + 0.3, z + s * 0.26), (x, 3.98, z + s * 0.2), 0.025, 0.025, F.STRAW, ao=0.0, mat="cloth"))
    # one at eye level on each side, for whoever comes straight at the lane
    for kind, z in (("fox", -3.3), ("ogre", 3.2)):
        add("static_props", *F.aim(F.mask(kind, 1.02, 0.17, 0.07), (-7.27, 1.02, z), (1, 0.0, 0)))


def great_drum(x, z, front):
    """On a red cradle in the pond, tilted so that its painted skin looks at the square."""
    st = "static_ponds"
    R, hc = 1.04, 1.42
    f = H.Vector(front).normalized()
    flat = H.Vector((f.x, 0, f.z)).normalized()
    side = H.Vector((-flat.z, 0, flat.x))
    c = H.Vector((x, 0, z))
    add(st, cyl(x, z, -0.4, 0.06, 1.12, 1.05, seg=14, color=STONE_DK, ao=0.4, mat="stone"),
        cyl(x, z, 0.06, 0.16, 0.95, seg=14, color=F.WOOD_DK, ao=0.2, mat="wood"))
    add(st, *F.aim(F.drum(R, 0.58), (x, hc, z), front))
    for d in (-0.36, 0.36):
        for s in (-1, 1):
            foot = c + flat * d + side * (s * 0.82) + H.Vector((0, 0.12, 0))
            head = c + flat * d * 0.8 + side * (s * 0.98) + H.Vector((0, hc + 0.1, 0))
            add(st, beam(foot, head, 0.15, 0.15, RED_DK, mat="wood"))
            add(st, ball(head.x, head.y + 0.08, head.z, 0.11, 0.11, 0.11, F.GOLD, seg=6, rings=4, ao=0.0, mat="wood"))
        a = c + flat * d + side * -0.9 + H.Vector((0, 0.42, 0))
        b = c + flat * d + side * 0.9 + H.Vector((0, 0.42, 0))
        add(st, beam(a, b, 0.13, 0.13, RED_DK, mat="wood"))


def drums():
    great_drum(8.35, -4.35, (-0.72, 0.5, 0.48))
    great_drum(8.35, 4.75, (-0.80, 0.56, -0.2))


def bell(at):
    """The great bell, its own node: it swings about its hook."""
    x, top, z = at
    bronze, light, green = col("#7d5427"), col("#b98236"), col("#4d7a6c")
    H.node("bell", at)
    add("bell", lathe(x, z, [(0.80, top - 1.5), (0.85, top - 1.42), (0.80, top - 1.3), (0.70, top - 1.12), (0.655, top - 0.75),
                             (0.60, top - 0.45), (0.50, top - 0.26), (0.30, top - 0.13), (0.10, top - 0.08)], seg=20,
                      color=bronze, ao=0.3, mat="steel"))
    for d, r, c, w in ((1.36, 0.835, light, 0.05), (1.02, 0.70, light, 0.03), (0.52, 0.635, light, 0.035), (0.30, 0.55, green, 0.03)):
        add("bell", lathe(x, z, [(r - 0.02, top - d - w), (r + 0.03, top - d), (r - 0.03, top - d + w)], seg=20, color=c, ao=0.0,
                          mat="steel"))
    for k in range(12):  # rows of bosses round the shoulder
        a = 2 * math.pi * k / 12
        for d, r in ((0.64, 0.65), (0.82, 0.672)):
            add("bell", ball(x + r * math.cos(a), top - d, z + r * math.sin(a), 0.05, 0.05, 0.05, light, seg=5, rings=3, ao=0.0,
                             mat="steel"))
    for k in range(4):  # a star where the beam strikes
        a = math.pi / 2 * k
        add("bell", ball(x + 0.74 * math.cos(a), top - 1.17, z + 0.74 * math.sin(a), 0.12, 0.12, 0.12, light, seg=8, rings=5, ao=0.0,
                         mat="steel"))
    add("bell", lathe(x, z, [(0.10, top - 0.1), (0.17, top - 0.02), (0.10, top + 0.06)], seg=8, color=F.RED, ao=0.0, mat="cloth"))


def bell_signs():
    """Half bells on the walls either side of the gate: the bell itself hangs beyond the top of the picture from the middle."""
    for x in (-3.42, 3.42):
        add("static_props", *F.aim(F.bell_shape(0.44, 0.92, 0.26), (x, 1.5, -7.3), (0, 0, 1)))
        for h, r, c in ((0.64, 0.475, "#b98236"), (1.02, 0.375, "#b98236"), (1.2, 0.35, "#4d7a6c")):
            add("static_props", box(x - r, x + r, h - 0.025, h + 0.025, -7.3, -7.3 + 0.27 * r / 0.44, col(c), ao=0.0,
                                    taper=(0.97, 0.97), mat="wood"))
        for s in (-1, 1):  # its hanger
            add("static_props", beam((x + s * 0.1, 1.44, -7.2), (x, 1.62, -7.2), 0.05, 0.05, F.WOOD_DK, ao=0.0, mat="wood"))
