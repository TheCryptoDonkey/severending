"""Recipes for the Bathhouse, the Night Train, the Snow Bell, the hugger and the drummer.

The same tools and the same names as recipes.py; build.py builds both.
"""

from functools import lru_cache

import numpy as np

from dsp import *  # noqa: F403
import recipes
from recipes import RAW, decay, find, in_tune, midi, raw, s, say, tube, used

recipes.TITLES.update(
    {
        "steam-release-sounds": "Steam release sounds",
        "4-dry-snow-steps": "4 dry snow steps",
        "9-wet-snow-steps": "9 wet snow steps",
        "walking-on-snow-sound": "Walking on snow sound",
        "6-short-water-splashes": "6 Short water splashes",
        "water-splash-and-sand-footsteps": "Water Splash and sand footsteps",
        "dripping-water-loop": "Dripping water loop",
        "water-drops": "Water Drops",
        "tree-creaking": "Tree Creaking",
        "VSCO-2-CE": "VSCO 2 Community Edition",
        "File:Steam_Whistle_at_Georgia_Tech.ogg": "Steam Whistle at Georgia Tech",
        "File:The_Jacobite_steam_train_-_2026-09-06.ogg": "The Jacobite steam train",
        "File:South_Australian_Railways_Garratt_406_starts_off.ogg": "Garratt 406 starts off",
        "File:Northern_Trains_323239_DMSO_A,_on_the_Crewe_to_Manchester_line,_Jan_2022.ogg": "Northern Trains 323239",
    }
)

# The night train's rails, and so its music. At this tempo 88 beats are exactly 40 s.
TRAIN_BPM = 132
LOOP = 40 * SR
BEAT = SR * 60 / TRAIN_BPM
TAIL = 2_400


def cut(name, start=0.0, seconds=None):
    """A stretch of a recording as it is, noted for the ledger."""
    p = find(name)
    used.add(p.relative_to(RAW).as_posix().replace(".x/", "!", 1))
    x = raw(name)[n(start) :]
    return np.array(x[: n(seconds)] if seconds else x)


def done(x, tail=0.03):
    """Every effect ends at nothing."""
    return fade(x, 0.0, tail)


def hump(x, points):
    """Gain over shares of the whole length."""
    at = np.linspace(0, 1, len(x))
    return x * np.interp(at, [p[0] for p in points], [p[1] for p in points])


# ---- voices of the two new kinds ---------------------------------------------------


def hug_mmm():
    """A closed, cosy "mmm": the mouth shut by a low filter."""
    cast = [
        ("creature1/cute_04", [(0, 0.66), (0.5, 0.74), (1, 0.66)], 0.62, 1_100),
        ("creature1/cute_10", [(0, 0.62), (0.4, 0.7), (1, 0.6)], 0.58, 1_000),
        ("ooo/oooooooooo", [(0, 1.0), (0.5, 1.12), (1, 1.02)], 0.72, 850),
        ("creature1/cute_06", [(0, 0.6), (0.6, 0.72), (1, 0.66)], 0.55, 1_100),
        ("undead/undead-3", [(0, 0.95), (0.5, 1.1), (1, 0.98)], 0.66, 950),
        ("creature1/cute_09", [(0, 0.7), (0.3, 0.62), (0.7, 0.74), (1, 0.7)], 0.68, 1_000),
    ]
    out = []
    for i, (name, curve, dur, top) in enumerate(cast):
        x = say(name, curve, dur, start=0.3 if i in (2, 4) else 0.0, low=130, high=top, tail=0.22, chest=7)
        out.append(done(fade(lp(x, top * 1.3), 0.035, 0.0), 0.12))
    return out


def hug_aww():
    """"Aww!": up on the first half, melting down on the second."""
    cast = [
        ("creature1/cute_05", [(0, 0.7), (0.3, 0.92), (1, 0.55)], 0.72),
        ("creature1/cute_02", [(0, 0.82), (0.3, 1.02), (1, 0.64)], 0.66),
        ("ooo/oooooooooo", [(0, 1.3), (0.3, 1.62), (1, 1.05)], 0.78),
    ]
    return [done(fade(say(name, curve, dur, low=150, high=5_000, tail=0.2, chest=3), 0.02, 0.0), 0.1) for name, curve, dur in cast]


