# From the recipe's `[trim]` keys to the groups and the `[SourceFiles]` entries to leave off, with the refusals that go with them. Pure:
# nothing here reads the disc, so `explain`, the lock and the build agree on what a recipe removes.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Order: the profile's groups, minus `keep`, plus `remove`, plus the internal groups other keys imply (`welcome.tour = "off"` adds
# `porchlight`), then `files`. On the `iso` target without the kit feature `addons-switch`, the add-on groups (Gecko, WineVDM) are kept even
# when the profile names them: an attended Setup finding the installer missing would ask to download it.
from dataclasses import dataclass
from pathlib import PureWindowsPath

from ..errors import EngineError
from . import data as datamod
from .data import Data, Entry

FULL = "full"
ADDONS_SWITCH = "addons-switch"
# The machine value the fork's Setup reads (`addons.c`, SETUP-57): `OfferAddons` 0 skips an add-on whose installer is missing, quietly.
ADDONS_KEY = "Software\\Liminal HQ\\Afterglow Setup"
ADDONS_VALUE = "OfferAddons"
ROOTS = ("c:\\reactos\\", "c:\\program files\\")
ISO_ADDON_WHY = (
	"Setup would ask to download it on a disc installed by hand, because its installer is missing; "
	f"the fork's switch ({ADDONS_SWITCH}) lifts this"
)


@dataclass(frozen=True)
class Selection:
	"""What a recipe leaves off: the groups (sorted), the add-on groups the `iso` rule kept, the `trim.files` entries and every entry."""

	profile: str
	groups: tuple[str, ...]
	kept_addons: tuple[str, ...]
	extra: tuple[Entry, ...]
	entries: tuple[Entry, ...]
	data: Data

	def __bool__(self) -> bool:
		return bool(self.entries)

	def keys(self) -> set[tuple[str, int]]:
		return {entry.key for entry in self.entries}


@dataclass(frozen=True)
class Inputs:
	"""The recipe values the trim reads."""

	profile: str
	remove: tuple[str, ...]
	keep: tuple[str, ...]
	files: tuple[str, ...]
	tour: str
	target: str

	@classmethod
	def of(cls, get) -> "Inputs":
		return cls(
			get("trim.profile"),
			tuple(get("trim.remove")),
			tuple(get("trim.keep")),
			tuple(get("trim.files")),
			get("welcome.tour"),
			get("remix.target"),
		)


def features_of(kit) -> frozenset[str] | None:
	"""The kit's features, or `None` when there is no kit to ask (every `needs` is then taken as met)."""
	return None if kit is None else kit.features


def addons_allowed(target: str, features) -> bool:
	return target == "v86" or (features is not None and ADDONS_SWITCH in features)


def switch_wanted(selection: Selection, features) -> bool:
	"""Whether the remix writes `OfferAddons = 0`: the kit has the fork's switch and the selection leaves at least one add-on group off, on
	any target (the test install CD and the `v86` image are unattended and never ask, so the value is harmless there and the three
	outputs hold the same registry)."""
	if features is None or ADDONS_SWITCH not in features:
		return False
	return any(selection.data.groups[group_id].addon for group_id in selection.groups)


def _missing(group, features) -> str | None:
	return next((need for need in group.needs if features is not None and need not in features), None)


def installed_path(entry: Entry, dir_ids: dict[str, str]) -> str:
	"""Where an entry lands, relative to the system drive: `ReactOS/system32/sol.exe`, or `Program Files/Afterglow/Porchlight/AGPORCH.EXE`
	for the fork's absolute folders. `dir_ids` is the kit's `base.json` table (`/` separators; the folders of the Windows directory and the
	absolute ones are told apart by their first part)."""
	folder = dir_ids.get(str(entry.dir_id), "")
	if folder.casefold().startswith("program files"):
		return f"{folder}/{entry.name}"
	return "/".join(part for part in ("ReactOS", folder, entry.name) if part)


def entry_for(path: str, kit) -> Entry | None:
	"""The `[SourceFiles]` entry that installs the Windows path `path` (`C:\\ReactOS\\system32\\telnet.exe`), or `None`."""
	lowered = path.casefold()
	if not lowered.startswith(ROOTS):
		return None
	parts = list(PureWindowsPath(path).parts[1:])
	if len(parts) < 2:
		return None
	if parts[0].casefold() == "reactos":
		folder, name = "/".join(parts[1:-1]), parts[-1]
	else:
		folder, name = "/".join(parts[:-1]), parts[-1]
	ids = {number for number, text in kit.base["dir_ids"].items() if text.casefold() == folder.casefold()}
	for row in kit.cab_tree["files"]:
		if row["name"].casefold() == name.casefold() and str(row["dir_id"]) in ids:
			return Entry(row["name"], row["dir_id"])
	return None


