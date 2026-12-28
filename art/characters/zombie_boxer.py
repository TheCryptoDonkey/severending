"""Boxer: head-sized gloves, broken nose, heavy brow, tiny confident eyes, high boots."""
import math
import sys
from pathlib import Path

from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from zombie import PAL, SIDES, Zombie, crown, head_kit, shell, blob, box, mix, prism, shade, sphere, tube  # noqa: E402
import common  # noqa: E402
from common import lathe, torus  # noqa: E402

SKIN = PAL["olive"]
RED, RED_D = PAL["ox"], PAL["ox_dark"]
SHORTS, BAND = PAL["mustard"], PAL["dusk_blue"]
BOOT, LACE = PAL["boot_dull"], PAL["cord"]

z = Zombie(shoulder=(0.335, 1.12), elbow=(0.405, 0.90), wrist=(0.43, 0.70), knuckle=(0.445, 0.52),
           hip=(0.14, 0.73), knee=(0.165, 0.45), ankle=(0.18, 0.17), neck=1.17,
           skin="olive")
common.DETAIL = 0.535  # the gloves are big smooth shapes; spend less on the small ones

# ------------------------------------------------ torso: a barrel chest
torso = z["torso"]
torso.add(lathe([(0.19, 0.80), (0.198, 0.86), (0.19, 0.91), (0.235, 1.00), (0.305, 1.09), (0.30, 1.15),
                 (0.20, 1.215), (0.09, 1.24)], seg=21, sy=0.72, color=SKIN))
for k in (-1, 1):
    torso.add(blob((0.14, 0.075, 0.098), (k * 0.12, -0.165, 1.085), e_lat=0.8, e_lon=0.8, seg=13, rings=8,
                   color=SKIN), ao=0.7)
    for zz in (0.975, 0.905):
        torso.add(blob((0.055, 0.035, 0.03), (k * 0.057, -0.145, zz), seg=10, rings=6, color=SKIN))
torso.add(tube([(0, 0.01, 1.16), (0, -0.015, 1.27)], [0.11, 0.1], seg=12, color=SKIN))
# a gym towel slung round the neck: cream with red bands, reads from above
towel = [(-0.135, -0.262, 0.945), (-0.14, -0.262, 1.09), (-0.15, -0.185, 1.20), (-0.13, 0.04, 1.255),
         (0.0, 0.13, 1.26), (0.13, 0.04, 1.255), (0.15, -0.185, 1.20), (0.14, -0.262, 1.09),
         (0.13, -0.262, 0.975)]
torso.add(tube(towel, [(0.064, 0.022)] * len(towel), seg=8, color=LACE), ao=0.3)
for p in (towel[0], towel[-1]):
    for dz in (0.028, 0.07):
        torso.add(box((0.136, 0.054, 0.022), Vector(p) + Vector((0, 0, dz)), bevel=0.006, segments=1, color=RED),
                  ao=0.15)

# ------------------------------------------------ shorts
pelvis = z["pelvis"]
pelvis.add(lathe([(0.14, 0.64), (0.20, 0.70), (0.212, 0.80), (0.212, 0.87), (0.16, 0.925)], seg=20, sy=0.77,
                 color=SHORTS))
pelvis.add(lathe([(0.212, 0.815), (0.226, 0.825), (0.226, 0.895), (0.208, 0.91)], seg=22, sy=0.78, color=BAND))
pelvis.add(prism([(-0.075, -0.038), (0.075, -0.038), (0.09, 0.012), (0, 0.055), (-0.09, 0.012)], 0.035,
                 (0, -0.178, 0.855), bevel=0.01, color=PAL["tin_gold"]).set(ao=0.2))
