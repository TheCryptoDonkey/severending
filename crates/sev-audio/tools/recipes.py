"""What each clip is made of. Sounds are named pack/stem; see fetch.py for the packs."""

from functools import lru_cache
from pathlib import Path

import numpy as np

from scipy import signal

from dsp import *  # noqa: F403

RAW = Path(__file__).resolve().parents[3] / "docs/local/sound/raw"
KINDS = {".wav", ".ogg", ".flac", ".mp3"}

TITLES = {
    "swishes-sound-pack": "Swishes Sound Pack",
    "swish-bamboo-stick-weapon-swhoshes": "Bamboo stick swooshes",
    "20-sword-sound-effects-attacks-and-clashes": "20 Sword Sound Effects",
    "zombies-sound-pack": "Zombies Sound Pack",
    "rpg-sound-pack": "RPG Sound Pack",
    "zombie-moans": "Zombie moans",
    "undead-moans": "Undead Moans",
    "zombie-noises-and-moans": "Zombie noises and moans",
    "zombie-moans-01-by-emopreben": "Zombie Moans 01",
    "oooooooooooooo": "OoOoOoOoOoOoOo",
    "80-cc0-creature-sfx": "80 CC0 creature SFX",
    "80-cc0-creture-sfx-2": "80 CC0 creature SFX 2",
    "100-cc0-sfx": "100 CC0 SFX",
    "100-cc0-sfx-2": "100 CC0 SFX 2",
    "100-cc0-metal-and-wood-sfx": "100 CC0 metal and wood SFX",
    "75-cc0-breaking-falling-hit-sfx": "75 CC0 breaking, falling, hit SFX",
    "80-cc0-rpg-sfx": "80 CC0 RPG SFX",
    "40-cc0-water-splash-slime-sfx": "40 CC0 water, splash, slime SFX",
    "50-rpg-sound-effects": "50 RPG sound effects",
    "different-steps-on-wood-stone-leaves-gravel-and-mud": "Different steps",
    "various-paper-sound-effects": "Various Paper Sound Effects",
    "fabric-rustling": "Fabric Rustling",
    "202-more-sound-effects": "202 More Sound Effects",
    "thwack-sounds": "Thwack Sounds",
    "tree-chop-fall-thud": "Tree chop fall thud",
    "15-vocal-male-strainhurtpainjump-sounds": "15 vocal male strain sounds",
    "fantasy-weapons-and-apparel-sfx-library": "Fantasy Weapons and Apparel",
    "20-rustles-dry-leaves": "20 Rustles of dry leaves",
    "crickets-ambient-noise-loopable": "Crickets Ambient Noise",
    "cc0-nature-rain-water-ambiences-11-long-field-recordings-%C2%B7-52-min": "Nature, Rain and Water Ambiences",
    "park-ambiences": "Park Ambiences",
    "VCSL": "Versilian Community Sample Library",
}

used = set()


@lru_cache(None)
def find(name):
    pack, stem = name.split("/", 1)
    hits = [
        p
        for p in (RAW / pack).rglob("*")
        if p.suffix.lower() in KINDS and p.stem == stem and "__MACOSX" not in p.parts
    ]
    if len(hits) != 1:
        raise LookupError(f"{name}: {len(hits)} files")
    return hits[0]


@lru_cache(None)
def raw(name):
    x = read(find(name))
    x.setflags(write=False)
    return x


def s(name, semi=0.0, dur=None, tail=None, low=70, high=None, at=0.05, start=0.0):
    """A recording: cut to its first sound, pitched, filtered, at peak 1."""
    p = find(name)
    rel = p.relative_to(RAW).as_posix()
    used.add(rel.replace(".x/", "!", 1) if ".x/" in rel else rel)
    x = raw(name)[n(start) :]
    x = trim(hp(x, low), at)
    if semi:
        x = speed(x, semis(semi))
    if high:
        x = lp(x, high)
    if dur:
        x = length(x, dur, tail)
    return norm(x)


def sfx(make, **k):
    return {"kind": "sfx", "make": make, **k}


# ---- blade -----------------------------------------------------------------------

AIR = "sfx100b/sfx100v2_air_03"


def swing():
    out = []
    for i, (body, semi, tip, up) in enumerate(
        [
            (11, 3, 10, 0),
            (17, 2, 11, -2),
            (15, 4, 12, -4),
            (16, 1, 13, 1),
            (14, 5, 10, -3),
            (20, 6, 11, 2),
        ]
    ):
        b = s(f"bamboo/swosh-{body}", semi, 0.26, 0.16, low=170)
        b = shape(shelf(b, 1_800, 7), [(0, 1), (0.12, 1), (0.2, 0.35), (0.26, 0)])
        air = shape(s(AIR, up - 3, 0.2, 0.1, low=1_500, high=9_000), [(0, 0), (0.05, 1), (0.2, 0)])
        tip = s(f"swishes/swish-{tip}", 2, 0.12, low=250)
        out.append(layer((b, 0, 0), (tip, 0.02, -5), (air, 0.01, -13)))
    return out


def swing_heavy():
    out = []
    for body, start, semi, second in [(43, 0, 2, 22), (40, 0.05, 1, 12), (42, 0, 0, 14), (29, 0.28, 3, 15)]:
        b = s(f"bamboo/swosh-{body}", semi, 0.42, 0.2, low=110, start=start)
        b = shelf(b, 1_200, 7)
        c = shelf(s(f"bamboo/swosh-{second}", -4, 0.34, 0.2, low=140), 1_500, 5)
        air = shape(s(AIR, -9, 0.3, 0.15, low=900, high=6_000), [(0, 0), (0.1, 1), (0.3, 0)])
        out.append(layer((b, 0, 0), (c, 0.05, -3), (air, 0.04, -14)))
    return out


def spin():
    out = []
    for a, b, c, k in [(14, 17, 42, 0), (16, 15, 43, 1), (22, 11, 40, -1)]:
        parts = []
        for i, (which, at, semi, g) in enumerate([(a, 0.0, 0, -3), (b, 0.15, 4, 0), (c, 0.31, 1, -3)]):
            x = shelf(s(f"bamboo/swosh-{which}", semi + k, 0.27, 0.15, low=150), 1_500, 7)
            parts.append((x, at, g))
            air = shape(s(AIR, semi - 4, 0.2, 0.1, low=1_500, high=9_000), [(0, 0), (0.06, 1), (0.2, 0)])
            parts.append((air, at + 0.02, g - 14))
        out.append(length(layer(*parts), 0.62, 0.12))
    return out


