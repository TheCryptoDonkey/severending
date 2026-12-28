"""Stitcher: the fair's tailor, as broad and soft as the hugger and never idle. A needle as long as its arm on its
back, held on by its own thread, a reel to feed it, a pin cushion wherever there is room for one.

The needle and the reel are part of the torso, so the upper half is still a tailor; the legs keep an apron and a pin
cushion. The hands are only hands, so any arm will do. A stand-in: the body and the joints are the hugger's."""
import math
import sys
from pathlib import Path

from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
import zombie  # noqa: E402
from zombie import PAL, SIDES, Zombie, blob, box, crown, head_kit, round_the_head, shell, sphere, tube  # noqa: E402
import common  # noqa: E402
from common import lathe, torus, _bvh  # noqa: E402

SKIN = PAL["lilac"]
COAT, COAT_D = PAL["fir"], PAL["fir_dark"]
APRON, TRIM = PAL["apron"], PAL["garter"]
THREAD, TOMATO, WOOD, STEEL = PAL["thread"], PAL["tomato"], PAL["brown"], PAL["needle"]
BOOT, SOLE = PAL["boot_dull"], PAL["crepe"]
# named here and not in SURFACES, where they would change what the other kinds' mixed colours are made of
zombie._MADE_OF.update({PAL[c][:3]: m for m, names in (("skin", ("lilac", "lilac_dark", "lilac_lip")), ("cloth", (
    "fir", "fir_dark", "apron", "garter", "tomato", "thread")), ("steel", ("needle",))) for c in names})

z = Zombie(shoulder=(0.42, 1.06), elbow=(0.59, 0.90), wrist=(0.68, 0.72), knuckle=(0.715, 0.60),
           hip=(0.19, 0.72), knee=(0.215, 0.43), ankle=(0.23, 0.16), neck=1.09, skin="lilac")
common.DETAIL = 0.52


def zigzag(node, pts, r=0.012, color=THREAD):
    """A row of stitches nobody could miss."""
    node.add(tube(pts, r, seg=6, end_rings=1, color=color), ao=0.0, occlude=False, grad=False)


def cushion(at, r, up=(0, 0, 1), seg=14):
    """A tomato stuck full of pins. Returns its pieces, for a head or a hip."""
    at, up = Vector(at), Vector(up).normalized()
    out = [blob((r, r, r * 0.72), at, seg=seg, rings=8, color=TOMATO).set(ao=0.3)]
    turn = Vector((0, 0, 1)).rotation_difference(up).to_matrix()
    out[0].deform(lambda v: at + turn @ (v - at) * (1.0 + 0.05 * math.cos(5 * math.atan2(v.y - at.y, v.x - at.x))))
    for a, lean, ln, col in ((20, 0.9, 0.75, PAL["chalk"]), (150, 0.8, 0.85, THREAD), (265, 1.0, 0.75, PAL["straw"])):
        d = turn @ Vector((lean * math.cos(math.radians(a)), lean * math.sin(math.radians(a)), 1.0)).normalized()
        out.append(tube([at + d * r * 0.5, at + d * r * (0.8 + ln)], r * 0.09, seg=4, end_rings=1, color=STEEL).set(ao=0.0, occlude=False))
        out.append(sphere(r * 0.2, at + d * r * (0.8 + ln), seg=6, rings=4, color=col).set(ao=0.0, occlude=False, mat="lacquer"))
    return out


# ------------------------------------------------ torso: the hugger's chest in a green waistcoat, an apron over it
torso = z["torso"]
body = lathe([(0.245, 0.79), (0.285, 0.85), (0.3, 0.93), (0.315, 1.02), (0.37, 1.09), (0.35, 1.15), (0.24, 1.2),
              (0.1, 1.23)], seg=26, sy=0.66, color=COAT)
torso.add(body.set(mat="cloth"))
skin_of = _bvh([body])


def on(x, zz, side=-1, out=0.012):
    hit = skin_of.ray_cast(Vector((x, 2 * side, zz)), Vector((0, -side, 0)))[0]
    return (hit if hit is not None else Vector((x, 0.18 * side, zz))) + Vector((0, side * out, 0))


