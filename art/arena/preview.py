"""Renders a place's .blend from the gameplay camera into docs/local/shots/art/<model>_*.png (OUT=folder for elsewhere).

nice -n 19 blender -b -t 2 --factory-startup --python preview.py -- [fair|bath|snow] [shot ...]

Eevee by default; ENGINE=cycles (with SAMPLES=n) for a CPU path trace.
"""

import json
import math
import os
import sys

import bpy
from mathutils import Matrix, Vector

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
OUT = os.path.join(ROOT, os.environ.get("OUT", "docs/local/shots/art"))
ARGV = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
PLACE = ARGV.pop(0) if ARGV and ARGV[0] in ("fair", "bath", "snow") else "fair"
NAME = {"fair": "arena", "bath": "bath", "snow": "snow"}[PLACE]
if PLACE == "snow":
    OUT = os.path.join(ROOT, os.environ.get("OUT", "docs/local/arena/snow"))
A = json.load(open(os.path.join(ROOT, "crates/sev-sim/assets", NAME + ".json")))

# game ground targets (x, z) and camera heading in degrees (0 looks north)
SHOTS = {
    "square": (0, 1, 0),
    "market": (-12.5, 0, 0),
    "bridge": (13, 0, 0),
    "bellgate": (0, -9.5, 0),
    "prom_west": (-20, 1, 0),
    "prom_east": (20, -1, 0),
    "southeast": (17, 11, 0),
    "southwest_turned": (-15, 9, 140),
    "bellgate_north": (5, -11, 180),
    "cutaway": (-12, 3, 0),
    "overview": (0, 0, 0),
    "west_from_square": (-4, 0, -90),
    "east_from_square": (4, 0, 90),
}
if PLACE == "bath":
    SHOTS = {"start": (0, 8.2, 0), "westbridge": (-4, 1, 0), "eastbridge": (4, 1, 0), "northlane": (0, -13.5, 0),
             "corner": (-17, 7, 0), "overview": (0, 0, 0)}
if PLACE == "snow":
    SHOTS = {"tower": (0, 2.5, 0), "underbell": (0, -1.0, 0), "spoke": (-14.5, 0.5, 0), "spoke_south": (-7.2, 11.5, 0),
             "corner_nw": (-19, -13, 0), "corner_ne": (19, -13, 0), "corner_sw": (-19, 13, 0), "corner_se": (19, 13, 0),
             "shrine_walk": (0, -15, 0), "west_walk": (-16, 0.5, 0), "tower_turned": (4.5, 0, -90), "overview": (0, 0, 0)}
# each stall standing, then tipped over its gap
for _s in A["stalls"]:
    _mid = [(_s["min"][k] + _s["max"][k]) / 2 for k in (0, 1)]
    SHOTS[_s["id"] + "_up"] = SHOTS[_s["id"] + "_down"] = (_mid[0], _mid[1] + 0.5, 0)


def tip(down):
    """Lay the named stall across its gap, as the game does, and stand the others up."""
    for s in A["stalls"]:
        ob = bpy.data.objects["stall_" + s["id"]]
        px, pz = s["post"]
        dx, dz = (s["min"][0] + s["max"][0]) / 2 - px, (s["min"][1] + s["max"][1]) / 2 - pz
        wide = s["max"][0] - s["min"][0] > s["max"][1] - s["min"][1]
        d = Vector((math.copysign(1, dx), 0, 0) if wide else (0, -math.copysign(1, dz), 0))
        turn = Matrix.Rotation(math.pi / 2 if s["id"] == down else 0.0, 4, Vector((0, 0, 1)).cross(d))
        ob.matrix_world = Matrix.Translation((px, -pz, 0)) @ turn


