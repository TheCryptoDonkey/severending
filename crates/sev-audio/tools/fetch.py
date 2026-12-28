#!/usr/bin/env python3
"""Fetch the recordings into docs/local/sound/raw/ and write the download rows of the ledger.

    python3 -I crates/sev-audio/tools/fetch.py

Every source has its own folder. A page is accepted only if its own licence field
says CC0; the wording found there goes into the ledger. Nothing fetched is ever run.
"""

import datetime
import hashlib
import html
import json
import re
import subprocess
import sys
import urllib.parse
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
RAW = ROOT / "docs/local/sound/raw"
PAGES = ROOT / "docs/local/sound/pages"
FETCHED = ROOT / "docs/local/sound/fetched.json"
AGENT = "Mozilla/5.0"  # a generic name, no contact details

OGA = "https://opengameart.org/content/"
FILES = "https://opengameart.org/sites/default/files/"

# folder: (page, author, [files])
PACKS = {
    "swishes": ("swishes-sound-pack", "artisticdude", ["swishes.zip"]),
    "bamboo": ("swish-bamboo-stick-weapon-swhoshes", "qubodup", ["swoshes.7z"]),
    "swords": (
        "20-sword-sound-effects-attacks-and-clashes",
        "StarNinjas",
        ["sword_-_starninjas_1.zip", "sword_clash_-_starninjas_0.zip"],
    ),
    "zombies": ("zombies-sound-pack", "artisticdude", ["zombies.zip"]),
    "rpgpack": ("rpg-sound-pack", "artisticdude", ["rpg_sound_pack.zip"]),
    "zmoans": ("zombie-moans", "Darsycho", ["darsycho__zombie-moans_0.ogg"]),
    "undead": ("undead-moans", "AntumDeluge", ["undead-moans.zip"]),
    "znoises": ("zombie-noises-and-moans", "ianzazz", ["zombienoises.zip"]),
    "zemo": ("zombie-moans-01-by-emopreben", "EmoPreben", ["zombiemoans_-_wav.zip"]),
    "ooo": ("oooooooooooooo", "Nocturnal_Vanguard", ["oooooooooo.ogg"]),
    "creature1": ("80-cc0-creature-sfx", "rubberduck", ["80-CC0-creature-SFX_0.zip"]),
    "creature2": ("80-cc0-creture-sfx-2", "rubberduck", ["80-CC0-creature-sfx-2.zip"]),
    "sfx100": ("100-cc0-sfx", "rubberduck", ["100-CC0-SFX_0.zip"]),
    "sfx100b": ("100-cc0-sfx-2", "rubberduck", ["sfx_100_v2.zip"]),
    "metalwood": ("100-cc0-metal-and-wood-sfx", "rubberduck", ["100-CC0-wood-metal-SFX.zip"]),
    "breaking": ("75-cc0-breaking-falling-hit-sfx", "rubberduck", ["sfx_breaking_and_falling.zip"]),
    "rpg80": ("80-cc0-rpg-sfx", "rubberduck", ["80-CC0-RPG-SFX_0.zip"]),
    "water40": ("40-cc0-water-splash-slime-sfx", "rubberduck", ["water-splash-slime-sfx.zip"]),
    "kenney": ("50-rpg-sound-effects", "Kenney", ["RPGsounds_Kenney.zip"]),
    "steps": (
        "different-steps-on-wood-stone-leaves-gravel-and-mud",
        "TinyWorlds",
        ["%5Bkdd%5DDifferentSteps_0.zip"],
    ),
    "paper": (
        "various-paper-sound-effects",
        "Luckius",
        [
            "paper_crushed_-_1.mp3",
            "paper_crushed_-_2.mp3",
            "paper_ripped_-_1.mp3",
            "paper_sound_-_1.mp3",
            "paper_sound_-_2.mp3",
            "paper_sound_-_3.mp3",
        ],
    ),
    "fabric": ("fabric-rustling", "Iochi Glaucus", ["rustling.ogg"]),
    "more202": ("202-more-sound-effects", "OwlishMedia", ["MoreSounds.zip"]),
    "thwack": ("thwack-sounds", "AntumDeluge", ["thwack-1.0.zip"]),
    "treefall": ("tree-chop-fall-thud", "kheetor", ["chop-tree-fall.ogg"]),
    "vocal15": ("15-vocal-male-strainhurtpainjump-sounds", "qubodup", ["slightscreams.7z"]),
    "apparel": ("fantasy-weapons-and-apparel-sfx-library", "Vehicle", ["weapons-apparel.zip"]),
    "leaves": ("20-rustles-dry-leaves", "qubodup", ["qubodup-rustle.7z"]),
    "crickets": ("crickets-ambient-noise-loopable", "Wolfgang_", ["crickets_1.mp3"]),
    "park": ("park-ambiences", "Thimras", ["park_ambience_river.wav", "park_ambience_wind.wav"]),
    # Fetched but not used: the uploader curates an archive and does not say who made each recording.
    "nature": (
        "cc0-nature-rain-water-ambiences-11-long-field-recordings-%C2%B7-52-min",
        "yorgen",
        ["australwaves_cc0_ambience_pack.zip"],
    ),
    # The other places and kinds.
    "steamrel": ("steam-release-sounds", "bart", ["steam_hisses.zip"]),
    "snowdry": ("4-dry-snow-steps", "qubodup", ["qubodup-snow_steps_dry_0.7z"]),
    "snowwet": ("9-wet-snow-steps", "qubodup", ["qubodup-wet_snow_steps.7z"]),
    "snowwalk": ("walking-on-snow-sound", "IgnasD", ["SnowWalk.zip"]),
    "ezwa": ("6-short-water-splashes", "ezwa", ["ezwa-water_splash.7z"]),
    "peludo": ("water-splash-and-sand-footsteps", "Peludo", ["drowning_0.wav", "splash1_0.wav", "splash2_0.wav"]),
    "drips": ("dripping-water-loop", "Independent.nu", ["atmosbasement.mp3_.flac"]),
    "waterdrops": ("water-drops", "CeoxBlackj", ["water%20drops.mp3"]),
    "creak": ("tree-creaking", "AntumDeluge", ["tree_creak.flac"]),
}