pelvis.add(sphere(0.022, (0, -0.202, 0.858), seg=8, rings=5, color=RED))
for s, k in SIDES:
    j = z.j[s]
    hip, knee, ankle = j["hip"], j["knee"], j["ankle"]
    thigh = z["thigh_" + s]
    hem = hip.lerp(knee, 0.72)
    thigh.add(tube([hip, hem], [0.11, 0.128], seg=14, color=SHORTS, round_ends=(True, False)))
    thigh.add(torus(0.118, 0.017, hem, seg=18, sides=6, color=BAND))
    thigh.add(tube([hip + Vector((k * 0.104, 0, -0.03)), hem + Vector((k * 0.12, 0, 0.01))],
                   [(0.018, 0.038), (0.018, 0.045)], seg=8, color=BAND))
    thigh.add(tube([hip, knee], [0.082, 0.072], seg=12, color=SKIN))
    shin = z["shin_" + s]
    top = knee.lerp(ankle, 0.22)
    shin.add(tube([knee, top], [0.074, 0.07], seg=12, color=SKIN))
    shin.add(tube([top, ankle + Vector((0, 0, -0.03))], [0.092, 0.078], seg=14, color=BOOT,
                  round_ends=(False, True)))
    shin.add(torus(0.088, 0.022, top, seg=18, sides=8, color=LACE))
    for i in range(3):
        zz = top.z - 0.055 - i * 0.052
        x, yy = top.x + (ankle.x - top.x) * (i + 1) / 5, -0.09 + i * 0.004
        for a in (-1, 1):
            shin.add(box((0.094, 0.016, 0.017), (0, 0, 0), bevel=0, color=LACE).rot("Y", 27 * a).move((x, yy, zz)))
    foot = z["foot_" + s]
    x = ankle.x + k * 0.008
    foot.add(blob((0.112, 0.195, 0.088), (x, -0.065, 0.11), e_lat=0.8, e_lon=0.85, seg=18, rings=10, color=BOOT))
    foot.add(blob((0.122, 0.208, 0.032), (x, -0.065, 0.032), e_lat=0.45, e_lon=0.82, seg=20, rings=6,
                  color=LACE))
    foot.add(blob((0.086, 0.075, 0.052), (x, -0.205, 0.108), seg=12, rings=8, color=RED))
    foot.add(sphere(0.082, ankle, seg=12, rings=8, color=BOOT))

# ------------------------------------------------ arms and THE GLOVES
for s, k in SIDES:
    j = z.j[s]
    sh, el, wr, kn = j["shoulder"], j["elbow"], j["wrist"], j["knuckle"]
    ua = z["upper_arm_" + s]
    ua.add(tube([sh, sh.lerp(el, 0.45), el], [0.105, 0.098, 0.064], seg=12, color=SKIN))
    ua.add(sphere(0.122, sh, seg=16, rings=10, color=SKIN))
    ua.add(torus(0.094, 0.02, sh.lerp(el, 0.56), seg=16, sides=6, color=RED))
    fa = z["forearm_" + s]
    fa.add(sphere(0.066, el, seg=10, rings=7, color=SKIN))
    fa.add(tube([el, el.lerp(wr, 0.45), wr], [0.066, 0.09, 0.07], seg=12, color=SKIN))

    centre = kn + Vector((0, -0.012, 0))
    radii = (0.178, 0.205, 0.185)

    def half(upper):
        """Half a superellipsoid as a lathe: no wasted triangles on the joining face."""
        prof = []
        for i in range(6):
            a = math.radians((0, 20, 40, 58, 74, 86)[i])
            prof.append((math.cos(a) ** 0.86, math.sin(a) ** 0.86 * radii[2]))
        if not upper:
            # a slightly inset plug reaches up into the palm so a bent glove shows no gap
            prof = [(r, -zz) for r, zz in prof[::-1]] + [(0.93, 0.055)]
        return lathe(prof, centre, seg=20, sx=radii[0], sy=radii[1], color=RED).set(sharp=55)

    palm, fingers = z["palm_" + s], z["fingers_" + s]
    palm.add(half(True), ao=0.6)
    palm.add(torus(0.085, 0.032, wr + Vector((0, 0, -0.012)), seg=18, sides=8, color=LACE))
    palm.add(tube([wr + Vector((0, 0, -0.008)), wr + Vector((0, 0, 0.03))], [0.084, 0.08], seg=14, color=LACE))
    # thumb, front and inner
    a = centre + Vector((-k * 0.10, -0.12, 0.085))
    palm.add(tube([a, a + Vector((-k * 0.025, -0.065, -0.045)), a + Vector((0, -0.075, -0.13))],
                  [0.07, 0.072, 0.058], seg=10, color=RED))
    fingers.add(half(False), ao=0.6)
    fingers.add(torus(0.155, 0.022, centre + Vector((0, 0, -0.07)), sy=1.15, seg=26, sides=6, color=LACE))
    fingers.add(blob((0.11, 0.135, 0.04), centre + Vector((k * 0.01, -0.01, -0.165)), seg=14, rings=8,
                     color=PAL["ox_light"]), ao=0.3)
    # painted star on the outer face
    palm.add(prism([(x, y) for x, y in __import__("common").star_outline(5, 0.068, 0.03)], 0.016,
                   centre + Vector((k * 0.174, -0.015, 0.068)), plane="YZ", bevel=0.003, color=PAL["tin_gold"]).set(
        ao=0.0))

