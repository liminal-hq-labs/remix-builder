# The remix recipe: load `remix.toml`, validate every key against the schema, resolve defaults (the kit's where it has them), and say
# what the recipe changes. `remix.toml` is the only recipe; there is no chain beyond the kit's defaults.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import copy
import hashlib
import json
import re
import tarfile
import tomllib
from dataclasses import dataclass, replace
from pathlib import Path, PurePosixPath

from . import canonical, hashing, schema
from .errors import EngineError
from .schema import SCALAR_KEYS, TABLE_KEYS, Spec, Table
from .trim import resolve as trimresolve

FILE = "remix.toml"
KIT_FILES = ("kit.json", "base.json", "sources.json", "cab-tree.json", "SHA256SUMS")
# Needs that are not kit `features`: the kit's own facts, which `Kit.features` adds.
FORK_COMMIT = "fork-commit"
WINDOWS_DESTINATION = re.compile(r"[Cc]:\\[^<>:\"|?*\x00-\x1f]+")
TYPE_WORDS = {
	"string": "text",
	"bool": "true or false",
	"int": "a whole number",
	"enum": "one of the listed choices",
	"path": "a path",
	"sha256": "64 lowercase hexadecimal digits",
	"list": "a list",
}


@dataclass(frozen=True)
class Refusal:
	"""A key the engine will not apply, and why."""

	key: str
	code: str
	message: str

	def as_dict(self) -> dict:
		return {"key": self.key, "code": self.code, "message": self.message}

	def line(self) -> str:
		return f"{self.key}: {self.message}"


@dataclass(frozen=True)
class Change:
	"""One thing the recipe changes: the key, its value, what it does in words and where on the disc or install it lands."""

	key: str
	value: object
	words: str
	where: str

	def as_dict(self) -> dict:
		return {"key": self.key, "value": self.value, "words": self.words, "where": self.where}


@dataclass(frozen=True)
class Kit:
	"""The parts of a base kit the recipe needs: identity, features, defaults (`base.json`) and the sources catalogue. `sha256` is the
	tar's SHA-256, or for an unpacked folder the SHA-256 of its `SHA256SUMS`, else of each file's name and SHA-256."""

	kind: str
	features: frozenset[str]
	iso: dict
	fork_commit: str | None
	base: dict
	sha256: str
	sources: dict | None
	cab_tree: dict | None = None


def _read_kit_files(path: Path) -> dict[str, bytes]:
	if path.is_dir():
		return {name: (path / name).read_bytes() for name in KIT_FILES if (path / name).is_file()}
	if path.is_file() and tarfile.is_tarfile(path):
		found = {}
		with tarfile.open(path) as tar:
			for member in tar:
				name = member.name.removeprefix("./")
				if name in KIT_FILES and member.isfile():
					found[name] = tar.extractfile(member).read()
		return found
	raise EngineError("file.missing", f"the kit {path} is not a folder or a tar file", subject=str(path))


def load_kit(path: str | Path) -> Kit:
	"""Read the kit's `kit.json`, `base.json` and (when present) `sources.json` from a folder or a `KIT.tar`."""
	path = Path(path)
	files = _read_kit_files(path)
	for needed in ("kit.json", "base.json"):
		if needed not in files:
			raise EngineError("kit.mismatch", f"the kit {path} has no {needed}", subject=str(path))
	try:
		info = json.loads(files["kit.json"])
		base = json.loads(files["base.json"])
		sources = json.loads(files["sources.json"]) if "sources.json" in files else None
		cab_tree = json.loads(files["cab-tree.json"]) if "cab-tree.json" in files else None
	except ValueError as error:
		raise EngineError("kit.mismatch", f"the kit {path} holds a file that is not JSON: {error}", subject=str(path)) from None
	if path.is_dir():
		digest = hashlib.sha256()
		if "SHA256SUMS" in files:
			digest.update(files["SHA256SUMS"])
		else:
			for name in sorted(files):
				digest.update(f"{name}\0{hashlib.sha256(files[name]).hexdigest()}\n".encode())
		sha256 = digest.hexdigest()
	else:
		sha256 = hashing.sha256_file(path)
	commit = (info.get("fork") or {}).get("commit")
	features = frozenset(info.get("features", ())) | ({FORK_COMMIT} if commit else set())
	catalogue = {entry["id"]: entry for entry in sources["sources"]} if sources else None
	return Kit(info.get("kind", ""), features, info.get("iso", {}), commit, base, sha256, catalogue, cab_tree)


