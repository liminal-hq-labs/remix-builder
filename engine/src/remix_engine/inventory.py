# The licence inventory of the fork disc: every component, its licence, its texts, its source and the paths it covers, so that every
# file on the disc and in `reactos.cab` belongs to exactly one component (`LIC-UNKNOWN`). `base` builds the disc's part from the kit's
# trees and, when given, the fork's checkout (read with `git show`, never checked out); `with_remix` adds the remix's own files.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import copy
import hashlib
import json
import re
import shutil
import subprocess
import tarfile
import tomllib
from collections import defaultdict
from functools import cache
from importlib import resources
from pathlib import Path, PureWindowsPath

from . import canonical
from .errors import EngineError
from .hashing import sha256_file
from .inf import InfFile
from .trim import resolve as trimresolve
from .work import ensure

SCHEMA = 1
INSTALLED = "C:/ReactOS"
INSTALLED_DRIVE = "C:"
UNDECLARED_GROUP = "Your files (licence not declared)"
TREE_FILES = ("kit.json", "disc-tree.json", "cab-tree.json", "base.json", "sources.json")
FORK_FILES = {
	"provenance": "assets/afterglow/art-provenance.json",
	"savers": "assets/afterglow/savers.toml",
	"fonts": "assets/afterglow/fonts.toml",
	"optional": "assets/afterglow/optional.toml",
}
APPS_FILE = "assets/afterglow/apps.toml"
EXACT, SINGLE, DEEP = 2, 1, 0
FOUND = 3  # a path found by name or hash is the most specific there is


# ---- the kit's files ----------------------------------------------------------------------------------------------------------------


def read_kit(kit: str | Path) -> dict[str, bytes]:
	"""The kit's `kit.json`, `disc-tree.json` and `cab-tree.json` (those present) from a folder or a `KIT.tar`."""
	path = Path(kit)
	if path.is_dir():
		return {name: (path / name).read_bytes() for name in TREE_FILES if (path / name).is_file()}
	if path.is_file() and tarfile.is_tarfile(path):
		found: dict[str, bytes] = {}
		with tarfile.open(path) as tar:
			for member in tar:
				name = member.name.removeprefix("./")
				if name in TREE_FILES and member.isfile():
					found[name] = tar.extractfile(member).read()
		return found
	raise EngineError("file.missing", f"the kit {path} is not a folder or a tar file", subject=str(path))


def _json(files: dict[str, bytes], name: str, kit) -> dict:
	if name not in files:
		raise EngineError("kit.mismatch", f"the kit {kit} has no {name}", subject=str(kit))
	try:
		return json.loads(files[name])
	except ValueError as error:
		raise EngineError("kit.mismatch", f"the kit {kit} holds a {name} that is not JSON: {error}", subject=str(kit)) from None


# ---- the cabinet listing (until the kit writes cab-tree.json itself, WP-RMX-2) --------------------------------------------------------