# ------------------------------------------------------------------ the Snow Bell, lit as the game lights it
# The night's colours and sums of crates/sev-render (renderer.rs NIGHT, mesh.wgsl shade, post.wgsl), without shadows,
# highlights or bloom, so that how bright the snow comes out can be judged.
KEY, SKY, BOUNCE, HAZE = (0.54, 0.68, 0.98), (0.29, 0.31, 0.52), (0.20, 0.12, 0.22), (0.050, 0.046, 0.125)
KEY_DIR = Vector((-0.55, -0.28, 0.76)).normalized()  # in Blender's axes
LEVELS = {}


def ss(a, b, x):
    t = min(max((x - a) / (b - a), 0.0), 1.0)
    return t * t * (3 - 2 * t)


def lamp_at(x, z):
    s = 0.0
    for L in A["lanterns"]:
        d = math.hypot(x - L["pos"][0], z - L["pos"][2]) / L["radius"]
        if d < 1:
            s += L["intensity"] * ((1 - d * d) ** 2 * 0.95 + (1 - min(d * 2.2, 1.0)) ** 2 * 0.45)
    return s / (1 + s * 0.28)


def screen(c):
    """Tone mapping and split tone."""
    lo = min(c)
    off = lo - 6.25 * lo * lo if lo < 0.08 else 0.04
    c = [v - off for v in c]
    peak = max(c)
    if peak >= 0.76:
        d = 0.24
        new = 1 - d * d / (peak + d - 0.76)
        g = 1 - 1 / (0.15 * (peak - new) + 1)
        c = [v * new / peak * (1 - g) + new * g for v in c]
    lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    k = ss(0.03, 0.55, lum)
    return [min(max(v * (a * (1 - k) + b * k), 0.0), 1.0) for v, a, b in zip(c, (0.93, 0.97, 1.10), (1.04, 1.0, 0.93))]


def lit(albedo, p, n):
    """The colour on screen of a point p (Blender axes) with normal n."""
    x, z, h = p.x, -p.y, p.z
    wrap = min(max((n.dot(KEY_DIR) + 0.35) / 1.35, 0.0), 1.0)
    ramp = wrap * 0.45 + (ss(0.12, 0.42, wrap) * 0.45 + ss(0.55, 0.85, wrap) * 0.55) * 0.55
    up = n.z * 0.5 + 0.5
    lamp = lamp_at(x, z) * (1 - ss(2.0, 4.2, h) * 0.85)
    facing = 0.62 + 0.38 * min(max(n.z, 0.0), 1.0)
    grey = 0.2126 * albedo[0] + 0.7152 * albedo[1] + 0.0722 * albedo[2]
    out = []
    for i in range(3):
        v = albedo[i] * (BOUNCE[i] * (1 - up) + SKY[i] * up + KEY[i] * ramp)
        warm = albedo[i] * 0.4 + (grey * 1.25 + 0.025) * 0.6
        v += warm * (1.0, 0.62, 0.28)[i] * lamp * facing * 2.35
        out.append(v + albedo[i] * albedo[3] * 2.6)
    return screen(out)