def drum_hup():
    """"Hup!" rises and stops short; "hoi!" turns upward at the end."""
    cast = [
        ("creature1/grunt_02", [(0, 0.85), (1, 1.25)], 0.2, 0),
        ("creature1/troll_03", [(0, 0.9), (0.5, 0.95), (1, 1.45)], 0.3, 0),
        ("creature1/grunt_04", [(0, 0.9), (1, 1.3)], 0.22, 0),
        ("creature1/ooh", [(0, 1.0), (0.55, 1.05), (1, 1.6)], 0.3, 0),
        ("creature2/grunt_06", [(0, 1.0), (1, 1.35)], 0.21, 0),
        ("creature1/grunt_05", [(0, 0.85), (0.5, 0.9), (1, 1.4)], 0.32, 0),
    ]
    return [done(say(name, curve, dur, start=start, low=140, high=6_000, tail=0.06, chest=6), 0.04) for name, curve, dur, start in cast]


# ---- the hugger's work -------------------------------------------------------------


def pick_up():
    """A length of tape pulled off the roll, then torn."""
    pulls = [("06", 0.05, 0), ("07", 0.1, 2), ("05", 0.0, 0), ("07", 0.6, -1), ("06", 0.55, 3), ("08", 0.05, 1)]
    tears = [("paper/paper_ripped_-_1", 0.17), ("more202/Velcro_02", 0.1), ("more202/Stationery_16", 0.0)]
    tears += [("paper/paper_ripped_-_1", 0.0), ("more202/Stationery_43", 0.0), ("more202/Velcro_03", 0.2)]
    out = []
    for (which, start, semi), (tear, at) in zip(pulls, tears):
        pull = s(f"more202/Stationery_{which}", semi, None, low=300, high=9_500, start=start)[: n(0.26)]
        # The pull rises as the tape comes faster.
        pull = bend(pull, [(0, 0.85), (1, 1.35)], 0.22)
        pull = fade(norm(pull), 0.006, 0.02)
        rip = s(tear, semi, 0.14, 0.08, low=600, high=10_000, at=0.12, start=at)
        out.append(done(layer((pull, 0, 0), (rip, 0.2, -3)), 0.06))
    return out


def join():
    """A stretchy plop, then a small, pleased note."""
    plops = [("water40/slime_01", "sfx100/plop_01"), ("water40/slime_05", "sfx100/plop_02"), ("water40/slime_11", "sfx100/plop_01")]
    plops += [("water40/slime_02", "sfx100/plop_02"), ("water40/slime_14", "sfx100/plop_01"), ("water40/slime_06", "sfx100/plop_02")]
    notes = [81, 86, 83, 79, 88, 84]
    out = []
    for i, ((goo, pop), m) in enumerate(zip(plops, notes)):
        stretch = bend(s(goo, 0, None, low=120, high=6_000), [(0, 0.7), (0.7, 1.5), (1, 1.1)], 0.2)
        stretch = fade(norm(stretch), 0.01, 0.04)
        plop = s(pop, [0, 2, -2, 3, -1, 1][i], 0.14, 0.07, low=110)
        note = s("vcsl/Marimba_hit_Outrigger_F5_med_01", m - 89, 0.3, 0.2, low=200, at=0.25)
        out.append(done(layer((stretch, 0, 0), (plop, 0.14, 0), (note, 0.29, -7))))
    return out


# ---- the drummer -------------------------------------------------------------------


def drum_pulse():
    """The belly drum: a large conga and a big hand drum, brought down and rounded."""
    out = []
    for i, (conga, hand) in enumerate([(("2", 1), 1), (("2", 2), 2), (("3", 1), 4), (("3", 2), 1), (("2", 1), 4), (("3", 1), 2)]):
        k = [0, 0.4, -0.3, 0.2, -0.5, 0.5][i]
        a = decay(s(f"vcsl/Tumba_HitFM_v{conga[0]}_rr{conga[1]}_Sum", -5 + k, 0.55, 0.3, low=55), 0.5)
        b = decay(s(f"vsco/EthnicLargeHand_hit_f_{hand}", -5 + k, 0.55, 0.3, low=45), 0.45)
        out.append(done(warm(lp(layer((a, 0, 0), (b, 0, -2)), 1_800), 1.9), 0.12))
    return out


