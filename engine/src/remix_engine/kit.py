# The base kit: the small archive that describes a fork disc exactly (its files, the files inside `reactos.cab`, its themes, wallpapers,
# boot names and registry defaults, its licence inventory and its sources), so a remix can guard every edit and the Rust side can list,
# preview and check without opening the disc. `build` writes it; `open` checks and reads it.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import contextlib
import csv
import hashlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

from . import __version__, cab, canonical, disctree, inventory, isoread, probe, schema
from .errors import EngineError
from .hashing import sha256_file
from .inf import InfError, InfFile
from .log import log
from .work import ensure

SCHEMA = 1
KIND = "afterglow-fork"
FORK_REPOSITORY = "liminal-hq-labs/afterglow-for-reactos"
JSON_FILES = ("kit.json", "disc-tree.json", "cab-tree.json", "base.json", "inventory.json", "sources.json")
NOTICE_NAMES = ("README-AFTERGLOW.txt", "AFTERGLOW-CHANGES.txt")
NOTICE_FOLDER = "LICENSES/"
README_IN_FORK = "docs/disc/README-AFTERGLOW.txt"
INSTALLED_ENTRY = "ReactOS (Afterglow)"  # compiled into the fork's Setup (FORK-DISC.md)
THEMES = "reactos/Resources/Themes/Afterglow/"
WALLPAPERS = "reactos/Web/Wallpaper/"
LIVE_DESKTOP = "Profiles/All Users/Desktop/"
ARCHIVE = re.compile(r"(\.tar(\.\w+)?|\.zip)$")
TREE = re.compile(r"https://github\.com/([^/]+/[^/]+)/tree/([0-9a-f]{40})$")
REG_TYPES = {0x0: "REG_SZ", 0x1: "REG_BINARY", 0x10000: "REG_MULTI_SZ", 0x20000: "REG_EXPAND_SZ", 0x10001: "REG_DWORD", 0x20001: "REG_NONE"}
NOCLOBBER = 0x2


# ---- the extracted disc ---------------------------------------------------------------------------------------------------------------


def tree_path(work: Path, iso_sha256: str) -> Path:
	"""Where the disc's extracted files live: `WORK/extract/<iso sha256>/`, the folder `inventory --iso` also uses."""
	return Path(work) / "extract" / iso_sha256


def extract_disc(iso: Path, work: Path, iso_sha256: str) -> tuple[Path, dict]:
	"""The disc's extracted tree and its `disc-tree.json` document. A tree is reused when `.complete` holds the digest of its listing;
	any other state is deleted and extracted again."""
	ensure(work, "extract")
	tree = tree_path(work, iso_sha256)
	marker = tree.with_name(f"{iso_sha256}.complete")
	if tree.is_dir() and marker.is_file():
		document = disctree.document(tree)
		if hashlib.sha256(canonical.dumps_bytes(document)).hexdigest() == marker.read_text().strip():
			return tree, document
		log("kit", f"{tree} does not match its marker; extracting again")
	marker.unlink(missing_ok=True)
	isoread.remove_tree(tree)
	log("kit", f"extracting {iso.name} into {tree}")
	isoread.extract_tree(iso, tree)
	document = disctree.document(tree)
	marker.write_text(hashlib.sha256(canonical.dumps_bytes(document)).hexdigest() + "\n")
	return tree, document


def cabinet_tree(tree: Path, disc: dict, work: Path, iso_sha256: str) -> dict:
	"""`cab-tree.json`, cached beside the extracted tree under the cabinet's and the INF's digests."""
	by_path = {entry["path"]: entry["sha256"] for entry in disc["files"]}
	if "i386/reactos.cab" not in by_path or "i386/reactos.inf" not in by_path:
		raise EngineError("kit.mismatch", "the disc has no i386/reactos.cab with its reactos.inf", subject="i386/reactos.cab")
	cache = work / "extract" / f"{iso_sha256}.cab-tree-{by_path['i386/reactos.cab'][:16]}-{by_path['i386/reactos.inf'][:16]}.json"
	if cache.is_file():
		return json.loads(cache.read_text())
	log("kit", "reading reactos.cab")
	document = cab.tree_document(tree / "i386/reactos.cab", (tree / "i386/reactos.inf").read_bytes(), digest=by_path["i386/reactos.cab"])
	cache.write_bytes(canonical.dumps_bytes(document))
	return document


# ---- base.json ------------------------------------------------------------------------------------------------------------------------


