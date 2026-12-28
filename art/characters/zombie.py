"""Shared zombie skeleton and face/limb kit. Imported by all the zombie scripts."""
import json
import math
import random
import sys
from pathlib import Path

from mathutils import Matrix, Vector

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE.parent / "lib"))
import common  # noqa: E402
from common import (PAL, Geo, Node, along, blob, box, build, cap_disc, drape, export_glb, facing, mix,  # noqa: E402
                    mouth, prism, reset_scene, save_blend, shade, sheet, sphere, tube, _bvh)

SIDES = (("l", 1), ("r", -1))

# What each colour is made of, so that a script only names a surface where this is wrong.
SURFACES = {
    "skin": ("sage", "sage_dark", "sage_lip", "teal", "teal_dark", "teal_lip", "olive", "olive_dark", "olive_lip"),
    "cloth": ("jkt", "jkt_dark", "jkt_patch", "linen", "tie_dull", "tie_spot", "slate", "track_dull", "track_dull_dark", "chalk",
              "straw", "brick", "mustard", "dusk_blue", "cord", "ink", "ash", "ginger", "bib", "bib_dark", "oat",
              "moss_dull", "happi", "happi_dark", "drum_cloth"),
    "leather": ("brown", "brown_dark", "crepe", "mauve", "ox", "ox_dark", "ox_light", "boot_dull"),
    "lacquer": ("ivory", "stain", "pupil", "amber", "mouth"),
    "steel": ("tin_gold",),
}
_MADE_OF = {PAL[c][:3]: mat for mat, names in SURFACES.items() for c in names}


def surface(geo):
    """The material of most of its faces, by colour. A mixed or shaded colour goes with its nearest relative."""
    votes = {}
    for c in geo.colors:
        near = min(_MADE_OF, key=lambda k: sum((a - b) ** 2 for a, b in zip(k, c)))
        votes[_MADE_OF[near]] = votes.get(_MADE_OF[near], 0) + 1
    return max(votes, key=votes.get)


# A loose leg and its end face are tinted apart in the game (LOOSE and CAP_OLD in crates/sev-stage/src/paint.rs), and
# the rag round a cut hip hangs on the end face. Painted this much stronger it comes out as dark as its trousers.
RAG_TINT = tuple(z * loose / cap for z, loose, cap in zip((0.98, 0.90, 0.98), (0.46, 0.52, 0.62), (0.40, 0.23, 0.28)))


# Half width and half depth of the broadest hips (hugger and stitcher) just under the torso, where a seam meets them.
HIPS = (0.262, 0.186)


def _by_side(v, s):
    """A number for both sides, or {"l": ..., "r": ...}."""
    return v[s] if isinstance(v, dict) else v


def paint_light(geo):
    """Broad light from above and a deep shade below, on everything that is not a face or an eye."""
    return geo.lit(lambda v, n: 1.0 + 0.16 * max(n.z, 0.0) - 0.3 * max(-n.z, 0.0))