def drum_thump():
    """The blow that lands: skin, then the ground."""
    out = []
    for i, hand in enumerate([1, 2, 4]):
        a = decay(s(f"vsco/EthnicLargeHand_hit_f_{hand}", -9 + i, 0.45, 0.25, low=40), 0.3)
        b = s(f"kenney/bookPlace{i + 1}", -6, 0.2, low=60, high=3_000)
        c = s("steps/gravel", -3 + i, 0.3, 0.2, low=300, high=5_000, start=0.1 * i)
        d = decay(s(f"thwack/thwack-0{[2, 6, 7][i]}", -4, 0.22, low=60), 0.2)
        out.append(done(warm(layer((a, 0, 0), (d, 0, -2), (b, 0, -3), (c, 0.015, -11)), 1.5)))
    return out


# ---- bathhouse ---------------------------------------------------------------------


def wet(k):
    return f"sfx100b/sfx100v2_footstep_wet_0{k}"


def roll_wet():
    out = []
    for i in range(6):
        cloth = s(f"kenney/cloth{i % 3 + 1}", [1, 2, 0, -1, 3, 1][i], 0.46, 0.2, low=180, high=6_000)
        parts = [(cloth, 0, -6)]
        for k, (at, g) in enumerate([(0.0, -3), (0.16, 0), (0.32, -5)]):
            parts.append((s(wet((i + k) % 3 + 1), [0, -2, 2, 1, -3, 3][i] + k, 0.16, low=120), at, g))
        parts.append((s(f"water40/splash_{['10', '09', '15'][i % 3]}", -2 + i % 2, 0.2, low=300, high=7_000), 0.18, -11))
        out.append(done(length(layer(*parts), 0.54, 0.14)))
    return out


def slide_wet():
    out = []
    for i in range(3):
        water = cut(f"water40/loop_water_0{[1, 3, 2][i]}", 0.4 + i, 0.8)
        water = hp(water, 900)
        # Fast at once, then slowing on the tiles.
        water = norm(bend(water, [(0, 1.7), (1, 0.8)], 0.55))
        water = hump(water, [(0, 0.3), (0.08, 1), (0.6, 0.55), (1, 0)])
        start = s(wet(i + 1), -1, 0.18, low=150)
        squeak = s(f"metalwood/wood_squeak_0{i % 2 + 1}", 8 + i, 0.22, 0.12, low=700, high=5_000)
        out.append(done(layer((start, 0, -3), (water, 0.01, 0), (squeak, 0.2, -19))))
    return out


def splash_small():
    cast = [("water40/splash_02", 0), ("water40/splash_10", -2), ("water40/splash_09", -1), ("water40/splash_06", 0)]
    cast += [("ezwa/water_splash-02", 0), ("ezwa/water_splash-03", 1)]
    # The last three are all top: rounded off, or matching their loudness to the others
    # leaves them next to silent.
    return [done(s(name, semi, 0.5, 0.25, low=260, high=12_000 if i < 3 else 4_500), 0.08) for i, (name, semi) in enumerate(cast)]


def splash_big():
    out = []
    for i, (a, b, c) in enumerate(
        [("peludo/splash1_0", "water40/splash_01", "ezwa/water_splash-01"), ("peludo/splash2_0", "water40/splash_07", "ezwa/water_splash-04"), ("ezwa/water_splash-06", "water40/splash_05", "peludo/splash1_0")]
    ):
        x = s(a, -3, 1.2, 0.5, low=160)
        y = s(b, -5 + i, 1.1, 0.5, low=140)
        z = s(c, -2, 0.9, 0.4, low=150)
        out.append(done(layer((x, 0, 0), (y, 0, -2), (z, 0.12, -7)), 0.1))
    return out


def climb_out():
    """Out of the pool: a heave of water, then dripping."""
    out = []
    for i in range(3):
        parts = [(s(f"water40/splash_{['08', '12', '13'][i]}", -3, 0.5, 0.3, low=150), 0, 0)]
        parts.append((s(f"kenney/cloth{i + 1}", -3, 0.5, 0.25, low=200, high=4_000), 0.1, -9))
        rng = np.random.default_rng(40 + i)
        at = 0.3
        for k in range(8):
            d = s(f"water40/bubble_0{k % 3 + 1}", float(rng.uniform(5, 12)), 0.07, 0.05, low=600)
            parts.append((d, at, -7 - k * 1.3))
            at += float(rng.uniform(0.07, 0.17))
        parts.append((s(wet(i + 1), 2, 0.16, low=200), 0.55, -9))
        out.append(done(layer(*parts), 0.1))
    return out