class _Bad(Exception):
	"""A value the schema refuses: `reason` finishes the sentence "key ...", `code` says which kind of refusal."""

	def __init__(self, reason: str, code: str = "key.invalid"):
		super().__init__(reason)
		self.reason = reason
		self.code = code


def _check_path(spec: Spec, value, folder: Path) -> str:
	if not isinstance(value, str) or not value:
		raise _Bad("must be a path, written as text")
	if spec.under:
		parts = PurePosixPath(value).parts
		if "\\" in value or value.startswith("/") or ".." in parts or len(parts) < 2 or parts[0] != spec.under:
			raise _Bad(f"must be a path under {spec.under}/ in the remix folder, written with / (for example {spec.under}/name)")
		target = folder / value
		if not target.resolve().is_relative_to(folder.resolve()):
			raise _Bad(f"{value} leads outside the remix folder")
	else:
		target = Path(value) if Path(value).is_absolute() else folder / value
	if spec.key.startswith("registry.") and not value.lower().endswith(".reg"):
		raise _Bad(f"must name a .reg file, not {value}")
	if not target.is_file():
		raise _Bad(f"names {value}, which is not a file", "file.missing")
	return value


def _check(spec: Spec, value, folder: Path):
	"""The value, checked against `spec`; raises `_Bad` with the reason when it does not fit."""
	kind = spec.type
	if kind == "list":
		if not isinstance(value, list):
			raise _Bad(f"must be {TYPE_WORDS['list']}, not {type(value).__name__}")
		element = replace(spec, type=spec.of or "string", of=None, default=None, min=None)
		checked = [_check(element, item, folder) for item in value]
		if len(set(checked)) != len(checked):
			raise _Bad("names the same item twice")
		return checked
	if kind == "bool":
		if not isinstance(value, bool):
			raise _Bad("must be true or false")
	elif kind == "int":
		if isinstance(value, bool) or not isinstance(value, int):
			raise _Bad("must be a whole number")
		if (spec.min is not None and value < spec.min) or (spec.max is not None and value > spec.max):
			raise _Bad(f"must be from {spec.min} to {spec.max}, not {value}")
	elif kind == "enum":
		if value in spec.unavailable:
			raise _Bad(f'"{value}" is not available: {spec.unavailable[value]}', "key.unsupported")
		if not isinstance(value, str) or value not in spec.choices:
			raise _Bad(f"must be one of {', '.join(spec.choices)}, not {value!r}")
	elif kind == "sha256":
		if not isinstance(value, str) or not re.fullmatch(r"[0-9a-f]{64}", value):
			raise _Bad("must be 64 lowercase hexadecimal digits")
	elif kind == "path":
		return _check_path(spec, value, folder)
	else:
		if not isinstance(value, str):
			raise _Bad("must be text")
		if spec.max is not None and len(value) > spec.max:
			raise _Bad(f"must be at most {spec.max} characters, not {len(value)}")
		if any(ord(char) < 32 for char in value):
			raise _Bad("must not hold control characters")
		if spec.pattern and value and not re.fullmatch(spec.pattern, value):
			raise _Bad(f'"{value}" holds characters it may not (the pattern is {spec.pattern})')
		if spec.key in ("boot.media_title", "boot.setup_name", "boot.live_name"):
			_check_boot_name(value)
	return value


