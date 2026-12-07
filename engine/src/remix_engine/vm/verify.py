# The installed-disk check: read the FAT32 disk with mtools and compare it with the remix's payload manifest (`NAME.payload.json`,
# `remix-payload/1`): every file the install should hold with its SHA-256, every registry value from the hive that should hold it,
# and the first-logon log the script left. Nothing here writes the disk.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
from pathlib import Path

from ..delta import firstlogon
from ..trim import lnk_read
from . import serial
from .hive import REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_MULTI_SZ, REG_SZ, Hive, HiveError, RegistryValue
from .mtools import PARTITION_OFFSET, FatImage, MtoolsError

CONFIG = "ReactOS/system32/config"
DEFAULT_USER = "Documents and Settings/Default User/NTUSER.DAT"
PROFILES = "Documents and Settings"
NOT_USERS = frozenset({"default user", "all users", "localservice", "networkservice"})
TYPE_NAMES = {
	REG_SZ: "REG_SZ",
	REG_EXPAND_SZ: "REG_EXPAND_SZ",
	REG_BINARY: "REG_BINARY",
	REG_DWORD: "REG_DWORD",
	REG_MULTI_SZ: "REG_MULTI_SZ",
}
LOGS = ("remix.log", "remix.done")


def value_text(value: RegistryValue) -> str:
	"""A value as the payload manifest writes its `data`: a number in decimal, bytes as lower-case hex, a list one item to a line."""
	if value.kind in (REG_SZ, REG_EXPAND_SZ):
		return value.text()
	if value.kind == REG_DWORD:
		number = value.dword()
		return str(number) if number is not None else value.data.hex()
	if value.kind == REG_MULTI_SZ:
		return "\n".join(value.strings())
	return value.data.hex()


class _Hives:
	"""The installed disk's hives, each read once. `None` for one the disk does not hold or that is not a hive."""

	def __init__(self, fat: FatImage, listing: list[str]):
		self.fat = fat
		self.paths = {path.casefold(): path for path in listing}
		self.loaded: dict[str, Hive | None] = {}
		self.problems: dict[str, str] = {}

	def find(self, path: str) -> str | None:
		return self.paths.get(path.casefold())

	def load(self, path: str) -> Hive | None:
		if path not in self.loaded:
			actual = self.find(path)
			hive = None
			if actual is None:
				self.problems[path] = f"{path} is not on the disk"
			else:
				try:
					hive = Hive(self.fat.read(actual))
				except (HiveError, MtoolsError) as error:
					self.problems[path] = f"{path} cannot be read: {error}"
			self.loaded[path] = hive
		return self.loaded[path]

	def first_user(self) -> str | None:
		users = sorted(
			{
				path.split("/")[1]
				for path in self.paths.values()
				if path.casefold().startswith(f"{PROFILES.casefold()}/")
				and path.casefold().endswith("/ntuser.dat")
				and path.count("/") == 2
			}
		)
		return next((name for name in users if name.casefold() not in NOT_USERS), None)


def _target(hives: _Hives, record: dict) -> list[tuple[str, str, str]]:
	"""Where a registry record lives on the disk, as (label, hive file, key inside it): the Default User hive and the first user's for a
	`default-user` record, the SOFTWARE or SYSTEM hive for a `machine` one, SOFTWARE's `Classes` for `classes`."""
	key = record["key"]
	if record["hive"] == "default-user":
		# Setup writes some values into the Default User hive after the INF, so a `logon_files` operation is done, and checked, in the
		# first user's hive only: that is where the first-logon script's `reg` runs.
		targets = [] if record.get("at_logon") else [("default-user", DEFAULT_USER, key)]
		user = hives.first_user()
		targets.append(("first-user", f"{PROFILES}/{user}/NTUSER.DAT" if user else f"{PROFILES}/(no user)/NTUSER.DAT", key))
		return targets
	if record["hive"] == "classes":
		return [("classes", f"{CONFIG}/SOFTWARE", f"Classes\\{key}")]
	first, _, rest = key.partition("\\")
	root = first.casefold()
	if root == "software":
		return [("machine", f"{CONFIG}/SOFTWARE", rest)]
	if root == "system":
		rest = "\\".join("ControlSet001" if part.casefold() == "currentcontrolset" else part for part in rest.split("\\"))
		return [("machine", f"{CONFIG}/SYSTEM", rest)]
	return [("machine", f"{CONFIG}/{first.upper()}", rest)]


