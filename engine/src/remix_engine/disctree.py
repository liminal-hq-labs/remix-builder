# List an extracted tree as `disc-tree.json` entries: every file with its size and SHA-256, sorted by byte order, case kept.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
from pathlib import Path

from .hashing import sha256_file


def list_tree(tree: Path) -> list[dict]:
	"""`[{"path", "size", "sha256"}]` for every file under `tree`, with `/` paths relative to it."""
	entries = [
		{"path": path.relative_to(tree).as_posix(), "size": path.stat().st_size, "sha256": sha256_file(path)}
		for path in tree.rglob("*")
		if path.is_file() and not path.is_symlink()
	]
	return sorted(entries, key=lambda entry: entry["path"].encode("utf-8"))


def document(tree: Path) -> dict:
	"""The whole `disc-tree.json` document."""
	return {"schema": 1, "files": list_tree(tree)}
