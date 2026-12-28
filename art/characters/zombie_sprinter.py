"""Sprinter: striped tracksuit, headband, thick-soled trainers, race number, manic eyes."""
import math
import sys
from pathlib import Path

from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from zombie import PAL, SIDES, Zombie, head_kit, round_the_head, shell, blob, box, mix, prism, shade, sphere, tube  # noqa: E402
from common import lathe, torus  # noqa: E402

SKIN = PAL["teal"]
TRK, TRK_D = PAL["track_dull"], PAL["track_dull_dark"]
WHITE, HOT = PAL["chalk"], PAL["straw"]
NUM = PAL["dusk_blue"]

z = Zombie(shoulder=(0.26, 1.13), elbow=(0.345, 0.905), wrist=(0.345, 0.68), knuckle=(0.35, 0.57),
           hip=(0.12, 0.75), knee=(0.135, 0.45), ankle=(0.145, 0.17), skin="teal")

# ------------------------------------------------ torso
torso = z["torso"]
jacket = lathe([(0.17, 0.80), (0.178, 0.845), (0.158, 0.91), (0.178, 1.00), (0.218, 1.085), (0.215, 1.14),
                (0.14, 1.19), (0.07, 1.21)], seg=22, sy=0.76, color=TRK)
jacket.paint(lambda c, n: HOT if c.z > 1.115 else (WHITE if abs(n.x) > 0.93 else None))
torso.add(jacket)
torso.add(torus(0.172, 0.02, (0, 0, 0.815), sy=0.77, seg=24, sides=6, color=TRK_D))
torso.add(torus(0.082, 0.03, (0, -0.005, 1.205), seg=18, sides=6, color=WHITE))
torso.add(tube([(0, 0, 1.16), (0, -0.015, 1.27)], [0.072, 0.068], seg=10, color=SKIN))


def seven(sign, y):
    """Race number plate (sign -1 front, +1 back) with a geometric 7 and two pins."""
    plate = prism([(-0.105, -0.085), (0.105, -0.085), (0.105, 0.085), (-0.105, 0.085)], 0.03, (0, y, 1.005),
                  bevel=0.012, color=WHITE).set(ao=0.2, grad=False)
    digit = [(-0.052, 0.062), (0.058, 0.062), (0.058, 0.032), (0.004, -0.064), (-0.038, -0.064), (0.016, 0.028),
             (-0.052, 0.028)]
    if sign > 0:
        digit = [(-x, zz) for x, zz in digit]
    seven_ = prism(digit, 0.016, (0, y + sign * 0.021, 1.005), bevel=0.003, color=NUM).set(ao=0.0, grad=False)
    torso.add(plate, seven_)
    for x in (-0.086, 0.086):
        torso.add(blob((0.011, 0.008, 0.011), (x, y + sign * 0.019, 1.072), seg=6, rings=4, color=PAL["brick"]))


seven(-1, -0.166)
seven(1, 0.166)
# zip pull
torso.add(box((0.022, 0.022, 0.05), (0, -0.15, 1.125), bevel=0.008, color=HOT))

# ------------------------------------------------ hips and legs
pelvis = z["pelvis"]
pelvis.add(lathe([(0.11, 0.66), (0.16, 0.72), (0.168, 0.80), (0.17, 0.89), (0.13, 0.925)], seg=16, sy=0.78,
                 color=TRK_D))
pelvis.add(torus(0.17, 0.018, (0, 0, 0.86), sy=0.79, seg=22, sides=6, color=WHITE))
for s, k in SIDES:
    j = z.j[s]
    hip, knee, ankle = j["hip"], j["knee"], j["ankle"]
    z["thigh_" + s].add(tube([hip, knee], [0.093, 0.075], seg=12, color=TRK_D))
    z["thigh_" + s].add(tube([hip + Vector((k * 0.086, 0, -0.02)), knee + Vector((k * 0.072, 0, 0))],
                             [(0.018, 0.04), (0.018, 0.036)], seg=8, color=WHITE))
    shin = z["shin_" + s]
    cuff = knee.lerp(ankle, 0.78)
    shin.add(tube([knee, knee.lerp(ankle, 0.4), cuff], [0.077, 0.08, 0.064], seg=12, color=TRK_D))
    shin.add(tube([knee + Vector((k * 0.072, 0, -0.01)), cuff + Vector((k * 0.058, 0, 0.01))],
                  [(0.017, 0.036), (0.016, 0.03)], seg=8, color=WHITE))
    shin.add(torus(0.06, 0.02, cuff, seg=14, sides=6, color=HOT))
    shin.add(tube([cuff, ankle], [0.046, 0.046], seg=10, color=SKIN))
    # trainers
    x = ankle.x + k * 0.012
    foot = z["foot_" + s]

    def spring(v):
        t = min(max((-v.y - 0.1) / 0.22, 0.0), 1.0)
        return Vector((v.x, v.y, v.z + 0.06 * t * t))

    foot.add(blob((0.122, 0.235, 0.048), (x, -0.085, 0.048), e_lat=0.45, e_lon=0.8, seg=17, rings=6,
                  color=PAL["crepe"]).deform(spring))
    foot.add(torus(0.114, 0.012, (x, -0.085, 0.052), sy=1.93, seg=19, sides=6, color=HOT).deform(spring))
    foot.add(blob((0.108, 0.212, 0.09), (x, -0.078, 0.125), e_lat=0.82, e_lon=0.85, seg=16, rings=9,
                  color=PAL["mauve"]).deform(spring))
    foot.add(blob((0.082, 0.07, 0.05), (x, -0.245, 0.135), seg=12, rings=8, color=WHITE).deform(spring))
    foot.add(torus(0.064, 0.026, (ankle.x, 0.005, 0.205), seg=14, sides=8, color=PAL["crepe"]))
    bolt = [(-0.1, 0.0), (0.0, 0.052), (0.0, 0.018), (0.1, 0.038), (0.0, -0.036), (0.0, -0.004)]
    foot.add(prism(bolt, 0.018, (x + k * 0.105, -0.07, 0.132), plane="YZ", bevel=0.003, color=HOT))
    for i, yy in enumerate((-0.11, -0.16)):
        foot.add(tube([(x - 0.055, yy, 0.205 - i * 0.012), (x + 0.055, yy, 0.205 - i * 0.012)], 0.013, seg=6,
                      color=WHITE))