def _compare(hive: Hive | None, key: str, record: dict, label: str, problem: str | None) -> dict | None:
	expected = {"hive": label, "key": record["key"], "name": record["name"], "expected": record["data"]}
	found_value = None
	if hive is not None:
		opened = hive.open_key(key)
		found_value = opened.value(record["name"]) if opened is not None else None
	if record["type"] == "DELETE":
		return None if found_value is None else {**expected, "expected": "(deleted)", "found": value_text(found_value)}
	if found_value is None:
		return {**expected, "found": None, **({"detail": problem} if problem else {})}
	found_type = TYPE_NAMES.get(found_value.kind, f"type {found_value.kind}")
	if found_type != record["type"]:
		return {**expected, "found": value_text(found_value), "type": record["type"], "found_type": found_type}
	text = value_text(found_value)
	return None if text == record["data"] else {**expected, "found": text}


def check_registry(hives: _Hives, records: list[dict]) -> dict:
	"""Every `install.registry` record read from its hive. A value the first logon consumes (the `RunOnce` that starts `REMIX.CMD`) is
	not checked: the guest deletes it when it runs."""
	different, checked = [], 0
	for record in records:
		if record.get("source") == "first-logon":
			continue
		checked += 1
		for label, path, key in _target(hives, record):
			hive = hives.load(path)
			result = _compare(hive, key, record, label, hives.problems.get(path))
			if result is not None:
				different.append(result)
	return {"checked": checked, "different": different}


def check_files(fat: FatImage, listing: list[str], entries: list[dict]) -> dict:
	"""Every `install.files` entry exists on the disk with its SHA-256."""
	present = {path.casefold(): path for path in listing}
	missing, different = [], []
	for entry in entries:
		actual = present.get(entry["path"].casefold())
		if actual is None:
			missing.append(entry["path"])
			continue
		found = hashlib.sha256(fat.read(actual)).hexdigest()
		if found != entry["sha256"]:
			different.append({"path": entry["path"], "expected": entry["sha256"], "found": found})
	return {"checked": len(entries), "missing": missing, "different": different}


def read_logs(fat: FatImage, listing: list[str]) -> dict[str, str | None]:
	"""`remix.log` and `remix.done` from the Windows folder's `Remix`, as text, or `None` for one that is not there."""
	present = {path.casefold(): path for path in listing}
	logs: dict[str, str | None] = {}
	for name in LOGS:
		actual = present.get(f"reactos/{firstlogon.FOLDER}/{name}".casefold())
		logs[name] = fat.read(actual).decode("ascii", errors="replace") if actual else None
	return logs


def first_logon(logs: dict[str, str | None], nonce: str) -> dict:
	"""The report's `first_logon`: `done` when `remix.done` holds the nonce and the log's `done` line has it, with each action's `rc`."""
	text = logs.get("remix.log")
	logged = serial.parse(text) if text else serial.LogonLog()
	marker = (logs.get("remix.done") or "").strip()
	return {"done": marker == nonce and nonce in logged.done, "actions": logged.actions}


def expected_nonce(payload: dict) -> str:
	return firstlogon.nonce(payload["lock"]["sha256"], payload["base"]["kit_sha256"])


LINK_FOLDERS = ("desktop", "start menu", "application data/microsoft/internet explorer/quick launch")
# Folders Setup makes empty on every install, with or without a trim.
EMPTY_BY_DESIGN = frozenset({"startup", "administrative tools"})


def _exists(present: set[str], path: str) -> bool:
	"""Whether `path` (a file, or a folder holding a file) is on the disk, without regard to case."""
	lowered = path.casefold().rstrip("/")
	return lowered in present or any(item.startswith(lowered + "/") for item in present)


def _link_target_on_disk(present: set[str], target: str) -> bool | None:
	"""Whether the Windows path a link names is on the disk: `None` for one that cannot be mapped (another drive, an unexpanded `%`)."""
	if len(target) < 3 or target[1:3] != ":\\" or "%" in target:
		return None
	if target[0].upper() != "C":
		return None
	return _exists(present, target[3:].replace("\\", "/"))