RIPS = [
    ("paper/paper_ripped_-_1", 0.17, -2),
    ("paper/paper_ripped_-_1", 0.0, -4),
    ("more202/Velcro_02", 0.1, -7),
    ("paper/paper_ripped_-_1", 0.24, 1),
    ("more202/Velcro_03", 0.2, -8),
    ("paper/paper_sound_-_1", 0.05, 0),
]


def rip(i, dur, semi=0):
    name, start, k = RIPS[i % len(RIPS)]
    x = s(name, k + semi, dur, dur * 0.6, low=350, high=8_500, at=0.12, start=start)
    return fade(x, 0.004, 0.0)


# A cut at the waist: knock, short bright blade, the robe parting, the lighter
# knock of the other half. Dry on purpose: nothing here may sound wet.
def slice_():
    # Two woods for each: one with body, one hollow enough for a phone's speaker.
    knocks = ["metalwood/wood_hammer_01", "metalwood/wood_misc_08", "metalwood/wood_hit_08"]
    knocks += ["metalwood/wood_misc_06", "metalwood/wood_hit_07", "metalwood/wood_hammer_02"]
    hollow = ["vcsl/wood_click_f_rr1", "vcsl/wood_click_f_rr2", "vcsl/wood_click_ff"]
    blades = ["swords/sword.3", "swords/sword.4", "swords/sword.6", "swords/sword.1", "swords/sword.3", "swords/sword.4"]
    tune = [0, -2, 1, 0, 2, -1]
    out = []
    for i in range(6):
        knock = decay(s(knocks[i], tune[i], 0.2, low=80), 0.22)
        tok = decay(s(hollow[i % 3], tune[i] - 8, 0.2, low=200), 0.2)
        body = decay(s("vcsl/HDrumL_HitMuted_v3_rr1_Sum", 3 + tune[i], 0.2, low=70), 0.2)
        slap = s(f"vcsl/slapstick_rr{i % 3 + 1}", tune[i], 0.09, low=400)
        blade = decay(s(blades[i], tune[i] - 3, 0.3, low=2_200, high=10_000, at=0.2), 0.3)
        other = decay(s(hollow[(i + 1) % 3], tune[i] - 12, 0.14, low=150), 0.14)
        out.append(
            layer((knock, 0, 0), (tok, 0, -1), (body, 0, -3), (slap, 0, -5), (blade, 0.002, -7), (rip(i, 0.24), 0.03, -8), (other, 0.115, -8))
        )
    return out


# A shoulder: one woody knock and a short ring.
def clack():
    top = ["vcsl/wood_click_f_rr1", "vcsl/wood_click_f_rr2", "vcsl/wood_click_ff"]
    top += ["vcsl/wood_click3_vl2", "vcsl/wood_click2_mp", "metalwood/wood_hit_07"]
    tune = [-3, -1, -4, 0, -2, 2]
    blades = ["rpg80/blade_01", "rpg80/blade_03", "swords/sword.6", "rpg80/blade_02", "swords/sword.3", "rpg80/blade_01"]
    out = []
    for i in range(6):
        knock = decay(s(top[i], tune[i], 0.2, low=180), 0.2)
        wood = decay(s(f"vcsl/LogDrumHi_MedM_v{i % 3 + 1}_rr1_Sum", tune[i] + 11, 0.14, low=200), 0.13)
        blade = decay(s(blades[i], tune[i], 0.2, low=2_500, high=11_000, at=0.2), 0.2)
        slap = s(f"vcsl/slapstick_rr{(i + 1) % 3 + 1}", 3, 0.05, low=600)
        out.append(layer((knock, 0, 0), (wood, 0, -5), (slap, 0, -8), (blade, 0.002, -7), (rip(i + 1, 0.16, 3), 0.025, -11)))
    return out


# A wrist: a small, high tick and a snip of cloth.
def snick():
    top = [f"vcsl/Claves{a}_Hit_v{v}_rr1_Mid" for v in (3, 2, 1) for a in (1, 2)]
    tune = [0, 2, -2, 3, 1, -1]
    out = []
    for i in range(6):
        tick = decay(s(top[i], tune[i], 0.12, low=400), 0.09)
        blade = decay(s(f"rpg80/blade_0{i % 3 + 1}", 3 + tune[i], 0.12, low=3_000, high=12_000, at=0.2), 0.12)
        tap = decay(s("vcsl/wood_click3_vl1", 4 + tune[i], 0.08, low=300), 0.08)
        out.append(layer((tick, 0, 0), (tap, 0, -4), (blade, 0.001, -8), (rip(i + 2, 0.1, 6), 0.02, -9)))
    return out


# ---- body ------------------------------------------------------------------------


def bat():
    knocks = ["metalwood/wood_hammer_02", "metalwood/wood_hit_09", "breaking/bfh1_wood_hit_01"]
    knocks += ["breaking/bfh1_wood_hit_03", "metalwood/wood_misc_06", "sfx100b/sfx100v2_wood_hit_02"]
    thumps = ["thwack/thwack-02", "sfx100b/sfx100v2_hit_02", "thwack/thwack-06"]
    out = []
    for i in range(6):
        k = [0, 2, 3, 1, -3, 2][i]
        a = decay(s(knocks[i], k, 0.22, low=90), 0.24)
        b = decay(s(thumps[i % 3], k, 0.2, low=90), 0.2)
        c = s(f"vcsl/slapstick_quiet_rr{i % 2 + 1}", -3 + k, 0.06, low=500)
        out.append(shelf(layer((a, 0, 0), (b, 0, -2), (c, 0, -4)), 900, 3))
    return out


def whiff():
    out = []
    for which, semi, tip in [(1, 5, 10), (4, 7, 12), (8, 4, 11), (6, 8, 13)]:
        a = s(f"swishes/swish-{which}", semi, 0.15, low=200)
        b = s(f"swishes/swish-{tip}", 5, 0.1, low=300)
        air = shape(s(AIR, 0, 0.16, 0.1, low=1_800, high=9_000), [(0, 0), (0.05, 1), (0.16, 0)])
        out.append(layer((a, 0, 0), (b, 0.015, -3), (air, 0, -9)))
    return out


def dodge():
    out = []
    for which, cloth, semi in [(17, 2, 5), (12, 4, 7), (16, 3, 6)]:
        a = shelf(s(f"bamboo/swosh-{which}", semi, 0.2, low=220), 1_800, 8)
        b = s(f"kenney/cloth{cloth}", 3, 0.24, low=250, high=8_000)
        air = shape(s(AIR, 2, 0.2, 0.1, low=2_000), [(0, 0), (0.07, 1), (0.2, 0)])
        out.append(layer((a, 0, 0), (b, 0.03, -6), (air, 0.02, -8)))
    return out


