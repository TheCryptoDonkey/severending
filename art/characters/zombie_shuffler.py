"""Shuffler: a clerk who never got home. One shoulder up by his ear, the other sinking, a paunch that has
taken over the jacket's only button, a comb-over coming loose and one enormous shoe.

The skeleton stays upright; the slump is in the shapes, so every pose of the game inherits it."""
import math
import random
import sys
from pathlib import Path

from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from zombie import PAL, SIDES, Zombie, head_kit, along, blob, box, drape, facing, mix, mouth, shade, sheet, sphere, tube  # noqa: E402
import common  # noqa: E402
from common import Geo, lathe, torus, _bvh  # noqa: E402

SKIN = PAL["sage"]
JKT, JKT_D = PAL["jkt"], PAL["jkt_dark"]
rnd = random.Random(4)

z = Zombie(shoulder=(0.29, 1.14), drop={"l": 0.075, "r": -0.075}, wrist=(0.37, 0.69), knuckle=(0.375, 0.575),
           ankle=(0.17, 0.17), knee=(0.155, 0.44))
common.DETAIL = 0.56

# ------------------------------------------------ torso: hunched back, paunch, a jacket that will not close
torso = z["torso"]
BUTTON = Vector((0.018, 0, 0.905))


def slump(v):
    """Shear the shoulders so one rides high."""
    t = min(max((v.z - 0.9) / 0.3, 0.0), 1.0)
    return Vector((v.x, v.y, v.z + t * v.x * 0.44))


# height, centre x and y, half width, depth in front, depth behind
RINGS = ((0.765, 0.0, 0.0, 0.268, 0.208, 0.205), (0.81, 0.0, -0.01, 0.272, 0.238, 0.212), (0.87, -0.004, -0.018, 0.262, 0.252, 0.212),
         (0.93, -0.004, -0.014, 0.246, 0.226, 0.205), (1.0, 0.0, 0.0, 0.246, 0.19, 0.208), (1.065, 0.004, 0.016, 0.262, 0.17, 0.222),
         (1.13, 0.004, 0.03, 0.258, 0.152, 0.228), (1.185, 0.0, 0.038, 0.205, 0.122, 0.204), (1.228, 0.0, 0.032, 0.125, 0.092, 0.142))
SEG = 20


def ring(row, grow=0.0, seg=SEG):
    zz, cx, cy, rx, front, back = row
    out = []
    for i in range(seg):
        a = 2 * math.pi * (i + 0.5) / seg
        c, s_ = math.cos(a), math.sin(a)
        out.append(Vector((cx + (rx + grow) * c, cy + ((back if s_ > 0 else front) + grow) * s_, zz)))
    return out


def tug(v):
    """Creases run out from the one button that still holds, deep near it and gone a hand's width away."""
    if v.y > 0:
        return 0.0, 0.0
    d = Vector((v.x - BUTTON.x, 0, v.z - BUTTON.z))
    near = min(max(1.0 - (d.length - 0.05) / 0.2, 0.0), 1.0)
    return math.cos(math.atan2(d.z, d.x) * 6 + 0.4), near


rows = [ring(r) for r in RINGS[::-1]]
verts = [v for r in rows for v in r]
faces = [[j * SEG + i, (j + 1) * SEG + i, (j + 1) * SEG + (i + 1) % SEG, j * SEG + (i + 1) % SEG]
         for j in range(len(rows) - 1) for i in range(SEG)]
faces += [list(range(SEG)), [(len(rows) - 1) * SEG + i for i in range(SEG)][::-1]]
light = []
for n, v in enumerate(verts):
    wave, near = tug(v)
    across = math.sin(v.z * 46 + v.x * 9) * (0.6 if v.y > 0.05 else 0.0)  # the back creases above the waist
    low = max(1.0 - abs(v.z - 0.95) / 0.1, 0.0)
    d = Vector((v.x, v.y, 0)).normalized()
    v += d * (0.012 * wave * near + 0.012 * across * low)
    light.append(1.0 + near * (0.1 * max(wave, 0) - 0.34 * max(-wave, 0)) + low * (0.1 * max(across, 0) - 0.4 * max(-across, 0)))
