# Apply a trim selection to the disc's files: the filtered `i386/reactos.inf` and `i386/registry.inf`, filtered copies of the INFs that live
# in `reactos.cab` (to go into `remix.cab` under the same name and directory id), and the record of everything removed. Nothing is written
# here; `delta/build.py` puts the bytes into the tree.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import csv
import hashlib
import re
from dataclasses import dataclass, field
from pathlib import Path

from ..delta import edits
from ..errors import EngineError
from ..inf import InfFile
from . import filter as filtermod
from .data import Entry
from .resolve import Selection, installed_path

REACTOS_INF = "i386/reactos.inf"
REGISTRY_INF = "i386/registry.inf"
CABINET = "i386/reactos.cab"
# The INFs of `reactos.cab` the audit always reads, and the group fields that point into each.
CABINET_INFS = ("shortcuts.inf", "rosapps_shortcuts.inf", "syssetup.inf", "afterglow_shortcuts.inf")
HIVES = {"HKLM": "machine", "HKCU": "default-user", "HKCR": "classes"}
FLAG_KEYONLY, FLAG_DELETE_VALUE, FLAG_DELETE_KEY = 0x10, 0x4, 0x8
COMPONENT = "reactos"


@dataclass
class Replaced:
	"""An INF of `reactos.cab` the trim filtered: its name, directory id and directory, and the bytes `remix.cab` carries instead."""

	name: str
	dir_id: int
	folder: str
	data: bytes


@dataclass
class Applied:
	"""Everything the trim did, for the plan, the payload, the lock and the notices."""

	selection: Selection
	reactos_inf: bytes
	registry_inf: bytes
	replaced: list[Replaced] = field(default_factory=list)
	removed: list[dict] = field(default_factory=list)
	absent: list[str] = field(default_factory=list)
	shortcuts_removed: list[dict] = field(default_factory=list)
	registry_removed: list[dict] = field(default_factory=list)
	syssetup_removed: list[str] = field(default_factory=list)
	directories_dropped: list[int] = field(default_factory=list)
	audited: dict[str, str] = field(default_factory=dict)

	def taken_out(self) -> set[tuple[str, int]]:
		"""The `(name, directory id)` of every `[SourceFiles]` line the trim took out of `reactos.inf`, the replaced INFs included."""
		return {entry.key for entry in self.selection.entries} | {(item.name.casefold(), item.dir_id) for item in self.replaced}

	def files_installed(self) -> list[tuple[str, bytes]]:
		"""The filtered INFs as installed files: their path from the drive's root and bytes."""
		return [(f"ReactOS/{item.folder}/{item.name}" if item.folder else f"ReactOS/{item.name}", item.data) for item in self.replaced]


def parse_addreg(line: str) -> dict | None:
	"""The root, key, value name and flags of a registry INF line that writes a value, or `None` for anything else (a comment, a section
	header, a line that only makes a key or deletes something)."""
	text = line.lstrip("﻿ \t")
	if not text or text.startswith((";", "[")):
		return None
	try:
		fields = next(csv.reader([text], skipinitialspace=True))
	except (csv.Error, StopIteration):
		return None
	if len(fields) < 4 or fields[0].upper() not in HIVES:
		return None
	try:
		flags = int(fields[3], 0)
	except ValueError:
		return None
	if flags & (FLAG_KEYONLY | FLAG_DELETE_KEY | FLAG_DELETE_VALUE):
		return None
	return {"hive": HIVES[fields[0].upper()], "root": fields[0].upper(), "key": fields[1], "name": fields[2]}


def _cab_row(kit, name: str) -> dict:
	rows = [row for row in kit.cab_tree["files"] if row["name"].casefold() == name.casefold()]
	if len(rows) != 1:
		raise EngineError("trim.unknown", f"{name} is not a file reactos.cab holds exactly once", subject=name)
	return rows[0]


def _guarded(root: Path, kit, path: str) -> bytes:
	expected = next((item["sha256"] for item in kit.disc_tree["files"] if item["path"] == path), None)
	if expected is None:
		raise EngineError("guard.mismatch", f"{path} is not in the kit", subject=path)
	return edits.read_guarded(root, path, expected)


def _group_lines(selection: Selection):
	groups = [selection.data.groups[group_id] for group_id in selection.groups]
	return groups


