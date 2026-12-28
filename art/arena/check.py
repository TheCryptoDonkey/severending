#!/usr/bin/env python3
"""Verifies a place's model against its layout. Standard library only.

check.py [fair|bath|snow] [model.glb]
"""

import json
import math
import os
import struct
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
# place -> (layout, model)
PLACES = {"fair": "arena", "bath": "bath", "snow": "snow"}
ARGS = sys.argv[1:]
PLACE = ARGS.pop(0) if ARGS and ARGS[0] in PLACES else "fair"
FAIR_GLB = os.path.join(ROOT, "app/assets/models/arena.glb")
GLB = ARGS[0] if ARGS else os.path.join(ROOT, "app/assets/models", PLACES[PLACE] + ".glb")
A = json.load(open(os.path.join(ROOT, "crates/sev-sim/assets", PLACES[PLACE] + ".json")))
WATER = ("pond", "pool")  # blocks whose edges may lie below the floor
TOL = 0.05
FLOOR = 0.06  # paving and kerbs live below this
HEAD = 1.6
FAILS = []


def check(ok, msg):
    if not ok:
        FAILS.append(msg)


def load(path=None):
    data = open(path or GLB, "rb").read()
    magic, _, length = struct.unpack_from("<III", data, 0)
    assert magic == 0x46546C67 and length == len(data), "not a GLB"
    n = struct.unpack_from("<I", data, 12)[0]
    doc = json.loads(data[20:20 + n])
    blob = data[20 + n + 8:]
    return doc, blob


def accessor(doc, blob, i):
    a = doc["accessors"][i]
    bv = doc["bufferViews"][a["bufferView"]]
    fmt, size = {5121: ("B", 1), 5123: ("H", 2), 5125: ("I", 4), 5126: ("f", 4)}[a["componentType"]]
    count = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[a["type"]]
    off = bv.get("byteOffset", 0) + a.get("byteOffset", 0)
    stride = bv.get("byteStride", size * count)
    s = struct.Struct("<" + fmt * count)
    out = [s.unpack_from(blob, off + k * stride) for k in range(a["count"])]
    if a.get("normalized"):
        scale = {5121: 255.0, 5123: 65535.0}[a["componentType"]]
        out = [tuple(v / scale for v in t) for t in out]
    return out


def clip(poly, lo, hi):
    """Keep the part of a 3D polygon with lo <= y <= hi."""
    for sign, lim in ((1, lo), (-1, -hi)):
        out = []
        for i, p in enumerate(poly):
            q = poly[(i + 1) % len(poly)]
            dp, dq = sign * p[1] - lim, sign * q[1] - lim
            if dp >= 0:
                out.append(p)
            if (dp < 0) != (dq < 0):
                t = dp / (dp - dq)
                out.append(tuple(p[k] + (q[k] - p[k]) * t for k in range(3)))
        poly = out
        if not poly:
            break
    return poly


RECTS = [(b["min"][0], b["max"][0], b["min"][1], b["max"][1]) for b in A["blocks"] + A["barriers"]]
STALLS = {s["id"]: s for s in A["stalls"]}
FLOORS = ("static_ground", "static_kerbs") + (("static_paths",) if PLACE == "snow" else ())
POSTS = [(p["pos"][0], p["pos"][1], p["radius"]) for p in A["posts"]]
POSTS += [(s["post"][0], s["post"][1], s["radius"]) for s in A["stalls"]]
LYING = 0.62  # no part of a stall that was cut down stands higher than this
BX, BZ = A["bounds"]["max"]
CR = A["bounds"]["corner_radius"]


def walkable(x, z):
    """True if the point is more than TOL inside ground a player can stand on."""
    qx, qz = abs(x) - (BX - CR), abs(z) - (BZ - CR)
    if math.hypot(max(qx, 0), max(qz, 0)) + min(max(qx, qz), 0) - CR > -TOL:
        return False
    for x0, x1, z0, z1 in RECTS:
        if x0 - TOL <= x <= x1 + TOL and z0 - TOL <= z <= z1 + TOL:
            return False
    return all(math.hypot(x - px, z - pz) > r + TOL for px, pz, r in POSTS)