class Zombie:
    """Creates the fixed node tree. Joint positions are world space, left side (+X);
    pass per-side z offsets for crooked shoulders, and arms={"r": {"elbow": (x, z), ...}} for one arm unlike the other.
    head_at: how much smaller the heads are than the kit's, and where they sit from the neck."""

    def __init__(self, waist=0.85, hip=(0.14, 0.74), knee=(0.15, 0.43), ankle=(0.16, 0.16),
                 shoulder=(0.29, 1.14), elbow=(0.34, 0.90), wrist=(0.36, 0.68), knuckle=(0.365, 0.565),
                 neck=1.17, drop=None, skin="sage", arms=None, head_at=(1.0, (0, 0, 0))):
        reset_scene()
        common.DETAIL = 0.595
        self.skin, self.skin_dark, self.lip = PAL[skin], PAL[skin + "_dark"], PAL[skin + "_lip"]
        drop = drop or {"l": 0.0, "r": 0.0}
        self.waist = waist
        self.n = {}
        self.rags = []
        self.head_at = head_at
        root = self.node("root", (0, 0, 0))
        pelvis = self.node("pelvis", (0, 0, waist), root)
        torso = self.node("torso", (0, 0, waist), root)
        head = self.node("head", (0, 0, neck), torso)
        self.j = {}
        for s, k in SIDES:
            d = drop[s]
            j = {
                "hip": Vector((k * hip[0], 0, hip[1])), "knee": Vector((k * knee[0], 0, knee[1])),
                "ankle": Vector((k * ankle[0], 0, ankle[1])),
                "shoulder": Vector((k * shoulder[0], 0, shoulder[1] + d)),
                "elbow": Vector((k * elbow[0], 0, elbow[1] + d * 0.7)),
                "wrist": Vector((k * wrist[0], 0, wrist[1] + d * 0.4)),
                "knuckle": Vector((k * knuckle[0], 0, knuckle[1] + d * 0.4)),
            }
            for joint, (x, zz) in (arms or {}).get(s, {}).items():
                j[joint] = Vector((k * x, 0, zz))
            self.j[s] = j
            thigh = self.node("thigh_" + s, j["hip"], pelvis)
            shin = self.node("shin_" + s, j["knee"], thigh)
            self.node("foot_" + s, j["ankle"], shin)
            ua = self.node("upper_arm_" + s, j["shoulder"], torso)
            fa = self.node("forearm_" + s, j["elbow"], ua)
            palm = self.node("palm_" + s, j["wrist"], fa)
            self.node("fingers_" + s, j["knuckle"], palm)

    def node(self, name, pivot, parent=None):
        n = Node(name, pivot, parent)
        self.n[name] = n
        return n

    def __getitem__(self, name):
        return self.n[name]

    # ------------------------------------------------------------ caps
    def caps(self, waist_r=(0.22, 0.17), waist_lo=0.80, waist_hi=0.93, shoulder_r=0.095, shoulder_in=0.05,
             arm_ball=0.11, wrist_r=0.08, wrist_gap=0.055, finger_r=0.075, motif="star", finger_top=0.024,
             finger_wide=1.0, waist_at=(0.0, 0.0), arm_at=(0.0, 0.0), seam_on=None, laces=()):
        """Sizes of the arms and hands may differ by side. arm_at: how far out and up from the joint the ball of the shoulder
        sits, whose cut face this is. seam_on: what the seam lies on, if the torso is too broad for it to be
        found (see seam). laces: the thread goes on up the back, through these (x, z)."""
        def cap(name, parent, pivot, centre, normal, radius, turn=0.0, **kw):
            node = self.node(name, pivot, self.n[parent])
            node.add([g.rot("Z", turn, centre) for g in cap_disc(centre, normal, radius, motif=motif, **kw)])

        w = Vector((0, 0, self.waist))
        sx, sy = waist_r[0] / max(waist_r), waist_r[1] / max(waist_r)
        cap("cap_waist_pelvis", "pelvis", w, (0, 0, waist_hi), (0, 0, 1), max(waist_r), sx=sx, sy=sy,
            depth=0.09, seg=14)
        cap("cap_waist_torso", "torso", w, (waist_at[0], waist_at[1], waist_lo), (0, 0, -1), max(waist_r), sx=sx, sy=sy,
            depth=0.05, seg=14)
        for s, k in SIDES:
            j = self.j[s]
            sh = j["shoulder"]
            r, ball = _by_side(shoulder_r, s), _by_side(arm_ball, s)
            cap("cap_shoulder_%s_torso" % s, "torso", sh, sh + Vector((-k * _by_side(shoulder_in, s), 0, 0.01)),
                (k, 0, 0.45), r, depth=0.07)
            n = Vector((-k * 0.75, 0, 0.66)).normalized()
            cap("cap_shoulder_%s_arm" % s, "upper_arm_" + s, sh, sh + Vector((k * arm_at[0], 0, arm_at[1])) + n * (ball + 0.008), n, r, depth=ball * 0.7)
            wr, kn = j["wrist"], j["knuckle"]
            r, gap = _by_side(wrist_r, s), _by_side(wrist_gap, s)
            cap("cap_wrist_%s_arm" % s, "forearm_" + s, wr, wr + Vector((0, 0, -gap)), (0, 0, -1), r)
            cap("cap_wrist_%s_hand" % s, "palm_" + s, wr, wr + Vector((0, 0, gap)), (0, 0, 1), r)
            r, wide = _by_side(finger_r, s), _by_side(finger_wide, s)
            cap("cap_fingers_%s_palm" % s, "palm_" + s, kn, kn + Vector((0, 0, -0.024)), (0, 0, -1), r, turn=k * 38, sy=wide)
            cap("cap_fingers_%s_fingers" % s, "fingers_" + s, kn, kn + Vector((0, 0, _by_side(finger_top, s))), (0, 0, 1),
                r, turn=k * 38, sy=wide)
            self.hip(s, k, cap)
        self.seam(worn=seam_on, laces=laces)

    def seam(self, top=0.97, low=0.866, seg=16, worn=None, laces=()):
        """A strip round the waist and a thick zigzag of thread over it, for a torso on another kind's legs. It lies on
        whatever the torso wears there, and at its lower edge it is wide enough for the broadest hips (HIPS), so a
        narrow waist gets a short skirt that covers the step. Shown only on mixed bodies. Whoever is so deep in the
        chest that his back hides his waist from the camera of the game, which looks down from behind, has laces up it, and
        so has whoever carries something in front of it."""
        found, worn = worn is None, list(worn or ())
        for g in self.n["torso"].geos if found else ():
            xs, ys = [v.x for v in g.verts], [v.y for v in g.verts]
            if min(xs) < -0.12 and max(xs) > 0.12 and min(ys) < -0.08 and max(ys) > 0.08 and max(map(abs, xs + ys)) < 0.4 \
                    or all(math.hypot(x, y) < 0.3 for x, y in zip(xs, ys)):
                worn.append(g)  # round the body or flat against it; not the drum, not the needle
        tree = _bvh(worn)

        def at(a, zz, out):
            d = Vector((math.cos(a), math.sin(a), 0))
            hit = tree.ray_cast(Vector((0, 0, zz)) + d * 0.5, -d, 0.5)[0]
            r = math.hypot(hit.x, hit.y) if hit is not None else 0.0
            t = min(max((top - zz) / (top - low), 0.0), 1.0)
            wide = t / math.hypot(d.x / HIPS[0], d.y / HIPS[1])
            return d * (max(r, wide) + out) + Vector((0, 0, zz))

        node = Node("seam_waist", (0, 0, self.waist), self.n["torso"], cap=True)
        self.n["seam_waist"] = node
        angles = [2 * math.pi * i / seg for i in range(seg)]
        rows = [[at(a, zz, out) for a in angles] for zz, out in ((top + 0.03, 0.004), (top - 0.03, 0.012), (low - 0.03, 0.01))]
        strip = dict(ao=0.0, grad=False, occlude=False, mat="cloth", sharp=70)
        for r, way in ((rows, 1), (rows[1:], -1)):
            g = sheet(r, [PAL["ink"]] * (len(r) - 1), light=[1.1, 1.0, 0.8][-len(r):] if way > 0 else [0.5, 0.5], closed=True)
            node.add(facing(g, lambda p, way=way: Vector((p.x, p.y, 0)) * way).set(**strip))
        rnd = random.Random(3)
        pts = [at(a, (top if i % 2 else low) + rnd.uniform(-0.01, 0.01), 0.026) for i, a in enumerate(angles)]
        thread = tube(pts + pts[:1], 0.027, seg=8, round_ends=(False, False), color=PAL["thread"])
        node.add(thread.lit(lambda v, n: 0.85 + 0.2 * n.z).set(**strip))
        if laces:
            # On whatever is outermost there, and once more half-way, so that they go round the back and not through it.
            worn, up = _bvh(self.n["torso"].geos), []
            half = [((a[0] + b[0]) / 2, (a[1] + b[1]) / 2) for a, b in zip(laces, laces[1:])]
            for x, z in sorted(list(laces) + half, key=lambda at: at[1]):
                hit, normal = worn.ray_cast(Vector((x, 2.0, z)), Vector((0, -1, 0)), 3.0)[:2]
                up.append(hit + normal * 0.022)
            lace = tube(up, 0.03, seg=8, end_rings=1, color=PAL["thread"])
            node.add(lace.lit(lambda v, n: 0.85 + 0.2 * n.z).set(**strip))

    def hip(self, s, k, cap):
        """The cut top of one leg, for when it hops about alone: a face that looks up and a little inwards, down in
        what is left of the trouser leg. The face lies inside the pelvis; the rag is wider and only shows with it."""
        hip, leg = self.j[s]["hip"], self.n["thigh_" + s].geos[0]
        r = max(math.hypot(v.x - hip.x, v.y - hip.y) for v in leg.verts if abs(v.z - hip.z) < 0.02)
        n = Vector((-k * 0.3, 0, 1)).normalized()
        at = hip + n * (r + 0.006)
        name = "cap_hip_" + s
        cap(name, "thigh_" + s, hip, at, n, r * 0.92, depth=r * 0.5)
        rnd, seg = random.Random(ord(s)), 11
        side = Vector((0, 1, 0)).cross(n)
        low, rim, inner = [], [], []
        for i in range(seg):
            a = 2 * math.pi * i / seg
            out = Vector((math.cos(a), math.sin(a), 0))
            tilted = side * math.cos(a) + Vector((0, math.sin(a), 0))
            up = rnd.uniform(0.035, 0.075) if i % 2 else rnd.uniform(-0.03, 0.0)
            low.append(hip + out * (r + 0.004) + Vector((0, 0, r * 0.1)))
            rim.append(at + tilted * r * (1.24 if i % 2 else 1.1) + n * up)
            inner.append(at + tilted * r * 0.9 - n * 0.012)
        for rows, light, way in (((rim, low), [1.3, 0.92], 1), ((rim, inner), [0.75, 0.3], -1)):
            g = sheet(rows, [leg.colors[0]], light=light, closed=True)
            facing(g, lambda p, way=way: Vector((p.x - at.x, p.y - at.y, 0)) * way)
            self.n[name].add(g.set(ao=0.0, occlude=False, mat="cloth", sharp=70))
            self.rags.append(g)

    # ------------------------------------------------------------ limbs
    def arm(self, s, sleeve, forearm_colour, r=(0.105, 0.078, 0.07), seg=12):
        j = self.j[s]
        sh, el, wr = j["shoulder"], j["elbow"], j["wrist"]
        upper = tube([sh, sh.lerp(el, 0.5), el], [r[0], (r[0] + r[1]) / 2, r[1]], seg=seg, color=sleeve)
        self.n["upper_arm_" + s].add(upper)
        lower = tube([el, el.lerp(wr, 0.55), wr], [r[1], r[1] * 1.04, r[2]], seg=seg, color=forearm_colour)
        self.n["forearm_" + s].add(lower)
        return upper, lower

    def hand(self, s, skin, scale=1.0, reach=1.0, splay=1.0):
        """A big hand that says things: a broad palm, a thumb held away from it, and three crooked
        fingers, thick at the knuckles, spread like a rake. reach stretches the fingers."""
        k = 1 if s == "l" else -1
        j = self.j[s]
        wr, kn = j["wrist"], j["knuckle"]
        palm, fingers = self.n["palm_" + s], self.n["fingers_" + s]
        n_palm, n_fing = len(palm.geos), len(fingers.geos)
        scale *= 1.1
        nail = mix(skin, PAL["stain"], 0.6)

        def knuckled(pts, radii):
            """A finger: swollen joints, a shade under each, a pale nail on the back of the tip."""
            f = tube(pts, [r * scale for r in radii], seg=11, end_rings=1, color=skin)
            tip, back = pts[-1], Vector((k, 0, 0.25)).normalized()
            f.paint(lambda c, n: nail if (c - tip).length < 0.036 * scale and n.dot(back) > 0.35 else None)
            base = pts[0]
            return f.lit(lambda v, n: 1.06 - 0.22 * min((v - base).length / 0.16, 1.0) - 0.12 * max(-n.x * k, 0.0))

        c = wr.lerp(kn, 0.56)
        heel = blob((0.074 * scale, 0.108 * scale, 0.088 * scale), c, e_lat=0.75, e_lon=0.8, seg=16, rings=8, color=skin)
        # wider at the knuckles than at the wrist, hollow on the inside
        heel.deform(lambda v: Vector((v.x + (0.022 * k * max(1 - abs(v.y - c.y) / 0.1, 0.0) if (v.x - c.x) * k < 0 else 0.0),
                                      c.y + (v.y - c.y) * (1.0 + 0.9 * (c.z - v.z)), v.z)))
        palm.add(heel.set(join="hand"))
        thumb = [c + Vector((-k * 0.01, -0.07, 0.035)) * scale, c + Vector((-k * 0.026, -0.128, 0.012)) * scale,
                 c + Vector((-k * 0.034, -0.168, -0.045)) * scale, c + Vector((-k * 0.05, -0.172, -0.092)) * scale]
        palm.add(knuckled(thumb, [0.046, 0.04, 0.042, 0.03]).set(join="hand"))
        for dy, ln, rad, lean in ((-0.078, 0.118, 0.041, -0.36), (0.002, 0.142, 0.044, 0.04), (0.082, 0.112, 0.038, 0.42)):
            a = kn + Vector((0, dy, 0.004)) * scale
            ln *= reach
            lean *= splay
            b = a + Vector((k * 0.016, lean * ln * 0.5, -ln * 0.46)) * scale
            m = b + Vector((-k * 0.006, lean * ln * 0.34, -ln * 0.36)) * scale
            tip = m + Vector((-k * 0.034, lean * ln * 0.05, -ln * 0.2)) * scale
            fingers.add(knuckled([a, b, m, tip], [rad, rad * 1.06, rad * 0.94, rad * 0.7]).set(join="hand"))
        for g in palm.geos[n_palm:] + fingers.geos[n_fing:]:
            g.rot("Z", k * 38, wr)

    def sleeve(self, s, cloth, r=(0.118, 0.1, 0.094), upto=1.0, end=None, folds=0.08, seg=18):
        """A jacket sleeve in two halves that share a round elbow. The cloth pulls into creases there,
        and the ball of the elbow itself stays smooth. Returns the lower half, open at `upto` of the forearm."""
        k = 1 if s == "l" else -1
        j = self.j[s]
        sh, el, wr = j["shoulder"], j["elbow"], j["wrist"]
        ax, at = along(sh, el)
        up = tube([sh.lerp(el, t) for t in (0, 0.25, 0.5, 0.75, 1.0)],
                  [r[0], r[0] * 0.98, (r[0] + r[1]) / 2, r[1] * 1.02, r[1]], seg=seg, color=cloth)
        drape(up, ax, lambda v, a: math.sin(at(v) * 13 + 1.7 * math.cos(a + 0.9) * k),
              lambda v: folds * min(max(at(v) * 1.3 - 0.15, 0.0), max((1.12 - at(v)) * 5, 0.0), 1.0), dark=0.5)
        self.n["upper_arm_" + s].add(up.set(join="arm", sharp=80))
        stop = el.lerp(wr, upto)
        end = end or r[2]
        low = tube([el.lerp(stop, t) for t in (0, 0.22, 0.45, 0.7, 1.0)],
                   [r[1], r[1] * 1.02, (r[1] + r[2]) / 2, r[2], end], seg=seg, color=cloth, round_ends=(True, False))
        ax2, at2 = along(el, stop)
        drape(low, ax2, lambda v, a: math.sin(at2(v) * 12 + 1.7 * math.cos(a + 0.9) * k + 1.0),
              lambda v: folds * min(max(1.15 - at2(v) * 0.8, 0.0), max((at2(v) + 0.05) * 5, 0.0), 1.0), dark=0.5)
        self.n["forearm_" + s].add(mouth(low, common._n(seg), (0, 0, 1), 0.05, shade(cloth, 0.45), shrink=0.75))
        self.n["forearm_" + s].add(low.set(join="arm", sharp=80))
        return low

    # ------------------------------------------------------------ head
    def head(self, skull, tilt=-14.0, roll=0.0, variant=0):
        """skull: Geo in world space (untilted). Returns a Face helper. Variants 1 and 2 are the other
        heads of a kind: head_1 and head_2, with eyelids and jaws of their own."""
        suffix = "_%d" % variant if variant else ""
        head = self.n["head"]
        if variant:
            head = self.node("head" + suffix, head.pivot, self.n["torso"])
        head.variant = variant
        return Face(self, skull, tilt, roll, suffix)

    def finish(self, name, slots, expect=9900):
        """slots: the colours of this kind's cloth, (main, second, trim), each a tuple of names in PAL.
        The first name of each is what outfits.json lists as today's colour."""
        nodes = list(self.n.values())
        for n in nodes:
            for g in n.geos:
                if g.mat is None:
                    g.mat = surface(g)
                if not n.cap and g.grad and g.ao > 0.3:
                    paint_light(g)
        outfits = json.loads((HERE / "outfits.json").read_text())[name[len("zombie_"):]]
        for slot, names in enumerate(slots):
            want, got = [round(v, 4) for v in PAL[names[0]][:3]], outfits[0][slot]
            assert max(abs(a - b) for a, b in zip(want, got)) < 2e-4, "outfits.json %s slot %d: %s" % (name, slot + 1, want)
        slot_of = _slot_of(slots)
        for g in self.rags:  # they follow the outfit, like the trousers they came from
            g.slot = slot_of(g.colors[0])
            g.colors = [tuple(a * b for a, b in zip(c, RAG_TINT)) + (c[3],) for c in g.colors]
        build(nodes, cull=True, slot_of=slot_of)
        tris = common.triangle_count()
        heads = [common.triangle_count([n.obj for n in nodes if n.variant == v and n.geos and not n.cap])
                 for v in range(3)]
        ends = common.triangle_count([n.obj for n in nodes if n.name.startswith("cap_")])
        print("%s: %d triangles (limit %d), heads %s, drawn at most %d"
              % (name, tris, expect, heads, tris - sum(heads) + max(heads) - ends))
        export_glb(str(ROOT / "app" / "assets" / "models" / (name + ".glb")))
        save_blend(str(HERE / (name + ".blend")))


