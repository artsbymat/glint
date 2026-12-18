"""Exercise parity reporting with synthetic site outputs."""
import json
import runpy
import tempfile
import unittest
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
REPORT = runpy.run_path(str(HERE / "report-quartz.py"))
REVISIONS = {"glint": "1" * 40, "baseline": "2" * 40, "candidate": "3" * 40}
PAGE = "<html><head><title>Fixture</title></head><body><main><article>{}</article></main></body></html>"


def synthetic_site(directory, note):
    (directory / "static").mkdir(parents=True)
    (directory / "index.html").write_text(PAGE.format(note))
    (directory / "static/contentIndex.json").write_text('{"index":{"title":"Fixture"}}')
    (directory / "static/encryptedContentIndex.json").write_text('{"version":1,"entries":[]}')
    (directory / "sitemap.xml").write_text("<urlset><url><loc>/</loc></url></urlset>")
    (directory / "index.xml").write_text("<rss><channel><item><link>/</link></item></channel></rss>")
    Image.new("RGB", (1200, 630)).save(directory / "index-og-image.webp")


class ParityReportTest(unittest.TestCase):
    def test_differences_and_unfinished_profiles(self):
        with tempfile.TemporaryDirectory() as work:
            output = Path(work)
            evaluations = {}
            for role in ("baseline", "candidate"):
                run = output / role
                run.mkdir()
                log = output / f"{role}.log"
                log.write_text("Synthetic evaluator output\n")
                evaluations[role] = {"directory": str(run), "log": str(log), "exit_code": int(role == "candidate")}
                for profile in REPORT["PROFILES"]:
                    if profile == "docs" and role == "candidate":
                        continue
                    build = run / profile
                    note = "Shared fixture" if role == "baseline" else "Updated fixture"
                    synthetic_site(build / "js", note)
                    synthetic_site(build / "rs", "Shared fixture")
                    compare = runpy.run_path(str(HERE / "compare-docs.py"))
                    raw = compare["compare"](compare["inventory"](build / "js"), compare["inventory"](build / "rs"))
                    (build / "comparison.json").write_text(json.dumps(raw))
                    (build / "rs.log").touch()
                    (run / f"{profile}.log").write_text(f"Comparison directory: {build}\n")

            record = REPORT["record_comparison"]
            upstream, baseline, candidate = [record(output, "default", direction, REVISIONS, evaluations, [])
                                             for direction in REPORT["DIRECTIONS"]]
            self.assertEqual(baseline["counts"]["different"], 0)
            for report in (upstream, candidate):
                checks = {check["id"]: check["status"] for check in report["checks"]}
                self.assertEqual(checks["html.text"], "different")
                self.assertEqual(checks["file-inventory"], "match")
            self.assertEqual(json.loads(Path(upstream["comparison_report"]).read_text())["index"]["candidate"], 1)

            for direction in REPORT["DIRECTIONS"]:
                report = record(output, "docs", direction, REVISIONS, evaluations, [])
                if direction == "glint-to-baseline":
                    self.assertEqual(report["counts"]["untested"], 0)
                else:
                    self.assertEqual(report["counts"]["untested"], len(REPORT["CHECKS"]))
                    self.assertIn("candidate.log", report["checks"][0]["reason"])

            (output / "candidate/default/comparison.json").unlink()
            upstream = record(output, "default", "baseline-to-candidate", REVISIONS, evaluations, [])
            candidate = record(output, "default", "glint-to-candidate", REVISIONS, evaluations, [])
            self.assertEqual(upstream["counts"]["untested"], 0)
            self.assertEqual(candidate["counts"]["untested"], len(REPORT["CHECKS"]))
            self.assertIn("default.log", candidate["checks"][0]["reason"])

    def test_approval_preserves_difference_and_requires_exact_scope(self):
        metrics = dict.fromkeys(REPORT["CHECKS"], False)
        metrics["file-inventory"] = True
        scope = {"profile": "default"}
        approval = {"scope": {**scope, "check_id": "file-inventory"}, "reference": "synthetic approval"}
        checks = REPORT["check_results"](metrics, None, [approval], scope)
        self.assertEqual(checks[0]["status"], "different")
        self.assertEqual(checks[0]["approval"], approval)
        checks = REPORT["check_results"](metrics, None, [approval], {"profile": "docs"})
        self.assertNotIn("approval", checks[0])
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "approvals.json"
            path.write_text(json.dumps([approval]))
            with self.assertRaisesRegex(ValueError, "a reference and a reason"):
                REPORT["read_approvals"](path)


if __name__ == "__main__":
    unittest.main()
