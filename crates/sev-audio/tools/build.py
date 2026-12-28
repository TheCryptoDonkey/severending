#!/usr/bin/env python3
"""Cut, layer, tune and level the raw recordings into the clips the game carries.

    python3 crates/sev-audio/tools/build.py            everything
    python3 crates/sev-audio/tools/build.py Slice ...  only these (assets not listed stay)
    python3 crates/sev-audio/tools/build.py --ledger   clips.rs, ledger and credits only

Recipes are in recipes.py (the fair) and places.py (the other places).
Reads docs/local/sound/raw/ (see fetch.py). Writes assets/clips/*.ogg, src/clips.rs,
assets/SOURCES.tsv and assets/credits.txt. Every recording a recipe opens is noted, so
the ledger cannot drift from what was really used.
"""

import json
import subprocess
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from dsp import *  # noqa: E402,F403
import places  # noqa: E402
import recipes  # noqa: E402

recipes.ALL.update(places.ALL)
# Where the code has a shorter name than the recipe.
SFX = {"DrumThump": "Thump"}

CRATE = Path(__file__).resolve().parents[1]
CLIPS = CRATE / "assets/clips"
WORK = CRATE.parents[1] / "docs/local/sound/work"
FETCHED = CRATE.parents[1] / "docs/local/sound/fetched.json"

# Peak-to-loudness allowed before the limiter steps in, in dB.
CREST = 13.0


def level(set_, crest):
    """Bring a set to one loudness. The loudest peak of the set becomes 1."""
    out = []
    for x in set_:
        x = limit(norm(hp(x, 35)), crest)
        out.append(x)
    want = np.median([loud(x) for x in out])
    out = [x * db(want - loud(x)) for x in out]
    top = max(np.abs(x).max() for x in out)
    return [x / top for x in out]