jacket = Geo(verts, faces, JKT)
jacket.light = light
torso.add(jacket.deform(slump).set(join="arm", sharp=75))
skin_of_jacket = _bvh([jacket])


def on(x, zz, out=0.0):
    """A point on the front of the jacket."""
    hit = skin_of_jacket.ray_cast(Vector((x, -2, zz)), Vector((0, 1, 0)))[0]
    return (hit if hit is not None else Vector((x, -0.12, zz))) + Vector((0, -out, 0))


FRONT = Vector((0, -1, 0.25))


def patch(rows_, colors, light_, **kw):
    """Cloth lying on the jacket's front: rows of (x, z, lift)."""
    g = sheet([[on(*p) for p in r] for r in rows_], colors, light=light_)
    torso.add(facing(g, lambda p: FRONT).set(ao=0.35, occlude=False, mat="cloth", sharp=60, **kw))


# shirt: a V above the button, a wedge of paunch below it, tails out
patch([[(-0.085, 1.235, 0.004), (0.0, 1.21, 0.006), (0.085, 1.25, 0.004)], [(-0.075, 1.12, 0.005), (0.005, 1.12, 0.006), (0.085, 1.13, 0.005)],
       [(-0.036, 1.0, 0.006), (0.01, 1.0, 0.006), (0.055, 1.0, 0.006)], [(0.0, 0.915, 0.006), (0.016, 0.915, 0.006), (0.032, 0.915, 0.006)]],
      [PAL["linen"]] * 3, [0.6, 0.85, 1.0, 0.75])
patch([[(0.006, 0.895, 0.006), (0.018, 0.895, 0.006), (0.03, 0.895, 0.006)], [(-0.04, 0.83, 0.008), (0.02, 0.83, 0.012), (0.075, 0.83, 0.008)],
       [(-0.09, 0.772, 0.008), (0.02, 0.77, 0.012), (0.115, 0.772, 0.008)]], [PAL["linen"]] * 2, [0.6, 0.98, 1.05])
for x0, x1, x2, drop in ((-0.105, -0.05, 0.005, 0.7), (0.01, 0.075, 0.135, 0.665)):  # the tails
    a, b, c = on(x0, 0.785, 0.01), on(x1, 0.785, 0.014), on(x2, 0.785, 0.01)
    d = [Vector((x, p.y - 0.012, zz)) for x, zz, p in ((x0 + 0.012, drop + 0.03, a), (x1, drop, b), (x2 - 0.012, drop + 0.02, c))]
    for flip in (1, -1):
        gap = Vector((0, 0.0015 * flip, 0))  # two sides with some cloth between them
        g = sheet([[v - gap for v in row] for row in ([a, b, c], d)], [PAL["linen"]], light=[1.0, 0.85] if flip > 0 else [0.5, 0.5])
        torso.add(facing(g, lambda p, f=flip: FRONT * f).set(ao=0.0, occlude=False))
# lapels, wide and tired; the light one turns over at the notch
for k in (-1, 1):
    edge = [(0.07, 0.15, 1.225), (0.066, 0.185, 1.165), (0.058, 0.128, 1.128), (0.056, 0.165, 1.108), (0.036, 0.108, 1.02),
            (0.012, 0.03, 0.925)]
    lap = [[(BUTTON.x * (1.2 - zz) / 0.3 + k * a, zz + k * 0.012, 0.008), (BUTTON.x * (1.2 - zz) / 0.3 + k * (a + b) / 2, zz + k * 0.012, 0.03),
            (BUTTON.x * (1.2 - zz) / 0.3 + k * b, zz + k * 0.012, 0.022)] for a, b, zz in edge]
    patch(lap, [JKT_D] * 5, lambda j, i: (0.8, 1.15, 1.3)[i])
    under = [[(BUTTON.x * (1.2 - zz) / 0.3 + k * (b - 0.02), zz + k * 0.012, 0.012), (BUTTON.x * (1.2 - zz) / 0.3 + k * (b + 0.02), zz + k * 0.012 - 0.008, 0.002)]
             for a, b, zz in edge]
    patch(under, [JKT_D] * 5, [0.45] * 6)
