"""Shared samurai builder. samurai_a.py to samurai_d.py call make().

Built to be read from sixty degrees above: helmet, shoulder plates, sleeves and scarf carry the seat's
colour, and the outline alone tells the two apart whichever way they face.
A is broad and smooth: a fat moon laid back over the brow, a neck guard spread like a fan, square shoulders.
B is narrow and spiky: antlers swept back over a keeled bowl, sloping shoulders, a cape in two points.
What tells them apart lies flat or runs fore and aft: from up there height shows at half its size.
C wears A's armour under a fan of sun rays, D wears B's (without the cape) under two tall hare's ears:
the crest alone must tell the four apart.
"""
import math
import sys
from pathlib import Path

from mathutils import Matrix, Vector

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE.parent / "lib"))
import common  # noqa: E402
from common import (PAL, Geo, Node, along, blob, box, build, drape, export_glb, facing, lathe, mix, mouth,  # noqa: E402
                    prism, reset_scene, save_blend, shade, sheet, sphere, srgb, star_outline, torus, triangle_count, tube, _bvh)

SIDES = (("l", 1), ("r", -1))
WAIST = 0.80

VARIANTS = {
    "a": dict(main=srgb("#fb4619"), dark=srgb("#b9230f"), light=srgb("#ff8348"), hakama=srgb("#45306e"),
              scarf=srgb("#ff5a26"), scarf_tip=PAL["cream"], mask=PAL["mask_a"], horn=srgb("#ffe778")),
    "b": dict(main=srgb("#10cfc4"), dark=srgb("#068a8b"), light=srgb("#74f2df"), hakama=srgb("#2b4178"),
              scarf=srgb("#17d8c8"), scarf_tip=PAL["cream"], mask=PAL["mask_b"], horn=srgb("#fff3d2")),
    "c": dict(main=srgb("#ffc70a"), dark=srgb("#b97f00"), light=srgb("#ffe45e"), hakama=srgb("#5a2f4e"),
              scarf=srgb("#ffc414"), scarf_tip=PAL["cream"], mask=srgb("#3a2208"), horn=srgb("#fff0b8")),
    "d": dict(main=srgb("#b793ff"), dark=srgb("#7653cf"), light=srgb("#dcc7ff"), hakama=srgb("#33306b"),
              scarf=srgb("#bd9bff"), scarf_tip=PAL["cream"], mask=srgb("#1f1240"), horn=srgb("#fbf5ff")),
}


# ---------------------------------------------------------------- armour

def place(geo, out_dir, down_dir, centre):
    """Put a plate: its bulge (+Z) faces out_dir and its -Y edge points along down_dir."""
    z = Vector(out_dir).normalized()
    y = -Vector(down_dir)
    y = (y - z * y.dot(z)).normalized()
    x = y.cross(z)
    m = Matrix((x, y, z)).transposed()
    c = Vector(centre)
    return geo.deform(lambda v: m @ v + c)


LAME_LIGHT = (0.38, 0.94, 1.1, 1.22, 0.55)


def lames(count, w0, w1, h, step, curve, colors, seg=6, laces=(), cord=None, trim=None):
    """Overlapping plates like roof tiles, hanging along -Y from the origin and bulging to +Z. Each
    comes out from under the one above, dark where it is covered and bright along its edge."""
    main, light, gold, dark = colors
    out = []
    total = count * h

    def row(y, z, inset=0.0):
        w = (w0 + (w1 - w0) * min(-y / total, 1.0)) / 2 - inset
        return [Vector((u * w, y, z + curve * (1 - u * u))) for u in (i / seg * 2 - 1 for i in range(seg + 1))]

    for i in range(count):
        y0, y1 = -i * h + (0.02 if i else 0.0), -(i + 1) * h
        z0, z1 = i * step - (0.004 if i else 0.0), (i + 1) * step + 0.016
        edge = gold if i == count - 1 else light
        g = sheet([row(y0, z0, 0.006), row(y0 + (y1 - y0) * 0.42, z0 + (z1 - z0) * 0.5), row(y1 + 0.014, z1 - 0.002),
                   row(y1, z1), row(y1 + 0.004, z1 - 0.024, 0.004)], [main, main, edge, dark],
                  light=LAME_LIGHT if i else (1.0, 1.04, 1.12, 1.2, 0.6))
        out.append(facing(g, lambda p: Vector((0, 0, 1))).set(mat="lacquer", sharp=30.0))
        for u in laces:
            ya, yb = y0 + (y1 - y0) * 0.36, y1 + 0.003
            wa = (w0 + (w1 - w0) * -ya / total) / 2
            za, zb = z0 + (z1 - z0) * 0.43 + 0.005, z1 + 0.005
            lift = curve * (1 - u * u)
            s = sheet([[Vector((u * wa - 0.011, ya, za + lift)), Vector((u * wa + 0.011, ya, za + lift))],
                       [Vector((u * wa - 0.011, yb, zb + lift)), Vector((u * wa + 0.011, yb, zb + lift))]], [cord],
                      light=[0.72, 1.08])
            out.append(facing(s, lambda p: Vector((0, 0, 1))).set(mat="cloth", ao=0.0, occlude=False))
    back = sheet([row(-0.004, -0.02, 0.01), row(-total + 0.006, count * step - 0.012, 0.01)], [dark], light=[0.5, 0.6])
    out.append(facing(back, lambda p: Vector((0, 0, -1))).set(mat="leather", ao=0.0, occlude=False))
    return out


def hoop(r0, r1, z0, z1, colors, sy=0.78, seg=20, span=None, covered=True, cord=None, laces=(), step=0.0):
    """One plate bent round the body or the helmet, top radius r0 at z0 down to r1 at z1."""
    main, edge, dark = colors
    a0, a1 = span or (0.0, 2 * math.pi)
    n = seg if span is None else seg + 1

    def row(r, z):
        return [Vector((r * math.cos(a), r * sy * math.sin(a), z)) for a in (a0 + (a1 - a0) * i / seg for i in range(n))]

    d = z1 - z0
    g = sheet([row(r0, z0), row(r0 + (r1 - r0) * 0.45, z0 + d * 0.42), row(r1 - 0.002, z1 + 0.014), row(r1, z1),
               row(r1 - 0.022, z1 + 0.003)], [main, main, edge, dark], closed=span is None,
              light=LAME_LIGHT if covered else (1.0, 1.04, 1.12, 1.2, 0.6))
    out = [facing(g, lambda p: Vector((p.x, p.y, 0))).set(mat="lacquer", sharp=30.0)]
    for a in laces:
        ra, rb = r0 + (r1 - r0) * 0.45 + 0.005, r1 + 0.005
        w = 0.011 / rb
        s = sheet([[Vector((r * math.cos(b), r * sy * math.sin(b), z)) for b in (a - w, a + w)]
                   for r, z in ((ra, z0 + d * 0.42), (rb, z1 + 0.002))], [cord], light=[0.75, 1.08])
        out.append(facing(s, lambda p: Vector((p.x, p.y, 0))).set(mat="cloth", ao=0.0, occlude=False))
    return out


