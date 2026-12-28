"""Pictures of what the try-out adds: single legs, the Stitcher, mixed bodies. At the size they have on a phone, from the
game's camera, tinted as the game tints them; and the same in grey.

usage: blender -b -t 2 --factory-startup --python art/characters/tryout.py -- whole|legs|stitcher|mixtures|waists
Writes tryout_<what>.png into SEV_OUT, or docs/local/arena/tryout. SEV_BLENDS: where the models come from.
`waists` also prints how torsos and legs of all kinds fit there, and fails if one of the five does not.

-- line|outlines|parts|mixed|floors|owner: the pictures of the five that stay, as five_<what>.png
"""
import json
import math
import os
import random
import sys
from pathlib import Path

import bpy
import numpy as np
from mathutils import Euler, Matrix, Vector
from mathutils.bvhtree import BVHTree

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE.parent / "lib"))
import common  # noqa: E402

OUT = Path(os.environ.get("SEV_OUT", ROOT / "docs" / "local" / "arena" / "tryout"))
BLENDS = Path(os.environ.get("SEV_BLENDS", HERE))
WHAT = sys.argv[sys.argv.index("--") + 1]
KINDS = [k for k in ("shuffler", "sprinter", "boxer", "hugger", "drummer", "stitcher", "rammer", "lobber") if (BLENDS / ("zombie_%s.blend" % k)).exists()]
OUTFITS = json.loads((HERE / "outfits.json").read_text())
TILT, DIST = 60.0, 15.2  # as in lineup.py
PX_PER_M = 1080 / (2 * DIST * math.tan(math.radians(20.5)))

# crates/sev-stage/src/paint.rs: a whole one, a loose part, an end face half a second after the cut
WHOLE = (0.98, 0.90, 0.98)
LOOSE = tuple(a * b for a, b in zip(WHOLE, (0.46, 0.52, 0.62)))
CAP = (0.40, 0.23, 0.28)

LEG = {s: {"thigh_" + s, "shin_" + s, "foot_" + s} for s in "lr"}
ARM = {s: {"upper_arm_" + s, "forearm_" + s} for s in "lr"}
HAND = {s: {"palm_" + s, "fingers_" + s} for s in "lr"}
PELVIS = {"pelvis"}
TORSO = {"torso", "head", "eyelid_l", "eyelid_r", "jaw"}
PAIR = PELVIS | LEG["l"] | LEG["r"]
UPPER = TORSO | ARM["l"] | ARM["r"] | HAND["l"] | HAND["r"]
ALL = UPPER | PAIR
# an end face: the node it belongs to, and the one whose absence shows it
CAPS = {"cap_waist_pelvis": ("pelvis", "torso"), "cap_waist_torso": ("torso", "pelvis")}
for s_, o_ in (("l", "r"), ("r", "l")):
    CAPS["cap_hip_" + s_] = ("thigh_" + s_, "thigh_" + o_)
    CAPS["cap_shoulder_%s_torso" % s_] = ("torso", "upper_arm_" + s_)
    CAPS["cap_shoulder_%s_arm" % s_] = ("upper_arm_" + s_, "torso")
    CAPS["cap_wrist_%s_arm" % s_] = ("forearm_" + s_, "palm_" + s_)
    CAPS["cap_wrist_%s_hand" % s_] = ("palm_" + s_, "forearm_" + s_)
    CAPS["cap_fingers_%s_palm" % s_] = ("palm_" + s_, "fingers_" + s_)
    CAPS["cap_fingers_%s_fingers" % s_] = ("fingers_" + s_, "palm_" + s_)

# ---------------------------------------------------------------- stage
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
world = bpy.data.worlds.new("dusk")
scene.world = world
world.use_nodes = True
bg = world.node_tree.nodes["Background"]
bg.inputs["Color"].default_value = (0.30, 0.27, 0.62, 1)
bg.inputs["Strength"].default_value = 0.85
for name_, elevation, azimuth, strength, colour in (("key", 52, -32, 2.7, (1.0, 0.86, 0.66)),
                                                    ("rim", 30, 145, 2.0, (0.55, 0.75, 1.0))):
    light = bpy.data.lights.new(name_, "SUN")
    light.energy, light.color, light.angle = strength, colour, math.radians(12)
    ob = bpy.data.objects.new(name_, light)
    scene.collection.objects.link(ob)
    ob.rotation_euler = (math.radians(90 - elevation), 0, math.radians(azimuth))
