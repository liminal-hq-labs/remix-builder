# Tests for scripts/check-no-drive.sh: a binary with a drive string fails, a clean one passes, and the control inverts it.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Run: python3 -m unittest discover -s scripts/tests -p 'test_check_no_drive.py' -v

import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "check-no-drive.sh"


def run(*args):
	return subprocess.run(["bash", str(SCRIPT), *args], capture_output=True, text=True)


class NoDrive(unittest.TestCase):
	def binary(self, content: bytes) -> str:
		folder = tempfile.mkdtemp()
		self.addCleanup(lambda: __import__("shutil").rmtree(folder, ignore_errors=True))
		path = Path(folder) / "app"
		path.write_bytes(content)
		return str(path)

	def test_a_clean_binary_passes(self):
		result = run(self.binary(b"\x7fELF plain binary bytes"))
		self.assertEqual(result.returncode, 0, result.stderr)

	def test_each_drive_string_fails_a_release_check(self):
		for marker in (b"lintel-drive: listening on", b"LINTEL_DRIVE", b"model.summary"):
			result = run(self.binary(b"\x00\x01" + marker + b"\x00"))
			self.assertEqual(result.returncode, 1, marker)
			self.assertIn("holds the drive interface", result.stderr)

	def test_the_control_needs_a_string_and_a_clean_binary_fails_it(self):
		self.assertEqual(run("--control", self.binary(b"\x00LINTEL_DRIVE\x00")).returncode, 0)
		clean = run("--control", self.binary(b"nothing here"))
		self.assertEqual(clean.returncode, 1)
		self.assertIn("proves nothing", clean.stderr)

	def test_a_missing_file_is_a_usage_error(self):
		self.assertEqual(run("/nonexistent/binary").returncode, 2)


if __name__ == "__main__":
	unittest.main()