def cab_tree(cabinet: Path, inf: bytes, work: Path) -> dict:
	"""`cab-tree.json` for a cabinet and its sibling `reactos.inf`: `cabextract -l` for the listing, one `cabextract -p` stream split by
	size for the hashes (so nothing is extracted), the directories from the INF. Cached in the work folder by the cabinet's SHA-256."""
	if shutil.which("cabextract") is None:
		raise EngineError("tool.missing", "cabextract is not installed; it lists the cabinet", subject="cabextract")
	digest = sha256_file(cabinet)
	cache = ensure(work, "extract", digest) / "cab-tree.json"
	if cache.is_file():
		return json.loads(cache.read_text())
	listing = subprocess.run(["cabextract", "-l", str(cabinet)], capture_output=True, text=True, errors="replace", check=False)
	members = []
	for line in listing.stdout.splitlines():
		parts = [part.strip() for part in line.split("|")]
		if len(parts) == 3 and parts[0].isdigit():
			members.append((parts[2], int(parts[0])))
	file = InfFile(inf)
	directories = {}
	for line in file.section_lines("Directories"):
		number, _, value = line.partition("=")
		if number.strip().isdigit():
			directories[int(number)] = value.strip().strip('"').replace("\\", "/").strip("/")
	rows = []
	for line in file.section_lines("SourceFiles"):
		name, _, number = line.partition("=")
		if name.strip() and number.strip().isdigit():
			rows.append((name.strip(), int(number)))
	if [name for name, _ in members] != [name for name, _ in rows]:
		raise EngineError("kit.mismatch", f"{cabinet.name} and its reactos.inf list different files", subject=str(cabinet))
	files = []
	with subprocess.Popen(["cabextract", "-q", "-p", str(cabinet)], stdout=subprocess.PIPE) as stream:
		for (name, size), (_, dir_id) in zip(members, rows, strict=True):
			hasher = hashlib.sha256()
			left = size
			while left:
				block = stream.stdout.read(min(left, 1 << 20))
				if not block:
					raise EngineError("kit.mismatch", f"{cabinet.name} ended inside {name}", subject=str(cabinet))
				hasher.update(block)
				left -= len(block)
			files.append({"name": name, "dir_id": dir_id, "dir": directories.get(dir_id, ""), "size": size, "sha256": hasher.hexdigest()})
	document = {"schema": 1, "cabinet": "i386/reactos.cab", "sha256": digest, "files": files}
	cache.write_bytes(canonical.dumps_bytes(document))
	return document


# ---- globs ----------------------------------------------------------------------------------------------------------------------------


@cache
def _regex(pattern: str) -> re.Pattern:
	out = []
	index = 0
	while index < len(pattern):
		char = pattern[index]
		if pattern.startswith("**", index):
			out.append(".*")
			index += 2
			continue
		out.append("[^/]*" if char == "*" else "[^/]" if char == "?" else re.escape(char))
		index += 1
	return re.compile("".join(out), re.IGNORECASE | re.DOTALL)


def matches(pattern: str, path: str) -> bool:
	"""Whether a glob covers a path: `*` stays inside a folder, `**` crosses folders, case is ignored."""
	return _regex(pattern).fullmatch(path) is not None


def _rank(pattern: str) -> tuple[int, int]:
	"""How specific a glob is: no wildcard beats `*` only beats `**`, then the longer literal text wins."""
	literal = len(re.sub(r"[*?]", "", pattern))
	if "*" not in pattern and "?" not in pattern:
		return EXACT, literal
	return (DEEP if "**" in pattern else SINGLE), literal


def _score(component: dict, path: str) -> tuple[int, int] | None:
	"""The best rank among the component's globs that cover the path, or `None`."""
	ranks = [_rank(pattern) for pattern in component["paths"] if matches(pattern, path)]
	return max(ranks) if ranks else None


# ---- the trees as paths ---------------------------------------------------------------------------------------------------------------


def installed_path(entry: dict) -> str:
	"""A `cab-tree.json` entry's installed path: `C:/ReactOS/` plus its directory and name."""
	return "/".join(part for part in (INSTALLED, entry["dir"], entry["name"]) if part)


def _all_paths(disc_tree: dict, cab_tree_doc: dict) -> list[tuple[str, str]]:
	"""Every `(path, sha256)` the inventory must cover: the disc's files, then the cabinet's as installed paths."""
	return [(entry["path"], entry["sha256"]) for entry in disc_tree["files"]] + [
		(installed_path(entry), entry["sha256"]) for entry in cab_tree_doc["files"]
	]


# ---- the table and the checkout -------------------------------------------------------------------------------------------------------


def load_table() -> dict:
	"""`data/fork-components.toml`, the table valid for the proxy disc."""
	with resources.files("remix_engine").joinpath("data", "fork-components.toml").open("rb") as handle:
		return tomllib.load(handle)


def _git_show(fork: Path, commit: str, path: str, required: bool = True) -> bytes | None:
	if shutil.which("git") is None:
		raise EngineError("tool.missing", "git is not installed; it reads the fork's checkout", subject="git")
	done = subprocess.run(["git", "-C", str(fork), "show", f"{commit}:{path}"], capture_output=True, check=False)
	if done.returncode != 0:
		if required:
			raise EngineError("kit.mismatch", f"the fork checkout {fork} has no {path} at {commit}", subject=path)
		return None
	return done.stdout