def _check_boot_name(value: str) -> None:
	"""RMX-9's rule, read against the base's own names ("ReactOS (Afterglow) Boot Media" is one): it starts "ReactOS (", has the closing
	bracket, holds printable ASCII and nothing that breaks a quoted `freeldr.ini` value."""
	if not (value.startswith("ReactOS (") and ")" in value[9:] and value.isascii() and value.isprintable() and '"' not in value):
		raise _Bad('must start "ReactOS (", close that bracket, hold printable ASCII and no double quote (RMX-9)')


def _check_bmp(path: Path) -> None:
	header = path.read_bytes()[:34]
	if len(header) < 34 or header[:2] != b"BM":
		raise _Bad(f"{path.name} is not a BMP file")
	if int.from_bytes(header[28:30], "little") != 24 or int.from_bytes(header[30:34], "little") != 0:
		raise _Bad(f"{path.name} must be an uncompressed 24-bit BMP (the front end converts other pictures)")


def _check_destination(value: str) -> None:
	if not WINDOWS_DESTINATION.fullmatch(value):
		raise _Bad("must be a Windows path under C:\\, such as C:\\Quill\\QUILL32.EXE")
	if any(part in ("", ".", "..") or part != part.rstrip(" .") for part in value[3:].split("\\")):
		raise _Bad("must not hold empty, dot or dot-dot parts, or parts that end in a space or a dot")


def _leaves(prefix: str, value):
	"""Every dotted name below `prefix`: a table's keys one level at a time, so a refusal names the key a person wrote."""
	if isinstance(value, dict) and value:
		for name, inner in value.items():
			yield from _leaves(f"{prefix}.{name}", inner)
	else:
		yield prefix


class Resolved:
	"""A validated recipe: every scalar key's value (defaults filled in), each array table's rows, the keys that were refused and the
	needs that could not be checked for want of a kit."""

	def __init__(self, folder, kit, values, defaults, present, rows, refused, unchecked_needs):
		self.folder = folder
		self.kit = kit
		self.values = values
		self.defaults = defaults
		self.present = present
		self.rows = rows
		self.refused = refused
		self.unchecked_needs = unchecked_needs

	def value(self, key: str):
		"""The resolved value of a scalar key."""
		return copy.deepcopy(self.values[key])

	def tables(self, name: str) -> list[dict]:
		"""The rows of an array table, each with its defaults filled in."""
		return copy.deepcopy(self.rows[name])

	def is_default(self, key: str) -> bool:
		return self.values[key] == self.defaults[key]

	def changed(self) -> list[Change]:
		"""Everything not at its default that the recipe says in words, in schema order."""
		changes = []
		for spec in schema.SCALARS:
			if spec.key.startswith("trim."):
				if not self.is_default(spec.key):
					changes.append(Change(spec.key, self.values[spec.key], self._trim_words(spec.key), spec.where))
			elif spec.words and not self.is_default(spec.key):
				changes.append(Change(spec.key, self.values[spec.key], spec.words(self.values[spec.key]), spec.where))
		for table in schema.TABLES:
			rows = self.rows[table.key]
			if rows:
				where = schema.files_where(rows) if table.key == "files" else table.where
				changes.append(Change(table.key, copy.deepcopy(rows), table.words(rows), where))
		return changes

	def _trim_words(self, key: str) -> str:
		"""The sentence for a `[trim]` key: the first one set carries the whole effect, the others say what they add."""
		first = next(name for name in ("trim.profile", "trim.remove", "trim.keep", "trim.files") if not self.is_default(name))
		if key == first:
			return trimresolve.words(trimresolve.Inputs.of(self.value), self.kit)
		value = self.values[key]
		return {
			"trim.remove": f"Also leaves off {', '.join(value)}" if value else "",
			"trim.keep": f"Keeps {', '.join(value)}, which the profile would leave off" if value else "",
			"trim.files": (
				f"Leaves off {len(value)} installed file{'s' if len(value) != 1 else ''} by path; "
				"a removal outside the named groups is not tested, so boot it"
			),
			"trim.profile": f"Uses the {value} profile",
		}[key]

	def document(self, with_base: bool = True) -> dict:
		"""The resolved recipe as nested tables, as `remix.toml` writes it."""
		document: dict = {}
		for key, value in {**self.values, **self.rows}.items():
			if key.startswith("base.") and not with_base:
				continue
			if key.startswith("trim.") and self.is_default(key):
				continue  # a remix that does not trim keeps the recipe hash, and so the nonce and the lock, it had before the keys existed
			node = document
			*path, leaf = key.split(".")
			for part in path:
				node = node.setdefault(part, {})
			node[leaf] = copy.deepcopy(value)
		return document

	def sha256(self) -> str:
		"""The SHA-256 of the canonical JSON of the resolved recipe minus `[base]` (`remix.sha256` in the lock)."""
		return hashlib.sha256(canonical.dumps_bytes(self.document(with_base=False))).hexdigest()

	def scalar_keys(self) -> dict:
		"""Every published scalar key whose value differs from its default, as the lock's `keys` holds them."""
		return {
			spec.key: copy.deepcopy(self.values[spec.key])
			for spec in schema.SCALARS
			if spec.lock == "keys" and not spec.test_only and not self.is_default(spec.key)
		}


