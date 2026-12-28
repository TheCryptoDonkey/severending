#!/usr/bin/env python3
"""Verify the character GLBs against docs/SPEC.md and the build spec of the places. No dependencies.

usage: python3 -I art/check_glb.py [file.glb ...]
"""
import json
import math
import struct
import sys
from pathlib import Path

MODELS = Path(__file__).resolve().parent.parent / "app" / "assets" / "models"

ZOMBIE = {
    "root": {
        "pelvis": {
            "cap_waist_pelvis": {},
            "thigh_l": {"cap_hip_l": {}, "shin_l": {"foot_l": {}}},
            "thigh_r": {"cap_hip_r": {}, "shin_r": {"foot_r": {}}},
        },
        "torso": {
            "cap_waist_torso": {}, "seam_waist": {}, "cap_shoulder_l_torso": {}, "cap_shoulder_r_torso": {},
            "head": {"eyelid_l": {}, "eyelid_r": {}, "jaw": {}},
            "head_1": {"eyelid_l_1": {}, "eyelid_r_1": {}, "jaw_1": {}},
            "head_2": {"eyelid_l_2": {}, "eyelid_r_2": {}, "jaw_2": {}},
            **{
                "upper_arm_" + s: {
                    "cap_shoulder_%s_arm" % s: {},
                    "forearm_" + s: {
                        "cap_wrist_%s_arm" % s: {},
                        "palm_" + s: {
                            "cap_wrist_%s_hand" % s: {},
                            "cap_fingers_%s_palm" % s: {},
                            "fingers_" + s: {"cap_fingers_%s_fingers" % s: {}},
                        },
                    },
                }
                for s in ("l", "r")
            },
        },
    }
}

SAMURAI = {
    "root": {
        "pelvis": {
            "thigh_l": {"shin_l": {"foot_l": {}}},
            "thigh_r": {"shin_r": {"foot_r": {}}},
            "torso": {
                "head": {},
                "upper_arm_l": {"forearm_l": {"hand_l": {}}},
                "upper_arm_r": {"forearm_r": {"hand_r": {}}},
                "scarf_0": {"scarf_1": {"scarf_2": {}}},
            },
        },
    },
    "sword": {},
}

PROPS = {n: {} for n in ("paper_star", "barrel", "scrap_cloth", "lantern_small", "geta", "tooth_comb")}

KINDS = ("shuffler", "sprinter", "boxer", "hugger", "drummer", "stitcher", "rammer", "lobber")
ZOMBIE_FILE = 9900
ZOMBIE_DRAWN = 7000  # a whole body and one head; the file holds all three heads, and end faces that only show where something is missing
HEADS = ("head", "head_1", "head_2")
# Lowest and highest top of the head, broadest from hand to hand. The rammer is meant to be the biggest body in the place.
SIZE = {"zombie_rammer": (2.0, 2.3, 2.15)}

SPECS = {
    **{"zombie_" + k: (ZOMBIE, ZOMBIE_FILE) for k in KINDS},
    "samurai_a": (SAMURAI, 12000),
    "samurai_b": (SAMURAI, 12000),
    "samurai_c": (SAMURAI, 12000),
    "samurai_d": (SAMURAI, 12000),
    "props": (PROPS, 3000),
}

# Surface names the renderer knows, plus the plain one. Keep in step with MATERIALS in art/lib/common.py.
MATERIALS = ("cloth", "skin", "lacquer", "steel", "wood", "stone", "paper", "leather", "wet", "sev_vertex")

COMP = {5121: ("B", 1, 255.0), 5123: ("H", 2, 65535.0), 5125: ("I", 4, None), 5126: ("f", 4, None)}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}


def load(path):
    data = path.read_bytes()
    magic, version, length = struct.unpack_from("<4sII", data, 0)
    assert magic == b"glTF" and version == 2 and length == len(data), "not a glTF 2 binary"
    off, gltf, binary = 12, None, b""
    while off < len(data):
        n, kind = struct.unpack_from("<I4s", data, off)
        chunk = data[off + 8:off + 8 + n]
        if kind == b"JSON":
            gltf = json.loads(chunk)
        elif kind == b"BIN\0":
            binary = chunk
        off += 8 + n
    return gltf, binary


def read(gltf, binary, index):
    acc = gltf["accessors"][index]
    view = gltf["bufferViews"][acc["bufferView"]]
    fmt, size, norm = COMP[acc["componentType"]]
    width = WIDTH[acc["type"]]
    stride = view.get("byteStride", size * width)
    start = view.get("byteOffset", 0) + acc.get("byteOffset", 0)
    out = []
    for i in range(acc["count"]):
        v = struct.unpack_from("<%d%s" % (width, fmt), binary, start + i * stride)
        out.append(tuple(x / norm for x in v) if norm and acc.get("normalized") else v)
    return out


def sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def blocked(o, d, tris, reach):
    """Whether a ray meets anything within reach."""
    for a, e1, e2 in tris:
        p = cross(d, e2)
        det = dot(e1, p)
        if abs(det) < 1e-12:
            continue
        s = sub(o, a)
        u = dot(s, p) / det
        if u < 0 or u > 1:
            continue
        q = cross(s, e1)
        v = dot(d, q) / det
        if v >= 0 and u + v <= 1 and 0 < dot(e2, q) / det < reach:
            return True
    return False


def parts(pts, tris):
    """Triangles grouped into connected parts. Corners at the same place count as one, whatever their colour or normal."""
    spot = {}
    at = [spot.setdefault(tuple(round(x, 5) for x in p), len(spot)) for p in pts]
    parent = list(range(len(spot)))

    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for t in tris:
        a, b, c = (root(at[i]) for i in t)
        parent[a] = b
        parent[root(b)] = root(c)
    groups = {}
    for t in tris:
        groups.setdefault(root(at[t[0]]), []).append(t)
    return at, list(groups.values())


def inside_out(pts, normals, tris, samples=8, near=0.25, far=1.5, thin=0.04):
    """Parts of one node that show the wrong side: (what is wrong, triangles, middle).

    A closed part must have positive volume. An open one (a plate, a hem, a lining, a solid that lost its hidden
    faces) has no volume to go by, so look from both its sides. It is wrong when its front stares at something
    close and its back is in the open, or when it sees itself from the front and not from the back. A lining does
    that too, but its back lies against what it lines."""
    out = []

    def solid(ts):
        return [(pts[a], sub(pts[b], pts[a]), sub(pts[c], pts[a])) for a, b, c in ts]

    everything = solid(tris)
    at, groups = parts(pts, tris)
    for part in groups:
        mid = [sum(pts[i][k] for t in part for i in t) / (3 * len(part)) for k in range(3)]
        edges, faces, area, volume, against = set(), [], 0.0, 0.0, 0.0
        for t in part:
            a, b, c = (pts[i] for i in t)
            n = cross(sub(b, a), sub(c, a))
            size = math.sqrt(dot(n, n))
            if size < 1e-12:
                continue
            edges.update((at[t[k]], at[t[(k + 1) % 3]]) for k in range(3))
            area += size
            volume += dot(sub(a, mid), cross(sub(b, mid), sub(c, mid))) / 6
            if sum(dot(n, normals[i]) for i in t) < 0:
                against += size
            faces.append((size, [(a[k] + b[k] + c[k]) / 3 for k in range(3)], [x / size for x in n]))
        if not faces:
            continue
        if against > 0.02 * area:
            out.append(("normals against its winding", len(part), mid))
        if all((b, a) in edges for a, b in edges):
            if volume < -1e-4 * area:  # thinner than that it is a sheet with two sides, neither of them the inside
                out.append(("closed, negative volume", len(part), mid))
            continue
        wrong, seen, itself = 0.0, 0.0, solid(part)
        for size, c, n in sorted(faces, reverse=True)[:samples]:
            front, back = ([c[k] + s * 0.001 * n[k] for k in range(3)] for s in (1, -1))
            seen += size
            away = [-x for x in n]
            if (blocked(front, n, everything, near) and not blocked(back, away, everything, far)
                    or blocked(front, n, itself, far) and not blocked(back, away, itself, far)
                    and not blocked(back, away, everything, thin)):
                wrong += size
        if wrong > 0.5 * seen:
            out.append(("open, shows its back", len(part), mid))
    return out


