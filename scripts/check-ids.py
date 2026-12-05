#!/usr/bin/env python3
# Checks the decision-id range registry (docs/ids/*.toml) against docs/decisions.md and reserves new blocks.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

"""Decision-id range registry.

    python3 scripts/check-ids.py                  check (what CI runs)
    python3 scripts/check-ids.py --print          print the table of every block (CI puts it in the job summary)
    python3 scripts/check-ids.py --write PATH     write that table to PATH (it is not committed)
    python3 scripts/check-ids.py next PREFIX COUNT OWNER [--source PATH]
                                                  reserve the next free block (scripts/next-id.sh wraps this)
    python3 scripts/check-ids.py migrate [--old PATH]
                                                  turn the blocks of an old docs/id-ranges.toml into docs/ids files

The registry is the folder docs/ids: one file per reserved range of ids, named `PREFIX-first-last-owner.toml`, with the keys
prefix, first, last, owner, status and source. A new reservation is a new file, so two branches never edit the same lines.
The rare rules (grandfathered ids, accepted clashes) live in docs/ids/_rules.toml.

`next` also reads the blocks on every other local and remote-tracking branch (no fetch), so two builders working at once do
not pick the same numbers. Fetch first to see branches that are not on this machine yet.

The check fails when

  OVERLAP    two blocks of one prefix share an id (the message names both owners), unless the pair is a `known_overlap`
  DUPLICATE  a decision id is a first-column row of docs/decisions.md twice, unless it is a `known_duplicate`
  OUTSIDE    a decision id sits in no block and is not in the `grandfather` list
  LEGACY     a new id in a closed series (this project has none)
  BAD        a registry file is malformed (unknown prefix or status, first above last, a name that does not match its
             block, a known entry that no longer applies) or the old docs/id-ranges.toml is still there

Standard library only (Python 3.11 or later, for tomllib).
"""

import argparse
import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path

# The prefixes that take blocks. A prefix in LEGACY_PREFIXES would be a closed series whose grandfathered ids stand; this project has none.
PREFIXES = ["RMX"]
LEGACY_PREFIXES = []
STATUSES = ["reserved", "in use", "retired"]

DECISION_ROW = re.compile(r"^\|\s*(" + "|".join(PREFIXES + LEGACY_PREFIXES) + r")-(\d+)((?:\.\d+)*)\s*\|")

MD_HEADER = """\
# Decision id ranges

Every block of decision ids that a plan or a package has reserved, per prefix. The source of truth is the folder `docs/ids`, one file per block; this table is printed by `python3 scripts/check-ids.py --print` and is not committed.

Reserve a block before writing a plan with `scripts/next-id.sh PREFIX COUNT OWNER`. Packages take ids from inside their owner's block.

Status: **reserved** (no rows in `decisions.md` yet), **in use** (some rows are written) or **retired** (the owner is finished and the spare ids stay unused).
"""

IDS_DIR = Path("docs") / "ids"
OLD_TOML = Path("docs") / "id-ranges.toml"
RULES_FILE = "_rules.toml"
BLOCK_KEYS = ["prefix", "first", "last", "owner", "status", "source"]
RULE_TABLES = ["grandfather", "known_overlap", "known_duplicate", "open_pr"]
HOUSE_HEADER = """\
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
"""


class RegistryError(Exception):
	"""A problem in the registry or its inputs."""


def repo_root():
	return Path(__file__).resolve().parent.parent


def check_block(block, label):
	"""Return the problems in one block's fields."""
	problems = []
	if block.get("prefix") not in PREFIXES:
		problems.append(f"BAD  {label}: prefix is not one of {', '.join(PREFIXES)}")
	if not (isinstance(block.get("first"), int) and isinstance(block.get("last"), int)):
		problems.append(f"BAD  {label}: first and last must be integers")
	elif block["first"] > block["last"]:
		problems.append(f"BAD  {label}: first is above last")
	if not str(block.get("owner", "")).strip():
		problems.append(f"BAD  {label}: owner is empty")
	if block.get("status") not in STATUSES:
		problems.append(f"BAD  {label}: status must be one of {', '.join(STATUSES)}")
	if not str(block.get("source", "")).strip():
		problems.append(f"BAD  {label}: source is empty")
	return problems


