#!/usr/bin/env python3
"""One listening file per place into docs/local/audio/new/, with its order beside it.

    python3 -I crates/sev-audio/tools/tour_places.py

Effects and backgrounds are played at the levels suggested in check_places.py, all
turned up by the same amount so that a tour is comfortable to hear on its own.
"""

import json
import site
import sys
import wave
from pathlib import Path

sys.path.append(site.getusersitepackages())
sys.path.insert(0, str(Path(__file__).resolve().parent))

import numpy as np  # noqa: E402

from check_places import BOOK, LEVEL, OUT, ROOT, TAIL  # noqa: E402
from dsp import SR, db, n, read, semis  # noqa: E402

TO = ROOT / "docs/local/audio/new"
UP = 3.0

PLACES = {
    "bathhouse": ("bath_room", "marimba", "RollWet SlideWet SplashSmall SplashBig ClimbOut SteamHiss TokHi TokLo HugMmm HugAww PickUp Join"),
    "night_train": ("train_rails", "fiddle", "TrainHorn Beam Bonk Overboard LampPass DrumHup DrumPulse DrumThump"),
    "snow_bell": ("snow_wind", "chime lowflute", "StepSnow StepPath SlideSnow BellStruck BellWave"),
}


def main():
    TO.mkdir(parents=True, exist_ok=True)
    book = json.loads(BOOK.read_text())
    clip = lambda c: read(OUT / f"clips/{c['file']}.ogg")

    for place, (bed_name, instruments, effects) in PLACES.items():
        d = clip(book[bed_name]["clips"][0])
        size = len(d) - TAIL
        a = np.arange(TAIL) / TAIL * np.pi / 2
        bed = d[:size].copy()
        bed[:TAIL] = bed[:TAIL] * np.sin(a) + d[size:] * np.cos(a)
        bed *= LEVEL[bed_name]

        parts, order, at = [], [], 0.0

        def say(text):
            order.append(f"{int(at // 60)}:{at % 60:04.1f}  {text}")

        def add(x, gap):
            nonlocal at
            parts.append((x, n(at)))
            at += len(x) / SR + gap

        say("background alone")
        at = 10.0
        say("effects, over the background")
        for name in effects.split():
            clips = book[name]["clips"]
            say(f"{name} ({len(clips)})")
            for c in clips:
                add(clip(c) * LEVEL.get(name, 0.4), 0.45)
            at += 0.6
        for name in instruments.split():
            clips = book[name]["clips"]
            say(f"{name}: each recorded note, low to high")
            for c in clips:
                add(clip(c)[: n(0.9)] * 0.25 * np.minimum(1, (n(0.9) - np.arange(min(len(clip(c)), n(0.9)))) / n(0.1)), 0.0)
            say(f"{name}: a phrase in the game's mode")
            have = {c["key"]: clip(c) for c in clips}
            middle = sorted(have)[len(have) // 2]
            base = 62 + 12 * round((middle - 62) / 12)
            for step, beats in zip([0, 2, 7, 9, 7, 5, 2, 0], [1, 1, 1, 1, 1, 1, 1, 3]):
                m = base + step
                k = min(have, key=lambda key: abs(key - m))
                x = have[k]
                r = semis(m - k)
                y = np.interp(np.arange(int(len(x) / r)) * r, np.arange(len(x)), x)[: n(0.34 * beats)]
                y[-n(0.06):] *= np.linspace(1, 0, n(0.06))
                add(y * 0.3, 0.0)
            at += 1.0
        end = n(at + 1.0)
        out = np.tile(bed, end // size + 2)[:end]
        out[: n(0.5)] *= np.linspace(0, 1, n(0.5))
        for x, i in parts:
            out[i : i + len(x)] += x[: len(out) - i]
        at = end / SR + 1.0
        say("the background's join: its last 6 s, then its first 6 s")
        out = np.concatenate([out, np.zeros(n(1.0)), bed[-n(6) :], bed[: n(6)]])
        out = out * db(20 * np.log10(UP))
        top = np.abs(out).max()
        if top > 0.98:
            out *= 0.98 / top
        with wave.open(str(TO / f"tour_{place}.wav"), "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(SR)
            w.writeframes((out * 32767).astype("<i2").tobytes())
        (TO / f"tour_{place}.txt").write_text("\n".join(order) + "\n")
        print(f"tour_{place}.wav {len(out) / SR:.0f} s, turned up to peak {min(top, 0.98):.2f}")


if __name__ == "__main__":
    main()