def make(name):
    recipes.used.clear()
    r = recipes.ALL[name]
    try:
        made = r["make"]()
    except (LookupError, ValueError) as e:
        return name, str(e)
    keys = None
    if r["kind"] == "notes":
        keys, made = [k for k, _ in made], [x for _, x in made]
    if r["kind"] == "loop":
        sets = [norm(x) for x in made]
    else:
        sets = [fade(x, 0.0004 if r["kind"] != "notes" else 0.0015, 0.0) for x in level(made, r.get("crest", CREST))]
        sets = [x * db(r.get("gain", 0.0)) for x in sets]
    rows = []
    # Long sounds with little on top are stored at half the rate: they decode in half
    # the time, and bank.rs doubles them again.
    half = r.get("half", False)
    for i, x in enumerate(sets):
        file = f"{name.lower()}_{keys[i] if keys else i + 1}"
        x = x[: len(x) - len(x) % 2] if half else x
        write(CLIPS / f"{file}.ogg", x, r.get("q", 5), SR // 2 if half else SR)
        rows.append({"file": file, "frames": len(x), "key": keys[i] if keys else None})
    return name, {"kind": r["kind"], "half": half, "clips": rows, "from": sorted(recipes.used), "tail": r.get("tail", 0)}


def rust(book):
    halved = {c["file"] for b in book.values() if b.get("half") for c in b["clips"]}

    def clip(c):
        macro = "half" if c["file"] in halved else "clip"
        return f'{macro}!("{c["file"]}", {c["frames"]})'

    def block(cs):
        return "".join(f"            {clip(c)},\n" for c in cs)

    out = [
        "//! The recorded clips. Written by tools/build.py: change the recipes, not this file.\n",
        "use crate::bank::{Clip, Drum, Loop};",
        "use crate::Sfx;\n",
        "macro_rules! clip {",
        "    ($name:literal, $frames:literal) => {",
        "        Clip {",
        "            name: $name,",
        '            ogg: include_bytes!(concat!("../assets/clips/", $name, ".ogg")),',
        "            frames: $frames,",
        "            half: false,",
        "        }",
        "    };",
        "}\n",
        "/// Stored at half the rate.",
        "macro_rules! half {",
        "    ($name:literal, $frames:literal) => {",
        "        Clip {",
        "            half: true,",
        "            ..clip!($name, $frames)",
        "        }",
        "    };",
        "}\n",
        "/// Every variant of an effect; empty where it is still synthesised.",
        "#[rustfmt::skip]",
        "pub fn sfx(s: Sfx) -> &'static [Clip] {",
        "    match s {",
    ]
    for name, b in book.items():
        if b["kind"] == "sfx":
            out.append(f"        Sfx::{SFX.get(name, name)} => const {{ &[\n{block(b['clips'])}        ] }},")
    out += ["        _ => &[],", "    }", "}\n", "#[rustfmt::skip]", "pub fn drum(d: Drum) -> &'static [Clip] {", "    match d {"]
    for name, b in book.items():
        if b["kind"] == "drum":
            out.append(f"        Drum::{name} => const {{ &[\n{block(b['clips'])}        ] }},")
    out += ["    }", "}\n"]
    for name, b in book.items():
        if b["kind"] == "notes":
            out.append(f"#[rustfmt::skip]\npub const {name.upper()}: &[(i32, Clip)] = &[")
            out += [f"    ({c['key']}, {clip(c)})," for c in b["clips"]]
            out.append("];\n")
        if b["kind"] == "one":
            out.append(f"pub const {name.upper()}: Clip = {clip(b['clips'][0])};\n")
    out.append("#[rustfmt::skip]\npub const FAIR: &[Loop] = &[")
    loops = [(name, b) for name, b in book.items() if b["kind"] == "loop"]
    for name, b in loops:
        if "place" not in b:
            out += [f"    Loop {{ clip: {clip(c)}, tail: {b['tail']} }}," for c in b["clips"]]
    out.append("];")
    for name, b in loops:
        if "place" in b:
            out.append(f"\n#[rustfmt::skip]\npub const {name.upper()}: Loop = Loop {{ clip: {clip(b['clips'][0])}, tail: {b['tail']} }};")
    return "\n".join(out) + "\n"


def ledger(book, fetched):
    head = ["file", "kind", "author", "page", "download", "licence", "wording on the page", "date", "sha256", "made from it / contains"]
    rows = ["\t".join(head)]
    uses = {}
    for name, b in book.items():
        for u in b["from"]:
            uses.setdefault(u.split("!")[0], {}).setdefault(name, None)
    for key, f in fetched.items():
        made = ", ".join(uses.get(key, {})) or "not used"
        rows.append("\t".join([key, "downloaded", f["author"], f["page"], f["download"], f["licence"], f["words"], f["date"], f["sha256"], made]))
    for name, b in book.items():
        for c in b["clips"]:
            rows.append("\t".join([f"clips/{c['file']}.ogg", "original", "Decented", "-", "-", "CC BY 4.0", "-", b["date"], "-", "; ".join(b["from"]) or "synthesised"]))
    return "\n".join(rows) + "\n"


def credits(book, fetched):
    by = {}
    for b in book.values():
        for u in b["from"]:
            f = fetched[u.split("!")[0]]
            by.setdefault((f["author"], f["page"]), None)
    lines = ["Music and sound: Decented, CC BY 4.0", "Made with these CC0 recordings:"]
    for author, page in sorted(by, key=lambda k: k[0].lower()):
        title = recipes.TITLES[page.rsplit("/", 1)[1]]
        lines.append(f"{title} by {author}")
    return "\n".join(lines) + "\n"


def main():
    import datetime

    CLIPS.mkdir(parents=True, exist_ok=True)
    WORK.mkdir(parents=True, exist_ok=True)
    note = WORK / "book.json"
    book = json.loads(note.read_text()) if note.exists() else {}
    args = sys.argv[1:]
    wanted = [] if args == ["--ledger"] else args or list(recipes.ALL)
    failed = False
    # The machine is shared.
    with ProcessPoolExecutor(4) as pool:
        for name, b in pool.map(make, wanted):
            if isinstance(b, str):
                print("FAILED", name, b)
                failed = True
                continue
            b["date"] = datetime.date.today().isoformat()
            if name in places.ALL:
                b["place"] = places.ALL[name]["place"]
            book[name] = b
    book = {k: book[k] for k in recipes.ALL if k in book}
    note.write_text(json.dumps(book, indent=1))
    keep = {f"{c['file']}.ogg" for b in book.values() for c in b["clips"]}
    if wanted:
        for f in sorted(CLIPS.glob("*.ogg")):
            if f.name not in keep:
                f.unlink()
    fetched = json.loads(FETCHED.read_text())
    (CRATE / "src/clips.rs").write_text(rust(book))
    (CRATE / "assets/SOURCES.tsv").write_text(ledger(book, fetched))
    (CRATE / "assets/credits.txt").write_text(credits(book, fetched))
    size = sum(f.stat().st_size for f in CLIPS.glob("*.ogg"))
    secs = sum(c["frames"] for b in book.values() for c in b["clips"]) / SR
    print(f"{len(keep)} clips, {size / 1e6:.2f} MB, {secs:.0f} s")
    sys.exit(failed)


if __name__ == "__main__":
    main()