def game_light(sc):
    sc.view_settings.view_transform = "Standard"
    for o in [o for o in sc.objects if o.type == "LIGHT"]:
        bpy.data.objects.remove(o)
    nt = sc.world.node_tree
    nt.nodes.clear()
    bg = nt.nodes.new("ShaderNodeBackground")
    bg.inputs["Color"].default_value = (*screen(HAZE), 1)
    nt.links.new(bg.outputs["Background"], nt.nodes.new("ShaderNodeOutputWorld").inputs["Surface"])
    mat = bpy.data.materials.new("game")
    mat.use_nodes = True
    mat.use_backface_culling = True
    nt = mat.node_tree
    nt.nodes.clear()
    att = nt.nodes.new("ShaderNodeAttribute")
    att.attribute_name = "Screen"
    em = nt.nodes.new("ShaderNodeEmission")
    nt.links.new(att.outputs["Color"], em.inputs["Color"])
    nt.links.new(em.outputs["Emission"], nt.nodes.new("ShaderNodeOutputMaterial").inputs["Surface"])
    for ob in list(sc.objects):
        if ob.type != "MESH":
            continue
        me = ob.data
        src = me.color_attributes["Col"].data
        normals = me.corner_normals
        cols = [0.0] * (len(me.loops) * 4)
        levels = LEVELS.setdefault(ob.name, [])
        for poly in me.polygons:
            for li in poly.loop_indices:
                p = ob.matrix_world @ me.vertices[me.loops[li].vertex_index].co
                c = lit(src[li].color, p, Vector(normals[li].vector))
                cols[li * 4:li * 4 + 4] = [c[0], c[1], c[2], 1.0]
                levels.append(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2])
        me.color_attributes.new("Screen", "FLOAT_COLOR", "CORNER").data.foreach_set("color", cols)
        me.materials.clear()
        me.materials.append(mat)
        me.polygons.foreach_set("material_index", [0] * len(me.polygons))
    # how bright the floor comes out, against paper (sRGB 255)
    for name in ("static_ground", "static_paths", "static_kerbs"):
        v = sorted(LEVELS.get(name, [0.0]))
        srgb = [255 * (12.92 * x if x <= 0.0031308 else 1.055 * x ** (1 / 2.4) - 0.055) / 255 for x in v]
        at = lambda q: 100 * srgb[int(q * (len(srgb) - 1))]
        print("FLOOR %-14s on screen, %% of paper: median %.0f, 99th %.0f, highest %.0f" % (name, at(0.5), at(0.99), at(1.0)))


FIGURES = []


def stand_ins(sc, tx, tz, show):
    """Two samurai-sized shapes with rings and a few foes, to judge how they stand out. Not part of the model."""
    for o in FIGURES:
        bpy.data.objects.remove(o)
    FIGURES.clear()
    if not show:
        return

    def mat(rgb):
        m = bpy.data.materials.new("fig")
        m.use_nodes = True
        nt = m.node_tree
        nt.nodes.clear()
        em = nt.nodes.new("ShaderNodeEmission")
        em.inputs["Color"].default_value = (*rgb, 1)
        nt.links.new(em.outputs["Emission"], nt.nodes.new("ShaderNodeOutputMaterial").inputs["Surface"])
        return m

    def put(x, z, rgb, ring):
        for kind, h, r, c in (("body", 0.55, 0.34, rgb), ("head", 1.3, 0.26, tuple(v * 1.2 for v in rgb))):
            bpy.ops.mesh.primitive_uv_sphere_add(segments=10, ring_count=6, radius=r, location=(x, -z, h))
            o = bpy.context.object
            o.scale.z = 1.6 if kind == "body" else 1.0
            o.data.materials.append(mat(c))
            FIGURES.append(o)
        if ring:
            bpy.ops.mesh.primitive_torus_add(major_radius=0.6, minor_radius=0.035, location=(x, -z, 0.07))
            o = bpy.context.object
            o.data.materials.append(mat(ring))
            FIGURES.append(o)

    put(tx - 0.9, tz, (0.85, 0.16, 0.05), (0.95, 0.45, 0.25))
    put(tx + 1.0, tz + 0.3, (0.03, 0.6, 0.55), (0.3, 0.85, 0.8))
    for dx, dz in ((-3.6, -1.8), (3.4, -2.4), (2.6, 2.0), (-2.4, 2.6)):
        put(tx + dx, tz + dz, (0.10, 0.14, 0.09), None)


