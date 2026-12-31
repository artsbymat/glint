"""Run from the repository root with a built Glint executable."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1]).resolve()
fixtures = Path("fixtures").resolve()
env = dict(os.environ, GLINT_FIXED_NOW="1797120000000", TZ="UTC")


def run(*args, success=True):
    result = subprocess.run([binary, *args], cwd=work, env=env, capture_output=True, text=True)
    assert (result.returncode == 0) == success, result.stderr
    return result.stdout + result.stderr


def paths(site):
    return {p.relative_to(site) for p in site.rglob("*") if p.is_file()}


with tempfile.TemporaryDirectory() as tmp:
    work = Path(tmp)
    help_text = run("build", "--help")
    assert "--no-og" in help_text and "--cache-dir" in help_text
    run("build", "--invalid-flag", success=False)
    for name in ["site", "canvas-move", "bases", "multilingual"]:
        project = work / name
        shutil.copytree(fixtures / name, project)
        cfg = project / "glint.config.yaml"
        original = cfg.read_text() if cfg.exists() else "configuration: {}\nplugins:\n  canvas-page: true\n"
        for mode in ["absent", "false", "true"]:
            entry = f"  obsidian-plugin-excalidraw: {mode}\n"
            cfg.write_text(original.rstrip() + "\n" + ("" if mode == "absent" else entry))
            out = project / mode
            run("build", "--no-og", "-d", project / "content", "-c", cfg, "-o", out)
            inventory = paths(out)
            assert Path("index.html") in inventory
            if mode == "absent":
                baseline = inventory
                continue
            if mode == "false":
                assert inventory == baseline, (name, inventory ^ baseline)
            routes = lambda files: {p for p in files if p.suffix in (".html", ".xml")}
            assert routes(inventory) == routes(baseline), name
            index = Path("static/contentIndex.json")
            assert json.loads((out / index).read_text()) == json.loads((project / "absent" / index).read_text()), name
            script = next(out.glob("postscript-*.js")).read_text()
            definition = 'customElements.define("glint-drawing"'
            assert definition not in script, name
            modules = list(out.glob("static/scripts/drawing-*.js"))
            assert len(modules) == int(mode == "true"), name
            if modules:
                assert modules[0].read_text().count(definition) == 1, name
            home = (out / "index.html").read_text()
            if name in ("site", "multilingual"):
                assert "graph-container" in home and "search-button" in home, name
            assert run("build", "--help") == help_text
        print(name, len(routes(baseline)), "routes passed")

    project = fixtures / "excalidraw"
    for case in ["formats", "release"]:
        source = project / case
        cfg = source / "glint.config.yaml" if case == "release" else project / "glint.config.yaml"
        out = work / case
        content = source / "content" if case == "release" else source
        log = run("build", "-d", content, "-c", cfg, "-o", out)
        assert all(b"SENTINEL" not in (out / p).read_bytes() for p in paths(out))
        if case == "release":
            assert "Broken.excalidraw.md" in log and not (out / "private.html").exists()
            assert "Public drawing" in (out / "index.html").read_text()
            assert (out / "public.excalidraw-og-image.webp").is_file()
            strict = work / "strict.yaml"
            strict.write_text(cfg.read_text().replace("excalidraw: true", "excalidraw:\n    enabled: true\n    build:\n      strict: true"))
            assert "Broken.excalidraw.md" in run("build", "-d", content, "-c", strict, "-o", work / "strict", success=False)
        else:
            for page in ["legacy.html", "compressed.excalidraw.html"]:
                assert "Legacy" in (out / page).read_text()
        print(case, "passed")