def _slot_of(slots):
    """The cloth slot of a face colour: a slot colour, lighter or darker, and nothing else."""
    named = {c[:3] for c in PAL.values()}
    mine = [(PAL[n][:3], k + 1) for k, names in enumerate(slots) for n in names]
    mine_set = {c for c, _ in mine}

    def slot(c):
        rgb = tuple(c[:3])
        if rgb in named and rgb not in mine_set:
            return 0
        for base, k in mine:
            f = sum(a * b for a, b in zip(rgb, base)) / sum(b * b for b in base)
            if 0.25 < f < 1.6 and max(abs(a - f * b) for a, b in zip(rgb, base)) < 0.004:
                return k
        return 0

    return slot


def ring(row, seg, grow=0.0, start=0.0, turn=360.0, square=1.0):
    """Points round a body at one height, anticlockwise from above, from `start` degrees on (0 is its left, 270 its front).
    row: height, middle x and y, half width, depth in front, depth behind. square below 1 makes it boxier."""
    zz, cx, cy, rx, front, back = row
    out = []
    for i in range(seg):
        a = math.radians(start + turn * ((i + 0.5) / seg if turn == 360.0 else i / (seg - 1)))
        c, s = (math.copysign(abs(v) ** square, v) for v in (math.cos(a), math.sin(a)))
        out.append(Vector((cx + (rx + grow) * c, cy + ((back if s > 0 else front) + grow) * s, zz)))
    return out


