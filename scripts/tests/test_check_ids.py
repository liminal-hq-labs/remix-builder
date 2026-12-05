#!/usr/bin/env python3
# Tests for scripts/check-ids.py: overlap, duplicate, outside-block, the grandfather list, next-id across branches, migrate and the union merge driver.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

"""Run as `python3 -m unittest discover -s scripts/tests` (standard library only)."""

import importlib.util
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "check-ids.py"
spec = importlib.util.spec_from_file_location("check_ids", SCRIPT)
check_ids = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check_ids)

# The script knows one prefix and no closed series. The tests also need more prefixes and a closed one, so they set them here and
# rebuild the pattern that reads a decision row.
check_ids.PREFIXES = ["WLC", "TST", "AUX", "RMX"]
check_ids.LEGACY_PREFIXES = ["OLD"]
check_ids.DECISION_ROW = check_ids.re.compile(
	r"^\|\s*(" + "|".join(check_ids.PREFIXES + check_ids.LEGACY_PREFIXES) + r")-(\d+)((?:\.\d+)*)\s*\|"
)

BASE_TOML = """
[[grandfather]]
prefix = "OLD"
numbers = [5]

[[block]]
prefix = "WLC"
first = 100
last = 109
owner = "Alpha plan"
status = "reserved"
source = "docs/plans/alpha.md"

[[block]]
prefix = "WLC"
first = 110
last = 119
owner = "Beta plan"
status = "reserved"
source = "docs/plans/beta.md"

[[block]]
prefix = "TST"
first = 100
last = 109
owner = "Gamma plan"
status = "reserved"
source = "docs/plans/gamma.md"
"""

BASE_DECISIONS = """# Decisions

| # | Decision | Choice | Alternatives considered | Why |
|---|---|---|---|---|
| OLD-5 | Legacy | x | y | z |
| WLC-100 | First | x | y | z |
| WLC-100.1 | Sub | x | y | z |
| WLC-110 | Second | x | y | z |
"""


class RegistryCase(unittest.TestCase):
	def make_repo(self, toml=BASE_TOML, decisions=BASE_DECISIONS):
		"""A repository root whose docs/ids is the given old-format toml converted by `migrate`."""
		directory = tempfile.TemporaryDirectory()
		self.addCleanup(directory.cleanup)
		root = Path(directory.name)
		(root / "docs").mkdir()
		old = root.parent / (root.name + "-old.toml")
		old.write_text(toml, encoding="utf-8")
		self.addCleanup(old.unlink)
		check_ids.migrate(root, old)
		(root / "docs" / "decisions.md").write_text(decisions, encoding="utf-8")
		return root

	def problems(self, root):
		errors, _ = check_ids.check(root)
		return errors


