#!/usr/bin/env python3
"""Compare persistent-cache builds with clean builds in independent workspaces."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import time


ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "fixtures" / "incremental-cache" / "content"


def inventory(root):
    return {
        path.relative_to(root): hashlib.sha256(path.read_bytes()).hexdigest()
        for path in root.rglob("*")
        if path.is_file()
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: Path(path).resolve())
    parser.add_argument("--notes", type=int, default=5)
    parser.add_argument("--edit-only", action="store_true")
    parser.add_argument("--og", action="store_true")
    args = parser.parse_args()
    parent = ROOT / "rust" / ".test-output"
    parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="incremental-cache.", dir=parent) as tmp:
        run = Path(tmp)
        env = dict(os.environ, GLINT_FIXED_NOW="1797120000000", TZ="UTC")

        def git(project, *arguments, date="2025-01-01T00:00:00Z"):
            subprocess.run(
                [
                    "git", "-C", project,
                    "-c", "user.name=Glint fixture",
                    "-c", "user.email=fixture@example.invalid",
                    "-c", "commit.gpgsign=false",
                    "-c", f"core.hooksPath={run / 'no-hooks'}",
                    *arguments,
                ],
                env=dict(env, GIT_AUTHOR_DATE=date, GIT_COMMITTER_DATE=date),
                check=True,
            )

        def build(project, output, cache=None, *, succeeds=True, jobs=None):
            command = [args.binary, "build", "-o", output]
            if jobs is not None:
                command += ["--jobs", str(jobs)]
            if not args.og:
                command += ["--no-og"]
            if cache is not None:
                command += ["--cache-dir", cache]
            start = time.perf_counter()
            result = subprocess.run(
                command, cwd=project, env=env, text=True, capture_output=True
            )
            if (result.returncode == 0) != succeeds:
                raise RuntimeError(result.stdout + result.stderr)
            elapsed = time.perf_counter() - start
            lines = [line for line in result.stdout.splitlines() if line.startswith("Build cache")]
            print(f"{project.name}/{output.name}: {elapsed:.2f}s {'; '.join(lines)}", flush=True)
            return result.stdout

        def same(left, right):
            a, b = inventory(left), inventory(right)
            differing = [path for path in sorted(a.keys() | b.keys()) if a.get(path) != b.get(path)]
            assert not differing, f"{len(differing)} output differences: {differing[:15]}"

        first = run / "first-checkout"
        first.mkdir()
        shutil.copytree(FIXTURE, first / "content")
        shutil.copyfile(ROOT / "fixtures" / "site" / "glint.config.yaml", first / "glint.config.yaml")
        for number in range(args.notes - 5):
            (first / "content" / f"Note-{number:05}.md").write_text(
                "---\ncreated: 2025-01-01\nmodified: 2025-01-01\n"
                "published: 2025-01-01\npublish: true\n---\nIndependent synthetic note.\n"
            )
        git(first, "init", "--quiet")
        git(first, "add", "content", "glint.config.yaml")
        git(first, "commit", "--quiet", "-m", "Synthetic input")
        cache = run / "original-cache"
        cold = build(first, first / "public", cache, jobs=1)
        assert "Build cache miss" in cold

        next_project = run / "second-checkout"
        git(run, "clone", "--quiet", "--no-local", first, next_project)
        start = time.perf_counter()
        restored = run / "restored-cache"
        shutil.copytree(cache, restored)
        size = sum(p.stat().st_size for p in cache.rglob("*") if p.is_file())
        print(f"Local cache copy: {time.perf_counter() - start:.2f}s, {size:,} bytes", flush=True)
        output = next_project / "public"
        clean = next_project / "clean"
        content = next_project / "content"
        (content / "Target.md").write_text(
            (content / "Target.md").read_text().replace("Original target text.", "Updated target text.")
        )
        warm = build(next_project, output, restored, jobs=4)
        assert "Build cache hit" in warm and "Build cache fallback" not in warm
        work = re.search(r"parsed (\d+), transformed (\d+), rendered (\d+)", warm)
        assert work and tuple(map(int, work.groups())) == (1, 3, 3), warm
        build(next_project, clean)
        same(output, clean)

        if args.edit_only:
            return
        source = content / "Source.md"
        source.write_text(source.read_text().replace("[before]", "[after]").replace("[[Target]]", "[[Added]]"))
        (content / "Added.md").write_text(source.read_text().split("A backlink")[0] + "New note.\n")
        (content / "Target.md").rename(content / "Renamed.md")
        (content / "Embed.md").unlink()
        media = content / "sample.svg"
        media.write_text(media.read_text().replace("red", "blue"))
        assert "Build cache hit" in build(next_project, output, restored)
        build(next_project, clean)
        same(output, clean)
        assert not (output / "target.html").exists()
        assert not (output / "embed.html").exists()
        assert not (output / "tags" / "before.html").exists()

        active_file = restored / "current.json"
        active_before_failure = active_file.read_bytes()
        blocked_output = next_project / "blocked"
        blocked_output.write_text("not an output directory")
        build(next_project, blocked_output, restored, succeeds=False)
        assert active_file.read_bytes() == active_before_failure
        same(output, clean)

        active = json.loads((restored / "current.json").read_text())
        slot = restored / ("snapshot-b" if active["slot"] else "snapshot-a")
        (slot / "site" / "sample.svg").write_text("damaged")
        assert "Build cache fallback" in build(next_project, output, restored)
        same(output, clean)

        # An aligned cache can survive changed effective dates without reparsing Markdown.
        media.unlink()
        (content / "Source.md").write_text("---\npublish: true\n---\nFiles change date.\n")
        build(next_project, output, restored)
        filepath = content / "Source.md"
        git(
            next_project, "commit", "--quiet", "--only", "-m", "Update note date",
            "content/Source.md", date="2026-12-14T00:00:00Z",
        )
        env["GLINT_FIXED_NOW"] = "1797206400000"
        dates = build(next_project, output, restored)
        assert "Build cache work: parsed 0," in dates
        build(next_project, clean)
        same(output, clean)

        # Password-protected metadata stays outside the persistent snapshot.
        filepath.write_text("---\npublish: true\npassword: synthetic-cache-marker\n---\nPrivate note.\n![[Renamed]]\n")
        for _ in range(2):
            private = build(next_project, output, restored)
            assert "Build cache hit" in private and "Build cache fallback" not in private
            assert "Build cache work: parsed 1," in private
            assert 'data-encrypted="' in (output / "source.html").read_text()
            for path in restored.rglob("*"):
                if path.is_file():
                    data = path.read_bytes()
                    assert b"synthetic-cache-marker" not in data, path
                    assert b"Private note." not in data, path

        filepath.write_text("---\npublish: true\n---\nPublic again.\n")
        build(next_project, output, restored)
        build(next_project, clean)
        same(output, clean)

        project = run / "local-plugin"
        plugin = project / "plugins" / "banner"
        plugin.mkdir(parents=True)
        (project / "content").mkdir()
        (project / "content/index.md").write_text("Test note.\n")
        (project / "glint.config.yaml").write_text(
            "configuration: {}\nplugins:\n  ./plugins/banner: {title: Project}\n"
        )
        (plugin / "widget.html").write_text("<aside>{{options.title}} {{options.text}}</aside>")
        (plugin / "script.js").write_text("window.banner = pluginOptions.text;")
        output, clean, cache = project / "public", project / "clean", project / "cache"
        for text in ["Original", "Replaced"]:
            (plugin / "plugin.yaml").write_text(
                f"name: banner\noptions: {{title: Default, text: {text}}}\n"
                "widget:\n  template: widget.html\n  layout: {position: left, priority: 7}\n"
                "assets: {scripts: [script.js]}\n"
            )
            build(project, output, cache)
            build(project, clean)
            same(output, clean)
            assert f"Project {text}" in (output / "index.html").read_text()
            scripts = list((output / "static/scripts").glob("plugin-banner-*.js"))
            assert len(scripts) == 1 and text in scripts[0].read_text()
            assert "Build cache hit" in build(project, output, cache)
            same(output, clean)

        project = run / "drawings"
        content = project / "content"
        content.mkdir(parents=True)
        (project / "glint.config.yaml").write_text(
            "configuration:\n  pageTitle: Test\nplugins:\n  obsidian-plugin-excalidraw: true\n"
        )
        for name in ("index", "Other", "Host"):
            (content / f"{name}.md").write_text(f"{name} note.\n")
        drawing = content / "Sketch.excalidraw.md"
        scene = json.dumps({"type": "excalidraw", "elements": [
            {"id": "a", "type": "text", "x": 0, "y": 0, "width": 90, "height": 25,
             "text": "Drawn text", "fontSize": 20, "fontFamily": 5},
        ]})
        output, clean, cache = project / "public", project / "clean", project / "cache"

        def check(transformed):
            log = build(project, output, cache)
            assert f"transformed {transformed}," in log, log
            build(project, clean)
            same(output, clean)

        check(3)
        (content / "Other.md").write_text("Edited note.\n")
        check(1)
        (content / "Host.md").write_text("![[Sketch.excalidraw]]\n")
        drawing.write_text(
            f"---\nexcalidraw-plugin: parsed\n---\n## Drawing\n```json\n{scene}\n```\n"
        )
        check(4)
        assert "Drawn text" in (output / "host.html").read_text()
        drawing.unlink()
        check(3)
        assert "Drawn text" not in (output / "host.html").read_text()


if __name__ == "__main__":
    main()