floor_mesh = bpy.data.meshes.new("floor")
floor_mesh.from_pydata([(-30, -30, -0.001), (30, -30, -0.001), (30, 30, -0.001), (-30, 30, -0.001)], [], [[0, 1, 2, 3]])
floor = bpy.data.objects.new("floor", floor_mesh)
scene.collection.objects.link(floor)
fm = bpy.data.materials.new("floor")
fm.use_nodes = True
fm.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = common.PAL["paving"]
fm.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = 0.9
floor_mesh.materials.append(fm)
scene.render.engine = "BLENDER_EEVEE_NEXT"
scene.eevee.taa_render_samples = 12
scene.eevee.use_shadows = True
scene.render.threads_mode = "FIXED"
scene.render.threads = 2
scene.view_settings.view_transform = "Standard"
cam = bpy.data.cameras.new("cam")
camera = bpy.data.objects.new("cam", cam)
scene.collection.objects.link(camera)
scene.camera = camera
STAGE = {"floor", "key", "rim", "cam"}


def figure(kind, parts=ALL, x=0.0, y=0.0, yaw=0.0, head=0, outfit=0, pose=None, tip=(0, 0, 0), seam=False, stand=False, centre=False):
    """Stand one piece on the floor, or leave it at its height as half of a whole one (stand). centre: its middle over (x, y), and not its waist.
    pose: degrees for each joint; tip: how the whole thing lies, in degrees."""
    with bpy.data.libraries.load(str(BLENDS / ("zombie_%s.blend" % kind))) as (src, dst):
        dst.objects = list(src.objects)
    objs = {}
    for o in dst.objects:
        scene.collection.objects.link(o)
        objs[o.name.split(".")[0]] = o
    whole = stand or ("torso" in parts and "pelvis" in parts)
    shown = []
    for base, o in objs.items():
        stem, variant = (base[:-2], int(base[-1])) if base[-2:] in ("_1", "_2") else (base, 0)
        if base in CAPS:
            own, other = CAPS[base]
            on, tint = own in parts and other not in parts and not (stand and "waist" in base), CAP
        elif base == "seam_waist":
            on, tint = seam, WHOLE
        else:
            on, tint = stem in parts and (stem not in ("head", "eyelid_l", "eyelid_r", "jaw") or variant == head), WHOLE if whole else LOOSE
        o.hide_render = not on
        if o.type != "MESH" or not on:
            continue
        shown.append(o)
        me = o.data = o.data.copy()
        col, uv = me.color_attributes["Col"].data, me.uv_layers["slot"].data
        for i in range(len(col)):
            slot, c = round(uv[i].uv.x * 4), col[i].color
            k = [a / b for a, b in zip(OUTFITS[kind][outfit][slot - 1], OUTFITS[kind][0][slot - 1])] if slot else (1, 1, 1)
            col[i].color = (*(min(c[n] * k[n] * tint[n], 1.0) for n in range(3)), c[3])
    for base, o in objs.items():
        if base in (pose or {}):
            o.rotation_euler = [math.radians(a) for a in pose[base]]
    bpy.context.view_layer.update()
    pts = [o.matrix_world @ v.co for o in shown for v in o.data.vertices]
    mid = Vector() if "torso" in parts or "pelvis" in parts else sum(pts, Vector()) / len(pts)
    turn = Matrix.Rotation(math.radians(yaw), 4, "Z") @ Euler([math.radians(a) for a in tip]).to_matrix().to_4x4()
    low = 0.0 if stand else min((turn @ (p - mid)).z for p in pts)
    if centre:
        for k in (0, 1):
            at = [(turn @ (p - mid))[k] for p in pts]
            x, y = (x - (min(at) + max(at)) / 2, y) if k == 0 else (x, y - (min(at) + max(at)) / 2)
    m = Matrix.Translation((x, y, -low)) @ turn @ Matrix.Translation(-mid)
    for o in objs.values():
        if o.parent is None:
            o.matrix_world = m @ o.matrix_world
    return objs


STRIDE = {"thigh_l": (-45, 0, 0), "shin_l": (30, 0, 0), "thigh_r": (40, 0, 0), "shin_r": (20, 0, 0)}