# ------------------------------------------------ arms: elbows out
for s, k in SIDES:
    j = z.j[s]
    sh, el, wr = j["shoulder"], j["elbow"], j["wrist"]
    ua = z["upper_arm_" + s]
    ua.add(tube([sh, el], [0.082, 0.064], seg=12, color=TRK))
    ua.add(sphere(0.092, sh, seg=14, rings=9, color=HOT))
    for a, b, part in ((sh + Vector((k * 0.078, 0, -0.04)), el + Vector((k * 0.058, 0, 0.005)), ua),):
        part.add(tube([a, b], [(0.02, 0.034), (0.019, 0.03)], seg=8, color=WHITE))
    fa = z["forearm_" + s]
    fa.add(sphere(0.07, el, seg=12, rings=8, color=TRK))
    mid = el.lerp(wr, 0.55)
    fa.add(tube([el, mid], [0.066, 0.064], seg=12, color=TRK))
    fa.add(tube([el + Vector((k * 0.059, 0, 0)), mid + Vector((k * 0.055, 0, 0.01))], [(0.018, 0.03), (0.018, 0.028)],
                seg=8, color=WHITE))
    fa.add(torus(0.056, 0.019, mid, seg=14, sides=6, color=HOT))
    fa.add(tube([mid, wr], [0.048, 0.048], seg=10, color=SKIN))
    fa.add(torus(0.046, 0.022, wr + Vector((0, 0, 0.035)), seg=14, sides=6, color=PAL["brick"]))
    z.hand(s, SKIN, scale=0.98)

# ------------------------------------------------ head
skull = blob((0.268, 0.255, 0.275), (0, -0.02, 1.462), seg=24, rings=15, color=SKIN)
skull.deform(lambda v: Vector((v.x * (1.0 - 0.13 * max((1.44 - v.z) / 0.26, 0.0)), v.y, v.z)))
f = z.head(skull, tilt=-17)

f.eye("l", f.surf(0.108, 1.505, -0.028), 0.096, SKIN, pupil=0.2, look=(-0.1, 0.0), lid=0.66, lid_tilt=-10)
f.eye("r", f.surf(-0.108, 1.505, -0.028), 0.096, SKIN, pupil=0.2, look=(0.1, 0.0), lid=0.66, lid_tilt=10)
f.brow(0.035, 0.19, 1.575, 1.63, 0.022, PAL["ink"], arch=0.012, out=0.016)
f.brow(-0.19, -0.035, 1.63, 1.575, 0.022, PAL["ink"], arch=0.012, out=0.016)
tip = f.surf(0, 1.425, 0.085)
f.add(tube([f.surf(0, 1.45, -0.01), tip], [0.038, 0.022], seg=10, color=mix(SKIN, PAL["amber"], 0.3)), ao=0.3)

# clenched grin: a full row of teeth, top and bottom
f.grin(0.168, 1.33, 0.062, 0.055,
       teeth_top=((-0.11, 0.05, 0.042), (-0.056, 0.05, 0.05), (0.0, 0.052, 0.052), (0.056, 0.05, 0.05),
                  (0.11, 0.05, 0.042)))
f.jaw(1.37, 1.258, (0.145, 0.15, 0.068), SKIN,
      teeth=((-0.066, 0.044, 0.038), (-0.02, 0.044, 0.04), (0.028, 0.044, 0.04), (0.074, 0.042, 0.036)))
f.ears(1.47, 0.272, SKIN, PAL["teal_dark"], size=(0.034, 0.055, 0.105), angles=(38, -38))


def on_head(x, y):
    hit = f.tree.ray_cast(Vector((x, y, 3)), Vector((0, 0, -1)))[0]
    return hit if hit is not None else Vector((x, y, 1.72))


