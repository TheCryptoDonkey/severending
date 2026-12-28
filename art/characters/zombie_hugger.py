"""Hugger: broad and soft, arms that are always about to open, patched dungarees, the biggest smile at the
fair and a roll of tape on the belt for putting friends back together.

Its outline is wide and low: shoulders like a wardrobe and hands like shovels."""
import math
import sys
from pathlib import Path

from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from zombie import PAL, SIDES, Zombie, blob, box, crown, head_kit, mix, shell, sphere, tube  # noqa: E402
import common  # noqa: E402
from common import lathe, torus, _bvh  # noqa: E402

SKIN = PAL["olive"]
BIB, BIB_D = PAL["bib"], PAL["bib_dark"]
SHIRT, PATCH = PAL["oat"], PAL["moss_dull"]
BOOT, TAPE, STITCH = PAL["brown_dark"], PAL["crepe"], PAL["cord"]

z = Zombie(shoulder=(0.42, 1.06), elbow=(0.59, 0.90), wrist=(0.68, 0.72), knuckle=(0.715, 0.60),
           hip=(0.19, 0.72), knee=(0.215, 0.43), ankle=(0.23, 0.16), neck=1.09, skin="olive")
common.DETAIL = 0.52

# ------------------------------------------------ torso: a broad chest in a soft shirt, the bib over it
torso = z["torso"]
body = lathe([(0.245, 0.79), (0.285, 0.85), (0.3, 0.93), (0.315, 1.02), (0.37, 1.09), (0.35, 1.15), (0.24, 1.2),
              (0.1, 1.23)], seg=26, sy=0.66, color=SHIRT)
body.paint(lambda c, n: BIB if c.z < 0.93 else None)
torso.add(body.set(mat="cloth"))
skin_of = _bvh([body])


def on(x, zz, side=-1, out=0.012):
    hit = skin_of.ray_cast(Vector((x, 2 * side, zz)), Vector((0, -side, 0)))[0]
    return (hit if hit is not None else Vector((x, 0.18 * side, zz))) + Vector((0, side * out, 0))


# bib: a wide front panel up to the breastbone, and two straps that cross behind
torso.add(box((0.33, 0.06, 0.22), (0, -0.19, 1.005), bevel=0.025, color=BIB))
torso.add(box((0.16, 0.03, 0.1), (0, -0.232, 0.985), bevel=0.012, color=BIB_D), ao=0.3)
for k in (-1, 1):
    torso.add(tube([(k * 0.13, -0.225, 1.1), (k * 0.19, -0.19, 1.19), (k * 0.19, 0.04, 1.235), on(k * 0.13, 1.14, 1),
                    on(-k * 0.02, 1.02, 1), on(-k * 0.13, 0.92, 1)], [(0.045, 0.018)] * 6, seg=7, color=BIB), ao=0.4)
    torso.add(blob((0.033, 0.02, 0.033), (k * 0.13, -0.235, 1.09), seg=8, rings=5, color=PAL["tin_gold"]), ao=0.0)
# patches, stitched on with more love than skill
for x, zz, side, w, h, turn, col in ((-0.14, 0.87, -1, 0.14, 0.11, 14, PATCH), (0.15, 1.02, 1, 0.13, 0.13, -20, PATCH)):
    p = on(x, zz, side, 0.008)
    torso.add(box((w, 0.035, h), (0, 0, 0), bevel=0.012, segments=1, color=col).rot("Y", turn).move(p), ao=0.2)
    for dx in (-0.5, 0.5):
        torso.add(box((0.016, 0.04, 0.05), (0, 0, 0), bevel=0, color=STITCH).rot("Y", turn + 30).move(p + Vector((dx * w, 0, 0))),
                  ao=0.0)
torso.add(tube([(0, 0.0, 1.13), (0, -0.02, 1.24)], [0.12, 0.11], seg=12, color=SKIN))

