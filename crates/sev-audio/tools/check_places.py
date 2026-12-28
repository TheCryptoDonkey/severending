#!/usr/bin/env python3
"""Check the clips of the other places: ledger, licences, loudness, clipping, edits, loops, notes, size.

    python3 -I crates/sev-audio/tools/check_places.py

Writes assets/LEVELS.tsv (peak, RMS and loudness of every new clip beside today's
clips of the same role, as cut, before the mixer's levels) and exits with 1 if anything is wrong.
"""

import collections
import hashlib
import json
import re
import site
import sys
from pathlib import Path

# -I leaves out the user's site and this folder; both are wanted, nothing else.
sys.path.append(site.getusersitepackages())
sys.path.insert(0, str(Path(__file__).resolve().parent))

import numpy as np  # noqa: E402

from dsp import SR, loud, pitch_of, read, semis  # noqa: E402

CRATE = Path(__file__).resolve().parents[1]
ROOT = CRATE.parents[1]
OUT = CRATE / "assets"
RAW = ROOT / "docs/local/sound/raw"
BOOK = ROOT / "docs/local/sound/work/book.json"

# New set: the clips of today that play the same part.
ROLES = {
    "HugMmm": "Groan Moan Yelp",
    "HugAww": "Groan Moan Yelp",
    "DrumHup": "Groan Moan Yelp",
    "PickUp": "Snag Snick Slice",
    "Join": "Snap Boing Snick",
    "DrumPulse": "Odaiko Chu Heart",
    "DrumThump": "Land Punch Kick",
    "RollWet": "Roll Land",
    "SlideWet": "Roll Dodge Land",
    "SplashSmall": "StepSoft Land Whiff",
    "SplashBig": "StallCrash StallCrack",
    "ClimbOut": "Roll StallHeave",
    "SteamHiss": "Spin SwingHeavy Arrive",
    "TrainHorn": "DrumCall BellOpen GameOver",
    "Beam": "SwingHeavy Spin Arrive",
    "Bonk": "Bat Clack",
    "Overboard": "Boing BellCross Arrive",
    "LampPass": "Whiff Dodge Swing",
    "StepSnow": "StepSoft",
    "StepPath": "StepSoft",
    "SlideSnow": "Roll Dodge",
    "BellStruck": "NightBell BellDone",
    "BellWave": "NightBell Sigh Spin",
    "TokHi": "BlockHi BlockLo Rim",
    "TokLo": "BlockHi BlockLo",
    "marimba": "koto shamisen",
    "fiddle": "flute shamisen",
    "chime": "koto bell_lo bell_hi",
    "lowflute": "flute",
}
# A starting point for wiring: the level of each effect's rule in sfx.rs (drums and
# instruments take theirs from the score), and the trim of each loop, which puts it
# near -33 dBFS, about where the fair's three loops sit together.
LEVEL = {
    "HugMmm": 0.35, "HugAww": 0.45, "DrumHup": 0.35, "PickUp": 0.5, "Join": 0.65, "DrumPulse": 0.55, "DrumThump": 0.75,
    "RollWet": 0.4, "SlideWet": 0.42, "SplashSmall": 0.45, "SplashBig": 0.7, "ClimbOut": 0.45, "SteamHiss": 0.4,
    "TrainHorn": 0.75, "Beam": 0.65, "Bonk": 0.8, "Overboard": 0.55, "LampPass": 0.3,
    "StepSnow": 0.13, "StepPath": 0.11, "SlideSnow": 0.42, "BellStruck": 0.84, "BellWave": 0.55,
    "bath_room": 0.29, "train_rails": 0.28, "snow_wind": 0.19,
}
# How far outside the loudness of those a new clip may lie, in LU.
SPARE = 4.0
# What each instrument must cover without moving a note more than three semitones.
RANGES = {"marimba": (38, 93), "fiddle": (52, 87), "chime": (72, 98), "lowflute": (50, 77)}
TAIL = 2_400
LOOP = 40 * SR

