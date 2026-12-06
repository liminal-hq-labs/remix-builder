# The trim data: the groups of files a remix can leave off the installed system and the lines of the disc's INFs that go with each, read
# from `data/trim/afterglow-fork.toml`. Checked on load, so a bad data file stops the build with `trim.unknown` before anything is written.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import fnmatch
import hashlib
import re
import tomllib
from dataclasses import dataclass, field
from importlib import resources
from pathlib import Path

from ..errors import EngineError

NAME = "afterglow-fork.toml"
ID = re.compile(r"[a-z][a-z0-9-]*")
# Licence texts and notices that every disc keeps, whatever a group says (directory 1 of `reactos.inf`: the installation folder).
LICENCE_FILES = (
	"COPYING",
	"COPYING.LIB",
	"COPYING3",
	"COPYING3.LIB",
	"COPYING.ARM",
	"CREDITS",
	"THIRD-PARTY.txt",
	"LICENSE-APACHE",
	"LICENSE-MIT",
	"OFL.txt",
	"README-AFTERGLOW.txt",
	"AFTERGLOW-CHANGES.txt",
	"readme.txt",
)


@dataclass(frozen=True)
class Entry:
	"""A `[SourceFiles]` entry: the file's name and the directory id `reactos.inf` gives it."""

	name: str
	dir_id: int

	@property
	def key(self) -> tuple[str, int]:
		return self.name.casefold(), self.dir_id

	def text(self) -> str:
		return f"{self.name}={self.dir_id}"


@dataclass(frozen=True)
class Shortcut:
	"""One line of a shortcut INF, by file, section and exact text."""

	inf: str
	section: str
	line: str


@dataclass(frozen=True)
class Folder:
	"""One `[ShortcutFolders]` line, by file and exact text."""

	inf: str
	line: str


@dataclass(frozen=True)
class Group:
	id: str
	title: str
	summary: str
	user: bool
	needs: tuple[str, ...]
	addon: bool
	component: str
	files: tuple[Entry, ...]
	absent_after_install: tuple[str, ...]
	shortcuts: tuple[Shortcut, ...]
	shortcut_folders: tuple[Folder, ...]
	registry: tuple[str, ...]
	syssetup: tuple[str, ...]
	installed_bytes: int
	parts_bytes: int
	disc_bytes: int
	allow: tuple[str, ...] = ()


@dataclass(frozen=True)
class Profile:
	id: str
	title: str
	summary: str
	groups: tuple[str, ...]


@dataclass(frozen=True)
class Data:
	base_kind: str
	measured_on: str
	protected: tuple[str, ...]
	profiles: dict[str, Profile]
	groups: dict[str, Group]
	sha256: str = field(default="")

	def user_groups(self) -> tuple[str, ...]:
		return tuple(sorted(group.id for group in self.groups.values() if group.user))

	def is_protected(self, name: str) -> bool:
		"""Whether `name` (a file name, without case) is a licence text or one of the data's protected names."""
		lowered = name.casefold()
		if lowered in {item.casefold() for item in LICENCE_FILES}:
			return True
		return any(fnmatch.fnmatchcase(lowered, pattern.casefold()) for pattern in self.protected)


def _fail(where: str, message: str) -> EngineError:
	return EngineError("trim.unknown", f"the trim data {where}: {message}", subject=where)


def _list(table: dict, key: str, where: str, kind=str) -> tuple:
	value = table.get(key, [])
	if not isinstance(value, list) or not all(isinstance(item, kind) for item in value):
		raise _fail(where, f"{key} must be a list of {kind.__name__}")
	return tuple(value)


def _entry(text: str, where: str) -> Entry:
	name, _, number = text.rpartition("=")
	if not name or not number.isdigit():
		raise _fail(where, f"{text!r} is not `name=directory id`")
	return Entry(name, int(number))