class CheckTests(RegistryCase):
	def test_clean_registry_passes(self):
		self.assertEqual(self.problems(self.make_repo()), [])

	def test_overlap_names_both_owners(self):
		toml = BASE_TOML + '\n[[block]]\nprefix = "WLC"\nfirst = 105\nlast = 112\nowner = "Delta plan"\nstatus = "reserved"\nsource = "x"\n'
		errors = self.problems(self.make_repo(toml=toml))
		overlaps = [error for error in errors if error.startswith("OVERLAP")]
		self.assertEqual(len(overlaps), 2)
		self.assertTrue(any("Alpha plan" in error and "Delta plan" in error and "WLC-105 to WLC-109" in error for error in overlaps))
		self.assertTrue(any("Beta plan" in error and "Delta plan" in error for error in overlaps))

	def test_same_numbers_in_different_prefixes_do_not_overlap(self):
		self.assertEqual([error for error in self.problems(self.make_repo()) if error.startswith("OVERLAP")], [])

	def test_known_overlap_is_accepted(self):
		toml = BASE_TOML + '\n[[block]]\nprefix = "WLC"\nfirst = 105\nlast = 105\nowner = "Delta plan"\nstatus = "reserved"\nsource = "x"\n'
		toml += '\n[[known_overlap]]\nprefix = "WLC"\nowners = ["Delta plan", "Alpha plan"]\n'
		self.assertEqual(self.problems(self.make_repo(toml=toml)), [])

	def test_stale_known_overlap_fails(self):
		toml = BASE_TOML + '\n[[known_overlap]]\nprefix = "WLC"\nowners = ["Alpha plan", "Beta plan"]\n'
		errors = self.problems(self.make_repo(toml=toml))
		self.assertTrue(any(error.startswith("BAD") and "no longer overlaps" in error for error in errors))

	def test_duplicate_id_reports_both_lines(self):
		decisions = BASE_DECISIONS + "| WLC-110 | Again | x | y | z |\n"
		errors = self.problems(self.make_repo(decisions=decisions))
		self.assertEqual(len(errors), 1)
		self.assertIn("DUPLICATE  WLC-110", errors[0])
		self.assertIn("line 8", errors[0])
		self.assertIn("line 9", errors[0])

	def test_sub_id_is_not_a_duplicate_of_its_parent(self):
		self.assertEqual(self.problems(self.make_repo()), [])

	def test_known_duplicate_is_accepted_and_goes_stale(self):
		decisions = BASE_DECISIONS + "| WLC-110 | Again | x | y | z |\n"
		toml = BASE_TOML + '\n[[known_duplicate]]\nid = "WLC-110"\n'
		self.assertEqual(self.problems(self.make_repo(toml=toml, decisions=decisions)), [])
		errors = self.problems(self.make_repo(toml=toml))
		self.assertTrue(any("known_duplicate WLC-110 is no longer used twice" in error for error in errors))

	def test_id_outside_every_block_fails(self):
		decisions = BASE_DECISIONS + "| WLC-130 | Stray | x | y | z |\n"
		errors = self.problems(self.make_repo(decisions=decisions))
		self.assertEqual(len(errors), 1)
		self.assertIn("OUTSIDE  WLC-130", errors[0])
		self.assertIn("next-id.sh WLC", errors[0])

	def test_grandfathered_id_is_accepted(self):
		decisions = BASE_DECISIONS + "| WLC-7 | Old | x | y | z |\n| WLC-7.1 | Old sub | x | y | z |\n"
		toml = BASE_TOML + '\n[[grandfather]]\nprefix = "WLC"\nnumbers = [7]\n'
		self.assertEqual(self.problems(self.make_repo(toml=toml, decisions=decisions)), [])

	def test_grandfather_is_per_prefix(self):
		decisions = BASE_DECISIONS + "| TST-7 | Old | x | y | z |\n"
		toml = BASE_TOML + '\n[[grandfather]]\nprefix = "WLC"\nnumbers = [7]\n'
		errors = self.problems(self.make_repo(toml=toml, decisions=decisions))
		self.assertTrue(any("OUTSIDE  TST-7" in error for error in errors))

	def test_grandfathered_legacy_af_id_is_accepted(self):
		self.assertEqual(self.problems(self.make_repo()), [])

	def test_new_af_id_fails(self):
		decisions = BASE_DECISIONS + "| OLD-11 | New | x | y | z |\n"
		errors = self.problems(self.make_repo(decisions=decisions))
		self.assertEqual(len(errors), 1)
		self.assertIn("LEGACY  OLD-11", errors[0])
		self.assertIn("next-id.sh", errors[0])

	def test_new_af_sub_id_of_a_grandfathered_id_is_accepted(self):
		decisions = BASE_DECISIONS + "| OLD-5.1 | Sub | x | y | z |\n"
		self.assertEqual(self.problems(self.make_repo(decisions=decisions)), [])

	def test_an_af_block_is_refused(self):
		toml = BASE_TOML + '\n[[block]]\nprefix = "OLD"\nfirst = 11\nlast = 12\nowner = "x"\nstatus = "reserved"\nsource = "x"\n'
		with self.assertRaises(check_ids.RegistryError):
			self.make_repo(toml=toml)

	def test_malformed_blocks_are_reported(self):
		toml = '[[block]]\nprefix = "NOPE"\nfirst = 9\nlast = 1\nowner = ""\nstatus = "maybe"\nsource = ""\n'
		with self.assertRaises(check_ids.RegistryError) as raised:
			self.make_repo(toml=toml)
		message = str(raised.exception)
		for fragment in ["prefix is not one of", "first is above last", "owner is empty", "status must be one of", "source is empty"]:
			self.assertIn(fragment, message)

	def test_reserved_block_with_rows_is_a_note_not_an_error(self):
		errors, notes = check_ids.check(self.make_repo())
		self.assertEqual(errors, [])
		self.assertTrue(any("Alpha plan" in note and "in use" in note for note in notes))