VCSL_COMMIT = "c1ea7bcc3c7309650ab0da9d15c9cd1fbc4a4c7e"
VCSL_PAGE = "https://github.com/sgossner/VCSL"
VCSL_RAW = f"https://raw.githubusercontent.com/sgossner/VCSL/{VCSL_COMMIT}/"
VCSL_WORDS = "This collection is under a Creative Commons 0 license. Essentially it's Public Domain"
VCSL = [line for line in (Path(__file__).parent / "vcsl.txt").read_text().splitlines() if line.strip()]


# A second CC0 sample library by the same studio, for the bowed string and a big hand drum.
VSCO_COMMIT = "440300901dfe9275fd84e0b7763af1f8443ae62e"
VSCO_PAGE = "https://github.com/sgossner/VSCO-2-CE"
VSCO_RAW = f"https://raw.githubusercontent.com/sgossner/VSCO-2-CE/{VSCO_COMMIT}/"
VSCO = [f"Strings/Solo Violin/Arco Vib/LLVln_ArcoVib_{k}_f.wav" for k in ("G3", "C4", "E4", "A4", "C5", "E5", "A5", "C6")]
VSCO += [f"VSCO 1 Percussion/drums/other/ethnic/giant/hand/EthnicLargeHand_hit_f_{i}.wav" for i in (1, 2, 4)]

# Wikimedia Commons: each file has its own page, and the dedication is checked there.
COMMONS = "https://commons.wikimedia.org/wiki/"
COMMONS_WORDS = "made available under the Creative Commons CC0 1.0 Universal Public Domain Dedication"
# folder: (author, file name on Commons)
WIKI = {
    "gtwhistle": ("Zeroping", "Steam_Whistle_at_Georgia_Tech.ogg"),
    "jacobite": ("IvarT", "The_Jacobite_steam_train_-_2026-09-06.ogg"),
    "garratt": ("SCHolar44", "South_Australian_Railways_Garratt_406_starts_off.ogg"),
    "emu": ("TheFrog001", "Northern_Trains_323239_DMSO_A,_on_the_Crewe_to_Manchester_line,_Jan_2022.ogg"),
}

# Long recordings of which only the start is fetched, in bytes.
START = {"park_ambience_river.wav": 16_000_000, "park_ambience_wind.wav": 16_000_000}