torso.add(box((0.36, 0.05, 0.29), (0, -0.188, 0.965), bevel=0.022, color=APRON))
torso.add(box((0.2, 0.03, 0.1), (0.02, -0.222, 0.93), bevel=0.012, color=COAT_D), ao=0.3)
for k in (-1, 1):
    torso.add(tube([(k * 0.14, -0.21, 1.09), (k * 0.18, -0.19, 1.19), (k * 0.17, 0.04, 1.235), on(k * 0.1, 1.14, 1)],
                   [(0.04, 0.016)] * 4, seg=7, color=APRON), ao=0.4)
torso.add(tube([(0, 0.0, 1.13), (0, -0.02, 1.24)], [0.12, 0.11], seg=12, color=SKIN))

# THE NEEDLE: point down by one hip, eye up over the other shoulder
TIP, EYE = Vector((-0.45, 0.30, 0.74)), Vector((0.44, 0.37, 1.66))
way = (EYE - TIP).normalized()
torso.add(tube([TIP, TIP.lerp(EYE, 0.2), TIP.lerp(EYE, 0.6), EYE - way * 0.09], [0.004, 0.034, 0.044, 0.046], seg=12,
               end_rings=1, color=STEEL), ao=0.3, grad=False)
torso.add(torus(0.085, 0.032, (0, 0, 0), axis="Y", seg=16, sides=8, sx=1.0, color=STEEL).scale((0.72, 1, 1.25))
          .rot("Y", math.degrees(math.atan2(way.x, way.z))).move(EYE), ao=0.0, grad=False)
# THE REEL on its back, under the needle
REEL = Vector((0.17, 0.30, 1.0))
for dx in (-0.105, 0.105):
    torso.add(blob((0.022, 0.135, 0.135), REEL + Vector((dx, 0, 0)), e_lat=0.4, seg=16, rings=6, color=WOOD).set(mat="wood"), ao=0.3)
torso.add(tube([REEL - Vector((0.095, 0, 0)), REEL + Vector((0.095, 0, 0))], 0.112, seg=16, end_rings=1, color=THREAD)
          .lit(lambda v, n: 0.62 if math.sin((v.x - REEL.x) * 130) > 0.3 else 1.0), ao=0.25)
# the thread: through the eye, over the shoulder and in behind the apron; the rest hangs in a loop down to the reel. It
# stays clear of the waist, where a seam has to show
R_T = 0.023
torso.add(tube([EYE + Vector((0.0, -0.05, 0.0)), Vector((0.42, 0.16, 1.42)), Vector((0.27, 0.02, 1.235)), on(0.21, 1.14, -1, 0.05), on(0.15, 1.06, -1, 0.0)],
               R_T, seg=8, end_rings=1, color=THREAD), ao=0.15, occlude=False)
torso.add(tube([EYE + Vector((0, 0.05, 0)), EYE + Vector((0.13, 0.12, -0.02)), EYE + Vector((0.2, 0.12, -0.2)), EYE + Vector((0.09, 0.1, -0.42)),
                REEL + Vector((0.05, 0.12, 0.05))], R_T, seg=8, end_rings=1, color=THREAD), ao=0.0, occlude=False)

# ------------------------------------------------ pelvis, half an apron, a pin cushion on the belt, short thick legs
pelvis = z["pelvis"]
pelvis.add(lathe([(0.16, 0.62), (0.265, 0.69), (0.285, 0.78), (0.27, 0.87), (0.2, 0.925)], seg=22, sy=0.7, color=COAT_D))
pelvis.add(lathe([(0.272, 0.80), (0.289, 0.81), (0.289, 0.855), (0.272, 0.865)], seg=24, sy=0.7, color=APRON))
pelvis.add(box((0.3, 0.035, 0.2), (0.0, -0.215, 0.73), bevel=0.015, segments=1, color=APRON), ao=0.4)
zigzag(pelvis, [(x, -0.24, 0.66 + (0.035 if i % 2 else 0.0)) for i, x in enumerate((-0.12, -0.08, -0.04, 0.0, 0.04, 0.08, 0.12))],
       color=COAT)  # not the bright thread: so near the waist it would pass for a seam