class NextBlockTests(RegistryCase):
	def test_next_block_follows_the_highest_reserved_id(self):
		root = self.make_repo()
		first, last, _ = check_ids.reserve_next_block(root, "WLC", 10, "Epsilon plan", "docs/plans/epsilon.md")
		self.assertEqual((first, last), (120, 129))
		self.assertEqual(self.problems(root), [])
		self.assertTrue((root / "docs" / "ids" / "WLC-120-129-epsilon-plan.toml").exists())
		self.assertIn("Epsilon plan", check_ids.render_markdown(check_ids.load_registry(root)))

	def test_next_block_follows_a_used_id_above_every_block(self):
		decisions = BASE_DECISIONS + "| WLC-300 | Far | x | y | z |\n"
		toml = BASE_TOML + '\n[[grandfather]]\nprefix = "WLC"\nnumbers = [300]\n'
		root = self.make_repo(toml=toml, decisions=decisions)
		self.assertEqual(check_ids.reserve_next_block(root, "WLC", 1, "Zeta", "x")[:2], (301, 301))

	def test_next_block_for_a_new_prefix_starts_at_one(self):
		root = self.make_repo()
		self.assertEqual(check_ids.reserve_next_block(root, "AUX", 5, "Web plan", "x")[:2], (1, 5))
		self.assertEqual(self.problems(root), [])

	def test_two_reservations_never_overlap(self):
		root = self.make_repo()
		first = check_ids.reserve_next_block(root, "TST", 5, "One", "x")[:2]
		second = check_ids.reserve_next_block(root, "TST", 5, "Two", "x")[:2]
		self.assertEqual(first, (110, 114))
		self.assertEqual(second, (115, 119))
		self.assertEqual(self.problems(root), [])

	def test_owner_with_quotes_survives(self):
		root = self.make_repo()
		check_ids.reserve_next_block(root, "AUX", 2, 'The "quoted" plan', "x")
		registry = check_ids.load_registry(root)
		self.assertIn('The "quoted" plan', [block["owner"] for block in registry["block"]])

	def test_bad_arguments_are_refused(self):
		root = self.make_repo()
		for arguments in [("NOPE", 1, "x"), ("OLD", 1, "x"), ("WLC", 0, "x"), ("WLC", 1, "  ")]:
			with self.assertRaises(check_ids.RegistryError):
				check_ids.reserve_next_block(root, *arguments, "x", scan=False)