# ------------------------------------------------ pelvis, belt, the tape, short thick legs
pelvis = z["pelvis"]
pelvis.add(lathe([(0.16, 0.62), (0.265, 0.69), (0.285, 0.78), (0.27, 0.87), (0.2, 0.925)], seg=22, sy=0.7, color=BIB))
pelvis.add(lathe([(0.272, 0.80), (0.294, 0.81), (0.294, 0.855), (0.272, 0.865)], seg=24, sy=0.71, color=PAL["brown"]))
roll_at = Vector((0.23, -0.19, 0.75))
pelvis.add(torus(0.085, 0.042, roll_at, axis="Y", seg=18, sides=8, color=TAPE).set(mat="leather"))
pelvis.add(torus(0.045, 0.012, roll_at + Vector((0, -0.02, 0)), axis="Y", seg=12, sides=5, color=PAL["ink"]))
pelvis.add(box((0.06, 0.012, 0.1), roll_at + Vector((0.075, -0.035, -0.07)), bevel=0, color=TAPE), ao=0.0)
for s, k in SIDES:
    j = z.j[s]
    hip, knee, ankle = j["hip"], j["knee"], j["ankle"]
    z["thigh_" + s].add(tube([hip, knee], [0.135, 0.12], seg=14, color=BIB))
    shin = z["shin_" + s]
    cuff = knee.lerp(ankle, 0.75)
    shin.add(tube([knee, cuff], [0.12, 0.128], seg=14, color=BIB, round_ends=(True, False)))
    shin.add(torus(0.115, 0.032, cuff, seg=16, sides=7, color=BIB_D))
    shin.add(tube([cuff, ankle], [0.07, 0.07], seg=10, color=SKIN))
    if s == "r":
        z["thigh_r"].add(box((0.13, 0.04, 0.11), (0, 0, 0), bevel=0.012, segments=1, color=PATCH).rot("Y", -12)
                         .move(knee + Vector((0, -0.125, 0.05))), ao=0.2)
    x = ankle.x + k * 0.015
    foot = z["foot_" + s]
    foot.add(blob((0.135, 0.19, 0.095), (x, -0.06, 0.105), e_lat=0.8, e_lon=0.85, seg=16, rings=9, color=BOOT))
    foot.add(blob((0.148, 0.205, 0.035), (x, -0.06, 0.035), e_lat=0.45, e_lon=0.82, seg=18, rings=5, color=TAPE))
    foot.add(sphere(0.085, ankle, seg=10, rings=7, color=BOOT))

# ------------------------------------------------ arms: rolled sleeves, great forearms, hands like shovels
for s, k in SIDES:
    j = z.j[s]
    sh, el, wr = j["shoulder"], j["elbow"], j["wrist"]
    ua, fa = z["upper_arm_" + s], z["forearm_" + s]
    ua.add(tube([sh, sh.lerp(el, 0.5), el], [0.135, 0.12, 0.1], seg=14, color=SHIRT))
    ua.add(sphere(0.14, sh, seg=16, rings=10, color=SHIRT))
    ua.add(torus(0.108, 0.035, sh.lerp(el, 0.8), seg=16, sides=7, color=SHIRT))
    fa.add(sphere(0.1, el, seg=12, rings=8, color=SKIN))
    fa.add(tube([el, el.lerp(wr, 0.5), wr], [0.1, 0.125, 0.092], seg=14, color=SKIN))
    fa.add(torus(0.095, 0.022, wr + Vector((0, 0, 0.035)), seg=16, sides=6, color=PAL["brick"]))
    z.hand(s, SKIN, scale=1.72, splay=1.3)

