"""Prepare a small, flat-ground fixture from the current game's Rust sources."""

from pathlib import Path


def between(source, start, end):
    try:
        first = source.index(start)
        last = source.index(end, first)
    except ValueError as error:
        raise ValueError(f"Game source changed. Check extraction from {start!r} to {end!r}") from error
    return source[first:last]


def replace_once(source, before, after):
    if source.count(before) != 1:
        raise ValueError(f"Expected exactly one occurrence of {before!r}")
    return source.replace(before, after)


# The hook is after contact, dodge, shield and knockback checks. All other
# players and attacks continue through the original resolver unchanged.
HOLD = """                if let Some(&key) = self.reserve.iter().find(|r| {
                    r.seat as usize == k && r.piece == id && r.wind == self.wind[i]
                        && r.kind.attack() == attack && r.target == p.target
                        && matches!((r.kind, pshape),
                            (Short::HandGrab, Shape::Hand) | (Short::SleeveTrip, Shape::Sleeve))
                }) {
                    self.holds.push(Held {
                        key, k, id, attack, pshape, kind, trip, knock, tick: self.world.tick,
                    });
                    continue;
                }
"""


def prepare(output):
    crates = Path(__file__).resolve().parents[2] / "crates"
    output.mkdir()

    def read(crate, module):
        return (crates / crate / "src" / f"{module}.rs").read_text(encoding="utf-8")

    def write(name, source):
        (output / f"{name}.inc").write_text(source, encoding="utf-8")

    types = read("sev-sim", "types")
    core = between(types, "pub const TICK_HZ", "/// The way of a charge as it is announced")
    core += between(types, "/// Who landed the last blow", "/// How a run ended.")
    write("types", core.replace(", Serialize, Deserialize", ""))

    wire = read("sev-net", "wire")
    write("wire", between(wire, "/// Movement as sent:", "/// Writes whole numbers of bits."))
    late = read("sev-net", "late")
    write("late", between(late, "use sev_sim::tune::LATE_MOST;", "#[cfg(test)]\nmod tests"))
    write("inputs", read("sev-net", "inputs").replace("//!", "//", 1))

    tune = read("sev-sim", "tune")
    extra = ("HOP_REST", "SLAM_RADIUS", "HIT_PAD", "POINT_BLANK", "THROW_DECAY")
    prefixes = tuple(f"pub const {name}:" for name in extra)
    write(
        "tune",
        between(tune, "// Samurai.", "// Cutting.")
        + between(tune, "pub const TRIP_ARC:", "pub const SWAT:")
        + between(tune, "pub const TRIP: Timing", "pub const GLOVE_PUNCH: Timing")
        + between(tune, "pub const LATE_MOST:", "/// ★ It counts")
        + "\n".join(line for line in tune.splitlines() if line.startswith(prefixes)),
    )

    mind = read("sev-sim", "mind")
    clear = between(mind, "let dodged = match band", "if dodged ||")
    write("clear", "{\n" + clear.replace("self.config.place", "place") + "\ndodged\n}\n")
    write(
        "hit",
        between(mind, "pub fn footprint_hits", "pub(crate) fn walk_speed")
        + between(read("sev-sim", "way"), "/// Seconds in whole ticks.", "/// A run down a line, of whatever kind."),
    )

    # Observe action eligibility after advancing the previous stance. The
    # fixture stops before ground collision and horizontal displacement.
    player = between(read("sev-sim", "samurai"), "/// Full length of a stance", "    let arena = ground.arena;")
    player = replace_once(player, "pub(crate) fn step(s:", "pub(crate) fn step(choice: &mut bool, s:")
    player = replace_once(player, "    // Actions.", "    *choice = matches!(s.stance, Stance::Free);")
    write("sam", player + "\n}\n")

    # Both copies come from the same resolver. Only the experimental copy
    # gets a hook. Retained damage uses the game's own effect code.
    resolve = mind[mind.index("    /// Tests every strike in progress"):].rstrip()
    marker = "                let stress = self.config.scenario == Scenario::Stress;"
    apply = between(resolve, marker, "\n            }\n        }\n    }\n}")
    wind = between(
        mind[mind.index("    fn think_one"):],
        "            Mind::WindUp { attack, t, total } =>",
        "            Mind::Recover { t, total } =>",
    )
    write("reference", "impl Reference {\n" + resolve + "\n")
    write("engine", """
impl ArenaCase {
    pub fn tick_piece(&mut self, i: usize) {
        let ground = self.ground();
        match self.world.pieces[i].mind {
""" + wind + """
            _ => {}
        }
    }
    pub fn apply(&mut self, held: Held, hurt: &mut [bool; MAX_PLAYERS]) {
        let Held { k, id, attack, pshape, kind, trip, knock, .. } = held;
""" + apply + """
    }
""" + replace_once(resolve, marker, HOLD + marker) + "\n")