def check_rules(data, label):
	problems = []
	for index, entry in enumerate(data.get("grandfather", []), 1):
		if entry.get("prefix") not in PREFIXES + LEGACY_PREFIXES:
			problems.append(f"BAD  {label} grandfather {index}: prefix is not one of {', '.join(PREFIXES + LEGACY_PREFIXES)}")
	return problems


def slug(text):
	return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")[:40].strip("-") or "owner"


def block_filename(block):
	"""The file name for a block: PREFIX-first-last-owner.toml."""
	return f"{block['prefix']}-{block['first']}-{block['last']}-{slug(str(block['owner']))}.toml"


def block_text(block):
	"""The text of a block's file."""
	span = f"{block['prefix']}-{block['first']}" if block["first"] == block["last"] else f"{block['prefix']}-{block['first']} to {block['prefix']}-{block['last']}"
	lines = [f"# Decision-id block {span}. Change the status here (reserved, in use, retired); do not edit by hand otherwise.", HOUSE_HEADER]
	for key in BLOCK_KEYS:
		value = block[key]
		lines.append(f"{key} = {json.dumps(value, ensure_ascii=False)}")
	return "\n".join(lines) + "\n"


def parse_block_file(text, label):
	"""Parse one block file's text into a block dict, checking its shape."""
	try:
		data = tomllib.loads(text)
	except tomllib.TOMLDecodeError as error:
		raise RegistryError(f"BAD  {label}: {error}")
	extra = sorted(set(data) - set(BLOCK_KEYS))
	problems = []
	if extra:
		problems.append(f"BAD  {label}: unexpected keys {', '.join(extra)} (one block per file; rules go in {RULES_FILE})")
	problems += check_block(data, label)
	if problems:
		raise RegistryError("\n".join(problems))
	return data


def load_registry(root):
	"""Read docs/ids/*.toml and return {"block": [...], plus the rule tables}, checking each file's shape."""
	root = Path(root)
	if (root / OLD_TOML).exists():
		raise RegistryError(
			f"BAD  {OLD_TOML} still exists: the registry is now one file per block in {IDS_DIR}; "
			"run `python3 scripts/check-ids.py migrate` and delete the old file"
		)
	ids_dir = root / IDS_DIR
	if not ids_dir.is_dir():
		raise RegistryError(f"BAD  {IDS_DIR} is missing")
	blocks = []
	registry = {name: [] for name in RULE_TABLES}
	problems = []
	for path in sorted(ids_dir.glob("*.toml")):
		label = f"{IDS_DIR.as_posix()}/{path.name}"
		try:
			text = path.read_text(encoding="utf-8")
			if path.name == RULES_FILE:
				data = tomllib.loads(text)
				problems += check_rules(data, label)
				unknown = sorted(set(data) - set(RULE_TABLES))
				if unknown:
					problems.append(f"BAD  {label}: unknown tables {', '.join(unknown)}")
				for name in RULE_TABLES:
					registry[name] += data.get(name, [])
				continue
			block = parse_block_file(text, label)
		except (OSError, tomllib.TOMLDecodeError) as error:
			problems.append(f"BAD  {label}: {error}")
			continue
		except RegistryError as error:
			problems.append(str(error))
			continue
		if path.name != block_filename(block) and not path.name.startswith(f"{block['prefix']}-{block['first']}-{block['last']}-"):
			problems.append(f"BAD  {label}: the name does not match the block; it should start with {block['prefix']}-{block['first']}-{block['last']}-")
		block["_file"] = label
		blocks.append(block)
	if problems:
		raise RegistryError("\n".join(problems))
	registry["block"] = blocks
	return registry


def block_key(block):
	return (block["prefix"], block["first"], block["last"], block["owner"])


def read_old_toml(path):
	try:
		data = tomllib.loads(Path(path).read_text(encoding="utf-8"))
	except (OSError, tomllib.TOMLDecodeError) as error:
		raise RegistryError(f"BAD  {path}: {error}")
	problems = []
	for index, block in enumerate(data.get("block", []), 1):
		problems += check_block(block, f"block {index} ({block.get('prefix')}-{block.get('first')} to {block.get('last')})")
	problems += check_rules(data, str(path))
	if problems:
		raise RegistryError("\n".join(problems))
	return data