def clear():
    for o in list(scene.objects):
        if o.name not in STAGE:
            bpy.data.objects.remove(o)
    bpy.ops.outliner.orphans_purge(do_recursive=True)


def shot(width_m, height_m, scale, tilt=TILT, mid=0.7, black=False, far=DIST):
    """As in lineup.py: a piece of the picture plane through the figures' middles, at `scale` times phone size.
    black: outlines on light grey and nothing else. far: from further off, so that a large sheet shows all its figures from the same angle."""
    e, t = math.radians(tilt), Vector((0, 0, mid))
    camera.location = t + Vector((0, -math.cos(e), math.sin(e))) * far
    camera.rotation_euler = (t - camera.location).to_track_quat("-Z", "Y").to_euler()
    cam.sensor_fit = "VERTICAL"
    cam.angle_y = 2 * math.atan(height_m / 2 / far)
    scene.render.resolution_x, scene.render.resolution_y = round(width_m * PX_PER_M * scale), round(height_m * PX_PER_M * scale)
    path = Path(bpy.app.tempdir) / "shot.png"
    scene.render.filepath = str(path)
    scene.render.film_transparent = floor.hide_render = black
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(str(path))
    w, h = img.size
    a = np.empty(w * h * 4, dtype=np.float32)
    img.pixels.foreach_get(a)
    bpy.data.images.remove(img)
    a = a.reshape(h, w, 4)[::-1].copy()
    if black:
        a[..., :3] = (1 - a[..., 3:4]) * 0.86
    a[..., 3] = 1
    return a


def grey(a):
    y = a[..., :3] @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
    return np.stack([y, y, y, np.ones_like(y)], axis=2)


def beside(parts, gap=8):
    h = max(p.shape[0] for p in parts)
    out = []
    for p in parts:
        full = np.ones((h, p.shape[1], 4), dtype=np.float32)
        full[:p.shape[0]] = p
        out += [full, np.ones((h, gap, 4), dtype=np.float32)]
    return np.concatenate(out[:-1], axis=1)


def stack(rows, gap=8):
    w = max(r.shape[1] for r in rows)
    out = []
    for r in rows:
        full = np.ones((r.shape[0], w, 4), dtype=np.float32)
        full[:, :r.shape[1]] = r
        out += [full, np.ones((gap, w, 4), dtype=np.float32)]
    return np.concatenate(out[:-1], axis=0)


def save(a, name):
    OUT.mkdir(parents=True, exist_ok=True)
    h, w = a.shape[:2]
    img = bpy.data.images.new("sheet", w, h, alpha=True)
    img.pixels.foreach_set(np.ascontiguousarray(a[::-1], dtype=np.float32).ravel())
    img.filepath_raw = str(OUT / name)
    img.file_format = "PNG"
    img.save()
    print("saved", OUT / name)


def sizes(wide, tall, big=2.5, tilt=TILT, mid=0.7):
    """Large, then as on the phone (a whole zombie about 120 pixels high) and half of that, each also in grey."""
    one, half = shot(wide, tall, 1, tilt, mid), shot(wide, tall, 0.5, tilt, mid)
    return stack([shot(wide, tall, big, tilt, mid), beside([one, grey(one), stack([half, grey(half)])])])


def whole():
    """Every kind whole and as a pair of legs, for laying two versions over each other."""
    others = [k for k in KINDS if k != "stitcher"]
    for i, kind in enumerate(others):
        for j, (parts, pose) in enumerate(((ALL, None), (PAIR, None), (ALL, STRIDE))):
            figure(kind, parts, (i - (len(others) - 1) / 2) * 2.0, (1 - j) * 2.2, 25, pose=pose)
    w = 2.0 * len(others) + 0.6
    save(stack([shot(w, 6.6, 2, far=40), shot(w, 5.0, 2, tilt=20, far=40)]), "tryout_whole.png")