# the button, holding on; its neighbour is only a thread
b = on(BUTTON.x, BUTTON.z, 0.012)
torso.add(blob((0.034, 0.02, 0.034), b, seg=14, rings=6, color=PAL["tie_spot"]).set(ao=0.0, mat="lacquer"))
# creases painted where the cloth is pulled tight
for deg, ln in ((8, 0.13), (35, 0.10), (152, 0.11), (178, 0.14), (205, 0.12), (232, 0.08), (-20, 0.12), (-46, 0.09)):
    d, w = Vector((math.cos(math.radians(deg)), math.sin(math.radians(deg)))), 0.011
    a, m = (BUTTON.x + d.x * 0.038, BUTTON.z + d.y * 0.038), (BUTTON.x + d.x * ln * 0.55, BUTTON.z + d.y * ln * 0.55)
    e = (BUTTON.x + d.x * ln, BUTTON.z + d.y * ln - 0.006)
    patch([[(*a, 0.004), (*a, 0.004)], [(m[0] - d.y * w, m[1] + d.x * w, 0.004), (m[0] + d.y * w, m[1] - d.x * w, 0.004)],
           [(*e, 0.003), (*e, 0.003)]], [JKT_D] * 2, [0.7, 0.75, 1.0])
p = on(-0.07, 0.82, 0.006)
torso.add(tube([p, p + Vector((0.006, -0.022, -0.02)), p + Vector((-0.012, -0.02, -0.055))], [0.006, 0.005, 0.004], seg=5, end_rings=1,
               color=PAL["cord"]).set(ao=0.0, occlude=False))
# tie: strangled at the neck, then away over the paunch
knot = on(0.004, 1.175, 0.03)
torso.add(blob((0.036, 0.028, 0.032), knot, seg=10, rings=6, color=PAL["tie_dull"]).set(ao=0.2))
path = [knot + Vector((0, -0.004, -0.02)), on(0.02, 1.08, 0.034), on(0.058, 0.99, 0.036), on(0.108, 0.91, 0.034), on(0.13, 0.86, 0.03)]
tie = tube(path, [(0.02, 0.014), (0.03, 0.012), (0.042, 0.012), (0.05, 0.012), (0.012, 0.008)], seg=10, end_rings=1, color=PAL["tie_dull"])
torso.add(tie.set(ao=0.3, sharp=40))
for x, zz in ((0.03, 1.055), (0.09, 0.935)):
    torso.add(blob((0.017, 0.007, 0.017), on(x, zz, 0.049), seg=8, rings=4, color=PAL["tie_spot"]).set(ao=0.0, occlude=False))
# breast pocket, torn open at one corner, with what is left of a handkerchief
pocket = [[(-0.175, 1.045, 0.01), (-0.105, 1.03, 0.01)], [(-0.165, 0.985, 0.012), (-0.112, 0.972, 0.012)]]
patch(pocket, [JKT_D], [1.25, 0.9])
patch([[(-0.168, 1.075, 0.016), (-0.14, 1.045, 0.02), (-0.112, 1.08, 0.016)], [(-0.166, 1.035, 0.013), (-0.14, 1.03, 0.014), (-0.114, 1.028, 0.013)]],
      [PAL["linen"]], [1.05, 0.7])


# the hem: frayed all round, with one long tear
def frayed(low, seg, tear):
    """How far down each point of a hem hangs."""
    out = [low + rnd.uniform(0.0, 0.03) * (1 if i % 2 else 0.2) for i in range(seg)]
    for i, dz in tear.items():
        out[i % seg] = low + dz
    return out


