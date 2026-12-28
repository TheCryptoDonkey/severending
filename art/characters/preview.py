"""Proof renders for a character .blend.

usage: blender -b -t 2 --factory-startup --python art/characters/preview.py -- <name> [views]
Writes docs/local/shots/art/<name>_{front,threequarter,gameplay,exploded,bent}.png and _sheet.png
Other views: back, above and above_back (the game's angle, close), reach (sword arm forward).
gameplay is the size a figure has on a phone. SEV_OUT and SEV_BLENDS change where pictures go and models come from.
"""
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

OUT = Path(os.environ.get("SEV_OUT", ROOT / "docs" / "local" / "shots" / "art"))
BLENDS = Path(os.environ.get("SEV_BLENDS", HERE))

args = sys.argv[sys.argv.index("--") + 1:]
NAME = args[0]
VIEWS = args[1].split(",") if len(args) > 1 else (
    ["front", "threequarter", "gameplay"] if NAME == "props" else
    ["front", "threequarter", "gameplay", "exploded", "bent"])

bpy.ops.wm.open_mainfile(filepath=str(BLENDS / (NAME + ".blend")))
scene = bpy.context.scene
OBJ = {o.name: o for o in scene.objects}
for o in scene.objects:  # one head at a time: hide the other two and their faces
    if o.name.startswith(("head_", "eyelid_", "jaw_")) and o.name.rsplit("_", 1)[1] in ("1", "2"):
        o.hide_render = True
    if o.name.startswith("seam_"):  # only mixed bodies have one
        o.hide_render = True
REST = {o.name: (o.location.copy(), o.rotation_euler.copy()) for o in scene.objects}

# ---------------------------------------------------------------- stage
world = bpy.data.worlds.new("dusk")
scene.world = world
world.use_nodes = True
nt = world.node_tree
bg = nt.nodes["Background"]
bg.inputs["Color"].default_value = (0.30, 0.27, 0.62, 1)
bg.inputs["Strength"].default_value = 0.85


def sun(name, elevation, azimuth, strength, colour, angle=12):
    light = bpy.data.lights.new(name, "SUN")
    light.energy = strength
    light.color = colour
    light.angle = math.radians(angle)
    ob = bpy.data.objects.new(name, light)
    scene.collection.objects.link(ob)
    ob.rotation_euler = (math.radians(90 - elevation), 0, math.radians(azimuth))
    return ob


sun("key", 52, -32, 2.7, (1.0, 0.86, 0.66))
sun("rim", 30, 145, 2.0, (0.55, 0.75, 1.0))

floor_mesh = bpy.data.meshes.new("floor")
floor_mesh.from_pydata([(-30, -30, -0.001), (30, -30, -0.001), (30, 30, -0.001), (-30, 30, -0.001)], [], [[0, 1, 2, 3]])
floor = bpy.data.objects.new("floor", floor_mesh)
scene.collection.objects.link(floor)
fm = bpy.data.materials.new("floor")
fm.use_nodes = True
fm.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = common.PAL["paving"]
fm.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = 0.9
floor_mesh.materials.append(fm)

ENGINE = os.environ.get("SEV_ENGINE", "BLENDER_EEVEE_NEXT")
scene.render.engine = ENGINE
if ENGINE == "CYCLES":
    scene.cycles.device = "CPU"
    scene.cycles.samples = 10
    scene.cycles.max_bounces = 3
    scene.cycles.use_denoising = True
else:
    scene.eevee.taa_render_samples = 12
    scene.eevee.use_shadows = True
    scene.eevee.use_raytracing = False
    scene.eevee.use_fast_gi = True
scene.render.threads_mode = "FIXED"
scene.render.threads = 2
scene.view_settings.view_transform = "Standard"

cam = bpy.data.cameras.new("cam")
camera = bpy.data.objects.new("cam", cam)
scene.collection.objects.link(camera)
scene.camera = camera