wrong = []


def check(ok, what):
    if not ok:
        wrong.append(what)


def dbfs(v):
    return 20 * np.log10(max(float(v), 1e-9))


def set_of(stem):
    return re.sub(r"_\d+$", "", stem)


def rows(path):
    lines = path.read_text().splitlines()
    head = lines[0].split("\t")
    out = [line.split("\t") for line in lines[1:]]
    for r in out:
        check(len(r) == len(head), f"{path.name}: {r[0]} has {len(r)} columns")
    return out


def ledger():
    got, made = {}, {}
    for r in rows(OUT / "SOURCES.tsv"):
        to = got if r[1] == "downloaded" else made
        check(r[0] not in to, f"{r[0]} listed twice")
        to[r[0]] = r
    on_disk = {f"clips/{p.name}" for p in (OUT / "clips").iterdir()}
    for f in sorted(on_disk - set(made)):
        wrong.append(f"{f} has no ledger line")
    for f in sorted(set(made) - on_disk):
        wrong.append(f"{f} is listed and missing")
    used = set()
    for f, r in made.items():
        check((r[2], r[5]) == ("Decented", "CC BY 4.0"), f"{f}: not listed as our own")
        if r[9] == "synthesised":
            continue
        for part in r[9].split("; "):
            download = part.split("!")[0]
            check(download in got, f"{f} uses the unlisted {part}")
            used.add(download)
    for f, r in got.items():
        check(r[5] == "CC0 1.0", f"{f}: licence {r[5]}")
        check(all(r[i] for i in (2, 6, 7)), f"{f}: author, wording or date empty")
        check(r[3].startswith("https://") and r[4].startswith("https://"), f"{f}: address")
        check((r[9] == "not used") == (f not in used), f"{f}: 'made from' is out of date")
        file = RAW / f
        check(file.is_file(), f"{f}: the download is missing")
        if file.is_file():
            check(hashlib.sha256(file.read_bytes()).hexdigest() == r[8], f"{f}: SHA-256 differs")
    return used, got