def trunk(rows, seg, color, square=1.0):
    """A closed body through rings, listed from the bottom up."""
    seg = common._n(seg)
    rings = [ring(r, seg, square=square) for r in rows]
    faces = [[j * seg + i, j * seg + (i + 1) % seg, (j + 1) * seg + (i + 1) % seg, (j + 1) * seg + i]
             for j in range(len(rows) - 1) for i in range(seg)]
    faces += [list(range(seg))[::-1], [(len(rows) - 1) * seg + i for i in range(seg)]]
    return Geo([v for r in rings for v in r], faces, color)


class Face:
    """Places features on the skull; everything is tilted up together at the neck."""

    def __init__(self, z, skull, tilt, roll=0.0, suffix=""):
        self.z = z
        self.suffix = suffix
        self.tree = _bvh([skull])
        self.head = z["head" + suffix]
        self.pivot = self.head.pivot
        self.size, self.off = z.head_at[0], Vector(z.head_at[1])
        self.m = Matrix.Rotation(math.radians(roll), 3, "Y") @ Matrix.Rotation(math.radians(tilt), 3, "X")
        self.add(skull, ao=0.35)

    def world(self, p):
        return self.m @ ((Vector(p) - self.pivot) * self.size) + self.pivot + self.off

    def tilted(self, g):
        return g.deform(self.world)

    def add(self, *geos, node=None, **kw):
        node = node or self.head
        for g in geos:
            if isinstance(g, (list, tuple)):
                self.add(*g, node=node, **kw)
            else:
                if kw:
                    g.set(**kw)
                node.add(self.tilted(g))

    def surf(self, x, zz, out=0.0):
        """Point on the (untilted) front of the skull at (x, z), pushed out along -Y."""
        hit = self.tree.ray_cast(Vector((x, -3, zz)), Vector((0, 1, 0)))[0]
        if hit is None:
            hit = Vector((x, 0, zz))
        return hit + Vector((0, -out, 0))

    def eye(self, s, centre, r, lid_colour, iris=None, pupil=0.34, look=(0.0, 0.0), lid=0.45, lid_tilt=0.0):
        """Ball eye with pupil; the eyelid is its own node pivoting at the eye centre.
        lid = fraction of the eye radius where the lid's lower edge sits (1 = fully open)."""
        c = Vector(centre)
        self.add(sphere(r, c, seg=15, rings=9, color=PAL["ivory"]), ao=0.15, grad=False, mat="lacquer")
        # pupils look forward and up, so they read from the gameplay camera
        d = Vector((look[0], -1.0, 0.22 + look[1])).normalized()

        def disc(rad, lift, colour):
            g = blob((rad, rad, rad * 0.34), (0, 0, 0), seg=12, rings=6, color=colour)
            q = Vector((0, 0, 1)).rotation_difference(d).to_matrix()
            g.deform(lambda v: q @ v + c + d * lift)
            self.add(g.set(ao=0.0, grad=False, occlude=False))

        if iris:
            disc(r * pupil * 1.75, r * 0.93, iris)
        disc(r * pupil, r * 1.0, PAL["pupil"])
        g = blob((r * 0.13, r * 0.13, r * 0.13), c + d * (r * 1.08) + Vector((r * 0.14, -0.002, r * 0.15)), seg=6,
                 rings=4, color=(1, 1, 1, 0.5))
        self.add(g, ao=0.0, occlude=False)
        # lid: a dome over the top of the eye
        name = "eyelid_" + s + self.suffix
        node = self.z.node(name, self.world(c), self.head)
        rr = r * 1.13
        dome = sphere(rr, (0, 0, 0), seg=16, rings=12, color=lid_colour)
        dome.deform(lambda v: Vector((v.x, v.y, max(v.z, rr * lid))))
        dome.rot("X", 14).rot("Y", lid_tilt).move(c)
        self.add(dome, node=node, ao=0.2)

    def brow(self, x0, x1, z0, z1, r, colour, out=0.02, arch=0.02):
        xs = [x0, (x0 + x1) / 2, x1]
        zs = [z0, (z0 + z1) / 2 + arch, z1]
        pts = [self.surf(x, zz, out) for x, zz in zip(xs, zs)]
        self.add(tube(pts, [r * 0.75, r, r * 0.75], seg=8, color=colour), ao=0.0)

    def ears(self, z, x, skin, inner, size=(0.05, 0.075, 0.1), angles=(18, -12)):
        for k, ang in ((1, angles[0]), (-1, angles[1])):
            e = blob(size, (0, 0, 0), seg=12, rings=8, color=skin)
            e.paint(lambda c, n, k=k: inner if (n.y < -0.55 and abs(c.y) > size[1] * 0.45
                                                 and abs(c.z) < size[2] * 0.6) else None)
            e.rot("Z", k * 22).rot("Y", k * ang).move((k * x, 0.03, z))
            self.add(e, ao=0.4)

    def grin(self, width, zz, curve, thick, teeth_top=(), skew=0.0, depth=0.035):
        """A wide dark crescent with upper teeth. teeth_top: (x, w, h) list."""
        pts, rad = [], []
        for i in range(9):
            t = i / 8 * 2 - 1
            x = t * width
            z = zz + curve * t * t + skew * t
            pts.append(self.surf(x, z, 0.004))
            h = thick * (1 - 0.82 * t * t)
            rad.append((depth, max(h, 0.01)))
        self.add(tube(pts, rad, seg=10, color=PAL["mouth"]), ao=0.0, grad=False)
        for x, w, h in teeth_top:
            t = x / width
            z = zz + curve * t * t + skew * t + thick * (1 - 0.82 * t * t) - h * 0.45
            p = self.surf(x, z, depth + 0.004)
            self.add(box((w, 0.035, h), p, bevel=0, color=PAL["stain"]), ao=0.15)

    def jaw(self, hinge_z, centre_z, radii, skin, teeth=(), y_front=None, tongue=False):
        """Separate lower jaw: chunky chin with a lip and tusky lower teeth."""
        node = self.z.node("jaw" + self.suffix, self.world((0, 0.0, hinge_z)), self.head)
        front = self.surf(0, centre_z + radii[2] * 0.5).y if y_front is None else y_front
        cy = front + radii[1] - 0.055
        chin = blob(radii, (0, cy, centre_z), e_lat=0.85, e_lon=0.85, seg=16, rings=10, color=skin)
        self.add(chin, node=node, ao=0.4)
        lip = []
        for i in range(7):
            t = i / 6 * 2 - 1
            lip.append(Vector((t * radii[0] * 0.82, cy - radii[1] * (0.93 - 0.42 * t * t),
                               centre_z + radii[2] * 0.66 + 0.025 * t * t)))
        self.add(tube(lip, [0.018, 0.024, 0.027, 0.028, 0.027, 0.024, 0.018], seg=8, color=self.z.lip),
                 node=node, ao=0.1)
        for x, w, h in teeth:
            t = x / (radii[0] * 0.82)
            p = Vector((x, cy - radii[1] * (0.93 - 0.42 * t * t) - 0.012, centre_z + radii[2] * 0.66 + h * 0.42))
            self.add(box((w, 0.035, h), p, bevel=0, color=PAL["stain"]), node=node, ao=0.15)
        if tongue:
            self.add(blob((0.055, 0.06, 0.022), (0.035, cy - radii[1] * 0.78, centre_z + radii[2] * 0.82),
                          seg=10, rings=6, color=PAL["brick"]), node=node, ao=0.1)