def jump():
    out = []
    for i, (cloth, boot) in enumerate([(2, 1), (4, 3), (3, 2)]):
        a = s(f"apparel/boots-leather-jump-0{boot}", 3, 0.14, low=110)
        b = s(f"kenney/cloth{cloth}", 4, 0.2, low=300, high=7_000)
        # A little upward sweep of air, so the ear hears "up".
        c = bend(s(f"swishes/swish-{4 + i}", 2, 0.15, low=200), [(0, 0.8), (1, 1.6)], 0.12)
        out.append(layer((a, 0, 0), (b, 0.015, -4), (c, 0.03, -3)))
    return out


def land():
    out = []
    for i, (boot, book) in enumerate([(1, 1), (2, 2), (3, 3), (1, 2)]):
        a = s(f"apparel/boots-leather-jump-0{boot}", [0, 1, -1, 3][i], 0.2, low=70)
        b = s(f"kenney/bookPlace{book}", [-3, -2, -4, 0][i], 0.18, low=80, high=6_000)
        c = decay(s("vcsl/HDrumL_HitMuted_v2_rr1_Sum", [2, 4, 0, 5][i], 0.18, low=70), 0.16)
        g = s("steps/gravel", 2, 0.16, low=600, high=7_000, start=[0.0, 0.15, 0.3, 0.2][i])
        out.append(layer((a, 0, 0), (b, 0, -2), (c, 0, -4), (g, 0.01, -14)))
    return out


def roll():
    out = []
    for i in range(3):
        parts = [(s(f"kenney/cloth{[1, 2, 3][i]}", 1, 0.46, 0.2, low=180, high=7_000), 0, -4)]
        for k, (at, g) in enumerate([(0.02, -4), (0.17, 0), (0.33, -5)]):
            boot = s(f"apparel/boots-leather-step-0{(i + k) % 4 + 1}", k + i - 2, 0.14, low=80)
            book = s(f"kenney/bookPlace{(i + k) % 3 + 1}", -4 + k, 0.12, low=90, high=4_000)
            parts += [(boot, at, g), (book, at, g - 3)]
        out.append(length(layer(*parts), 0.5, 0.1))
    return out


def snag():
    out = []
    for i in range(3):
        a = rip([0, 3, 2][i], 0.16, [0, -3, -1][i])
        b = s(f"thwack/thwack-0{[2, 6, 7][i]}", [0, 2, 1][i], 0.18, low=80)
        c = s(f"kenney/bookPlace{i + 1}", -2, 0.15, low=100)
        out.append(layer((a, 0, -2), (b, 0.13, 0), (c, 0.13, -3)))
    return out


def step_soft():
    out = []
    for i, (foot, stone) in enumerate([(0, 0), (1, 4), (7, 2), (3, -2), (4, 1), (8, 3)]):
        a = s(f"kenney/footstep0{foot}", [0, -1, 1, 0, 3, -2][i], 0.11, low=130, high=7_000)
        b = s("steps/stone01", stone, 0.09, low=400, high=6_000)
        c = s(f"apparel/boots-leather-step-0{i % 4 + 1}", 2, 0.1, low=110)
        out.append(layer((a, 0, 0), (b, 0, -9), (c, 0, -5)))
    return out


def punch():
    out = []
    for i in range(4):
        k = [0, 2, -2, 3][i]
        a = decay(s(["sfx100b/sfx100v2_hit_01", "sfx100/hit_03", "sfx100b/sfx100v2_hit_02", "sfx100/hit_04"][i], k, 0.2, low=80), 0.2)
        b = decay(s(f"thwack/thwack-0{[2, 6, 2, 7][i]}", -2 + k, 0.2, low=70), 0.2)
        c = s(f"kenney/bookPlace{i % 3 + 1}", 1 + k, 0.1, low=200)
        d = decay(s("vcsl/HDrumL_HitMuted_v3_rr2_Sum", k, 0.2, low=60), 0.18)
        out.append(warm(layer((a, 0, 0), (b, 0, -2), (c, 0, -4), (d, 0, -4)), 1.3))
    return out


def kick():
    out = []
    for i in range(3):
        k = [0, 2, -2][i]
        w = s(f"swishes/swish-{[1, 4, 8][i]}", 2, 0.12, low=200)
        a = decay(s(["sfx100b/sfx100v2_hit_01", "sfx100/hit_03", "thwack/thwack-06"][i], -3 + k, 0.24, low=70, at=0.2), 0.24)
        b = decay(s("vcsl/TomL_HitM_v3_rr1_Mid", 2 + k, 0.24, low=70), 0.22)
        c = s(f"kenney/bookPlace{i + 1}", k - 2, 0.12, low=150)
        out.append(warm(layer((a, 0, 0), (b, 0, -3), (c, 0, -5), (w, 0.02, -10)), 1.3))
    return out


def glove_tap():
    out = []
    for i in range(3):
        parts = []
        for k, (at, g, up) in enumerate([(0.0, -1.5, 0), (0.2, 0, 1.3)]):
            a = s(f"kenney/bookPlace{(i + k) % 3 + 1}", 3 + up, 0.12, low=160)
            b = s(["kenney/handleSmallLeather", "kenney/dropLeather", "kenney/handleSmallLeather"][i], 4 + up, 0.12, low=200)
            c = decay(s("vcsl/BongoL_HitMuted2_v3_rr1_Mid", -2 + up, 0.12, low=120), 0.1)
            parts += [(a, at, g), (b, at + 0.01, g - 8), (c, at, g - 4)]
        out.append(layer(*parts))
    return out


def snap():
    out = []
    for i in range(3):
        a = s(f"vcsl/slapstick_rr{i + 1}", [0, 2, -2][i], 0.14, low=250, at=0.25)
        b = decay(s(f"vcsl/wood_click_f_rr{i % 2 + 1}", -4 + i, 0.14, low=150), 0.14)
        c = decay(s("sfx100/spring_03", i * 2, 0.22, low=1_500), 0.25)
        out.append(layer((a, 0, 0), (b, 0, -3), (c, 0.004, -12)))
    return out


def scuttle():
    rng = np.random.default_rng(5)
    taps = ["vcsl/wood_click_pp_rr1", "vcsl/wood_click_pp_rr2", "vcsl/wood_click_pp_rr3", "vcsl/Claves2_Hit_v1_rr1_Mid"]
    taps += ["vcsl/slapstick_quiet_rr1", "vcsl/BongoH_HitMuted1_v3_rr1_Mid"]
    out = []
    for _ in range(4):
        at, parts = 0.0, []
        for k in range(9):
            t = taps[int(rng.integers(len(taps)))]
            x = decay(s(t, float(rng.uniform(-4, 4)), 0.05, low=350), 0.05)
            parts.append((x, at, float(rng.uniform(-6, 0)) - (3 if k % 2 else 0)))
            at += float(rng.uniform(0.028, 0.046))
        out.append(layer(*parts))
    return out