def main():
    names = ARGV or list(SHOTS)
    bpy.ops.wm.open_mainfile(filepath=os.path.join(HERE, NAME + ".blend"))
    sc = bpy.context.scene
    if os.environ.get("ENGINE", "eevee") == "eevee":
        sc.render.engine = "BLENDER_EEVEE_NEXT"
        sc.eevee.taa_render_samples = 16
    else:
        sc.render.engine = "CYCLES"
        sc.cycles.device = "CPU"
        sc.cycles.samples = int(os.environ.get("SAMPLES", "12"))
        sc.cycles.use_denoising = True
        sc.cycles.max_bounces = 3
    sc.render.resolution_x, sc.render.resolution_y = 1200, 540
    sc.view_settings.view_transform = "Standard"
    world = bpy.data.worlds.new("dusk")
    sc.world = world
    world.use_nodes = True
    bg = world.node_tree.nodes["Background"]
    bg.inputs["Color"].default_value = (0.30, 0.32, 0.72, 1)
    bg.inputs["Strength"].default_value = 0.8

    # lights the scene lavender, but the sky seen by the camera stays ink
    nt = world.node_tree
    ink = nt.nodes.new("ShaderNodeBackground")
    ink.inputs["Color"].default_value = (0.012, 0.01, 0.03, 1)
    path = nt.nodes.new("ShaderNodeLightPath")
    blend = nt.nodes.new("ShaderNodeMixShader")
    nt.links.new(path.outputs["Is Camera Ray"], blend.inputs["Fac"])
    nt.links.new(bg.outputs["Background"], blend.inputs[1])
    nt.links.new(ink.outputs["Background"], blend.inputs[2])
    nt.links.new(blend.outputs["Shader"], nt.nodes["World Output"].inputs["Surface"])

    sun = bpy.data.lights.new("sun", "SUN")
    sun.color = (0.62, 0.62, 1.0)
    sun.energy = 1.3
    sun.angle = math.radians(8)
    so = bpy.data.objects.new("sun", sun)
    so.rotation_euler = (math.radians(42), math.radians(-30), 0)
    sc.collection.objects.link(so)

    for i, L in enumerate(A["lanterns"]):
        x, h, z = L["pos"]
        lt = bpy.data.lights.new("l%02d" % i, "POINT")
        lt.color = (1.0, 0.46, 0.12)
        lt.energy = 420 * L["intensity"] * (L["radius"] / 7.0)
        lt.shadow_soft_size = 0.35
        lt.use_custom_distance = True
        lt.cutoff_distance = L["radius"]
        o = bpy.data.objects.new(lt.name, lt)
        o.location = (x, -z, h - 0.95)
        sc.collection.objects.link(o)

    if PLACE == "snow":
        game_light(sc)

    cam = bpy.data.cameras.new("cam")
    cam.sensor_fit = "VERTICAL"
    co = bpy.data.objects.new("cam", cam)
    sc.collection.objects.link(co)
    sc.camera = co
    os.makedirs(OUT, exist_ok=True)
    for name in names:
        tx, tz, heading = SHOTS[name]
        dist, down, fov = 16.0, 60.0, 41.0
        if name == "overview":
            dist, down, fov = 92.0, 52.0, 36.0
            sc.render.resolution_x, sc.render.resolution_y = 1400, 900
        else:
            sc.render.resolution_x, sc.render.resolution_y = 900, 405
        if PLACE == "snow":
            stand_ins(sc, tx, tz, name != "overview")
        tip(name[:-5] if name.endswith("_down") else None)
        cam.angle = math.radians(fov)
        for ob in sc.objects:  # "cutaway" shows what is left when the roofs have faded
            ob.hide_render = name == "cutaway" and ob.name.startswith("fade_")
        a = math.radians(heading)
        target = Vector((tx, -tz, 0))
        back = Vector((-math.sin(a), -math.cos(a), 0))
        co.location = target + back * dist * math.cos(math.radians(down)) + Vector((0, 0, dist * math.sin(math.radians(down))))
        co.rotation_euler = (target - co.location).to_track_quat("-Z", "Y").to_euler()
        sc.render.filepath = os.path.join(OUT, "%s_%s.png" % (NAME, name))
        bpy.ops.render.render(write_still=True)
        print("SHOT", sc.render.filepath)


main()