# ---------------------------------------------------------------- the other heads

def head_kit(z, variant, skin, dark, detail=0.42, radii=(0.285, 0.255, 0.265), centre=(0.0, -0.03, 1.458),
             e=(0.92, 0.94), chin=0.0, tilt=-16.0, roll=0.0, eyes=(0.105, 1.502, 0.082), lids=(0.45, 0.45),
             lid_tilt=8.0, pupil=0.3, brows=(1.595, 1.6, 0.022), brow_colour="ink", nose=(0.05, 1.43),
             grin=(0.16, 1.328, 0.05, 0.042), teeth=((-0.035, 0.05, 0.05), (0.04, 0.045, 0.045)),
             jaw=(1.36, 1.252, (0.185, 0.165, 0.082)), ears=(1.46, (0.045, 0.065, 0.09)), lift=0.0):
    """A whole head from a few numbers: variant 0 is `head`, 1 and 2 are `head_1` and `head_2`.
    chin above 0 narrows the lower face, below 0 makes jowls. lift moves every height, for a neck that is
    not at 1.17. Hair and hats are the caller's."""
    before = common.DETAIL
    common.DETAIL = detail
    skin, dark = PAL[skin] if isinstance(skin, str) else skin, PAL[dark] if isinstance(dark, str) else dark
    centre = (centre[0], centre[1], centre[2] + lift)
    eyes, nose = (eyes[0], eyes[1] + lift, eyes[2]), (nose[0], nose[1] + lift)
    brows, grin = (brows[0] + lift, brows[1] + lift, brows[2]), (grin[0], grin[1] + lift, grin[2], grin[3])
    jaw, ears = (jaw[0] + lift, jaw[1] + lift, jaw[2]), (ears[0] + lift, ears[1])
    cz = centre[2]
    skull = blob(radii, centre, e_lat=e[0], e_lon=e[1], seg=28, rings=17, color=skin)
    skull.deform(lambda v: Vector((v.x * (1.0 - chin * min(max((cz - v.z) / radii[2], 0.0), 1.0)), v.y, v.z)))
    f = z.head(skull, tilt=tilt, roll=roll, variant=variant)
    ex, ez, er = eyes
    for s, k, lid in (("l", 1, lids[0]), ("r", -1, lids[1])):
        f.eye(s, f.surf(k * ex, ez, -0.3 * er), er, dark, pupil=pupil, look=(-k * 0.05, 0.0), lid=lid,
              lid_tilt=k * lid_tilt)
    z0, z1, br = brows
    for k in (-1, 1):
        f.brow(*((0.035, 0.19, z0, z1) if k > 0 else (-0.19, -0.035, z1, z0)), br, PAL[brow_colour], arch=0.012, out=0.012)
    size, nz = nose
    f.add(blob((size, size * 1.15, size * 0.95), f.surf(0, nz, size * 0.4), seg=12, rings=8,
               color=mix(skin, PAL["brick"], 0.35)), ao=0.3)
    gw, gz, gc, gt = grin
    f.grin(gw, gz, gc, gt, teeth_top=teeth)
    f.jaw(jaw[0], jaw[1], jaw[2], skin)
    ez_, es = ears
    f.ears(ez_, radii[0] + 0.006, skin, dark, size=es, angles=(22, -12))
    common.DETAIL = before
    return f


