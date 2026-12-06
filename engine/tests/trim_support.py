# Helpers for the trim tests: a synthetic fork disc whose `reactos.inf`, `registry.inf`, shortcut INFs and cabinet are written from the
# engine's own trim data, so every group of the data resolves on it exactly as on the real disc, plus a few lines that must stay.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
from collections import defaultdict
from pathlib import Path

import fakedisc
from remix_engine import kit, lockfile, recipe
from remix_engine.hashing import sha256_file
from remix_engine.trim import data as trimdata
from test_delta_support import disc_tree
from test_kit_support import rewrite
from test_recipe_support import ALL_FEATURES, make_remix

DATA = trimdata.load()
BOM = b"\xff\xfe"
DIRECTORIES = {
	1: '"\\"',
	2: "system32",
	3: "system32\\drivers",
	4: "Fonts",
	6: "inf",
	16: "Resources\\Themes",
	18: "Resources\\Themes\\Lautus",
	45: "Web\\Wallpaper",
	62: "Resources\\Themes\\Modern",
	64: "Resources\\Themes\\Lunar",
	65: "Resources\\Themes\\Mizu",
	82: "Resources\\Themes\\Afterglow",
	83: '"\\Program Files\\Afterglow\\Porchlight"',
	84: '"\\Program Files\\Afterglow\\Porchlight\\images"',
	90: "Empty",
}
# Files that are not in any group: the ones that must stay, and the INFs the trim filters.
KEPT = [
	("iexplore.exe", 1),
	("explorer.exe", 1),
	("cmd.exe", 2),
	("notepad.exe", 2),
	("afterglow.msstyles", 82),
	("aglui.ttf", 4),
	("Dusk.bmp", 45),
]
INFS = [("shortcuts.inf", 6), ("rosapps_shortcuts.inf", 6), ("syssetup.inf", 6)]
KEEPER = "%SystemRoot%\\system32\\notepad.exe, %NOTEPAD_TITLE%, %NOTEPAD_DESC%, 0"
GEORGIA = 'HKCU,"Control Panel\\International\\Geo","Nation",0x00000000,"Georgia"'
EMPTY_AFTER = ("GamesShortcuts", "CommunicationsShortcuts")


def utf16(lines: list[str]) -> bytes:
	return BOM + ("\r\n".join(lines) + "\r\n").encode("utf-16-le")


def entries() -> list[tuple[str, int]]:
	rows = {(entry.name, entry.dir_id) for group in DATA.groups.values() for entry in group.files}
	return sorted(rows | set(KEPT) | set(INFS), key=lambda row: (row[1], row[0].casefold()))


def reactos_inf() -> bytes:
	lines = ["[Version]", 'Signature = "$Windows NT$"', "", "[Directories]"]
	lines += [f"{number} = {text}" for number, text in DIRECTORIES.items()]
	lines += ["", "[SourceFiles]", *(f"{name}={number}" for name, number in entries()), ""]
	return "\r\n".join(lines).encode("latin-1")


def registry_inf(extra: tuple[str, ...] = ()) -> bytes:
	lines = ["[Version]", 'Signature = "$Windows NT$"', "", "[AddReg]", GEORGIA, 'HKLM,"SOFTWARE\\Keep","Value",0x00000000,"kept"']
	lines += [line for group in DATA.groups.values() for line in group.registry]
	lines += list(extra)
	return utf16(lines)


def shortcut_inf(name: str) -> bytes:
	sections: dict[str, list[str]] = defaultdict(list)
	folders: dict[str, str] = {}
	for group in DATA.groups.values():
		for item in group.shortcuts:
			if item.inf == name:
				sections[item.section].append(item.line)
		for folder in group.shortcut_folders:
			if folder.inf == name:
				folders[folder.line.partition("=")[0]] = folder.line
	for section in list(sections):
		if section not in EMPTY_AFTER:
			sections[section].append(KEEPER)
			folders.setdefault(section, f"{section}=2, %ACCESSORIES%")
	lines = ["[Version]", "Signature = $Windows NT$", "", "[ShortcutFolders]", *folders.values(), ""]
	for section, rows in sections.items():
		lines += [f"[{section}]", *rows, ""]
	lines += ["[Strings]", "ACCESSORIES=Accessories", "GAMES=Games", "NOTEPAD_TITLE=Notepad", "", "[Strings.0407]", "GAMES=Spiele", ""]
	return utf16(lines)


