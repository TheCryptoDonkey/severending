"""Small loose pieces: one root-level node each, pivot at its centre."""
import math
import sys
from pathlib import Path

from mathutils import Vector

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE.parent / "lib"))
import common  # noqa: E402
from common import (PAL, Geo, Node, blob, box, build, export_glb, lathe, mix, prism, reset_scene,  # noqa: E402
                    save_blend, shade, sphere, star_outline, torus, triangle_count, tube)

reset_scene()
common.DETAIL = 0.75
NODES = []


def prop(name, geos, **kw):
    """Recentre the geometry on the origin (bounding-box centre) and make a node."""
    pts = [v for g in geos for v in g.verts]
    mid = Vector([(min(p[i] for p in pts) + max(p[i] for p in pts)) / 2 for i in range(3)])
    for g in geos:
        g.move(-mid)
        g.set(**kw)
    n = Node(name)
    n.add(geos)
    NODES.append(n)


# -------------------------------------------------- origami star: five folded points
verts = [(0, 0, 0.055), (0, 0, -0.055)]
for i in range(10):
    a = math.pi / 2 + math.pi * i / 5
    r, z = (0.17, 0.012) if i % 2 == 0 else (0.066, 0.0)
    verts.append((r * math.cos(a), r * math.sin(a), z))
faces, cols = [], []
light, dark = PAL["star_paper"], mix(PAL["star_paper"], PAL["tie"], 0.42)
for i in range(10):
    a, b = 2 + i, 2 + (i + 1) % 10
    faces += [[0, a, b], [1, b, a]]
    cols += [light if i % 2 == 0 else dark, dark]
star = Geo(verts, faces)
star.colors = cols
prop("paper_star", [star], flat=True, grad=False, ao=0.0, sharp=10)

# -------------------------------------------------- barrel: fat staves and two iron hoops
barrel = lathe([(0.2, 0.0), (0.232, 0.02), (0.272, 0.15), (0.285, 0.29), (0.272, 0.43), (0.232, 0.56), (0.2, 0.58)],
               seg=16, color=PAL["wood"])
common.DETAIL = 1.0
for i in range(len(barrel.faces) - 2):
    if (i % 12) % 2:
        barrel.colors[i] = PAL["wood_light"]
barrel.colors[-1] = barrel.colors[-2] = PAL["wood_dark"]
parts = [barrel]
for z, r in ((0.095, 0.262), (0.485, 0.262)):
    parts.append(torus(r - 0.002, 0.022, (0, 0, z), seg=16, sides=6, color=PAL["iron"]))
parts.append(torus(0.19, 0.018, (0, 0, 0.58), seg=16, sides=5, color=PAL["wood_light"]))
parts.append(lathe([(0.165, 0.575), (0.165, 0.592), (0.15, 0.598)], seg=16, color=PAL["wood"]))
for y in (-0.055, 0.055):
    parts.append(box((0.3, 0.012, 0.008), (0, y, 0.6), bevel=0, color=PAL["wood_dark"]))
parts.append(prism(star_outline(5, 0.085, 0.038), 0.014, (0, -0.287, 0.29), bevel=0.004, color=PAL["awning_cream"]))
prop("barrel", parts)

# -------------------------------------------------- scrap of cloth: a rumpled two-tone patch
common.DETAIL = 0.75
n = 6
top, bottom = [], []
for j in range(n):
    for i in range(n):
        u, v = i / (n - 1) - 0.5, j / (n - 1) - 0.5
        ragged = 1.0 + 0.16 * math.sin(i * 2.7 + j * 1.9) * (1 if (i in (0, n - 1) or j in (0, n - 1)) else 0)
        p = Vector((u * 0.34 * ragged, v * 0.28 * ragged,
                    0.035 * math.sin(u * 9 + 1) * math.cos(v * 7) + 0.022 * math.sin((u + v) * 13)))
        top.append(p + Vector((0, 0, 0.008)))
        bottom.append(p - Vector((0, 0, 0.008)))
verts = top + bottom
faces, cols = [], []
m = n * n
for j in range(n - 1):
    for i in range(n - 1):
        a = j * n + i
        faces.append([a, a + 1, a + n + 1, a + n])
        cols.append(PAL["shirt"] if i == 2 else PAL["jacket"])
        faces.append([m + a, m + a + n, m + a + n + 1, m + a + 1])
        cols.append(PAL["jacket_dark"])