def crown(f, x, y):
    """The top of the head at (x, y), before tilting."""
    hit = f.tree.ray_cast(Vector((x, y, 3)), Vector((0, 0, -1)))[0]
    return hit if hit is not None else Vector((x, y, 1.6))


def shell(f, colour, low, grow=1.07, radii=(0.285, 0.255, 0.265), centre=(0.0, -0.03, 1.458), seg=18, rings=11):
    """A cap of cloth or hair over the skull, cut off below low(x, y)."""
    g = blob(tuple(r * grow for r in radii), centre, e_lat=0.92, e_lon=0.94, seg=seg, rings=rings, color=colour)
    return g.deform(lambda v: Vector((v.x, v.y, max(v.z, low(v.x, v.y - centre[1])))))


def round_the_head(f, zz, out=0.008, n=16, dip=0.02, cy=-0.02):
    """Points on the skull all the way round at about height zz, anticlockwise from the right ear's opposite."""
    pts = []
    for i in range(n + 1):
        a = 2 * math.pi * i / n
        d = Vector((math.cos(a), math.sin(a), 0))
        hit = f.tree.ray_cast(Vector((0, cy, zz + dip * d.y)) + d * 2, -d)[0]
        pts.append((hit if hit is not None else Vector((0, cy, zz)) + d * 0.28) + d * out)
    return pts