def syssetup_inf() -> bytes:
	lines = ["[Version]", "Signature = $Windows NT$", "", "[OleControlDlls]", "11,,atl.dll,1"]
	lines += [line for group in DATA.groups.values() for line in group.syssetup]
	lines += ["11,,zipfldr.dll,1", "", "[Strings]", "X=1", ""]
	return "\r\n".join(lines).encode("latin-1")


def afterglow_shortcuts_inf() -> bytes:
	lines = ["[Version]", "Signature = $Windows NT$", "", "[ShortcutFolders]", "ProgramShortcuts=2,", "", "[ProgramShortcuts]"]
	lines += ["%SystemDrive%\\Program Files\\Afterglow\\Porchlight\\AGPORCH.EXE, %T%, %D%, 0", ""]
	return utf16(lines)


def cabinet_members(extra_registry: tuple[str, ...] = ()) -> dict[str, bytes]:
	members = {name: f"bytes of {name}\n".encode() for name, _ in entries()}
	members["shortcuts.inf"] = shortcut_inf("shortcuts.inf")
	members["rosapps_shortcuts.inf"] = shortcut_inf("rosapps_shortcuts.inf")
	members["syssetup.inf"] = syssetup_inf()
	members["afterglow_shortcuts.inf"] = afterglow_shortcuts_inf()
	return members


def trim_tree(tmp_path: Path, name: str = "trim", extra_registry: tuple[str, ...] = ()) -> Path:
	"""The delta tests' tree with the trim's `reactos.inf`, `registry.inf` and cabinet."""
	tree = disc_tree(tmp_path, name)
	(tree / "i386" / "reactos.inf").write_bytes(reactos_inf())
	(tree / "i386" / "registry.inf").write_bytes(registry_inf(extra_registry))
	(tree / "i386" / "reactos.cab").unlink()
	fakedisc.make_cabinet(tree / "i386" / "reactos.cab", tmp_path / f"cab2-{name}", cabinet_members())
	return tree


class TrimBase:
	"""A synthetic fork disc and its kit (every feature), for remixes that trim."""

	def __init__(self, folder: Path, extra_registry: tuple[str, ...] = (), features: list[str] | None = None):
		self.folder = folder
		tree = trim_tree(folder, extra_registry=extra_registry)
		(folder / "work").mkdir()
		self.iso = fakedisc.write_iso(tree, folder / "trim.iso")
		plain = folder / "plain-kit.tar"
		kit.build(self.iso, plain, folder / "work")
		files = {name: data for name, data in kit._read_members(plain).items() if name != "SHA256SUMS"}
		info = json.loads(files["kit.json"])
		info["features"] = sorted(ALL_FEATURES if features is None else features)
		self.kit = rewrite(plain, folder / "kit.tar", {"kit.json": (json.dumps(info, indent=2, sort_keys=True) + "\n").encode()})
		self.sha = sha256_file(self.iso)
		self.work = folder / "work"
		self.count = 0

	def remix(self, sets: dict | None = None, tables: dict | None = None, files: dict | None = None, lock: bool = True) -> Path:
		self.count += 1
		folder = self.folder / f"remix-{self.count}"
		base = {"base.iso_sha256": self.sha, "base.iso_path": str(self.iso), "remix.title": "Test"}
		make_remix(folder, {**base, **(sets or {})}, tables, files)
		if lock:
			lockfile.write(folder, recipe.load_kit(self.kit), self.work)
		return folder

	def stage(self) -> Path:
		self.count += 1
		return self.folder / f"stage-{self.count}"
