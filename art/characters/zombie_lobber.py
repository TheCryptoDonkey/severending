"""Lobber: a pitcher who never left the mound. Tall and thin and leaning, one arm grown long with throwing and the other
not grown at all; on his back a basket of what he throws, some of it still waving.

What sticks out of the basket is part of the torso and never comes loose. It is painted dimmer than a hand on an arm."""
import math
import sys
from pathlib import Path

from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
import zombie  # noqa: E402
from zombie import PAL, SIDES, Zombie, blob, box, crown, facing, head_kit, mix, ring, round_the_head, shade, sheet, shell, sphere, trunk, tube  # noqa: E402
import common  # noqa: E402
from common import lathe, torus, _bvh  # noqa: E402

SKIN, SKIN_D = PAL["rose_grey"], PAL["rose_grey_dark"]
SHIRT, STRIPE = PAL["flannel"], PAL["carrot"]
GREEN, GREEN_D = PAL["grass"], PAL["grass_dark"]
STRAW, STRAW_D = PAL["wicker"], PAL["wicker_dark"]
STRAP, STUD = PAL["brown_dark"], PAL["ivory"]
# named here and not in SURFACES, where they would change what the other kinds' mixed colours are made of
zombie._MADE_OF.update({PAL[c][:3]: m for m, names in (("skin", ("rose_grey", "rose_grey_dark", "rose_grey_lip")), ("cloth", (
    "flannel", "carrot", "grass", "grass_dark")), ("wood", ("wicker", "wicker_dark"))) for c in names})

LONG = "r"  # the throwing arm
z = Zombie(shoulder=(0.27, 1.14), drop={"l": 0.06, "r": -0.04}, elbow=(0.345, 0.96), wrist=(0.365, 0.80), knuckle=(0.37, 0.705),
           arms={LONG: {"elbow": (0.50, 0.85), "wrist": (0.625, 0.565), "knuckle": (0.65, 0.42)}},
           hip=(0.12, 0.745), knee=(0.155, 0.46), ankle=(0.165, 0.175), neck=1.17, skin="rose_grey",
           head_at=(0.90, (-0.065, -0.05, 0.06)))
common.DETAIL = 0.54

# ------------------------------------------------ torso: thin, bent like a bow away from the basket
torso = z["torso"]
BODY = ((0.785, 0, 0, 0.182, 0.142, 0.142), (0.84, 0, 0, 0.198, 0.152, 0.150), (0.92, -0.004, -0.004, 0.178, 0.146, 0.136),
        (1.0, -0.014, -0.012, 0.182, 0.142, 0.134), (1.08, -0.024, -0.016, 0.212, 0.140, 0.146), (1.15, -0.028, -0.012, 0.222, 0.128, 0.150),
        (1.205, -0.028, -0.005, 0.165, 0.10, 0.12), (1.235, -0.028, -0.005, 0.095, 0.075, 0.08))


def striped(g, seg):
    """Every other row of faces along a trunk or a tube, whichever way it bends."""
    g.colors = [STRIPE if i % seg % 2 else c for i, c in enumerate(g.colors)]
    return g


body = striped(trunk(BODY, 30, SHIRT), common._n(30))
body.colors[-2:] = [SHIRT] * 2
torso.add(body.set(mat="cloth"))
skin_of = _bvh([body])


def on(x, zz, side=-1, out=0.0):
    hit = skin_of.ray_cast(Vector((x, 2 * side, zz)), Vector((0, -side, 0)))[0]
    return (hit if hit is not None else Vector((x, 0.1 * side, zz))) + Vector((0, side * out, 0))


torso.add(tube([(-0.02, 0, 1.17), (-0.055, -0.03, 1.33)], [0.072, 0.066], seg=12, end_rings=1, color=SKIN))
torso.add(torus(0.088, 0.024, (-0.028, -0.006, 1.222), seg=16, sides=5, color=GREEN), ao=0.2)

# THE BASKET, slung on two straps and leaning the way he does not
FOOT, RIM = Vector((0.045, 0.275, 0.94)), Vector((0.31, 0.44, 1.425))  # all of it above the waist
up = (RIM - FOOT).normalized()
tilt = Vector((0, 0, 1)).rotation_difference(up).to_matrix()
deep = (RIM - FOOT).length


def slung(g):
    return g.deform(lambda v: tilt @ v + FOOT)