def _defaults(kit: Kit | None) -> dict:
	defaults = {spec.key: copy.deepcopy(spec.default) for spec in schema.SCALARS}
	if kit is not None:
		boot = kit.base.get("boot", {})
		entries = boot.get("entries", {})
		defaults["boot.media_title"] = boot.get("title")
		defaults["boot.setup_name"] = entries.get("Setup")
		defaults["boot.live_name"] = entries.get("LiveImg")
		defaults["iso.volume"] = kit.iso.get("volume", defaults["iso.volume"])
	return defaults


class _Collector:
	def __init__(self, folder: Path, kit: Kit | None):
		self.folder = folder
		self.kit = kit
		self.refused: list[Refusal] = []
		self.unchecked: list[dict] = []
		self.present: set[str] = set()
		self.defaults = _defaults(kit)
		self.values = copy.deepcopy(self.defaults)
		self.rows: dict[str, list[dict]] = {table.key: [] for table in schema.TABLES}

	def refuse(self, key: str, code: str, message: str) -> None:
		self.refused.append(Refusal(key, code, message))

	def walk(self, data: dict) -> None:
		for section, body in data.items():
			if section in TABLE_KEYS:
				self.table(section, body)
			elif isinstance(body, dict):
				for name, value in body.items():
					dotted = f"{section}.{name}"
					if dotted in TABLE_KEYS:
						self.table(dotted, value)
					elif dotted in SCALAR_KEYS:
						self.scalar(SCALAR_KEYS[dotted], value)
					else:
						self.unknown(dotted, value)
			else:
				self.unknown(section, body)

	def unknown(self, dotted: str, value) -> None:
		for leaf in _leaves(dotted, value):
			reason = schema.rl_reason(leaf)
			if reason:
				self.refuse(leaf, "key.unsupported", reason)
			elif dotted.split(".")[0] in schema.SECTIONS:
				self.refuse(leaf, "key.invalid", "is not a recipe key")
			else:
				self.refuse(leaf, "key.invalid", "is not a recipe key, and its table is not one of the recipe's")

	def scalar(self, spec: Spec, value) -> None:
		try:
			self.values[spec.key] = _check(spec, value, self.folder)
			self.present.add(spec.key)
		except _Bad as bad:
			self.refuse(spec.key, bad.code, bad.reason)

	def table(self, key: str, rows) -> None:
		table = TABLE_KEYS[key]
		if not isinstance(rows, list) or not all(isinstance(row, dict) for row in rows):
			self.refuse(key, "key.invalid", f"must be written as an array of tables, [[{key}]]")
			return
		checked = []
		for index, row in enumerate(rows):
			resolved = self.row(table, index, row)
			if resolved is not None:
				checked.append(resolved)
		self.unique(table, checked)
		self.rows[key] = checked

	def row(self, table: Table, index: int, row: dict) -> dict | None:
		fields = {spec.key: spec for spec in table.fields}
		ok = True
		out = {}
		for name, value in row.items():
			label = f"{table.key}[{index}].{name}"
			if name not in fields:
				self.refuse(label, "key.invalid", f"is not a field of [[{table.key}]] (the fields are {', '.join(fields)})")
				ok = False
				continue
			try:
				out[name] = _check(fields[name], value, self.folder)
				self.row_rules(table, name, out[name])
			except _Bad as bad:
				self.refuse(label, bad.code, bad.reason)
				ok = False
		for spec in table.fields:
			if spec.key not in out:
				if spec.required:
					self.refuse(f"{table.key}[{index}].{spec.key}", "key.invalid", "is required")
					ok = False
				else:
					out[spec.key] = copy.deepcopy(spec.default)
		if ok:
			self.row_defaults(table, out, index)
		return out if ok else None

	def row_rules(self, table: Table, name: str, value) -> None:
		if table.key == "files" and name == "destination":
			_check_destination(value)
		if table.key == "wallpapers.extra" and name == "source":
			_check_bmp(self.folder / value)

	def row_defaults(self, table: Table, row: dict, index: int) -> None:
		if table.key == "wallpapers.extra" and row["name"] is None:
			row["name"] = PurePosixPath(row["source"]).stem
		if table.key == "components" and row["name"] is None:
			row["name"] = row["id"]
		if table.key == "shortcuts" and row["folder"] and row["place"] != "programs":
			self.refuse(f"shortcuts[{index}].folder", "key.invalid", 'only applies when place is "programs"')

	def unique(self, table: Table, rows: list[dict]) -> None:
		identity = {
			"wallpapers.extra": ("name",),
			"components": ("id",),
			"startup": ("name",),
			"files": ("destination",),
			"shortcuts": ("place", "folder", "name"),
		}.get(table.key)
		seen: set[tuple] = set()
		for index, row in enumerate(rows):
			marker = tuple(str(row[name]).lower() for name in identity or ())
			if identity and marker in seen:
				self.refuse(f"{table.key}[{index}]", "key.invalid", f"repeats an earlier row ({', '.join(identity)} must be different)")
			seen.add(marker)

	def finish(self, data: dict) -> None:
		for spec in schema.SCALARS:
			if spec.required and spec.key not in self.present and not any(r.key == spec.key for r in self.refused):
				self.refuse(
					spec.key, "key.invalid", "is required" + (f' and must be "{spec.choices[0]}"' if spec.key == "recipe.extends" else "")
				)
		self.when_and_published()
		self.needs()
		self.against_kit()
		self.rules()

	def when_and_published(self) -> None:
		for key in sorted(self.present):
			spec = SCALAR_KEYS[key]
			for other, wanted in (spec.when or {}).items():
				if self.values[other] != wanted:
					self.refuse(key, "key.unsupported", f'is only available with {other} = "{wanted}"')
			if spec.test_only and self.values["remix.distribution"] != "private":
				self.refuse(
					key,
					"key.unsupported",
					f'is for the test install CD only, so a "{self.values["remix.distribution"]}" remix cannot set it',
				)

	def needs(self) -> None:
		wanted: list[tuple[str, tuple[str, ...]]] = []
		for spec in schema.SCALARS:
			value = self.values[spec.key]
			if value != self.defaults[spec.key]:
				needs = tuple(dict.fromkeys((*spec.needs, *spec.needs_by_value.get(value if isinstance(value, str) else "", ()))))
				if needs:
					wanted.append((spec.key, needs))
		wanted += [(table.key, table.needs) for table in schema.TABLES if table.needs and self.rows[table.key]]
		for key, needs in wanted:
			if self.kit is None:
				self.unchecked.append({"key": key, "needs": list(needs)})
				continue
			for need in needs:
				if need not in self.kit.features:
					if need == FORK_COMMIT:
						message = "needs a kit built with a fork commit (a kit without one builds only private remixes)"
					else:
						message = f"needs the kit feature `{need}`, which this kit does not have"
					self.refuse(key, "key.unsupported", message)

	def against_kit(self) -> None:
		if self.kit is None:
			return
		if self.values["base.kind"] and self.values["base.kind"] != self.kit.kind:
			self.refuse("base.kind", "base.kind", f"is {self.values['base.kind']} but the kit is for {self.kit.kind or 'no known kind'}")
		iso = self.kit.iso.get("sha256")
		if self.values["base.iso_sha256"] and iso and self.values["base.iso_sha256"] != iso:
			self.refuse("base.iso_sha256", "base.mismatch", f"is {self.values['base.iso_sha256']} but the kit is for the disc {iso}")
		pinned = self.values["base.kit_sha256"]
		if pinned and pinned != self.kit.sha256:
			self.refuse("base.kit_sha256", "kit.mismatch", f"is {pinned} but the kit given has {self.kit.sha256}")

	def rules(self) -> None:
		chosen = self.values["wallpapers.default"]
		if chosen is not None and self.kit is not None:
			names = {row["name"].lower() for row in self.rows["wallpapers.extra"]}
			names |= {entry["name"].lower() for entry in self.kit.base.get("wallpapers", [])}
			if chosen.lower() not in names:
				self.refuse("wallpapers.default", "key.invalid", f'"{chosen}" is neither one of the base wallpapers nor an extra')
		if self.kit is not None and self.kit.sources is not None:
			for source in self.values["sources.include"]:
				if source not in self.kit.sources:
					self.refuse("sources.include", "key.invalid", f'"{source}" is not a source the kit lists')
		trim_keys = {"trim.profile", "trim.remove", "trim.keep", "trim.files"} | {"welcome.tour"}
		if trim_keys & self.present:
			inputs = trimresolve.Inputs.of(self.values.__getitem__)
			for key, code, message in trimresolve.problems(inputs, self.kit, trimresolve.datamod.load()):
				self.refuse(key, code, message)
		if "desktop.hide_icons_for" in self.present and not self.values["desktop.hide_icons"]:
			self.refuse("desktop.hide_icons_for", "key.invalid", "only applies when desktop.hide_icons is true")
		size, chunk = self.values["image.size_mib"], self.values["image.chunk"]
		touched = "image.size_mib" in self.present or "image.chunk" in self.present
		if touched and (size * 1048576) % chunk:
			self.refuse("image.chunk", "key.invalid", f"must divide the image size ({size} MiB) exactly")