def check_trim(fat: FatImage, listing: list[str], hives: _Hives, trim: dict) -> dict:
	"""What the trim promised, against the installed disk: no removed file, nothing under a folder the install should not have made, no
	removed registry value, no shortcut whose target is missing and no empty Start menu folder. Every list in the result should be empty."""
	present = {path.casefold() for path in listing}
	files = [entry["path"] for entry in trim["removed"] if entry["path"].casefold() in present]
	folders = [path for path in trim["absent"] if any(item.startswith(path.casefold() + "/") for item in present)]
	values = []
	for record in trim["registry_removed"]:
		for label, path, key in _target(hives, record):
			hive = hives.load(path)
			opened = hive.open_key(key) if hive is not None else None
			if opened is not None and opened.value(record["name"]) is not None:
				values.append({"hive": label, "key": record["key"], "name": record["name"]})
	links, dangling = 0, []
	for path in listing:
		parts = path.split("/")
		if len(parts) < 3 or parts[0].casefold() != PROFILES.casefold() or not path.casefold().endswith(".lnk"):
			continue
		inside = "/".join(parts[2:]).casefold()
		if not inside.startswith(LINK_FOLDERS):
			continue
		links += 1
		found = lnk_read.target(fat.read(path))
		if found and _link_target_on_disk(present, found) is False:
			dangling.append({"link": path, "target": found})
	empty = []
	for folder in fat.list_dirs():
		parts = folder.split("/")
		lowered = folder.casefold()
		if len(parts) < 4 or parts[0].casefold() != PROFILES.casefold() or parts[2].casefold() != "start menu":
			continue
		if parts[-1].casefold() in EMPTY_BY_DESIGN or any(item.startswith(lowered + "/") for item in present):
			continue
		empty.append(folder)
	return {
		"removed_present": files,
		"absent_present": folders,
		"registry_present": values,
		"dangling_links": dangling,
		"empty_folders": empty,
		"links_checked": links,
	}


def trim_problem(trim: dict | None) -> str | None:
	"""The first thing the trim promised that the installed disk does not keep, in words; `None` when it kept all of it."""
	if not trim:
		return None
	if trim["removed_present"]:
		return f"{len(trim['removed_present'])} file(s) the trim leaves off were installed, the first is {trim['removed_present'][0]}"
	if trim["absent_present"]:
		return f"the install made {trim['absent_present'][0]}, which the trim leaves off"
	if trim["registry_present"]:
		first = trim["registry_present"][0]
		count = len(trim["registry_present"])
		return f"{count} registry value(s) the trim leaves off were written, the first is {first['key']} {first['name']}"
	if trim["dangling_links"]:
		first = trim["dangling_links"][0]
		return f"{len(trim['dangling_links'])} shortcut(s) point at a missing file, the first is {first['link']} to {first['target']}"
	if trim["empty_folders"]:
		return f"{len(trim['empty_folders'])} Start menu folder(s) are empty, the first is {trim['empty_folders'][0]}"
	return None


def check_disk(disk: Path, payload: dict, offset: int = PARTITION_OFFSET) -> dict:
	"""Check the installed `disk` against the `payload` manifest. Returns `files`, `registry` and `first_logon` as the report holds them,
	`logs` (the text of `remix.log` and `remix.done`) and `users` (the profiles found). Raises `MtoolsError` for a disk that is not a
	readable FAT32 volume."""
	fat = FatImage(disk, offset)
	listing = fat.list_files()
	hives = _Hives(fat, listing)
	logs = read_logs(fat, listing)
	checked = {
		"files": check_files(fat, listing, payload["install"]["files"]),
		"registry": check_registry(hives, payload["install"]["registry"]),
		"first_logon": first_logon(logs, expected_nonce(payload)),
		"logs": logs,
		"users": [name for name in (hives.first_user(),) if name],
	}
	if payload["install"].get("trim"):
		checked["trim"] = check_trim(fat, listing, hives, payload["install"]["trim"])
	return checked