def check(path):
    name = path.stem
    errors = []
    gltf, binary = load(path)
    spec, budget = SPECS[name]
    nodes = gltf["nodes"]
    for bad in ("textures", "images", "animations", "skins"):
        if gltf.get(bad):
            errors.append("has " + bad)

    names = [m.get("name") for m in gltf.get("materials", [])]
    for m in names:
        if m not in MATERIALS:
            errors.append("material %s is not one the renderer knows" % m)
    if len(set(names)) != len(names):
        errors.append("a material appears twice: %s" % names)

    tris, per_node, joints, surfaces = 0, {}, {}, {}
    zombie = name.startswith("zombie")
    heads, head_at, slots_used = [0, 0, 0], {}, set()
    box = [[1e9] * 3, [-1e9] * 3]
    character_min_y = 1e9
    max_alpha = 0.0

    def walk(i, expect_name, origin, subtree, head=None):
        nonlocal tris, character_min_y, max_alpha
        node = nodes[i]
        nm = node.get("name")
        for key in ("rotation", "scale", "matrix"):
            if key in node:
                errors.append("%s has a %s" % (nm, key))
        t = node.get("translation", [0, 0, 0])
        pos = [origin[k] + t[k] for k in range(3)]
        joints[nm] = [round(v, 3) for v in t]
        if nm in HEADS:
            head, head_at[nm] = HEADS.index(nm), t
        got = {nodes[c].get("name"): c for c in node.get("children", [])}
        if set(got) != set(subtree):
            errors.append("%s children %s, expected %s" % (nm, sorted(got), sorted(subtree)))
        if "mesh" in node:
            count, whole, normals, faces = 0, [], [], []
            for prim in gltf["meshes"][node["mesh"]]["primitives"]:
                attrs = prim["attributes"]
                if "COLOR_0" not in attrs:
                    errors.append("%s lacks COLOR_0" % nm)
                else:
                    if gltf["accessors"][attrs["COLOR_0"]]["type"] != "VEC4":
                        errors.append("%s COLOR_0 has no alpha" % nm)
                    else:
                        max_alpha = max(max_alpha, max(c[3] for c in read(gltf, binary, attrs["COLOR_0"])))
                if "NORMAL" not in attrs:
                    errors.append("%s lacks NORMAL" % nm)
                pts = read(gltf, binary, attrs["POSITION"])
                for p in pts:
                    for k in range(3):
                        w = p[k] + pos[k]
                        if nm != "sword":
                            box[0][k] = min(box[0][k], w)
                            box[1][k] = max(box[1][k], w)
                        if nm != "sword" and k == 1:
                            character_min_y = min(character_min_y, w)
                index = [i[0] for i in read(gltf, binary, prim["indices"])] if "indices" in prim else list(range(len(pts)))
                if zombie and "TEXCOORD_0" not in attrs:
                    errors.append("%s lacks TEXCOORD_0, the cloth slot" % nm)
                elif zombie:
                    u = [c[0] for c in read(gltf, binary, attrs["TEXCOORD_0"])]
                    if any(x not in (0.0, 0.25, 0.5, 0.75) for x in u):
                        errors.append("%s has a cloth slot that is not 0 to 3 over 4" % nm)
                    elif any(len({u[i] for i in index[k:k + 3]}) != 1 for k in range(0, len(index), 3)):
                        errors.append("%s has a triangle in two cloth slots" % nm)
                    elif nm.startswith("cap_hip_") and names[prim["material"]] == "cloth":
                        if not all(u):  # what is left of the trouser leg goes with the outfit
                            errors.append("%s has a rag in no cloth slot" % nm)
                    elif nm.startswith(("cap_", "seam_")) and any(u):
                        errors.append("%s is an end face or a seam in a cloth slot" % nm)
                    slots_used.update(round(x * 4) for x in u)
                faces += [tuple(len(whole) + i for i in index[k:k + 3]) for k in range(0, len(index), 3)]
                normals += read(gltf, binary, attrs["NORMAL"]) if "NORMAL" in attrs else [(0, 0, 0)] * len(pts)
                whole += pts
                idx = len(index)
                count += idx // 3
                if "material" not in prim:
                    errors.append("%s has faces without a material" % nm)
                else:
                    m = names[prim["material"]]
                    surfaces[m] = surfaces.get(m, 0) + idx // 3
            if name == "props":
                mid = [(min(p[k] for p in whole) + max(p[k] for p in whole)) / 2 for k in range(3)]
                if max(abs(m) for m in mid) > 0.03:
                    errors.append("%s pivot is not centred (%s)" % (nm, [round(m, 3) for m in mid]))
            if nm == "sword":
                lo = min(p[2] for p in whole)
                hi = max(p[2] for p in whole)
                if not (2.4 <= hi <= 2.65 and -0.45 <= lo <= -0.1):
                    errors.append("sword spans z %.2f..%.2f, expected grip pivot and tip near +2.5" % (lo, hi))
            for what, n, mid in inside_out(whole, normals, faces):
                errors.append("%s has a part inside out (%s): %d triangles round %s" % (nm, what, n, [round(m, 3) for m in mid]))
            per_node[nm] = count
            tris += count
            if head is not None:
                heads[head] += count
        elif not subtree:
            errors.append("%s has no mesh" % nm)
        for child_name, child in got.items():
            walk(child, child_name, pos, subtree.get(child_name, {}), head)

    scene = gltf["scenes"][gltf.get("scene", 0)]
    tops = {nodes[i].get("name"): i for i in scene["nodes"]}
    if set(tops) != set(spec):
        errors.append("top nodes %s, expected %s" % (sorted(tops), sorted(spec)))
    for nm, i in tops.items():
        walk(i, nm, [0, 0, 0], spec.get(nm, {}))

    size = [box[1][k] - box[0][k] for k in range(3)]
    drawn = tris - sum(heads) + max(heads) - sum(n for nm, n in per_node.items() if nm.startswith("cap_"))
    if name != "props" and len(surfaces) < 3:
        errors.append("only %s: a character needs at least three surfaces" % sorted(surfaces))
    if tris > budget:
        errors.append("%d triangles, budget %d" % (tris, budget))
    if zombie:
        if drawn > ZOMBIE_DRAWN:
            errors.append("%d triangles drawn at once, budget %d" % (drawn, ZOMBIE_DRAWN))
        if len(head_at) == 3 and any(t != head_at["head"] for t in head_at.values()):
            errors.append("the three heads do not share a pivot: %s" % head_at)
        if not {1, 2, 3} <= slots_used:
            errors.append("cloth slots used %s, expected main, second and trim" % sorted(slots_used))
    # C and D stay the size of A and B, give or take
    if name in ("samurai_c", "samurai_d") and not (1.1 <= size[0] <= 1.45 and 1.95 <= box[1][1] <= 2.25):
        errors.append("crest makes it %.2f wide and %.2f high, A and B are 1.23-1.33 by 2.06-2.15" % (size[0], box[1][1]))
    if name != "props":
        if abs(character_min_y) > 0.006:
            errors.append("feet at y=%.4f, expected 0" % character_min_y)
        top = box[1][1]
        lo, hi, wide = SIZE.get(name, (1.62, 1.92 if zombie else 2.3, 1.9))
        if not lo <= top <= hi:
            errors.append("height %.2f outside %.2f..%.2f" % (top, lo, hi))
        if size[0] > wide or size[2] > 1.4:
            errors.append("footprint %.2f x %.2f too large" % (size[0], size[2]))
    else:
        if max(size) > 1.3:
            errors.append("props too large")
    if name.startswith("samurai") and not 0.4 <= max_alpha <= 0.75:
        errors.append("blade edge emissive alpha %.2f, expected about 0.6" % max_alpha)

    note = "  drawn %d, heads %s" % (drawn, heads) if zombie else ""
    print("%-16s %5d tris (budget %5d)  size x %.2f y %.2f z %.2f  %s%s"
          % (name, tris, budget, size[0], size[1], size[2], "OK" if not errors else "FAIL", note))
    for e in errors:
        print("    " + e)
    if "-v" in sys.argv:
        print("      " + ", ".join("%s %d" % (m, n) for m, n in sorted(surfaces.items(), key=lambda x: -x[1])))
        for nm, t in joints.items():
            print("      %-24s %s %s" % (nm, t, per_node.get(nm, "-")))
    return not errors