def rules_text(registry):
	lines = [
		"# Decision-id rules: ids that are accepted as they stand, and clashes recorded as found.",
		"#",
		"# `grandfather` lists ids in `docs/decisions.md` outside every block when the registry began (the flat series from before",
		"# area prefixes); they are never renumbered. `known_overlap` and `known_duplicate` accept exactly the clash they name and",
		"# fail if it stops applying. Blocks are not here: each is its own file in this folder.",
		HOUSE_HEADER,
	]
	for name in RULE_TABLES:
		for entry in registry.get(name, []):
			lines.append(f"[[{name}]]")
			for key, value in entry.items():
				lines.append(f"{key} = {json.dumps(value, ensure_ascii=False)}")
			lines.append("")
	return "\n".join(lines).rstrip("\n") + "\n"


def migrate(root, old_path=None, remove_old=True):
	"""Turn the blocks and rules of an old docs/id-ranges.toml into docs/ids files, skipping blocks already there.

	Returns (written file names, skipped count). Safe to repeat. The old file (and the generated docs/id-ranges.md) are removed
	when `old_path` is the default location."""
	root = Path(root)
	default_old = root / OLD_TOML
	old_path = Path(old_path) if old_path else default_old
	old = read_old_toml(old_path)
	ids_dir = root / IDS_DIR
	ids_dir.mkdir(parents=True, exist_ok=True)
	existing = []
	for path in sorted(ids_dir.glob("*.toml")):
		if path.name != RULES_FILE:
			existing.append(block_key(parse_block_file(path.read_text(encoding="utf-8"), path.name)))
	written = []
	skipped = 0
	for block in old.get("block", []):
		if block_key(block) in existing:
			skipped += 1
			continue
		target = ids_dir / block_filename(block)
		if target.exists():
			raise RegistryError(f"BAD  {target} already exists with a different block; rename the owner or resolve by hand")
		target.write_text(block_text({key: block[key] for key in BLOCK_KEYS}), encoding="utf-8")
		existing.append(block_key(block))
		written.append(target.name)
	rules_path = ids_dir / RULES_FILE
	current = tomllib.loads(rules_path.read_text(encoding="utf-8")) if rules_path.exists() else {}
	merged = {name: list(current.get(name, [])) for name in RULE_TABLES}
	changed = not rules_path.exists()
	for name in RULE_TABLES:
		for entry in old.get(name, []):
			if entry not in merged[name]:
				merged[name].append(entry)
				changed = True
	if changed and any(merged.values()):
		rules_path.write_text(rules_text(merged), encoding="utf-8")
		written.append(RULES_FILE)
	if remove_old and old_path == default_old:
		default_old.unlink()
		generated = root / "docs" / "id-ranges.md"
		if generated.exists():
			generated.unlink()
	return written, skipped


def git_lines(root, *args):
	"""Run git in `root` and return its stdout lines, or None when git or the repository is not there."""
	try:
		done = subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True, check=False)
	except OSError:
		return None
	if done.returncode != 0:
		return None
	return done.stdout.splitlines()


def blocks_on_other_branches(root):
	"""Blocks found in docs/ids (and an unmigrated docs/id-ranges.toml) on every local and remote-tracking branch.

	Returns ({block key: block}, {block key: [branch names]}, number of branches read). Reads the object database only: no fetch."""
	refs = git_lines(root, "for-each-ref", "--format=%(refname)", "refs/heads", "refs/remotes")
	if refs is None:
		return {}, {}, 0
	found, where = {}, {}
	by_blob = {}
	read = 0
	for ref in refs:
		if ref.endswith("/HEAD"):
			continue
		listing = git_lines(root, "ls-tree", "-r", ref, "--", IDS_DIR.as_posix(), OLD_TOML.as_posix())
		if listing is None:
			continue
		read += 1
		name = ref.split("/", 2)[2] if ref.startswith("refs/remotes/") else ref[len("refs/heads/"):]
		for line in listing:
			meta, _, path = line.partition("\t")
			blob = meta.split()[2]
			if blob not in by_blob:
				text = git_lines(root, "cat-file", "blob", blob)
				by_blob[blob] = []
				if text is not None:
					try:
						data = tomllib.loads("\n".join(text))
						if path == OLD_TOML.as_posix():
							candidates = data.get("block", [])
						elif path.endswith("/" + RULES_FILE):
							candidates = []
						else:
							candidates = [data]
						by_blob[blob] = [b for b in candidates if not check_block(b, path)]
					except tomllib.TOMLDecodeError:
						pass
			for block in by_blob[blob]:
				key = block_key(block)
				found[key] = block
				if name not in where.setdefault(key, []):
					where[key].append(name)
	return found, where, read


