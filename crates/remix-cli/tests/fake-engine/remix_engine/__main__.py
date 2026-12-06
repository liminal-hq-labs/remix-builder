# Runs the fake engine's command line.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import json
import sys
import tomllib
from pathlib import Path

SCHEMA = Path(__file__).resolve().parents[3] / ".." / "remix-model" / "tests" / "fixtures" / "recipe-schema.json"


def canonical(document) -> str:
	return json.dumps(document, indent=2, sort_keys=True) + "\n"


def take(args: list[str], flag: str) -> str | None:
	"""Remove `flag VALUE` from `args` and return VALUE."""
	if flag in args:
		index = args.index(flag)
		value = args[index + 1]
		del args[index : index + 2]
		return value
	return None


def fail(command: str, message: str, code: str | None = None) -> int:
	suffix = f" [{code}]" if code else ""
	print(f"remix-engine {command}: {message}{suffix}", file=sys.stderr)
	return 1


def resolved(folder: Path) -> dict:
	return tomllib.loads((folder / "remix.toml").read_text(encoding="utf-8"))


def main(argv: list[str]) -> int:
	args = list(argv)
	if args == ["--version"]:
		print("remix-engine 0.1.0 (fa4e000)")
		return 0
	take(args, "--work")
	take(args, "--memory-max")
	command, rest = args[0], args[1:]
	if command == "schema":
		sys.stdout.write(canonical(json.loads(SCHEMA.read_text(encoding="utf-8"))))
		return 0
	if command == "probe":
		disc = Path(rest[0])
		if not disc.is_file():
			return fail("probe", "the disc is not here", "base.missing")
		head = disc.read_bytes()[:2]
		kind = "rl-disc" if head == b"RL" else "afterglow-fork"
		print(canonical({"schema": 1, "kind": kind, "features": ["savers", "themes-10", "typography", "ui-font"], "files": 3}), end="")
		return 0
	if command == "doctor":
		tools = [{"name": name, "path": f"/usr/bin/{name}", "version": version, "ok": True} for name, version in (("xorriso", "1.5.8"), ("gcab", "1.6"))]
		print(canonical({"schema": 1, "tools": tools, "kvm": True, "work": {"path": "", "free_bytes": 0}, "memory": {"total_bytes": 0, "available_bytes": 0}}), end="")
		return 0
	folder = Path(take(rest, "--dir") or ".")
	take(rest, "--kit")
	if command == "explain":
		recipe = resolved(folder)
		changes = []
		for table, values in recipe.items():
			if table in ("recipe", "base", "remix") or not isinstance(values, dict):
				continue
			for key, value in values.items():
				changes.append({"key": f"{table}.{key}", "value": str(value), "words": f"Sets {table}.{key} to {value}", "where": "i386/unattend.inf [Shell]"})
		print(canonical({"schema": 1, "resolved": recipe, "changes": changes, "refused": [], "unchecked_needs": []}), end="")
		return 0
	if command == "lock":
		text = (folder / "remix.toml").read_bytes()
		lock = {"schema": 1, "remix": {"sha256": hashlib.sha256(text).hexdigest()}}
		(folder / "remix.lock.json").write_text(canonical(lock), encoding="utf-8")
		return 0
	return fail(command, "not built yet (the fake engine)")


if __name__ == "__main__":
	sys.exit(main(sys.argv[1:]))
