"""Rammer: a festival wrestler, as broad as he is tall. A mountain of a back, a small head sunk between the shoulders and
carried forehead first, forearms like clubs that all but trail on the ground.

The joints are where everybody has them; all that size is flesh round them. At the waist he is no broader than the
stitcher, so that he fits on anybody's legs and anybody fits on his."""
import math
import sys
from pathlib import Path

from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
import zombie  # noqa: E402
from zombie import PAL, SIDES, Zombie, blob, box, crown, facing, head_kit, ring, round_the_head, sheet, shell, sphere, trunk, tube  # noqa: E402
import common  # noqa: E402
from common import lathe, torus, _bvh  # noqa: E402

SKIN, SKIN_D = PAL["rust"], PAL["rust_dark"]
COAT, COAT_D, BAND = PAL["ochre"], PAL["ochre_dark"], PAL["navy"]
BELT, HAIR, PAD = PAL["calico"], PAL["raven"], PAL["plaster_pad"]
SOLE = PAL["rope"]
# named here and not in SURFACES, where they would change what the other kinds' mixed colours are made of
zombie._MADE_OF.update({PAL[c][:3]: m for m, names in (("skin", ("rust", "rust_dark", "rust_lip")), ("cloth", (
    "ochre", "ochre_dark", "calico", "navy", "raven", "plaster_pad", "rope"))) for c in names})

z = Zombie(shoulder=(0.42, 1.14), elbow=(0.72, 0.85), wrist=(0.825, 0.46), knuckle=(0.84, 0.255),
           hip=(0.19, 0.72), knee=(0.33, 0.43), ankle=(0.205, 0.16), neck=1.17, skin="rust", head_at=(0.86, (0.0, -0.225, 0.215)))
common.DETAIL = 0.56

# ------------------------------------------------ torso: the mountain
torso = z["torso"]
# height, middle x and y, half width, depth in front, depth behind. Under 0.95 it is a waist like any other
BODY = ((0.785, 0, 0, 0.268, 0.21, 0.205), (0.83, 0, 0, 0.292, 0.236, 0.22), (0.90, 0, 0, 0.306, 0.256, 0.238),
        (0.97, 0, 0, 0.342, 0.30, 0.268), (1.06, 0, 0, 0.400, 0.350, 0.34), (1.18, 0, 0, 0.440, 0.372, 0.41),
        (1.33, 0, 0, 0.480, 0.345, 0.48), (1.51, 0, 0.0, 0.508, 0.260, 0.54), (1.69, 0, 0.02, 0.505, 0.150, 0.54),
        (1.86, 0, 0.09, 0.455, 0.09, 0.44), (2.00, 0, 0.17, 0.360, 0.08, 0.30), (2.09, 0, 0.22, 0.230, 0.07, 0.17), (2.125, 0, 0.23, 0.10, 0.04, 0.08))
body = trunk(BODY, 25, SKIN)
torso.add(body)


def row(zz):
    """The body at any height."""
    for a, b in zip(BODY, BODY[1:]):
        if zz <= b[0]:
            t = max((zz - a[0]) / (b[0] - a[0]), 0.0)
            return tuple(p + (q - p) * t for p, q in zip(a, b))
    return BODY[-1]


skin_of = _bvh([body])


def on(x, zz, side=-1, out=0.0):
    hit = skin_of.ray_cast(Vector((x, 3 * side, zz)), Vector((0, -side, 0)))[0]
    return (hit if hit is not None else Vector((x, 0.2 * side, zz))) + Vector((0, side * out, 0))


# a wrestler's chest, and a navel to look down on
for k in (-1, 1):
    torso.add(blob((0.185, 0.105, 0.135), (k * 0.165, -0.285, 1.34), seg=13, rings=8, color=SKIN).rot("Y", k * 14, (k * 0.165, 0, 1.33)), ao=0.7)
torso.add(blob((0.034, 0.014, 0.028), on(0, 1.11, -1, 0.0), seg=8, rings=5, color=SKIN_D), ao=0.0)