def _from_checkout(components: dict[str, dict], fork: Path, commit: str) -> None:
	"""Replace the table's pins and file lists with what the fork says at the kit's commit."""
	provenance = json.loads(_git_show(fork, commit, FORK_FILES["provenance"]))
	themes = components["afterglow-themes"]
	themes["commit"] = provenance["source"]["commit"]
	themes["repository"] = provenance["source"]["repo"]
	themes["match_sha256"] = sorted({entry["sha256"] for entry in provenance["files"]})
	themes["module_licences"] = sorted({entry["module_licence"] for entry in provenance["files"]})

	savers = tomllib.loads(_git_show(fork, commit, FORK_FILES["savers"]).decode())
	components["afterglow-savers"]["commit"] = savers["source"]["commit"]
	components["afterglow-savers"]["repository"] = savers["source"]["repo"]
	components["afterglow-savers"]["match_names"] = sorted(entry["name"] for entry in savers.get("file", []))

	fonts = tomllib.loads(_git_show(fork, commit, FORK_FILES["fonts"]).decode())
	font = components["afterglow-ui-font"]
	font["match_names"] = sorted(Path(entry["file"]).name for entry in fonts.get("font", []))
	font["source"] = fonts["source"]["url"]
	font["version"] = f"Selawik {fonts['source']['version']}, scaled and renamed"

	optional = tomllib.loads(_git_show(fork, commit, FORK_FILES["optional"]).decode())
	by_name = {entry["name"]: entry for entry in optional.get("file", [])}
	for component_id, name in (
		("wine-gecko", "wine_gecko-2.40-x86.msi"),
		("winevdm", "winevdm_setup.exe"),
		("droid", "DroidSansFallback.ttf"),
	):
		if name in by_name:
			components[component_id]["source"] = by_name[name]["source"]

	apps_text = _git_show(fork, commit, APPS_FILE, required=False)
	if apps_text:
		apps = tomllib.loads(apps_text.decode())
		for source, component_id in (("porchlight", "afterglow-porchlight"), ("afterfetch", "afterfetch")):
			if source in apps.get("source", {}):
				components[component_id]["commit"] = apps["source"][source]["commit"]
				components[component_id]["repository"] = apps["source"][source]["repo"]
				names = [entry["name"] for entry in apps.get("file", []) if entry["source"] == source]
				components[component_id]["match_names"] = sorted(set(names) | set(components[component_id].get("match_names", [])))


# ---- building the base inventory ------------------------------------------------------------------------------------------------------


def _component(raw: dict, found: list[str], module_licences: list[str]) -> dict:
	commit = raw.get("commit", "")
	repository = raw.get("repository", "")
	source = raw.get("source") or (
		f"https://github.com/{repository}/tree/{commit}"
		if repository and commit
		else f"https://github.com/{repository}"
		if repository
		else ""
	)
	credits = list(raw.get("credits", []))
	if module_licences:
		credits.append(f"Each file is also part of a ReactOS module and stays under that module's licence: {', '.join(module_licences)}.")
	return {
		"id": raw["id"],
		"name": raw["name"],
		"origin": raw["origin"],
		"version": raw.get("version") or commit,
		"licence": raw["licence"],
		"licence_texts": list(raw["licence_texts"]),
		"copyright": raw["copyright"],
		"source": source,
		"paths": sorted({*raw["paths"], *found}, key=lambda path: path.encode()),
		"credits": credits,
		"declared": True,
	}


def _resolve(components: list[dict], paths: list[str], found: dict[str, set[str]]) -> list[dict]:
	"""For each path covered by more than one component, the winner by specificity, when there is a clear one."""
	files = []
	for path in paths:
		scores = {}
		for component in components:
			rank = _score(component, path)
			if path in found.get(component["id"], ()):
				rank = (FOUND, 0)
			if rank is not None:
				scores[component["id"]] = rank
		if len(scores) > 1:
			top = max(scores.values())
			winners = [name for name, rank in scores.items() if rank == top]
			if len(winners) == 1:
				files.append({"path": path, "component": winners[0]})
	return sorted(files, key=lambda entry: entry["path"].encode())