def crescent(radius, wide, deep, a0, a1, color, seg=18):
    """A moon with a ridge down the middle of both faces, points up, standing in XZ round the origin."""
    rows = []
    for i in range(seg + 1):
        t = i / seg
        a = math.radians(a0 + (a1 - a0) * t)
        k = max(math.sin(math.pi * t), 0.0) ** 0.62
        w, d = 0.004 + wide * k, 0.004 + deep * k
        # the back of the curve is the outer circle, so the moon is thickest below
        mid = radius - w * 0.75
        rows.append([Vector((r * math.cos(a), y, r * math.sin(a)))
                     for r, y in ((mid + w, 0), (mid, -d), (mid - w, 0), (mid, d))])
    faces = [[j * 4 + q, j * 4 + (q + 1) % 4, j * 4 + 4 + (q + 1) % 4, j * 4 + 4 + q] for j in range(seg) for q in range(4)]
    faces += [[0, 1, 2, 3], [seg * 4 + 3, seg * 4 + 2, seg * 4 + 1, seg * 4]]
    g = Geo([p for r in rows for p in r], faces, color)
    m = Vector((math.cos(math.radians((a0 + a1) / 2)), 0, math.sin(math.radians((a0 + a1) / 2)))) * radius
    i = (seg // 2) * 4  # an outer face half way round
    if g.face_normal(i).dot(g.face_center(i)) < 0:
        g.faces = [f[::-1] for f in g.faces]
    assert m.length > 0
    return g.set(sharp=25.0, mat="steel")


def horn(points, radii, color, seg=7):
    return tube(points, radii, seg=seg, color=color).set(mat="lacquer")


MOON_BACK, MOON_AT = 62, (0, 0.11, 1.95)
# Where A's broad neck guard stops on the sword side, in degrees round from the left ear (90 is straight behind). At
# rest the blade lies over the right shoulder, and every plate that went further was run through by it.
GUARD_END = 130
SUN_UP = 90  # degrees the sun fan stands up from flat: upright, it keeps its height from behind as from in front


def make(name, variant):
    V = VARIANTS[variant]
    MAIN, DARK, LIGHT = V["main"], V["dark"], V["light"]
    GOLD, LACQ, CREAM = PAL["gold"], PAL["lacquer"], PAL["cream"]
    EDGE, CORD = mix(MAIN, LIGHT, 0.55), mix(MAIN, LIGHT, 0.85)
    PLATE = (MAIN, EDGE, GOLD, DARK)
    LINING = shade(DARK, 0.45)
    round_a = variant in ("a", "c")  # the broad armour; b and d wear the narrow one
    reset_scene()
    common.DETAIL = 0.78

    N = {}

    def node(nm, pivot, parent=None):
        N[nm] = Node(nm, pivot, N.get(parent))
        return N[nm]

    node("root", (0, 0, 0))
    pelvis = node("pelvis", (0, 0, WAIST), "root")
    torso = node("torso", (0, 0, WAIST), "pelvis")
    head = node("head", (0, 0, 1.15), "torso")
    J = {}
    for s, k in SIDES:
        j = J[s] = {
            "hip": Vector((k * 0.135, 0, 0.70)), "knee": Vector((k * 0.17, 0, 0.43)),
            "ankle": Vector((k * 0.19, 0, 0.17)), "shoulder": Vector((k * 0.29, 0, 1.08)),
            "elbow": Vector((k * 0.40, 0, 0.90)), "wrist": Vector((k * 0.455, 0, 0.70)),
        }
        node("thigh_" + s, j["hip"], "pelvis")
        node("shin_" + s, j["knee"], "thigh_" + s)
        node("foot_" + s, j["ankle"], "shin_" + s)
        node("upper_arm_" + s, j["shoulder"], "torso")
        node("forearm_" + s, j["elbow"], "upper_arm_" + s)
        node("hand_" + s, j["wrist"], "forearm_" + s)
    scarf_pts = [Vector((0, 0.19, 1.14)), Vector((0, 0.27, 0.95)), Vector((0, 0.32, 0.74)), Vector((0, 0.36, 0.52))]
    node("scarf_0", scarf_pts[0], "torso")
    node("scarf_1", scarf_pts[1], "scarf_0")
    node("scarf_2", scarf_pts[2], "scarf_1")

    # -------------------------------------------------------- cuirass: a chest plate over four hoops
    torso.add(lathe([(0.16, 0.77), (0.185, 0.86), (0.2, 0.98)], seg=16, sy=0.76, color=LACQ).set(mat="cloth"))
    cords = [math.radians(a) for a in (-126, -108, -90, -72, -54, 54, 90, 126)]
    for i in range(3):
        z = 1.0 - i * 0.068
        r = 0.236 - i * 0.012
        torso.add(hoop(r - 0.006, r + 0.012, z + 0.016, z - 0.068, (MAIN, GOLD if i == 2 else EDGE, DARK), seg=20,
                       cord=CORD, laces=cords, sy=0.8))
    chest = lathe([(0.2, 0.965), (0.255, 0.985), (0.268, 1.05), (0.262, 1.11), (0.215, 1.165), (0.11, 1.195)], seg=24,
                  sy=0.78, color=MAIN).set(mat="lacquer", sharp=50)
    chest.paint(lambda c, n: GOLD if c.z < 0.985 and c.z > 0.968 else (DARK if c.z > 1.17 else None))
    torso.add(chest)
    # crest badge
    torso.add(lathe([(0.07, 0), (0.07, 0.014), (0.054, 0.024)], seg=14, color=GOLD).set(mat="steel")
              .rot("X", 90).move((0, -0.196, 1.065)))
    torso.add(prism(star_outline(5 if round_a else 6, 0.048, 0.021), 0.014, (0, -0.222, 1.065), bevel=0, color=DARK)
              .set(mat="lacquer"))
    for k in (-1, 1):  # shoulder straps
        torso.add(tube([(k * 0.13, -0.185, 1.08), (k * 0.155, -0.06, 1.195), (k * 0.15, 0.06, 1.195), (k * 0.13, 0.17, 1.1)],
                       [(0.05, 0.02)] * 4, seg=8, color=DARK).set(mat="leather"))
        torso.add(sphere(0.022, (k * 0.135, -0.2, 1.1), seg=7, rings=5, color=GOLD).set(mat="steel"))
    # the scarf, wound twice round the neck, and its knot behind
    for r, w, z, y in ((0.142, 0.058, 1.165, 0.02), (0.118, 0.052, 1.215, 0.012)):
        torso.add(torus(r, w, (0, y, z), sy=0.98, seg=20, sides=7, color=V["scarf"]).set(mat="cloth", join="neck"))
    torso.add(blob((0.075, 0.05, 0.05), (0, 0.19, 1.155), seg=10, rings=7, color=V["scarf"]).set(mat="cloth", join="neck"))

    # -------------------------------------------------------- belt; skirt plates hang from hips and thighs
    pelvis.add(lathe([(0.1, 0.63), (0.18, 0.68), (0.2, 0.76), (0.17, 0.85)], seg=16, sy=0.8, color=V["hakama"])
               .set(mat="cloth", join="hips"))
    belt = lathe([(0.19, 0.765), (0.212, 0.78), (0.212, 0.82), (0.19, 0.84)], seg=22, sy=0.8, color=CREAM)
    pelvis.add(belt.set(mat="cloth"))
    pelvis.add(blob((0.05, 0.034, 0.04), (0.05, -0.18, 0.8), seg=10, rings=6, color=CREAM).set(mat="cloth"))
    for dx, ln in ((-0.03, 0.15), (0.075, 0.12)):
        pelvis.add(tube([(0.05, -0.19, 0.795), (0.05 + dx * 0.6, -0.235, 0.795 - ln * 0.45), (0.05 + dx, -0.25, 0.795 - ln)],
                        [(0.024, 0.012), (0.032, 0.01), (0.036, 0.008)], seg=6, end_rings=1, color=CREAM).set(mat="cloth"))
    pelvis.add(hoop(0.2, 0.25, 0.785, 0.70, (MAIN, EDGE, DARK), seg=18, sy=0.84, covered=True, cord=CORD,
                    laces=[math.radians(a) for a in (-150, -120, -60, -30, 30, 60, 90, 120, 150)]))

    def tasset(owner, angle, w0, w1, count, r=0.24, z=0.738, slope=0.5):
        a = math.radians(angle)
        o = Vector((math.cos(a), math.sin(a) * 0.95, 0.0)).normalized()
        out = (o + Vector((0, 0, slope))).normalized()
        down = (Vector((0, 0, -1)) + o * slope).normalized()
        at = Vector((math.cos(a) * r, math.sin(a) * r * 0.84, z))
        for g in lames(count, w0, w1, 0.074, 0.006, 0.022, PLATE, seg=4, laces=(-0.55, 0.0, 0.55), cord=CORD):
            owner.add(place(g, out, down, at - out * 0.018))

    tasset(pelvis, 90, 0.22, 0.3, 3)
    for s, k in SIDES:
        t = N["thigh_" + s]
        tasset(t, -90 + k * 31, 0.185, 0.225, 3)
        tasset(t, 0 if k > 0 else 180, 0.2, 0.26, 3)

    # -------------------------------------------------------- hakama: heavy cloth, deep folds, an open hem
    def pleat(v, a, s):
        # broad flat pleats with narrow furrows between them, none quite like its neighbour
        x = math.sin(a * 7 + s) * 0.75 + 0.35 * math.sin(a * 4 + 2 * s + 1.3)
        return max(min(x * 1.3 + 0.25, 1.0), -1.0)

    for s, k in SIDES:
        j = J[s]
        hip, knee, ankle = j["hip"], j["knee"], j["ankle"]
        thigh = N["thigh_" + s]
        ax, at = along(hip, knee)
        seg = 24
        up = tube([hip, hip.lerp(knee, 0.5), knee], [0.118, 0.128, 0.132], seg=seg, color=V["hakama"], end_rings=2)
        drape(up, ax, lambda v, a: pleat(v, a, k), lambda v: 0.05)
        thigh.add(up.set(mat="cloth", join="leg", sharp=70))
        shin = N["shin_" + s]
        n_seg = common._n(seg)
        hem = ankle + Vector((0, 0.012, -0.045))
        low = tube([knee, knee.lerp(hem, 0.35) + Vector((0, 0.012, 0)), knee.lerp(hem, 0.72) + Vector((0, 0.012, 0)), hem],
                   [0.128, 0.142, 0.164, 0.186], seg=seg, color=V["hakama"], round_ends=(True, False))
        ax2, at2 = along(knee, hem)
        drape(low, ax2, lambda v, a: pleat(v, a, k), lambda v: 0.05 + 0.06 * min(max(at2(v), 0.0), 1.0), dark=0.42)
        # the cloth breaks over the foot: longer behind, lifted in front
        low.deform(lambda v: v + Vector((0, 0, (0.045 if v.y < 0 else -0.05) * min(abs(v.y) / 0.18, 1.0)
                                         * min(max(at2(v) - 0.6, 0.0) / 0.4, 1.0))))
        shin.add(mouth(low, n_seg, (0, 0, 1), 0.1, shade(V["hakama"], 0.5), shrink=0.7).set(mat="cloth"))
        shin.add(low.set(mat="cloth", join="leg", sharp=70))

        foot = N["foot_" + s]
        x = ankle.x
        foot.add(blob((0.112, 0.2, 0.034), (x, -0.07, 0.034), e_lat=0.4, e_lon=0.7, seg=18, rings=5,
                      color=PAL["wood_light"]).set(mat="wood"))
        for dx, rx, ln in ((-k * 0.05, 0.052, 0.17), (k * 0.034, 0.066, 0.155)):  # a split toe, big one inside
            foot.add(blob((rx, ln, 0.066), (x + dx, -0.075, 0.105), e_lat=0.85, e_lon=0.85, seg=10, rings=7, color=CREAM)
                     .set(mat="cloth", join="foot"))
        foot.add(blob((0.088, 0.1, 0.1), (x, 0.0, 0.14), seg=12, rings=8, color=CREAM).set(mat="cloth", join="foot"))
        for a in (-1, 1):
            foot.add(tube([(x - k * 0.012, -0.2, 0.135), (x + a * 0.075, -0.1, 0.165), (x + a * 0.1, 0.0, 0.1)], 0.019, seg=6,
                          end_rings=1, color=MAIN).set(mat="cloth"))

    # -------------------------------------------------------- arms: shoulder plates and great sleeves
    for s, k in SIDES:
        j = J[s]
        sh, el, wr = j["shoulder"], j["elbow"], j["wrist"]
        ua = N["upper_arm_" + s]
        ax, at = along(sh, el)
        up = tube([sh.lerp(el, t) for t in (0, 0.2, 0.4, 0.6, 0.8, 1.0)], [0.116, 0.112, 0.112, 0.112, 0.112, 0.11], seg=16,
                  color=MAIN)
        # folds run round the arm and gather on the inside of the elbow
        drape(up, ax, lambda v, a: math.sin(at(v) * 15 + 1.5 * math.cos(a) * k + 0.6),
              lambda v: 0.085 * min(max(at(v) * 1.6, 0.1), max((1.12 - at(v)) * 5, 0.0), 1.0))
        ua.add(up.set(mat="cloth", join="arm", sharp=80))
        if round_a:  # broad and square, held out from the arm
            out = Vector((k * 0.46, 0, 0.89)).normalized()
            down = Vector((k * 0.89, 0.03, -0.46)).normalized()
            plates = lames(4, 0.42, 0.5, 0.084, 0.007, 0.036, PLATE, seg=7, laces=(-0.66, -0.22, 0.22, 0.66), cord=CORD)
            top, rod, sag, lift = sh + Vector((-k * 0.055, 0.0, 0.112)), 0.2, 1.0, 0.052
        else:  # narrow leaves that fall straight down the arm
            out = Vector((k * 0.86, 0, 0.51)).normalized()
            down = Vector((k * 0.51, 0.03, -0.86)).normalized()
            plates = lames(4, 0.3, 0.2, 0.074, 0.006, 0.05, PLATE, seg=5, laces=(-0.5, 0.5), cord=CORD)
            top, rod, sag, lift = sh + out * 0.1 - down * 0.075, 0.12, 2.6, 0.04
        for g in plates:
            ua.add(place(g, out, down, top))
        # the plate they hang from
        ua.add(tube([top + Vector((0, y, 0)) + out * (lift - sag * y * y) for y in (-rod, -rod / 2, 0.0, rod / 2, rod)],
                    [(0.026, 0.018)] * 5, seg=6, end_rings=1, color=GOLD).set(mat="steel"))

        fa = N["forearm_" + s]
        seg = 26
        n_seg = common._n(seg)
        path = [el, el.lerp(wr, 0.18) + Vector((0, 0.012, 0)), el.lerp(wr, 0.4) + Vector((0, 0.035, 0)),
                el.lerp(wr, 0.62) + Vector((0, 0.058, -0.004)), el.lerp(wr, 0.8) + Vector((0, 0.075, -0.02)),
                el.lerp(wr, 0.92) + Vector((0, 0.085, -0.03))]
        bell = tube(path, [(0.112, 0.112), (0.118, 0.14), (0.13, 0.19), (0.142, 0.235), (0.152, 0.27), (0.158, 0.29)],
                    seg=seg, color=MAIN, round_ends=(True, False))
        last = (len(bell.verts) - 1) // n_seg - 2
        for i in range(last * n_seg, (last + 1) * n_seg):
            bell.colors[i] = CREAM
        ax2, at2 = along(el, wr)
        # long folds fall from the elbow to the hem
        drape(bell, ax2, lambda v, a: max(min(math.sin(a * 4 + 0.8 * k + at2(v) * 2.6) * 1.2 + 0.3, 1.0), -1.0),
              lambda v: 0.1 * min(max(at2(v) * 2.2, 0.0), 1.0), dark=0.55)
        fa.add(mouth(bell, n_seg, el - wr, 0.12, LINING, shrink=0.55).set(mat="cloth"))
        fa.add(bell.set(mat="cloth", join="arm", sharp=80))
        fa.add(tube([el.lerp(wr, 0.5), wr + Vector((0, 0, 0.02))], [0.07, 0.062], seg=11, end_rings=1, color=LACQ).set(mat="lacquer"))
        fist(N["hand_" + s], wr, k, MAIN, LIGHT, GOLD, CREAM)

    helmet(head, V, round_a, variant)

    # -------------------------------------------------------- scarf: cloth with a ripple down its length
    widths = (0.10, 0.125, 0.15, 0.175)

    def ripple(g, x0, w):
        """Long folds: shade in the hollows, painted on both sides."""
        g.light = [1.0 + 0.16 * math.sin((v.x - x0) / w * 7.0 + v.z * 9.0) for v in g.verts]
        return g.set(mat="cloth", join="scarf")

    for i in range(3):
        a, b = scarf_pts[i], scarf_pts[i + 1]
        c = V["scarf"]
        n = N["scarf_%d" % i]
        if i < 2:
            m = a.lerp(b, 0.5) + Vector((0, 0.012, 0))
            n.add(ripple(tube([a, m, b], [(widths[i], 0.024), ((widths[i] + widths[i + 1]) / 2, 0.024),
                                          (widths[i + 1], 0.024)], seg=12, end_rings=1, color=c), 0, widths[i]))
        else:
            m = a.lerp(b, 0.5)
            n.add(ripple(tube([a, m], [(widths[2], 0.024), (widths[2] * 1.05, 0.024)], seg=12, end_rings=1, color=c), 0, 0.15))
            n.add(tube([a.lerp(b, 0.3), a.lerp(b, 0.46)], [(widths[2] * 1.08, 0.028)] * 2, seg=10,
                       round_ends=(False, False), color=V["scarf_tip"]).set(mat="cloth"))
            for k in (-1, 1):  # forked tail
                n.add(tube([m + Vector((k * 0.06, 0, 0.02)), b + Vector((k * 0.105, 0.02, -0.03))],
                           [(0.075, 0.022), (0.014, 0.01)], seg=8, end_rings=1, color=V["scarf_tip"]).set(mat="cloth"))

    if variant == "b":
        # a short cape split down the middle, each half cut to a point and held off the back
        for k in (-1, 1):
            path = [(k * 0.1, 0.16, 1.13), (k * 0.15, 0.27, 1.03), (k * 0.215, 0.41, 0.88), (k * 0.27, 0.56, 0.74)]
            n = tube(path, [(0.085, 0.02), (0.115, 0.022), (0.105, 0.02), (0.01, 0.008)], seg=9, end_rings=1, color=DARK)
            n.paint(lambda c, nn: CREAM if c.y > 0.43 else None)
            torso.add(n.set(mat="cloth"))

    # -------------------------------------------------------- the sword
    grip = J["r"]["wrist"] + Vector((-0.006, -0.02, -0.11))
    sword = node("sword", grip)
    sword.parent = None
    blade_and_hilt(sword, grip, V)

    nodes = list(N.values())
    for n in nodes:
        for g in n.geos:
            if n is not sword and g.grad and g.ao > 0.45 and g.solid:
                g.lit(lambda v, nn: 1.0 + 0.12 * max(nn.z, 0.0) - 0.26 * max(-nn.z, 0.0))
    build(nodes, grad=(0.0, 1.7, 0.8, 1.08), cull=True, ao_strength=0.8)
    for n in nodes:
        if "-v" in sys.argv:
            print("   ", n.name, sum(g.tris() for g in n.geos), "built,",
                  triangle_count([n.obj]) if n.geos else 0, "kept")
    print("%s: %d triangles (budget 12000)" % (name, triangle_count()))
    export_glb(str(ROOT / "app" / "assets" / "models" / (name + ".glb")))
    save_blend(str(HERE / (name + ".blend")))


def fist(hand, wr, k, MAIN, LIGHT, GOLD, CREAM):
    """Four fingers and a thumb closed round the hilt, which runs along Y through `g`."""
    skin = PAL["skin"]
    g = wr + Vector((k * 0.006, -0.02, -0.11))

    def curl(y, degrees, r, rad, seg=6):
        pts = [g + Vector((k * r * math.cos(math.radians(a)), y, r * math.sin(math.radians(a)))) for a in degrees]
        return tube(pts, rad, seg=seg, end_rings=1, color=skin).set(mat="skin", sharp=70)

    # the back of the hand comes down from the wrist on the outside of the hilt
    hand.add(blob((0.066, 0.094, 0.082), wr + Vector((k * 0.026, -0.012, -0.062)), e_lat=0.8, e_lon=0.8, seg=12, rings=8,
                  color=skin).set(mat="skin", join="hand"))
    for i, y in enumerate((-0.069, -0.023, 0.023, 0.067)):
        r = 0.074 - (0.006 if i == 3 else 0.0)
        hand.add(curl(y, (38, -8, -62, -118, -165), r, [0.031, 0.031, 0.029, 0.027, 0.022]))
    hand.add(curl(-0.085, (125, 165, 215, 262), 0.079, [0.04, 0.036, 0.031, 0.025]))
    # a guard over the back of the hand, and the cuff
    guard = [[wr + Vector((k * x, y * w, z)) for y in (-1.0, -0.5, 0.0, 0.5, 1.0)]
             for x, z, w in ((0.05, 0.0, 0.075), (0.098, -0.045, 0.095), (0.108, -0.09, 0.09), (0.094, -0.094, 0.088))]
    for r in guard:
        for q, v in enumerate(r):
            v.x -= k * 0.02 * (q / 2 - 1) ** 2
            v.y -= 0.012
    plate = sheet(guard, [MAIN, MAIN, GOLD], light=[0.85, 1.05, 1.2, 0.7])
    hand.add(facing(plate, lambda p: Vector((k, 0, 0.3))).set(mat="lacquer", sharp=30))
    hand.add(torus(0.062, 0.022, wr + Vector((0, 0, -0.004)), seg=13, sides=6, color=CREAM).set(mat="cloth"))


def helmet(head, V, round_a, variant):
    MAIN, DARK, LIGHT = V["main"], V["dark"], V["light"]
    GOLD, LACQ, CREAM = PAL["gold"], PAL["lacquer"], PAL["cream"]
    tilt = Matrix.Rotation(math.radians(-13), 3, "X")
    pivot = head.pivot

    def add(*geos, **kw):
        for g in geos:
            if isinstance(g, (list, tuple)):
                add(*g, **kw)
                continue
            if kw:
                g.set(**kw)
            head.add(g.deform(lambda p: tilt @ (p - pivot) + pivot))

    skull = blob((0.225, 0.21, 0.215), (0, -0.005, 1.37), seg=22, rings=14, color=PAL["skin"])
    tree = _bvh([skull])
    if round_a:  # where the guard is cut back, a dark hood shows under the bowl instead of bare head
        skull.paint(lambda c, n: LACQ if c.y > 0.02 else None)
    add(skull, ao=0.35, mat="skin")

    def surf(x, z, out=0.0):
        hit = tree.ray_cast(Vector((x, -3, z)), Vector((0, 1, 0)))[0]
        if hit is None:
            hit = Vector((x, -0.15, z))
        return hit + Vector((0, -out, 0))

    # fierce eyes
    for k in (-1, 1):
        e = surf(k * 0.082, 1.405, -0.008)
        add(blob((0.056, 0.03, 0.04), e, seg=11, rings=7, color=PAL["eye_white"]), ao=0.1, grad=False, mat="lacquer")
        add(blob((0.024, 0.015, 0.027), e + Vector((-k * 0.012, -0.027, -0.002)), seg=8, rings=5, color=PAL["pupil"]),
            ao=0.0, occlude=False, mat="lacquer")
        add(sphere(0.007, e + Vector((-k * 0.004, -0.041, 0.01)), seg=6, rings=4, color=(1, 1, 1, 0.5)), ao=0.0,
            occlude=False)
        add(tube([surf(k * 0.016, 1.432, 0.03), surf(k * 0.075, 1.453, 0.035), surf(k * 0.15, 1.478, 0.012)],
                 [0.022, 0.026, 0.012], seg=7, end_rings=1, color=PAL["hair"]), ao=0.0)
    # the half mask: snout, snarling mouth, fangs and moustache
    add(blob((0.19, 0.12, 0.1), (0, -0.115, 1.292), e_lat=0.85, e_lon=0.8, seg=16, rings=9, color=MAIN), ao=0.4,
        mat="lacquer")
    add(tube([(-0.11, -0.205, 1.285), (-0.055, -0.235, 1.262), (0.055, -0.235, 1.262), (0.11, -0.205, 1.285)],
             [(0.02, 0.016), (0.022, 0.036), (0.022, 0.036), (0.02, 0.016)], seg=8, end_rings=1, color=V["mask"]), ao=0.0)
    for x in (-0.062, -0.022, 0.022, 0.062):
        fang = abs(x) > 0.04
        add(box((0.027, 0.022, 0.034 if fang else 0.024), (x, -0.258, 1.28 - (0.006 if fang else 0)), bevel=0,
                color=PAL["tooth"]), ao=0.0)
    for x in (-0.05, 0.05):
        add(box((0.024, 0.022, 0.028), (x, -0.253, 1.243), bevel=0, color=PAL["tooth"]), ao=0.0)
    add(blob((0.038, 0.04, 0.032), (0, -0.228, 1.338), seg=9, rings=6, color=LIGHT), ao=0.2, mat="lacquer")
    for k in (-1, 1):
        add(tube([(k * 0.012, -0.245, 1.315), (k * 0.09, -0.245, 1.318), (k * 0.17, -0.195, 1.3),
                  (k * 0.205, -0.17, 1.345)], [0.028, 0.026, 0.017, 0.004], seg=6, end_rings=1, color=CREAM), ao=0.0, mat="cloth")

    # ---- the bowl: plates riveted edge to edge, every seam a ridge that catches the light
    if round_a:
        dome = [(0.286, 1.45), (0.291, 1.51), (0.274, 1.58), (0.226, 1.65), (0.146, 1.7), (0.058, 1.722)]
    else:
        dome = [(0.286, 1.45), (0.283, 1.52), (0.25, 1.62), (0.185, 1.71), (0.1, 1.79), (0.03, 1.85)]

    def plan(v):
        """B's helmet is a keel seen from above: narrow, and drawn to a point before and behind."""
        if round_a:
            return v
        r = math.hypot(v.x, v.y)
        c = abs(v.x) / r if r > 1e-6 else 0.0
        return Vector((v.x * (0.62 + 0.24 * c), v.y * 1.1, v.z))

    seg = 32
    rows, lights = [], []
    for n, (r, z) in enumerate(dome[::-1]):
        row = []
        for i in range(seg):
            a = 2 * math.pi * (i + 0.5) / seg
            up = i % 2 == 0
            row.append(Vector((r * math.cos(a) * (1.035 if up else 1.0), r * math.sin(a) * 0.97 * (1.035 if up else 1.0),
                               z + (0.006 if up else 0.0))))
            lights.append((1.22 if up else 0.84) * (1.04 - 0.05 * n))
        rows.append(row)
    bowl = sheet(rows, [MAIN] * (len(rows) - 1), closed=True)
    bowl.light = lights
    bowl.deform(plan)
    add(facing(bowl, lambda p: Vector((p.x, p.y, 0.4))), mat="lacquer", sharp=70, ao=0.6)
    add(lathe([(0.075, 1.712), (0.082, 1.73), (0.05, 1.748)] if round_a else [(0.05, 1.83), (0.05, 1.852), (0.018, 1.876)],
              seg=12, color=GOLD), mat="steel")
    for a, b, c in ((0.292, 1.482, GOLD),):  # the brow band
        ring = [[Vector((r * math.cos(t), r * 0.98 * math.sin(t), z)) for t in (2 * math.pi * i / 24 for i in range(24))]
                for r, z in ((a + 0.004, b + 0.02), (a + 0.02, b + 0.006), (a + 0.02, b - 0.02), (a - 0.02, b - 0.034))]
        add(facing(sheet(ring, [c, c, DARK], light=[1.0, 1.1, 0.8, 0.6], closed=True), lambda p: Vector((p.x, p.y, 0)))
            .deform(plan), mat="steel")
    # peak
    peak = []
    for t, z, o, l in ((0.0, 0.0, 0.0, 0.7), (0.6, -0.018, 0.055, 1.1), (1.0, -0.034, 0.082, 1.3), (0.96, -0.05, 0.07, 0.6)):
        peak.append([Vector((math.sin(a) * (0.27 + o * 0.6), -math.cos(a) * (0.268 + o), 1.482 + z))
                     for a in (math.radians(d) for d in (-52, -35, -18, 0, 18, 35, 52))])
    add(facing(sheet(peak, [LACQ, GOLD, LACQ], light=[0.8, 1.1, 1.25, 0.6]), lambda p: Vector((0, -0.3, 1))), mat="lacquer")
    # neck guard. A: four hoops spread wide and nearly flat, a fan from above. B: three, close to the neck
    rows_n, r0, dr, z0, dz = (4, 0.292, 0.05, 1.462, 0.036) if round_a else (3, 0.292, 0.014, 1.462, 0.05)
    for i in range(rows_n):
        r = r0 + i * dr
        z = z0 - i * dz
        front = -26 if round_a else -38  # the fan stops short of the sword hand
        a0, a1 = math.radians(front + i * 3), math.radians(GUARD_END if round_a else 180 - front - i * 3)
        last = i == rows_n - 1
        for g in hoop(r, r + dr + 0.012, z, z - dz - 0.02, (MAIN, GOLD if last else mix(MAIN, LIGHT, 0.5), DARK), sy=0.95,
                      seg=16, span=(a0, a1), covered=i > 0):
            add(g.deform(plan))
    r, z = r0 + rows_n * dr, z0 - rows_n * dz
    a0, sweep = (-24, GUARD_END + 24) if round_a else (-36, 252)
    inside = [[Vector((r * math.cos(a), r * 0.95 * math.sin(a), z)) for a in (math.radians(a0 + sweep * i / 10) for i in range(11))]
              for r, z in ((0.27, 1.45), (r - 0.012, z - 0.014))]
    add(facing(sheet(inside, [LACQ], light=[0.5, 0.8]), lambda p: Vector((-p.x, -p.y, -0.3))).deform(plan), ao=0.0,
        occlude=False, mat="leather")
    # turned-back wings at the front of it, with a boss
    for k in (-1, 1):
        if round_a and k < 0:  # none on the sword side: the resting blade lies where it would be
            continue
        if round_a:  # broad flaps that close the front edge of the fan
            rows = (((-0.205, 1.5, 0.24), (-0.13, 1.505, 0.325), (-0.05, 1.49, 0.35)),
                    ((-0.23, 1.42, 0.3), (-0.145, 1.415, 0.4), (-0.04, 1.405, 0.43)),
                    ((-0.2, 1.345, 0.36), (-0.12, 1.33, 0.455), (-0.03, 1.325, 0.48)))
            boss = (k * 0.375, -0.175, 1.415)
        else:
            rows = (((-0.215, 1.485, 0.193), (-0.15, 1.492, 0.256), (-0.09, 1.485, 0.273)),
                    ((-0.25, 1.41, 0.22), (-0.165, 1.405, 0.284), (-0.085, 1.4, 0.294)),
                    ((-0.235, 1.345, 0.245), (-0.16, 1.332, 0.296), (-0.09, 1.34, 0.307)))
            boss = (k * 0.273, -0.185, 1.42)
        wing = [[Vector((k * x, y, z)) for y, z, x in row] for row in rows]
        add(facing(sheet(wing, [MAIN, MAIN], light=[1.2, 1.05, 0.85]), lambda p: Vector((k, -0.6, 0.2))), mat="lacquer")
        back = [[v + Vector((-k * 0.018, 0.012, 0)) for v in row] for row in wing]
        add(facing(sheet(back, [DARK, DARK], light=[0.7, 0.6, 0.5]), lambda p: Vector((-k, 0.6, -0.2))), mat="lacquer",
            occlude=False)
        add(sphere(0.03, boss, seg=8, rings=6, color=GOLD), mat="steel")

    level = tilt.inverted()

    def upright(g):
        """Undo the tilt of the helmet, so that a crest can be laid out as it stands in play."""
        return g.deform(lambda p: level @ (p - pivot) + pivot)

    if variant == "c":
        sun_fan(add, upright, V)
    elif variant == "d":
        hare_ears(add, upright, V)
    elif variant == "a":
        # the moon: laid well back, so that from above it shows its face whichever way he looks
        moon = crescent(0.49, 0.098, 0.05, 152, 388, V["horn"], seg=18)
        moon.rot("X", -MOON_BACK).move(MOON_AT)
        add(upright(moon), ao=0.2, grad=False)
        # the prong it stands on
        add(upright(tube([(0, -0.235, 1.56), (0, -0.3, 1.64), (0, -0.3, 1.74)], [(0.05, 0.026), (0.045, 0.026), (0.07, 0.03)],
                         seg=7, end_rings=1, color=GOLD)), mat="steel")
        add(lathe([(0.07, 0), (0.07, 0.02), (0.05, 0.034)], seg=14, color=GOLD).rot("X", 90).move((0, -0.315, 1.535)),
            mat="steel")
        add(sphere(0.036, (0, -0.352, 1.535), seg=9, rings=6, color=MAIN), mat="lacquer")
    else:
        # stag horns: thick branches that spread to the sides and sweep back, four clear points on each
        for k in (-1, 1):
            main = [Vector((k * x, y, z)) for x, y, z in ((0.08, -0.22, 1.6), (0.28, -0.24, 1.70), (0.46, -0.12, 1.80),
                                                          (0.57, 0.07, 1.90), (0.64, 0.25, 2.02))]
            add(upright(horn(main, [0.066, 0.068, 0.064, 0.054, 0.014], V["horn"], seg=8)), ao=0.3)
            add(upright(horn([main[1], (k * 0.39, -0.37, 1.8), (k * 0.48, -0.49, 1.91)], [0.056, 0.05, 0.014], V["horn"])),
                ao=0.2)
            add(upright(horn([main[2], (k * 0.56, -0.16, 1.85), (k * 0.65, -0.22, 1.96)], [0.054, 0.048, 0.014], V["horn"])),
                ao=0.2)
            add(upright(horn([main[3], (k * 0.5, 0.2, 2.02), (k * 0.4, 0.3, 2.14)], [0.05, 0.044, 0.014], V["horn"])),
                ao=0.2)
            add(upright(torus(0.06, 0.018, (0, 0, 0), seg=12, sides=5, color=GOLD).rot("Y", k * 60)
                        .move((k * 0.13, -0.225, 1.635))),
                mat="steel")
        diamond = [(0, 0.1), (0.07, 0), (0, -0.09), (-0.07, 0)]
        add(prism(diamond, 0.04, (0, -0.325, 1.56), bevel=0, color=GOLD), mat="steel")
        add(sphere(0.026, (0, -0.352, 1.562), seg=8, rings=6, color=PAL["coral"]), mat="lacquer")


def ray(base, way, across, length, wide, deep, color):
    """One ray of the sun: a flat blade with a ridge down both faces, broadest a third of the way out."""
    out = across.cross(way).normalized()
    mid = base + way * length * 0.36
    pts = [base - across * wide * 0.3, mid - across * wide * 0.5, base + way * length, mid + across * wide * 0.5,
           base + across * wide * 0.3, mid + out * deep, mid - out * deep]
    faces = []
    for ridge in (5, 6):
        for i in range(5):
            f = [i, (i + 1) % 5, ridge]
            n = (pts[f[1]] - pts[f[0]]).cross(pts[f[2]] - pts[f[0]])
            if n.dot(out * (1 if ridge == 5 else -1)) < 0:
                f = f[::-1]
            faces.append(f)
    return Geo(pts, faces, color).set(sharp=20.0, mat="steel")


def sun_fan(add, upright, V):
    """Nine rays fanned out behind a sun on the crown, long and short in turn, standing upright."""
    e = math.radians(SUN_UP)
    x, back = Vector((1, 0, 0)), Vector((0, math.cos(e), math.sin(e)))
    hub = Vector((0, -0.03, 1.80))
    for i in range(9):
        a = math.radians(-18 + 27 * i)  # just past the half circle, clear of the shoulders
        way = x * math.cos(a) + back * math.sin(a)
        across = back * math.cos(a) - x * math.sin(a)
        long = 0.44 if i % 2 == 0 else 0.34
        add(upright(ray(hub + way * 0.1, way, across, long - 0.1, 0.165, 0.035, V["horn"])), ao=0.15, grad=False)
    # the sun itself, rising behind the brow
    n = x.cross(back)
    disc = [(0.13 * math.cos(2 * math.pi * i / 16), 0.13 * math.sin(2 * math.pi * i / 16)) for i in range(16)]
    g = prism(disc, 0.075, (0, 0, 0), plane="XY", bevel=0.012, color=PAL["gold"])
    g.deform(lambda v: x * v.x + back * v.y + n * v.z + hub)
    add(upright(g), ao=0.2, mat="steel")
    add(upright(tube([(0, -0.25, 1.56), (0, -0.2, 1.7), hub - n * 0.04], [(0.05, 0.026)] * 3, seg=7, end_rings=1,
                     color=PAL["gold"])), mat="steel")
    add(upright(sphere(0.055, hub + n * 0.05, seg=10, rings=7, color=srgb("#ff7a12"))), ao=0.0, mat="lacquer")


def hare_ears(add, upright, V):
    """Two tall ears, round in section, leaning back and a little apart, rose inside."""
    for k in (-1, 1):
        pts = [Vector((k * x, y, z)) for x, y, z in ((0.1, -0.13, 1.63), (0.165, -0.11, 1.81), (0.27, -0.07, 1.98),
                                                     (0.39, 0.0, 2.08), (0.48, 0.07, 2.13))]
        radii = [(0.06, 0.05), (0.1, 0.055), (0.128, 0.058), (0.1, 0.048), (0.035, 0.025)]
        add(upright(tube(pts, radii, seg=11, color=V["horn"])), ao=0.25, mat="lacquer")
        inner = [p + Vector((0, -0.04, 0.03)) for p in pts[1:4]] + [pts[4] + Vector((0, -0.015, 0.012))]
        add(upright(tube(inner, [(0.04, 0.02), (0.07, 0.025), (0.052, 0.022), (0.008, 0.008)], seg=9, end_rings=1,
                         color=srgb("#ff8fa8"))), ao=0.0, mat="cloth")
        add(upright(torus(0.074, 0.022, (0, 0, 0), seg=12, sides=5, color=PAL["gold"]).rot("Y", k * 25)
                    .move((k * 0.12, -0.11, 1.66))), mat="steel")
    add(sphere(0.045, (0, -0.335, 1.56), seg=10, rings=7, color=PAL["gold"]), mat="steel")


def blade_and_hilt(sword, grip, V):
    """Blade along -Y from the grip centre (glTF +Z), cutting edge down."""
    GOLD = PAL["gold"]

    def at(d, x=0.0, z=0.0):
        return grip + Vector((x, -d, z))

    start, tip, n = 0.25, 2.5, 18
    body, bright = [], []
    bverts, bfaces, everts, efaces = [], [], [], []
    for i in range(n + 1):
        t = i / n
        d = start + (tip - start) * t
        sweep = 0.11 * t ** 2.2                       # a gentle upward curve
        w = 0.175 - 0.026 * t
        if t > 0.9:
            w *= max(1 - ((t - 0.9) / 0.1) ** 1.6, 0.03)
            sweep += 0.05 * ((t - 0.9) / 0.1) ** 2
        top, bot = sweep + w * 0.5, sweep - w * 0.5
        th = 0.024 * (1.0 if t < 0.92 else max((1 - t) / 0.08, 0.1))
        ridge = bot + w * 0.62
        bevel = bot + w * 0.30
        bverts += [at(d, 0, top), at(d, th, ridge), at(d, th * 0.75, bevel), at(d, -th * 0.75, bevel), at(d, -th, ridge)]
        everts += [at(d, th * 0.82, bevel + 0.002), at(d, 0, bot - 0.002), at(d, -th * 0.82, bevel + 0.002)]
    for i in range(n):
        for q in range(5):
            a, b = i * 5 + q, i * 5 + (q + 1) % 5
            bfaces.append([a, a + 5, b + 5, b])
        for q in range(3):
            a, b = i * 3 + q, i * 3 + (q + 1) % 3
            efaces.append([a, a + 3, b + 3, b])
    bfaces += [[0, 1, 2, 3, 4], [n * 5 + q for q in range(5)][::-1]]
    efaces += [[0, 1, 2], [n * 3 + 2, n * 3 + 1, n * 3]]
    blade = Geo(bverts, bfaces, PAL["steel"])
    for i in range(n):
        for q in (0, 4):
            blade.colors[i * 5 + q] = PAL["steel_dark"]
    edge = Geo(everts, efaces, PAL["edge"])
    for g in (blade, edge):
        g.set(mat="steel", flat=True, ao=0.0, grad=False, occlude=False)
    sword.add(blade, edge)
    kw = dict(ao=0.0, grad=False, occlude=False)
    sword.add(tube([at(0.2, 0, 0), at(0.29, 0, 0)], [(0.03, 0.085), (0.026, 0.08)], seg=8, round_ends=(False, False),
                   color=GOLD), mat="steel", **kw)
    # guard: a flower-shaped plate with a ringed centre
    petals = []
    for i in range(32):
        a = 2 * math.pi * i / 32
        r = 0.135 + 0.022 * math.cos(a * 4)
        petals.append((r * math.cos(a), r * math.sin(a)))
    sword.add(prism(petals, 0.042, at(0.2), plane="XZ", bevel=0.01, color=GOLD), mat="steel", **kw)
    for s in (-1, 1):
        sword.add(torus(0.082, 0.011, at(0.2 + s * 0.022), axis="Y", seg=20, sides=5, color=V["dark"]), mat="lacquer", **kw)
    # grip with a diamond wrap
    sword.add(tube([at(-0.2), at(0.18)], [0.042, 0.042], seg=10, round_ends=(False, False), color=PAL["wrap"]), mat="cloth", **kw)
    for i in range(5):
        d = -0.155 + i * 0.075
        for x, z, plane in ((0.043, 0, "YZ"), (-0.043, 0, "YZ"), (0, 0.043, "XY"), (0, -0.043, "XY")):
            if plane == "YZ":
                shape = [(0, 0.028), (0.03, 0), (0, -0.028), (-0.03, 0)]
            else:
                shape = [(0.028, 0), (0, 0.03), (-0.028, 0), (0, -0.03)]
            sword.add(prism(shape, 0.008, at(d, x, z), plane=plane, bevel=0, color=PAL["wrap_light"]), mat="cloth", **kw)
    sword.add(lathe([(0.036, -0.035), (0.052, -0.015), (0.052, 0.015), (0.044, 0.028)], seg=10, color=GOLD)
              .rot("X", 90).move(at(-0.215)), mat="steel", **kw)
    sword.add(torus(0.028, 0.009, at(-0.268), axis="X", seg=12, sides=5, color=V["main"]), mat="cloth", **kw)
