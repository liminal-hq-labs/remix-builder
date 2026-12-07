# Tests for scripts/ci-gate.py, and a guard that `CI result` needs every other job in ci.yml.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Run: python3 -m unittest discover -s scripts/tests -p 'test_ci_*.py' -v

import importlib.util
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
spec = importlib.util.spec_from_file_location("ci_gate", ROOT / "scripts" / "ci-gate.py")
ci_gate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ci_gate)

WORKFLOW = ROOT / ".github" / "workflows" / "ci.yml"

# Jobs that report without gating. The hosted macOS arm64 runners often drop a job ("job was not acquired by Runner of type hosted"),
# and a cancelled job fails `CI result`, so these run and show on the pull request but are not in its needs (hosted macOS arm64
# capacity). The Intel macOS, Linux and Windows jobs still gate.
NOT_GATING = {
	"clippy-macos-arm64",
	"test-macos-arm64",
	"build-macos-arm64",
	"engine-tests-macos-arm64",
}


class Gate(unittest.TestCase):
	def test_all_success_passes(self):
		self.assertEqual(ci_gate.evaluate({"a": {"result": "success"}, "b": {"result": "success"}}), [])

	def test_a_failed_job_fails(self):
		self.assertEqual(ci_gate.evaluate({"a": {"result": "success"}, "b": {"result": "failure"}}), ["b is failure"])

	def test_a_skipped_job_fails(self):
		self.assertEqual(ci_gate.evaluate({"a": {"result": "skipped"}}), ["a is skipped"])

	def test_a_cancelled_job_fails(self):
		self.assertEqual(ci_gate.evaluate({"a": {"result": "cancelled"}}), ["a is cancelled"])

	def test_no_jobs_fails(self):
		self.assertEqual(ci_gate.evaluate({}), ["no jobs are needed"])


class Workflow(unittest.TestCase):
	def jobs(self):
		text = WORKFLOW.read_text()
		section = text.split("\njobs:\n", 1)[1]
		return re.findall(r"^  ([a-z0-9-]+):\n", section, re.M)

	def test_ci_result_needs_every_gating_job(self):
		text = WORKFLOW.read_text()
		block = text.split("\n  ci-result:\n", 1)[1]
		needed = set(re.findall(r"^      - ([a-z0-9-]+)$", block.split("runs-on:", 1)[0], re.M))
		others = {job for job in self.jobs() if job != "ci-result"} - NOT_GATING
		self.assertEqual(others - needed, set(), "jobs missing from the `ci-result` needs")
		self.assertEqual(needed - others, set(), "`ci-result` needs jobs that do not exist or do not gate")


if __name__ == "__main__":
	unittest.main()