def _read(folder: Path) -> dict:
	path = folder / FILE
	if not path.is_file():
		raise EngineError("file.missing", f"there is no {FILE} in {folder}", subject=str(path))
	try:
		return tomllib.loads(path.read_text(encoding="utf-8"))
	except (tomllib.TOMLDecodeError, UnicodeDecodeError) as error:
		raise EngineError("key.invalid", f"{FILE} cannot be read: {error}", subject=str(path)) from None


def load(folder: str | Path, kit: Kit | None = None, strict: bool = True) -> Resolved:
	"""Load and resolve the remix in `folder`. With `strict` (the default) the first refused key raises an `EngineError` naming the key
	and the reason, with the rest in its detail; without it, the refused keys are on the result and the rest still resolves."""
	folder = Path(folder)
	data = _read(folder)
	collector = _Collector(folder, kit)
	collector.walk(data)
	collector.finish(data)
	refused = sorted(collector.refused, key=lambda item: (item.key, item.code))
	if strict and refused:
		first = refused[0]
		rest = "\n  ".join(item.line() for item in refused[1:])
		raise EngineError(first.code, first.line(), detail=rest or None, subject=first.key)
	return Resolved(folder, kit, collector.values, collector.defaults, collector.present, collector.rows, refused, collector.unchecked)