def steam_hiss():
    """Two seconds, swelling."""
    out = []
    for i, (a, b) in enumerate([(1, 3), (2, 5), (4, 1)]):
        one = norm(cut(f"steamrel/steam hisses - Marker #{a}"))
        two = norm(cut(f"steamrel/steam hisses - Marker #{b}"))
        x = bend(one, [(0, 0.8), (1, 0.95)], 2.2)
        y = bend(two, [(0, 0.95), (1, 0.8)], 2.2)
        size = min(len(x), len(y))
        x = hp(x[:size] + y[:size] * 0.6, 500 + 100 * i)
        out.append(done(hump(norm(x), [(0, 0.16), (0.3, 0.4), (0.85, 1), (1, 0)]), 0.12))
    return out


def tok_hi():
    out = []
    for i, name in enumerate(["vcsl/wood_click_mp", "vcsl/wood_click2_mp", "vcsl/wood_click_pp_rr1"]):
        a = decay(s(name, 3 - i * 0.2, 0.14, low=300), 0.13)
        b = decay(s(f"vcsl/LogDrumHi_MedM_v{i + 1}_rr1_Sum", 16, 0.1, low=400), 0.08)
        out.append(done(layer((a, 0, 0), (b, 0, -6)), 0.02))
    return out


def tok_lo():
    out = []
    for i in range(3):
        a = decay(s(f"vcsl/LogDrumHi_MedM_v{i + 1}_rr1_Sum", 2, 0.22, 0.12, low=150), 0.2)
        b = decay(s(f"vcsl/wood_click_pp_rr{i + 1}", -10, 0.12, low=200), 0.1)
        out.append(done(layer((a, 0, 0), (b, 0, -7)), 0.03))
    return out


# ---- night train -------------------------------------------------------------------


def train_horn():
    """A real steam whistle: a long blast, two short, and a longer one."""
    w = "gtwhistle/Steam_Whistle_at_Georgia_Tech"
    one = s(w, 0, None, low=180, at=0.2, start=2.0)
    long = fade(norm(one[: n(1.7)]), 0.02, 0.3)
    toot = fade(norm(speed(one[: n(0.5)], 1.03)), 0.02, 0.1)
    rest = s(w, 0, None, low=180, at=0.2, start=5.0)
    again = fade(norm(speed(rest[: n(0.9)], 1.03)), 0.02, 0.25)
    longer = fade(norm(speed(one[: n(2.3)], 0.97)), 0.02, 0.45)
    return [done(long), done(layer((toot, 0, 0), (again, 0.6, 0))), done(longer)]


def beam():
    """Heavy wood passing just overhead: the air comes up, is loudest, falls away."""
    out = []
    for i, (a, b) in enumerate([(43, 40), (42, 29), (40, 43)]):
        low = bend(s(f"bamboo/swosh-{a}", -9, None, low=60), [(0, 0.9), (0.5, 1.15), (1, 0.6)], 1.0)
        high = bend(s(f"bamboo/swosh-{b}", -3, None, low=200), [(0, 1.1), (0.5, 1.2), (1, 0.7)], 0.8)
        rumble = norm(lp(cut("garratt/South_Australian_Railways_Garratt_406_starts_off", 110 + 7 * i, 1.1), 500))
        rumble = hump(rumble, [(0, 0.15), (0.45, 1), (1, 0)])
        out.append(done(hump(layer((low, 0.05, 0), (high, 0.2, -4), (rumble, 0, -5)), [(0, 0.6), (0.4, 1), (1, 0.6)]), 0.2))
    return out


def bonk():
    """A head against a beam: hollow, round, and no harm done."""
    out = []
    for i in range(3):
        k = [0, -2, 2][i]
        a = decay(s(f"vcsl/LogDrumLo_MedM_v{i + 1}_rr1_Sum", 4 + k, 0.45, 0.2, low=90), 0.35)
        b = decay(s(f"vcsl/wood_click_f_rr{i % 2 + 1}", -12 + k, 0.3, 0.15, low=150), 0.25)
        c = decay(s(f"metalwood/wood_hit_0{[7, 8, 9][i]}", k, 0.15, low=100), 0.12)
        out.append(done(layer((a, 0, 0), (b, 0, -2), (c, 0, -6))))
    return out


def overboard():
    """A whistle falling away behind the train."""
    out = []
    for i in range(3):
        x = s("vcsl/Main_BallWhistle_Long-001", 0, None, low=300, at=0.3)
        x = bend(x, [(0, [1.0, 1.12, 0.9][i]), (0.15, [1.08, 1.2, 0.98][i]), (1, [0.55, 0.62, 0.5][i])], [1.3, 1.15, 1.5][i])
        x = norm(x)
        # Further off: duller and quieter.
        far = np.linspace(0, 1, len(x))
        x = (x * (1 - far) + lp(x, 1_200) * far) * (1 - 0.92 * far)
        out.append(done(fade(x, 0.008, 0.0), 0.2))
    return out