pelvis.add(cushion((-0.27, -0.13, 0.8), 0.085, up=(-0.6, -0.5, 0.8), seg=10))
for s, k in SIDES:
    j = z.j[s]
    hip, knee, ankle = j["hip"], j["knee"], j["ankle"]
    z["thigh_" + s].add(tube([hip, knee], [0.135, 0.12], seg=14, color=COAT_D))
    shin = z["shin_" + s]
    cuff = knee.lerp(ankle, 0.75)
    shin.add(tube([knee, cuff], [0.12, 0.128], seg=14, color=COAT_D, round_ends=(True, False)))
    shin.add(torus(0.115, 0.032, cuff, seg=16, sides=7, color=TRIM))
    shin.add(tube([cuff, ankle], [0.07, 0.07], seg=10, color=SKIN))
    # a patch on each knee, sewn on with thread to spare
    at = knee + Vector((0, -0.125, 0.06))
    z["thigh_" + s].add(box((0.14, 0.04, 0.12), (0, 0, 0), bevel=0.012, segments=1, color=APRON).rot("Y", k * 12).move(at), ao=0.2)
    zigzag(z["thigh_" + s], [at + Vector((x, -0.026, 0.025 if i % 2 else -0.025)) for i, x in enumerate((-0.075, -0.038, 0.0, 0.038, 0.075))])
    x = ankle.x + k * 0.015
    foot = z["foot_" + s]
    foot.add(blob((0.135, 0.19, 0.095), (x, -0.06, 0.105), e_lat=0.8, e_lon=0.85, seg=16, rings=9, color=BOOT))
    foot.add(blob((0.148, 0.205, 0.035), (x, -0.06, 0.035), e_lat=0.45, e_lon=0.82, seg=18, rings=5, color=SOLE))
    foot.add(sphere(0.085, ankle, seg=10, rings=7, color=BOOT))

# ------------------------------------------------ arms: sleeves held up by garters, the hugger's great hands
for s, k in SIDES:
    j = z.j[s]
    sh, el, wr = j["shoulder"], j["elbow"], j["wrist"]
    ua, fa = z["upper_arm_" + s], z["forearm_" + s]
    ua.add(tube([sh, sh.lerp(el, 0.5), el], [0.135, 0.12, 0.1], seg=14, color=COAT))
    ua.add(sphere(0.14, sh, seg=16, rings=10, color=COAT))
    ua.add(torus(0.112, 0.03, sh.lerp(el, 0.72), seg=16, sides=6, color=TRIM))
    fa.add(sphere(0.1, el, seg=12, rings=8, color=SKIN))
    fa.add(tube([el, el.lerp(wr, 0.5), wr], [0.1, 0.125, 0.092], seg=14, color=SKIN))
    z.hand(s, SKIN, scale=1.72, splay=1.3)

# ------------------------------------------------ three heads: up to the elbows in work, and loving it
LIFT = -0.08
R = (0.285, 0.26, 0.25)
FACE = dict(radii=R, lift=LIFT, chin=-0.04, pupil=0.36, lids=(0.62, 0.62), lid_tilt=-6, brows=(1.645, 1.62, 0.02), brow_colour="ink",
            nose=(0.05, 1.44), grin=(0.15, 1.325, 0.075, 0.05), teeth=((-0.045, 0.07, 0.045), (0.035, 0.07, 0.045)),
            jaw=(1.37, 1.25, (0.18, 0.165, 0.076)))


def busy(f):
    """Round spectacles, and the tip of the tongue out at one corner, as it must be for fine work."""
    for k in (-1, 1):
        f.add(torus(0.1, 0.017, (0, 0, 0), seg=16, sides=5, color=PAL["tin_gold"]).rot("X", 82).move(
            f.surf(k * 0.108, 1.5 + LIFT, 0.068)), ao=0.0)
    f.add(blob((0.04, 0.045, 0.026), f.surf(0.135, 1.352 + LIFT, 0.03), seg=9, rings=6, color=PAL["brick"]), ao=0.0)