def look(elevation, azimuth, distance, target, fov, width, height):
    e, a = math.radians(elevation), math.radians(azimuth)
    t = Vector(target)
    pos = t + Vector((math.sin(a) * math.cos(e), -math.cos(a) * math.cos(e), math.sin(e))) * distance
    camera.location = pos
    camera.rotation_euler = (t - pos).to_track_quat("-Z", "Y").to_euler()
    cam.sensor_fit = "VERTICAL"
    cam.angle_y = math.radians(fov)
    scene.render.resolution_x = width
    scene.render.resolution_y = height


def caps(visible):
    for n, o in OBJ.items():
        if n.startswith("cap_"):
            o.hide_render = not visible


def rest():
    for n, (loc, rot) in REST.items():
        OBJ[n].location = loc
        OBJ[n].rotation_euler = rot


def nudge(name, d):
    if name in OBJ:
        OBJ[name].location = OBJ[name].location + Vector(d)


def turn(name, x=0, y=0, z=0):
    if name in OBJ:
        OBJ[name].rotation_euler = (math.radians(x), math.radians(y), math.radians(z))


def explode():
    nudge("torso", (0, 0, 0.42))
    nudge("head", (0, -0.05, 0.3))
    nudge("jaw", (0, -0.2, -0.04))
    for s, k in (("l", 1), ("r", -1)):
        nudge("eyelid_" + s, (0.03 * k, -0.2, 0.08))
        nudge("upper_arm_" + s, (0.3 * k, 0, 0.06))
        nudge("forearm_" + s, (0.1 * k, 0, -0.02))
        nudge("palm_" + s, (0.08 * k, 0, -0.16))
        nudge("hand_" + s, (0.1 * k, 0, -0.14))
        nudge("fingers_" + s, (0.04 * k, 0, -0.16))
        nudge("thigh_" + s, (0.12 * k, 0, 0))
    if "scarf_0" in OBJ:
        nudge("scarf_0", (0, 0.3, 0.1))


def bent():
    if "sword" in OBJ and "hand_r" in OBJ:
        bpy.context.view_layer.update()
        sw = OBJ["sword"]
        keep = sw.matrix_world.copy()
        sw.parent = OBJ["hand_r"]
        sw.matrix_parent_inverse = OBJ["hand_r"].matrix_world.inverted()
        sw.matrix_basis = keep
    turn("upper_arm_l", y=-100)
    turn("forearm_l", x=-95)
    turn("upper_arm_r", x=-105, z=-10)
    turn("forearm_r", x=-90)
    turn("thigh_l", x=-75)
    turn("shin_l", x=95)
    turn("shin_r", x=45)
    turn("thigh_r", x=-20)
    turn("head", x=-8, z=18)
    turn("jaw", x=22)
    turn("torso", x=8)
    for s in "lr":
        turn("fingers_" + s, y=45 if s == "l" else -45)
    turn("scarf_0", x=40)
    turn("scarf_1", x=25)
    turn("scarf_2", x=20)


def render(path):
    scene.render.filepath = str(path)
    bpy.ops.render.render(write_still=True)


def pixels(path):
    img = bpy.data.images.load(str(path))
    w, h = img.size
    a = np.empty(w * h * 4, dtype=np.float32)
    img.pixels.foreach_get(a)
    bpy.data.images.remove(img)
    return a.reshape(h, w, 4)


def save(array, path):
    h, w = array.shape[:2]
    img = bpy.data.images.new("sheet", w, h, alpha=True)
    img.pixels.foreach_set(np.ascontiguousarray(array, dtype=np.float32).ravel())
    img.filepath_raw = str(path)
    img.file_format = "PNG"
    img.save()


OUT.mkdir(parents=True, exist_ok=True)
tall = max((o.matrix_world @ Vector(c)).z for o in scene.objects if o.type == "MESH" and o.name not in ("floor", "sword")
           for c in o.bound_box)