def problems(inputs: Inputs, kit, data: Data) -> list[tuple[str, str, str]]:
	"""The `(key, code, message)` of everything wrong with the `[trim]` keys against the kit and the data: a group the kit cannot offer, a
	`keep` the profile does not need, an add-on on the `iso` target, a `trim.files` path that is not a `[SourceFiles]` entry or is
	protected."""
	found: list[tuple[str, str, str]] = []
	features = features_of(kit)
	profile_groups = () if inputs.profile == FULL else data.profiles[inputs.profile].groups
	for group_id in inputs.keep:
		if group_id not in profile_groups:
			found.append(
				("trim.keep", "key.invalid", f"{group_id} is not removed by the {inputs.profile} profile, so there is nothing to keep")
			)
	for group_id in inputs.remove:
		group = data.groups[group_id]
		need = _missing(group, features)
		if need:
			found.append(("trim.remove", "key.unsupported", f"{group_id} needs the kit feature `{need}`, which this kit does not have"))
		elif group.addon and not addons_allowed(inputs.target, features):
			found.append(("trim.remove", "key.unsupported", f"{group_id} stays on a disc made for the iso target: {ISO_ADDON_WHY}"))
	if inputs.files and kit is not None and kit.cab_tree is not None:
		for path in inputs.files:
			entry = entry_for(path, kit)
			if entry is None:
				found.append(("trim.files", "trim.unknown", f"{path} is not a file this base disc's Setup installs from reactos.inf"))
			elif data.is_protected(entry.name):
				found.append(("trim.files", "trim.protected", f"{path} is a licence text or a file the system needs, so it stays"))
	return found


def select(inputs: Inputs, kit, data: Data | None = None) -> Selection:
	"""The selection for `inputs`. Raises the first problem as an `EngineError` (the build's stage does;
	`recipe` reports them as refusals)."""
	data = data or datamod.load()
	for key, code, message in problems(inputs, kit, data):
		raise EngineError(code, f"{key}: {message}", subject=key)
	features = features_of(kit)
	profile_groups = () if inputs.profile == FULL else data.profiles[inputs.profile].groups
	chosen = [group_id for group_id in profile_groups if group_id not in inputs.keep]
	chosen = [group_id for group_id in chosen if _missing(data.groups[group_id], features) is None]
	kept = []
	if not addons_allowed(inputs.target, features):
		kept = [group_id for group_id in chosen if data.groups[group_id].addon]
		chosen = [group_id for group_id in chosen if group_id not in kept]
	chosen += [group_id for group_id in inputs.remove if group_id not in chosen]
	if inputs.tour == "off" and "porchlight" not in chosen and (features is None or "porchlight" in features):
		chosen.append("porchlight")
	extra = []
	if inputs.files and kit is not None and kit.cab_tree is not None:
		extra = [entry_for(path, kit) for path in inputs.files]
	entries = {entry.key: entry for group_id in chosen for entry in data.groups[group_id].files}
	for entry in extra:
		entries.setdefault(entry.key, entry)
	return Selection(
		profile=inputs.profile,
		groups=tuple(sorted(chosen)),
		kept_addons=tuple(sorted(kept)),
		extra=tuple(extra),
		entries=tuple(sorted(entries.values(), key=lambda entry: (entry.name.casefold(), entry.dir_id))),
		data=data,
	)


def selection_of(resolved, data: Data | None = None) -> Selection:
	"""The selection for a resolved recipe on its kit."""
	return select(Inputs.of(resolved.value), resolved.kit, data)


# ---- what the remix uses ---------------------------------------------------------------------------------------------------------------


def _windows(path: str) -> str:
	return path.strip().strip('"').replace("/", "\\").casefold()


def _command_path(command: str) -> str:
	"""The program in a command line: a quoted first token, or the first word."""
	text = command.strip()
	if text.startswith('"'):
		return text[1:].split('"', 1)[0]
	return text.split(" ", 1)[0]


def _hit(path: str, selection: Selection, dir_ids: dict[str, str]) -> str | None:
	"""What in the selection `path` (a Windows path) is: the removed file's name or the folder a group leaves empty, or `None`."""
	wanted = _windows(path)
	if not wanted.startswith("c:\\"):
		return None
	relative = wanted[3:].replace("\\", "/")
	for entry in selection.entries:
		if installed_path(entry, dir_ids).casefold() == relative:
			return entry.name
	for group_id in selection.groups:
		for folder in selection.data.groups[group_id].absent_after_install:
			if relative == folder.casefold() or relative.startswith(folder.casefold() + "/"):
				return folder
	return None