def read_decision_rows(decisions_path):
	"""Return [(prefix, number, full_id, line_number)] for every decision row in the table's first column."""
	rows = []
	with open(decisions_path, encoding="utf-8") as handle:
		for line_number, line in enumerate(handle, 1):
			match = DECISION_ROW.match(line)
			if match:
				prefix, number, sub_ids = match.group(1), int(match.group(2)), match.group(3)
				rows.append((prefix, number, f"{prefix}-{number}{sub_ids}", line_number))
	return rows


def describe(block):
	return f"{block['prefix']}-{block['first']} to {block['prefix']}-{block['last']} ({block['owner']})"


def find_overlaps(blocks, known_overlaps):
	"""Return (errors, used_known) for blocks of one prefix that share an id."""
	errors = []
	used_known = set()
	for position, first_block in enumerate(blocks):
		for second_block in blocks[position + 1:]:
			if first_block["prefix"] != second_block["prefix"]:
				continue
			low = max(first_block["first"], second_block["first"])
			high = min(first_block["last"], second_block["last"])
			if low > high:
				continue
			pair = {first_block["owner"], second_block["owner"]}
			accepted = [
				index for index, known in enumerate(known_overlaps)
				if known.get("prefix") == first_block["prefix"] and set(known.get("owners", [])) == pair
			]
			if accepted:
				used_known.add(accepted[0])
				continue
			errors.append(
				f"OVERLAP  {first_block['prefix']}-{low} to {first_block['prefix']}-{high} is reserved twice: "
				f"{describe(first_block)} and {describe(second_block)}"
			)
	return errors, used_known


def find_duplicates(rows, known_duplicates):
	"""Return (errors, used_known) for decision ids that appear as a row more than once."""
	errors = []
	used_known = set()
	lines_by_id = {}
	for _, _, full_id, line_number in rows:
		lines_by_id.setdefault(full_id, []).append(line_number)
	accepted_ids = {known["id"] for known in known_duplicates}
	for full_id, lines in lines_by_id.items():
		if len(lines) < 2:
			continue
		if full_id in accepted_ids:
			used_known.add(full_id)
			continue
		where = ", ".join(f"line {number}" for number in lines)
		errors.append(f"DUPLICATE  {full_id} is a row of docs/decisions.md more than once ({where})")
	return errors, used_known


def find_outside(rows, blocks, grandfather):
	"""Return errors for decision rows whose number is in no block and not grandfathered."""
	allowed = {(entry["prefix"], number) for entry in grandfather for number in entry.get("numbers", [])}
	errors = []
	reported = set()
	for prefix, number, full_id, line_number in rows:
		if (prefix, number) in allowed or (prefix, number) in reported:
			continue
		if prefix in LEGACY_PREFIXES:
			reported.add((prefix, number))
			errors.append(
				f"LEGACY  {full_id} (docs/decisions.md line {line_number}) is a new id in the closed {prefix}- series; "
				"use an area prefix and reserve a block with scripts/next-id.sh PREFIX COUNT OWNER"
			)
			continue
		if any(block["prefix"] == prefix and block["first"] <= number <= block["last"] for block in blocks):
			continue
		reported.add((prefix, number))
		errors.append(
			f"OUTSIDE  {full_id} (docs/decisions.md line {line_number}) is in no reserved block; "
			f"reserve one with scripts/next-id.sh {prefix} COUNT OWNER"
		)
	return errors


def source_link(source):
	"""Markdown for a block's source: a link for a URL, otherwise the text as written."""
	if source.startswith("http://") or source.startswith("https://"):
		label = "PR #" + source.rsplit("/", 1)[-1] if "/pull/" in source else source
		return f"[{label}]({source})"
	return f"`{source}`"