mid = tall * 0.5
is_samurai = NAME.startswith("samurai")
tiles = {}
for view in VIEWS:
    rest()
    caps(False)
    bpy.context.view_layer.update()
    p = OUT / ("%s_%s.png" % (NAME, view))
    if NAME == "props":
        if view == "front":
            look(14, 0, 7, (0, 0, 0.3), 16, 1100, 420)
        elif view == "threequarter":
            look(35, -30, 7, (0, 0, 0.3), 18, 1100, 520)
        else:
            look(60, 0, 16, (0, 0, 0.3), 2 * math.degrees(math.atan(2.2 / 16)), 594, 396)
        placed = [o for o in scene.objects if o.type == "MESH" and o.name != "floor"]
        for i, o in enumerate(sorted(placed, key=lambda o: o.name)):
            o.rotation_euler = (math.radians(70) if o.name == "tooth_comb" else 0, 0, 0)
            o.location = ((i - (len(placed) - 1) / 2) * 0.62, 0, 0.16 if o.name != "barrel" else 0.31)
    elif view == "front":
        look(8, 0, 6, (0, 0, mid), 2 * math.degrees(math.atan((tall * 0.58) / 6)), 560, 640)
    elif view == "threequarter":
        look(24, 35, 6, (0, -0.1, mid), 2 * math.degrees(math.atan((tall * 0.62) / 6)), 560, 640)
    elif view == "back":
        look(24, 200, 6, (0, 0, mid), 2 * math.degrees(math.atan((tall * 0.62) / 6)), 560, 640)
    elif view == "above":
        look(60, -28, 6, (0, -0.1, mid), 2 * math.degrees(math.atan(1.0 / 6)), 560, 640)
    elif view == "above_back":
        look(60, 160, 6, (0, -0.1, mid), 2 * math.degrees(math.atan(1.0 / 6)), 560, 640)
    elif view == "reach":
        turn("upper_arm_l", x=-50, y=12)
        turn("forearm_l", x=-60)
        turn("upper_arm_r", x=-45, y=-20)
        turn("forearm_r", x=-55)
        turn("thigh_l", x=-45)
        turn("shin_l", x=50)
        turn("thigh_r", x=25)
        turn("shin_r", x=20)
        turn("torso", x=10)
        look(35, 60, 6, (0, -0.1, mid), 2 * math.degrees(math.atan(1.1 / 6)), 560, 640)
    elif view == "gameplay":
        # phone pixel density: 1080 px tall at 41 degrees from 16 m, cropped
        crop = 5.2 if is_samurai else 2.8
        px = round(crop / (2 * 16 * math.tan(math.radians(20.5))) * 1080)
        look(60, 0, 16, (0.35 if is_samurai else 0, -0.9 if is_samurai else 0, 0.8), 2 * math.degrees(math.atan(crop / 2 / 16)), px, px)
        spin = Matrix.Rotation(math.radians(28), 4, "Z")
        for o in scene.objects:
            if o.parent is None and o.type in ("MESH", "EMPTY") and o.name != "floor":
                o.location = spin @ o.location
                o.rotation_euler = (0, 0, math.radians(28))
    elif view == "exploded":
        caps(True)
        explode()
        look(30, 22, 8, (0, 0, mid + 0.12), 2 * math.degrees(math.atan(1.55 / 8)), 760, 760)
    elif view == "bent":
        bent()
        look(22, 40, 7, (0, -0.15, mid), 2 * math.degrees(math.atan(1.25 / 7)), 640, 640)
    render(p)
    tiles[view] = pixels(p)

if len(tiles) > 1:
    if "gameplay" in tiles and NAME != "props":
        g = tiles["gameplay"]
        tiles["gameplay"] = np.repeat(np.repeat(g, 2, axis=0), 2, axis=1)
    order = [v for v in VIEWS]
    rows = [order[:3], order[3:]] if NAME != "props" else [[v] for v in order]
    built = []
    for row in rows:
        if not row:
            continue
        h = max(tiles[v].shape[0] for v in row)
        built.append(np.concatenate([np.pad(tiles[v], ((h - tiles[v].shape[0], 0), (0, 0), (0, 0))) for v in row],
                                    axis=1))
    w = max(r.shape[1] for r in built)
    sheet = np.concatenate([np.pad(r, ((0, 0), (0, w - r.shape[1]), (0, 0))) for r in built[::-1]], axis=0)
    sheet[..., 3] = 1
    save(sheet, OUT / ("%s_sheet.png" % NAME))
print("previews:", OUT / NAME)
