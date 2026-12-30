"""Measure Linux release builds in isolated temporary vaults. Emit JSON lines."""

import argparse
import json
import os
from pathlib import Path
import random
import statistics
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
CONFIG = (ROOT / "fixtures/benchmark/glint.config.yaml").read_text()


def generate(project, size, disabled):
    config = CONFIG.replace(f"  {disabled}: true", f"  {disabled}: false")
    (project / "glint.config.yaml").write_text(config)
    content = project / "content"
    content.mkdir()
    rng = random.Random(42)
    for i in range(size):
        targets = rng.sample(range(1, size), 3)
        links = " ".join(f"[[note-{(i + offset) % size}]]" for offset in targets)
        (content / f"note-{i}.md").write_text(
            f"---\ntitle: Note {i}\npublish: true\ncreated: 2025-01-01\n"
            f"modified: 2025-01-01\n---\nSynthetic content. {links}\n"
        )


def measure(binary, project, mode):
    command = [binary, "build", "--no-og", "--cache-dir", "cache", "-o", "site"]
    env = dict(os.environ, TZ="UTC", GLINT_FIXED_NOW="1797120000000")
    with tempfile.TemporaryFile() as log:
        start = time.perf_counter()
        with subprocess.Popen(command, cwd=project, env=env, stdout=log,
                              stderr=subprocess.STDOUT) as child:
            _, status, usage = os.wait4(child.pid, 0)
            child.returncode = os.waitstatus_to_exitcode(status)
        elapsed = time.perf_counter() - start
        log.seek(0)
        message = log.read().decode()
        if child.returncode or (mode != "cold" and "Build cache hit" not in message):
            raise RuntimeError(f"{mode} build failed or missed cache: {message}")
    output = project / "site"
    page = output / "note-0.html"
    if not page.exists() or ("Edited text." in page.read_text()) != (mode == "edit"):
        raise RuntimeError(f"Missing or stale benchmark page: {message}")
    return dict(seconds=round(elapsed, 4), peak_kib=usage.ru_maxrss,
                bytes=sum(p.stat().st_size for p in output.rglob("*") if p.is_file()))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--sizes", nargs="+", type=int, default=[100, 1000, 10000])
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--compare", action="store_true")
    args = parser.parse_args()
    if min(args.sizes) < 4 or args.runs < 1:
        parser.error("Use at least four notes and one trial")
    binary = args.binary.resolve(strict=True)
    variants = ["all"] + (["backlinks", "search", "graph"] if args.compare else [])
    for size in args.sizes:
        for variant in variants:
            results = {mode: [] for mode in ("cold", "warm", "edit")}
            for _ in range(args.runs):
                with tempfile.TemporaryDirectory() as tmp:
                    project = Path(tmp)
                    generate(project, size, variant)
                    for mode, samples in results.items():
                        if mode == "edit":
                            with (project / "content/note-0.md").open("a") as note:
                                note.write("Edited text.\n")
                        samples.append(measure(binary, project, mode))
            for mode, samples in results.items():
                summary = {}
                for key in samples[0]:
                    values = [sample[key] for sample in samples]
                    summary[key] = [min(values), statistics.median(values), max(values)]
                print(json.dumps(dict(notes=size, disabled=None if variant == "all" else variant,
                                      mode=mode, runs=args.runs, **summary)), flush=True)


if __name__ == "__main__":
    main()