# ------------------------------------------------ head: wide jaw, flat top
skull = blob((0.285, 0.258, 0.255), (0, -0.02, 1.462), e_lat=0.8, e_lon=0.84, seg=24, rings=15, color=SKIN)
skull.deform(lambda v: Vector((v.x * (0.93 + 0.14 * min(max((1.55 - v.z) / 0.3, 0.0), 1.0)), v.y, v.z)))
f = z.head(skull, tilt=-17)

for s, k in SIDES:
    socket = f.surf(k * 0.085, 1.495, -0.018)
    f.add(blob((0.074, 0.03, 0.062), f.surf(k * 0.085, 1.495, -0.012), seg=14, rings=8, color=PAL["olive_dark"]),
          ao=0.2)
    f.eye(s, f.surf(k * 0.085, 1.49, -0.006), 0.048, SKIN, pupil=0.42, look=(-k * 0.08, -0.05), lid=0.4,
          lid_tilt=k * 10)
# the brow: one great ledge
brow = [f.surf(x, zz, out) for x, zz, out in ((-0.205, 1.585, 0.02), (-0.1, 1.583, 0.04), (0.0, 1.556, 0.045),
                                              (0.1, 1.583, 0.04), (0.205, 1.585, 0.02))]
f.add(tube(brow, [0.035, 0.05, 0.044, 0.05, 0.035], seg=10, color=mix(SKIN, PAL["olive_dark"], 0.55)), ao=0.2)
for k in (-1, 1):
    pts = [f.surf(k * x, zz, 0.085) for x, zz in ((0.04, 1.59), (0.11, 1.617), (0.185, 1.61))]
    f.add(tube(pts, [0.019, 0.026, 0.015], seg=8, color=PAL["ink"]), ao=0.0)

# broken nose: two bends, with a sticking plaster
n0, n1, n2 = f.surf(0.0, 1.515, 0.02), f.surf(0.042, 1.455, 0.062), f.surf(-0.008, 1.40, 0.06)
f.add(tube([n0, n1, n2], [0.032, 0.044, 0.056], seg=10, color=mix(SKIN, PAL["ox_light"], 0.35)), ao=0.3)
plaster = box((0.105, 0.028, 0.038), (0, 0, 0), bevel=0.012, color=LACE).rot("Y", 30).move(n1 + Vector((0, -0.038, 0.008)))
f.add(plaster, ao=0.1)

f.grin(0.15, 1.328, 0.035, 0.038, skew=0.028, teeth_top=((-0.055, 0.042, 0.036), (0.05, 0.042, 0.04)))
f.jaw(1.37, 1.25, (0.205, 0.175, 0.085), SKIN, teeth=((-0.11, 0.045, 0.06), (0.11, 0.045, 0.06)))
# one gold tooth
f.add(box((0.038, 0.034, 0.038), (0.035, -0.268, 1.32), bevel=0.01, color=PAL["tin_gold"]), node=z["jaw"], ao=0.0)
f.ears(1.46, 0.305, SKIN, PAL["olive_lip"], size=(0.052, 0.07, 0.075), angles=(10, -20))


def on_head(x, y):
    hit = f.tree.ray_cast(Vector((x, y, 3)), Vector((0, 0, -1)))[0]
    return hit if hit is not None else Vector((x, y, 1.7))


