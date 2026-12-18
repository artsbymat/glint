"""Build and report the three Quartz documentation comparisons."""
import argparse
import json
import re
import runpy
import subprocess
import tempfile
from xml.etree.ElementTree import ParseError
from collections import Counter
from pathlib import Path

QUARTZ = Path(__file__).resolve().parent
ROOT = QUARTZ.parent.parent
SHA = re.compile(r"[0-9a-fA-F]{40}")
PROFILES = ("default", "docs")
DIRECTIONS = ("baseline-to-candidate", "glint-to-baseline", "glint-to-candidate")
STATUSES = ("match", "different", "untested")
HTML_METRICS = (
    "structure", "list_items", "title", "footer", "sidebar", "text",
    "dom", "anchors", "broken", "preview_locks",
)
CHECKS = (
    "file-inventory", *(f"html.{metric}" for metric in HTML_METRICS),
    "content-index", "encrypted-index-summary", "sitemap", "rss",
    "social-preview-threshold", "asset-markers",
)


def read_json(path):
    return json.loads(path.read_text())


def report_path(path):
    return str(path.relative_to(ROOT) if path.is_relative_to(ROOT) else path)


def read_approvals(path):
    approvals = read_json(path)
    if not isinstance(approvals, list):
        raise ValueError("Expected a list of approved differences")
    for entry in approvals:
        if not isinstance(entry, dict) or not isinstance(entry.get("scope"), dict):
            raise ValueError("Each approved difference needs a scope")
        if any(not isinstance(entry.get(key), str) or not entry[key].strip()
               for key in ("reference", "reason")):
            raise ValueError("Each approved difference needs a reference and a reason")
    return approvals


def differences(report, left_label="quartz", right_label="rust"):
    """Map the existing comparison metrics to stable check IDs."""
    html = report["html_differences"]
    index = report["index"]
    og = report["og"]
    return {
        "file-inventory": report[f"only_{left_label}"] or report[f"only_{right_label}"],
        **{f"html.{metric}": html.get(metric, []) for metric in HTML_METRICS},
        "content-index": index["unmatched"] or index["different"],
        "encrypted-index-summary": report["encrypted_index"][0] != report["encrypted_index"][1],
        "sitemap": not (report["sitemap.xml"]["same_order"] and report["sitemap.xml"]["same_dates"]),
        "rss": not report["index.xml"]["same_order"],
        "social-preview-threshold": og["below"] != og["n"],
        "asset-markers": any(left != right for left, right in report["feature_counts"].values()),
    }


def check_results(metrics, reason, approvals, scope):
    results = []
    for check_id in CHECKS:
        row = {"id": check_id}
        if metrics is None:
            row.update(status="untested", reason=reason)
        elif metrics[check_id]:
            row["status"] = "different"
            approval = next((entry for entry in approvals
                             if entry["scope"] == {**scope, "check_id": check_id}), None)
            if approval is not None:
                row["approval"] = approval
        else:
            row["status"] = "match"
        results.append(row)
    return results


def evaluate(output, role, quartz_revision, glint_revision):
    log = output / f"{role}.log"
    with log.open("w") as stream:
        try:
            result = subprocess.run(
                ["bash", str(QUARTZ / "evaluate-quartz.sh"), quartz_revision, glint_revision],
                cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT, check=False,
            )
            exit_code = result.returncode
        except OSError as error:
            print(f"Could not start the evaluator: {error}", file=stream)
            exit_code = 1
    run = logged_path(log, "Candidate run: ")
    return {
        "directory": report_path(run) if run else None,
        "log": report_path(log),
        "exit_code": exit_code,
    }


def logged_path(log, prefix):
    if log.is_file():
        for line in log.read_text(errors="replace").splitlines():
            if line.startswith(prefix):
                return Path(line.removeprefix(prefix))
    return None


def diagnostic(log):
    if log.is_file():
        lines = log.read_text(errors="replace").strip().splitlines()
        if lines:
            detail = lines[-1].replace(f"{ROOT}/", "")[:300]
            return f"{detail} See {report_path(log)}."
    return f"See {report_path(log)}."


def profile_output(evaluation, profile):
    log = ROOT / evaluation["log"]
    exit_code = evaluation["exit_code"]
    if evaluation["directory"] is None:
        return None, f"Evaluator exited {exit_code} before creating a worktree. {diagnostic(log)}"
    run = ROOT / evaluation["directory"]
    profile_log = run / f"{profile}.log"
    directory = logged_path(profile_log, "Comparison directory: ")
    if directory is not None:
        return directory, f"Profile did not finish. Build logs are in {report_path(directory)}. {diagnostic(profile_log)}"
    if profile_log.is_file():
        return None, f"Profile did not start a comparison. {diagnostic(profile_log)}"
    setup_log = run / "setup.log"
    if exit_code and setup_log.is_file():
        return None, f"Evaluator exited {exit_code} during setup. {diagnostic(setup_log)}"
    return None, f"Profile was not started (evaluator exit {exit_code}). {diagnostic(log)}"