class RegistryFolderTests(RegistryCase):
	def test_the_old_file_is_refused(self):
		root = self.make_repo()
		(root / "docs" / "id-ranges.toml").write_text("", encoding="utf-8")
		with self.assertRaises(check_ids.RegistryError) as raised:
			check_ids.load_registry(root)
		self.assertIn("migrate", str(raised.exception))

	def test_a_file_name_that_does_not_match_its_block_fails(self):
		root = self.make_repo()
		source = root / "docs" / "ids" / "WLC-100-109-alpha-plan.toml"
		source.rename(root / "docs" / "ids" / "WLC-1-2-alpha-plan.toml")
		with self.assertRaises(check_ids.RegistryError) as raised:
			check_ids.load_registry(root)
		self.assertIn("does not match", str(raised.exception))

	def test_a_file_with_two_blocks_is_refused(self):
		root = self.make_repo()
		path = root / "docs" / "ids" / "WLC-100-109-alpha-plan.toml"
		path.write_text(path.read_text(encoding="utf-8") + "\n[[block]]\nprefix = \"WLC\"\n", encoding="utf-8")
		with self.assertRaises(check_ids.RegistryError):
			check_ids.load_registry(root)

	def test_print_lists_every_block(self):
		table = check_ids.render_markdown(check_ids.load_registry(self.make_repo()))
		for owner in ["Alpha plan", "Beta plan", "Gamma plan"]:
			self.assertIn(owner, table)
		self.assertIn("| OLD | 5 |", table)


class MigrateTests(RegistryCase):
	def test_the_union_of_the_files_equals_the_old_toml(self):
		import tomllib
		root = self.make_repo()
		old = tomllib.loads(BASE_TOML)
		blocks = [{key: block[key] for key in check_ids.BLOCK_KEYS} for block in check_ids.load_registry(root)["block"]]
		order = lambda items: sorted(sorted(item.items()) for item in items)
		self.assertEqual(order(blocks), order(old["block"]))
		self.assertEqual(check_ids.load_registry(root)["grandfather"], old["grandfather"])

	def test_migrate_is_idempotent_and_adds_only_new_blocks(self):
		root = self.make_repo()
		old = root / "docs" / "id-ranges.toml"
		old.write_text(BASE_TOML + '\n[[block]]\nprefix = "WLC"\nfirst = 120\nlast = 121\nowner = "In flight"\nstatus = "reserved"\nsource = "x"\n', encoding="utf-8")
		(root / "docs" / "id-ranges.md").write_text("old\n", encoding="utf-8")
		written, skipped = check_ids.migrate(root)
		self.assertEqual(written, ["WLC-120-121-in-flight.toml"])
		self.assertEqual(skipped, 3)
		self.assertFalse(old.exists())
		self.assertFalse((root / "docs" / "id-ranges.md").exists())
		self.assertEqual(self.problems(root), [])

	def test_migrate_carries_new_rules(self):
		root = self.make_repo()
		old = root / "docs" / "id-ranges.toml"
		old.write_text(BASE_TOML + '\n[[grandfather]]\nprefix = "WLC"\nnumbers = [7]\n', encoding="utf-8")
		check_ids.migrate(root)
		self.assertEqual(len(check_ids.load_registry(root)["grandfather"]), 2)

	def test_the_repository_files_match_the_names_the_tool_would_write(self):
		for block in check_ids.load_registry(check_ids.repo_root())["block"]:
			self.assertEqual(Path(block["_file"]).name, check_ids.block_filename(block))


def git(root, *args):
	environment = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@t", GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@t", GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_SYSTEM="/dev/null")
	return subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True, text=True, env=environment).stdout


