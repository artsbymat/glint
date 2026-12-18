"""Compatibility entry point for parity/quartz/compare-docs.py."""
import runpy
from pathlib import Path


if __name__ == "__main__":
    root = Path(__file__).resolve().parent.parent
    runpy.run_path(str(root / "parity/quartz/compare-docs.py"), run_name="__main__")