# ---- voices ----------------------------------------------------------------------


def say(name, curve, dur, start=0.0, low=95, high=5_500, gain=None, tail=0.12, chest=0):
    """A voice bent along `curve`: (share of the finished clip, playing speed)."""
    x = length(bend(s(name, 0, None, low=low, high=high, at=0.12, start=start), curve, dur), dur, tail)
    if chest:
        # A hum with no overtones is lost on a phone: drive some out of it.
        x = shelf(warm(x, 2.5), 450, chest)
    return norm(shape(x, gain) if gain else x)


# "uuuh ... huh?": sags, then lifts at the end. Never a growl.
def groan():
    ask = [(0, 0.75), (0.08, 1), (0.42, 0.8), (0.5, 0.3), (0.6, 1), (0.8, 0.9), (0.86, 0.6)]
    return [
        say("undead/undead-2", [(0, 0.8), (0.15, 0.88), (0.55, 0.68), (0.7, 0.8), (1, 1.18)], 0.84, 0.6, gain=ask),
        say("creature2/grunt_07", [(0, 1.05), (0.45, 0.94), (0.7, 1.1), (1, 1.3)], 0.74, low=120, chest=9),
        say("undead/undead-4", [(0, 0.92), (0.15, 0.98), (0.55, 0.76), (0.7, 0.9), (1, 1.32)], 0.86, 0.35, gain=ask),
        say("creature1/grunt_02", [(0, 0.72), (0.5, 0.62), (0.75, 0.74), (1, 1.0)], 0.78, low=120, chest=11),
        say("undead/undead-1", [(0, 0.74), (0.15, 0.8), (0.55, 0.62), (0.7, 0.74), (1, 1.1)], 0.88, 0.9, gain=ask),
    ]


def moan():
    return [
        say("undead/undead-3", [(0, 0.8), (0.35, 1.0), (1, 0.72)], 1.15, 0.4, tail=0.35),
        say("ooo/oooooooooo", [(0, 1.0), (0.5, 1.15), (1, 0.85)], 1.2, 0.0, tail=0.35),
        say("undead/undead-1", [(0, 1.1), (0.3, 1.0), (1, 0.7)], 1.1, 0.5, tail=0.35),
        say("creature1/misc_09", [(0, 0.95), (0.4, 0.88), (1, 0.6)], 0.7, tail=0.25, low=120, chest=9),
        say("undead/undead-2", [(0, 0.6), (0.4, 0.78), (0.7, 0.62), (1, 0.7)], 1.25, 0.2, tail=0.4),
        say("creature1/troll_01", [(0, 0.8), (0.4, 0.95), (1, 0.6)], 0.72, tail=0.25, low=120, chest=5),
    ]


# "Oh!", "wuh?", "eep": surprised, not in pain.
def yelp():
    return [
        say("creature1/ooh", [(0, 1.0), (0.35, 1.45), (1, 1.0)], 0.24, tail=0.08, high=7_000),
        say("creature1/cute_02", [(0, 1.05), (1, 0.95)], 0.42, tail=0.12, high=7_000),
        say("creature1/troll_03", [(0, 1.2), (0.4, 1.6), (1, 1.0)], 0.27, tail=0.1, high=7_000),
        say("creature1/cute_03", [(0, 1.35), (0.5, 1.4), (1, 1.1)], 0.42, tail=0.12, high=7_000),
        say("creature1/hurt_04", [(0, 1.0), (0.4, 1.4), (1, 0.95)], 0.26, tail=0.08, high=7_000),
        say("creature1/howl", [(0, 0.85), (0.4, 1.05), (1, 0.7)], 0.5, tail=0.15, high=6_000),
    ]


# The whole crowd: "awww", each voice at its own time, sliding down.
def sigh():
    down = [(0, 1.0), (0.25, 1.02), (1, 0.55)]
    cast = [
        ("undead/undead-1", 0.95, 0.00, 0),
        ("ooo/oooooooooo", 0.1, 0.10, -1),
        ("undead/undead-4", 0.55, 0.16, -4),
        ("creature1/troll_02", 0.0, 0.30, -7),
        ("undead/undead-3", 0.8, 0.24, -3),
        ("undead/undead-2", 0.75, 0.38, -6),
        ("creature1/misc_09", 0.0, 0.52, -9),
    ]
    parts = []
    for k, (name, start, at, g) in enumerate(cast):
        curve = [(a, b * [1.05, 1.0, 0.86, 0.9, 1.12, 0.74, 0.8][k]) for a, b in down]
        parts.append((say(name, curve, 1.6, start, gain=[(0, 0), (0.12, 1), (0.5, 0.9), (1.5, 0)], tail=0.5), at, g))
    breath = fade(s("creature1/breath", -5, None, low=300, high=5_000), 0.05, 0.2)
    parts.append((breath, 0.9, -15))
    return [length(layer(*parts), 2.2, 0.6)]


def hurt():
    out = []
    for i, (which, semi) in enumerate([(1, -3), (3, -2), (6, -4), (11, -4)]):
        v = s(f"vocal15/slightscream-0{which}" if which < 10 else f"vocal15/slightscream-{which}", semi, 0.36, 0.14, low=150, high=7_000, at=0.2)
        t = decay(s(f"thwack/thwack-0{[2, 6, 2, 6][i]}", i, 0.2, low=80, at=0.3), 0.18)
        p = s(f"kenney/bookPlace{i % 3 + 1}", 0, 0.12, low=150)
        out.append(layer((v, 0.01, -1), (t, 0, 0), (p, 0, -5)))
    return out


# ---- stalls ----------------------------------------------------------------------


def stall_crack():
    out = []
    for i in range(3):
        a = s(["breaking/bfh1_wood_breaking_03", "breaking/bfh1_wood_breaking_04", "metalwood/wood_breaking_01"][i], -4, 0.4, low=120)
        b = decay(s(["metalwood/wood_hammer_01", "metalwood/wood_slam_03", "metalwood/wood_misc_04"][i], -4, 0.3, low=70), 0.3)
        c = s(f"kenney/creak{i + 1}", -3, 0.5, 0.2, low=150)
        d = s(f"vcsl/slapstick_rr{i + 1}", -3, 0.12, low=300)
        e = s(f"metalwood/wood_cracking_0{i + 2}", -3, 0.2, low=400)
        out.append(layer((d, 0, 0), (b, 0, 0), (a, 0.01, -3), (e, 0.13, -8), (c, 0.2, -9)))
    return out