def seam(name, d):
    """The join exactly as bank.rs makes it, then measured as tests/clips.rs does."""
    size = len(d) - TAIL
    check(size == LOOP, f"{name}: {size} frames, not 40 s")
    a = np.arange(TAIL) / TAIL * np.pi / 2
    x = d[:size].copy()
    x[:TAIL] = x[:TAIL] * np.sin(a) + d[size : size + TAIL] * np.cos(a)
    step = np.abs(np.diff(x))
    jump = abs(x[0] - x[-1])
    w = SR // 10
    across = np.sqrt(np.mean(np.concatenate([x[-w // 2 :], x[: w // 2]]) ** 2))
    tenths = np.sort(np.sqrt(np.mean(x[: size // w * w].reshape(-1, w) ** 2, axis=1)))
    check(jump <= step.max(), f"{name}: jumps at the seam")
    check(tenths[0] <= across <= tenths[-1] and across > np.median(tenths) * 0.6, f"{name}: level dips or swells at the seam")
    print(f"{name}: seam step {jump:.4f} (usual {np.median(step):.4f}, largest {step.max():.4f}); "
          f"100 ms across {dbfs(across):.1f} dBFS, median {dbfs(np.median(tenths)):.1f}")


def main():
    used, got = ledger()
    whole = json.loads(BOOK.read_text())
    book = {k: b for k, b in whole.items() if "place" in b}
    today = {k: b for k, b in whole.items() if "place" not in b}
    new = [f"{c['file']}.ogg" for b in book.values() for c in b["clips"]]
    clips = {Path(f).stem: read(OUT / "clips" / f) for f in new if (OUT / "clips" / f).exists()}

    ref = {}
    for name, b in today.items():
        ref[name] = [loud(read(CRATE / f"assets/clips/{c['file']}.ogg")) for c in b["clips"]]

    listed = [["file", "place", "role (today's clips)", "seconds", "peak dBFS", "RMS dBFS", "loudest 100 ms LUFS", "today's range", "suggested level or trim"]]
    for name, b in book.items():
        for c in b["clips"]:
            stem = c["file"]
            if stem not in clips:
                wrong.append(f"{stem} is in the book and not on disk")
                continue
            d = clips[stem]
            top = np.abs(d).max()
            lu, span = loud(d), "-"
            role = ROLES.get(name, "fair loops")
            # As tests/clips.rs: the codec may overshoot a little, more means clipped.
            check(0.3 < top < 1.2, f"{stem}: peak {top:.2f}")
            flat = np.convolve((np.abs(d) > 0.999 * top).astype(int), np.ones(8, int), "valid")
            check(flat.max() < 8, f"{stem}: flat top")
            check(abs(d.mean()) < 0.005, f"{stem}: DC")
            lead = np.argmax(np.abs(d) > top * 0.01) / SR
            check(lead <= 0.08, f"{stem}: {lead * 1000:.0f} ms of silence at the start")
            if b["kind"] == "loop":
                seam(stem, d)
                fair = [dbfs(np.sqrt(np.mean(read(p) ** 2))) for p in sorted((CRATE / "assets/clips").glob("fair_*.ogg"))]
                rms = dbfs(np.sqrt(np.mean(d**2)))
                span = f"RMS {min(fair):.1f} to {max(fair):.1f}"
                check(min(fair) - 3 <= rms <= max(fair) + 3, f"{stem}: RMS {rms:.1f} against the fair's {span}")
            else:
                check(abs(d[0]) < 0.03, f"{stem}: click at the start")
                check(np.abs(d[-24:]).max() < 0.01, f"{stem}: click at the end")
                those = [v for r in role.split() for v in ref[r]]
                span = f"{min(those):.1f} to {max(those):.1f}"
                check(min(those) - SPARE <= lu <= max(those) + SPARE, f"{stem}: {lu:.1f} LUFS against {span} ({role})")
            listed.append([f"clips/{stem}.ogg", b["place"], role, f"{len(d) / SR:.2f}", f"{dbfs(top):.1f}",
                           f"{dbfs(np.sqrt(np.mean(d**2))):.1f}", f"{lu:.1f}", span, str(LEVEL.get(name, "-"))])

        if b["kind"] == "notes":
            keys = [c["key"] for c in b["clips"]]
            lo, hi = RANGES[name]
            far = max(min(abs(m - k) for k in keys) for m in range(lo, hi + 1))
            check(far <= 3, f"{name}: a note is moved {far} semitones")
            for c in b["clips"]:
                want = 440 * semis(c["key"] - 69)
                f = pitch_of(clips[c["file"]], want * semis(-1), want * semis(1))
                cents = 1200 * np.log2(f / want)
                check(abs(cents) < 30, f"{c['file']}: {cents:+.0f} cents out")
            print(f"{name}: keys {keys}, covers {lo}-{hi}, moved at most {far}")

    (OUT / "LEVELS.tsv").write_text("".join("\t".join(r) + "\n" for r in listed))
    size = sum((OUT / "clips" / f).stat().st_size for f in new)
    check(size <= 12_000_000, f"{size / 1e6:.1f} MB of new clips")
    secs = collections.Counter()
    for name, b in book.items():
        secs[b["place"]] += sum(c["frames"] for c in b["clips"]) / SR
    print(f"{len(clips)} clips, {size / 1e6:.2f} MB, decoded {sum(secs.values()) * SR * 4 / 1e6:.1f} MB:",
          ", ".join(f"{k} {v:.0f} s" for k, v in secs.items()))
    print(f"{len(used)} downloads used, by {len({got[u][2] for u in used})} authors")
    for w in wrong:
        print("WRONG", w)
    print("FAILED" if wrong else "all good")
    sys.exit(bool(wrong))


if __name__ == "__main__":
    main()