weave = [(0.125, 0.0), (0.15, 0.03), (0.172, deep * 0.25), (0.195, deep * 0.5), (0.218, deep * 0.75), (0.24, deep)]
g = lathe(weave, seg=24, color=STRAW)
g.paint(lambda c, n: STRAW_D if (int(math.degrees(math.atan2(c.y, c.x)) / 30 + 12) + int(c.z / deep * 5)) % 2 else None)
torso.add(slung(g).set(mat="wood"), ao=0.4)
torso.add(slung(torus(0.24, 0.032, (0, 0, deep), seg=22, sides=6, color=STRAW)).set(mat="wood"), ao=0.2)
torso.add(slung(torus(0.186, 0.018, (0, 0, deep * 0.4), seg=20, sides=5, color=STRAW)).set(mat="wood"), ao=0.2)
torso.add(slung(lathe([(0.205, deep - 0.02), (0.2, deep + 0.012)], seg=18, color=PAL["ink"])), ao=0.0)
for k in (-1, 1):
    x = k * 0.125 - 0.012
    torso.add(tube([on(x * 0.95, 0.94, -1, 0.004), on(x, 1.08, -1, 0.006), Vector((x, -0.08, 1.215)), Vector((x, 0.06, 1.225)), on(x, 1.1, 1, 0.02)],
                   [(0.03, 0.014)] * 5, seg=6, end_rings=1, color=STRAP).set(mat="leather"), ao=0.2)

# its load: an arm that wants to be picked, and a hand that wants out. Two large things and no more, and neither of them
# green, or it looks like vegetables


def dim(c, much=0.12):
    """Greyer and darker than the same thing on a zombie: these two are never loose."""
    return shade(mix(c, PAL["ash"], much), 0.84)


def finger(points, r, colour):
    torso.add(tube(points, [r, r * 1.06, r * 0.82], seg=9, end_rings=2, color=colour).set(mat="skin"), ao=0.2)


# the arm, up to the elbow in there, in the rest of a sleeve. Its hand is bent outwards and spread as wide as it goes, flat
# enough to be seen whole from above, whether he comes or goes
PICK, SLEEVE = dim(PAL["teal"]), dim(PAL["jkt"], 0.1)
root, d = RIM + Vector((-0.02, 0.04, -0.06)), Vector((0.60, 0.13, 0.79)).normalized()
palm = root + d * 0.41
front = Vector((-0.42, -0.18, 0.89)).normalized()
reach = Vector((0.88, -0.03, 0.47))
reach = (reach - front * reach.dot(front)).normalized()
side = front.cross(reach)
torso.add(tube([root - d * 0.06, root + d * 0.12], [0.074, 0.09], seg=12, end_rings=1, color=SLEEVE).set(mat="cloth"), ao=0.4)
turned = Vector((0, 0, 1)).rotation_difference(d).to_matrix()
torso.add(torus(0.082, 0.022, (0, 0, 0.12), seg=14, sides=5, color=dim(PAL["linen"], 0.1)).deform(lambda v: root + turned @ v).set(mat="cloth"), ao=0.2)
torso.add(tube([root + d * 0.1, root + d * 0.2, root + d * 0.34, palm], [0.064, 0.07, 0.056, 0.056], seg=12, end_rings=1, color=PICK).set(mat="skin"), ao=0.3)
torso.add(blob((0.108, 0.108, 0.058), (0, 0, 0), e_lat=0.8, e_lon=0.8, seg=13, rings=8, color=PICK).deform(
    lambda v: palm + reach * (v.x + 0.03) + side * v.y + front * v.z).set(mat="skin"), ao=0.3)
for a, ln in ((-42, 0.175), (-3, 0.195), (36, 0.18), (92, 0.14)):
    w = reach * math.cos(math.radians(a)) + side * math.sin(math.radians(a))
    b = palm + reach * 0.03 + w * 0.07
    finger([b, b + w * ln * 0.6, b + (w + front * 0.15) * ln], 0.048, PICK)

# the hand over the rim, cut off behind the wrist
HANG = dim(mix(PAL["rose_grey"], PAL["lilac"], 0.5))
at = math.radians(-52)
u, t = Vector((math.cos(at), math.sin(at), 0)), Vector((-math.sin(at), math.cos(at), 0))


def over(r, sideways, h):
    """r from the middle of the basket, h above its rim."""
    return tilt @ (u * r + t * sideways + Vector((0, 0, deep + h))) + FOOT


torso.add(blob((0.092, 0.105, 0.056), (0, 0, 0), e_lat=0.8, e_lon=0.8, seg=13, rings=7, color=HANG).deform(
    lambda v: over(0.235 + v.x, v.y, 0.07 - 0.35 * v.x + v.z)).set(mat="skin"), ao=0.3)
stump, end = over(0.17, 0, 0.09), over(0.085, 0, 0.165)
torso.add(tube([stump, end], [0.066, 0.064], seg=12, end_rings=1, round_ends=(True, False), color=HANG).set(mat="skin"), ao=0.3)
torso.add(common.cap_disc(end, end - stump, 0.072, depth=0.03, face=dim(PAL["cap_face"], 0.1), ring=dim(PAL["cap_ring"], 0.1)), ao=0.0)
for x, ln in ((-0.078, 0.15), (0.0, 0.18), (0.078, 0.16)):
    finger([over(0.29, x, 0.055), over(0.335, x * 1.08, -0.02), over(0.312, x * 1.12, -ln)], 0.044, HANG)