top = [slump(v) for v in ring(RINGS[0], 0.002)]
hang = frayed(0.692, SEG, {1: 0.05, 2: 0.072, 6: 0.06, 7: 0.07, 11: 0.066, 12: 0.03, 16: 0.05})
low = [Vector((v.x * 1.05, v.y * 1.06, zz)) for v, zz in zip(top, hang)]
for inside in (False, True):
    thick = [Vector((v.x * 0.97, v.y * 0.97, v.z)) if inside else v for v in top + low]
    g = sheet([thick[:SEG], thick[SEG:]], [JKT if not inside else JKT_D], light=[1.0, 0.86] if not inside else [0.5, 0.5], closed=True)
    torso.add(facing(g, lambda p, s_=(-1 if inside else 1): Vector((p.x, p.y, 0)) * s_).set(occlude=not inside, ao=0.0 if inside else 0.8, sharp=70))
# collar: up at the back, as if it were raining
for off, col, lt, sgn in ((0.0, JKT_D, (0.85, 1.25), 1), (-0.014, JKT, (0.6, 0.8), -1)):
    arc = [math.radians(-28 + 236 * i / 10) for i in range(11)]
    rows = [[slump(Vector(((r + off) * math.cos(a), 0.028 + (r + off) * math.sin(a), zz + 0.018 * math.sin(a)))) for a in arc]
            for r, zz in ((0.168, 1.262), (0.146, 1.205))]
    g = sheet(rows, [col], light=[lt[1], lt[0]])
    torso.add(facing(g, lambda p, s_=sgn: Vector((p.x, p.y - 0.028, 0.0)) * s_).set(ao=0.0, occlude=False))
torso.add(tube([(0, 0.03, 1.15), (0, -0.005, 1.22), (0, -0.03, 1.28)], [0.092, 0.084, 0.08], seg=14, end_rings=1, color=SKIN))

# ------------------------------------------------ pelvis and legs: trousers too short and worn through
TRS = PAL["slate"]
z["pelvis"].add(lathe([(0.12, 0.655), (0.205, 0.71), (0.222, 0.80), (0.21, 0.88), (0.17, 0.925)], seg=22, sy=0.8, color=TRS)
                .set(join="hips"))
z["pelvis"].add(lathe([(0.21, 0.805), (0.229, 0.812), (0.229, 0.846), (0.21, 0.853)], seg=22, sy=0.8, color=PAL["brown_dark"]))
for s, k in SIDES:
    j = z.j[s]
    hip, knee, ankle = j["hip"], j["knee"], j["ankle"]
    ax, at = along(hip, knee)
    up = tube([hip.lerp(knee, t) for t in (0, 0.35, 0.7, 1.0)], [0.124, 0.12, 0.112, 0.108], seg=17, color=TRS)
    drape(up, ax, lambda v, a: math.sin(at(v) * 11 + 1.4 * math.sin(a) * k), lambda v: 0.05 * min(max(at(v), 0.0), 1.0), dark=0.5)
    z["thigh_" + s].add(up.set(join="hips", sharp=80))
    shin = z["shin_" + s]
    mid = knee.lerp(ankle, 0.62)
    low = tube([knee.lerp(mid, t) for t in (0, 0.33, 0.66, 1.0)], [0.108, 0.108, 0.11, 0.118], seg=17, color=TRS, round_ends=(True, False))
    ax2, at2 = along(knee, mid)
    drape(low, ax2, lambda v, a: math.sin(at2(v) * 9 + 1.4 * math.sin(a) * k + 1.0), lambda v: 0.05, dark=0.5)
    shin.add(mouth(low, common._n(17), (0, 0, 1), 0.04, shade(TRS, 0.5), shrink=0.6))
    shin.add(low.set(join="hips", sharp=80))
    # frayed turn-ups
    rim = [Vector((mid.x + 0.121 * math.cos(2 * math.pi * i / 12), 0.121 * math.sin(2 * math.pi * i / 12), mid.z + 0.012)) for i in range(12)]
    rag = [Vector((mid.x + (v.x - mid.x) * 1.05, v.y * 1.05, mid.z - (0.012 if i % 2 else 0.045 + rnd.uniform(-0.012, 0.012)))) for i, v in enumerate(rim)]
    g = sheet([rim, rag], [shade(TRS, 0.8)], light=[1.0, 0.9], closed=True)
    shin.add(facing(g, lambda p, x=mid.x: Vector((p.x - x, p.y, 0))))
    shin.add(tube([mid + Vector((0, 0, 0.03)), ankle], [0.064, 0.06], seg=14, end_rings=1, color=PAL["linen"] if s == "l" else SKIN))
    if s == "l":
        shin.add(torus(0.062, 0.014, ankle + Vector((0, 0, 0.075)), seg=14, sides=4, color=PAL["brick"]))