def record_comparison(output, profile, direction, revisions, evaluations, approvals):
    baseline, baseline_reason = profile_output(evaluations["baseline"], profile)
    candidate, candidate_reason = profile_output(evaluations["candidate"], profile)
    scope = {
        "direction": direction,
        "profile": profile,
        "glint_revision": revisions["glint"],
        "quartz_reference_revision": revisions["baseline" if direction == "glint-to-baseline" else "candidate"],
        "quartz_baseline_revision": revisions["baseline"],
    }
    comparison_path = None
    metrics = None
    reason = None
    try:
        if direction == "baseline-to-candidate":
            # The existing runner opens rs.log only after the Quartz build succeeds.
            unavailable = [why for directory, why in (
                (baseline, baseline_reason), (candidate, candidate_reason),
            ) if directory is None or not (directory / "rs.log").is_file()]
            if unavailable:
                reason = " ".join(unavailable)
            else:
                compare = runpy.run_path(str(QUARTZ / "compare-docs.py"))
                raw = compare["compare"](
                    compare["inventory"](baseline / "js"),
                    compare["inventory"](candidate / "js"),
                    "baseline", "candidate",
                )
                metrics = differences(raw, "baseline", "candidate")
                comparison_path = output / f"{profile}-upstream.json"
                comparison_path.write_text(json.dumps(raw, indent=2) + "\n")
        else:
            directory, reason = ((baseline, baseline_reason) if direction == "glint-to-baseline"
                                 else (candidate, candidate_reason))
            if directory is not None and (directory / "comparison.json").is_file():
                comparison_path = directory / "comparison.json"
                metrics = differences(read_json(comparison_path))
    except (ImportError, OSError, ValueError, KeyError, TypeError, IndexError, ParseError) as error:
        detail = str(error).replace(f"{ROOT}/", "")
        reason = f"Comparison failed ({type(error).__name__}): {detail}"
        metrics = None
    checks = check_results(metrics, reason, approvals, scope)
    counts = Counter(check["status"] for check in checks)
    return {
        **scope,
        "comparison_report": report_path(comparison_path) if comparison_path else None,
        "counts": {status: counts[status] for status in STATUSES},
        "checks": checks,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("quartz_candidate", help="Full Quartz candidate commit SHA")
    parser.add_argument("glint_revision", nargs="?", default="HEAD")
    args = parser.parse_args()
    if not SHA.fullmatch(args.quartz_candidate):
        parser.error("Quartz candidate must be a full commit SHA")
    glint = subprocess.run(
        ["git", "rev-parse", "--verify", "--end-of-options", f"{args.glint_revision}^{{commit}}"],
        cwd=ROOT, capture_output=True, text=True, check=False,
    )
    if glint.returncode:
        parser.error("Could not resolve the requested Glint revision")
    baseline = next(line.partition("=")[2] for line in (QUARTZ / "quartz.env").read_text().splitlines()
                    if line.startswith("QUARTZ_REVISION="))
    revisions = {"glint": glint.stdout.strip(), "baseline": baseline, "candidate": args.quartz_candidate.lower()}
    try:
        approvals = read_approvals(QUARTZ / "quartz-approved-differences.json")
    except (OSError, ValueError) as error:
        parser.error(f"Could not load approved differences: {error}")
    parent = ROOT / "rust/.parity"
    parent.mkdir(exist_ok=True)
    output = Path(tempfile.mkdtemp(prefix="quartz-report.", dir=parent))
    print(f"Parity report directory: {output}", flush=True)
    evaluations = {}
    for role in ("baseline", "candidate"):
        print(f"Evaluating Quartz {role} {revisions[role]} (Glint {revisions['glint']})", flush=True)
        evaluations[role] = evaluate(output, role, revisions[role], revisions["glint"])
    comparisons = [
        record_comparison(output, profile, direction, revisions, evaluations, approvals)
        for profile in PROFILES
        for direction in DIRECTIONS
    ]
    report = {"schema_version": 1, "revisions": revisions, "evaluations": evaluations, "comparisons": comparisons}
    (output / "parity.json").write_text(json.dumps(report, indent=2) + "\n")
    for comparison in comparisons:
        counts = ", ".join(f"{count} {status}" for status, count in comparison["counts"].items())
        print(f"{comparison['profile']} {comparison['direction']}: {counts}")
        for reason in dict.fromkeys(check["reason"] for check in comparison["checks"] if "reason" in check):
            print(f"  {reason}")
    return int(any(evaluation["exit_code"] for evaluation in evaluations.values())
               or any(comparison["counts"]["untested"] for comparison in comparisons))


if __name__ == "__main__":
    raise SystemExit(main())
