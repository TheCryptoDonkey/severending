"""Run the offline warning fixtures in a temporary directory with a local Rust compiler."""

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

sys.dont_write_bytecode = True
from extract import prepare, replace_once


LAB = Path(__file__).resolve().parent
NEGATIVE_CONTROLS = [
    ("early jump", "STARTUP: u32 = 3", "STARTUP: u32 = 2", "uplink_gap_and_healthy_control"),
    (
        "short warning",
        "REACTION_US: u64 = 330_000",
        "REACTION_US: u64 = 300_000",
        "presentation_time_is_local_and_never_inferred_from_tick_counts",
    ),
    (
        "wrong attack",
        "self.key != offer.key",
        "false",
        "receipt_is_immutable_and_cannot_be_backdated",
    ),
    (
        "stale acknowledgement",
        "real && have <= tag && tag <= tick && tick - tag <= 30 && self.frontier.is_none_or(|f| tag > f)",
        "real && tag <= tick",
        "stale_confirmation_never_buys_extension",
    ),
]


def compile_tests(folder):
    binary = folder / ("check.exe" if os.name == "nt" else "check")
    subprocess.run(
        ["rustc", "--edition=2021", "--test", "harness.rs", "-C", "codegen-units=1", "-o", str(binary)],
        cwd=folder,
        check=True,
    )
    return [str(binary), "--test-threads=1"]


def negative_controls(folder):
    window = folder / "window.rs"
    source = window.read_text(encoding="utf-8")
    for label, before, after, test in NEGATIVE_CONTROLS:
        window.write_text(replace_once(source, before, after), encoding="utf-8")
        result = subprocess.run(
            compile_tests(folder) + ["--exact", "cases::" + test],
            cwd=folder,
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
        )
        # An absent test or a failed build must never count as rejection.
        if result.returncode != 101 or "test result: FAILED. 0 passed; 1 failed" not in result.stdout:
            raise SystemExit(f"Unexpected result for {label}\n{result.stdout}")
        print(f"Rejected {label} in {test}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mutations", action="store_true", help="also check four intentionally broken variants")
    options = parser.parse_args()
    os.environ["RUSTUP_AUTO_INSTALL"] = "0"
    if not shutil.which("rustc"):
        parser.error("Install a stable Rust compiler to run the fixtures.")
    if hasattr(os, "sched_getaffinity") and hasattr(os, "sched_setaffinity"):
        os.sched_setaffinity(0, {min(os.sched_getaffinity(0))})
    with TemporaryDirectory(prefix="network-lab-") as work:
        folder = Path(work)
        for source in LAB.glob("*.rs"):
            shutil.copyfile(source, folder / source.name)
        prepare(folder / ".build")
        subprocess.run(compile_tests(folder) + ["--nocapture"], cwd=folder, check=True)
        if options.mutations:
            negative_controls(folder)


if __name__ == "__main__":
    main()