def lamp_pass():
    out = []
    for i, k in enumerate([1, 4, 8, 6, 10, 12]):
        air = bend(s(f"swishes/swish-{k}", -5, None, low=150), [(0, 0.85), (0.5, 1.15), (1, 0.7)], 0.42)
        air = lp(norm(air), 4_500)
        paper = s(f"paper/paper_sound_-_{i % 3 + 1}", -4, 0.25, 0.12, low=300, high=3_500)
        out.append(done(hump(layer((air, 0, 0), (paper, 0.08, -16)), [(0, 0.5), (0.45, 1), (1, 0.2)]), 0.08))
    return out


# ---- snow bell ---------------------------------------------------------------------


def step_snow():
    """Deep snow: a long, soft crunch."""
    cast = [("snowdry/snow_step_dry-0%d" % k, 0) for k in range(1, 5)] + [("snowwalk/SnowWalk", -1), ("snowwalk/SnowWalk2", -1)]
    return [done(fade(s(name, semi, 0.34, 0.16, low=120, high=7_000, at=0.12), 0.004, 0.0)) for name, semi in cast]


def step_path():
    """Trodden snow: short, firm, a little higher, with the boot under it."""
    out = []
    for i, k in enumerate([1, 2, 4, 6, 8, 9]):
        a = s(f"snowwet/snow_step_wet-0{k}", 1, 0.17, 0.08, low=220, high=8_000, at=0.15)
        b = s(f"apparel/boots-leather-step-0{i % 4 + 1}", 1, 0.09, low=110, high=3_000)
        out.append(done(layer((a, 0, 0), (b, 0, -8)), 0.02))
    return out


def slide_snow():
    """A long scrape, built from grains of the snow steps laid over one another."""
    out = []
    for i in range(3):
        rng = np.random.default_rng(90 + i)
        parts, at = [], 0.0
        while at < 0.62:
            g = s(f"snowdry/snow_step_dry-0{int(rng.integers(1, 5))}", float(rng.uniform(1, 5)), None, low=400, high=8_000)
            start = int(rng.integers(0, max(1, len(g) - n(0.12))))
            g = fade(norm(g[start : start + n(0.12)]), 0.025, 0.04)
            parts.append((g, at, float(rng.uniform(-4, 0))))
            at += float(rng.uniform(0.035, 0.055))
        x = norm(layer(*parts))
        out.append(done(hump(x, [(0, 0.5), (0.12, 1), (0.6, 0.65), (1, 0)]), 0.08))
    return out


def bell_struck():
    """Three strokes of one great bell: tube bells far down, over a gong, with the striker."""
    out = []
    for name, played in [("vcsl/chimes_C3_f_rr1", 60), ("vcsl/chimes_D3_ff_rr1", 62), ("vcsl/chimes_E3_ff_rr2", 64)]:
        x = tube(name, played, 45, 5.0, 8.0, low=55)
        y = speed(x, 1.0042)
        g = s("vcsl/gong_2_f", -3, 4.5, 2.8, low=45, high=3_000)
        knock = decay(s("vcsl/LogDrumLo_MedM_v3_rr1_Sum", -4, 0.3, low=70), 0.25)
        body = decay(s("vcsl/BDrumNew_hit_v5_rr2_Sum", 2, 0.8, low=50), 0.7)
        clang = decay(s("vcsl/chimes_C4_ff_rr2", -15, 1.2, low=300, at=0.35), 0.9)
        out.append(done(layer((length(x, 4.6, 2.8), 0, 0), (length(y, 4.6, 2.8), 0, -5), (g, 0, -7), (knock, 0, -5), (body, 0, -6), (clang, 0, -10)), 1.6))
    return out