finger([over(0.235, -0.085, 0.07), over(0.27, -0.155, 0.045), over(0.30, -0.19, -0.03)], 0.037, HANG)

# ------------------------------------------------ pelvis and legs: knee breeches, one sock up, one down, boots for kicking
pelvis = z["pelvis"]
pelvis.add(lathe([(0.10, 0.655), (0.155, 0.71), (0.172, 0.79), (0.174, 0.85), (0.15, 0.905), (0.12, 0.925)], seg=18, sy=0.80, color=SHIRT))
pelvis.add(torus(0.161, 0.017, (0, 0, 0.838), sy=0.80, seg=22, sides=5, color=GREEN_D), ao=0.2)
for s, k in SIDES:
    j = z.j[s]
    hip, knee, ankle = j["hip"], j["knee"], j["ankle"]
    thigh, shin = z["thigh_" + s], z["shin_" + s]
    # breeches: narrow at the hip, blown up over the knee and gathered under it
    gather = knee + Vector((k * 0.004, 0, -0.035))
    thigh.add(tube([hip, hip.lerp(knee, 0.4), hip.lerp(knee, 0.8), knee], [0.08, 0.088, 0.118, 0.112], seg=16, color=SHIRT))
    thigh.add(tube([hip + Vector((k * 0.074, 0, -0.03)), hip.lerp(knee, 0.4) + Vector((k * 0.082, 0, 0)), hip.lerp(knee, 0.8) + Vector((k * 0.112, 0, 0)), knee + Vector((k * 0.106, 0, 0))],
                   [(0.014, 0.03)] * 4, seg=6, end_rings=1, color=STRIPE), ao=0.3)
    shin.add(tube([knee, gather], [0.11, 0.07], seg=16, end_rings=1, color=SHIRT))
    shin.add(torus(0.054, 0.02, gather + Vector((0, 0, -0.03)), seg=14, sides=5, color=GREEN), ao=0.2)
    if s == "l":  # one sock up, in rings
        n = 6
        sock = tube([gather.lerp(ankle, i / n) for i in range(n + 1)], [0.05, 0.056, 0.057, 0.053, 0.048, 0.045, 0.044], seg=13, end_rings=1, color=SHIRT)
        sock.paint(lambda c, n_: STRIPE if int((gather.z - c.z) / (gather.z - ankle.z) * 6 + 6) % 2 else None)
        shin.add(sock)
    else:  # the other has given up
        shin.add(tube([gather, gather.lerp(ankle, 0.4), ankle], [0.04, 0.045, 0.038], seg=12, end_rings=1, color=SKIN))
        for i, (dz, r) in enumerate(((0.108, 0.058), (0.078, 0.066), (0.046, 0.069))):
            shin.add(torus(r - 0.008, 0.023, ankle + Vector((0.006 * (-1) ** i, 0, dz)), seg=13, sides=6, color=STRIPE if i % 2 else SHIRT), ao=0.5)
    # boots: long, square in the toe, turned out like a clown's, on studs
    x = ankle.x + k * 0.006
    foot, TOE_OUT = z["foot_" + s], k * 30

    def kick(v):
        t = min(max((-v.y - 0.12) / 0.2, 0.0), 1.0)
        return Vector((v.x, v.y, v.z + 0.05 * t * t))

    boot = [blob((0.118, 0.262, 0.094), (x, -0.115, 0.134), e_lat=0.8, e_lon=0.8, seg=16, rings=9, color=GREEN).deform(kick).set(mat="leather", ao=0.8),
            blob((0.13, 0.276, 0.032), (x, -0.115, 0.058), e_lat=0.45, e_lon=0.75, seg=17, rings=5, color=PAL["crepe"]).deform(kick),
            tube([ankle + Vector((0, 0, -0.03)), ankle + Vector((0, 0.005, 0.04))], [0.08, 0.074], seg=12, end_rings=1, color=GREEN).set(mat="leather")]
    for dx, y in ((-0.065, -0.29), (0.065, -0.29), (0.0, -0.18), (-0.055, 0.05), (0.055, 0.05)):
        lift = kick(Vector((0, y, 0))).z
        boot.append(tube([(x + dx, y, 0.0), (x + dx, y, 0.045 + lift)], [0.018, 0.028], seg=7, round_ends=(False, False), color=STUD).set(ao=0.0))
    for i, yy in enumerate((-0.12, -0.18, -0.24)):
        boot.append(tube([(x - 0.056, yy, 0.226 - i * 0.012), (x + 0.056, yy, 0.226 - i * 0.012)], 0.015, seg=6, end_rings=1, color=SHIRT).set(ao=0.1))
    foot.add([g.rot("Z", TOE_OUT, ankle) for g in boot])

