"""Synthetic PRs and report fixtures for the parity gate."""
import copy
import json
import runpy
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
GATE = runpy.run_path(str(HERE / "check-pr.py"))
CLASSIFY = runpy.run_path(str(HERE / "classify-pr.py"))["classify"]
SYNTHETIC = {
    "only_quartz": [], "only_rust": [],
    "html_differences": {"dom": ["garden/old-note.html"]},
    "index": {"unmatched": [], "different": {}},
    "encrypted_index": [[1, 0], [1, 0]], "feature_counts": {},
    "sitemap.xml": {"only_quartz": [], "only_rust": [], "same_order": True, "same_dates": True},
    "index.xml": {"only_quartz": [], "only_rust": [], "same_order": True},
    "og": {"below": 1, "n": 1},
}


def capture(directory, glint, quartz, report, browser=True):
    directory.mkdir()
    (directory / "glint-revision").write_text(glint)
    (directory / "quartz-revision").write_text(quartz)
    for profile in GATE["PROFILES"]:
        (directory / f"{profile}.json").write_text(json.dumps(report))
        if browser:
            scenarios = [
                {"id": name, "verdict": "pass", "diffs": [],
                 "checks": {side: [{"name": "interaction", "ok": True}] for side in ("js", "rs")}}
                for name in sorted(GATE["SCENARIOS"])
            ]
            (directory / f"{profile}-browser.json").write_text(
                json.dumps({"profile": profile, "scenarios": scenarios})
            )


class PullRequestChecksTest(unittest.TestCase):
    def test_selects_checks_by_path(self):
        for paths in (["docs/content/start/index.md"], ["README.md"], [".github/workflows/docs.yml"]):
            self.assertEqual(CLASSIFY(paths, False),
                             {"rust": False, "parity": False, "promotion": False, "units": []})
        port = CLASSIFY(["rust/paths-rs/src/port.rs"], False)
        self.assertTrue(port["rust"] and port["parity"])
        self.assertEqual(port["units"], ["paths-rs"])
        self.assertTrue(CLASSIFY(["parity/quartz/quartz.env"], True)["promotion"])
        self.assertTrue(CLASSIFY(["fixtures/parity-report/index.md"], False)["parity"])

    def test_preserves_existing_differences_and_scopes_approval(self):
        with tempfile.TemporaryDirectory() as tmp:
            base, head = Path(tmp) / "base", Path(tmp) / "head"
            capture(base, "base", "quartz", SYNTHETIC)
            proposed = copy.deepcopy(SYNTHETIC)
            proposed["html_differences"]["dom"].append("garden/new-note.html")
            capture(head, "merge", "quartz", proposed)
            approval = {"reference": "synthetic review", "reason": "Synthetic exception",
                        "fixture": "garden/new-note.html",
                        "scope": {"direction": "glint-to-baseline", "profile": "default",
                                  "glint_revision": "pr-head", "check_id": "html.dom",
                                  "quartz_reference_revision": "quartz", "quartz_baseline_revision": "quartz"}}
            report = GATE["review"](base, head, False, [approval], "pr-head")
            for profile in GATE["PROFILES"]:
                rows = {row["fixture"]: row for row in report["profiles"][profile]}
                added = rows["garden/new-note.html"]
                self.assertEqual(added["status"], "regression")
                self.assertEqual("approval" in added, profile == "default")
                self.assertEqual(rows["garden/old-note.html"]["status"], "existing")

    def test_promotion_requires_complete_browser_evidence(self):
        with tempfile.TemporaryDirectory() as tmp:
            base, head = Path(tmp) / "base", Path(tmp) / "head"
            capture(base, "base", "old-quartz", SYNTHETIC)
            capture(head, "head", "new-quartz", SYNTHETIC)
            with self.assertRaisesRegex(ValueError, "requires browser"):
                GATE["review"](base, head, False, [], None)
            report = GATE["review"](base, head, True, [], None)
            self.assertEqual(report["profiles"]["default"][0]["status"], "existing")
            browser = head / "docs-browser.json"
            broken = json.loads(browser.read_text())
            broken["scenarios"][0]["checks"]["rs"] = [{"name": "harness run", "ok": False}]
            browser.write_text(json.dumps(broken))
            with self.assertRaisesRegex(ValueError, "did not complete docs/"):
                GATE["review"](base, head, True, [], None)


if __name__ == "__main__":
    unittest.main()
