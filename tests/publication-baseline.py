"""Exercise publication boundaries with and without a previous public build."""

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def check(site, private):
    hidden = ["draftprobe", "lockedprobe", "synthetic-passphrase", "omittedprobe", "ignoredprobe", "privatefieldprobe"]
    if private:
        hidden.extend(["removedprobe", "fileprobe", "withdrawnfieldprobe"])
        if (site / "sample.txt").exists():
            raise AssertionError("Withdrawn attachment still accessible")
    elif (site / "sample.txt").read_text() != "fileprobe":
        raise AssertionError("Expected an initially published attachment")
    if not private and "removedprobe" not in (site / "changed.html").read_text():
        raise AssertionError("The initial build must publish the test marker")
    if (site / "draft.html").exists() or (private and (site / "changed.html").exists()):
        raise AssertionError("Unexpected direct access to a restricted page")
    if b'data-encrypted="' not in (site / "locked.html").read_bytes():
        raise AssertionError("Missing encrypted page")
    if "quietprobe" not in (site / "quiet.html").read_text():
        raise AssertionError("Unlisted page must remain directly accessible")
    for path in site.rglob("*"):
        if not path.is_file():
            continue
        data = path.read_bytes().lower()
        for marker in hidden:
            if marker.encode() in data:
                raise AssertionError(f"Restricted content in {path.relative_to(site)}")
        if path.name != "quiet.html" and b"quietprobe" in data:
            raise AssertionError(f"Unlisted content in {path.relative_to(site)}")
    for name in ["static/contentIndex.json", "sitemap.xml", "index.xml"]:
        data = (site / name).read_text()
        if "quiet" in data or "draft" in data or (private and "changed" in data):
            raise AssertionError(f"Restricted page discoverable in {name}")


def compare_templates(binary):
    with tempfile.TemporaryDirectory() as tmp:
        project = Path(tmp)
        env = dict(os.environ, GLINT_FIXED_NOW="1797120000000", TZ="UTC")
        for name, flags in [("compact", []), ("full", ["--full"])]:
            subprocess.run([binary, "create", "--no-interactive", *flags],
                           check=True, cwd=project, env=env)
            (project / "glint.config.yaml").rename(project / f"{name}.yaml")
        shutil.copytree(ROOT / "fixtures/layout-and-spa", project / "content",
                        dirs_exist_ok=True)
        private = project / "content/private"
        private.mkdir()
        (private / "hidden.md").write_text("Private test note")
        for name in ("compact", "full"):
            subprocess.run([binary, "build", "--no-og", "-c", f"{name}.yaml", "-o", name],
                           check=True, cwd=project, env=env)
        left, right = project / "compact", project / "full"
        paths = {p.relative_to(root) for root in (left, right)
                 for p in root.rglob("*") if p.is_file()}
        if not {Path("index.html"), Path("second.html")} <= paths or Path("private/hidden.html") in paths:
            raise AssertionError("Unexpected template publication set")
        for path in paths:
            if (left / path).read_bytes() != (right / path).read_bytes():
                raise AssertionError(f"Template output differs in {path}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--templates", action="store_true",
                        help="Also compare generated compact and full projects")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    if args.templates:
        compare_templates(binary)
    with tempfile.TemporaryDirectory() as tmp:
        project = Path(tmp)
        shutil.copy(ROOT / "fixtures/benchmark/glint.config.yaml", project)
        content = project / "content"
        content.mkdir()

        def write(name, flags=""):
            (content / f"{name}.md").write_text(
                f"---\ntitle: {name}\n{flags}\n---\n{name}probe\n"
            )

        config = project / "glint.config.yaml"
        config.write_text(config.read_text().replace("configuration:", "configuration:\n  ignorePatterns: [private]"))
        (content / "private").mkdir()
        write("private/ignored", "publish: true")
        write("omitted")
        attachment = content / "sample.txt"
        attachment.write_text("fileprobe")
        write("index", "publish: true")
        write("quiet", "publish: true\nunlisted: true")
        write("draft", "publish: true\ndraft: true\ninternal: privatefieldprobe")
        write("locked", "publish: true\npassword: synthetic-passphrase")
        changed = content / "changed.md"
        changed.write_text("---\npublish: true\n---\nremovedprobe [[index]]\n")
        for output, private in [("cached", False), ("cached", True), ("clean", True)]:
            if private and output == "cached":
                attachment.rename(content / "private/sample.txt")
                changed.write_text("---\npublish: false\ninternal: withdrawnfieldprobe\n---\nremovedprobe [[index]]\n")
            command = [binary, "build", "-o", output]
            if output == "cached":
                command.extend(["--cache-dir", "cache"])
            result = subprocess.run(command, cwd=project, check=True, text=True,
                                    stdout=subprocess.PIPE)
            if private and output == "cached" and "Build cache hit" not in result.stdout:
                raise AssertionError(result.stdout)
            check(project / output, private)
            if output == "cached":
                for path in (project / "cache").rglob("*"):
                    if path.is_file():
                        data = path.read_bytes().lower()
                        markers = [b"lockedprobe", b"synthetic-passphrase", b"ignoredprobe",
                                   b"omittedprobe", b"draftprobe", b"privatefieldprobe"]
                        if private:
                            markers.extend([b"removedprobe", b"fileprobe", b"withdrawnfieldprobe"])
                        for marker in markers:
                            if marker in data:
                                raise AssertionError("Restricted content in persistent cache")


if __name__ == "__main__":
    main()
