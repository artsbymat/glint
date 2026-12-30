"""Check that disabling widgets also cleans up a previously enabled build."""

from pathlib import Path
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1]).resolve(strict=True)
with tempfile.TemporaryDirectory() as directory:
    root = Path(directory)
    (root / "content").mkdir()
    (root / "content/index.md").write_text("---\npublish: true\n---\nGarden\n")
    site = root / "public"
    switches = ["comments", "obsidian-flavored-markdown", "encrypted-pages",
                "search", "graph", "backlinks", "obsidian-plugin-excalidraw"]
    for enabled in (True, False):
        plugins = "".join(f"  {key}: {str(enabled).lower()}\n" for key in switches)
        (root / "glint.config.yaml").write_text(
            "configuration:\n  theme: {name: default, fontOrigin: local}\nplugins:\n" + plugins
        )
        subprocess.run([binary, "build", "--no-og", "--cache-dir", "cache"],
                       cwd=root, check=True)
        for path in ("static/giscus/dark.css", "static/giscus/light.css",
                     "static/plugins/obsidian-flavored-markdown/pele/core.js",
                     "static/encryptedContentIndex.json"):
            assert (site / path).exists() == enabled, path
        scripts = b"".join(path.read_bytes() for path in site.rglob("*.js"))
        for marker in (b'customElements.define("glint-tweet"', b'customElements.define("glint-drawing"',
                       b"graph-container", b"search-button"):
            assert (marker in scripts) == enabled, marker
        styles = b"".join(path.read_bytes() for path in site.glob("*.css"))
        for selector in (b".graph-container", b".search-button", b".backlinks > ul"):
            assert (selector in styles) == enabled, selector
        # Explorer still consumes shared page metadata.
        assert (site / "static/pageIndex.json").is_file()
