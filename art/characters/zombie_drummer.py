"""Drummer: as round as its drum, which it has not put down since the fair. A knotted headband, a short
festival coat and a stick in each hand.

The drum is part of the torso, so the upper half keeps it; the sticks are part of the fingers, so they stay
with the hands. The pale skin and red rim face the sky."""
import math
import sys
from pathlib import Path

from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from zombie import PAL, SIDES, Zombie, blob, box, crown, head_kit, mix, round_the_head, sphere, tube  # noqa: E402
import common  # noqa: E402
from common import lathe, torus  # noqa: E402

SKIN = PAL["sage"]
COAT, COAT_D = PAL["happi"], PAL["happi_dark"]
TRS, BAND = PAL["slate"], PAL["drum_cloth"]
HIDE, RIM, WOOD = PAL["drum_skin"], PAL["drum_rim"], PAL["drum_wood"]

z = Zombie(shoulder=(0.33, 1.09), elbow=(0.43, 0.90), wrist=(0.465, 0.70), knuckle=(0.475, 0.59),
           hip=(0.14, 0.73), knee=(0.16, 0.44), ankle=(0.175, 0.16), skin="sage")
common.DETAIL = 0.52

# ------------------------------------------------ torso: a ball in a coat
torso = z["torso"]
coat = lathe([(0.21, 0.79), (0.3, 0.85), (0.34, 0.94), (0.335, 1.02), (0.285, 1.11), (0.18, 1.18), (0.08, 1.215)],
             seg=24, sy=0.9, color=COAT)
torso.add(coat.set(mat="cloth"))
torso.add(torus(0.3, 0.03, (0, 0, 0.85), sy=0.9, seg=26, sides=6, color=BAND))
torso.add(tube([(0, 0, 1.15), (0, -0.015, 1.27)], [0.1, 0.09], seg=12, color=SKIN))
# a round crest on the back, which is what the camera sees of a drummer walking away
torso.add(blob((0.12, 0.035, 0.12), (0, 0.29, 1.02), seg=16, rings=8, color=BAND), ao=0.2)
torso.add(blob((0.06, 0.02, 0.06), (0, 0.325, 1.02), seg=12, rings=6, color=COAT_D), ao=0.0)

# ------------------------------------------------ THE DRUM
AT, TIP, R = Vector((0.0, -0.44, 0.935)), 27, 0.305


def drum(geo, **kw):
    """Built round +Z at the origin, then tipped forwards and hung in front."""
    torso.add(geo.rot("X", TIP).move(AT).set(**kw))


drum(lathe([(R * 0.88, -0.12), (R, -0.06), (R * 1.04, 0.0), (R, 0.06), (R * 0.9, 0.11)], seg=26, color=WOOD), mat="wood")
drum(lathe([(R * 0.9, 0.105), (R * 0.9, 0.125), (R * 0.4, 0.132)], seg=26, color=HIDE), mat="paper", ao=0.15, grad=False)
drum(lathe([(R * 0.3, 0.128), (R * 0.3, 0.138), (R * 0.15, 0.14)], seg=14, color=RIM), mat="lacquer", ao=0.0, grad=False)
drum(torus(R * 0.93, 0.038, (0, 0, 0.115), seg=28, sides=7, color=RIM), mat="lacquer", grad=False)
drum(torus(R * 0.92, 0.026, (0, 0, -0.105), seg=22, sides=6, color=RIM), mat="lacquer")
for i in range(10):  # tacks round the skin
    a = 2 * math.pi * (i + 0.5) / 10
    drum(sphere(0.022, (R * 1.01 * math.cos(a), R * 1.01 * math.sin(a), 0.075), seg=7, rings=5, color=PAL["tin_gold"]), ao=0.0)
# the straps over its shoulders and round its back
for k in (-1, 1):
    torso.add(tube([(k * 0.24, -0.34, 1.04), (k * 0.2, -0.19, 1.17), (k * 0.17, 0.03, 1.21), (k * 0.16, 0.22, 1.1),
                    (-k * 0.02, 0.3, 0.96)], [(0.032, 0.018)] * 5, seg=7, color=BAND), ao=0.3)

# ------------------------------------------------ hips and legs
pelvis = z["pelvis"]
pelvis.add(lathe([(0.13, 0.63), (0.22, 0.70), (0.25, 0.79), (0.235, 0.88), (0.17, 0.925)], seg=20, sy=0.84, color=TRS))
pelvis.add(lathe([(0.245, 0.83), (0.262, 0.84), (0.262, 0.885), (0.24, 0.895)], seg=22, sy=0.85, color=BAND))
for s, k in SIDES:
    j = z.j[s]
    hip, knee, ankle = j["hip"], j["knee"], j["ankle"]
    z["thigh_" + s].add(tube([hip, knee], [0.11, 0.094], seg=12, color=TRS))
    shin = z["shin_" + s]
    cuff = knee.lerp(ankle, 0.5)
    shin.add(tube([knee, cuff], [0.094, 0.1], seg=12, color=TRS, round_ends=(True, False)))
    shin.add(tube([cuff, ankle], [0.066, 0.062], seg=10, color=PAL["ink"]))
    x = ankle.x + k * 0.008
    foot = z["foot_" + s]
    foot.add(blob((0.1, 0.165, 0.08), (x, -0.055, 0.1), e_lat=0.8, e_lon=0.85, seg=14, rings=8, color=PAL["ink"]))
    foot.add(blob((0.112, 0.18, 0.033), (x, -0.055, 0.033), e_lat=0.45, e_lon=0.82, seg=16, rings=5, color=PAL["straw"]))
    foot.add(sphere(0.07, ankle, seg=10, rings=6, color=PAL["ink"]))