def base(
	kit: str | Path, fork: str | Path | None = None, disc: dict | None = None, cabinet: dict | None = None, table: dict | None = None
) -> dict:
	"""The base inventory of the kit's disc: `from` is `checkout` when the fork's checkout was read at the kit's commit, else `table`.
	`disc` and `cabinet` stand in for the kit's `disc-tree.json` and `cab-tree.json` when it has none (until WP-RMX-2 writes them), and
	`table` for the committed component table (tests)."""
	files = read_kit(kit)
	info = _json(files, "kit.json", kit)
	disc = disc or _json(files, "disc-tree.json", kit)
	cabinet = cabinet or _json(files, "cab-tree.json", kit)
	table = table or load_table()
	raws = {entry["id"]: copy.deepcopy(entry) for entry in table["component"]}
	commit = (info.get("fork") or {}).get("commit")
	origin = "table"
	if fork is not None and commit:
		_from_checkout(raws, Path(fork), commit)
		origin = "checkout"
	reactos = info.get("reactos") or table["reactos"]
	if "reactos" in raws:
		raws["reactos"]["source"] = f"https://github.com/reactos/reactos/tree/{reactos['commit']}"
		raws["reactos"]["version"] = f"{reactos['tag']} {reactos['commit'][:8]}"
	fork_commit = commit or table["fork"]["commit"]
	repository = (info.get("fork") or {}).get("repository") or table["fork"]["repository"]
	if "afterglow-fork" in raws:
		raws["afterglow-fork"]["source"] = f"https://github.com/{repository}/tree/{fork_commit}"
		raws["afterglow-fork"]["version"] = fork_commit

	every = _all_paths(disc, cabinet)
	paths = [path for path, _ in every]
	found: dict[str, set[str]] = defaultdict(set)
	for raw in raws.values():
		names = {name.lower() for name in raw.get("match_names", [])}
		hashes = set(raw.get("match_sha256", []))
		for path, digest in every:
			if digest in hashes or (names and path.rsplit("/", 1)[-1].lower() in names):
				found[raw["id"]].add(path)
	built = []
	for raw in table["component"]:
		raw = raws[raw["id"]]
		own = sorted(found.get(raw["id"], ()))
		pattern_hit = any(matches(pattern, path) for pattern in raw["paths"] for path in paths)
		if not (raw.get("always") or own or pattern_hit):
			continue
		literal = [path for path in own if not any(matches(pattern, path) for pattern in raw["paths"])]
		built.append(_component(raw, literal, raw.get("module_licences", [])))
	overlaps = _resolve(built, paths, found)
	return {"schema": SCHEMA, "from": origin, "components": built, "files": overlaps, "undeclared": []}


# ---- the coverage gate ----------------------------------------------------------------------------------------------------------------


def coverage(inventory: dict, disc_tree: dict, cab_tree_doc: dict) -> list[str]:
	"""Every path on the disc or in the cabinet covered by no component, or by two with no `files` entry saying which wins."""
	chosen = {entry["path"]: entry["component"] for entry in inventory["files"]}
	problems = []
	for path, _ in _all_paths(disc_tree, cab_tree_doc):
		owners = [component["id"] for component in inventory["components"] if any(matches(pattern, path) for pattern in component["paths"])]
		if not owners:
			problems.append(f"{path}: covered by no component")
		elif len(owners) > 1 and chosen.get(path) not in owners:
			problems.append(f"{path}: covered by {len(owners)} components ({', '.join(owners)}) and no `files` entry says which wins")
	return problems