def check_outfits():
    """Three palettes of three linear colours for every kind, all of them quiet enough to stay behind the samurai."""
    path = Path(__file__).resolve().parent / "characters" / "outfits.json"
    errors = []
    try:
        data = json.loads(path.read_text())
    except (OSError, ValueError) as e:
        data, errors = {}, [str(e)]
    if set(data) != set(KINDS):
        errors.append("kinds %s, expected %s" % (sorted(data), sorted(KINDS)))
    for kind, palettes in data.items():
        if len(palettes) != 3 or any(len(p) != 3 or any(len(c) != 3 for c in p) for p in palettes):
            errors.append("%s: not three palettes of three colours" % kind)
            continue
        for k, palette in enumerate(palettes):
            for slot, (r, g, b) in enumerate(palette):
                if not (0.005 < min(r, g, b) and max(r, g, b) < 0.6 and 0.2126 * r + 0.7152 * g + 0.0722 * b < 0.36):
                    errors.append("%s palette %d slot %d is too bright or has a channel at nothing" % (kind, k, slot + 1))
    print("%-16s %s" % ("outfits.json", "OK" if not errors else "FAIL"))
    for e in errors:
        print("    " + e)
    return not errors


def main():
    files = [Path(a) for a in sys.argv[1:] if a != "-v"] or [MODELS / (n + ".glb") for n in SPECS]
    ok = check_outfits()
    for f in files:
        if not f.exists():
            print("%s missing" % f)
            ok = False
            continue
        ok &= check(f)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
