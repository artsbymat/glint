"""Compare the PR's parity evidence with the base branch's evidence."""
import argparse
import json
from pathlib import Path

PROFILES = ("default", "docs")
SCENARIOS = {"spa-navigation", "search-open-close", "darkmode-persistence"}


def read(path):
    return json.loads(path.read_text())


def site_differences(report):
    rows = {}
    for side in ("quartz", "rust"):
        for path in report[f"only_{side}"]:
            rows[("file-inventory", f"{side}:{path}")] = {"only_in": side}
    for metric, fixtures in report["html_differences"].items():
        for fixture in fixtures:
            detail = {"metric": metric}
            if metric == "preview_locks":
                detail["quartz"], detail["glint"] = report["preview_locks"][fixture]
            if metric == "list_items":
                detail["quartz"], detail["glint"] = report["listing_counts"][fixture]
            rows[(f"html.{metric}", fixture)] = detail
    for metric, fixtures in {"unmatched": report["index"]["unmatched"], **report["index"]["different"]}.items():
        for fixture in fixtures:
            rows[(f"content-index.{metric}", fixture)] = {"metric": metric}
    for key, check in (("sitemap.xml", "sitemap"), ("index.xml", "rss")):
        result = report[key]
        for side in ("quartz", "rust"):
            for url in result[f"only_{side}"]:
                rows[(f"{check}.{side}", url)] = {"only_in": side}
        for flag in ("same_order", "same_dates"):
            if flag in result and not result[flag]:
                rows[(f"{check}.{flag}", key)] = result
    left, right = report["encrypted_index"]
    if left != right:
        rows[("encrypted-index-summary", "static/encryptedContentIndex.json")] = {"quartz": left, "glint": right}
    for marker, (left, right) in report["feature_counts"].items():
        if left != right:
            rows[("asset-markers", marker)] = {"quartz": left, "glint": right}
    og = report["og"]
    if "outside" in og:
        for fixture, distance in og["outside"].items():
            rows[("social-preview-threshold", fixture)] = {"distance": distance}
    elif og["below"] != og["n"]:
        rows[("social-preview-threshold", "social previews")] = {
            "outside_threshold": og["n"] - og["below"], "worst_fixture": og["worst"],
        }
    return rows


def browser_differences(report, profile):
    if report["profile"] != profile or {row["id"] for row in report["scenarios"]} != SCENARIOS:
        raise ValueError(f"Incomplete browser smoke report for {profile}")
    rows = {}
    for row in report["scenarios"]:
        scenario = row["id"]
        if (row["verdict"] == "incomplete" or
                any(check["name"] == "harness run" for checks in row["checks"].values() for check in checks) or
                any(not row["checks"][side] for side in ("js", "rs"))):
            raise ValueError(f"Browser smoke did not complete {profile}/{scenario}")
        for side, check_id in (("js", "browser.reference-assertion"), ("rs", "browser.assertion")):
            for check in row["checks"][side]:
                if not check["ok"]:
                    rows[(check_id, f"{scenario}:{check['name']}")] = check
        if row["verdict"] == "difference":
            for diff in row["diffs"]:
                rows[("browser.observation", f"{scenario}:{diff['path']}")] = diff
    return rows


def changes(before, after):
    for check, fixture in sorted(before.keys() | after.keys()):
        key = (check, fixture)
        old, new = before.get(key), after.get(key)
        if new is None:
            status = "resolved"
        elif old is None or new.get("outside_threshold", 0) > old.get("outside_threshold", 0):
            status = "regression"
        else:
            status = "existing"
        yield {"check_id": check, "fixture": fixture, "status": status, "base": old, "head": new}


def revisions(directory):
    return {name: (directory / f"{name}-revision").read_text().strip() for name in ("glint", "quartz")}


def matching_approval(row, profile, baseline, head, approval_revision, approvals):
    scope = {
        "direction": "glint-to-candidate" if head["quartz"] != baseline["quartz"] else "glint-to-baseline",
        "profile": profile,
        "glint_revision": approval_revision,
        "quartz_reference_revision": head["quartz"],
        "quartz_baseline_revision": baseline["quartz"],
        "check_id": row["check_id"],
    }
    return next((entry for entry in approvals if entry["scope"] == scope and
                 entry.get("fixture") == row["fixture"] and entry.get("reference") and entry.get("reason")), None)


def review(base, head, browser, approvals, approval_revision):
    baseline, proposed = revisions(base), revisions(head)
    if baseline["quartz"] != proposed["quartz"] and not browser:
        raise ValueError("A Quartz revision change requires browser smoke evidence")
    profiles = {}
    for profile in PROFILES:
        old = site_differences(read(base / f"{profile}.json"))
        new = site_differences(read(head / f"{profile}.json"))
        if browser:
            old.update(browser_differences(read(base / f"{profile}-browser.json"), profile))
            new.update(browser_differences(read(head / f"{profile}-browser.json"), profile))
        profiles[profile] = list(changes(old, new))
        for row in profiles[profile]:
            if row["status"] == "regression":
                approval = matching_approval(row, profile, baseline, proposed,
                                             approval_revision or proposed["glint"], approvals)
                if approval:
                    row["approval"] = approval
    return {"base": baseline, "head": proposed, "profiles": profiles}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", type=Path)
    parser.add_argument("head", type=Path)
    parser.add_argument("--browser", action="store_true")
    parser.add_argument("--approvals", type=Path)
    parser.add_argument("--approval-revision", help="PR head SHA to match against reviewed approvals")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    report = {}
    try:
        report = review(args.base, args.head, args.browser,
                        read(args.approvals) if args.approvals else [], args.approval_revision)
    except (OSError, ValueError, KeyError, TypeError) as error:
        report["error"] = str(error)
    args.out.write_text(json.dumps(report, indent=2) + "\n")
    if "error" in report:
        print(f"Parity review incomplete: {report['error']}")
        return 1

    print(f"Base Glint {report['base']['glint']} with Quartz {report['base']['quartz']}")
    print(f"Head Glint {report['head']['glint']} with Quartz {report['head']['quartz']}")
    blocked = False
    for profile, rows in report["profiles"].items():
        print(f"\n{profile}: " + ", ".join(f"{sum(row['status'] == status for row in rows)} {status}"
                                          for status in ("existing", "resolved", "regression")))
        for row in rows:
            if row["status"] == "existing" and row["base"] == row["head"]:
                continue
            print(f"- {row['status']} {row['check_id']} {row['fixture']}: {row['base']} -> {row['head']}")
            if row["status"] == "regression":
                if "approval" in row:
                    print(f"  Approved: {row['approval']['reference']}")
                else:
                    blocked = True
    if blocked:
        print("\nResolve the new regressions or obtain explicit approval for each listed fixture.")
    return int(blocked)


if __name__ == "__main__":
    raise SystemExit(main())
