"""Line-ups from the game's camera, for judging outlines, heads and outfits.

usage: blender -b -t 2 --factory-startup --python art/characters/lineup.py -- kinds|samurai|heads|beside
beside: the rammer and the lobber among the samurai, who must not be taken for them.
Writes lineup_<what>.png into SEV_OUT, or docs/local/characters. Outfits are applied as the renderer must apply them:
each corner colour times palette[k][slot] / palette[0][slot].
"""
import json
import math
import os
import sys
from pathlib import Path

import bpy
import numpy as np
from mathutils import Matrix, Vector

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE.parent / "lib"))
import common  # noqa: E402

OUT = Path(os.environ.get("SEV_OUT", ROOT / "docs" / "local" / "characters"))
WHAT = sys.argv[sys.argv.index("--") + 1]
KINDS = ("shuffler", "sprinter", "boxer", "hugger", "drummer", "stitcher", "rammer", "lobber")
OUTFITS = json.loads((HERE / "outfits.json").read_text())
# the game: 60 degrees down, 15.2 m away, 41 degrees of view over 1080 pixels of phone
TILT, DIST = 60.0, 15.2
PX_PER_M = 1080 / (2 * DIST * math.tan(math.radians(20.5)))

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
world = bpy.data.worlds.new("dusk")
scene.world = world
world.use_nodes = True
bg = world.node_tree.nodes["Background"]
bg.inputs["Color"].default_value = (0.30, 0.27, 0.62, 1)
bg.inputs["Strength"].default_value = 0.85
for name, elevation, azimuth, strength, colour in (("key", 52, -32, 2.7, (1.0, 0.86, 0.66)),
                                                   ("rim", 30, 145, 2.0, (0.55, 0.75, 1.0))):
    light = bpy.data.lights.new(name, "SUN")
    light.energy, light.color, light.angle = strength, colour, math.radians(12)
    ob = bpy.data.objects.new(name, light)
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


def load(name, head=0, outfit=0):
    """One model out of its .blend, with one head shown and one outfit on. Returns its objects."""
    with bpy.data.libraries.load(str(HERE / (name + ".blend"))) as (src, dst):
        dst.objects = list(src.objects)
    objs = {}
    for o in dst.objects:
        base = o.name.split(".")[0]
        scene.collection.objects.link(o)
        objs[base] = o
    kind = name[len("zombie_"):] if name.startswith("zombie_") else None
    for base, o in objs.items():
        o.name = "%s:%s:%d:%d:%d" % (name, base, head, outfit, len(bpy.data.objects))
        parts = base.split("_")
        is_face = parts[0] in ("head", "eyelid", "jaw") and kind
        variant = int(parts[-1]) if is_face and parts[-1].isdigit() else 0
        hidden = base.startswith(("cap_", "seam_")) or bool(is_face and variant != head)
        o.hide_render = hidden
        if kind and outfit and o.type == "MESH":
            me = o.data = o.data.copy()
            col, uv = me.color_attributes["Col"].data, me.uv_layers["slot"].data
            for i in range(len(col)):
                slot = round(uv[i].uv.x * 4)
                if slot:
                    now, then = OUTFITS[kind][outfit][slot - 1], OUTFITS[kind][0][slot - 1]
                    c = col[i].color
                    col[i].color = (c[0] * now[0] / then[0], c[1] * now[1] / then[1], c[2] * now[2] / then[2], c[3])
    return objs


def place(objs, x, yaw):
    for o in objs.values():
        if o.parent is None:
            o.location = Matrix.Translation((x, 0, 0)) @ o.location
            if o.name.split(":")[1] == "sword":
                o.hide_render = True
            o.rotation_euler = (0, 0, math.radians(yaw))


def clear():
    for o in list(scene.objects):
        if o.name not in ("floor", "key", "rim", "cam"):
            bpy.data.objects.remove(o)
    bpy.ops.outliner.orphans_purge(do_recursive=True)