def _ini(data: bytes, section: str) -> dict[str, str]:
	"""The `name=value` lines of one section of an INI file, names without case."""
	try:
		lines = InfFile(data).section_lines(section)
	except InfError:
		return {}
	found = {}
	for line in lines:
		name, separator, value = line.partition("=")
		if separator and not line.lstrip().startswith(";") and name.strip():
			found[name.strip().lower()] = value.strip()
	return found


def _boot(freeldr: bytes) -> dict:
	"""The boot menu's title and entries. The entries above the `==` line are the ones people see; the debug ones below it are left out."""
	entries = {}
	try:
		lines = InfFile(freeldr).section_lines("Operating Systems")
	except InfError:
		lines = []
	for line in lines:
		if line.strip().startswith("=="):
			break
		name, separator, value = line.partition("=")
		if separator and not line.lstrip().startswith((";", "#")) and name.strip():
			entries[name.strip()] = value.strip().strip('"')
	title = _ini(freeldr, "Display").get("titletext", "")
	return {"title": title, "entries": entries, "installed_entry": INSTALLED_ENTRY}


def _themes(tree: Path, paths: list[str], by_path: dict[str, str]) -> tuple[list[dict], str | None]:
	themes = []
	styles = []
	for path in paths:
		if not (path.startswith(THEMES) and path.lower().endswith(".theme") and "/" not in path[len(THEMES) :]):
			continue
		data = (tree / path).read_bytes()
		desktop = _ini(data, "Control Panel\\Desktop")
		visual = _ini(data, "VisualStyles")
		wallpaper = desktop.get("wallpaper")
		if visual.get("path"):
			styles.append(visual["path"])
		themes.append(
			{
				"id": Path(path).stem,
				"file": path,
				"install_path": "%WINDIR%\\" + path.removeprefix("reactos/").replace("/", "\\"),
				"color_style": visual.get("colorstyle"),
				"wallpaper": wallpaper.replace("\\", "/").rsplit("/", 1)[-1] if wallpaper else None,
				"sha256": by_path[path],
			}
		)
	themes.sort(key=lambda theme: theme["id"].encode())
	return themes, (Counter(styles).most_common(1)[0][0] if styles else None)


def _registry(data: bytes) -> list[dict]:
	"""From `registry.inf`'s `[AddReg]` sections, every value the schema's keys own, in the schema's order and spelling."""
	wanted = {(root.upper(), key.lower(), name.lower()): (root, key, name) for root, key, name in schema.registry_targets()}
	found: dict[tuple[str, str, str], dict] = {}
	inf = InfFile(data)
	inside = False
	for line, _ in inf.lines:
		text = line.strip()
		if text.startswith("["):
			inside = text.lower().startswith("[addreg]")
			continue
		if not inside or not text or text.startswith(";"):
			continue
		cells = [cell.strip() for cell in next(csv.reader([text], skipinitialspace=True))]
		if len(cells) < 4:
			continue
		target = (cells[0].upper(), cells[1].lower(), cells[2].lower())
		if target not in wanted:
			continue
		try:
			flags = int(cells[3] or "0", 0)
		except ValueError:
			continue
		if flags & NOCLOBBER and target in found:
			continue
		kind = REG_TYPES.get(flags & 0x30001, "REG_SZ")
		value = cells[4] if len(cells) > 4 else ""
		if kind == "REG_DWORD":
			with contextlib.suppress(ValueError):
				value = str(int(value, 0))
		root, key, name = wanted[target]
		found[target] = {"root": root, "key": key, "name": name, "type": kind, "data": value}
	return [found[target] for target in wanted if target in found]


def base_document(tree: Path, disc: dict) -> dict:
	"""`base.json`: the base's defaults as data."""
	by_path = {entry["path"]: entry["sha256"] for entry in disc["files"]}
	paths = sorted(by_path, key=lambda path: path.encode())
	lower = {path.lower(): path for path in paths}

	def need(name: str) -> bytes:
		if name.lower() not in lower:
			raise EngineError("kit.mismatch", f"the disc has no {name}", subject=name)
		return (tree / lower[name.lower()]).read_bytes()

	themes, default_theme = _themes(tree, paths, by_path)
	wallpapers = [
		{"name": Path(path).stem, "file": path[len(WALLPAPERS) :], "live_path": path, "sha256": by_path[path]}
		for path in paths
		if path.startswith(WALLPAPERS) and "/" not in path[len(WALLPAPERS) :]
	]
	rows, directories = cab.inf_rows(need("i386/reactos.inf"))
	return {
		"schema": SCHEMA,
		"themes": themes,
		"default_theme": default_theme,
		"wallpapers": wallpapers,
		"boot": _boot(need("freeldr.ini")),
		"live_links": [
			{"path": path, "sha256": by_path[path]} for path in paths if path.startswith(LIVE_DESKTOP) and path.lower().endswith(".lnk")
		],
		"registry": _registry(need("i386/registry.inf")),
		"dir_ids": {str(number): value for number, value in sorted(directories.items())},
	}