def curl(url, to, start=None):
    part = ["--range", f"0-{start - 1}"] if start else []
    subprocess.run(
        ["curl", "-sSL", "--fail", "-A", AGENT, "--max-filesize", "110M", *part, "-o", str(to), url], check=True
    )


def licence_field(page):
    m = re.search(r"field-name-field-art-licenses.*?(?=<div class=\"field field-name)", page, re.S)
    text = html.unescape(re.sub(r"<[^>]+>", " ", m.group(0))) if m else ""
    return re.sub(r"\s+", " ", text[text.find("License(s)") :]).strip()


def main():
    today = datetime.date.today().isoformat()
    done = json.loads(FETCHED.read_text()) if FETCHED.exists() else {}
    PAGES.mkdir(parents=True, exist_ok=True)

    def take(key, url, folder, name, row):
        if key in done and (folder / name).exists():
            return
        folder.mkdir(parents=True, exist_ok=True)
        start = START.get(name)
        curl(url, folder / name, start)
        if start:
            url += f" (first {start:,} bytes)"
        sha = hashlib.sha256((folder / name).read_bytes()).hexdigest()
        done[key] = {**row, "download": url, "date": today, "sha256": sha, "bytes": (folder / name).stat().st_size}
        FETCHED.write_text(json.dumps(done, indent=1))
        print("fetched", key)

    for pack, (page, author, files) in PACKS.items():
        saved = PAGES / f"source_{pack}.html"
        if not saved.exists():
            curl(OGA + page, saved)
        words = licence_field(saved.read_text(errors="ignore"))
        if words != "License(s): CC0":
            print(f"REFUSED {pack}: licence field reads {words!r}", file=sys.stderr)
            continue
        for f in files:
            name = urllib.parse.unquote(f)
            row = {"author": author, "page": OGA + page, "licence": "CC0 1.0", "words": words}
            take(f"{pack}/{name}", FILES + f, RAW / pack, name, row)

    for name in ("LICENSE", "README.md"):
        if not (PAGES / f"vcsl_{name}").exists():
            curl(VCSL_RAW + name, PAGES / f"vcsl_{name}")
    if VCSL_WORDS not in (PAGES / "vcsl_README.md").read_text():
        sys.exit("the wording of the VCSL licence has changed")
    if "CC0 1.0 Universal" not in (PAGES / "vcsl_LICENSE").read_text():
        sys.exit("the VCSL licence file has changed")
    for path in VCSL:
        name = path.rsplit("/", 1)[1]
        row = {
            "author": "Versilian Studios LLC",
            "page": VCSL_PAGE,
            "licence": "CC0 1.0",
            "words": VCSL_WORDS,
        }
        take(f"vcsl/{name}", VCSL_RAW + urllib.parse.quote(path), RAW / "vcsl", name, row)
    for name in ("LICENSE", "README.md"):
        if not (PAGES / f"vsco_{name}").exists():
            curl(VSCO_RAW + name, PAGES / f"vsco_{name}")
    vsco_words = "CC0 1.0 Universal"
    if vsco_words not in (PAGES / "vsco_LICENSE").read_text():
        sys.exit("the VSCO licence file has changed")
    for path in VSCO:
        name = path.rsplit("/", 1)[1]
        row = {"author": "Versilian Studios LLC", "page": VSCO_PAGE, "licence": "CC0 1.0", "words": "LICENSE file: " + vsco_words}
        take(f"vsco/{name}", VSCO_RAW + urllib.parse.quote(path), RAW / "vsco", name, row)

    for pack, (author, f) in WIKI.items():
        saved = PAGES / f"source_{pack}.html"
        page = COMMONS + "File:" + f
        if not saved.exists():
            curl(page, saved)
        text = re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", " ", saved.read_text(errors="ignore"))))
        if COMMONS_WORDS not in re.sub(r"\s+", " ", text):
            print(f"REFUSED {pack}: no CC0 dedication on its page", file=sys.stderr)
            continue
        row = {"author": author, "page": page, "licence": "CC0 1.0", "words": COMMONS_WORDS}
        take(f"{pack}/{f}", COMMONS + "Special:FilePath/" + f, RAW / pack, f, row)
    print(sum(r["bytes"] for r in done.values()) // 1_000_000, "MB in", len(done), "files")


if __name__ == "__main__":
    main()