def render_markdown(registry):
	"""Render the registry as a markdown table."""
	blocks = registry.get("block", [])
	lines = [MD_HEADER]
	for prefix in PREFIXES:
		prefix_blocks = sorted((block for block in blocks if block["prefix"] == prefix), key=lambda b: (b["first"], b["last"]))
		if not prefix_blocks:
			continue
		lines.append(f"## {prefix}\n")
		lines.append("| Range | Owner | Status | Source |")
		lines.append("|---|---|---|---|")
		for block in prefix_blocks:
			if block["first"] == block["last"]:
				span = f"{prefix}-{block['first']}"
			else:
				span = f"{prefix}-{block['first']} to {prefix}-{block['last']}"
			lines.append(f"| {span} | {block['owner']} | {block['status']} | {source_link(block['source'])} |")
		lines.append("")
	grandfather = registry.get("grandfather", [])
	if grandfather:
		lines.append("## Grandfathered ids\n")
		lines.append("Ids that `decisions.md` already used outside every block when the registry began. They stay as they are; a new id outside a block is an error.\n")
		lines.append("| Prefix | Numbers |")
		lines.append("|---|---|")
		for entry in sorted(grandfather, key=lambda e: (PREFIXES + LEGACY_PREFIXES).index(e["prefix"])):
			lines.append(f"| {entry['prefix']} | {format_numbers(entry['numbers'])} |")
		lines.append("")
	overlaps = registry.get("known_overlap", [])
	duplicates = registry.get("known_duplicate", [])
	if overlaps or duplicates:
		lines.append("## Known clashes\n")
		lines.append("Recorded as found, not renumbered. The check accepts exactly these and fails if one stops applying.\n")
		for known in overlaps:
			lines.append(f"- **Overlap in {known['prefix']}:** {' and '.join(known['owners'])}. {known.get('note', '')}".rstrip())
		for known in duplicates:
			lines.append(f"- **Duplicate {known['id']}:** {known.get('note', '')}".rstrip())
		lines.append("")
	pull_requests = registry.get("open_pr", [])
	if pull_requests:
		lines.append("## Open pull requests\n")
		lines.append("Ids and blocks on open pull request branches, noted when the registry was last updated.\n")
		for pull_request in pull_requests:
			url = f"https://github.com/liminal-hq-labs/afterglow-for-reactos/pull/{pull_request['number']}"
			lines.append(f"- [PR #{pull_request['number']}]({url}) (`{pull_request['branch']}`). {pull_request.get('note', '')}".rstrip())
		lines.append("")
	return "\n".join(lines).rstrip("\n") + "\n"


def format_numbers(numbers):
	"""Write sorted numbers as runs: 1 to 5, 9, 12 to 14."""
	numbers = sorted(set(numbers))
	runs = []
	start = previous = None
	for number in numbers:
		if start is None:
			start = previous = number
		elif number == previous + 1:
			previous = number
		else:
			runs.append((start, previous))
			start = previous = number
	if start is not None:
		runs.append((start, previous))
	return ", ".join(str(a) if a == b else f"{a} to {b}" for a, b in runs)


def check(root):
	"""Run every check. Returns (errors, notes)."""
	registry = load_registry(root)
	blocks = registry.get("block", [])
	rows = read_decision_rows(root / "docs" / "decisions.md")
	errors = []

	overlap_errors, used_overlaps = find_overlaps(blocks, registry.get("known_overlap", []))
	errors += overlap_errors
	for index, known in enumerate(registry.get("known_overlap", [])):
		if index not in used_overlaps:
			errors.append(f"BAD  known_overlap for {known.get('prefix')} ({' and '.join(known.get('owners', []))}) no longer overlaps; remove it from docs/ids/_rules.toml")

	duplicate_errors, used_duplicates = find_duplicates(rows, registry.get("known_duplicate", []))
	errors += duplicate_errors
	for known in registry.get("known_duplicate", []):
		if known["id"] not in used_duplicates:
			errors.append(f"BAD  known_duplicate {known['id']} is no longer used twice; remove it from docs/ids/_rules.toml")

	errors += find_outside(rows, blocks, registry.get("grandfather", []))

	notes = []
	for block in blocks:
		if block["status"] == "reserved" and any(
			prefix == block["prefix"] and block["first"] <= number <= block["last"] for prefix, number, _, _ in rows
		):
			notes.append(f"note: {describe(block)} is marked reserved but has rows in docs/decisions.md; set it to in use")
	return errors, notes