# the coat: no sleeves, nowhere near closing, split at the back, and it stops halfway down. Its collar runs up behind
# the head, so that a red head stands out against it from above
N = 15
LEVELS = ((2.08, 0), (1.99, 0), (1.90, 0), (1.80, 14), (1.68, 30), (1.50, 42), (1.32, 50), (1.14, 59))  # height, how far open on either side of the front
rows = [ring(row(zz), N, grow=0.026 + (0.026 if i == len(LEVELS) - 1 else 0.0), start=-90 + gap, turn=359.9999 - 2 * gap) for i, (zz, gap) in enumerate(LEVELS)]
rows.insert(0, [Vector((0.001 * math.sin(2 * math.pi * i / (N - 1)), 0.23 - 0.001 * math.cos(2 * math.pi * i / (N - 1)), 2.17)) for i in range(N)])
for i, v in enumerate(rows[-1]):
    v.z += (0.02 if i % 2 else -0.008) + {N // 2 - 1: 0.03, N // 2: 0.13, N // 2 + 1: 0.03}.get(i, 0.0)
FOLD = (0, 0, 0.02, 0.05, 0.08, 0.1, 0.12, 0.14, 0.16)  # it is stretched over the top and hangs in folds lower down
coat = sheet(rows, [COAT] * (len(rows) - 1), light=lambda j, i: 1.08 - 0.02 * j + FOLD[j] * (0.5 if i % 2 else -1.0))
torso.add(facing(coat, lambda p: Vector((p.x, p.y, 0.4))).set(mat="cloth", sharp=70, ao=0.5))
under = [[Vector((v.x * 0.93, v.y * 0.93, v.z + 0.01)) for v in rows[-1]], rows[-1]]
torso.add(facing(sheet(under, [COAT_D], light=[0.5, 0.6]), lambda p: Vector((-p.x, -p.y, -1))).set(mat="cloth", ao=0.0, occlude=False))
# its collar band, up one side, round behind the head and down the other
edge = [r[-1] for r in rows[:3:-1]] + [(rows[3][0] + rows[4][0] + rows[4][-1]) / 3] + [r[0] for r in rows[4:]]
torso.add(tube(edge, [(0.032, 0.05)] * len(edge), seg=6, end_rings=1, color=BAND), ao=0.2)
# the crest on its back: a pair of horns
coat_of = _bvh([coat])
MID = Vector((0, 0.2, 1.58))
OUT = Vector((0, 0.86, 0.51)).normalized()
UP = Vector((0, -OUT.z, OUT.y))


def crest(x, y, lift):
    """A point of the badge, on the coat."""
    o = MID + Vector((x, 0, 0)) + UP * y
    return coat_of.ray_cast(o + OUT * 2, -OUT)[0] + OUT * lift


badge = [[crest(r * math.cos(2 * math.pi * i / 16), r * math.sin(2 * math.pi * i / 16), up) for i in range(16)] for r, up in ((0.001, 0.024), (0.13, 0.024), (0.25, 0.018))]
torso.add(facing(sheet(badge, [BELT, BELT], closed=True), lambda p: OUT).set(mat="cloth", ao=0.0, occlude=False))
for k in (-1, 1):
    horn = []
    for i in range(7):
        a, r = math.radians(100 - 60 * i), 0.118 - 0.015 * i
        horn.append(crest(k * (0.112 - r * math.cos(a) * 0.95), r * math.sin(a) - 0.01, 0.036))
    torso.add(tube(horn, [(0.044 - 0.0045 * i, 0.012) for i in range(7)], seg=6, end_rings=1, color=BAND), ao=0.0, occlude=False)
torso.add(tube([(0, -0.02, 1.48), (0, -0.13, 1.57)], [0.21, 0.185], seg=14, end_rings=1, color=SKIN))

# ------------------------------------------------ pelvis: a festival sash as wide as a door, knotted behind, fringed all round
pelvis = z["pelvis"]
pelvis.add(lathe([(0.15, 0.585), (0.245, 0.65), (0.268, 0.80), (0.264, 0.87), (0.19, 0.925)], seg=22, sy=0.75, color=BAND))
pelvis.add(lathe([(0.27, 0.625), (0.328, 0.645), (0.345, 0.69), (0.338, 0.765), (0.296, 0.80), (0.262, 0.815)], seg=24, sy=0.80, color=BELT).set(sharp=30))
pelvis.add(lathe([(0.336, 0.708), (0.352, 0.714), (0.350, 0.736), (0.332, 0.742)], seg=24, sy=0.80, color=BAND), ao=0.3)
F = 20
top = [Vector((0.334 * math.cos(2 * math.pi * i / F), 0.267 * math.sin(2 * math.pi * i / F), 0.652)) for i in range(F)]
tips = [Vector((v.x * (1.13 if i % 2 else 1.05), v.y * (1.16 if i % 2 else 1.06), 0.53 if i % 2 else 0.628)) for i, v in enumerate(top)]
for inside in (False, True):
    g = sheet([[v * 0.98 if inside else v for v in r] for r in (top, tips)], [BELT], light=[0.9, 1.05] if not inside else [0.4, 0.55], closed=True)
    pelvis.add(facing(g, lambda p, d=-1 if inside else 1: Vector((p.x, p.y, 0)) * d).set(mat="cloth", ao=0.0, occlude=False, sharp=70))
knot = Vector((0, 0.305, 0.725))
pelvis.add(box((0.15, 0.14, 0.15), knot, bevel=0.04, segments=1, color=BELT))
for k in (-1, 1):
    pelvis.add(blob((0.135, 0.06, 0.085), knot + Vector((k * 0.165, 0.03, 0.02)), seg=11, rings=6, color=BELT).rot("Y", k * 20, knot))
    pelvis.add(tube([knot + Vector((k * 0.03, 0.05, -0.04)), knot + Vector((k * 0.09, 0.10, -0.17)), knot + Vector((k * 0.13, 0.11, -0.29))],
                    [(0.04, 0.02), (0.05, 0.02), (0.062, 0.018)], seg=7, end_rings=1, round_ends=(True, False), color=BELT), ao=0.4)

# ------------------------------------------------ legs: bowed under the weight; bare feet in sandals of somebody smaller
for s, k in SIDES:
    j = z.j[s]
    hip, knee, ankle = j["hip"], j["knee"], j["ankle"]
    thigh = z["thigh_" + s]
    bow = hip.lerp(knee, 0.5) + Vector((k * 0.02, 0, 0))
    thigh.add(tube([hip, hip.lerp(bow, 0.9)], [0.162, 0.17], seg=16, color=BAND, round_ends=(True, False)))
    thigh.add(tube([hip.lerp(bow, 0.4), bow, knee], [0.15, 0.16, 0.132], seg=16, color=SKIN))
    shin = z["shin_" + s]
    shin.add(tube([knee, knee.lerp(ankle, 0.42) + Vector((k * 0.045, 0.02, 0)), ankle], [0.132, 0.15, 0.098], seg=16, color=SKIN))
    shin.add(blob((0.075, 0.05, 0.07), knee + Vector((0, -0.112, 0.0)), seg=10, rings=6, color=SKIN_D), ao=0.2)
    x = ankle.x + k * 0.035
    foot = z["foot_" + s]
    foot.add(blob((0.15, 0.215, 0.09), (x, -0.075, 0.118), e_lat=0.8, e_lon=0.85, seg=16, rings=8, color=SKIN))
    foot.add(sphere(0.1, ankle, seg=12, rings=7, color=SKIN))
    for i, (dx, r) in enumerate(((-0.088, 0.072), (0.02, 0.06), (0.108, 0.05))):
        foot.add(sphere(r, (x + k * dx, -0.28 + 0.022 * i, r + 0.034), seg=8, rings=5, color=SKIN), ao=0.4)
    foot.add(blob((0.125, 0.20, 0.036), (x, -0.075, 0.036), e_lat=0.45, e_lon=0.8, seg=16, rings=5, color=SOLE))
    for d in (-1, 1):
        foot.add(tube([(x - k * 0.05, -0.235, 0.15), (x + d * 0.075, -0.14, 0.215), (x + d * 0.146, -0.02, 0.135)], [(0.024, 0.018)] * 3, seg=6, end_rings=1,
                      color=BAND), ao=0.1)

# ------------------------------------------------ arms: a boulder, a club and a fist
for s, k in SIDES:
    j = z.j[s]
    sh, el, wr, kn = j["shoulder"], j["elbow"], j["wrist"], j["knuckle"]
    ua, fa, palm, fingers = (z[n + s] for n in ("upper_arm_", "forearm_", "palm_", "fingers_"))
    ball, cut = sh + Vector((k * 0.09, 0, 0.105)), Vector((-k * 0.75, 0, 0.66)).normalized()  # flat where its end face goes
    ua.add(blob((0.26, 0.275, 0.27), ball, seg=17, rings=11, color=SKIN).deform(lambda v: v - cut * max((v - ball).dot(cut) - 0.213, 0.0)))
    ua.add(tube([sh, sh.lerp(el, 0.6), el], [0.19, 0.18, 0.14], seg=16, color=SKIN))
    fa.add(tube([el, el.lerp(wr, 0.35), el.lerp(wr, 0.78), wr], [0.14, 0.19, 0.215, 0.165], seg=19, color=SKIN))
    c = wr.lerp(kn, 0.55)
    palm.add(blob((0.17, 0.225, 0.145), c, e_lat=0.75, e_lon=0.75, seg=17, rings=9, color=SKIN).set(join="hand"))
    palm.add(tube([c + Vector((-k * 0.07, -0.17, 0.03)), c + Vector((-k * 0.13, -0.225, -0.065)), c + Vector((-k * 0.165, -0.13, -0.14))],
                  [0.07, 0.07, 0.056], seg=13, end_rings=1, color=SKIN).set(join="hand"))
    for dy in (-0.14, 0.0, 0.14):
        a = kn + Vector((k * 0.025, dy, 0.02))
        fingers.add(tube([a, a + Vector((k * 0.025, 0, -0.125)), a + Vector((-k * 0.10, 0, -0.145)), a + Vector((-k * 0.16, 0, -0.075))],
                         [0.084, 0.086, 0.08, 0.066], seg=13, end_rings=1, color=SKIN).set(join="hand"))

# ------------------------------------------------ three heads, each with something on the forehead that has been through a door
FACE = dict(radii=(0.285, 0.265, 0.255), chin=-0.1, tilt=-21, eyes=(0.105, 1.462, 0.084), lids=(0.42, 0.62), lid_tilt=-12, pupil=0.32,
            brows=(1.548, 1.572, 0.032), brow_colour="raven", nose=(0.064, 1.385), grin=(0.17, 1.295, -0.02, 0.036),
            teeth=(), jaw=(1.36, 1.232, (0.225, 0.195, 0.095)), ears=(1.45, (0.045, 0.06, 0.075)))


def batter(f, suffix, dent=(0.095, 1.675), pad=(-0.075, 1.65)):
    """The forehead, which is most of it: swollen, dented on one side, a round plaster on the other. And an underbite."""
    lump = blob((0.215, 0.13, 0.135), (0, -0.165, 1.635), seg=18, rings=11, color=SKIN)
    near = _bvh([lump])

    def at(x, zz):
        hit = near.ray_cast(Vector((x, -3, zz)), Vector((0, 1, 0)))
        return hit[0], hit[1]

    f.add(lump, ao=0.35)

    def flat(g, p, n):
        q = Vector((0, -1, 0)).rotation_difference(n).to_matrix()
        return g.deform(lambda v: q @ v + p)

    p, n = at(*dent)  # a place with a rim, where the last door handle went in
    f.add(flat(blob((0.05, 0.014, 0.036), (0, 0, 0), seg=11, rings=4, color=SKIN_D), p, n), ao=0.0)
    f.add(flat(torus(0.056, 0.02, (0, 0, 0), axis="Y", seg=14, sides=5, color=SKIN), p, n), ao=0.3)
    p, n = at(*pad)
    for g in (blob((0.092, 0.02, 0.092), (0, -0.008, 0), seg=14, rings=5, color=PAD), blob((0.046, 0.012, 0.046), (0, -0.025, 0), seg=11, rings=4, color=PAL["jkt_patch"])):
        f.add(flat(g, p, n), ao=0.1)
    cy = f.surf(0, 1.2795).y + 0.14
    for t in (-0.62, -0.2, 0.24, 0.66):
        x, h = t * 0.1845, 0.075 if abs(t) > 0.5 else 0.045
        root = Vector((x, cy - 0.195 * (0.93 - 0.42 * t * t) - 0.012, 1.29))
        f.add(tube([root, root + Vector((0, -0.004, h))], [(0.027, 0.017), (0.016, 0.012)], seg=5, end_rings=1, round_ends=(False, True), color=PAL["stain"]), node=z["jaw" + suffix], ao=0.1)


def topknot(f, back=0.07, high=0.10):
    p = crown(f, 0.0, back)
    f.add(torus(0.054, 0.024, p + Vector((0, 0, 0.015)), seg=12, sides=5, color=PAL["linen"]), ao=0.1)
    f.add(tube([p, p + Vector((0, 0.015, high)), p + Vector((0, -0.045, high + 0.055)), p + Vector((0, -0.13, high + 0.045))], [0.05, 0.07, 0.07, 0.05], seg=10, end_rings=1,
               color=HAIR), ao=0.2)


def hair(f, front, low):
    """What is left of it: from `front` backwards, down to `low` behind. The rest of the shell lies inside the skull."""
    c, r = Vector((0, -0.03, 1.458)), FACE["radii"]
    g = blob(tuple(x * 1.07 for x in r), c, e_lat=0.92, e_lon=0.94, seg=20, rings=12, color=HAIR)
    f.add(g.deform(lambda v: v if v.y > front - 0.3 * max(1.62 - v.z, 0.0) and v.z > low else c + (v - c) * 0.88), ao=0.4)


f = head_kit(z, 0, SKIN, "rust_dark", detail=0.46, **FACE)
hair(f, -0.02, 1.42)
batter(f, "")
topknot(f)
common.DETAIL = 0.36
# shaved, and strapped up like a parcel
f = head_kit(z, 1, SKIN, "rust_dark", detail=0.27, roll=5, **FACE)
batter(f, "_1", dent=(-0.095, 1.675), pad=(0.07, 1.65))
f.add(tube(round_the_head(f, 1.57, out=0.014, dip=0.09), [(0.012, 0.04)] * 17, seg=6, color=PAD), ao=0.2)
# two tufts, one over each ear, and a topknot that has slipped
f = head_kit(z, 2, SKIN, "rust_dark", detail=0.27, roll=-5, **FACE)
batter(f, "_2")
for k in (-1, 1):
    f.add(blob((0.07, 0.12, 0.10), (k * 0.265, 0.03, 1.55), seg=11, rings=7, color=HAIR), ao=0.4)
topknot(f, back=0.0, high=0.05)

# ------------------------------------------------ cut faces
z.caps(waist_r=(0.265, 0.195), waist_lo=0.782, waist_hi=0.93, shoulder_r=0.18, arm_ball=0.215, arm_at=(0.09, 0.105), shoulder_in=-0.085, wrist_r=0.152, wrist_gap=0.085,
       finger_r=0.125, finger_wide=1.5, seam_on=[body],
       laces=[(0.0, 1.0), (0.17, 1.14), (-0.15, 1.28), (0.17, 1.42), (-0.15, 1.56), (0.17, 1.70), (-0.14, 1.83), (0.13, 1.94), (-0.08, 2.03)])
z.finish("zombie_rammer", slots=(("ochre", "ochre_dark"), ("calico",), ("navy",)))