# left: an ordinary little shoe
lx = z.j["l"]["ankle"].x
lf = z["foot_l"]
lf.add(blob((0.098, 0.155, 0.082), (lx, -0.055, 0.105), e_lat=0.8, e_lon=0.85, seg=14, rings=8, color=PAL["brown_dark"]).set(join="shoe"))
lf.add(blob((0.11, 0.17, 0.032), (lx, -0.055, 0.032), e_lat=0.5, e_lon=0.8, seg=16, rings=6, color=PAL["crepe"]))
lf.add(sphere(0.066, (lx, 0.0, 0.16), seg=10, rings=6, color=PAL["brown_dark"]).set(join="shoe"))

# right: THE shoe
rx = -0.215
rf = z["foot_r"]


def toe_up(v):
    """Clown-shoe profile: the front swells and curls up."""
    t = min(max((-v.y - 0.12) / 0.3, 0.0), 1.0)
    return Vector((rx + (v.x - rx) * (1 + 0.14 * t), v.y, v.z + 0.05 * t * t))


upper = blob((0.172, 0.33, 0.135), (rx, -0.15, 0.14), e_lat=0.82, e_lon=0.82, seg=20, rings=11, color=PAL["brown"])
upper.deform(lambda v: Vector((v.x, v.y, v.z + (0.035 * max(-v.y - 0.18, 0) / 0.2 if v.z > 0.14 else 0))))
# polished once, at the toe; scuffed and creased where it bends
upper.lit(lambda v, n: (1.0 + 0.22 * max(n.z, 0.0) * min(max((-v.y - 0.2) / 0.15, 0.0), 1.0)) * (0.72 if abs(v.y + 0.2) < 0.035 and v.z > 0.16 else 1.0))
rf.add(upper.deform(toe_up).set(mat="leather"))
rf.add(blob((0.192, 0.355, 0.045), (rx, -0.15, 0.045), e_lat=0.45, e_lon=0.82, seg=22, rings=7,
            color=PAL["crepe"]).deform(toe_up))
rf.add(torus(0.082, 0.03, (z.j["r"]["ankle"].x, -0.0, 0.245), seg=16, sides=8, color=PAL["brown_dark"]))
rf.add(blob((0.11, 0.13, 0.04), (rx + 0.005, -0.145, 0.268), seg=14, rings=6, color=PAL["brown_dark"]))
for i, yy in enumerate((-0.1, -0.19)):
    for a in (-1, 1):
        rf.add(tube([(rx - 0.065 * a, yy + 0.028, 0.298 - i * 0.006), (rx + 0.065 * a, yy - 0.028, 0.305 - i * 0.006)],
                    0.0135, seg=5, end_rings=1, color=PAL["cord"]))
for a in (-1, 1):  # one loop of the bow has given up
    rf.add(torus(0.044, 0.014, (0, 0, 0), seg=12, sides=5, sy=0.6, color=PAL["cord"]).rot("Y", a * 18 + (30 if a > 0 else 0))
           .rot("Z", a * 22).move((rx + a * 0.046, -0.07, 0.315 - (0.02 if a > 0 else 0.0))))
rf.add(box((0.085, 0.09, 0.022), (0, 0, 0), bevel=0.01, segments=1, color=PAL["jkt_patch"]).rot("Z", 20).rot("X", 24)
       .move((rx - 0.04, -0.39, 0.252)))
for g in rf.geos:
    g.scale((1.06, 1.08, 1.05), (rx, 0.0, 0.0))