def legs():
    hop = {"thigh_l": (-38, 0, 0), "shin_l": (62, 0, 0), "foot_l": (-24, 0, 0)}
    hop.update({n[:-1] + "r": v for n, v in hop.items()})
    rows = []
    for pair, room, tall in ((("shuffler", "sprinter"), 1.0, 2.2), (("rammer", "lobber"), 1.3, 2.95)):
        for yaw in (20, 200):
            clear()
            x = -5.4 * room
            for kind in pair:
                for parts, wide, pose, tip in ((ALL, 1.2, None, (0, 0, 0)), (PAIR, 0.95, None, (0, 0, 0)), (LEG["l"], 0.8, None, (0, 0, 0)),
                                               (LEG["r"], 0.8, hop, (0, 0, 0)), (LEG["l"], 1.05, None, (0, 84, 0)),
                                               (ARM["l"] | HAND["l"], 0.7, None, (-85, 0, 0))):
                    wide *= room * ({"rammer": 1.12, "lobber": 0.88}.get(kind, 1.0))
                    figure(kind, parts, x + wide / 2, 0.0, yaw, pose=pose, tip=tip)
                    x += wide
            rows.append(sizes(11.4 * room, tall))
    clear()
    for i, kind in enumerate(KINDS):
        figure(kind, LEG["l"], (i - (len(KINDS) - 1) / 2) * 1.6 - 0.36, 0.0, 20)
        figure(kind, LEG["r"], (i - (len(KINDS) - 1) / 2) * 1.6 + 0.36, 0.0, 200)
    rows.append(sizes(1.6 * len(KINDS), 1.8, mid=0.45))
    save(stack(rows, 16), "tryout_legs.png")


def stitcher():
    """The Stitcher beside all the others, front and back; then its three heads and outfits, and its halves beside the hugger's."""
    rows = []
    order = ("hugger", "stitcher", "shuffler", "sprinter", "boxer", "drummer")
    for yaw in (20, 200):
        clear()
        for i, kind in enumerate(order):
            figure(kind, ALL, (i - 2.5) * 2.0, 0.0, yaw)
        rows.append(sizes(12.0, 2.6, 2.2))
    clear()
    for i in range(3):
        figure("stitcher", ALL, (i - 2.5) * 2.0, 0.0, (20, -15, 25)[i], head=i, outfit=i)
    for i, (kind, parts) in enumerate((("stitcher", UPPER), ("stitcher", PAIR), ("stitcher", LEG["l"]), ("hugger", UPPER), ("hugger", PAIR), ("hugger", LEG["l"]))):
        figure(kind, parts, (0.3, 1.75, 2.65, 3.75, 5.1, 5.85)[i], 0.0, 20)
    rows.append(sizes(12.6, 2.6, 2.2))
    save(stack(rows, 16), "tryout_stitcher.png")


FIVE = ("shuffler", "sprinter", "lobber", "stitcher", "rammer")
# In centimetres, at the waist: how far a torso may stand out over legs, and legs over a torso. This is what Shuffler,
# Sprinter and Stitcher came to among themselves before there were a Lobber and a Rammer; it is not to be widened for a new kind.
FIT_OUT, FIT_IN = 13.0, 9.2


def mixed(torso, below, x, y, yaw, seam=True):
    """Both halves on the same waist, 0.85 above the floor. A kind on its own legs needs no seam."""
    figure(torso, UPPER, x, y, yaw, seam=seam and torso != below, stand=True)
    figure(below, PAIR, x, y, yaw, stand=True)


def all_mixtures(yaw, wide=2.25, deep=2.3):
    clear()
    for i, torso in enumerate(FIVE):
        for j, below in enumerate(FIVE):
            mixed(torso, below, (j - 2) * wide, (2 - i) * deep, yaw)
    return dict(width_m=5 * wide + 0.3, height_m=5 * deep * math.sin(math.radians(TILT)) + 0.8, mid=0.45, far=45)


def mixtures():
    """Every torso on every legs: torsos from top to bottom, legs from left to right, in the order of FIVE."""
    views = []
    for yaw in (20, 200, 110):
        view = all_mixtures(yaw)
        views.append((shot(scale=1, **view), shot(scale=0.5, **view)))
    one, half = zip(*views)
    save(stack([beside(one), beside([p for a in half for p in (a, grey(a))])], 12), "tryout_mixtures.png")