# ---- sources.json ---------------------------------------------------------------------------------------------------------------------


def _source(component: dict, source_id: str, name: str | None = None) -> dict:
	"""A catalogue entry for a component: a pinned commit becomes its archive, a release archive stays as it is, anything else is listed
	but never fetched."""
	url = component["source"]
	pinned = TREE.match(url)
	if pinned:
		url = f"https://github.com/{pinned.group(1)}/archive/{pinned.group(2)}.tar.gz"
	return {
		"id": source_id,
		"name": name or component["name"],
		"url": url,
		"sha256": None,
		"size": None,
		"licence": component["licence"],
		"covers": [component["id"]],
		"fetchable": bool(pinned or ARCHIVE.search(url)),
	}


def sources_document(base_inventory: dict, fork_commit: str | None) -> dict:
	by_id = {component["id"]: component for component in base_inventory["components"]}
	catalogue = []
	for component_id, source_id, name in (
		("reactos", "reactos", None),
		("afterglow-fork", "afterglow-for-reactos", "Afterglow for ReactOS (the fork)"),
		("afterglow-themes", "afterglow-themes", None),
		("afterglow-savers", "afterglow-savers", None),
		("afterglow-porchlight", "afterglow-porchlight", None),
		("afterfetch", "afterfetch", None),
		("wine-gecko", "wine-gecko", None),
		("winevdm", "winevdm", None),
	):
		if component_id in by_id and (component_id != "afterglow-fork" or fork_commit):
			catalogue.append(_source(by_id[component_id], source_id, name))
	catalogue.append(
		{
			"id": "remix-folder",
			"name": "The remix folder",
			"url": None,
			"sha256": None,
			"size": None,
			"licence": "as declared by the remix",
			"covers": ["remix"],
			"fetchable": False,
		}
	)
	return {"schema": SCHEMA, "sources": catalogue}


def measure_sources(document: dict, work: Path, yes: bool, opener=urllib.request.urlopen, ask=input) -> dict:
	"""Download each fetchable source into `WORK/sources/` and fill its `sha256` and `size`, after listing every URL and asking."""
	wanted = [entry for entry in document["sources"] if entry["fetchable"] and entry["url"]]
	for entry in wanted:
		log("kit", f"would download {entry['url']}")
	if not yes:
		if not sys.stdin.isatty():
			print("remix-engine kit: --measure-sources downloads files; pass --yes to agree when not on a terminal", file=sys.stderr)
			raise SystemExit(2)
		if ask(f"Download {len(wanted)} source(s) from the addresses above? [y/N] ").strip().lower() not in ("y", "yes"):
			print("remix-engine kit: nothing downloaded", file=sys.stderr)
			raise SystemExit(1)
	folder = ensure(work, "sources")
	for entry in wanted:
		part = folder / f"{entry['id']}.part"
		hasher = hashlib.sha256()
		size = 0
		with opener(entry["url"], timeout=60) as response, part.open("wb") as target:
			for block in iter(lambda: response.read(1 << 20), b""):
				hasher.update(block)
				target.write(block)
				size += len(block)
		entry["sha256"], entry["size"] = hasher.hexdigest(), size
		os.replace(part, folder / entry["sha256"])
		log("kit", f"{entry['id']}: {size} bytes, {entry['sha256']}")
	return document


# ---- the fork's checkout --------------------------------------------------------------------------------------------------------------


def check_fork(fork: Path, commit: str, disc_readme: bytes) -> str:
	"""`readme` when the disc's README equals the fork's at `commit`; else `kit.mismatch` naming the file."""
	if shutil.which("git") is None:
		raise EngineError("tool.missing", "git is not installed; it reads the fork's checkout", subject="git")
	done = subprocess.run(["git", "-C", str(fork), "show", f"{commit}:{README_IN_FORK}"], capture_output=True, check=False)
	if done.returncode != 0:
		raise EngineError("kit.mismatch", f"the fork checkout {fork} has no {README_IN_FORK} at {commit}", subject=README_IN_FORK)
	if done.stdout != disc_readme:
		raise EngineError("kit.mismatch", f"README-AFTERGLOW.txt on the disc is not {README_IN_FORK} at {commit}", subject=README_IN_FORK)
	return "readme"