def intrudes(poly):
    xs, zs = [p[0] for p in poly], [p[2] for p in poly]
    for x0, x1, z0, z1 in RECTS:
        if min(xs) >= x0 - TOL and max(xs) <= x1 + TOL and min(zs) >= z0 - TOL and max(zs) <= z1 + TOL:
            return None
    if min(xs) >= BX - TOL or max(xs) <= -BX + TOL or min(zs) >= BZ - TOL or max(zs) <= -BZ + TOL:
        return None
    a = poly[0]
    for i in range(1, len(poly) - 1):
        b, c = poly[i], poly[i + 1]
        edge = max(math.dist((p[0], p[2]), (q[0], q[2])) for p, q in ((a, b), (b, c), (c, a)))
        n = max(1, int(edge / 0.06) + 1)
        for u in range(n + 1):
            for v in range(n + 1 - u):
                x = a[0] + (b[0] - a[0]) * u / n + (c[0] - a[0]) * v / n
                z = a[2] + (b[2] - a[2]) * u / n + (c[2] - a[2]) * v / n
                if walkable(x, z):
                    return (round(x, 2), round(z, 2))
    return None


def tipped(s, tris):
    """The stall turned by 90 degrees about the foot of its post, square along the long way of its gap: the same rule as
    `toward` in crates/sev-stage/src/stalls.rs."""
    px, pz = s["post"]
    dx, dz = (s["min"][0] + s["max"][0]) / 2 - px, (s["min"][1] + s["max"][1]) / 2 - pz
    if s["max"][0] - s["min"][0] > s["max"][1] - s["min"][1]:
        dx, dz = math.copysign(1.0, dx), 0.0
    else:
        dx, dz = 0.0, math.copysign(1.0, dz)

    def turn(p):
        x, h, z = p[0] - px, p[1], p[2] - pz
        along, across = x * dx + z * dz, z * dx - x * dz
        # height becomes length along the ground; what was behind the post ends up on top
        return px + dx * h - dz * across, -along, pz + dz * h + dx * across

    return [[turn(p) for p in t] for t in tris]


def check_stall(s, node, tris):
    name = node["name"]
    foot = (s["post"][0], 0.0, s["post"][1])
    check(math.dist(node.get("translation", [0, 0, 0]), foot) < 0.001, name + ": pivot is not at the foot of its post")
    hits = []
    for t in tris:  # standing: below head height it stays inside the circle of its post
        if max(p[1] for p in t) > FLOOR and min(p[1] for p in t) < HEAD:
            poly = clip(t, FLOOR, HEAD)
            hit = len(poly) >= 3 and intrudes(poly)
            if hit:
                hits.append(hit)
    check(not hits, "%s standing intrudes on walkable ground, %d triangles, e.g. %s" % (name, len(hits), hits[:4]))
    down = tipped(s, tris)
    pts = [p for t in down for p in t]
    top = max(p[1] for p in pts)
    check(top <= LYING, "%s tipped is %.2f m high" % (name, top))
    check(top >= s["height"] - 0.1, "%s tipped is only %.2f m high" % (name, top))
    lo, hi = s["min"], s["max"]
    for x, h, z in pts:
        if h < 0:
            continue
        over = max(lo[0] - x, x - hi[0], lo[1] - z, z - hi[1])
        if over > TOL and math.hypot(x - foot[0], z - foot[2]) > s["radius"] + TOL:
            check(False, "%s tipped reaches %.2f m past min..max at %.2f, %.2f" % (name, over, x, z))
            break
    # it closes the gap: no stretch as wide as a zombie is left without anything lying there
    a = 0 if hi[0] - lo[0] > hi[1] - lo[1] else 2
    k = a // 2
    cells = int((hi[k] - lo[k]) / 0.25)
    covered = set()
    for t in down:
        if max(p[1] for p in t) > 0.12:
            i0 = int((min(p[a] for p in t) - lo[k]) / (hi[k] - lo[k]) * cells)
            i1 = int((max(p[a] for p in t) - lo[k]) / (hi[k] - lo[k]) * cells)
            covered.update(range(i0, i1 + 1))
    bare = sum(1 for i in range(cells) if i not in covered)
    check(bare <= 1, "%s tipped leaves %d of %d stretches of its gap bare" % (name, bare, cells))
    across = [p[2 - a] for p in pts if p[1] > 0.12]
    check(max(across) - min(across) >= 0.7, "%s tipped is only %.2f m across" % (name, max(across) - min(across)))