def pixels(path):
    img = bpy.data.images.load(str(path))
    w, h = img.size
    a = np.empty(w * h * 4, dtype=np.float32)
    img.pixels.foreach_get(a)
    bpy.data.images.remove(img)
    return a.reshape(h, w, 4)[::-1]


def shot(width_m, height_m, scale, black=False, tilt=TILT, mid=0.85):
    """width_m x height_m of the picture plane through the figures' middles, at `scale` times phone size."""
    w, h = round(width_m * PX_PER_M * scale), round(height_m * PX_PER_M * scale)
    e = math.radians(tilt)
    t = Vector((0, 0, mid))
    camera.location = t + Vector((0, -math.cos(e), math.sin(e))) * DIST
    camera.rotation_euler = (t - camera.location).to_track_quat("-Z", "Y").to_euler()
    cam.sensor_fit = "VERTICAL"
    cam.angle_y = 2 * math.atan(height_m / 2 / DIST)
    scene.render.resolution_x, scene.render.resolution_y = w, h
    scene.render.film_transparent = black
    floor.hide_render = black
    path = Path(bpy.app.tempdir) / "shot.png"
    scene.render.filepath = str(path)
    bpy.ops.render.render(write_still=True)
    a = pixels(path).copy()
    if black:
        ink = a[..., 3:4]
        a = np.concatenate([(1 - ink) * 0.86, (1 - ink) * 0.86, (1 - ink) * 0.86, np.ones_like(ink)], axis=2)
    a[..., 3] = 1
    return a


def stack(rows):
    w = max(r.shape[1] for r in rows)
    out = []
    for r in rows:
        pad = np.ones((r.shape[0], w - r.shape[1], 4), dtype=np.float32)
        out += [np.concatenate([r, pad], axis=1), np.ones((8, w, 4), dtype=np.float32)]
    return np.concatenate(out[:-1], axis=0)


def save(a, path):
    h, w = a.shape[:2]
    img = bpy.data.images.new("sheet", w, h, alpha=True)
    img.pixels.foreach_set(np.ascontiguousarray(a[::-1], dtype=np.float32).ravel())
    img.filepath_raw = str(path)
    img.file_format = "PNG"
    img.save()


rows = []
if WHAT in ("kinds", "samurai", "beside"):
    names = {"kinds": ["zombie_" + k for k in KINDS], "samurai": ["samurai_" + v for v in "abcd"],
             "beside": ["samurai_a", "zombie_rammer", "samurai_b", "zombie_lobber", "samurai_c", "samurai_d"]}[WHAT]
    gap = 2.1 if WHAT == "beside" else 1.95
    wide = gap * len(names)
    tall = 2.9
    small = []
    for yaw in (25, 180, 100) if WHAT == "samurai" else (25, 180):
        clear()
        for i, n in enumerate(names):
            place(load(n), (i - (len(names) - 1) / 2) * gap, yaw)
        rows.append(shot(wide, tall, 2))
        rows.append(shot(wide, tall, 2, black=True))
        small += [shot(wide, tall, 1), shot(wide, tall, 1, black=True)]
    # and as large as they are on the phone
    rows.append(np.concatenate([np.concatenate(small[i:i + 2], axis=0) for i in range(0, len(small), 2)], axis=1))
else:
    for yaw, tilt, scale in ((20, TILT, 2), (180, TILT, 2), (12, 18.0, 2)):
        band = []
        for k in KINDS:
            clear()
            for i in range(3):
                place(load("zombie_" + k, head=i, outfit=i), (i - 1) * 2.0, yaw)
            band.append(shot(6.0, 2.2 if tilt == TILT else 2.0, scale, tilt=tilt))
        gutter = np.ones((band[0].shape[0], 10, 4), dtype=np.float32)
        for i in range(0, len(band), 3):
            rows.append(np.concatenate([p for b in band[i:i + 3] for p in (b, gutter)][:-1], axis=1))
OUT.mkdir(parents=True, exist_ok=True)
save(stack(rows), OUT / ("lineup_%s.png" % WHAT))
print("saved", OUT / ("lineup_%s.png" % WHAT))