def stall_crash():
    out = []
    for i in range(3):
        a = decay(s("vcsl/BDrumNew_hit_v7_rr1_Sum" if i % 2 else "vcsl/BDrumNew_hit_v7_rr2_Sum", 2 - i, 0.6, low=45), 0.6)
        b = s(["metalwood/wood_slam_03", "sfx100/slam_02", "sfx100/slam_06"][i], -3, 0.45, low=70)
        c = s(["metalwood/wood_falling_05", "breaking/bfh1_wood_falling_01", "metalwood/wood_falling_01"][i], -3, 0.75, 0.3, low=150)
        d = s(["breaking/bfh1_falling_01", "breaking/bfh1_falling_05", "breaking/bfh1_falling_04"][i], -5, 1.0, 0.5, low=180, high=6_500)
        e = s(f"kenney/cloth{i + 1}", -4, 0.6, 0.3, low=150)
        f = decay(s("vcsl/LogDrumLo_MedM_v3_rr1_Sum", -5 + i, 0.3, low=90), 0.3)
        out.append(layer((a, 0, 0), (b, 0, -1), (f, 0.004, -5), (c, 0.05, -4), (d, 0.09, -7), (e, 0.16, -8)))
    return out


# "Hnnng ... hup!", the creak of the frame, and it stands again.
def stall_heave():
    out = []
    for i in range(3):
        parts = []
        cast = [("undead/undead-4", 0.55, 0.62), ("undead/undead-2", 0.8, 0.7), ("creature1/grunt_02", 0.0, 0.6), ("creature2/grunt_08", 0.0, 0.9)]
        for k in range(3):
            name, start, r = cast[(i + k) % 4]
            v = say(name, [(0, r), (0.7, r * 1.1), (1, r * 1.35)], 0.7, start, gain=[(0, 0.2), (0.45, 0.8), (0.62, 1), (0.7, 0.6)], tail=0.08)
            parts.append((v, 0.03 * k, -2 - 3 * k))
        parts.append((s(f"kenney/creak{[2, 1, 2][i]}", -5 + i, 0.7, 0.2, low=150), 0.05, -7))
        parts.append((decay(s(["metalwood/wood_slam_04", "metalwood/wood_hit_08", "metalwood/wood_hammer_01"][i], -3, 0.3, low=70), 0.3), 0.74, -1))
        parts.append((s("vcsl/HDrumL_HitMuted_v3_rr1_Sum", 0, 0.25, low=60), 0.74, -5))
        out.append(layer(*parts))
    return out


# ---- drums and bells -------------------------------------------------------------


def odaiko():
    """The big drum: a concert bass drum with a mallet's knock and enough grit for a phone."""
    out = []
    for a, b, k in [("vcsl/BDrumNew_hit_v7_rr1_Sum", "vcsl/bassdrum_hit_ff", 0), ("vcsl/BDrumNew_hit_v7_rr2_Sum", "vcsl/bassdrum_hit_f", 0.3)] + [
        ("vcsl/BDrumNew_hit_v5_rr1_Sum", "vcsl/bassdrum_hit_ff", -0.3)
    ]:
        x = decay(s(a, 3 + k, 1.1, low=38), 1.0, 0.05)
        y = decay(s(b, 5 + k, 1.1, low=40), 0.9, 0.05)
        t = decay(s("vcsl/TomL_HitM_v4_rr1_Mid", -3 + k, 0.5, low=60), 0.35)
        tap = decay(s("vcsl/LogDrumLo_MedM_v2_rr1_Sum", -7 + k, 0.1, low=150), 0.08)
        out.append(length(warm(layer((x, 0, 0), (y, 0, -3), (t, 0, -3), (tap, 0, -10)), 1.8), 1.1, 0.5))
    return out


def chu():
    out = []
    for name, k in [("vcsl/TomL_HitM_v4_rr1_Mid", 3), ("vcsl/TomL_HitM_v4_rr2_Mid", 3), ("vcsl/TomL_HitS_v4_rr1_Mid", 2.7)]:
        x = decay(s(name, k, 0.55, low=70), 0.5)
        tap = decay(s("vcsl/HDrumS_HitMuted_v3_rr1_Sum", -2, 0.12, low=150), 0.1)
        out.append(warm(layer((x, 0, 0), (tap, 0, -7)), 1.4))
    return out


def shime():
    out = []
    for name, k in [("vcsl/RopeSnare_low_ns_Main_vl3_rr1", 7), ("vcsl/RopeSnare_low_ns_Main_vl3_rr2", 7), ("vcsl/RopeSnare_low_ns_Main_vl2_rr1", 7.3)]:
        x = decay(s(name, k, 0.22, low=200), 0.17)
        b = decay(s("vcsl/BongoH_HitMuted1_v3_rr1_Mid", 2, 0.12, low=250), 0.1)
        out.append(layer((x, 0, 0), (b, 0, -4)))
    return out


def rim():
    return [decay(s(k, 2, 0.12, low=300), 0.1) for k in ("vcsl/TomH_rimS_v4_rr1_Mid", "vcsl/TomH_rimS_v4_rr2_Mid")]


def tuned(name, midi, dur, t60, low=60, high=None):
    """A bar, bell or string brought to an exact note. Its own pitch is measured."""
    x = s(name, 0, None, low=low, high=high)
    want = 440.0 * semis(midi - 69)
    x = speed(x, want / pitch_of(x, want * semis(-8), want * semis(8)))
    return length(decay(x, t60, 0.05), dur, dur * 0.4)


def block_hi():
    return [decay(s(f"vcsl/wood_click_f_rr{i}", -3, 0.14, low=300), 0.13) for i in (1, 2)]


def block_lo():
    out = []
    for i in (1, 2):
        a = decay(s(f"vcsl/wood_click_f_rr{i}", -8, 0.16, low=200), 0.15)
        b = decay(s(f"vcsl/LogDrumHi_MedM_v{i + 1}_rr1_Sum", 9, 0.16, low=150), 0.14)
        out.append(layer((a, 0, 0), (b, 0, -5)))
    return out


def heart():
    out = []
    for a in ("vcsl/BDrumNew_hit_v3_rr1_Sum", "vcsl/BDrumNew_hit_v3_rr2_Sum"):
        x = decay(s(a, 4, 0.4, low=45), 0.32)
        y = decay(s("vcsl/HDrumL_HitMuted_v2_rr1_Sum", -2, 0.3, low=80), 0.2)
        out.append(warm(layer((x, 0, 0), (y, 0, -3)), 2.2))
    return out


def kane():
    """The small hand gong of a festival band, left to ring: "chan"."""
    return [tuned("vcsl/Agogo_High_v3_rr1_Mid", 93, 0.45, 0.45, low=600)]