def fade_share(doc, blob, layout):
    """Triangles of a model, and the share of its walkable floor that lies under a fading or swaying-and-fading piece."""
    bx, bz = layout["bounds"]["max"]
    cr = layout["bounds"]["corner_radius"]
    rects = [(b["min"], b["max"]) for b in layout["blocks"] + layout["barriers"]]
    step = 0.2
    floor = set()
    for i in range(int(2 * bx / step)):
        for j in range(int(2 * bz / step)):
            x, z = -bx + (i + 0.5) * step, -bz + (j + 0.5) * step
            qx, qz = abs(x) - (bx - cr), abs(z) - (bz - cr)
            if math.hypot(max(qx, 0), max(qz, 0)) + min(max(qx, qz), 0) - cr > 0:
                continue
            if not any(a[0] <= x <= b[0] and a[1] <= z <= b[1] for a, b in rects):
                floor.add((i, j))
    under, tris = set(), 0
    for nd in doc["nodes"]:
        if "mesh" not in nd:
            continue
        t = nd.get("translation", [0, 0, 0])
        fading = nd["name"].startswith(("fade_", "lantern_"))
        for prim in doc["meshes"][nd["mesh"]]["primitives"]:
            idx = [i[0] for i in accessor(doc, blob, prim["indices"])]
            tris += len(idx) // 3
            if not fading:
                continue
            pos = [(p[0] + t[0], p[2] + t[2]) for p in accessor(doc, blob, prim["attributes"]["POSITION"])]
            for k in range(0, len(idx), 3):
                a, b, c = (pos[idx[k + n]] for n in range(3))
                den = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1])
                if abs(den) < 1e-9:
                    continue
                xs, zs = (a[0], b[0], c[0]), (a[1], b[1], c[1])
                for i in range(int((min(xs) + bx) / step), int((max(xs) + bx) / step) + 1):
                    for j in range(int((min(zs) + bz) / step), int((max(zs) + bz) / step) + 1):
                        x, z = -bx + (i + 0.5) * step, -bz + (j + 0.5) * step
                        u = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (z - c[1])) / den
                        v = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (z - c[1])) / den
                        if u >= 0 and v >= 0 and u + v <= 1 and (i, j) in floor:
                            under.add((i, j))
    return tris, len(under) / len(floor)


def seg_dist(x, z, a, b):
    dx, dz = b[0] - a[0], b[1] - a[1]
    t = max(0.0, min(1.0, ((x - a[0]) * dx + (z - a[1]) * dz) / (dx * dx + dz * dz)))
    return math.hypot(x - a[0] - dx * t, z - a[1] - dz * t)


def path_in(x, z):
    """Metres inside the nearest of the layout's paths, a path being all that is within half_width of its segment."""
    return max(p["half_width"] - seg_dist(x, z, p["a"], p["b"]) for p in A["paths"])


def check_snow(doc, blob, nodes, tris):
    # the paths of the model lie on the layout's paths, and cover them
    nd = nodes.get("static_paths")
    if not nd:
        check(False, "static_paths missing")
        return
    t = nd.get("translation", [0, 0, 0])
    stray, covered = 0, set()
    step = 0.2
    for prim in doc["meshes"][nd["mesh"]]["primitives"]:
        pos = [(p[0] + t[0], p[2] + t[2]) for p in accessor(doc, blob, prim["attributes"]["POSITION"])]
        idx = [i[0] for i in accessor(doc, blob, prim["indices"])]
        for k in range(0, len(idx), 3):
            a, b, c = (pos[idx[k + n]] for n in range(3))
            pts = [a, b, c, ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2), ((b[0] + c[0]) / 2, (b[1] + c[1]) / 2),
                   ((c[0] + a[0]) / 2, (c[1] + a[1]) / 2), ((a[0] + b[0] + c[0]) / 3, (a[1] + b[1] + c[1]) / 3)]
            stray += any(path_in(*p) < -TOL for p in pts)
            den = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1])
            if abs(den) < 1e-9:
                continue
            for i in range(int(math.floor(min(a[0], b[0], c[0]) / step)), int(math.ceil(max(a[0], b[0], c[0]) / step))):
                for j in range(int(math.floor(min(a[1], b[1], c[1]) / step)), int(math.ceil(max(a[1], b[1], c[1]) / step))):
                    x, z = (i + 0.5) * step, (j + 0.5) * step
                    u = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (z - c[1])) / den
                    v = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (z - c[1])) / den
                    if u >= -1e-6 and v >= -1e-6 and u + v <= 1 + 1e-6:
                        covered.add((i, j))
    check(not stray, "static_paths: %d triangles leave the layout's paths" % stray)
    want = [(i, j) for i in range(int(-BX / step), int(BX / step)) for j in range(int(-BZ / step), int(BZ / step))
            if path_in((i + 0.5) * step, (j + 0.5) * step) > 0.12 and walkable((i + 0.5) * step, (j + 0.5) * step)]
    share = sum(c in covered for c in want) / len(want)
    print("paths covered %.1f %%" % (100 * share))
    check(share >= 0.98, "static_paths covers only %.1f %% of the layout's paths" % (100 * share))
    # the great bell hangs low enough to be struck, and above its post only; the striker has its own pivot
    for name in ("bell", "bell_striker"):
        check(name in nodes, name + " missing")
    if "bell" in nodes:
        t = nodes["bell"]["translation"]
        pts = [(p[0] + t[0], p[1] + t[1], p[2] + t[2]) for prim in doc["meshes"][nodes["bell"]["mesh"]]["primitives"]
               for p in accessor(doc, blob, prim["attributes"]["POSITION"])]
        lo = min(p[1] for p in pts)
        wide = max(math.hypot(p[0], p[2]) for p in pts)
        check(0.8 <= lo <= 1.2, "bell's lip at %.2f m" % lo)
        check(wide <= 0.8, "bell is %.2f m in radius" % wide)
        check(max(p[1] for p in pts) <= t[1] + 0.05, "bell does not hang from its pivot")
    if "bell_striker" in nodes:
        check(nodes["bell_striker"]["translation"][1] > 2.5, "bell_striker does not pivot at its top")
    bath, _ = load(os.path.join(ROOT, "app/assets/models/bath.glb"))
    n, m = len(doc.get("materials", [])), len(bath.get("materials", []))
    print("materials %d (bath %d)" % (n, m))
    check(n <= m, "%d materials, the Bathhouse has %d" % (n, m))
    check(os.path.getsize(GLB) <= 6.0e6, "%.2f MB" % (os.path.getsize(GLB) / 1e6))


