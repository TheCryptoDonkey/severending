"""Arena modelling helpers. Everything here is in GAME coordinates (x, height, z; +Z south).

(x, h, z) -> Blender (x, -z, h) is a pure rotation, so winding is preserved; build.py applies it
to every vertex just before the meshes are made.
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib"))
import common as C  # noqa: E402

from mathutils import Vector  # noqa: E402

Geo = C.Geo
col = C.srgb
NODES = {}


def node(name, pivot=(0, 0, 0)):
    if name not in NODES:
        n = C.Node(name, (pivot[0], -pivot[2], pivot[1]))
        NODES[name] = n
    return NODES[name]


def add(name, *geos, **kw):
    node(name).add(*geos, **kw)


def to_blender():
    for n in NODES.values():
        for g in n.geos:
            g.verts = [Vector((v.x, -v.z, v.y)) for v in g.verts]


def shade(c, f):
    return C.shade(c, f)


def mix(a, b, t):
    return C.mix(a, b, t)


def box(x0, x1, h0, h1, z0, z1, color, bevel=0.0, taper=None, **kw):
    """Box by its extents. taper=(sx, sz) scales the top face."""
    cx, ch, cz = (x0 + x1) / 2, (h0 + h1) / 2, (z0 + z1) / 2
    sx, sh, sz = x1 - x0, h1 - h0, z1 - z0
    if min(sx, sh, sz) < 0.13:
        bevel = 0.0  # too thin for a bevel to read on a phone
    if bevel > 0:
        g = C.box((sx, sh, sz), (cx, ch, cz), bevel=bevel, segments=1, color=color)
        if taper:
            g.verts = [Vector((cx + (v.x - cx) * taper[0], v.y, cz + (v.z - cz) * taper[1])) if v.y > ch else v
                       for v in g.verts]
    else:
        tx, tz = taper or (1, 1)
        v = []
        for h, fx, fz in ((h0, 1, 1), (h1, tx, tz)):
            for dx, dz in ((-1, -1), (-1, 1), (1, 1), (1, -1)):
                v.append((cx + dx * sx / 2 * fx, h, cz + dz * sz / 2 * fz))
        f = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]]
        g = Geo(v, f, color)
        g.flat = True
    return g.set(**kw) if kw else g


def cyl(x, z, h0, h1, r0, r1=None, seg=10, color=None, **kw):
    r1 = r0 if r1 is None else r1
    v, f = [], []
    for h, r in ((h0, r0), (h1, r1)):
        for i in range(seg):
            a = 2 * math.pi * (i + 0.5) / seg
            v.append((x + r * math.cos(a), h, z + r * math.sin(a)))
    for i in range(seg):
        j = (i + 1) % seg
        f.append([i, seg + i, seg + j, j])
    f.append([i for i in range(seg)])
    f.append([seg + i for i in range(seg)][::-1])
    g = Geo(v, f, color)
    g.sharp = 40
    return g.set(**kw) if kw else g


def lathe(x, z, profile, seg=10, color=None, **kw):
    """profile [(radius, height)] bottom to top, about the vertical axis."""
    v, f = [], []
    for r, h in profile:
        for i in range(seg):
            a = 2 * math.pi * (i + 0.5) / seg
            v.append((x + r * math.cos(a), h, z + r * math.sin(a)))
    for j in range(len(profile) - 1):
        a, b = j * seg, (j + 1) * seg
        for i in range(seg):
            k = (i + 1) % seg
            f.append([a + i, b + i, b + k, a + k])
    f.append([i for i in range(seg)])
    f.append([(len(profile) - 1) * seg + i for i in range(seg)][::-1])
    g = Geo(v, f, color)
    return g.set(**kw) if kw else g


def beam(p0, p1, w, t, color, **kw):
    """Rectangular bar between two points: w across, t in the vertical-ish direction."""
    a, b = Vector(p0), Vector(p1)
    d = (b - a).normalized()
    up = Vector((0, 1, 0))
    side = d.cross(up)
    if side.length < 1e-4:
        side = Vector((1, 0, 0))
    side.normalize()
    u = side.cross(d).normalized()
    v = []
    for p in (a, b):
        for s, q in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
            v.append(p + side * (s * w / 2) + u * (q * t / 2))
    f = [[0, 1, 2, 3], [7, 6, 5, 4], [0, 4, 5, 1], [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0]]
    g = outward(Geo(v, f, color))
    g.flat = True
    return g.set(**kw) if kw else g


def outward(g):
    """Flip a closed solid if it is inside out."""
    vol = 0.0
    c = Vector()
    for v in g.verts:
        c += v
    c /= len(g.verts)
    for f in g.faces:
        a = g.verts[f[0]] - c
        for i in range(1, len(f) - 1):
            vol += a.dot((g.verts[f[i]] - c).cross(g.verts[f[i + 1]] - c))
    if vol < 0:
        g.faces = [f[::-1] for f in g.faces]
    return g


def solid(verts, faces, color, **kw):
    g = outward(Geo(verts, faces, color))
    g.flat = True
    return g.set(**kw) if kw else g


def plate(points, h0, h1, color, **kw):
    """Extrude a horizontal outline [(x, z)] from h0 to h1."""
    n = len(points)
    v = [(x, h0, z) for x, z in points] + [(x, h1, z) for x, z in points]
    f = [list(range(n)), [n + i for i in range(n)][::-1]]
    f += [[i, n + i, n + (i + 1) % n, (i + 1) % n] for i in range(n)]
    return solid(v, f, color, **kw)


def ball(x, h, z, rx, rh, rz, color, seg=8, rings=5, **kw):
    g = C.blob((rx, rz, rh), (0, 0, 0), seg=seg, rings=rings, color=color)
    g.verts = [Vector((x + v.x, h + v.z, z - v.y)) for v in g.verts]
    return g.set(**kw) if kw else g


def patch(fn, nu, nv, color, gap_u, gap_v, clamp=None, top=0.0, low=-0.035):
    """A paving stone over fn(u, v) -> (x, z): subdivided top at `top` with a sloped bevel skirt."""
    def p(u, v, h):
        x, z = fn(u, v)
        if clamp:
            x, z = clamp(x, z)
        return Vector((x, h, z))

    us = [gap_u + (1 - 2 * gap_u) * i / nu for i in range(nu + 1)]
    vs = [gap_v + (1 - 2 * gap_v) * j / nv for j in range(nv + 1)]
    verts = [p(u, v, top) for v in vs for u in us]
    w = nu + 1
    faces = []
    for j in range(nv):
        for i in range(nu):
            a = j * w + i
            faces.append([a, a + 1, a + w + 1, a + w])
    loop = ([(i, 0) for i in range(nu)] + [(nu, j) for j in range(nv)]
            + [(i, nv) for i in range(nu, 0, -1)] + [(0, j) for j in range(nv, 0, -1)])
    outer = []
    for i, j in loop:
        u = 0.0 if i == 0 else 1.0 if i == nu else us[i]
        v = 0.0 if j == 0 else 1.0 if j == nv else vs[j]
        outer.append(len(verts))
        verts.append(p(u, v, low))
    n = len(loop)
    for k in range(n):
        i0, j0 = loop[k]
        i1, j1 = loop[(k + 1) % n]
        faces.append([j0 * w + i0, outer[k], outer[(k + 1) % n], j1 * w + i1])

    def normal(f):
        nrm = Vector()
        for k in range(len(f)):
            a, b = verts[f[k]], verts[f[(k + 1) % len(f)]]
            nrm += a.cross(b)
        return nrm / 2

    up = sum(normal(f).y for f in faces[:nu * nv])
    faces = [f for f in faces if normal(f).length > 2e-4]
    if up < 0:
        faces = [f[::-1] for f in faces]
    if not faces:
        return []
    used = sorted({i for f in faces for i in f})
    remap = {old: new for new, old in enumerate(used)}
    g = Geo([verts[i] for i in used], [[remap[i] for i in f] for f in faces], color)
    g.grad = False
    g.occlude = False
    g.sharp = 25
    return [g]


def rect_sub(rects, cut):
    """Subtract one (x0, x1, z0, z1) from a list of them."""
    out = []
    cx0, cx1, cz0, cz1 = cut
    for x0, x1, z0, z1 in rects:
        if x1 <= cx0 or x0 >= cx1 or z1 <= cz0 or z0 >= cz1:
            out.append((x0, x1, z0, z1))
            continue
        if x0 < cx0:
            out.append((x0, cx0, z0, z1))
        if x1 > cx1:
            out.append((cx1, x1, z0, z1))
        a, b = max(x0, cx0), min(x1, cx1)
        if z0 < cz0:
            out.append((a, b, z0, cz0))
        if z1 > cz1:
            out.append((a, b, cz1, z1))
    return [r for r in out if r[1] - r[0] > 0.06 and r[3] - r[2] > 0.06]