def chiki():
    """The same gong damped by the hand that holds it."""
    return [tuned(f"vcsl/Agogo_High_v{v}_rr1_Mid", 93, 0.1, 0.06, low=900) for v in (2, 1)]


# ---- instruments -----------------------------------------------------------------

DAN_TRANH = ["B1", "C#2", "D#2", "F#2", "G#2", "B2", "C#3", "D#3", "F#3", "G#3", "B3", "C#4", "D#4", "F#4", "G#4", "B4"]
STRUM = ["Str1_Main_D2", "Str1_Main_E2", "Str1_Main_F#2", "Str1_Main_G2", "Str2_Main_A2", "Str2_Main_B2", "Str2_Main_C#3", "Str2_Main_D3"]
STRUM += ["Str3_Main_E3", "Str3_Main_F#3", "Str3_Main_G3", "Str3_Main_A3", "Str3_Main_B3", "Str3_Main_C#4", "Str3_Main_D4", "Str3_Main_E4"]
RECORDER = ["F3", "G#3", "A#3", "C4", "D4", "E4", "F#4", "G#4", "A#4", "C5", "D5", "E5"]


def in_tune(x, near):
    """The nearest whole note to what was played, and the sound moved exactly onto it."""
    want = 440.0 * semis(near - 69)
    f = pitch_of(x, want * semis(-1.0), want * semis(1.0))
    m = 69 + 12 * np.log2(f / 440.0)
    if abs(m - near) > 0.8:
        raise ValueError(f"heard {m:.2f}, expected about {near}")
    return near, speed(x, semis(near - m))


def midi(name):
    """The library names these an octave below what sounds: its C4 is 72."""
    return {"C": 0, "C#": 1, "D": 2, "D#": 3, "E": 4, "F": 5, "F#": 6, "G": 7, "G#": 8, "A": 9, "A#": 10, "B": 11}[name[:-1]] + 12 * (int(name[-1]) + 2)


def koto():
    out = []
    for k in DAN_TRANH:
        # Past the scrape of the finger, or the note comes late.
        x = s(f"vcsl/{k}_f_1", 0, 2.6, low=70, at=0.25)
        m, x = in_tune(x, midi(k))
        out.append((m, length(decay(x, 3.2, 0.2), 2.2, 1.1)))
    return out


def shamisen():
    out = []
    for k in STRUM:
        stem = f"Strumstick_Finger_{k}_vl3_rr"
        x = s(f"vcsl/{stem}{2 if k == 'Str1_Main_F#2' else 1}", 0, 1.6, low=60)
        m, x = in_tune(x, midi(k.rsplit("_", 1)[1]))
        # The plectrum also strikes the skin of the body.
        skin = decay(s("vcsl/BongoH_HitMuted1_v3_rr2_Mid", -3, 0.08, low=300), 0.06)
        x = shelf(decay(x, 0.75, 0.03), 2_500, 3)
        out.append((m, length(layer((x, 0, 0), (skin, 0, -10)), 0.85, 0.35)))
    return out


def flute():
    out = []
    for k in RECORDER:
        x = s(f"vcsl/AltRecorder_SusVib_{k}_rr1_Main", 0, 2.6, low=150, at=0.18)
        m, x = in_tune(x, midi(k))
        out.append((m, length(x, 2.1, 0.3)))
    return out


# ---- signals ---------------------------------------------------------------------


def tube(name, played, want, dur, t60, low=120):
    """A tubular bell. The note heard lies an octave under its fourth partial, so tune by that."""
    x = s(name, 0, None, low=low, at=0.35)
    guess = 440.0 * semis(played + 12 - 69)
    part = x[n(0.05) : n(1.0)] * np.hanning(n(1.0) - n(0.05))
    mag, f = np.abs(np.fft.rfft(part, 1 << 18)), np.fft.rfftfreq(1 << 18, 1 / SR)
    near = (f > guess * semis(-1)) & (f < guess * semis(1))
    f4 = f[near][np.argmax(mag[near])]
    x = speed(x, 440.0 * semis(want + 12 - 69) / f4)
    return length(decay(x, t60, 0.1), dur, dur * 0.5)


def bell_open():
    """Two strokes, a fourth apart: the way is open."""
    a = tube("vcsl/chimes_C4_ff_rr2", 72, 69, 3.2, 3.4)
    b = tube("vcsl/chimes_D4_ff_rr2", 74, 74, 2.8, 3.2)
    return [layer((a, 0, 0), (b, 0.36, -2))]


def bell_cross():
    return [
        layer((tuned("vcsl/HB_1", 86, 1.2, 1.3, low=300), 0, 0), (tuned("vcsl/sus_D5_r01_main", 86, 1.0, 1.0, low=300), 0, -9)),
        layer((tuned("vcsl/HB_1", 88, 1.2, 1.3, low=300), 0, 0), (tuned("vcsl/sus_D5_r01_main", 88, 1.0, 1.0, low=300), 0, -9)),
    ]


def bell_done():
    parts = []
    for at, m, g in [(0.0, 74, -2), (0.17, 79, -2)]:
        parts.append((tube("vcsl/chimes_D4_ff_rr2", 74, m, 2.4, 2.0), at, g))
    for at, m, g, bar in [(0.34, 81, -1, "A4"), (0.58, 86, 0, "D5")]:
        parts.append((tuned(f"vcsl/sus_{bar}_r01_main", m, 2.4, 2.4, low=150), at, g))
    parts.append((tuned("vcsl/HB_1", 86, 1.4, 1.4, low=300), 0.58, -6))
    return [layer(*parts)]


def night_bell():
    """The great bell: a tube bell taken far down, over the bloom of a gong."""
    x = tube("vcsl/chimes_C3_f_rr1", 60, 50, 5.4, 9.0, low=60)
    # A second copy a hair sharp gives the slow beat such bells are cast to have.
    y = speed(x, 1.0035)
    g = s("vcsl/gong_mf", -5, 5.0, 3.0, low=45, high=2_500)
    knock = decay(s("vcsl/LogDrumLo_MedM_v3_rr1_Sum", -9, 0.2, low=70), 0.2)
    body = decay(s("vcsl/BDrumNew_hit_v5_rr1_Sum", 0, 0.8, low=45), 0.8)
    out = layer((length(x, 5.2, 3.2), 0, 0), (length(y, 5.2, 3.2), 0, -5), (g, 0.0, -9), (knock, 0, -8), (body, 0, -8))
    return [length(out, 5.2, 2.6)]