def main():
    doc, blob = load()
    check(not doc.get("images") and not doc.get("textures"), "textures present")
    nodes = {}
    for nd in doc["nodes"]:
        check(not any(k in nd for k in ("rotation", "scale", "matrix")), nd["name"] + ": has rotation or scale")
        check(not nd.get("children"), nd["name"] + ": unexpected children")
        nodes[nd["name"]] = nd
    tris = 0
    edges = {}  # block id -> extents of static geometry inside it
    bad = {}
    worst = {}
    stall_tris = {}
    for name, nd in nodes.items():
        bells = ("bell", "bell_striker") if PLACE == "snow" else ("bell",)
        check(name in bells or name.startswith(("static_", "fade_", "lantern_", "stall_")), "unknown node " + name)
        if "mesh" not in nd:
            check(False, name + ": no mesh")
            continue
        t = nd.get("translation", [0, 0, 0])
        lo, hi, amax = 1e9, -1e9, 0.0
        for prim in doc["meshes"][nd["mesh"]]["primitives"]:
            at = prim["attributes"]
            if "COLOR_0" not in at:
                check(False, name + ": no COLOR_0")
                continue
            check(doc["accessors"][at["COLOR_0"]]["type"] == "VEC4", name + ": COLOR_0 has no alpha")
            pos = [(p[0] + t[0], p[1] + t[1], p[2] + t[2]) for p in accessor(doc, blob, at["POSITION"])]
            colours = accessor(doc, blob, at["COLOR_0"])
            idx = [i[0] for i in accessor(doc, blob, prim["indices"])]
            tris += len(idx) // 3
            amax = max(amax, max(c[3] for c in colours))
            lo, hi = min(lo, min(p[1] for p in pos)), max(hi, max(p[1] for p in pos))
            if name.startswith("stall_"):
                stall_tris.setdefault(name, []).extend([pos[i] for i in idx[k:k + 3]] for k in range(0, len(idx), 3))
            if not name.startswith("static_") or name.startswith("static_water"):
                continue
            for b in A["blocks"] + A["barriers"]:
                x0, z0 = b["min"]
                x1, z1 = b["max"]
                inside = [p for p in pos if x0 - TOL <= p[0] <= x1 + TOL and z0 - TOL <= p[2] <= z1 + TOL
                          and -0.1 <= p[1] <= HEAD and (p[1] > FLOOR or b.get("kind") in WATER)]
                if inside and name not in FLOORS:
                    e = edges.setdefault(b["id"], [1e9, -1e9, 1e9, -1e9, 0.0])
                    e[0] = min(e[0], min(p[0] for p in inside))
                    e[1] = max(e[1], max(p[0] for p in inside))
                    e[2] = min(e[2], min(p[2] for p in inside))
                    e[3] = max(e[3], max(p[2] for p in inside))
                    e[4] = max(e[4], max(p[1] for p in inside))
            for k in range(0, len(idx), 3):
                poly = [pos[idx[k]], pos[idx[k + 1]], pos[idx[k + 2]]]
                if max(p[1] for p in poly) <= FLOOR or min(p[1] for p in poly) >= HEAD:
                    continue
                poly = clip(poly, FLOOR, HEAD)
                if len(poly) >= 3:
                    hit = intrudes(poly)
                    if hit:
                        bad.setdefault(name, []).append(hit)
        if name.startswith("fade_"):
            check(lo >= HEAD - 0.02, "%s: reaches down to %.2f m" % (name, lo))
        for b in A["blocks"]:  # roofs and awnings stay close to their own building
            if name == "fade_" + b["id"]:
                for prim in doc["meshes"][nd["mesh"]]["primitives"]:
                    for p in accessor(doc, blob, prim["attributes"]["POSITION"]):
                        over = max(b["min"][0] - p[0] - t[0], p[0] + t[0] - b["max"][0],
                                   b["min"][1] - p[2] - t[2], p[2] + t[2] - b["max"][1])
                        if over > 0.3 + 1e-3:
                            worst[name] = max(over, worst.get(name, 0.0))
        if name.startswith("lantern_"):
            check(amax >= 0.9, name + ": not strongly emissive")
        if name in FLOORS:
            check(amax < 0.01, name + ": paving is emissive")
            check(hi <= (0.0245 if name != "static_kerbs" else FLOOR), "%s: stands %.3f m above the floor" % (name, hi))
        if name == "bell" and PLACE != "snow":
            check(lo >= 2.9, "bell hangs too low: %.2f" % lo)
    for name, over in worst.items():
        check(False, "%s overhangs its footprint by %.2f m" % (name, over))
    for name, hits in bad.items():
        check(False, "%s intrudes on walkable ground, %d triangles, e.g. %s" % (name, len(hits), hits[:4]))

    for b in A["blocks"] + A["barriers"]:
        e = edges.get(b["id"])
        if not e:
            check(False, b["id"] + ": nothing built on its footprint")
            continue
        want = (b["min"][0], b["max"][0], b["min"][1], b["max"][1])
        for got, w, side in zip(e, want, ("west", "east", "north", "south")):
            check(abs(got - w) <= TOL, "%s: %s face at %.2f, collision at %.2f" % (b["id"], side, got, w))

    for sid, s in STALLS.items():
        check("static_stump_" + sid in nodes, "static_stump_%s missing" % sid)
        if "stall_" + sid not in stall_tris:
            check(False, "stall_%s missing" % sid)
            continue
        check_stall(s, nodes["stall_" + sid], stall_tris["stall_" + sid])
    check(sum(n.startswith("stall_") for n in nodes) == len(STALLS), "a stall node without an entry in the layout")

    for i, L in enumerate(A["lanterns"]):
        nd = nodes.get("lantern_%02d" % i)
        if not nd:
            check(False, "lantern_%02d missing" % i)
            continue
        check(math.dist(nd.get("translation", [0, 0, 0]), L["pos"]) < 0.001, "lantern_%02d misplaced" % i)
    bell = nodes.get("bell")
    check(bell and math.dist(bell["translation"], A["bell"]) < 0.001, "bell pivot wrong")
    if PLACE == "snow":
        check_snow(doc, blob, nodes, tris)
    else:
        check(any(n.startswith("static_water") for n in nodes), "no static_water node")
    others = sum(1 for n in nodes if not n.startswith("lantern_"))
    check(others < 40, "%d nodes besides lanterns" % others)
    check(tris <= 190000, "%d triangles" % tris)  # 220k is allowed; kept near what was measured on phones
    check(os.path.getsize(GLB) <= 10.0e6, "%.1f MB" % (os.path.getsize(GLB) / 1e6))
    fair = json.load(open(os.path.join(ROOT, "crates/sev-sim/assets/arena.json")))
    fair_tris, fair_share = fade_share(*load(FAIR_GLB), fair)
    share = fade_share(doc, blob, A)[1]
    print("floor under fading pieces %.1f %% (fair %.1f %%), triangles of the fair %d" % (100 * share, 100 * fair_share, fair_tris))
    if PLACE != "fair":
        check(tris <= fair_tris, "%d triangles, the fair has %d" % (tris, fair_tris))
        check(share <= fair_share + 1e-9, "%.1f %% of the floor under fading pieces, the fair %.1f %%" % (100 * share, 100 * fair_share))
    print("triangles %d, nodes %d (+%d lanterns), %.1f MB" %
          (tris, others, len(nodes) - others, os.path.getsize(GLB) / 1e6))
    for f in FAILS:
        print("FAIL", f)
    print("OK" if not FAILS else "%d failures" % len(FAILS))
    return 1 if FAILS else 0


if __name__ == "__main__":
    sys.exit(main())