def waists():
    """The mixtures close up and from low down, without the seam and with it, front and back; and the measures in
    centimetres: how far the torso stands out over the legs just under the seam (above 0) or the legs over it (below 0)."""
    rows = []
    for torso in FIVE:
        for seam in (False, True):
            halves = []
            for yaw in (25, 205):
                clear()
                for i, below in enumerate(b for b in FIVE if b != torso):
                    mixed(torso, below, (i - 1.5) * 2.05, 0.0, yaw, seam)
                halves.append(shot(8.2, 1.5, 1.7, tilt=20, mid=0.75))
            rows.append(beside(halves))
    save(stack(rows), "tryout_waists.png")
    clear()

    def reach(tree, a, zs):
        d, far = Vector((math.cos(a), math.sin(a), 0)), 0.0
        for z in zs:
            hit = tree.ray_cast(Vector((0, 0, z)) + d * 0.36, -d, 0.36)[0]
            far = max(far, hit.xy.length if hit is not None else 0.0)
        return far

    sides = {"left": 0.0, "back": 90.0, "right": 180.0, "front": 270.0}
    size = {}
    for k in KINDS:
        objs = figure(k, ALL, seam=True)
        for n in ("torso", "pelvis", "seam_waist"):
            o = objs[n]
            tree = BVHTree.FromPolygons([o.matrix_world @ v.co for v in o.data.vertices], [list(p.vertices) for p in o.data.polygons])
            size[k, n] = [100 * reach(tree, math.radians(a), (0.82, 0.85)) for a in sides.values()]
        clear()
        print("WAIST %-9s" % k, *("%s %s" % (n, " ".join("%4.1f" % v for v in size[k, n])) for n in ("torso", "pelvis", "seam_waist")))
    print("WAIST, over the legs of:", *KINDS)
    for t in KINDS:
        print("WAIST %-9s" % t, *("%+5.1f to %+5.1f |" % tuple(f(u - v for u, v in zip(size[t, "torso"], size[b, "pelvis"])) for f in (min, max)) for b in KINDS))

    misfits = 0
    for t in FIVE:
        for b in FIVE:
            d = [u - v for u, v in zip(size[t, "torso"], size[b, "pelvis"])]
            if round(max(d), 1) > FIT_OUT or round(-min(d), 1) > FIT_IN:
                misfits += 1
                print("WAIST %s on the legs of %s: %+.1f to %+.1f does not fit" % (t, b, min(d), max(d)))
    print("WAIST, the five on each other's legs, torso at most %.1f over the legs and legs %.1f over the torso: %d of %d fit"
          % (FIT_OUT, FIT_IN, len(FIVE) ** 2 - misfits, len(FIVE) ** 2))
    if misfits:
        sys.exit(1)


# ---------------------------------------------------------------- the five that stay
# without legs: up on its fists, the cut waist off the ground; and lying on its front, hand over hand
ON_FISTS = {"upper_arm_l": (-32, 0, 0), "upper_arm_r": (-32, 0, 0), "head": (-18, 0, 0)}
CRAWL = {"upper_arm_l": (-112, 0, 14), "upper_arm_r": (-128, 0, -8), "forearm_l": (-20, 0, 0), "head": (-42, 0, 0)}
SWING = {"upper_arm_l": (35, 0, 0), "upper_arm_r": (-35, 0, 0), "forearm_l": (-15, 0, 0), "forearm_r": (-30, 0, 0)}


def row_of_five(yaw, gap=2.15, **kw):
    clear()
    for i, kind in enumerate(FIVE):
        figure(kind, x=(i - 2) * gap, yaw=yaw, **kw)
    return 5 * gap


def line():
    """From the front at eye level, then from the game's camera, coming and going."""
    w = row_of_five(12)
    rows = [shot(w, 2.7, 1.8, tilt=8, mid=1.05), shot(w, 2.75, 1.8, mid=0.9)]
    row_of_five(192)
    rows.append(shot(w, 2.75, 1.8, mid=0.9))
    save(stack(rows), "five_line.png")


def outlines():
    """Black, at the size of a phone and nothing larger: whole, torsos, pairs of legs; coming, going and from the side."""
    rows, last = [], []
    for what, tall, gap, mid in ((ALL, 2.8, 2.1, 0.95), (UPPER, 2.8, 2.1, 0.85), (PAIR, 1.4, 1.4, 0.45)):
        for yaw in (25, 205, 100):
            w = row_of_five(yaw, gap, parts=what)
            (last if what is PAIR else rows).append(shot(w, tall, 1, mid=mid, black=True))
    save(stack(rows + [beside(last[:2]), last[2]]), "five_outlines.png")


