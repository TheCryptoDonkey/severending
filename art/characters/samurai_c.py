"""Samurai C. See samurai.py."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from samurai import make  # noqa: E402

make("samurai_c", "c")
