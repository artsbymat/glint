"""Check modern project inputs against publishing and discovery boundaries."""

from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1]).resolve(strict=True)
with tempfile.TemporaryDirectory() as tmp:
    project = Path(tmp)
    shutil.copytree(Path(__file__).resolve().parents[1] / "fixtures/garden", project,
                    dirs_exist_ok=True)
    for args in (["config", "validate"], ["build", "--cache-dir", "cache"]):
        subprocess.run([binary, *args], cwd=project, check=True)
    site = project / "public"
    assert (site / "favicon.ico").is_file()
    assert (site / "static/images/icon.png").read_bytes() == (project / "assets/images/icon.png").read_bytes()
    assert "Spring" in (site / "guide.html").read_text()
    assert 'data-encrypted="' in (site / "locked.html").read_text()
    assert "QuietGardenProbe" in (site / "quiet.html").read_text()
    assert not (site / "private/hidden.html").exists()
    for file in site.rglob("*"):
        if not file.is_file():
            continue
        data = file.read_bytes().lower()
        for marker in (b"lockedgardenprobe", b"ignoredgardenprobe", b"fixture-only"):
            assert marker not in data, file
        if file != site / "quiet.html":
            assert b"quietgardenprobe" not in data, file