# ---- the tar --------------------------------------------------------------------------------------------------------------------------


def sums_text(files: dict[str, bytes]) -> bytes:
	lines = [f"{hashlib.sha256(files[name]).hexdigest()}  {name}" for name in sorted(files, key=str.encode)]
	return ("\n".join(lines) + "\n").encode()


def write_tar(path: Path, files: dict[str, bytes]) -> None:
	"""A reproducible tar of `files` plus their `SHA256SUMS`: sorted names, folders 0755 and files 0644, owner 0, no names, time 0."""
	members = dict(files)
	members["SHA256SUMS"] = sums_text(files)
	folders = {parent.as_posix() for name in members for parent in Path(name).parents if parent.as_posix() != "."}
	names = sorted([*members, *folders], key=str.encode)
	path = Path(path)
	part = path.with_name(path.name + ".part")
	with tarfile.open(part, "w", format=tarfile.USTAR_FORMAT) as tar:
		for name in names:
			info = tarfile.TarInfo(name)
			info.uid = info.gid = info.mtime = 0
			info.uname = info.gname = ""
			if name in members:
				info.size, info.mode = len(members[name]), 0o644
				tar.addfile(info, io.BytesIO(members[name]))
			else:
				info.type, info.mode = tarfile.DIRTYPE, 0o755
				tar.addfile(info)
	os.replace(part, path)


# ---- building -------------------------------------------------------------------------------------------------------------------------


def build(
	iso: Path,
	out: Path,
	work: Path,
	fork: Path | None = None,
	fork_commit: str | None = None,
	measure: bool = False,
	yes: bool = False,
) -> Path:
	"""Write the kit for a fork disc to `out` and return it."""
	iso = Path(iso)
	if fork is not None and not fork_commit:
		raise EngineError("kit.mismatch", "--fork needs --fork-commit, the commit the disc was built from", subject=str(fork))
	with tempfile.TemporaryDirectory(dir=ensure(work, "stage"), prefix="probe-") as scratch:  # probe's three files are not the tree
		described = probe.probe(iso, Path(scratch))
	if described["kind"] != KIND:
		raise EngineError("base.kind", f"{iso.name} is not an Afterglow fork disc ({described['kind']})", subject=str(iso))
	sha = described["iso"]["sha256"]
	tree, disc = extract_disc(iso, work, sha)
	cabinet = cabinet_tree(tree, disc, work, sha)
	base = base_document(tree, disc)
	checked = "none"
	if fork is not None:
		checked = check_fork(Path(fork), fork_commit, (tree / "README-AFTERGLOW.txt").read_bytes())
	table = inventory.load_table()
	tools = {
		name: version
		for name, version in (
			("xorriso", cab.tool_version("xorriso", "-version")),
			("gcab", cab.tool_version("gcab", "--version")),
			("cabextract", cab.tool_version("cabextract", "--version")),
		)
		if version
	}
	tools["cab_read_with"] = cab.READER
	info = {
		"schema": SCHEMA,
		"kind": KIND,
		"iso": {k: described["iso"][k] for k in ("sha256", "size", "volume", "publisher")} | {"file_name": iso.name},
		"fork": {"repository": FORK_REPOSITORY, "commit": fork_commit or None, "checked": checked},
		"reactos": {"tag": table["reactos"]["tag"], "commit": table["reactos"]["commit"]},
		"features": described["features"],
		"engine": {"name": "remix-engine", "version": __version__},
		"tools": tools,
	}
	with tempfile.TemporaryDirectory(dir=ensure(work, "stage"), prefix="kit-") as staging:
		canonical.write(Path(staging) / "kit.json", info)
		base_inventory = inventory.base(Path(staging), fork, disc, cabinet)
	problems = inventory.coverage(base_inventory, disc, cabinet)
	if problems:
		log("kit", f"the licence inventory leaves {len(problems)} path(s) uncovered, such as {problems[0]}")
	sources = sources_document(base_inventory, fork_commit)
	if measure:
		sources = measure_sources(sources, work, yes)
	files = {
		"kit.json": canonical.dumps_bytes(info),
		"disc-tree.json": canonical.dumps_bytes(disc),
		"cab-tree.json": canonical.dumps_bytes(cabinet),
		"base.json": canonical.dumps_bytes(base),
		"inventory.json": canonical.dumps_bytes(base_inventory),
		"sources.json": canonical.dumps_bytes(sources),
	}
	for entry in disc["files"]:
		path = entry["path"]
		if path in NOTICE_NAMES or path.startswith(NOTICE_FOLDER):
			files[f"notices/{path}"] = (tree / path).read_bytes()
	Path(out).parent.mkdir(parents=True, exist_ok=True)
	write_tar(Path(out), files)
	log("kit", f"wrote {out} ({Path(out).stat().st_size} bytes)")
	return Path(out)