# a pin cushion for a hat
f = head_kit(z, 0, SKIN, "lilac_dark", detail=0.42, tilt=-18, **FACE)
busy(f)
p = crown(f, 0.0, 0.0)
f.add(cushion(p + Vector((0, 0.01, 0.055)), 0.165, seg=16))
for a in range(5):
    d = Vector((math.cos(a * 1.2566 + 0.3), math.sin(a * 1.2566 + 0.3), 0))
    f.add(tube([p + Vector((0, 0.01, 0.17)), p + d * 0.06 + Vector((0, 0.01, 0.182)), p + d * 0.125 + Vector((0, 0.01, 0.135))],
               [(0.02, 0.01), (0.026, 0.01), (0.005, 0.004)], seg=6, end_rings=1, color=PAL["moss_dull"]), ao=0.0)
for k in (-1, 1):
    f.add(blob((0.06, 0.1, 0.1), (k * 0.275, 0.05, 1.5 + LIFT), seg=10, rings=7, color=PAL["ash"]), ao=0.4)
# a reel for a hat, half unwound
f = head_kit(z, 1, SKIN, "lilac_dark", detail=0.32, tilt=-18, roll=4, **FACE)
busy(f)
p = crown(f, 0.0, 0.0)
for dz, r in ((0.0, 0.15), (0.17, 0.13)):
    f.add(lathe([(r * 0.9, -0.016), (r, -0.006), (r, 0.012), (r * 0.9, 0.022)], p + Vector((0, 0.01, dz)), seg=18, color=WOOD).set(mat="wood"), ao=0.3)
f.add(lathe([(0.1, 0.0), (0.112, 0.05), (0.112, 0.12), (0.1, 0.16)], p + Vector((0, 0.01, 0)), seg=16, color=THREAD)
      .lit(lambda v, n: 0.7 if int(v.z * 60) % 2 else 1.0), ao=0.3)
f.add(tube([(-0.09, -0.235, 1.23 + LIFT), (0, -0.29, 1.2 + LIFT), (0.09, -0.235, 1.23 + LIFT)], [0.02, 0.045, 0.02], seg=8, end_rings=1,
           color=PAL["ash"]), node=z["jaw_1"], ao=0.2)
# hair up in a bun with two pins through it, a tape measure for a band
f = head_kit(z, 2, SKIN, "lilac_dark", detail=0.32, tilt=-18, roll=-4, **FACE)
busy(f)
f.add(shell(f, PAL["ink"], lambda x, y: LIFT + (1.66 if y < -0.1 else 1.42 + 2.4 * max(-y, 0.0)), grow=1.06, radii=R,
            centre=(0.0, -0.03, 1.458 + LIFT)), ao=0.4)
f.add(tube(round_the_head(f, 1.62 + LIFT, out=0.024), [(0.014, 0.036)] * 17, seg=6, color=PAL["mustard"]), ao=0.2)
bun = Vector((0.0, 0.08, 1.75 + LIFT))
f.add(sphere(0.125, bun, seg=14, rings=9, color=PAL["ink"]), ao=0.4)
for k in (-1, 1):
    f.add(tube([bun + Vector((-k * 0.17, 0.02, -0.06)), bun + Vector((k * 0.2, 0.0, 0.1))], [0.012, 0.016], seg=6, end_rings=1, color=STEEL), ao=0.0)
    f.add(sphere(0.034, bun + Vector((k * 0.2, 0.0, 0.1)), seg=8, rings=6, color=TOMATO if k > 0 else THREAD), ao=0.0)

# ------------------------------------------------ cut faces
z.caps(waist_r=(0.27, 0.19), waist_lo=0.79, waist_hi=0.93, shoulder_r=0.115, arm_ball=0.14, shoulder_in=0.08,
       wrist_r=0.092, finger_r=0.078, finger_wide=1.4)
z.finish("zombie_stitcher", slots=(("fir", "fir_dark"), ("apron",), ("garter",)))