def bell_wave():
    """The ring running out over the snow: a low hum and pushed air, 1.9 s to 26 m."""
    out = []
    for i in range(3):
        hum = s("vcsl/gong_2_mp", -7 + i, None, low=50, high=900, at=0.1, start=0.3)
        hum = fade(norm(hum[: n(1.9)]), 0.2, 0.0)
        gust = norm(bp(cut("park/park_ambience_wind", 21 + 8 * i, 2.6), 200, 2_500))
        gust = bend(gust, [(0, 0.8), (0.5, 1.5), (1, 1.1)], 1.9)
        air = s("sfx100b/sfx100v2_air_02", -7 - i, None, low=200, high=3_500)
        air = bend(air, [(0, 1.2), (1, 0.6)], 1.4)
        x = layer((hum, 0, -2), (gust, 0, 0), (air, 0, -8))[: n(1.9)]
        out.append(done(hump(norm(x), [(0, 0.35), (0.25, 1), (0.6, 0.7), (1, 0)]), 0.3))
    return out


def bp(x, lo, hi):
    return lp(hp(x, lo), hi)


# ---- instruments -------------------------------------------------------------------


def marimba():
    out = []
    for k in ["F1", "C2", "G2", "B2", "F3", "C4", "G4", "B4", "F5", "C6"]:
        x = s(f"vcsl/Marimba_hit_Outrigger_{k}_med_01", 0, 2.4, low=60, at=0.3)
        m, x = in_tune(x, midi(k))
        out.append((m, length(decay(x, 2.4, 0.1), 1.8, 0.9)))
    return out


def fiddle():
    """A solo violin, leaned towards the nose of a two-stringed fiddle."""
    out = []
    for k in ["G3", "C4", "E4", "A4", "C5", "E5", "A5", "C6"]:
        x = s(f"vsco/LLVln_ArcoVib_{k}_f", 0, 3.0, low=150, at=0.3, start=0.15)
        m, x = in_tune(x, midi(k) - 12)
        x = bell(bell(x, 1_100, 5, 1.4), 2_400, 3, 2.0)
        out.append((m, length(fade(x, 0.02, 0.0), 2.1, 0.3)))
    return out


def chime():
    """Small bells."""
    out = []
    for k in ["D4", "F#4", "A4", "C5", "E5", "G#5", "C6"]:
        x = s(f"vcsl/sus_{k}_r01_main", 0, 2.6, low=200, at=0.35)
        m, x = in_tune(x, midi(k))
        out.append((m, length(decay(x, 2.6, 0.1), 1.8, 0.9)))
    return out


def lowflute():
    """A bass recorder."""
    out = []
    for k in ["F2", "A2", "C3", "E3", "G3", "B3", "D4"]:
        x = s(f"vcsl/BassRecorder_SusVib_{k}_rr1_Main", 0, 2.8, low=90, at=0.2)
        m, x = in_tune(x, midi(k))
        out.append((m, length(fade(x, 0.012, 0.0), 2.2, 0.35)))
    return out


# ---- backgrounds -------------------------------------------------------------------
#
# Each is built as a circle of exactly 40 s: whatever runs over the end comes round
# to the start, so there is no join to hide.


def put(out, x, at, gain=0.0):
    """Add at `at` seconds, going round the circle."""
    i = (n(at) + np.arange(len(x))) % len(out)
    np.add.at(out, i, x * db(gain))


def ring(x, cross=3.0):
    """A stretch of recording closed into the circle."""
    w = n(cross)
    assert len(x) >= LOOP + w, f"only {len(x) / SR:.1f} s of source"
    y = np.array(x[:LOOP])
    a = np.arange(w) / w * np.pi / 2
    y[:w] = x[:w] * np.sin(a) + x[LOOP : LOOP + w] * np.cos(a)
    return y


def around(x, f):
    """Filter a circle without a step at its start."""
    return f(np.concatenate([x[-SR:], x]))[SR:]


def level_(x, rms):
    return x * (rms / np.sqrt(np.mean(x * x)))


def room(x, t60, wet_, top, seed):
    """A room that goes round with the loop."""
    rng = np.random.default_rng(seed)
    t = np.arange(n(t60)) / SR
    ir = lp(rng.standard_normal(len(t)) * np.exp(-6.9 * t / t60), top)
    ir[: n(0.012)] = 0
    ir /= np.sqrt(np.sum(ir * ir))
    tail = np.fft.irfft(np.fft.rfft(x) * np.fft.rfft(ir, len(x)), len(x))
    return x + tail * wet_


def breathe(cycles):
    """A slow rise and fall between 0 and 1 that comes round with the loop."""
    at = np.arange(LOOP) / LOOP
    return 0.5 + sum(np.sin(2 * np.pi * (c * at + ph)) for c, ph in cycles) / (2 * len(cycles))