def apply(selection: Selection, kit, root: Path, kept_names: set[tuple[str, int]] | None = None) -> Applied:
	"""Filter the disc's files for `selection`. `kit` is the opened kit and `root` the extracted tree. `kept_names` are `(name, directory
	id)` pairs the remix installs itself, which the audit does not count as removed."""
	groups = _group_lines(selection)
	cabinet = root / CABINET
	# The INFs of reactos.cab: read once each, checked against the kit.
	cab_infs: dict[str, InfFile] = {}
	rows: dict[str, dict] = {}
	for name in CABINET_INFS:
		row = _cab_row(kit, name)
		rows[name] = row
		cab_infs[name] = InfFile(filtermod.read_cabinet_file(cabinet, name, row))
	touched: set[str] = set()
	shortcuts_removed, syssetup_removed = [], []
	for group in groups:
		for item in group.shortcuts:
			if item.inf not in cab_infs:
				raise EngineError(
					"trim.unknown", f"group {group.id} names the INF {item.inf}, which the trim does not filter", subject=item.inf
				)
			filtermod.remove_exact(cab_infs[item.inf], [item.line], item.inf, item.section)
			shortcuts_removed.append({"inf": item.inf, "section": item.section, "line": item.line})
			touched.add(item.inf)
		for folder in group.shortcut_folders:
			filtermod.remove_exact(cab_infs[folder.inf], [folder.line], folder.inf, "ShortcutFolders")
			shortcuts_removed.append({"inf": folder.inf, "section": "ShortcutFolders", "line": folder.line})
			touched.add(folder.inf)
		if group.syssetup:
			filtermod.remove_exact(cab_infs["syssetup.inf"], list(group.syssetup), "syssetup.inf")
			syssetup_removed += group.syssetup
			touched.add("syssetup.inf")
	# A group that removes an INF whole (the Porchlight shortcut) is not filtered, it is not installed.
	not_installed = {entry.name.casefold() for entry in selection.entries}
	touched = {name for name in touched if name.casefold() not in not_installed}
	# reactos.inf: leave out the groups' files and the INFs `remix.cab` replaces.
	reactos = InfFile(_guarded(root, kit, REACTOS_INF))
	replaced = [Entry(rows[name]["name"], rows[name]["dir_id"]) for name in sorted(touched)]
	wanted = {entry.key for entry in selection.entries} | {entry.key for entry in replaced}
	directories = filtermod.remove_source_files(reactos, wanted)
	dropped = filtermod.prune_directories(reactos, directories)
	# registry.inf: each group's lines, each exactly once.
	registry = InfFile(_guarded(root, kit, REGISTRY_INF))
	registry_lines = [line for group in groups for line in group.registry]
	removed_records = []
	if registry_lines:
		filtermod.remove_exact(registry, registry_lines, REGISTRY_INF)
		remaining = {(r["hive"], r["key"].casefold(), r["name"].casefold()) for r in map(parse_addreg, (t for t, _ in registry.lines)) if r}
		for line in registry_lines:
			record = parse_addreg(line)
			if record and (record["hive"], record["key"].casefold(), record["name"].casefold()) not in remaining:
				removed_records.append({k: record[k] for k in ("hive", "key", "name")})
	result = Applied(
		selection=selection,
		reactos_inf=reactos.to_bytes(),
		registry_inf=registry.to_bytes(),
		replaced=[Replaced(item.name, item.dir_id, rows[item.name]["dir"], cab_infs[item.name].to_bytes()) for item in replaced],
		removed=[],
		absent=sorted({path for group in groups for path in group.absent_after_install}),
		shortcuts_removed=shortcuts_removed,
		registry_removed=sorted(removed_records, key=lambda r: (r["hive"], r["key"].casefold(), r["name"].casefold())),
		syssetup_removed=syssetup_removed,
		directories_dropped=dropped,
	)
	component_of = {entry.key: group.component for group in groups for entry in group.files}
	sizes = {(row["name"].casefold(), row["dir_id"]): row for row in kit.cab_tree["files"]}
	for entry in selection.entries:
		row = sizes[entry.key]
		result.removed.append(
			{
				"path": installed_path(entry, kit.base["dir_ids"]),
				"sha256": row["sha256"],
				"size": row["size"],
				"component": component_of.get(entry.key, COMPONENT),
			}
		)
	result.removed.sort(key=lambda item: item["path"].casefold())
	return result


