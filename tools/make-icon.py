#!/usr/bin/env python3
"""Draw the launcher icon: a lime zombie face on a cut disc, parted by a pale blade gap.
The Try-out's is a single leg in blue on orange, so that the two are told apart at a glance.

Standard library only. Writes the adaptive layers into app/android/res/mipmap-*, or app/android/tryout/res/mipmap-*.
    tools/make-icon.py [--tryout] [--preview out.png]
"""
import math
import pathlib
import struct
import sys
import zlib

ANDROID = pathlib.Path(__file__).resolve().parent.parent / "app" / "android"
SIZES = {"mdpi": 108, "hdpi": 162, "xhdpi": 216, "xxhdpi": 324, "xxxhdpi": 432}
SS = 3  # supersamples per axis


def png(path, size, pixels):
    raw = b"".join(b"\0" + bytes(pixels[y * size * 4:(y + 1) * size * 4]) for y in range(size))

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def mix(a, b, t):
    t = min(1.0, max(0.0, t))
    return tuple(a[i] + (b[i] - a[i]) * t for i in range(3))


def disc(x, y, cx, cy, r):
    return math.hypot(x - cx, y - cy) <= r


# The cut runs from lower left to upper right. d > 0 is above it.
ANGLE = math.radians(-34)
DX, DY = math.cos(ANGLE), math.sin(ANGLE)
NX, NY = DY, -DX
SLIDE, PART = 0.028, 0.020
R = 0.285


def face(x, y):
    """Colour of the whole face at (x, y), centred on 0, or None outside it."""
    d = math.hypot(x, y)
    if d > R + 0.022:
        return None
    if d > R:
        return (38, 20, 62)
    col = mix((196, 250, 84), (98, 190, 52), (x * 0.5 + y) / R * 0.6 + 0.35)
    # Brow shadow and cheek.
    if disc(x, y, 0.0, 0.34, 0.30):
        col = mix(col, (70, 150, 46), 0.25)
    # Eyes: one wide, one heavy-lidded.
    for cx, cy, r, lid in ((-0.105, -0.062, 0.083, None), (0.112, -0.050, 0.064, -0.070)):
        if disc(x, y, cx, cy, r + 0.016):
            col = (40, 78, 34)
        if disc(x, y, cx, cy, r):
            col = (255, 250, 222)
            if disc(x, y, cx + 0.014, cy + 0.012, r * 0.40):
                col = (34, 18, 52)
            if disc(x, y, cx - 0.004, cy - 0.006, r * 0.13):
                col = (255, 255, 255)
            if lid is not None and y < lid + (x - cx) * 0.25:
                col = (116, 196, 52)
    # A crooked grin with two teeth.
    my = 0.115 + 0.018 * math.sin(x * 26.0)
    if (x / 0.150) ** 2 + ((y - my) / 0.058) ** 2 <= 1.0 and y > my - 0.026:
        col = (52, 22, 58)
        for tx, w in ((-0.055, 0.022), (0.045, 0.020)):
            if abs(x - tx) < w and y < my + 0.014:
                col = (255, 246, 214)
    # A stitch across the forehead.
    if abs(y + 0.185 - x * 0.18) < 0.008 and -0.02 < x < 0.13:
        col = (52, 112, 40)
    for sx in (0.01, 0.055, 0.10):
        if abs(x - sx) < 0.007 and abs(y + 0.185 - sx * 0.18) < 0.026:
            col = (52, 112, 40)
    return col


def foreground(u, v):
    x, y = u - 0.5, v - 0.5
    d = x * NX + y * NY
    # Each half is the face moved along and away from the cut.
    for side in (1.0, -1.0):
        ox = x - side * (DX * SLIDE + NX * PART)
        oy = y - side * (DY * SLIDE + NY * PART)
        if (ox * NX + oy * NY) * side >= 0.0:
            c = face(ox, oy)
            if c:
                return (*c, 255)
    # The blade: a tapered pale sliver along the cut.
    along = x * DX + y * DY
    w = 0.017 * max(0.0, 1.0 - (abs(along) / 0.40) ** 2)
    if abs(d) < w:
        return (*mix((255, 255, 255), (150, 244, 236), abs(d) / max(w, 1e-6)), 255)
    if abs(d) < w * 2.6 and abs(along) < 0.40:
        return (64, 230, 214, int(120 * (1 - (abs(d) - w) / (w * 1.6 + 1e-6))))
    return (0, 0, 0, 0)


def background(u, v):
    x, y = u - 0.5, v - 0.5
    col = mix((66, 40, 112), (20, 12, 40), v * 1.1)
    col = mix(col, (255, 122, 62), max(0.0, 1.0 - math.hypot(x, y - 0.30) / 0.46) * 0.75)
    col = mix(col, (150, 110, 220), max(0.0, 1.0 - math.hypot(x, y) / 0.40) * 0.35)
    return (*col, 255)