def parts():
    """The two new ones whole, then taken apart; the others below them, smaller."""
    rows = []
    for yaw in (22, 202):
        for kind in ("rammer", "lobber"):
            clear()
            x = -6.1
            for piece, wide, pose, tip in ((ALL, 2.1, None, (0, 0, 0)), (UPPER, 2.1, None, (0, 0, 0)), (UPPER, 2.1, CRAWL, (68, 0, 0)), (TORSO, 1.4, None, (0, 0, 0)), (PAIR, 1.1, None, (0, 0, 0)),
                                           (LEG["l"], 0.8, None, (0, 0, 0)), (LEG["r"], 0.8, None, (0, 0, 0)),
                                           (ARM["r"] | HAND["r"], 0.9, None, (-85, 0, 0)), (HAND["r"], 0.5, None, (-85, 0, 0)), (HAND["l"], 0.5, None, (-85, 0, 0))):
                if piece == UPPER and pose is None and kind == "rammer":
                    pose, tip = ON_FISTS, (28, 0, 0)
                figure(kind, piece, x + wide / 2, 0.0, yaw, pose=pose, tip=tip, centre=True)
                x += wide
            rows.append(shot(12.3, 2.7, 1.6, mid=0.75, far=30))
    save(stack(rows), "five_parts.png")


def mixed_five():
    """All 25, coming. Torsos from top to bottom, legs from left to right, in the order of FIVE."""
    save(shot(scale=1.6, **all_mixtures(20)), "five_mixtures.png")


FLOORS = {"fair": ("#4a4670", "#343056"), "bath": ("#194042", "#101b1e")}  # art/lib/common.py paving, art/arena/bath.py tiles and joints


def floors():
    """A crowd at the size of a phone, on the floor of the Lantern Fair and on that of the Bathhouse; and the same without colour."""
    clear()
    rnd = random.Random(11)
    spots = [((x - 2.5) * 2.45 + rnd.uniform(-0.3, 0.3) + (0.5 if y % 2 else -0.5), (y - 1.5) * 2.05 + rnd.uniform(-0.25, 0.25)) for y in range(4) for x in range(6)]
    kinds = [k for k in FIVE for _ in range(5)][:len(spots)]
    rnd.shuffle(kinds)
    for (x, y), kind in zip(spots, kinds):
        what, pose, tip = rnd.choice(((ALL, STRIDE | SWING, (0, 0, 0)), (ALL, STRIDE | SWING, (0, 0, 0)), (ALL, None, (0, 0, 0)), (UPPER, CRAWL, (62, 0, 0)), (PAIR, STRIDE, (0, 0, 0))))
        figure(kind, what, x, y, rnd.uniform(0, 360), head=rnd.randrange(3), outfit=rnd.randrange(3), pose=pose, tip=tip)
    rows = []
    paint = fm.node_tree.nodes["Principled BSDF"].inputs["Base Color"]
    for name, (stone, _) in FLOORS.items():
        paint.default_value = common.srgb(stone)
        rows.append(shot(15.9, 8.2, 1, mid=0.8, far=30))
    rows.append(shot(15.9, 8.2, 1, mid=0.8, far=30, black=True))
    paint.default_value = common.PAL["paving"]
    save(stack(rows), "five_floors.png")


def owner():
    """One plain picture: the five in a loose group from the game's camera, and what is left of them in front."""
    clear()
    for kind, x, y, yaw in (("shuffler", -3.7, 0.4, 28), ("sprinter", -2.05, 0.0, 15), ("rammer", 0.05, 0.55, 8), ("lobber", 2.25, 0.05, -12), ("stitcher", 4.25, 0.4, -24)):
        figure(kind, ALL, x, y, yaw, pose=SWING if kind in ("shuffler", "sprinter") else None)
    figure("rammer", UPPER, -3.35, -2.3, 25, pose=CRAWL, tip=(62, 0, 0), centre=True)
    figure("rammer", PAIR, -0.95, -2.35, 20)
    mixed("rammer", "sprinter", 0.95, -2.5, 10)
    mixed("lobber", "rammer", 3.0, -2.45, -12)
    save(shot(11.4, 5.7, 1.7, mid=-0.2, far=24), "five_owner.png")


{"mixtures": mixtures, "waists": waists, "legs": legs, "stitcher": stitcher, "whole": whole, "line": line, "outlines": outlines, "parts": parts,
 "mixed": mixed_five, "floors": floors, "owner": owner}[WHAT]()