def missing_texts(inventory: dict, disc_tree: dict) -> list[str]:
	"""The licence texts a component names that are not in the disc's `LICENSES/`."""
	present = {entry["path"].removeprefix("LICENSES/") for entry in disc_tree["files"] if entry["path"].startswith("LICENSES/")}
	return sorted(
		{
			f"{component['id']}: {text}"
			for component in inventory["components"]
			for text in component["licence_texts"]
			if text not in present
		}
	)


# ---- the remix's part -----------------------------------------------------------------------------------------------------------------


def _windows_to_path(destination: str) -> str:
	return PureWindowsPath(destination).as_posix()


def text_name(component_id: str, source: str) -> str:
	"""The name a remix component's licence file has in `LICENSES/`: the component's id, a hyphen and the file's own name."""
	return f"{component_id}-{Path(source).name}"


def with_remix(base_inventory: dict, resolved) -> dict:
	"""The base inventory plus the remix's `[[components]]`. Every file the remix adds is listed under its component in `files`, or
	under `undeclared` ("Your files (licence not declared)") when it has none."""
	inventory = copy.deepcopy(base_inventory)
	known = {component["id"] for component in inventory["components"]}
	added: dict[str, list[str]] = defaultdict(list)
	undeclared = []

	def place(path: str, source: str, component_id: str) -> None:
		if component_id and component_id in {row["id"] for row in resolved.tables("components")}:
			added[component_id].append(path)
			inventory["files"].append({"path": path, "component": component_id})
		else:
			undeclared.append({"path": path, "source": source, "group": UNDECLARED_GROUP})

	for row in resolved.tables("files"):
		place(_windows_to_path(row["destination"]), row["source"], row.get("component", ""))
	for row in resolved.tables("wallpapers.extra"):
		name = row.get("name") or Path(row["source"]).stem
		for path in (f"reactos/Web/Wallpaper/{name}.bmp", f"{INSTALLED}/Web/Wallpaper/{name}.bmp"):
			place(path, row["source"], row.get("component", ""))
	for row in resolved.tables("components"):
		if row["id"] in known:
			raise EngineError("key.invalid", f"the component id {row['id']!r} is already a component of the base", subject="components")
		texts = [text_name(row["id"], source) for source in row.get("licence_files", [])]
		inventory["components"].append(
			{
				"id": row["id"],
				"name": row.get("name") or row["id"],
				"origin": "remix",
				"version": "",
				"licence": row.get("licence") or "undeclared",
				"licence_texts": texts,
				"copyright": row.get("copyright", ""),
				"source": row.get("source") or row.get("source_note") or "",
				"paths": sorted(added.get(row["id"], [])),
				"credits": [f"Homepage: {row['homepage']}"] if row.get("homepage") else [],
				"declared": True,
			}
		)
	inventory["files"].sort(key=lambda entry: entry["path"].encode())
	inventory["undeclared"] = sorted(undeclared, key=lambda entry: entry["path"].encode())
	_mark_trimmed(inventory, resolved)
	return inventory


def _mark_trimmed(inventory: dict, resolved) -> None:
	"""A component whose every installed path the trim leaves off gets `"installed": false`: its files are still on the disc, in
	`reactos.cab`, so the notices keep it and say it is not installed. A remix that trims nothing changes nothing."""
	if resolved.kit is None or resolved.kit.cab_tree is None:
		return
	selection = trimresolve.selection_of(resolved)
	if not selection:
		return
	keys = selection.keys()
	trimmed = {installed_path(row) for row in resolved.kit.cab_tree["files"] if (row["name"].casefold(), row["dir_id"]) in keys}
	for component in inventory["components"]:
		installed = [path for path in component["paths"] if path.startswith(f"{INSTALLED_DRIVE}/")]
		if installed and all(path in trimmed for path in installed):
			component["installed"] = False


def warnings(inventory: dict) -> list[dict]:
	"""The `WARN-UNDECLARED` events for the files the remix added with no declared licence (never blocking), one for each source file."""
	sources = sorted({entry["source"] for entry in inventory["undeclared"]})
	return [
		{"code": "WARN-UNDECLARED", "text": f"{source} has no licence declared, so it is listed as {UNDECLARED_GROUP}", "subject": source}
		for source in sources
	]