# ------------------------------------------------ arms: one sleeve too long, one torn off short
for s, k in SIDES:
    j = z.j[s]
    el, wr = j["elbow"], j["wrist"]
    fa = z["forearm_" + s]
    if s == "l":
        z.sleeve(s, JKT, r=(0.128, 0.102, 0.098), upto=1.06, end=0.112)
        fa.add(tube([wr + Vector((0, 0, 0.05)), wr], [0.07, 0.068], seg=12, end_rings=1, color=PAL["linen"]))
    else:
        z.sleeve(s, JKT, r=(0.12, 0.1, 0.096), upto=0.5, end=0.108)
        stop = el.lerp(wr, 0.5)
        rim = [Vector((stop.x + 0.109 * math.cos(2 * math.pi * i / 10), 0.109 * math.sin(2 * math.pi * i / 10), stop.z + 0.01)) for i in range(10)]
        rag = [Vector((stop.x + (v.x - stop.x) * 1.04, v.y * 1.04, stop.z - (0.006 if i % 2 else rnd.uniform(0.028, 0.055)))) for i, v in enumerate(rim)]
        fa.add(facing(sheet([rim, rag], [JKT], light=[1.0, 0.85], closed=True), lambda p, x=stop.x: Vector((p.x - x, p.y, 0))))
        # the bare forearm: bony at the wrist
        fa.add(tube([el.lerp(wr, 0.3), el.lerp(wr, 0.62), el.lerp(wr, 0.86), wr], [0.072, 0.074, 0.06, 0.068], seg=14, end_rings=1, color=SKIN)
               .set(join="hand"))
    # the joints stay level with the skeleton's; the padding alone hunches up on one side and slides off the other
    ball = z["upper_arm_" + s].geos[-1]
    lift = 0.04 if s == "l" else -0.026
    ball.deform(lambda v, sh=j["shoulder"], el=el: Vector((v.x, v.y, v.z + lift * min(max((v.z - el.z) / (sh.z - el.z), 0.0), 1.0) ** 2)))
z.hand("l", SKIN, scale=1.1, splay=1.0)
z.hand("r", SKIN, scale=1.24, reach=1.12, splay=1.35)
z["forearm_l"].add(blob((0.03, 0.062, 0.07), z.j["l"]["elbow"] + Vector((0.088, 0.03, 0)), seg=11, rings=6, color=PAL["jkt_patch"])
                   .set(mat="leather"))

# ------------------------------------------------ head: carried low and forward, tipped towards the low shoulder
CX, CY, CZ = 0.0, -0.042, 1.452
skull = blob((0.288, 0.262, 0.272), (CX, CY, CZ), e_lat=0.92, e_lon=0.94, seg=29, rings=18, color=SKIN)


def bony(v):
    """Heavy jowls, hollow temples, a narrow lumpy crown."""
    t = (v.z - CZ) / 0.27
    wide = 1.0 + 0.11 * max(-t, 0.0) - 0.1 * max(t, 0.0) ** 1.5
    temple = 1.0 - 0.05 * math.exp(-((t - 0.25) / 0.22) ** 2) * min(abs(v.x) / 0.2, 1.0)
    dent = -0.022 * math.exp(-((v.x + 0.09) ** 2 + (v.y - 0.02) ** 2) / 0.008) if t > 0.4 else 0.0
    return Vector((v.x * wide * temple, v.y * (1.0 + 0.04 * max(-t, 0.0)), v.z + dent))


skull.deform(bony)
skull.lit(lambda v, n: 1.0 - 0.28 * math.exp(-(((abs(v.x) - 0.105) / 0.09) ** 2 + ((v.z - 1.49) / 0.085) ** 2)) * (1 if v.y < -0.1 else 0)
          - 0.16 * math.exp(-(((abs(v.x) - 0.25) / 0.06) ** 2 + ((v.z - 1.36) / 0.06) ** 2)) + 0.1 * max(n.z, 0.0))
f = z.head(skull, tilt=-15, roll=-5)