# ------------------------------------------------ arms, and a stick in each hand
for s, k in SIDES:
    j = z.j[s]
    el, wr, kn = j["elbow"], j["wrist"], j["knuckle"]
    z.sleeve(s, COAT, r=(0.115, 0.095, 0.11), upto=0.5, end=0.115, seg=16)
    fa = z["forearm_" + s]
    fa.add(torus(0.105, 0.022, el.lerp(wr, 0.5), seg=16, sides=6, color=BAND))
    fa.add(tube([el.lerp(wr, 0.3), el.lerp(wr, 0.6), wr], [0.072, 0.078, 0.062], seg=12, color=SKIN))
    z.hand(s, SKIN, scale=1.04)
    grip = kn + Vector((0, 0, -0.035))
    way = Vector((k * 0.5, -0.8, 0.12)).normalized()
    fingers = z["fingers_" + s]
    fingers.add(tube([grip - way * 0.09, grip + way * 0.4], [0.03, 0.038], seg=8, end_rings=1, color=PAL["cord"]).set(mat="wood"))
    fingers.add(sphere(0.066, grip + way * 0.42, seg=10, rings=7, color=RIM).set(mat="cloth"))

# ------------------------------------------------ three heads, one headband
FACE = dict(pupil=0.32, lids=(0.35, 0.35), lid_tilt=-6, brows=(1.59, 1.605, 0.022), nose=(0.055, 1.425),
            grin=(0.135, 1.325, 0.035, 0.055), jaw=(1.36, 1.245, (0.19, 0.165, 0.08)))


def headband(f, zz=1.625, knot_at=13):
    pts = round_the_head(f, zz, out=0.012, dip=0.03)
    f.add(tube(pts, [(0.026, 0.042)] * len(pts), seg=6, color=BAND), ao=0.25)
    knot = pts[knot_at] + Vector((0.0, -0.015, 0.02))
    f.add(sphere(0.055, knot, seg=10, rings=7, color=BAND), ao=0.2)
    out = Vector((knot.x, knot.y + 0.03, 0)).normalized()
    for turn in (-0.8, 0.5):
        side = Vector((-out.y, out.x, 0)) * turn
        f.add(tube([knot, knot + out * 0.08 + side * 0.08 + Vector((0, 0, 0.09)),
                    knot + out * 0.14 + side * 0.16 + Vector((0, 0, 0.12))], [(0.02, 0.022), (0.02, 0.044), (0.006, 0.012)],
                   seg=6, end_rings=1, color=BAND), ao=0.2)


# cropped hair, the knot over one ear
R0 = (0.29, 0.26, 0.262)
f = head_kit(z, 0, SKIN, "sage_dark", detail=0.52, radii=R0, chin=-0.14, tilt=-16, **FACE)
for x, y, zz, r in ((-0.11, -0.1, 1.685, 0.07), (0.01, -0.12, 1.7, 0.075), (0.13, -0.09, 1.68, 0.07), (-0.16, 0.04, 1.67, 0.085),
                    (0.0, 0.02, 1.715, 0.095), (0.16, 0.04, 1.67, 0.085), (-0.09, 0.15, 1.65, 0.085), (0.09, 0.15, 1.65, 0.085),
                    (0.0, 0.22, 1.56, 0.09)):
    f.add(blob((r, r, r * 0.8), (x, y, zz), seg=10, rings=7, color=PAL["brown"]), ao=0.5)
headband(f, knot_at=10)
# bald as a drum skin, a little top knot, a grey chin tuft
R1 = (0.272, 0.255, 0.275)
f = head_kit(z, 1, SKIN, "sage_dark", detail=0.36, radii=R1, chin=-0.06, tilt=-18, roll=4, **FACE)
p = crown(f, 0.0, 0.03)
f.add(blob((0.07, 0.075, 0.085), p + Vector((0, 0.01, 0.055)), seg=12, rings=8, color=PAL["ink"]), ao=0.4)
f.add(tube([(0, -0.235, 1.23), (0, -0.27, 1.15), (0.01, -0.24, 1.08)], [0.05, 0.04, 0.006], seg=8, end_rings=1,
           color=PAL["ash"]), ao=0.2)
headband(f, zz=1.64, knot_at=4)
# a thicket of hair, knot at the back
R2 = (0.285, 0.258, 0.255)
f = head_kit(z, 2, SKIN, "sage_dark", detail=0.34, radii=R2, chin=-0.1, tilt=-15, roll=-4, **FACE)
for x, y, zz, r in ((0.0, -0.05, 1.715, 0.11), (0.14, 0.02, 1.7, 0.115), (-0.14, 0.02, 1.7, 0.115), (0.0, 0.14, 1.69, 0.13),
                    (0.27, 0.05, 1.53, 0.1), (-0.27, 0.05, 1.53, 0.1), (0.0, 0.22, 1.54, 0.13)):
    f.add(sphere(r, (x, y, zz), seg=12, rings=8, color=PAL["ginger"]), ao=0.55)
headband(f, zz=1.6, knot_at=12)

# ------------------------------------------------ cut faces
z.caps(waist_r=(0.27, 0.245), waist_lo=0.79, waist_hi=0.93, shoulder_r=0.095, arm_ball=0.11, shoulder_in=0.06,
       wrist_r=0.072, finger_r=0.062, finger_wide=1.4)
z.finish("zombie_drummer", slots=(("happi", "happi_dark"), ("slate",), ("drum_cloth",)))
