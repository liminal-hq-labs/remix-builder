# Tests for scripts/build-v86.sh and build-with-remix.sh against a fake engine: usage parsing, the kit made with the fork commit, a kit with another commit refused, and --notices keeping the licence package.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Run: python3 -m unittest discover -s scripts/tests -p 'test_build_v86.py' -v

import json
import os
import shutil
import subprocess
import tarfile
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent.parent
COMMIT = "7525c2f428d2d0e009a1f59771522c667f47695f"

FAKE_ENGINE = '''
import argparse, io, json, os, sys, tarfile
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("--work")
parser.add_argument("command")
parser.add_argument("--iso")
parser.add_argument("--out")
parser.add_argument("--dir")
parser.add_argument("--kit")
parser.add_argument("--build")
parser.add_argument("--fork-commit")
parser.add_argument("--events")
parser.add_argument("--shots")
parser.add_argument("--extra", action="append")
parser.add_argument("--install-cd", action="store_true")
parser.add_argument("--keep-image", action="store_true")
args = parser.parse_args()
with open(os.environ["FAKE_LOG"], "a") as log:
	log.write(json.dumps([args.command, args.fork_commit]) + "\\n")
if args.command == "kit":
	data = json.dumps({"fork": {"commit": args.fork_commit}}).encode()
	with tarfile.open(args.out, "w") as tar:
		info = tarfile.TarInfo("kit.json")
		info.size = len(data)
		tar.addfile(info, io.BytesIO(data))
elif args.command == "remix-iso":
	out = Path(args.out)
	out.mkdir(parents=True, exist_ok=True)
	for name in ("inventory.json", "REMIX-README.txt", "REMIX-CHANGES.txt", "SOURCE.txt", "CREDITS.txt"):
		(out / name).write_text(name + " " + str(args.fork_commit))
	(out / "LICENSES").mkdir()
	(out / "LICENSES" / "quill-LICENSE-MIT").write_text("mit")
	(out / "remix.iso").write_text("iso")
elif args.command == "remix-image":
	out = Path(args.out)
	(out / "parts").mkdir(parents=True)
	(out / "build-manifest.json").write_text("{}")
'''


class BuildV86(unittest.TestCase):
	def setUp(self):
		self.root = Path(tempfile.mkdtemp())
		self.addCleanup(lambda: shutil.rmtree(self.root, ignore_errors=True))
		engine = self.root / "engine" / "remix_engine"
		engine.mkdir(parents=True)
		(engine / "__init__.py").write_text("")
		(engine / "__main__.py").write_text(FAKE_ENGINE)
		self.remix = self.root / "remix"
		self.remix.mkdir()
		(self.remix / "remix.toml").write_text("")
		self.iso = self.root / "base.iso"
		self.iso.write_bytes(b"disc")
		self.log = self.root / "engine.log"
		self.work = self.root / "work"
		self.out = self.root / "dist"

	def run_script(self, *args, name="build-v86.sh"):
		env = dict(os.environ, REMIX_ENGINE=str(self.root / "engine"), FAKE_LOG=str(self.log))
		return subprocess.run(["bash", str(SCRIPTS / name), *args], capture_output=True, text=True, env=env)

	def base(self, *extra):
		return ["--remix", str(self.remix), "--iso", str(self.iso), "--out", str(self.out), "--work", str(self.work), *extra]

	def calls(self):
		return [json.loads(line) for line in self.log.read_text().splitlines()] if self.log.exists() else []

	def test_the_kit_is_made_with_the_fork_commit(self):
		result = self.run_script(*self.base("--fork-commit", COMMIT))
		self.assertEqual(result.returncode, 0, result.stderr)
		self.assertEqual(self.calls()[0], ["kit", COMMIT])
		kits = list((self.work / "kits").glob("*.tar"))
		self.assertEqual(len(kits), 1)
		with tarfile.open(kits[0]) as tar:
			self.assertEqual(json.load(tar.extractfile("kit.json"))["fork"]["commit"], COMMIT)

	def test_without_the_option_the_kit_has_no_commit(self):
		self.assertEqual(self.run_script(*self.base()).returncode, 0)
		self.assertEqual(self.calls()[0], ["kit", None])

	def test_a_cached_kit_with_another_commit_stops_the_build(self):
		self.assertEqual(self.run_script(*self.base()).returncode, 0)
		shutil.rmtree(self.out)
		result = self.run_script(*self.base("--fork-commit", COMMIT))
		self.assertEqual(result.returncode, 2)
		self.assertIn("records the fork commit 'none'", result.stderr)
		self.assertFalse(self.out.exists())

	def test_a_bad_commit_is_a_usage_error(self):
		for bad in ("xyz", "7525C2F", "abc", "7525c2f4" + "0" * 40):
			result = self.run_script(*self.base("--fork-commit", bad))
			self.assertEqual(result.returncode, 2, bad)
			self.assertIn("--fork-commit needs", result.stderr)
		self.assertEqual(self.calls(), [])

	def test_notices_keeps_the_six_names_and_the_stage_is_still_removed(self):
		notices = self.root / "notices"
		result = self.run_script(*self.base("--fork-commit", COMMIT, "--notices", str(notices)))
		self.assertEqual(result.returncode, 0, result.stderr)
		names = sorted(path.name for path in notices.iterdir())
		self.assertEqual(
			names, ["CREDITS.txt", "LICENSES", "REMIX-CHANGES.txt", "REMIX-README.txt", "SOURCE.txt", "inventory.json"]
		)
		self.assertEqual((notices / "LICENSES" / "quill-LICENSE-MIT").read_text(), "mit")
		self.assertFalse((self.work / "build-v86" / "remix").exists())
		self.assertFalse(any(path.name == "remix.iso" for path in notices.rglob("*")))

	def test_notices_is_refused_inside_a_git_repository(self):
		repo = self.root / "repo"
		repo.mkdir()
		subprocess.run(["git", "init", "-q", str(repo)], check=True)
		result = self.run_script(*self.base("--notices", str(repo / "notices")))
		self.assertEqual(result.returncode, 2)
		self.assertIn("inside the git repository", result.stderr)

	def test_a_failed_build_leaves_no_notices(self):
		notices = self.root / "notices"
		result = self.run_script(*self.base("--notices", str(notices)), "--kit", str(self.root / "missing.tar"))
		self.assertEqual(result.returncode, 2)
		self.assertFalse(notices.exists())

	def test_build_with_remix_passes_the_options_through_and_reads_the_sum_option(self):
		quill = self.root / "quill"
		(quill / "site" / "try-reactos").mkdir(parents=True)
		(quill / "tools").mkdir()
		(quill / "tools" / "check-v86-host-link.sh").write_text("exit 0\n")
		result = self.run_script("--quill", str(quill), "--remix", str(self.remix), "--iso", str(self.iso), "--out", str(self.out),
			"--ghostwriter", str(self.iso), "--ghostwriter-sha256", "nothex", name="build-with-remix.sh")
		self.assertNotEqual(result.returncode, 0)
		# the programs are checked before the sum, so the failure names them; the options themselves are accepted
		self.assertNotIn("unknown argument", result.stderr)
		for option in ("--fork-commit", "--notices"):
			self.assertNotIn("unknown argument", self.run_script("--quill", str(quill), option, "x", name="build-with-remix.sh").stderr)


if __name__ == "__main__":
	unittest.main()