class OtherBranchTests(RegistryCase):
	def make_git_repo(self):
		root = self.make_repo()
		git(root, "init", "-q", "-b", "main")
		git(root, "add", "-A")
		git(root, "commit", "-q", "-m", "base")
		return root

	def test_a_block_on_another_branch_is_counted(self):
		root = self.make_git_repo()
		git(root, "checkout", "-q", "-b", "other")
		check_ids.reserve_next_block(root, "WLC", 5, "Other builder", "x", scan=False)
		git(root, "add", "-A")
		git(root, "commit", "-q", "-m", "other")
		git(root, "checkout", "-q", "main")
		first, last, considered = check_ids.reserve_next_block(root, "WLC", 5, "Mine", "x")
		self.assertEqual((first, last), (125, 129))
		self.assertEqual(list(considered.values()), [["other"]])
		self.assertEqual(self.problems(root), [])

	def test_a_remote_tracking_branch_is_counted_and_a_block_on_the_current_branch_is_not_listed(self):
		root = self.make_git_repo()
		git(root, "checkout", "-q", "-b", "feature")
		check_ids.reserve_next_block(root, "TST", 3, "Remote one", "x", scan=False)
		git(root, "add", "-A")
		git(root, "commit", "-q", "-m", "feature")
		git(root, "update-ref", "refs/remotes/origin/feature", "HEAD")
		git(root, "checkout", "-q", "main")
		git(root, "branch", "-q", "-D", "feature")
		first, last, considered = check_ids.reserve_next_block(root, "TST", 2, "Mine", "x")
		self.assertEqual((first, last), (113, 114))
		self.assertEqual(list(considered.values()), [["origin/feature"]])
		again, _, considered = check_ids.reserve_next_block(root, "AUX", 1, "Unrelated", "x")
		self.assertEqual(considered, {})

	def test_an_unmigrated_old_file_on_a_branch_is_counted(self):
		root = self.make_git_repo()
		git(root, "checkout", "-q", "-b", "stale")
		(root / "docs" / "id-ranges.toml").write_text(BASE_TOML + '\n[[block]]\nprefix = "AUX"\nfirst = 1\nlast = 4\nowner = "Old style"\nstatus = "reserved"\nsource = "x"\n', encoding="utf-8")
		git(root, "add", "-A")
		git(root, "commit", "-q", "-m", "stale")
		git(root, "checkout", "-q", "main")
		self.assertEqual(check_ids.reserve_next_block(root, "AUX", 1, "Mine", "x")[:2], (5, 5))

	def test_no_git_falls_back_to_this_tree(self):
		root = self.make_repo()
		first, last, considered = check_ids.reserve_next_block(root, "WLC", 1, "Mine", "x")
		self.assertEqual((first, last, considered), (120, 120, {}))


class UnionMergeTests(unittest.TestCase):
	"""The `merge=union` attribute on the append-only decisions ledger keeps both sides' appended rows."""

	def test_two_branches_appending_rows_merge_without_markers(self):
		directory = tempfile.TemporaryDirectory()
		self.addCleanup(directory.cleanup)
		root = Path(directory.name)
		git(root, "init", "-q", "-b", "main")
		attributes = (check_ids.repo_root() / ".gitattributes").read_text(encoding="utf-8")
		self.assertIn("docs/decisions.md merge=union", attributes)
		(root / ".gitattributes").write_text("docs/decisions.md merge=union\n", encoding="utf-8")
		(root / "docs").mkdir()
		table = "# Ledger\n\n| # | What |\n|---|---|\n| X-1 | one |\n"
		for name in ["docs/decisions.md"]:
			(root / name).write_text(table, encoding="utf-8")
		git(root, "add", "-A")
		git(root, "commit", "-q", "-m", "base")
		for branch, row in [("a", "| X-2 | two |"), ("b", "| X-3 | three |")]:
			git(root, "checkout", "-q", "-b", branch, "main")
			for name in ["docs/decisions.md"]:
				with open(root / name, "a", encoding="utf-8") as handle:
					handle.write(row + "\n")
			git(root, "commit", "-q", "-am", branch)
		git(root, "checkout", "-q", "a")
		git(root, "merge", "-q", "b", "-m", "merge")
		for name in ["docs/decisions.md"]:
			text = (root / name).read_text(encoding="utf-8")
			self.assertEqual(text.count("| # | What |"), 1, "the header must not be duplicated")
			self.assertEqual(text.count("---|---"), 1)
			for row in ["X-1", "X-2", "X-3"]:
				self.assertEqual(text.count(row), 1)
			self.assertNotIn("<<<<<<<", text)


class RealRegistryTests(unittest.TestCase):
	def test_the_repository_registry_is_clean(self):
		errors, _ = check_ids.check(check_ids.repo_root())
		self.assertEqual(errors, [])


if __name__ == "__main__":
	unittest.main()