def limb(x, y, a, b, ra, rb):
    """Signed distance to a tapered limb from a to b."""
    dx, dy = b[0] - a[0], b[1] - a[1]
    t = min(1.0, max(0.0, ((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy)))
    return math.hypot(x - a[0] - dx * t, y - a[1] - dy * t) - (ra + (rb - ra) * t)


HIP, KNEE, ANKLE = (-0.060, -0.175), (0.062, -0.010), (-0.052, 0.120)
HEEL, TOE = (-0.062, 0.178), (0.105, 0.186)


def leg(x, y):
    """Colour of a hopping leg at (x, y), centred on 0, or None outside it."""
    # The open hip: a red face with a pale star, a little on the skew.
    fx, fy = (x - HIP[0]) * 0.80 + (y - HIP[1]) * 0.60, (y - HIP[1]) * 0.80 - (x - HIP[0]) * 0.60
    face = math.hypot(fx / 0.088, fy / 0.046) - 1.0
    turn = math.atan2(fy * 1.9, fx)
    rag = math.hypot(fx / 0.106, fy / 0.064) - 1.0 - 0.22 * abs(math.sin(turn * 3.5))
    thigh = limb(x, y, HIP, KNEE, 0.084, 0.064)
    shin = limb(x, y, KNEE, ANKLE, 0.064, 0.050)
    shoe = min(limb(x, y, HEEL, TOE, 0.058, 0.050), limb(x, y, ANKLE, HEEL, 0.050, 0.056))
    # The sole is flat.
    shoe = max(shoe, y - 0.226)
    if face < 0.0:
        star = 0.46 + 0.16 * math.cos(math.atan2(fy * 1.9, fx) * 5.0)
        return (255, 214, 196) if face + 1.0 < star else (214, 52, 62)
    if rag < 0.0:
        return (22, 58, 104)
    if shoe < 0.0:
        if y > 0.196:
            return (255, 246, 214)
        if abs(x - 0.02 - (y - 0.15) * 0.6) < 0.010 or abs(x - 0.052 - (y - 0.15) * 0.6) < 0.010:
            return (255, 246, 214)
        return (158, 84, 190)
    if min(thigh, shin) < 0.0:
        # A runner's stripe down the front.
        top, bend, end = (HIP[0] + 0.027, HIP[1] - 0.020), (KNEE[0] + 0.036, KNEE[1]), (ANKLE[0] + 0.020, ANKLE[1] + 0.017)
        if min(limb(x, y, top, bend, 0.009, 0.009), limb(x, y, bend, end, 0.009, 0.009)) < 0.0:
            return (236, 240, 250)
        return mix((46, 118, 196), (24, 66, 128), (y + 0.2) / 0.36)
    if min(thigh, shin, shoe) < 0.020 or rag < 0.26:
        return (30, 18, 54)
    return None


def tryout_foreground(u, v):
    x, y = u - 0.5, v - 0.5
    c = leg(x, y)
    if c:
        return (*c, 255)
    # Where it has hopped from: dashes, as on the floor.
    d = math.hypot(x + 0.150, y - 0.235)
    a = math.atan2(y - 0.235, x + 0.150)
    if abs(d - 0.105) < 0.012 and -2.9 < a < -0.75 and math.sin(a * 9.0) > -0.25:
        return (255, 246, 214, 255)
    return (0, 0, 0, 0)


def tryout_background(u, v):
    x, y = u - 0.5, v - 0.5
    col = mix((255, 176, 40), (232, 92, 24), v * 1.1 - 0.05)
    col = mix(col, (255, 226, 120), max(0.0, 1.0 - math.hypot(x, y + 0.04) / 0.36) * 0.55)
    return (*col, 255)


def render(size, layer):
    out = bytearray(size * size * 4)
    ss = SS if layer in (foreground, tryout_foreground) else 1
    for py in range(size):
        for px in range(size):
            acc = [0.0, 0.0, 0.0, 0.0]
            for j in range(ss):
                for i in range(ss):
                    r, g, b, a = layer((px + (i + 0.5) / ss) / size, (py + (j + 0.5) / ss) / size)
                    acc[0] += r * a
                    acc[1] += g * a
                    acc[2] += b * a
                    acc[3] += a
            o = (py * size + px) * 4
            if acc[3] > 0:
                out[o:o + 3] = bytes(min(255, int(c / acc[3] + 0.5)) for c in acc[:3])
                out[o + 3] = min(255, int(acc[3] / (ss * ss) + 0.5))
    return out


def preview(path, back, front, size=432):
    bg, fg = render(size, back), render(size, front)
    for y in range(size):
        for x in range(size):
            o = (y * size + x) * 4
            a = fg[o + 3] / 255
            for k in range(3):
                bg[o + k] = int(fg[o + k] * a + bg[o + k] * (1 - a))
            # A launcher's round mask shows the middle two thirds.
            if math.hypot(x - size / 2, y - size / 2) > size * 0.333:
                bg[o + 3] = 0
    png(pathlib.Path(path), size, bg)


if __name__ == "__main__":
    args = sys.argv[1:]
    res, back, front = ANDROID / "res", background, foreground
    if args[:1] == ["--tryout"]:
        args = args[1:]
        res, back, front = ANDROID / "tryout" / "res", tryout_background, tryout_foreground
    if len(args) == 2 and args[0] == "--preview":
        preview(args[1], back, front)
    elif args:
        sys.exit(__doc__)
    else:
        for density, size in SIZES.items():
            png(res / f"mipmap-{density}" / "ic_launcher_background.png", size, render(size, back))
            png(res / f"mipmap-{density}" / "ic_launcher_foreground.png", size, render(size, front))
        print(f"icons written to {res}")