edge = list(range(n)) + [j * n + n - 1 for j in range(1, n)] + [(n - 1) * n + i for i in range(n - 2, -1, -1)] + \
    [j * n for j in range(n - 2, 0, -1)]
for k, a in enumerate(edge):
    b = edge[(k + 1) % len(edge)]
    faces.append([a, m + a, m + b, b])
    cols.append(PAL["jacket_dark"])
cloth = Geo(verts, faces)
cloth.colors = cols
prop("scrap_cloth", [cloth, sphere(0.028, (-0.075, -0.05, 0.035), seg=10, rings=6, color=PAL["tie_dot"])], grad=False,
     ao=0.3)

# -------------------------------------------------- little paper lantern (glows)
body = lathe([(0.055, 0.0), (0.105, 0.025), (0.132, 0.075), (0.138, 0.125), (0.125, 0.18), (0.095, 0.22),
              (0.055, 0.24)], seg=16, color=PAL["paper_red"])
for i in range(len(body.faces) - 2):
    band = i // 12
    if band in (2, 3):
        body.colors[i] = PAL["paper"]
parts = [body]
for z, r in ((0.05, 0.121), (0.102, 0.137), (0.155, 0.134), (0.2, 0.111)):
    parts.append(torus(r, 0.0055, (0, 0, z), seg=16, sides=4, color=PAL["vermilion_dark"]))
for z0 in (-0.022, 0.236):
    parts.append(lathe([(0.062, z0), (0.07, z0 + 0.008), (0.07, z0 + 0.02), (0.06, z0 + 0.028)], seg=14,
                       color=PAL["lacquer"]))
parts.append(torus(0.038, 0.008, (0, 0, 0.285), axis="Y", seg=12, sides=5, color=PAL["gold"]))
parts.append(tube([(0, 0, -0.02), (0, 0, -0.085)], [0.008, 0.008], seg=6, color=PAL["gold"]))
parts.append(lathe([(0.032, -0.13), (0.015, -0.085), (0.006, -0.08)], seg=8, color=PAL["gold"]))
prop("lantern_small", parts, grad=False, ao=0.2)

# -------------------------------------------------- geta: wooden sandal
parts = [box((0.17, 0.33, 0.045), (0, 0, 0.09), bevel=0.02, color=PAL["wood_light"])]
for y in (-0.085, 0.085):
    parts.append(box((0.15, 0.04, 0.072), (0, y, 0.035), bevel=0.01, color=PAL["wood_dark"], taper=(1.08, 1.0)))
for k in (-1, 1):
    parts.append(tube([(0, -0.09, 0.118), (k * 0.045, -0.025, 0.155), (k * 0.07, 0.07, 0.108)], [0.017, 0.022, 0.016],
                      seg=8, color=PAL["band"]))
parts.append(sphere(0.022, (0, -0.092, 0.122), seg=10, rings=6, color=PAL["band"]))
prop("geta", parts, grad=False)

# -------------------------------------------------- comb with teeth (it was somebody's)
spine = [(-0.19, 0.0), (0.19, 0.0), (0.185, 0.04), (0.12, 0.075), (0.0, 0.088), (-0.12, 0.075), (-0.185, 0.04)]
parts = [prism(spine, 0.042, (0, 0, 0.0), bevel=0.012, color=PAL["coral"])]
for i in range(9):
    x = -0.168 + i * 0.042
    parts.append(prism([(x - 0.014, 0.008), (x + 0.014, 0.008), (x + 0.009, -0.075), (x, -0.092), (x - 0.009, -0.075)],
                       0.03, (0, 0, 0), bevel=0.005, color=PAL["coral"]))
for x in (-0.075, 0.0, 0.075):
    parts.append(blob((0.017, 0.012, 0.017), (x, -0.026, 0.045), seg=8, rings=5, color=PAL["awning_cream"]))
    parts.append(blob((0.017, 0.012, 0.017), (x, 0.026, 0.045), seg=8, rings=5, color=PAL["awning_cream"]))
prop("tooth_comb", parts, grad=False, ao=0.4)

build(NODES, ground_ao=False, ao_dist=0.08, cull=True)
print("props: %d triangles (budget 3000)" % triangle_count())
export_glb(str(ROOT / "app" / "assets" / "models" / "props.glb"))
save_blend(str(HERE / "props.blend"))