# ------------------------------------------------ arms: THE arm, and the other one
for s, k in SIDES:
    j = z.j[s]
    sh, el, wr = j["shoulder"], j["elbow"], j["wrist"]
    ua, fa = z["upper_arm_" + s], z["forearm_" + s]
    big = s == LONG
    stop = sh.lerp(el, 0.55 if big else 0.75)
    r0, r1 = (0.098, 0.092) if big else (0.084, 0.078)
    sleeve = tube([sh, sh.lerp(stop, 0.5), stop], [r0, r0, r1 * 1.12], seg=16, color=SHIRT, round_ends=(True, False))
    ua.add(striped(sleeve, common._n(16)).set(mat="cloth"))
    ua.add(torus(r1 * 1.05, 0.02, stop, seg=16, sides=5, color=GREEN).deform(lambda v, a=(el - sh).normalized(), p=stop: Vector((0, 0, -1)).rotation_difference(a).to_matrix() @ (v - p) + p), ao=0.2)
    if big:
        ua.add(tube([stop, el], [0.07, 0.066], seg=12, color=SKIN))
        fa.add(tube([el, el.lerp(wr, 0.4), wr], [0.068, 0.088, 0.078], seg=13, color=SKIN))
        fa.add(torus(0.086, 0.03, wr.lerp(el, 0.36), seg=16, sides=6, color=STRIPE).set(mat="cloth"), ao=0.2)
        z.hand(s, SKIN, scale=2.0, splay=1.25)
    else:
        ua.add(tube([stop, el], [0.05, 0.046], seg=10, color=SKIN))
        fa.add(tube([el, wr], [0.048, 0.042], seg=10, color=SKIN))
        z.hand(s, SKIN, scale=0.82)

# ------------------------------------------------ three heads: long in the face, a cap that has seen every ball but the last
R = (0.225, 0.24, 0.30)
FACE = dict(radii=R, chin=0.16, tilt=-15, roll=-9, eyes=(0.092, 1.50, 0.082), lids=(0.5, 0.78), lid_tilt=4, pupil=0.27, brows=(1.605, 1.60, 0.018),
            brow_colour="brown_dark", nose=(0.05, 1.415), grin=(0.125, 1.30, 0.035, 0.045), teeth=((-0.045, 0.05, 0.05), (0.03, 0.05, 0.042)),
            jaw=(1.35, 1.225, (0.135, 0.15, 0.085)), ears=(1.45, (0.035, 0.06, 0.095)))


def cap(f, askew, colour=GREEN):
    """A ball cap, its brim pointing anywhere but forward."""
    f.add(shell(f, colour, lambda x, y: 1.605 + 0.25 * max(-y, 0.0) - 0.1 * max(y, 0.0), grow=1.1, radii=R), ao=0.4)
    f.add(blob((0.17, 0.20, 0.022), (0, -0.30, 0), e_lat=0.6, seg=16, rings=5, color=colour)
          .deform(lambda v: Vector((v.x, v.y, v.z - 1.6 * v.x * v.x))).rot("X", -6).rot("Z", askew).move((0, -0.03, 1.645)), ao=0.2)
    f.add(sphere(0.034, crown(f, 0, -0.03) + Vector((0, 0, 0.03)), seg=8, rings=5, color=STRIPE), ao=0.0)


f = head_kit(z, 0, SKIN, "rose_grey_dark", detail=0.46, **FACE)
cap(f, -52)
f = head_kit(z, 1, SKIN, "rose_grey_dark", detail=0.36, **{**FACE, "roll": -4})
cap(f, 38)
f = head_kit(z, 2, SKIN, "rose_grey_dark", detail=0.36, **{**FACE, "roll": -12})
cap(f, 160)

# ------------------------------------------------ cut faces
z.caps(waist_r=(0.172, 0.138), waist_lo=0.78, waist_hi=0.93, shoulder_r={"r": 0.09, "l": 0.078}, arm_ball={"r": 0.098, "l": 0.084}, shoulder_in=0.06,
       wrist_r={"r": 0.096, "l": 0.056}, wrist_gap={"r": 0.07, "l": 0.045}, finger_r={"r": 0.09, "l": 0.05}, finger_wide=1.4, motif="swirl",
       laces=[(0.02, 0.97), (0.26, 1.04), (0.10, 1.15), (0.38, 1.22), (0.22, 1.33), (0.46, 1.40)])
z.finish("zombie_lobber", slots=(("flannel",), ("carrot",), ("grass", "grass_dark")))
