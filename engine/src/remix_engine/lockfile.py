# `remix.lock.json`: what a remix was made from, pinned by hash, so a later build can tell what drifted. Written through `safepaths`
# into a remix folder that holds `.remix/owned`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
from pathlib import Path

from . import __version__, canonical, hashing, recipe, safepaths
from .errors import EngineError
from .trim import resolve as trimresolve

NAME = "remix.lock.json"
SCHEMA_VERSION = 1


def _file(folder: Path, source: str) -> dict:
	path = folder / source
	return {"sha256": hashing.sha256_file(path), "size": path.stat().st_size}


def _iso_size(resolved: recipe.Resolved) -> int | None:
	if resolved.kit is not None and resolved.kit.iso.get("size") is not None:
		return resolved.kit.iso["size"]
	path = resolved.value("base.iso_path")
	if path:
		disc = Path(path) if Path(path).is_absolute() else resolved.folder / path
		return disc.stat().st_size if disc.is_file() else None
	return None


def _source(resolved: recipe.Resolved, source_id: str) -> dict:
	entry = (resolved.kit.sources or {}).get(source_id, {}) if resolved.kit else {}
	return {"id": source_id, "url": entry.get("url"), "sha256": entry.get("sha256"), "size": entry.get("size")}


def _trim(resolved: recipe.Resolved) -> dict | None:
	"""The lock's `trim` block: the data file's hash, the groups and the files left off with their hashes. `None` for a remix that trims
	nothing, so its lock is the one it had before trimming existed."""
	selection = trimresolve.selection_of(resolved)
	if not selection:
		return None
	rows = {
		(row["name"].casefold(), row["dir_id"]): row["sha256"]
		for row in (resolved.kit.cab_tree["files"] if resolved.kit and resolved.kit.cab_tree else [])
	}
	return {
		"data_sha256": selection.data.sha256,
		"groups": list(selection.groups),
		"removed": [{"name": entry.name, "dir_id": entry.dir_id, "sha256": rows.get(entry.key)} for entry in selection.entries],
	}


def document(resolved: recipe.Resolved) -> dict:
	"""The lock for a resolved recipe, in INTERFACES.md's shape. Hashes every file the recipe names."""
	folder = resolved.folder
	kit = resolved.kit
	trim = _trim(resolved)
	lock = _document(resolved, folder, kit)
	if trim is not None:
		lock["trim"] = trim
	return lock


def _document(resolved: recipe.Resolved, folder: Path, kit) -> dict:
	return {
		"schema": SCHEMA_VERSION,
		"engine": {"name": "remix-engine", "version": __version__},
		"base": {
			"kind": resolved.value("base.kind"),
			"iso_sha256": resolved.value("base.iso_sha256"),
			"iso_size": _iso_size(resolved),
			"kit_sha256": kit.sha256 if kit else resolved.value("base.kit_sha256"),
			"fork_commit": kit.fork_commit if kit else None,
		},
		"remix": {"sha256": resolved.sha256()},
		"keys": resolved.scalar_keys(),
		"files": [{"source": row["source"], **_file(folder, row["source"])} for row in resolved.tables("files")],
		"wallpapers": [
			{
				"source": row["source"],
				"original": row["original"],
				"sha256": hashing.sha256_file(folder / row["source"]),
				"original_sha256": hashing.sha256_file(folder / row["original"]) if row["original"] else None,
			}
			for row in resolved.tables("wallpapers.extra")
		],
		"reg_files": [
			{"source": source, "sha256": hashing.sha256_file(folder / source)}
			for source in [*resolved.value("registry.files"), *resolved.value("registry.logon_files")]
		],
		"shortcuts": resolved.tables("shortcuts"),
		"components": [
			{
				"id": row["id"],
				"licence_files": [{"source": source, "sha256": hashing.sha256_file(folder / source)} for source in row["licence_files"]],
			}
			for row in resolved.tables("components")
		],
		"sources": [_source(resolved, source_id) for source_id in sorted(resolved.value("sources.include"))],
	}


def build(folder: str | Path, kit: recipe.Kit | None = None) -> dict:
	"""Resolve the remix in `folder` (refusing a bad recipe) and return its lock document."""
	return document(recipe.load(folder, kit))


def _require_owned(folder: Path) -> None:
	if not (folder / ".remix" / "owned").exists():
		raise EngineError(
			"folder.unsafe", f"{folder} is not a remix folder this tool owns (it has no .remix/owned), so the lock is not written there"
		)


def write(folder: str | Path, kit: recipe.Kit | None, work: Path) -> Path:
	"""Write `remix.lock.json` in `folder`, replacing the old one in one rename. Returns the lock's path."""
	folder = Path(folder).resolve()
	_require_owned(folder)
	lock = build(folder, kit)
	target = safepaths.validate_output(folder / NAME, [], work, "file", overwrite=True)
	with safepaths.StagedOutput(target, "file") as staged:
		canonical.write(staged.path, lock)
		staged.promote()
	return target


def _label(item) -> str | None:
	if isinstance(item, dict):
		for name in ("source", "id"):
			if isinstance(item.get(name), str):
				return item[name]
	return None


def _first_drift(locked, now, path: str = "") -> str | None:
	"""The first place `now` differs from `locked`, in words, or `None` when they are the same."""
	if isinstance(locked, dict) and isinstance(now, dict):
		for name in sorted({*locked, *now}):
			where = f"{path}.{name}" if path else name
			if name not in now:
				return f"{where} is in the lock but no longer in the remix"
			if name not in locked:
				return f"{where} is in the remix but not in the lock"
			found = _first_drift(locked[name], now[name], where)
			if found:
				return found
		return None
	if isinstance(locked, list) and isinstance(now, list):
		old = {_label(item) or index: item for index, item in enumerate(locked)}
		new = {_label(item) or index: item for index, item in enumerate(now)}
		for name in new:
			if name not in old:
				return f"{path}[{name}] is in the remix but not in the lock"
		for name in old:
			if name not in new:
				return f"{path}[{name}] is in the lock but no longer in the remix"
		for name in old:
			found = _first_drift(old[name], new[name], f"{path}[{name}]")
			if found:
				return found
		return None
	if locked != now:
		return f"{path}: the lock has {json.dumps(locked)}, the remix now has {json.dumps(now)}"
	return None


def check(folder: str | Path, kit: recipe.Kit | None = None) -> None:
	"""Raise an `EngineError` (`lock.drift`) naming the first difference between `remix.lock.json` and the remix as it is now."""
	folder = Path(folder)
	path = folder / NAME
	if not path.is_file():
		raise EngineError("file.missing", f"there is no {NAME} in {folder}; run `remix-engine lock` first", subject=str(path))
	try:
		locked = json.loads(path.read_text(encoding="utf-8"))
	except ValueError as error:
		raise EngineError("lock.drift", f"{NAME} is not readable JSON: {error}", subject=str(path)) from None
	drift = _first_drift(locked, build(folder, kit))
	if drift:
		raise EngineError("lock.drift", f"the remix has drifted from {NAME}: {drift}", subject=str(path))
