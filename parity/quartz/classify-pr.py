"""Select Glint and Quartz checks for a pull request."""
import argparse
import json
import re
import subprocess

WORKFLOW = ".github/workflows/pr-checks.yml"
PIN = "parity/quartz/quartz.env"


def classify(paths, pin_changed):
    units = sorted({
        path.split("/")[1] for path in paths
        if re.match(r"rust/[^/]+-rs/", path) and not path.endswith(".md")
    })
    rust = bool(units) or any(
        path == WORKFLOW or (path.startswith("rust/app/") and not path.endswith(".md"))
        for path in paths
    )
    parity = pin_changed or rust or any(path.startswith("fixtures/") for path in paths) or any(
        not path.endswith(".md") and (
            path.startswith(("parity/quartz/", "rust/prepare-", "rust/oracle/", "rust/reference"))
            or path in ("package.json", "package-lock.json", "rust/setup-quartz.sh", "rust/quartz.env")
            or path.startswith(("rust/browser-interaction", "rust/visual-regression", "rust/compare-docs"))
        )
        for path in paths
    )
    return {"rust": rust or parity, "parity": parity, "promotion": pin_changed, "units": units}


def git(*args):
    return subprocess.check_output(["git", *args])


def pin(revision):
    for path in (PIN, "rust/quartz.env"):
        result = subprocess.run(["git", "show", f"{revision}:{path}"], capture_output=True, text=True)
        if result.returncode == 0:
            values = dict(line.split("=", 1) for line in result.stdout.splitlines()
                          if line.startswith(("QUARTZ_REVISION=", "QUARTZ_VERSION=")))
            if values.keys() == {"QUARTZ_REVISION", "QUARTZ_VERSION"}:
                return values
    raise ValueError(f"Could not read the Quartz pin at {revision}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base")
    parser.add_argument("head")
    parser.add_argument("--github-output", action="store_true")
    args = parser.parse_args()
    base, head = (git("rev-parse", "--verify", "--end-of-options", f"{ref}^{{commit}}").decode().strip()
                  for ref in (args.base, args.head))
    paths = git("diff", "--no-renames", "--name-only", "-z", base, head).decode().split("\0")
    result = classify(paths, pin(base) != pin(head))
    if args.github_output:
        for key, value in result.items():
            print(f"{key}={json.dumps(value, separators=(',', ':'))}")
    else:
        print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