def as_loop(y):
    """The form bank.rs joins: the last TAIL frames repeat the first. It adds head and
    tail with equal-power weights, which for two equal signals is louder, so both are
    turned down by that much here and the result is the circle itself."""
    y = y - np.mean(y)
    y = norm(y)
    a = np.arange(TAIL) / TAIL * np.pi / 2
    head = y[:TAIL] / (np.sin(a) + np.cos(a))
    return np.concatenate([head, y[TAIL:], head])


def still_air(speed_=1.0, shift=0.0, seconds=27.0):
    """Wind round the whole circle, from the stretch of the recording with no birds in it."""
    one = fade(speed(cut("park/park_ambience_wind", 21.0, seconds), speed_), 3.0, 3.0)
    out, at, step = np.zeros(LOOP), shift, len(one) / SR - 3.0
    turns = max(2, int(round(40 / step)))
    for k in range(turns):
        put(out, one, shift + k * 40 / turns)
    return out


def bath_room():
    """A big tiled room: the pool stirring, drips near and far."""
    pool = cut("water40/loop_water_02")
    # Seven seconds of water, gone round unevenly at two speeds.
    base = np.zeros(LOOP)
    for speed_, gain, shift in [(0.82, 0.0, 0.0), (0.63, -4.0, 2.7)]:
        one = fade(speed(pool, speed_), 0.6, 0.6)
        at = shift
        while at < 40:
            put(base, one, at, gain)
            at += len(one) / SR - 0.6
    base = around(base, lambda v: bp(v, 120, 2_200))
    base = level_(base, 0.02) * (0.55 + 0.45 * breathe([(5, 0.1), (7, 0.6), (11, 0.3)]))
    drips = np.zeros(LOOP)
    rng = np.random.default_rng(31)
    at = 0.4
    while at < 40:
        d = s(f"water40/bubble_0{int(rng.integers(1, 4))}", float(rng.uniform(6, 16)), 0.09, 0.07, low=700, high=6_000)
        put(drips, d, at, float(rng.uniform(-20, -6)))
        at += float(rng.uniform(0.5, 1.9))
    basement = ring(np.resize(cut("drips/atmosbasement.mp3_"), LOOP + n(3.0)))
    basement = level_(around(basement, lambda v: bp(v, 350, 6_000)), 0.008)
    y = base + level_(room(drips * 0.5, 1.9, 0.8, 4_000, 3), 0.012) + basement
    return [as_loop(room(y, 1.6, 0.35, 3_000, 4))]


def train_rails():
    """Running noise from a steam train, its puffs on the eighths, the joints under each
    pair of beats ("da-dum, da-dum", built from struck wood and metal), wind and timber."""
    run = cut("garratt/South_Australian_Railways_Garratt_406_starts_off", 100, 44)
    run = level_(around(ring(run), lambda v: bp(v, 60, 2_500)), 0.022)
    rng = np.random.default_rng(132)
    beat = BEAT / SR
    joints = np.zeros(LOOP)
    hits = []
    for i in range(4):
        a = decay(s(f"metalwood/wood_hit_0{[7, 8, 9, 6][i]}", -7, 0.14, low=70, high=1_800), 0.11)
        b = decay(s(f"metalwood/metal_hit_0{[1, 2, 3, 1][i]}", -10, 0.12, low=150, high=2_500), 0.09)
        c = decay(s(f"vcsl/LogDrumLo_MedM_v{i % 3 + 1}_rr1_Sum", -5, 0.18, low=60), 0.14)
        hits.append(norm(layer((a, 0, 0), (b, 0, -9), (c, 0, -4))))
    for pair in range(44):
        for k, (when, gain) in enumerate([(0.0, 0.0), (0.25, -3.0), (1.0, -5.0), (1.25, -8.0)]):
            put(joints, hits[(pair + k) % 4], (pair * 2 + when) * beat, gain + float(rng.uniform(-1, 0.5)))
    puffs = [fade(norm(cut("jacobite/The_Jacobite_steam_train_-_2026-09-06", t - 0.015, 0.14)), 0.008, 0.07) for t in (8.61, 9.5, 10.29, 11.49, 9.06, 10.62)]
    chuffs = np.zeros(LOOP)
    for k in range(176):
        put(chuffs, hp(puffs[k % 6], 250), k * beat / 2, 0.0 if k % 2 == 0 else -5.0)
    wind = level_(around(still_air(), lambda v: bp(v, 250, 2_500)), 0.012) * (0.45 + 0.55 * breathe([(3, 0.2), (5, 0.7)]))
    wood = np.zeros(LOOP)
    creaks = [("creak/tree_creak", -5, 0.0), ("kenney/creak1", -6, 0.0), ("kenney/creak2", -9, 0.0), ("kenney/creak3", -7, 0.0)]
    for at, which, gain in [(2.9, 1, -6), (9.6, 0, -4), (14.1, 2, -8), (21.3, 3, -5), (28.0, 1, -9), (33.2, 0, -7), (38.4, 2, -6)]:
        name, semi, start = creaks[which]
        put(wood, fade(s(name, semi, 0.9, 0.4, low=150, high=3_000, start=start), 0.02, 0.0), at, gain)
    y = run + level_(joints, 0.03) + level_(chuffs, 0.012) + wind + wood * 0.05
    return [as_loop(y)]


