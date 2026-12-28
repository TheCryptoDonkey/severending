"""Shared modelling kit for Severending art (Blender 4.5).

Conventions: Blender space, metres, Z up, characters face -Y, their LEFT is +X.
Export turns this into glTF +Y up, facing +Z.

Usage:
    reset_scene()
    torso = Node("torso", (0, 0, 0.85), parent=root)
    torso.add(box((0.4, 0.25, 0.4), (0, 0, 1.0), bevel=0.05, color=PAL["navy"]))
    build([root, torso, ...])          # meshes, vertex colours, baked AO, pivots
    export_glb(path); save_blend(path)

All geometry is given in WORLD coordinates (rest pose); build() moves each mesh
so that its pivot is the node origin and the node carries translation only.
Vertex colour "Col": RGB is linear albedo with gradient and AO multiplied in,
alpha is the emissive amount (0 none, 1 full).

Surfaces: geo.set(mat="cloth") names what a Geo is made of (see MATERIALS). The name
becomes the glTF material name, which the renderer reads; None is the plain material.
geo.lit(fn) paints light and shade: a brightness per vertex, on top of the gradient and the AO.
"""

import math
import random

import bmesh
import bpy
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree


# ---------------------------------------------------------------- palette

def _lin(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def srgb(hexcode, emissive=0.0):
    """'#rrggbb' (sRGB) -> linear RGBA tuple; alpha is the emissive amount."""
    h = hexcode.lstrip("#")
    return tuple(_lin(int(h[i:i + 2], 16) / 255.0) for i in (0, 2, 4)) + (emissive,)


def glow(color, amount):
    return (color[0], color[1], color[2], amount)


def shade(color, f):
    return (min(color[0] * f, 1.0), min(color[1] * f, 1.0), min(color[2] * f, 1.0), color[3])


def mix(a, b, t):
    return tuple(a[i] * (1 - t) + b[i] * t for i in range(4))


PAL = {
    # zombies
    "lime": srgb("#a6e22e"), "lime_dark": srgb("#6fae1e"), "lime_light": srgb("#c8f25a"),
    "lip": srgb("#5d8a22"), "mouth": srgb("#2a1638"), "tooth": srgb("#fff3cf"),
    "eye_white": srgb("#fffbe8", 0.12), "pupil": srgb("#17101f"), "iris": srgb("#ffb21e"),
    "hair": srgb("#3a2455"), "hair_orange": srgb("#ff8a1f"),
    # zombies, tired: a skin for each kind, and clothes that have been slept in
    "sage": srgb("#82996a"), "sage_dark": srgb("#5b6f47"), "sage_lip": srgb("#4a593a"),
    "teal": srgb("#668f87"), "teal_dark": srgb("#466a66"), "teal_lip": srgb("#415c5a"),
    "olive": srgb("#8d8853"), "olive_dark": srgb("#67623a"), "olive_lip": srgb("#575233"),
    "ivory": srgb("#e9e0c4", 0.05), "stain": srgb("#dccf9f"), "amber": srgb("#cf9a35"),
    "jkt": srgb("#7a6068"), "jkt_dark": srgb("#523f4b"), "jkt_patch": srgb("#9c8a58"),
    "linen": srgb("#c9bfa3"), "tie_dull": srgb("#b24f3d"), "tie_spot": srgb("#cfae5c"), "slate": srgb("#4d5263"),
    "brown": srgb("#7b563c"), "brown_dark": srgb("#4e3529"), "crepe": srgb("#b5a888"),
    "ink": srgb("#2c2536"), "ash": srgb("#6d6478"),
    "track_dull": srgb("#50718a"), "track_dull_dark": srgb("#3a5266"), "chalk": srgb("#c6bfae"),
    "straw": srgb("#a8985c"), "mauve": srgb("#87687a"), "brick": srgb("#93504a"), "ginger": srgb("#94653f"),
    "ox": srgb("#7d4248"), "ox_dark": srgb("#552c35"), "ox_light": srgb("#98605e"),
    "mustard": srgb("#9d8950"), "dusk_blue": srgb("#3b3850"), "boot_dull": srgb("#3b3749"), "cord": srgb("#bfb393"),
    "tin_gold": srgb("#ae9048"),
    # the hugger's warm brown-grey, the drummer's festival things
    "bib": srgb("#776558"), "bib_dark": srgb("#54453d"), "oat": srgb("#a3947b"), "moss_dull": srgb("#6f7355"),
    "happi": srgb("#4f5478"), "happi_dark": srgb("#363a57"), "drum_cloth": srgb("#a69d8b"),
    "drum_skin": srgb("#c4ba9e"), "drum_rim": srgb("#a83a30"), "drum_wood": srgb("#6e3b2e"),
    # the stitcher: lilac skin, bottle green, a pale apron, and thread that shows from anywhere
    "lilac": srgb("#948595"), "lilac_dark": srgb("#68596b"), "lilac_lip": srgb("#57495a"),
    "fir": srgb("#41604f"), "fir_dark": srgb("#2c4438"), "apron": srgb("#aa9f8b"), "garter": srgb("#8c4a48"),
    "tomato": srgb("#a5423a"), "needle": srgb("#c6c2b4"), "thread": srgb("#cdf25c", 0.12),
    # the rammer: brick red all over, a coat in dull ochre, a cream belt, blue-black hair
    "rust": srgb("#9a443b"), "rust_dark": srgb("#6e302f"), "rust_lip": srgb("#753532"),
    "ochre": srgb("#a27f3d"), "ochre_dark": srgb("#73592e"), "calico": srgb("#aaa08a"), "navy": srgb("#30395c"),
    "raven": srgb("#262a40"), "plaster_pad": srgb("#e2d8bb"), "rope": srgb("#a08a55"),
    # the lobber: pale pink-grey skin, a striped shirt, grass green, and a basket of straw
    "rose_grey": srgb("#b89c9a"), "rose_grey_dark": srgb("#86696d"), "rose_grey_lip": srgb("#6f5259"),
    "flannel": srgb("#aaa08e"), "carrot": srgb("#b8672b"), "grass": srgb("#4d8539"), "grass_dark": srgb("#355d2a"),
    "wicker": srgb("#a5894c"), "wicker_dark": srgb("#6f5830"),
    # cloth
    "jacket": srgb("#7a4fb0"), "jacket_dark": srgb("#573585"), "shirt": srgb("#f4ead2"),
    "tie": srgb("#ff5a3c"), "tie_dot": srgb("#ffd23e"), "trousers": srgb("#4a5578"),
    "shoe": srgb("#c8632a"), "shoe_dark": srgb("#7c3418"), "sole": srgb("#f1e3bd"),
    "track": srgb("#1f9fe0"), "track_dark": srgb("#146aa8"), "stripe": srgb("#fff6dc"),
    "stripe_hot": srgb("#ffd21f"), "trainer": srgb("#ff4f8b"), "trainer_sole": srgb("#fff2d0"),
    "band": srgb("#ff3b30"), "glove": srgb("#e8262f"), "glove_dark": srgb("#a5131f"),
    "glove_light": srgb("#ff6a55"), "trunks": srgb("#ffc21c"), "trunks_band": srgb("#2b2350"),
    "boot": srgb("#2f2a55"), "lace": srgb("#f6ecd0"),
    # samurai
    "vermilion": srgb("#f2421b"), "vermilion_dark": srgb("#a81f12"), "vermilion_light": srgb("#ff7a3a"),
    "turquoise": srgb("#12c4bd"), "turquoise_dark": srgb("#07807f"), "turquoise_light": srgb("#62ead8"),
    "gold": srgb("#ffc43a"), "gold_dark": srgb("#c4861a"), "lacquer": srgb("#221a33"),
    "lacquer_light": srgb("#3f3358"), "cream": srgb("#ffefc4"), "coral": srgb("#ff6f61"),
    "hakama_a": srgb("#3b2a5c"), "hakama_b": srgb("#27365e"), "skin": srgb("#f2b183"),
    "mask_a": srgb("#3a0f16"), "mask_b": srgb("#0c2432"),
    "steel": srgb("#c9d8ee"), "steel_dark": srgb("#6c7c9e"), "edge": srgb("#bff6ff", 0.6),
    "wrap": srgb("#2b2040"), "wrap_light": srgb("#f3e2b6"),
    # caps: rose sherbet gone dull, the pattern only a shade lighter
    "cap_face": srgb("#935861"), "cap_ring": srgb("#6c434c"),
    "cap_star": srgb("#a8737a"),
    # scenery and props (the arena may use these)
    "paving": srgb("#4a4670"), "paving_light": srgb("#5d5889"), "paving_dark": srgb("#343056"),
    "wood": srgb("#a4632f"), "wood_dark": srgb("#6b3a1f"), "wood_light": srgb("#d08a45"),
    "iron": srgb("#3b3a52"), "paper": srgb("#ffd879", 0.35), "paper_red": srgb("#ff5a36", 0.45),
    "lantern_glow": srgb("#ffb347", 1.0), "star_paper": srgb("#ffe14d", 0.35),
    "awning_red": srgb("#d8443c"), "awning_cream": srgb("#f2e2bd"),
}


# What a face can be made of. The renderer knows these names, in this order.
MATERIALS = ("cloth", "skin", "lacquer", "steel", "wood", "stone", "paper", "leather", "wet")


# ---------------------------------------------------------------- geometry

# Segment-count multiplier for round primitives. Lower it for budgeted characters.
DETAIL = 1.0


def _n(count, least=5, size=None):
    """Segment count after DETAIL; small features get proportionally fewer."""
    k = DETAIL
    if size is not None and DETAIL < 1.0:
        k *= min(max(0.45 + size * 4.0, 0.7), 1.2)
    return max(least, round(count * k))

class Geo:
    """A closed polygon mesh with per-face colours, in world coordinates."""

    def __init__(self, verts=None, faces=None, color=(0.5, 0.5, 0.5, 0.0)):
        self.verts = [Vector(v) for v in (verts or [])]
        self.faces = [list(f) for f in (faces or [])]
        self.colors = [tuple(color)] * len(self.faces)
        self.ao = 1.0        # AO strength (0 = none; use ~0.35 on faces)
        self.grad = True     # receive the vertical gradient
        self.flat = False    # facet shading
        self.sharp = 48.0    # smooth with edges sharper than this (degrees)
        self.occlude = True  # casts AO onto others
        self.mat = None      # one of MATERIALS, or None for the plain material
        self.light = None    # painted brightness per vertex, see lit()
        self.solid = True    # closed, so it can hide faces inside it; sheets are not
        self.join = None     # geos sharing a name do not shade each other: the two halves of a joint
        self.slot = None     # cloth slot for outfits, 0 to 3; None lets the colour decide, see build()

    def set(self, **kw):
        for k, v in kw.items():
            setattr(self, k, v)
        return self

    def copy(self):
        g = Geo()
        g.verts = [v.copy() for v in self.verts]
        g.faces = [list(f) for f in self.faces]
        g.colors = list(self.colors)
        for k in ("ao", "grad", "flat", "sharp", "occlude", "mat", "solid", "join", "slot"):
            setattr(g, k, getattr(self, k))
        g.light = list(self.light) if self.light else None
        return g

    def face_center(self, i):
        f = self.faces[i]
        c = Vector()
        for v in f:
            c += self.verts[v]
        return c / len(f)

    def face_normal(self, i):
        f = self.faces[i]
        n = Vector()
        for k in range(len(f)):
            a, b = self.verts[f[k]], self.verts[f[(k + 1) % len(f)]]
            n.x += (a.y - b.y) * (a.z + b.z)
            n.y += (a.z - b.z) * (a.x + b.x)
            n.z += (a.x - b.x) * (a.y + b.y)
        return n.normalized() if n.length > 1e-12 else Vector((0, 0, 1))

    def paint(self, color_or_fn):
        """Set all faces to a colour, or fn(centre, normal) -> colour or None (keep)."""
        if callable(color_or_fn):
            for i in range(len(self.faces)):
                c = color_or_fn(self.face_center(i), self.face_normal(i))
                if c is not None:
                    self.colors[i] = tuple(c)
        else:
            self.colors = [tuple(color_or_fn)] * len(self.faces)
        return self

    def lit(self, fn):
        """Paint light: brightness fn(vertex, normal), multiplied with what is there already.
        Points are where they are now, so paint before or after turning, as suits."""
        self.light = [k * fn(v, n) for k, v, n in zip(self.light or [1.0] * len(self.verts), self.verts,
                                                      self.vert_normals())]
        return self

    def vert_normals(self):
        out = [Vector() for _ in self.verts]
        for i, f in enumerate(self.faces):
            n = self.face_normal(i)
            for v in f:
                out[v] += n
        return [n.normalized() if n.length > 1e-9 else Vector((0, 0, 1)) for n in out]

    def deform(self, fn):
        """Replace every vertex v by fn(v)."""
        self.verts = [Vector(fn(v)) for v in self.verts]
        return self

    def move(self, d):
        d = Vector(d)
        return self.deform(lambda v: v + d)

    def rot(self, axis, degrees, about=(0, 0, 0)):
        m = Matrix.Rotation(math.radians(degrees), 3, axis)
        a = Vector(about)
        return self.deform(lambda v: m @ (v - a) + a)

    def scale(self, s, about=(0, 0, 0)):
        s = (s, s, s) if isinstance(s, (int, float)) else s
        a = Vector(about)
        out = self.deform(lambda v: Vector(((v.x - a.x) * s[0], (v.y - a.y) * s[1], (v.z - a.z) * s[2])) + a)
        if s[0] * s[1] * s[2] < 0:
            out.faces = [f[::-1] for f in out.faces]
        return out

    def mirrored(self):
        """A copy reflected through X = 0 (left <-> right)."""
        return self.copy().scale((-1, 1, 1))

    def tris(self):
        return sum(len(f) - 2 for f in self.faces)


def mirrored(geos):
    return [g.mirrored() for g in geos]


def _from_bmesh(bm, color):
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.verts.ensure_lookup_table()
    bm.verts.index_update()
    g = Geo([v.co.copy() for v in bm.verts], [[v.index for v in f.verts] for f in bm.faces], color)
    bm.free()
    return g


def box(size, center, bevel=0.02, segments=2, color=(0.5, 0.5, 0.5, 0), taper=None):
    """Bevelled box. taper=(sx, sy) scales the top face relative to the bottom."""
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    for v in bm.verts:
        v.co.x *= size[0]
        v.co.y *= size[1]
        v.co.z *= size[2]
        if taper and v.co.z > 0:
            v.co.x *= taper[0]
            v.co.y *= taper[1]
    b = min(bevel, min(size) * 0.48)
    if b > 0:
        bmesh.ops.bevel(bm, geom=list(bm.edges), offset=b, segments=segments, profile=0.5, affect="EDGES",
                        clamp_overlap=True)
    return _from_bmesh(bm, color).move(center)


def _spow(x, e):
    return math.copysign(abs(x) ** e, x)


def blob(radii, center, e_lat=1.0, e_lon=1.0, seg=16, rings=10, color=(0.5, 0.5, 0.5, 0)):
    """Superellipsoid. e=1 is an ellipsoid; 0.5 is a soft, pillowy box."""
    seg, rings = _n(seg, 6, max(radii)), _n(rings, 4, max(radii))
    verts, faces = [(0, 0, -radii[2])], []
    for j in range(1, rings):
        lat = -math.pi / 2 + math.pi * j / rings
        cl, sl = _spow(math.cos(lat), e_lat), _spow(math.sin(lat), e_lat)
        for i in range(seg):
            lon = 2 * math.pi * (i + 0.5) / seg
            verts.append((radii[0] * cl * _spow(math.cos(lon), e_lon),
                          radii[1] * cl * _spow(math.sin(lon), e_lon), radii[2] * sl))
    top = len(verts)
    verts.append((0, 0, radii[2]))
    for i in range(seg):
        faces.append([0, 1 + (i + 1) % seg, 1 + i])
    for j in range(rings - 2):
        a, b = 1 + j * seg, 1 + (j + 1) * seg
        for i in range(seg):
            faces.append([a + i, a + (i + 1) % seg, b + (i + 1) % seg, b + i])
    a = 1 + (rings - 2) * seg
    for i in range(seg):
        faces.append([a + i, a + (i + 1) % seg, top])
    return Geo(verts, faces, color).move(center)


def sphere(r, center, seg=14, rings=9, color=(0.5, 0.5, 0.5, 0)):
    return blob((r, r, r), center, seg=seg, rings=rings, color=color)


def tube(points, radii, seg=12, round_ends=(True, True), color=(0.5, 0.5, 0.5, 0), end_rings=2, squash=1.0):
    """Swept tube along points. radii: float, or one per point (float or (rx, ry)).
    rx runs along world X as far as possible, ry across it."""
    seg = _n(seg)
    end_rings = _n(end_rings, 1)
    pts = [Vector(p) for p in points]
    n = len(pts)
    if isinstance(radii, (int, float)):
        radii = [radii] * n
    rad = [(r, r * squash) if isinstance(r, (int, float)) else r for r in radii]
    frames = []
    ref = Vector((1, 0, 0))
    for i in range(n):
        d = (pts[min(i + 1, n - 1)] - pts[max(i - 1, 0)]).normalized()
        u = ref - d * ref.dot(d)
        if u.length < 0.2:
            alt = Vector((0, 1, 0))
            u = alt - d * alt.dot(d)
        u.normalize()
        ref = u
        frames.append((d, u, d.cross(u)))
    rings = []

    def ring(c, u, v, rx, ry):
        return [c + u * (rx * math.cos(2 * math.pi * (i + 0.5) / seg)) + v * (ry * math.sin(2 * math.pi * (i + 0.5) / seg))
                for i in range(seg)]

    def end(i, sign):
        d, u, v = frames[i]
        rx, ry = rad[i]
        h = (rx + ry) * 0.5
        out = []
        for k in range(1, end_rings + 1):
            a = math.pi / 2 * k / (end_rings + 1)
            out.append(ring(pts[i] + d * (sign * h * math.sin(a)), u, v, rx * math.cos(a), ry * math.cos(a)))
        return out, pts[i] + d * (sign * h)

    start_tip = end_tip = None
    if round_ends[0]:
        r, start_tip = end(0, -1)
        rings += r[::-1]
    for i in range(n):
        rings.append(ring(pts[i], frames[i][1], frames[i][2], *rad[i]))
    if round_ends[1]:
        r, end_tip = end(n - 1, 1)
        rings += r
    verts = [v for r in rings for v in r]
    faces = []
    for j in range(len(rings) - 1):
        a, b = j * seg, (j + 1) * seg
        for i in range(seg):
            faces.append([a + i, a + (i + 1) % seg, b + (i + 1) % seg, b + i])
    if start_tip is not None:
        t = len(verts)
        verts.append(start_tip)
        faces += [[t, (i + 1) % seg, i] for i in range(seg)]
    else:
        faces.append(list(range(seg))[::-1])
    last = (len(rings) - 1) * seg
    if end_tip is not None:
        t = len(verts)
        verts.append(end_tip)
        faces += [[last + i, last + (i + 1) % seg, t] for i in range(seg)]
    else:
        faces.append([last + i for i in range(seg)])
    return Geo(verts, faces, color)


def capsule(p0, p1, r0, r1=None, seg=12, color=(0.5, 0.5, 0.5, 0), squash=1.0):
    """Tapered capsule between two points."""
    r1 = r0 if r1 is None else r1
    return tube([p0, p1], [r0, r1], seg=seg, color=color, squash=squash)


def lathe(profile, center=(0, 0, 0), seg=18, sx=1.0, sy=1.0, color=(0.5, 0.5, 0.5, 0), arc=None):
    """Revolve [(radius, z), ...] (bottom to top) about Z. Ends are closed flat.
    arc is unused and reserved."""
    seg = _n(seg, 8)
    verts, faces = [], []
    for r, z in profile:
        for i in range(seg):
            a = 2 * math.pi * (i + 0.5) / seg
            verts.append((r * sx * math.cos(a), r * sy * math.sin(a), z))
    for j in range(len(profile) - 1):
        a, b = j * seg, (j + 1) * seg
        for i in range(seg):
            faces.append([a + i, a + (i + 1) % seg, b + (i + 1) % seg, b + i])
    faces.append(list(range(seg))[::-1])
    faces.append([(len(profile) - 1) * seg + i for i in range(seg)])
    return Geo(verts, faces, color).move(center)


def sheet(rows, colors, light=None, closed=False):
    """An open, one-sided surface through rows of points: armour plates, hems, linings.
    Rows run from top to bottom, points anticlockwise seen from above (or left to right seen from
    the front); that is the side that shows. colors: one per strip between rows, or fn(strip, column).
    light: painted brightness per row, or fn(row, column)."""
    n = len(rows[0])
    verts = [p for row in rows for p in row]
    faces, cols = [], []
    for j in range(len(rows) - 1):
        for i in range(n if closed else n - 1):
            a, b = j * n + i, j * n + (i + 1) % n
            faces.append([a, a + n, b + n, b])
            cols.append(tuple(colors(j, i) if callable(colors) else colors[j]))
    g = Geo(verts, faces)
    g.colors = cols
    if light is not None:
        g.light = [light(j, i) if callable(light) else light[j] for j in range(len(rows)) for i in range(n)]
    return g.set(solid=False)


def prism(outline, depth, center=(0, 0, 0), plane="XZ", bevel=0.008, segments=1, color=(0.5, 0.5, 0.5, 0)):
    """Extrude a 2D polygon. plane 'XZ' faces -Y/+Y (front badges, crests), 'XY' is
    flat on top (extrudes along Z), 'YZ' faces along X."""
    conv = {"XZ": lambda a, b, d: (a, d, b), "XY": lambda a, b, d: (a, b, d), "YZ": lambda a, b, d: (d, a, b)}[plane]
    bm = bmesh.new()
    lo = [bm.verts.new(conv(a, b, -depth / 2)) for a, b in outline]
    hi = [bm.verts.new(conv(a, b, depth / 2)) for a, b in outline]
    n = len(outline)
    bm.faces.new(lo)
    bm.faces.new(hi[::-1])
    for i in range(n):
        bm.faces.new((lo[i], hi[i], hi[(i + 1) % n], lo[(i + 1) % n]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    if bevel > 0:
        edges = [e for e in bm.edges if len(e.link_faces) == 2 and e.calc_face_angle(0) > 0.5]
        bmesh.ops.bevel(bm, geom=edges, offset=bevel, segments=segments, profile=0.5, affect="EDGES",
                        clamp_overlap=True)
    return _from_bmesh(bm, color).move(center)


def star_outline(points, r_out, r_in, turn=0.0):
    out = []
    for i in range(points * 2):
        a = math.pi / 2 + turn + math.pi * i / points
        r = r_out if i % 2 == 0 else r_in
        out.append((r * math.cos(a), r * math.sin(a)))
    return out


def torus(major, minor, center, axis="Z", seg=18, sides=8, color=(0.5, 0.5, 0.5, 0), sx=1.0, sy=1.0):
    seg, sides = _n(seg, 8), _n(sides, 4)
    verts, faces = [], []
    for i in range(seg):
        a = 2 * math.pi * i / seg
        for j in range(sides):
            b = 2 * math.pi * j / sides
            r = major + minor * math.cos(b)
            verts.append((r * math.cos(a) * sx, r * math.sin(a) * sy, minor * math.sin(b)))
    for i in range(seg):
        for j in range(sides):
            a, b = i * sides, ((i + 1) % seg) * sides
            faces.append([a + j, b + j, b + (j + 1) % sides, a + (j + 1) % sides])
    g = Geo(verts, faces, color)
    if axis == "Y":
        g.rot("X", 90)
    elif axis == "X":
        g.rot("Y", 90)
    return g.move(center)


def orient(geo, normal, center):
    """Turn geometry built around +Z at the origin so +Z faces `normal`, then place it."""
    n = Vector(normal).normalized()
    if n.z < -0.9999:  # straight down has no single shortest turn: tip over sideways, so ovals keep their long side
        m = Matrix.Rotation(math.pi, 3, "X")
    else:
        m = Vector((0, 0, 1)).rotation_difference(n).to_matrix()
    c = Vector(center)
    return geo.deform(lambda v: m @ v + c)


def cap_disc(center, normal, radius, depth=None, motif="star", sx=1.0, sy=1.0, seg=10, face=None, ring=None):
    """A cut face, soft as a boiled sweet: a dull rose disc with a rounded rim and a faint star or swirl.
    `center` is the middle of the visible face; the plug extends `depth` behind it (open at the back,
    where nobody looks). sx/sy squash the disc into an ellipse. Returns a list of Geos."""
    face = face or PAL["cap_face"]
    ring = ring or PAL["cap_ring"]
    r = radius
    d = depth if depth is not None else r * 0.45
    profile = [(r * 0.88, -d), (r, -0.006), (r * 0.82, 0.0)]
    verts, faces = [], []
    for rr, z in profile:
        for i in range(seg):
            a = 2 * math.pi * (i + 0.5) / seg
            verts.append((rr * sx * math.cos(a), rr * sy * math.sin(a), z))
    for j in range(len(profile) - 1):
        a, b = j * seg, (j + 1) * seg
        for i in range(seg):
            faces.append([a + i, a + (i + 1) % seg, b + (i + 1) % seg, b + i])
    hub = len(verts)
    verts.append((0.0, 0.0, 0.0))
    rim = (len(profile) - 1) * seg
    for i in range(seg):
        faces.append([rim + i, rim + (i + 1) % seg, hub])
    disc = Geo(verts, faces, face)
    disc.colors = [ring] * (2 * seg) + [face] * seg
    disc.light = [0.8] * seg + [1.0] * seg + [0.94] * seg + [1.1]
    out = [disc]
    # the motif is a single-sided decal just above the face
    if motif == "star":
        pts = star_outline(5, r * 0.5, r * 0.25)
        verts = [(x * sx, y * sy, 0.004) for x, y in pts]
        n = len(verts)
        verts.append((0.0, 0.0, 0.004))
        out.append(Geo(verts, [[n, i, (i + 1) % n] for i in range(n)], PAL["cap_star"]))
    else:  # swirl: a flat spiral ribbon
        inner, outer, n = [], [], 13
        for k in range(n):
            t = k / (n - 1)
            a = t * math.pi * 2.8
            mid = r * (0.07 + 0.37 * t)
            w = r * (0.035 + 0.045 * math.sin(math.pi * min(t * 1.15, 1.0)))
            outer.append(((mid + w) * math.cos(a) * sx, (mid + w) * math.sin(a) * sy, 0.004))
            inner.append((max(mid - w, 0.004) * math.cos(a) * sx, max(mid - w, 0.004) * math.sin(a) * sy, 0.004))
        out.append(Geo(outer + inner, [[n + k, k, k + 1, n + k + 1] for k in range(n - 1)], PAL["cap_star"]))
    for g in out:
        g.set(ao=0.0, grad=False, occlude=False, sharp=35.0, mat="skin")
        orient(g, normal, center)
    return out


# ---------------------------------------------------------------- cloth

def drape(geo, axis, wave, amount, dark=0.34):
    """Push folds into a tube round axis (a point for every height or place), and paint them:
    the furrows in shade, the ridges in light. wave(v, angle) is -1..1, amount(v) the depth."""
    light = geo.light or [1.0] * len(geo.verts)
    out = []
    for i, v in enumerate(geo.verts):
        c = axis(v)
        d = v - c
        w, a = wave(v, math.atan2(d.y, d.x)), amount(v)
        out.append(c + d * (1.0 + a * w))
        k = min(a / 0.06, 1.0)
        light[i] *= 1.0 + k * (0.12 * max(w, 0.0) - dark * max(-w, 0.0))
    geo.verts, geo.light = out, light
    return geo


def along(a, b):
    """Nearest point of the line a..b, carried on past its ends, and how far along it that is."""
    d = b - a
    n = d.length_squared
    return (lambda v: a + d * ((v - a).dot(d) / n)), (lambda v: (v - a).dot(d) / n)


def facing(geo, way):
    """Turn a sheet over if it shows its back to way(face centre)."""
    s = sum(geo.face_normal(i).dot(way(geo.face_center(i))) for i in range(len(geo.faces)))
    if s < 0:
        geo.faces = [f[::-1] for f in geo.faces]
    return geo


def mouth(tube_geo, seg, axis, depth, color, shrink=0.72):
    """Open the flat end of a tube(): takes the lid off and lines the inside with something dark."""
    tube_geo.faces.pop()
    tube_geo.colors.pop()
    tube_geo.set(solid=False)
    rim = tube_geo.verts[-seg:]
    c = sum(rim, Vector()) / seg
    up = Vector(axis).normalized()
    rows = [[v.copy() for v in rim], [c + (v - c) * 0.84 + up * depth * 0.4 for v in rim],
            [c + (v - c) * shrink + up * depth for v in rim], [c + (v - c) * 0.05 + up * depth * 1.3 for v in rim]]
    g = sheet(rows, [color] * 3, light=[0.9, 0.55, 0.3, 0.2], closed=True)
    return facing(g, lambda p: c - up * 0.2 - p).set(ao=0.0, occlude=False)


# ---------------------------------------------------------------- nodes

class Node:
    """One node of the exported tree. pivot is in world coordinates."""

    def __init__(self, name, pivot=(0, 0, 0), parent=None, cap=False):
        self.name = name
        self.pivot = Vector(pivot)
        self.parent = parent
        self.geos = []
        self.cap = cap or name.startswith("cap_")
        self.obj = None
        # Which of the alternative heads this node belongs to; None for the body. Heads share one place,
        # so no head may shade another, and only the first shades the body.
        self.variant = parent.variant if parent is not None else None

    def add(self, *geos, **kw):
        for g in geos:
            if isinstance(g, (list, tuple)):
                self.add(*g, **kw)
            else:
                if kw:
                    g.set(**kw)
                self.geos.append(g)
        return self


def reset_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


# (roughness, specular) so previews hint at the surface; the game has its own shading.
_FINISH = {"cloth": (0.95, 0.1), "skin": (0.6, 0.25), "lacquer": (0.22, 0.6), "steel": (0.2, 0.9), "wood": (0.7, 0.2),
           "stone": (0.85, 0.2), "paper": (0.9, 0.1), "leather": (0.5, 0.35), "wet": (0.1, 0.8)}


def vertex_material(mat=None):
    """Vertex RGB as albedo, alpha drives emission. Opaque. One per name in MATERIALS, or the plain one."""
    if mat is not None and mat not in MATERIALS:
        raise ValueError("unknown material %r, expected one of %s" % (mat, ", ".join(MATERIALS)))
    name = mat or "sev_vertex"
    m = bpy.data.materials.get(name)
    if m:
        return m
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    m.use_backface_culling = True  # as in the game, so previews show the holes the game would
    nt = m.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    att = nt.nodes.new("ShaderNodeAttribute")
    att.attribute_name = "Col"
    mul = nt.nodes.new("ShaderNodeMath")
    mul.operation = "MULTIPLY"
    mul.inputs[1].default_value = 2.2
    nt.links.new(att.outputs["Color"], bsdf.inputs["Base Color"])
    nt.links.new(att.outputs["Color"], bsdf.inputs["Emission Color"])
    nt.links.new(att.outputs["Alpha"], mul.inputs[0])
    nt.links.new(mul.outputs[0], bsdf.inputs["Emission Strength"])
    rough, spec = _FINISH.get(mat, (0.62, 0.25))
    bsdf.inputs["Roughness"].default_value = rough
    bsdf.inputs["Specular IOR Level"].default_value = spec
    return m


def _hemisphere(n, seed=7):
    rnd = random.Random(seed)
    out = []
    for i in range(n):
        u = (i + rnd.random()) / n
        phi = i * 2.399963
        r = math.sqrt(u)
        out.append(Vector((r * math.cos(phi), r * math.sin(phi), math.sqrt(1 - u))))
    return out


def _bvh(geos):
    verts, faces = [], []
    for g in geos:
        base = len(verts)
        verts += g.verts
        faces += [[base + i for i in f] for f in g.faces]
    return BVHTree.FromPolygons(verts, faces) if faces else None


def _inside(tree, p):
    """Ray parity test against one closed solid."""
    d = Vector((0.5377, 0.3119, 0.7833)).normalized()
    o, hits = p, 0
    while hits < 16:
        hit = tree.ray_cast(o, d)[0]
        if hit is None:
            break
        hits += 1
        o = hit + d * 1e-5
    return hits % 2 == 1


def _buried_faces(geos):
    """Faces lying wholly inside another solid of the same node: never visible."""
    solids = []
    for g in geos:
        if not g.verts:
            solids.append((g, None, Vector((1, 1, 1)), Vector()))  # keeps its place in the list, holds nothing
            continue
        lo = Vector((min(v.x for v in g.verts), min(v.y for v in g.verts), min(v.z for v in g.verts)))
        hi = Vector((max(v.x for v in g.verts), max(v.y for v in g.verts), max(v.z for v in g.verts)))
        solids.append((g, _bvh([g]), lo, hi))
    out = []
    for g, _, _, _ in solids:
        cache = {}

        def within(p, key, g=g):
            if key not in cache:
                cache[key] = any(o is not g and o.occlude and o.solid and all(lo[k] <= p[k] <= hi[k] for k in range(3))
                                 and _inside(tree, p) for o, tree, lo, hi in solids)
            return cache[key]

        out.append({i for i, f in enumerate(g.faces)
                    if all(within(g.verts[v], v) for v in f) and within(g.face_center(i), -1 - i)})
    return out


def build(nodes, grad=(0.0, 1.75, 0.76, 1.08), ao_dist=0.16, ao_strength=0.75, ao_rays=40, ground_ao=True,
          cull=False, slot_of=None):
    """Create the Blender objects. grad = (z0, z1, factor at z0, factor at z1).
    The AO ground plane spans +/-3 m. cull=True also drops faces buried inside
    other closed solids of the same node (slow for nodes with very many solids)."""
    trees = {}

    def around(variant):
        """What casts shade on the body (with the first head) or on one of the other heads."""
        seen = variant or 0
        if seen not in trees:
            occluders = [g for n in nodes if not n.cap and (n.variant is None or n.variant == seen)
                         for g in n.geos if g.occlude]
            if ground_ao:
                occluders.append(Geo([(-3, -3, -0.002), (3, -3, -0.002), (3, 3, -0.002), (-3, 3, -0.002)],
                                     [[0, 1, 2, 3]]))
            trees[seen] = (_bvh(occluders), [g.join for g in occluders for _ in g.faces])
        return trees[seen]

    dirs = _hemisphere(ao_rays)
    z0, z1, f0, f1 = grad

    def occlusion(p, nrm, join):
        q = Vector((0, 0, 1)).rotation_difference(nrm).to_matrix()
        o = p + nrm * 0.004
        acc = 0.0
        for d in dirs:
            w = q @ d
            hit, hn, face, dist = tree.ray_cast(o, w, ao_dist)
            if hit is not None and join is not None and joins[face] == join:
                continue
            # back-face hits mean the point is buried inside a solid: it only shows
            # when a joint bends, so it must not be darkened.
            if hit is not None and hn.dot(w) < 0:
                acc += 1.0 - (dist / ao_dist) ** 2
        return acc / len(dirs)

    for node in nodes:
        tree, joins = around(node.variant)
        verts, faces, cols, flats, sharp_keys, mats, slots_ = [], [], [], [], [], [], []
        buried = _buried_faces(node.geos) if cull and not node.cap else [set() for _ in node.geos]
        for g, hidden in zip(node.geos, buried):
            base = len(verts)
            verts += [v - node.pivot for v in g.verts]
            vn = [Vector() for _ in g.verts]
            fns = []
            for i, f in enumerate(g.faces):
                fn = g.face_normal(i)
                fns.append(fn)
                for v in f:
                    vn[v] += fn
            occ = {}
            if g.ao > 0 and tree is not None and not node.cap:
                for i, v in enumerate(g.verts):
                    occ[i] = occlusion(v, vn[i].normalized() if vn[i].length > 1e-9 else Vector((0, 0, 1)), g.join)
            edges = {}
            for i, f in enumerate(g.faces):
                if i in hidden:
                    continue
                faces.append([base + v for v in f])
                flats.append(g.flat)
                mats.append(g.mat)
                c = g.colors[i]
                if slot_of is not None:
                    slots_.append(slot_of(c) if g.slot is None else g.slot)
                corner = []
                for k, v in enumerate(f):
                    e = tuple(sorted((base + v, base + f[(k + 1) % len(f)])))
                    edges.setdefault(e, []).append(fns[i])
                    lit = 1.0
                    if c[3] < 0.25 and g.grad:
                        t = min(max((g.verts[v].z - z0) / (z1 - z0), 0.0), 1.0)
                        lit = f0 + (f1 - f0) * t
                    if g.light:
                        lit *= g.light[v]
                    a = occ.get(v, 0.0) * g.ao * ao_strength if c[3] < 0.25 else 0.0
                    # shadows lean cool violet, never to black
                    corner.append((min(c[0] * lit * (1 - a * 0.92), 1.0), min(c[1] * lit * (1 - a), 1.0),
                                   min(c[2] * lit * (1 - a * 0.78), 1.0), c[3]))
                cols.append(corner)
            limit = math.cos(math.radians(g.sharp))
            sharp_keys += [e for e, ns in edges.items() if len(ns) == 2 and ns[0].dot(ns[1]) < limit]

        if faces:
            me = bpy.data.meshes.new(node.name)
            used = sorted({v for f in faces for v in f})
            remap = {v: i for i, v in enumerate(used)}
            me.from_pydata([tuple(verts[v]) for v in used], [], [[remap[v] for v in f] for f in faces])
            sharp_keys = [(remap[a], remap[b]) for a, b in sharp_keys if a in remap and b in remap]
            me.update()
            for p, flat in zip(me.polygons, flats):
                p.use_smooth = not flat
            sharp = set(sharp_keys)
            flags = [tuple(sorted(e.vertices)) in sharp for e in me.edges]
            att = me.attributes.get("sharp_edge") or me.attributes.new("sharp_edge", "BOOLEAN", "EDGE")
            att.data.foreach_set("value", flags)
            col = me.color_attributes.new("Col", "FLOAT_COLOR", "CORNER")
            flat_cols = []
            for p in me.polygons:
                for k in range(p.loop_total):
                    flat_cols.extend(cols[p.index][k])
            col.data.foreach_set("color", flat_cols)
            me.color_attributes.active_color = col
            if slot_of is not None:  # exported as TEXCOORD_0: u is the cloth slot over four
                uv = me.uv_layers.new(name="slot")
                uv.data.foreach_set("uv", [x for p in me.polygons for _ in range(p.loop_total)
                                           for x in (slots_[p.index] / 4.0, 0.0)])
            slots = sorted(set(mats), key=lambda m: -1 if m is None else MATERIALS.index(m))
            for m in slots:
                me.materials.append(vertex_material(m))
            me.polygons.foreach_set("material_index", [slots.index(m) for m in mats])
            ob = bpy.data.objects.new(node.name, me)
        else:
            ob = bpy.data.objects.new(node.name, None)
        bpy.context.scene.collection.objects.link(ob)
        assert ob.name == node.name, "duplicate node name " + node.name
        node.obj = ob
    for node in nodes:
        if node.parent is not None:
            node.obj.parent = node.parent.obj
            node.obj.location = node.pivot - node.parent.pivot
        else:
            node.obj.location = node.pivot
    for node in nodes:
        if node.obj.type == "MESH":
            mod = node.obj.modifiers.new("weighted", "WEIGHTED_NORMAL")
            mod.keep_sharp = True
            mod.weight = 60
    bpy.context.view_layer.update()
    return {n.name: n.obj for n in nodes}


def triangle_count(objects=None):
    total = 0
    for ob in (objects if objects is not None else bpy.context.scene.objects):
        if ob.type == "MESH":
            total += sum(p.loop_total - 2 for p in ob.data.polygons)
    return total


def export_glb(path, objects=None):
    """+Y up, COLOR_0 (RGBA), modifiers applied, no textures or animations. TEXCOORD_0 only where
    there are cloth slots. Materials are
    names only: one primitive each, so the renderer can tell cloth from steel."""
    objects = list(objects or bpy.context.scene.objects)
    bpy.ops.object.select_all(action="DESELECT")
    for ob in objects:
        ob.select_set(True)
    # The exporter drops the alpha of COLOR_0 (our emissive amount) when the material reads the colours
    # itself, so bare materials of the same names stand in while it writes.
    stand_ins = {}
    for ob in objects:
        for m in (ob.data.materials if ob.type == "MESH" else ()):
            if m is not None and m not in stand_ins:
                name, m.name = m.name, m.name + "_preview"
                bare = bpy.data.materials.new(name)
                bare.use_nodes = True
                bare.use_backface_culling = True
                bare.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (1, 1, 1, 1)
                stand_ins[m] = (name, bare)

    def swap(pairs):
        for me in {ob.data for ob in objects if ob.type == "MESH"}:
            for i, m in enumerate(me.materials):
                if m in pairs:
                    me.materials[i] = pairs[m]

    swap({m: bare for m, (_, bare) in stand_ins.items()})
    bpy.ops.export_scene.gltf(
        filepath=path, export_format="GLB", use_selection=True, export_yup=True, export_apply=True,
        export_animations=False, export_skins=False, export_morph=False, export_cameras=False,
        export_lights=False, export_materials="EXPORT",
        export_texcoords=any(ob.type == "MESH" and ob.data.uv_layers for ob in objects), export_normals=True,
        export_tangents=False, export_vertex_color="ACTIVE", export_all_vertex_colors=False,
        export_active_vertex_color_when_no_material=True, export_extras=False)
    swap({bare: m for m, (_, bare) in stand_ins.items()})
    for m, (name, bare) in stand_ins.items():
        bpy.data.materials.remove(bare)
        m.name = name


def save_blend(path):
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.wm.save_as_mainfile(filepath=path, compress=True)