def _group(table: dict) -> Group:
	identifier = table.get("id")
	if not isinstance(identifier, str) or not ID.fullmatch(identifier):
		raise _fail("group", f"{identifier!r} is not a group id")
	where = f"group {identifier}"
	for key in ("title", "summary", "component"):
		if not isinstance(table.get(key), str) or not table[key]:
			raise _fail(where, f"{key} is missing")
	numbers = {}
	for key in ("installed_bytes", "parts_bytes", "disc_bytes"):
		value = table.get(key, 0)
		if isinstance(value, bool) or not isinstance(value, int) or value < 0:
			raise _fail(where, f"{key} must be a whole number of bytes")
		numbers[key] = value
	files = tuple(_entry(text, where) for text in _list(table, "files", where))
	if not files:
		raise _fail(where, "it names no files")
	if len({entry.key for entry in files}) != len(files):
		raise _fail(where, "it names a file twice")
	shortcuts = []
	for row in table.get("shortcuts", []):
		if not isinstance(row, dict) or not all(isinstance(row.get(key), str) for key in ("inf", "section", "line")):
			raise _fail(where, "a shortcut needs inf, section and line")
		shortcuts.append(Shortcut(row["inf"], row["section"], row["line"]))
	folders = []
	for row in table.get("shortcut_folders", []):
		if not isinstance(row, dict) or not all(isinstance(row.get(key), str) for key in ("inf", "line")):
			raise _fail(where, "a shortcut folder needs inf and line")
		folders.append(Folder(row["inf"], row["line"]))
	return Group(
		id=identifier,
		title=table["title"],
		summary=table["summary"],
		user=bool(table.get("user", True)),
		needs=_list(table, "needs", where),
		addon=bool(table.get("addon", False)),
		component=table["component"],
		files=files,
		absent_after_install=_list(table, "absent_after_install", where),
		shortcuts=tuple(shortcuts),
		shortcut_folders=tuple(folders),
		registry=_list(table, "registry", where),
		syssetup=_list(table, "syssetup", where),
		allow=_list(table, "allow", where),
		**numbers,
	)


def parse(raw: bytes) -> Data:
	"""The data in `raw` (a TOML document), checked: unique ids, profiles that name known groups, no group that reaches a protected
	file, no file in two groups."""
	try:
		document = tomllib.loads(raw.decode("utf-8"))
	except (tomllib.TOMLDecodeError, UnicodeDecodeError) as error:
		raise _fail(NAME, f"cannot be read: {error}") from None
	header = document.get("data")
	if not isinstance(header, dict) or not isinstance(header.get("base_kind"), str) or not isinstance(header.get("measured_on"), str):
		raise _fail("data", "needs base_kind and measured_on")
	groups: dict[str, Group] = {}
	for table in document.get("group", []):
		group = _group(table)
		if group.id in groups:
			raise _fail(f"group {group.id}", "it is defined twice")
		groups[group.id] = group
	profiles: dict[str, Profile] = {}
	for table in document.get("profile", []):
		identifier = table.get("id")
		if not isinstance(identifier, str) or not ID.fullmatch(identifier) or identifier == "full" or identifier in profiles:
			raise _fail("profile", f"{identifier!r} is not a usable profile id")
		members = _list(table, "groups", f"profile {identifier}")
		for member in members:
			if member not in groups or not groups[member].user:
				raise _fail(f"profile {identifier}", f"{member!r} is not a group a profile may name")
		profiles[identifier] = Profile(identifier, str(table.get("title", identifier)), str(table.get("summary", "")), members)
	data = Data(
		base_kind=header["base_kind"],
		measured_on=header["measured_on"],
		protected=_list(header, "protected", "data"),
		profiles=profiles,
		groups=groups,
		sha256=hashlib.sha256(raw).hexdigest(),
	)
	owner: dict[tuple[str, int], str] = {}
	for group in groups.values():
		for entry in group.files:
			if data.is_protected(entry.name):
				raise EngineError("trim.protected", f"group {group.id} names {entry.name}, which must stay", subject=entry.name)
			if entry.key in owner:
				raise _fail(f"group {group.id}", f"{entry.text()} is also in group {owner[entry.key]}")
			owner[entry.key] = group.id
	return data


_cache: dict[str, Data] = {}


def load(path: Path | None = None) -> Data:
	"""The engine's trim data, or the file at `path` (for tests)."""
	if path is not None:
		return parse(Path(path).read_bytes())
	if NAME not in _cache:
		with resources.files("remix_engine").joinpath("data", "trim", NAME).open("rb") as handle:
			_cache[NAME] = parse(handle.read())
	return _cache[NAME]