f.eye("l", f.surf(0.108, 1.507, -0.03), 0.094, PAL["sage_dark"], iris=PAL["amber"], pupil=0.27, look=(0.1, 0.05),
      lid=0.58, lid_tilt=12)
f.eye("r", f.surf(-0.108, 1.492, -0.026), 0.068, PAL["sage_dark"], pupil=0.34, look=(0.12, -0.15), lid=0.15,
      lid_tilt=-6)
# bags under the eyes
for k, w, zz in ((1, 0.075, 1.412), (-1, 0.06, 1.424)):
    f.add(tube([f.surf(k * 0.11 - w, zz + 0.012, 0.002), f.surf(k * 0.11, zz - 0.012, 0.012), f.surf(k * 0.11 + w, zz + 0.014, 0.002)],
               [0.012, 0.02, 0.01], seg=8, end_rings=1, color=mix(SKIN, PAL["jkt"], 0.45)).set(mat="cloth"), ao=0.1)
f.brow(0.035, 0.205, 1.632, 1.615, 0.028, PAL["ink"], arch=0.035, out=0.01)
f.brow(-0.195, -0.035, 1.55, 1.592, 0.03, PAL["ink"], arch=0.0, out=0.014)
f.add(blob((0.056, 0.066, 0.052), f.surf(0.005, 1.427, 0.024), seg=13, rings=8, color=mix(SKIN, PAL["brick"], 0.45)), ao=0.3)
f.grin(0.185, 1.327, 0.07, 0.052, skew=0.014, teeth_top=((-0.036, 0.06, 0.07), (0.03, 0.058, 0.062), (0.125, 0.038, 0.035)))
f.jaw(1.36, 1.252, (0.198, 0.172, 0.088), SKIN, teeth=((-0.105, 0.04, 0.05), (0.075, 0.035, 0.035)), tongue=False)
f.ears(1.46, 0.292, SKIN, PAL["sage_dark"], size=(0.042, 0.072, 0.1), angles=(34, -4))


# hair: a comb-over, one dark lick from a parting low on the left, that lets go on the right
def scalp(x, y):
    hit = f.tree.ray_cast(Vector((x, y, 3)), Vector((0, 0, -1)))[0]
    return hit if hit is not None else Vector((x, y, 1.5))


HAIR, GREY = PAL["ink"], mix(PAL["ink"], PAL["ash"], 0.75)
cols, across = (0.245, 0.17, 0.08, -0.02, -0.12, -0.2), (-0.125, -0.075, -0.025, 0.025, 0.075, 0.12)


def lick(x, y):
    """The lie of the hair: gathered at the parting, spread over the crown, standing off it in the middle."""
    t = (0.245 - x) / 0.445
    yy = 0.02 + (y - 0.02) * min(0.35 + t * 1.2, 1.0) - 0.035 * math.sin(math.pi * t)
    return scalp(x, yy) + Vector((0, 0, 0.012 + 0.022 * math.sin(math.pi * min(t + 0.05, 1.0))))


comb = sheet([[lick(x, y) for x in cols[::-1]] for y in across[::-1]], lambda j, i: GREY if j == 3 else HAIR,
             light=lambda j, i: (0.85, 1.35)[j % 2])
f.add(facing(comb, lambda p: Vector((0, 0, 1))), ao=0.3)
for y, loose, r, col in ((-0.095, 0.13, 0.036, HAIR), (-0.01, 0.2, 0.042, GREY), (0.09, 0.16, 0.036, HAIR)):
    pts = [lick(0.03, y) - Vector((0, 0, 0.012)), lick(-0.1, y), lick(-0.2, y) + Vector((0, 0, 0.012))]
    d = Vector((-1.0, (y - 0.02) * 1.6, 0)).normalized()
    pts += [pts[-1] + d * loose * 0.55 + Vector((0, 0, 0.02 + 0.2 * loose)), pts[-1] + d * loose * 1.1 + Vector((0, 0, -0.02 + 0.1 * loose))]
    f.add(tube(pts, [(r * 0.5, r * 0.3), (r, r * 0.55), (r * 1.1, r * 0.55), (r * 0.8, r * 0.5), (0.006, 0.006)], seg=9, end_rings=1, color=col), ao=0.4)