# headband, knot and two streaming tails
pts = []
for i in range(21):
    a = 2 * math.pi * i / 20
    d = Vector((math.cos(a), math.sin(a), 0))
    zz = 1.628 + 0.02 * d.y
    hit = f.tree.ray_cast(Vector((0, -0.02, zz)) + d * 2, -d)[0]
    pts.append(hit + d * 0.008)
f.add(tube(pts, [(0.022, 0.038)] * len(pts), seg=7, color=PAL["brick"]), ao=0.25)
knot = pts[5] + Vector((0, 0.02, 0))
f.add(sphere(0.045, knot, seg=10, rings=7, color=PAL["brick"]), ao=0.2)
for k, dz in ((1, 0.06), (-1, -0.03)):
    a = knot + Vector((k * 0.03, 0.02, 0))
    f.add(tube([a, a + Vector((k * 0.09, 0.11, dz)), a + Vector((k * 0.13, 0.23, dz * 1.3 - 0.02))],
               [(0.018, 0.026), (0.015, 0.048), (0.008, 0.04)], seg=8, color=PAL["brick"]), ao=0.2)
f.add(box((0.05, 0.02, 0.036), pts[15] + Vector((0, -0.022, 0)), bevel=0.008, color=WHITE), ao=0.0)
# swept-back flame of hair
for x, y, h, back, r in ((0.0, -0.09, 0.16, 0.26, 0.085), (0.11, 0.0, 0.12, 0.2, 0.065),
                         (-0.11, 0.0, 0.12, 0.2, 0.065), (0.02, 0.09, 0.07, 0.24, 0.07)):
    base = on_head(x, y) + Vector((0, 0, -0.025))
    f.add(tube([base, base + Vector((x * 0.25, back * 0.25, h * 0.75)), base + Vector((x * 0.6, back * 0.7, h)),
                base + Vector((x * 0.9, back * 1.15, h * 0.72))], [r, r * 0.9, r * 0.55, 0.008], seg=8,
               color=PAL["ginger"]), ao=0.3)

# ------------------------------------------------ the other two heads
# a peaked cap turned backwards, freckled with sweat
f = head_kit(z, 1, SKIN, "teal_dark", detail=0.39, radii=(0.255, 0.245, 0.27), chin=0.12, tilt=-17, eyes=(0.105, 1.5, 0.088),
             lids=(0.7, 0.55), pupil=0.22, brows=(1.6, 1.63, 0.02), grin=(0.14, 1.32, 0.03, 0.055),
             jaw=(1.37, 1.256, (0.14, 0.145, 0.066)), ears=(1.47, (0.034, 0.055, 0.1)))
f.add(shell(f, TRK, lambda x, y: 1.6 + 0.05 * -y / 0.25, radii=(0.255, 0.245, 0.27)), ao=0.4)
f.add(blob((0.13, 0.15, 0.03), (0.0, 0.29, 1.625), seg=14, rings=6, color=TRK_D), ao=0.2)
f.add(sphere(0.04, (0.0, -0.02, 1.748), seg=8, rings=6, color=HOT), ao=0.0)
# a high ponytail that streams behind, headband
f = head_kit(z, 2, SKIN, "teal_dark", detail=0.39, radii=(0.262, 0.248, 0.268), chin=0.16, tilt=-18, roll=3,
             eyes=(0.105, 1.505, 0.09), lids=(0.55, 0.65), pupil=0.24, brows=(1.605, 1.59, 0.02), brow_colour="ginger",
             grin=(0.15, 1.325, 0.055, 0.05), jaw=(1.37, 1.256, (0.14, 0.145, 0.066)), ears=(1.47, (0.034, 0.055, 0.1)))
f.add(shell(f, PAL["ink"], lambda x, y: 1.6 - 0.42 * max(y, 0.0) + 0.12 * max(-y, 0.0), grow=1.05,
            radii=(0.262, 0.248, 0.268)), ao=0.4)
f.add(tube(round_the_head(f, 1.615, out=0.022), [(0.02, 0.034)] * 17, seg=6, color=PAL["brick"]), ao=0.2)
f.add(tube([(0, 0.11, 1.7), (0, 0.24, 1.8), (0.01, 0.39, 1.76), (0.03, 0.5, 1.63), (0.07, 0.56, 1.52)],
           [0.06, 0.1, 0.095, 0.062, 0.01], seg=9, end_rings=1, color=PAL["ink"]), ao=0.4)
f.add(torus(0.062, 0.024, (0, 0.18, 1.755), seg=12, sides=5, color=HOT).rot("X", -52, (0, 0.18, 1.755)), ao=0.0)

# ------------------------------------------------ cut faces
z.caps(waist_r=(0.17, 0.132), waist_lo=0.79, waist_hi=0.93, shoulder_r=0.08, arm_ball=0.09, shoulder_in=0.06,
       wrist_r=0.066, finger_r=0.058, finger_wide=1.35, motif="swirl")
z.finish("zombie_sprinter", slots=(("track_dull", "track_dull_dark"), ("brick",), ("straw",)))