# ---- reading --------------------------------------------------------------------------------------------------------------------------


@dataclass(frozen=True)
class Kit:
	"""A kit that has passed its own checksums. `sha256` is the tar's."""

	path: Path
	sha256: str
	json: dict
	disc_tree: dict
	cab_tree: dict
	base: dict
	inventory: dict
	sources: dict
	notices: dict[str, bytes]

	def notice(self, name: str) -> bytes:
		"""A notice as the disc holds it: `README-AFTERGLOW.txt`, `AFTERGLOW-CHANGES.txt` or `LICENSES/NAME`."""
		if name not in self.notices:
			raise EngineError("file.missing", f"the kit has no notice {name}", subject=name)
		return self.notices[name]


def _read_members(path: Path) -> dict[str, bytes]:
	files = {}
	try:
		with tarfile.open(path) as tar:
			for member in tar:
				name = member.name.removeprefix("./").rstrip("/")
				if member.isdir():
					continue
				if not member.isfile() or name.startswith("/") or ".." in Path(name).parts:
					raise EngineError("kit.mismatch", f"the kit {path} holds {member.name}, which is not a plain file", subject=str(path))
				files[name] = tar.extractfile(member).read()
	except tarfile.TarError as error:
		raise EngineError("kit.mismatch", f"{path} is not a kit tar: {error}", subject=str(path)) from None
	return files


def open(path: str | Path) -> Kit:  # noqa: A001 - the name is the interface (`kit.open`)
	"""Read a kit. Every file is checked against `SHA256SUMS` first, and `kit.json`'s `schema` must be 1."""
	path = Path(path)
	if not path.is_file():
		raise EngineError("file.missing", f"the kit {path} is not a file", subject=str(path))
	files = _read_members(path)
	if "SHA256SUMS" not in files:
		raise EngineError("kit.mismatch", f"the kit {path} has no SHA256SUMS", subject=str(path))
	listed = {}
	for line in files["SHA256SUMS"].decode(errors="replace").splitlines():
		digest, separator, name = line.partition("  ")
		if not separator or len(digest) != 64:
			raise EngineError("kit.mismatch", f"the kit {path} has a SHA256SUMS line that is not sha256sum format", subject=str(path))
		listed[name] = digest
	others = {name for name in files if name != "SHA256SUMS"}
	if others != set(listed):
		odd = sorted(others ^ set(listed))[0]
		raise EngineError("kit.mismatch", f"the kit {path} and its SHA256SUMS disagree about {odd}", subject=odd)
	for name in sorted(others):
		if hashlib.sha256(files[name]).hexdigest() != listed[name]:
			raise EngineError("kit.mismatch", f"{name} in the kit {path} does not match SHA256SUMS", subject=name)
	documents = {}
	for name in JSON_FILES:
		if name not in files:
			raise EngineError("kit.mismatch", f"the kit {path} has no {name}", subject=name)
		try:
			documents[name] = json.loads(files[name])
		except ValueError as error:
			raise EngineError("kit.mismatch", f"{name} in the kit {path} is not JSON: {error}", subject=name) from None
	if documents["kit.json"].get("schema") != SCHEMA:
		raise EngineError(
			"kit.mismatch", f"the kit {path} has schema {documents['kit.json'].get('schema')!r}, not {SCHEMA}", subject="kit.json"
		)
	notices = {name.removeprefix("notices/"): data for name, data in files.items() if name.startswith("notices/")}
	return Kit(
		path,
		sha256_file(path),
		documents["kit.json"],
		documents["disc-tree.json"],
		documents["cab-tree.json"],
		documents["base.json"],
		documents["inventory.json"],
		documents["sources.json"],
		notices,
	)