# ---- the audit -------------------------------------------------------------------------------------------------------------------------


def _scan(text_lines, label: str, patterns: dict[str, re.Pattern], folders: dict[str, re.Pattern], allow: set[str]) -> list[str]:
	"""The `label:line number: text` of every line that still names a removed file or folder. `text_lines` yields `(section, text)`."""
	hits = []
	for number, (section, text) in enumerate(text_lines, 1):
		stripped = text.lstrip("﻿ \t")
		if not stripped or stripped.startswith(";") or section.casefold().startswith("strings"):
			continue
		if f"{label.rsplit('/', 1)[-1]}:{text}" in allow:
			continue
		for pattern in (*patterns.values(), *folders.values()):
			if pattern.search(text):
				hits.append(f"{label}:{number}: {text.strip()[:160]}")
				break
	return hits


def inf_lines(inf: InfFile):
	"""`(section, text)` for every line of an INF, in order."""
	section = ""
	for text, _ in inf.lines:
		if text.lstrip().startswith("[") and "]" in text:
			section = text.strip().strip("[]").split("]")[0].lstrip("[")
		yield section, text


def text_lines(data: bytes):
	"""`(section, text)` for the lines of any INF-like file, such as a `.theme`."""
	return inf_lines(InfFile(data))


def audit(applied: Applied, kit, root: Path, kept_names: set[tuple[str, int]] | None = None, extra: dict[str, bytes] | None = None) -> None:
	"""Refuse (`trim.dangling`) when a line of the files the trim leaves behind still names a removed file: the filtered `registry.inf`, the
	shortcut INFs and `syssetup.inf` as they will be installed, the ten `.theme` files of the disc, and `extra` (name to bytes: the
	remix's own `remixreg.inf` and `remix.theme`). Also when a `[ShortcutFolders]` line makes a folder for a section left empty. A name
	the remix installs itself at the same place (`kept_names`) is not counted."""
	selection = applied.selection
	kept = kept_names or set()
	removed = [entry for entry in selection.entries if entry.key not in kept]
	patterns = filtermod.entry_names(removed)
	folders = {
		folder: re.compile(rf"(?<![^{filtermod._EDGE}]){re.escape(folder.replace('/', chr(92)))}(?![^{filtermod._EDGE}])", re.IGNORECASE)
		for folder in applied.absent
	}
	allow = {item for group_id in selection.groups for item in selection.data.groups[group_id].allow}
	hits: list[str] = []
	hits += _scan(inf_lines(InfFile(applied.registry_inf)), REGISTRY_INF, patterns, folders, allow)
	replaced = {item.name: item for item in applied.replaced}
	infs: dict[str, InfFile] = {}
	for name in CABINET_INFS:
		if name.casefold() in {entry.name.casefold() for entry in selection.entries}:
			continue  # not installed at all
		if name in replaced:
			inf = InfFile(replaced[name].data)
		else:
			inf = InfFile(filtermod.read_cabinet_file(root / CABINET, name, next(r for r in kit.cab_tree["files"] if r["name"] == name)))
		infs[name] = inf
		hits += _scan(inf_lines(inf), f"inf/{name}", patterns, folders, allow)
	for name, text in filtermod.empty_folder_lines(infs):
		hits.append(f"inf/{name}: [ShortcutFolders] {text.strip()} makes a folder for a section the trim left empty")
	for item in kit.base.get("themes", []):
		path = root / item["file"]
		if path.is_file():
			hits += _scan(inf_lines(InfFile(path.read_bytes())), item["file"], patterns, folders, allow)
	for label, data in (extra or {}).items():
		hits += _scan(text_lines(data), label, patterns, folders, allow)
	if hits:
		shown = "; ".join(hits[:3])
		raise EngineError(
			"trim.dangling",
			f"{len(hits)} line(s) still name a file the trim leaves off: {shown}",
			detail="\n".join(hits[:40]),
			subject=hits[0].split(":", 2)[0] + ":" + hits[0].split(":", 2)[1],
		)


def digest(data: bytes) -> str:
	return hashlib.sha256(data).hexdigest()