# ------------------------------------------------ three heads, every one of them delighted
LIFT = -0.08
R = (0.29, 0.26, 0.25)
FACE = dict(radii=R, lift=LIFT, chin=-0.1, pupil=0.4, lids=(0.5, 0.5), lid_tilt=-9, brows=(1.632, 1.605, 0.014), brow_colour="ash",
            nose=(0.042, 1.45), grin=(0.185, 1.318, 0.095, 0.058),
            teeth=((-0.092, 0.046, 0.034), (-0.045, 0.047, 0.044), (0.002, 0.048, 0.046), (0.05, 0.047, 0.044), (0.097, 0.046, 0.034)),
            jaw=(1.37, 1.245, (0.2, 0.17, 0.078)))
HAIR_AT = (0.0, -0.03, 1.458 + LIFT)


def hairline(back, front):
    """The height the hair stops at: high over the face, low behind."""
    return lambda x, y: LIFT + (front if y < -0.1 else back + (front - back) * max(-y, 0.0) / 0.1)


def cheeks(f):
    for k in (-1, 1):
        f.add(blob((0.05, 0.02, 0.035), f.surf(k * 0.19, 1.415 + LIFT, 0.002), seg=8, rings=5, color=mix(SKIN, PAL["brick"], 0.6)),
              ao=0.0)


# a round bun on top and a ribbon that nobody has the heart to mention
f = head_kit(z, 0, SKIN, "olive_dark", detail=0.52, tilt=-18, **FACE)
f.add(shell(f, PAL["brown"], hairline(1.42, 1.66), grow=1.07, radii=R, centre=HAIR_AT), ao=0.4)
f.add(sphere(0.12, (0.0, 0.06, 1.75 + LIFT), seg=14, rings=9, color=PAL["brown"]), ao=0.4)
for k in (-1, 1):
    f.add(blob((0.085, 0.045, 0.05), (k * 0.085, -0.055, 1.73 + LIFT), seg=10, rings=6, color=PAL["brick"]), ao=0.2)
    f.add(blob((0.07, 0.11, 0.13), (k * 0.28, 0.02, 1.44 + LIFT), seg=10, rings=7, color=PAL["brown"]), ao=0.4)
cheeks(f)
# a knitted hat with a great bobble
f = head_kit(z, 1, SKIN, "olive_dark", detail=0.38, tilt=-18, roll=4, **FACE)
f.add(shell(f, BIB, hairline(1.5, 1.645), grow=1.1, radii=R, centre=HAIR_AT), ao=0.4)
f.add(torus(0.262, 0.038, (0, -0.02, 1.645 + LIFT), sy=0.92, seg=20, sides=6, color=SHIRT), ao=0.3)
f.add(sphere(0.11, (0.0, 0.02, 1.775 + LIFT), seg=14, rings=9, color=SHIRT), ao=0.3)
cheeks(f)
# a mop of curls
f = head_kit(z, 2, SKIN, "olive_dark", detail=0.36, tilt=-18, roll=-4, **FACE)
for x, y, zz, r in ((0.0, -0.12, 1.69, 0.11), (0.15, -0.07, 1.67, 0.11), (-0.15, -0.07, 1.67, 0.11),
                    (0.09, 0.08, 1.7, 0.125), (-0.09, 0.08, 1.7, 0.125), (0.23, 0.07, 1.57, 0.11),
                    (-0.23, 0.07, 1.57, 0.11), (0.0, 0.19, 1.6, 0.13), (0.15, 0.17, 1.47, 0.1), (-0.15, 0.17, 1.47, 0.1)):
    f.add(sphere(r, (x, y, zz + LIFT), seg=14, rings=9, color=PAL["ginger"]), ao=0.55)

cheeks(f)

# ------------------------------------------------ cut faces
z.caps(waist_r=(0.27, 0.19), waist_lo=0.79, waist_hi=0.93, shoulder_r=0.115, arm_ball=0.14, shoulder_in=0.08,
       wrist_r=0.092, finger_r=0.078, finger_wide=1.4)
z.finish("zombie_hugger", slots=(("bib", "bib_dark"), ("oat",), ("moss_dull",)))