# a short, proud mohawk
for i, y in enumerate((-0.14, -0.07, 0.01, 0.09, 0.16)):
    base = on_head(0, y)
    h = 0.085 - abs(i - 1.5) * 0.012
    f.add(tube([base + Vector((0, 0, -0.03)), base + Vector((0, 0.012, h * 0.55)), base + Vector((0, 0.035, h))],
               [(0.052, 0.05), (0.04, 0.042), (0.012, 0.012)], seg=9, color=PAL["ink"]), ao=0.3)
# stitched eyebrow plaster on the crown
p = on_head(0.15, -0.05)
for a in (45, -45):
    f.add(box((0.11, 0.032, 0.02), (0, 0, 0), bevel=0.008, color=LACE).rot("Z", a).rot("Y", 30)
          .move(p + Vector((0, 0, 0.004))), ao=0.0)

# ------------------------------------------------ the other two heads
# a padded head guard
f = head_kit(z, 1, SKIN, "olive_dark", radii=(0.272, 0.252, 0.255), e=(0.82, 0.86), chin=-0.08, tilt=-17,
             eyes=(0.085, 1.49, 0.05), lids=(0.4, 0.3), lid_tilt=10, pupil=0.42, brows=(1.55, 1.575, 0.03),
             nose=(0.055, 1.43), grin=(0.14, 1.322, 0.02, 0.038), jaw=(1.37, 1.25, (0.2, 0.172, 0.085)),
             ears=(1.46, (0.03, 0.04, 0.05)))
f.add(shell(f, RED, lambda x, y: 1.585 - 0.5 * max(y + 0.04, 0.0), grow=1.09, radii=(0.272, 0.252, 0.255)), ao=0.4)
f.add(tube([(0, -0.235, 1.665), (0, -0.14, 1.735), (0, 0.02, 1.77), (0, 0.17, 1.72), (0, 0.255, 1.6)],
           [(0.05, 0.022)] * 5, seg=7, color=SHORTS), ao=0.2)
for k in (-1, 1):
    f.add(blob((0.07, 0.1, 0.13), (k * 0.29, -0.02, 1.47), e_lat=0.7, e_lon=0.7, seg=12, rings=8, color=RED), ao=0.4)
    f.add(torus(0.045, 0.016, (k * 0.362, -0.02, 1.47), axis="X", seg=10, sides=4, color=BAND), ao=0.0)
# shaved, one black eye, a top knot and side whiskers
f = head_kit(z, 2, SKIN, "olive_dark", radii=(0.295, 0.262, 0.25), e=(0.78, 0.82), chin=-0.14, tilt=-18, roll=-4,
             eyes=(0.09, 1.49, 0.052), lids=(0.45, 0.1), lid_tilt=-8, pupil=0.4, brows=(1.565, 1.56, 0.034),
             nose=(0.06, 1.425), grin=(0.15, 1.325, -0.01, 0.036), jaw=(1.37, 1.25, (0.21, 0.178, 0.088)),
             ears=(1.46, (0.055, 0.075, 0.08)))
f.add(blob((0.085, 0.02, 0.07), f.surf(-0.09, 1.49, -0.004), seg=12, rings=6, color=mix(SKIN, BAND, 0.7)), ao=0.0)
p = crown(f, 0.0, 0.05)
f.add(torus(0.05, 0.022, p + Vector((0, 0, 0.012)), seg=12, sides=5, color=BAND), ao=0.0)
f.add(blob((0.085, 0.09, 0.08), p + Vector((0, 0.01, 0.085)), seg=12, rings=8, color=PAL["ink"]), ao=0.4)
for k in (-1, 1):
    f.add(tube([(k * 0.29, -0.06, 1.53), (k * 0.29, -0.09, 1.42), (k * 0.23, -0.17, 1.34)], [0.04, 0.05, 0.02], seg=8,
               end_rings=1, color=PAL["ink"]), ao=0.3)

# ------------------------------------------------ cut faces
z.caps(waist_r=(0.2, 0.148), waist_lo=0.79, waist_hi=0.93, shoulder_r=0.11, arm_ball=0.122, shoulder_in=0.075,
       wrist_r=0.088, wrist_gap=0.05, finger_r=0.16, finger_top=0.07)
z.finish("zombie_boxer", slots=(("ox", "ox_dark", "ox_light"), ("mustard",), ("dusk_blue",)))