def lantern_lit():
    """A flint's tick, the soft breath of the flame, one clear note of D."""
    out = []
    for i in range(3):
        note = tuned("vcsl/sus_D4_r01_main", 74, 1.5, 1.5, low=200)
        ping = tuned("vcsl/HB_1", 86, 1.0, 0.9, low=400)
        flame = fade(s("sfx100b/sfx100v2_air_02", -8 + i, 0.5, 0.35, low=200, high=3_000), 0.03, 0.0)
        tick = s(f"vcsl/wood_click_pp_rr{i + 1}", 2, 0.06, low=500)
        out.append(layer((tick, 0, -9), (flame, 0.0, -11), (note, 0.045, 0), (ping, 0.045, -9 - i)))
    return out


def drum_call():
    """Don ... don, don-don-don: the next act."""
    hits = odaiko()
    small = chu()
    parts = [(hits[0], 0, 0), (hits[1], 0.46, -2), (hits[2], 0.78, -3), (hits[1], 0.94, -1.5), (hits[0], 1.24, 0)]
    parts += [(small[k % 3], at, -9 + k * 0.7) for k, at in enumerate([0.62, 0.70, 1.10, 1.17])]
    parts.append((block_hi()[0], 0, -13))
    return [length(layer(*parts), 2.2, 0.7)]


def go():
    x = layer((odaiko()[0], 0, 0), (block_hi()[0], 0, -8), (tuned("vcsl/HB_1", 86, 1.0, 1.0, low=300), 0.01, -9))
    return [length(x, 1.2, 0.5)]


def tick():
    return [decay(s("vcsl/Claves1_Hit_v2_rr1_Mid", 0, 0.12, low=400), 0.1)]


def ui_tap():
    return [decay(s(f"vcsl/wood_click_f_rr{i}", 2, 0.12, low=300), 0.1) for i in (1, 2)]


def ui_back():
    return [decay(s(f"vcsl/wood_click_f_rr{i}", -5, 0.14, low=200), 0.12) for i in (1, 2)]


def ui_ready():
    a = decay(s("vcsl/wood_click_f_rr1", -3, 0.14, low=250, at=0.3), 0.12)
    b = decay(s("vcsl/wood_click_f_rr2", 4, 0.14, low=300), 0.12)
    return [layer((a, 0, -2), (b, 0.09, 0), (tuned("vcsl/HB_1", 86, 0.6, 0.6, low=400), 0.09, -9))]


def pluck(m, dur):
    k = min(koto_notes(), key=lambda p: abs(p[0] - m))
    return length(speed(k[1], semis(m - k[0])), dur, dur * 0.5)


@lru_cache(None)
def koto_notes():
    return tuple(koto())


def rescued():
    parts = [(pluck(m, 1.1), i * 0.085, -2) for i, m in enumerate([62, 67, 69, 74, 81])]
    parts.append((tuned("vcsl/HB_1", 86, 1.0, 1.0, low=300), 0.34, -4))
    return [layer(*parts)]


def arrive():
    out = []
    for i in range(3):
        w = shelf(s(f"bamboo/swosh-{[42, 43, 40][i]}", -3, 0.4, 0.2, low=120), 1_500, 4)
        a = decay(s("vcsl/LogDrumLo_MedM_v3_rr1_Sum", i - 1, 0.2, low=100), 0.2)
        b = decay(s("vcsl/LogDrumLo_MedM_v2_rr1_Sum", i - 4, 0.2, low=100), 0.2)
        out.append(layer((w, 0, -3), (a, 0.24, 0), (b, 0.34, -3)))
    return out


def boing():
    out = []
    for i, (name, k) in enumerate([("sfx100/spring_05", 5), ("sfx100/spring_01", 0), ("sfx100/spring_05", 9)]):
        x = bend(s(name, 0, None, low=90, at=0.2), [(0, semis(k) * 0.8), (0.25, semis(k) * 1.25), (1, semis(k))], 0.55)
        t = s(f"vcsl/slapstick_quiet_rr{i % 2 + 1}", 0, 0.05, low=400)
        out.append(layer((length(x, 0.55, 0.25), 0, 0), (t, 0, -6)))
    return out


def game_over():
    """A sagging little tune on the flute, then the big drum."""
    notes = flute()
    parts = []
    for at, dur, m in [(0.0, 0.32, 74), (0.3, 0.32, 70), (0.6, 0.34, 69), (0.95, 1.3, 62)]:
        root, x = min(notes, key=lambda p: abs(p[0] - m))
        r = semis(m - root)
        x = bend(x, [(0, r), (0.4, r), (1, r * (0.9 if dur > 1 else 1.0))], dur)
        parts.append((fade(x, 0.004, min(0.5, dur * 0.4)), at, -2))
    parts.append((odaiko()[0], 0.95, 0))
    return [layer(*parts)]


# ---- the fair at night -----------------------------------------------------------

TAIL = 72_000


def bed(name, start, seconds, low, high):
    """A stretch of field recording with room for the seam at its end."""
    p = find(name)
    used.add(p.relative_to(RAW).as_posix().replace(".x/", "!", 1))
    x = raw(name)[n(start) : n(start + seconds) + TAIL]
    # The filters settle before the part that is kept.
    pad = raw(name)[max(0, n(start) - SR) : n(start)]
    return lp(hp(np.concatenate([pad, x]), low), high)[len(pad) :]


def even(x, seconds=1.5):
    """Hold a bed at one level: a loop must not swell every time round."""
    w = n(seconds)
    e = np.sqrt(np.maximum(smooth(np.pad(x * x, w, mode="reflect"), w)[w:-w], 0.0))
    return x * (np.median(e) / np.maximum(e, np.median(e) * 0.4))


def swell(size, loop, cycles):
    """A slow rise and fall between 0 and 1 that comes round with the loop."""
    at = np.arange(size) / loop
    return 0.5 + sum(np.sin(2 * np.pi * (c * at + ph)) for c, ph in cycles) / (2 * len(cycles))


def scatter(out, things):
    """Lay small sounds over a bed: name, semitones, second, gain, highest frequency."""
    size = len(out) - TAIL
    for name, semi, at, g, top in things:
        y = fade(s(name, semi, None, low=180, high=top), 0.01, 0.12) * db(g)
        i = n(at)
        if i + len(y) < size:
            out[i : i + len(y)] += y
    return out


def fair_water():
    """A little water over a step, never steady: an even rush is only hiss on a phone."""
    x = even(bed("park/park_ambience_river", 20, 21, 200, 1_700))
    x = shelf(x / np.sqrt(np.mean(x * x)) * 0.05, 900, -4)
    x = x * (0.35 + 0.65 * swell(len(x), n(21), [(5, 0.1), (8, 0.55), (13, 0.3)]))
    drops = [(1.3, 1, -4, -20), (3.9, 2, -7, -24), (5.2, 3, -2, -22), (8.4, 1, -9, -21), (10.9, 3, -5, -25)]
    drops += [(12.6, 2, -3, -21), (15.1, 1, -6, -24), (17.0, 3, -8, -20), (18.7, 2, -5, -23)]
    return [scatter(x, [(f"water40/bubble_0{k}", semi, at, g, 2_600) for at, k, semi, g in drops])]