def needed(resolved, selection: Selection) -> list[tuple[str, str]]:
	"""`(key, reason)` for every thing the remix uses that the selection removes. The keys the remix sets that name files: `[[shortcuts]]`
	target and icon, `[[startup]]` programs, `[[files]]` folders only a removed group made, `wallpapers.default` and the wallpaper of the
	chosen scheme, and Porchlight while the tour is not off."""
	if not selection:
		return []
	kit = resolved.kit
	dir_ids = kit.base["dir_ids"] if kit is not None else {}
	found: list[tuple[str, str]] = []
	for index, row in enumerate(resolved.tables("shortcuts")):
		for field_name in ("target", "icon"):
			hit = _hit(row[field_name], selection, dir_ids) if row[field_name] else None
			if hit:
				found.append((f"shortcuts[{index}].{field_name}", f"the shortcut {row['name']} uses {hit}, which the trim leaves off"))
	for index, row in enumerate(resolved.tables("startup")):
		hit = _hit(_command_path(row["command"]), selection, dir_ids)
		if hit:
			found.append((f"startup[{index}].command", f"the startup program {row['name']} uses {hit}, which the trim leaves off"))
	if kit is not None and kit.cab_tree is not None:
		made = _only_removed_folders(selection, kit)
		for index, row in enumerate(resolved.tables("files")):
			folder = "/".join(PureWindowsPath(row["destination"]).parts[1:-1]).casefold()
			if folder in made:
				found.append(
					(f"files[{index}].destination", f"{row['destination']} goes into {made[folder]}, a folder only a removed group makes")
				)
	chosen = resolved.value("wallpapers.default")
	removed_names = {entry.name.casefold() for entry in selection.entries}
	if kit is not None:
		wallpapers = {item["name"].casefold(): item["file"] for item in kit.base.get("wallpapers", [])}
		if chosen is not None and wallpapers.get(chosen.casefold(), "").casefold() in removed_names:
			found.append(("wallpapers.default", f"{chosen} is a wallpaper the trim leaves off"))
		scheme = resolved.value("appearance.scheme")
		for item in kit.base.get("themes", []):
			if item["id"] == scheme:
				base_name = item["file"].rsplit("/", 1)[-1].casefold()
				if base_name in removed_names or str(item.get("wallpaper", "")).rsplit("\\", 1)[-1].casefold() in removed_names:
					found.append(("appearance.scheme", f"the {scheme} scheme's theme file or wallpaper is left off by the trim"))
	if resolved.value("welcome.tour") != "off" and "porchlight" not in selection.groups:
		porch = {entry.key for entry in selection.data.groups["porchlight"].files}
		if porch & selection.keys():
			found.append(("welcome.tour", "Porchlight starts at the first logon, and the trim leaves it off; set welcome.tour to off"))
	return found


def _only_removed_folders(selection: Selection, kit) -> dict[str, str]:
	"""The folders (relative to the Windows folder, without case) that the base's `[SourceFiles]` fills only with files the selection
	removes, with the folder's name for the message."""
	by_dir: dict[int, list[tuple[str, int]]] = {}
	for row in kit.cab_tree["files"]:
		by_dir.setdefault(row["dir_id"], []).append((row["name"].casefold(), row["dir_id"]))
	removed = selection.keys()
	made = {}
	for dir_id, rows in by_dir.items():
		path = kit.base["dir_ids"].get(str(dir_id), "")
		if path and all(row in removed for row in rows):
			made[path.casefold()] = path.replace("/", "\\")
	return made


# ---- the words -------------------------------------------------------------------------------------------------------------------------


def megabytes(count: int) -> str:
	return f"{round(count / 1e6):,} MB"


def totals(selection: Selection) -> dict[str, int]:
	groups = [selection.data.groups[group_id] for group_id in selection.groups]
	return {
		"groups": len(groups),
		"files": len(selection.entries),
		"installed": sum(group.installed_bytes for group in groups),
		"parts": sum(group.parts_bytes for group in groups),
		"disc": sum(group.disc_bytes for group in groups),
	}


def words(inputs: Inputs, kit, data: Data | None = None) -> str:
	"""The explain sentence for the trim: what it leaves off and what that is worth on each output."""
	try:
		selection = select(inputs, kit, data)
	except EngineError as error:
		return f"Cannot be applied: {error.message}"
	if not selection:
		held = f" ({', '.join(selection.kept_addons)} stay on this disc)" if selection.kept_addons else ""
		return f"Leaves nothing off the installed system{held}"
	count = totals(selection)
	text = (
		f"Leaves {count['groups']} group{'s' if count['groups'] != 1 else ''} ({count['files']} files) off the installed system: "
		f"about {megabytes(count['installed'])} less installed; the published disc keeps its size because reactos.cab is unchanged; "
		f"the v86 image's parts are about {megabytes(count['parts'])} smaller"
	)
	if selection.kept_addons:
		names = " and ".join(selection.data.groups[group_id].title for group_id in selection.kept_addons)
		many = len(selection.kept_addons) > 1
		text += (
			f". {names} {'stay' if many else 'stays'} on this disc: without {'them' if many else 'it'} Setup would ask to download "
			f"{'them' if many else 'it'} (the fork's {ADDONS_SWITCH} switch lifts this); a remix for the v86 target leaves "
			f"{'them' if many else 'it'} off"
		)
	elif switch_wanted(selection, features_of(kit)):
		left = [selection.data.groups[group_id].title for group_id in selection.groups if selection.data.groups[group_id].addon]
		many = len(left) > 1
		text += (
			f". {' and '.join(left)} {'are add-ons' if many else 'is an add-on'} Setup would offer to download once "
			f"{'their installers are' if many else 'its installer is'} gone, so the remix also writes {ADDONS_VALUE} = 0 (REG_DWORD) under "
			f"HKLM\\{ADDONS_KEY} in remixreg.inf, and the fork's Setup then skips {'them' if many else 'it'} without asking, "
			"on every target"
		)
	return text