# lank curtains from ear to ear round the back
for i in range(6):
    a = math.radians(-12 + 204 * i / 5)
    d = Vector((math.cos(a), math.sin(a), 0))
    hit = f.tree.ray_cast(Vector((CX, CY, 1.545)) + d * 2, -d)[0]
    long = (0.13, 0.18, 0.13, 0.2, 0.14, 0.11)[i]
    p = hit - d * 0.03
    sway = Vector((-d.y, d.x, 0)) * (0.03 if i % 2 else -0.025)
    f.add(tube([p + Vector((0, 0, 0.03)), p + d * 0.052 + Vector((0, 0, -0.02)), p + d * 0.095 + sway + Vector((0, 0, -long))],
               [0.068, 0.074, 0.008], seg=9, end_rings=1, color=GREY if i == 3 else HAIR), ao=0.4)

# ------------------------------------------------ the other two heads
# a flat cap pulled low, long face, heavy lids
f = head_kit(z, 1, SKIN, "sage_dark", detail=0.36, radii=(0.262, 0.245, 0.285), tilt=-15, roll=4, lids=(0.2, 0.1), chin=-0.1,
             eyes=(0.1, 1.49, 0.075), brows=(1.575, 1.56, 0.024), nose=(0.062, 1.415),
             grin=(0.15, 1.32, -0.012, 0.035))
f.add(blob((0.315, 0.31, 0.09), (0.0, -0.035, 1.705), e_lat=0.8, seg=20, rings=8, color=JKT), ao=0.4)
f.add(blob((0.19, 0.12, 0.03), (0.0, -0.31, 1.668), seg=14, rings=6, color=JKT_D), ao=0.2)
for k in (-1, 1):
    f.add(blob((0.07, 0.15, 0.12), (k * 0.25, 0.06, 1.55), seg=10, rings=7, color=PAL["ash"]), ao=0.4)
# bald and shining, two great side tufts and round spectacles
f = head_kit(z, 2, SKIN, "sage_dark", detail=0.3, radii=(0.295, 0.265, 0.262), tilt=-18, roll=-3, chin=-0.14, lids=(0.5, 0.55),
             eyes=(0.108, 1.495, 0.078), brows=(1.6, 1.62, 0.026), brow_colour="ash", grin=(0.14, 1.318, 0.04, 0.04))
for k in (-1, 1):
    for dx, dy, dz, r in ((0.29, 0.03, 1.57, 0.105), (0.3, 0.12, 1.53, 0.09)):
        f.add(blob((r, r * 1.1, r), (k * dx, dy, dz), seg=7, rings=4, color=PAL["ash"]), ao=0.4)
    f.add(torus(0.09, 0.012, (0, 0, 0), seg=10, sides=3, color=PAL["ink"]).rot("X", 80).move(
        f.surf(k * 0.108, 1.495, 0.07)), ao=0.0)
f.add(tube([f.surf(-0.025, 1.505, 0.08), f.surf(0.025, 1.505, 0.08)], 0.01, seg=5, end_rings=1, color=PAL["ink"]), ao=0.0)

# ------------------------------------------------ cut faces
z.caps(waist_r=(0.224, 0.18), waist_lo=0.768, waist_hi=0.93, shoulder_r=0.1, arm_ball=0.118, wrist_r=0.078,
       finger_r=0.062, finger_wide=1.4, waist_at=(0.0, -0.012))
# the cut faces follow the padding, on both sides of the seam; their joints stay where they are
for s, up in (("l", 0.03), ("r", -0.024)):
    for part in ("arm", "torso"):
        for g in z["cap_shoulder_%s_%s" % (s, part)].geos:
            g.move((0, 0, up))

z.finish("zombie_shuffler", slots=(("jkt", "jkt_dark"), ("slate",), ("tie_dull",)))