def fair_insects():
    """Bell crickets, sung by sums: rows of soft "riiin" from three of them, near and far."""
    rng = np.random.default_rng(17)
    size = n(17) + TAIL
    out = np.zeros(size)
    for freq, beat, long, gap, gain in [(4_150, 31, 0.95, 0.75, 1.0), (3_880, 27, 0.8, 1.15, 0.55), (4_420, 36, 0.6, 1.7, 0.3)]:
        one = np.zeros(size)
        at = rng.uniform(0.1, 0.9)
        while at < size / SR:
            m = n(long * rng.uniform(0.85, 1.1))
            k = np.arange(m) / SR
            f = freq * (1 + 0.004 * rng.standard_normal()) * (1 + 0.006 * k)
            wings = 0.55 + 0.45 * np.sin(2 * np.pi * beat * k)
            rise = np.sin(np.pi * np.minimum(k / (m / SR), 1.0)) ** 0.7
            y = (np.sin(2 * np.pi * f * k) + 0.12 * np.sin(4 * np.pi * f * k)) * wings * rise
            i = n(at)
            m = min(m, size - i)
            one[i : i + m] += y[:m] * rng.uniform(0.7, 1.0)
            at += long + gap * rng.uniform(0.8, 1.3)
            if rng.random() < 0.18:
                at += 1.6
        out += one * gain
    # Open air: a short, dull scatter from leaves and walls.
    k = np.arange(n(0.35)) / SR
    air = lp(rng.standard_normal(len(k)) * np.exp(-k / 0.07), 5_000)
    wet = signal.fftconvolve(out, air / np.sqrt(np.sum(air * air)))[:size]
    return [out * 0.6 + wet * 0.8]


def fair_wind():
    """Wind, paper lanterns stirring, a beam that creaks, a bamboo knocker far away."""
    x = even(bed("park/park_ambience_wind", 28, 25, 120, 900), 3.0)
    x = shelf(x / np.sqrt(np.mean(x * x)) * 0.02, 300, 4)
    x = x * (0.4 + 0.6 * swell(len(x), n(25), [(2, 0.2), (3, 0.7), (7, 0.4)]))
    things = [
        ("paper/paper_sound_-_1", -3, 2.1, -13, 3_500),
        ("leaves/rustle04", -2, 4.7, -15, 4_000),
        ("paper/paper_sound_-_3", -5, 7.9, -13, 3_000),
        ("kenney/creak1", -9, 10.4, -18, 1_800),
        ("leaves/rustle11", -4, 12.6, -15, 3_500),
        ("paper/paper_sound_-_2", -2, 15.2, -13, 3_500),
        ("vcsl/LogDrumLo_MedM_v2_rr1_Sum", -2, 17.8, -17, 900),
        ("leaves/rustle07", -3, 19.6, -15, 3_500),
        ("kenney/creak2", -11, 21.5, -19, 1_500),
    ]
    return [scatter(x, things)]


ALL = {
    "Swing": sfx(swing),
    "SwingHeavy": sfx(swing_heavy),
    "Spin": sfx(spin),
    "Clack": sfx(clack, crest=13),
    "Bat": sfx(bat, crest=12.5),
    "Whiff": sfx(whiff),
    "Jump": sfx(jump),
    "Land": sfx(land, crest=15),
    "Roll": sfx(roll),
    "Snag": sfx(snag),
    "Groan": sfx(groan),
    "GloveTap": sfx(glove_tap, crest=13),
    "Punch": sfx(punch, crest=12.5),
    "Kick": sfx(kick, crest=14),
    "Snap": sfx(snap, crest=14),
    "Boing": sfx(boing),
    "Scuttle": sfx(scuttle, crest=14),
    "Hurt": sfx(hurt),
    "Dodge": sfx(dodge),
    "Rescued": sfx(rescued),
    "Arrive": sfx(arrive),
    "BellOpen": sfx(bell_open),
    "BellCross": sfx(bell_cross),
    "BellDone": sfx(bell_done),
    "Tick": sfx(tick, crest=18),
    "Go": sfx(go),
    "GameOver": sfx(game_over),
    "UiTap": sfx(ui_tap, crest=18),
    "UiBack": sfx(ui_back, crest=18),
    "UiReady": sfx(ui_ready, crest=16),
    "StepSoft": sfx(step_soft, crest=15),
    "Slice": sfx(slice_, crest=12.5),
    "Snick": sfx(snick, crest=13.5),
    "Moan": sfx(moan),
    "Yelp": sfx(yelp),
    "StallCrack": sfx(stall_crack, crest=13),
    "StallCrash": sfx(stall_crash, crest=14),
    "StallHeave": sfx(stall_heave),
    "DrumCall": sfx(drum_call),
    "NightBell": sfx(night_bell),
    "Sigh": sfx(sigh),
    "LanternLit": sfx(lantern_lit),
    "Odaiko": {"kind": "drum", "make": odaiko, "crest": 12},
    "Chu": {"kind": "drum", "make": chu},
    "Shime": {"kind": "drum", "make": shime, "crest": 16},
    "Rim": {"kind": "drum", "make": rim, "crest": 17},
    "BlockHi": {"kind": "drum", "make": block_hi, "crest": 17},
    "BlockLo": {"kind": "drum", "make": block_lo, "crest": 16},
    "Heart": {"kind": "drum", "make": heart},
    "Kane": {"kind": "drum", "make": kane, "crest": 16},
    "Chiki": {"kind": "drum", "make": chiki, "crest": 16},
    "koto": {"kind": "notes", "make": koto, "crest": 14},
    "shamisen": {"kind": "notes", "make": shamisen, "crest": 14},
    "flute": {"kind": "notes", "make": flute, "crest": 12},
    "bell_lo": {"kind": "one", "make": lambda: [tuned("vcsl/HB_1", 86, 1.6, 1.6, low=300)]},
    "bell_hi": {"kind": "one", "make": lambda: [tuned("vcsl/HB_3", 93, 1.4, 1.3, low=300)]},
    "fair_water": {"kind": "loop", "make": fair_water, "tail": TAIL, "q": 3},
    "fair_insects": {"kind": "loop", "make": fair_insects, "tail": TAIL, "q": 3},
    "fair_wind": {"kind": "loop", "make": fair_wind, "tail": TAIL, "q": 3},
}
