"""Measure strip savings and smoke-test the actual standalone release archive."""

import os
import platform
import shutil
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path


def bash():
    """Locate Git Bash on Windows without falling back to the WSL launcher.

    CreateProcess searches System32 before PATH, so a bare "bash" can resolve to
    C:\\Windows\\System32\\bash.exe, which is not a POSIX shell on its own.
    """
    if sys.platform != "win32":
        return "bash"
    system32 = Path(os.environ.get("SystemRoot", r"C:\Windows")) / "System32"
    candidates = []
    found = shutil.which("bash")
    if found:
        candidates.append(Path(found))
    for root in (os.environ.get("ProgramFiles"), os.environ.get("ProgramW6432")):
        if root:
            candidates.append(Path(root) / "Git" / "bin" / "bash.exe")
    for candidate in candidates:
        if candidate.is_file() and candidate.parent != system32:
            return str(candidate)
    raise SystemExit(
        "Git Bash was not found; tried:\n  " + "\n  ".join(str(c) for c in candidates)
    )


def annotate(title, text):
    """Surface captured output as a workflow annotation when the job runs in CI."""
    if not os.environ.get("GITHUB_ACTIONS"):
        return
    body = text[-8000:]
    for start in range(0, len(body), 900):
        chunk = body[start : start + 900]
        chunk = chunk.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
        print(f"::error title={title}::{chunk}", flush=True)


def package(directory, archive, binary):
    members = [binary, "LICENSE", "THIRD-PARTY-LICENSES.txt"]
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as output:
            for member in members:
                output.write(directory / member, member)
    else:
        subprocess.run(["tar", "-czf", archive, "-C", directory, *members], check=True)
    return archive.stat().st_size


def verify(archive, source, binary):
    opener = zipfile.ZipFile if archive.suffix == ".zip" else tarfile.open
    with opener(archive) as bundle:
        names = bundle.namelist() if isinstance(bundle, zipfile.ZipFile) else bundle.getnames()
        if sorted(names) != sorted(["LICENSE", "THIRD-PARTY-LICENSES.txt", binary]):
            raise ValueError(f"Unexpected contents of {archive}: {names}")
        bundle.extractall("extracted")
    for member in names:
        if (Path("extracted") / member).read_bytes() != (source / member).read_bytes():
            raise ValueError(f"Archive changed {member}")
    command = [
        bash(),
        "rust/smoke-release.sh",
        f"extracted/{binary}",
        os.environ["GLINT_VERSION"],
    ]
    result = subprocess.run(command, text=True, errors="replace", capture_output=True)
    sys.stdout.write(result.stdout)
    sys.stderr.write(result.stderr)
    if result.returncode != 0:
        annotate("smoke-release failed", f"$ {' '.join(command)}\n{result.stdout}{result.stderr}")
        raise SystemExit(f"smoke-release.sh failed with exit status {result.returncode}")


def main():
    print(platform.platform(), platform.machine())
    windows = sys.platform == "win32"
    binary = "glint.exe" if windows else "glint"
    extension = ".zip" if windows else ".tar.gz"
    original = Path("stage")
    stripped = Path("stripped")
    notices = sorted(Path("rust/app/baseline/licenses").glob("*"))
    notices += [
        *sorted(Path("rust/app/src/units/fonts").glob("*-OFL.txt")),
        Path("rust/app/src/units/og_fonts/SchibstedGrotesk-OFL.txt"),
        Path("rust/app/src/units/og_fonts/SourceSansPro-OFL.md"),
        Path("rust/app/baseline/components/FlexSearch-LICENSE"),
        *sorted(Path("rust/app/shiki").glob("*LICENSE")),
        Path("rust/paths-rs/github-slugger-LICENSE"),
    ]
    (original / "THIRD-PARTY-LICENSES.txt").write_text(
        "\n\n".join(f"{file.name}\n\n{file.read_text(encoding='utf-8')}" for file in notices),
        encoding="utf-8",
    )
    shutil.copytree(original, stripped)
    before = Path("original" + extension)
    after = Path("candidate" + extension)
    original_size = (original / binary).stat().st_size
    original_archive = package(original, before, binary)
    print(f"Original executable {original_size} bytes, archive {original_archive} bytes", flush=True)

    exe = stripped / binary
    if sys.platform == "darwin":
        subprocess.run(["strip", "-S", "-x", exe], check=True)
        subprocess.run(["codesign", "--force", "--sign", "-", exe], check=True)
        subprocess.run(["codesign", "--verify", exe], check=True)
    else:
        subprocess.run([os.environ.get("STRIP_TOOL", "strip"), "--strip-all", exe], check=True)
    stripped_size = exe.stat().st_size
    stripped_archive = package(stripped, after, binary)
    # MSVC may already have separated all symbols from the image.
    smaller = stripped_size < original_size and stripped_archive < original_archive
    selected, source = (after, stripped) if smaller else (before, original)
    archive = Path("dist") / (os.environ["ARCHIVE_STEM"] + extension)
    selected.replace(archive)
    choice = "stripped" if smaller else "original"
    report = [
        f"### {os.environ['TARGET']} ({choice} selected)",
        "",
        "| Bytes | Original | Stripped | Reduction |",
        "|---|---:|---:|---:|",
    ]
    for name, old, new in (
        ("Executable", original_size, stripped_size),
        ("Archive", original_archive, stripped_archive),
    ):
        report.append(f"| {name} | {old} | {new} | {1 - new / old:.2%} |")
    print(*report, sep="\n", flush=True)
    if "GITHUB_STEP_SUMMARY" in os.environ:
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as out:
            print(*report, sep="\n", file=out)
    verify(archive, source, binary)


if __name__ == "__main__":
    main()