def snow_wind():
    """Wind over open snow, gusting, and higher up the hiss of far pines."""
    low = around(still_air(), lambda v: bp(v, 90, 700))
    low = level_(low, 0.03) * (0.35 + 0.65 * breathe([(3, 0.0), (4, 0.35), (7, 0.8)]))
    # The same air a little higher and thinned out is the needles.
    pines = around(still_air(1.25, 9.0), lambda v: bp(v, 2_200, 6_000))
    pines = level_(pines, 0.007) * (0.2 + 0.8 * breathe([(3, 0.1), (4, 0.45)]))
    # A thin whistle of wind round the tower, now and then.
    keen = around(still_air(0.8, 17.0), lambda v: bell(bp(v, 500, 1_400), 850, 14, 6))
    keen = level_(keen, 0.009) * breathe([(2, 0.6), (5, 0.2)]) ** 3
    snow = np.zeros(LOOP)
    for at, k, gain in [(7.4, "01", -16), (19.9, "03", -19), (31.2, "02", -17)]:
        put(snow, fade(s(f"snowdry/snow_step_dry-{k}", -7, 0.5, 0.3, low=200, high=3_000), 0.05, 0.0), at, gain)
    return [as_loop(low + pines + keen + snow * 0.03)]


def sfx(make, place, **k):
    return {"kind": "sfx", "make": make, "place": place, **k}


def drum(make, place, **k):
    return {"kind": "drum", "make": make, "place": place, **k}


def notes(make, place, **k):
    return {"kind": "notes", "make": make, "place": place, **k}


def loop(make, place):
    return {"kind": "loop", "make": make, "place": place, "tail": TAIL, "q": 3, "half": True}


ALL = {
    "HugMmm": sfx(hug_mmm, "hugger"),
    "HugAww": sfx(hug_aww, "hugger"),
    "PickUp": sfx(pick_up, "hugger", crest=13),
    "Join": sfx(join, "hugger", crest=13),
    "DrumHup": sfx(drum_hup, "drummer"),
    "DrumPulse": sfx(drum_pulse, "drummer", crest=12),
    "DrumThump": sfx(drum_thump, "drummer", crest=13),
    "bath_room": loop(bath_room, "bath"),
    "RollWet": sfx(roll_wet, "bath"),
    "SlideWet": sfx(slide_wet, "bath"),
    "SplashSmall": sfx(splash_small, "bath", crest=14),
    "SplashBig": sfx(splash_big, "bath"),
    "ClimbOut": sfx(climb_out, "bath", crest=14),
    "SteamHiss": sfx(steam_hiss, "bath"),
    "TokHi": drum(tok_hi, "bath", crest=17),
    "TokLo": drum(tok_lo, "bath", crest=16),
    "marimba": notes(marimba, "bath", crest=14, half=True),
    "train_rails": loop(train_rails, "train"),
    "TrainHorn": sfx(train_horn, "train"),
    "Beam": sfx(beam, "train"),
    "Bonk": sfx(bonk, "train", crest=13),
    "Overboard": sfx(overboard, "train", gain=-9.0),
    "LampPass": sfx(lamp_pass, "train"),
    "fiddle": notes(fiddle, "train", crest=12, half=True),
    "snow_wind": loop(snow_wind, "snow"),
    "StepSnow": sfx(step_snow, "snow", crest=15),
    "StepPath": sfx(step_path, "snow", crest=15, gain=-4.0),
    "SlideSnow": sfx(slide_snow, "snow"),
    "BellStruck": sfx(bell_struck, "snow", half=True),
    "BellWave": sfx(bell_wave, "snow", half=True),
    "chime": notes(chime, "snow", crest=10),
    "lowflute": notes(lowflute, "snow", crest=12, half=True),
}