def reserve_next_block(root, prefix, count, owner, source, scan=True):
	"""Write the next free block of `count` ids for `prefix` as a new file in docs/ids.

	The first id is after the highest one reserved in this tree or on any other branch, or used in docs/decisions.md.
	Returns (first, last, considered) where `considered` maps each other-branch block that was taken into account to its branches."""
	if prefix in LEGACY_PREFIXES:
		raise RegistryError(f"{prefix}- is the closed legacy series; use one of {', '.join(PREFIXES)}")
	if prefix not in PREFIXES:
		raise RegistryError(f"{prefix} is not a prefix; use one of {', '.join(PREFIXES)}")
	if count < 1:
		raise RegistryError("COUNT must be at least 1")
	if not owner.strip():
		raise RegistryError("OWNER must not be empty")
	registry = load_registry(root)
	local = {block_key(block) for block in registry["block"]}
	blocks = list(registry["block"])
	considered = {}
	if scan:
		others, where, _ = blocks_on_other_branches(root)
		for key, block in others.items():
			if key not in local and block["prefix"] == prefix:
				blocks.append(block)
				considered[key] = where[key]
	highest = max([block["last"] for block in blocks if block["prefix"] == prefix], default=0)
	for row_prefix, number, _, _ in read_decision_rows(root / "docs" / "decisions.md"):
		if row_prefix == prefix:
			highest = max(highest, number)
	first = highest + 1
	last = first + count - 1
	block = {"prefix": prefix, "first": first, "last": last, "owner": owner, "status": "reserved", "source": source}
	target = root / IDS_DIR / block_filename(block)
	if target.exists():
		raise RegistryError(f"BAD  {target} already exists")
	target.write_text(block_text(block), encoding="utf-8")
	return first, last, considered


def main(argv=None):
	parser = argparse.ArgumentParser(description="Decision-id range registry")
	parser.add_argument("--root", type=Path, default=repo_root(), help="repository root (for tests)")
	parser.add_argument("--print", action="store_true", dest="print_table", help="print the table of every block")
	parser.add_argument("--write", metavar="PATH", type=Path, help="write the table of every block to PATH")
	subcommands = parser.add_subparsers(dest="command")
	next_parser = subcommands.add_parser("next", help="reserve the next free block")
	next_parser.add_argument("prefix")
	next_parser.add_argument("count", type=int)
	next_parser.add_argument("owner")
	next_parser.add_argument("--source", default="docs/decisions.md", help="where the plan lives (default: docs/decisions.md)")
	migrate_parser = subcommands.add_parser("migrate", help="turn an old docs/id-ranges.toml into docs/ids files")
	migrate_parser.add_argument("--old", type=Path, help="the old file (default: docs/id-ranges.toml, which is then removed)")
	args = parser.parse_args(argv)

	try:
		if args.command == "next":
			first, last, considered = reserve_next_block(args.root, args.prefix, args.count, args.owner, args.source)
			span = f"{args.prefix}-{first}" if first == last else f"{args.prefix}-{first} to {args.prefix}-{last}"
			branches = sorted({name for names in considered.values() for name in names})
			if branches:
				print(f"note: also counted {len(considered)} {args.prefix} block(s) on other branches: {', '.join(branches)}")
			else:
				print("note: no reservations on other local or remote-tracking branches (fetch first to see newer ones)")
			print(f"Reserved {span} for {args.owner}")
			return 0
		if args.command == "migrate":
			written, skipped = migrate(args.root, args.old)
			print(f"Wrote {len(written)} file(s) in {IDS_DIR}, {skipped} block(s) already there")
			if args.old is None:
				print(f"Removed {OLD_TOML} and docs/id-ranges.md; now `git add docs/ids` and `git rm -f` both old files")
			return 0
		if args.print_table or args.write:
			table = render_markdown(load_registry(args.root))
			if args.write:
				args.write.write_text(table, encoding="utf-8")
			if args.print_table:
				print(table, end="")
			return 0
		errors, notes = check(args.root)
	except RegistryError as error:
		print(error, file=sys.stderr)
		return 1
	for note in notes:
		print(note)
	if errors:
		print("\n".join(errors), file=sys.stderr)
		print(f"\n{len(errors)} problem(s) in the decision-id registry (docs/ids)", file=sys.stderr)
		return 1
	print("Decision ids: no overlaps, no duplicates, nothing outside a block")
	return 0


if __name__ == "__main__":
	sys.exit(main())
