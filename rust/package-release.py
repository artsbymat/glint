"""Measure strip savings and smoke-test the actual standalone release archive."""

import os
import platform
import shutil
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path


def package(directory, archive, binary):
    members = [binary, "LICENSE"]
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
        if sorted(names) != ["LICENSE", binary]:
            raise ValueError(f"Unexpected contents of {archive}: {names}")
        bundle.extractall("extracted")
    for member in names:
        if (Path("extracted") / member).read_bytes() != (source / member).read_bytes():
            raise ValueError(f"Archive changed {member}")
    subprocess.run(
        ["bash", "rust/smoke-release.sh", f"extracted/{binary}", os.environ["GLINT_VERSION"]],
        check=True,
    )


def main():
    print(platform.platform(), platform.machine())
    windows = sys.platform == "win32"
    binary = "glint.exe" if windows else "glint"
    extension = ".zip" if windows else ".tar.gz"
    original = Path("stage")
    stripped = Path("stripped")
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
