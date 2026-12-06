# Read a cabinet: list its members and hash what is in them, for `cab-tree.json` (the listing half); and write the remix's own cabinet and
# the INF beside it (the writing half, adapted from reactos-liminal 52b7653 `isotree.build_cabinet`).
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# `reactos.cab` holds the same name more than once (`notepad.exe` is in two folders), so it cannot be extracted into one folder. Its
# files are read as one stream (`cabextract -p`), which writes them back to back in the order `cabextract -l` lists them, and split by
# size; nothing reaches the disk. `gcab` refuses a cabinet with a repeated name, so it is not the reader.
import hashlib
import os
import re
import shutil
import subprocess
from collections import defaultdict, deque
from dataclasses import dataclass
from pathlib import Path

from .errors import EngineError
from .hashing import sha256_file
from .inf import InfError, InfFile

READER = "cabextract"
BLOCK = 1 << 20


def _need(tool: str) -> None:
	if shutil.which(tool) is None:
		raise EngineError("tool.missing", f"{tool} is not installed; it reads the cabinet", subject=tool)


def tool_version(tool: str, flag: str) -> str | None:
	"""The first dotted number a tool prints for its version flag, or `None` when it is not installed."""
	if shutil.which(tool) is None:
		return None
	done = subprocess.run([tool, flag], capture_output=True, text=True, errors="replace", check=False)
	found = re.search(r"\d+(?:\.\d+)+", done.stdout + done.stderr)
	return found.group(0) if found else None


def members(cabinet: Path) -> list[tuple[str, int]]:
	"""`(name, size)` for each file in the cabinet, in the order they are stored."""
	_need(READER)
	done = subprocess.run([READER, "-l", str(cabinet)], capture_output=True, text=True, errors="replace", check=False)
	if done.returncode != 0:
		raise EngineError("kit.mismatch", f"{READER} could not list {cabinet.name}: {done.stderr.strip()[-200:]}", subject=str(cabinet))
	found = []
	for line in done.stdout.splitlines():
		parts = [part.strip() for part in line.split("|")]
		if len(parts) == 3 and parts[0].isdigit():
			found.append((parts[2], int(parts[0])))
	return found


def inf_rows(inf: bytes) -> tuple[list[tuple[str, int]], dict[int, str]]:
	"""`reactos.inf`'s `[SourceFiles]` as `(name, directory id)` rows, and its `[Directories]` as `{id: path}` with `/` separators."""
	file = InfFile(inf)
	try:
		source_lines = file.section_lines("SourceFiles")
		directory_lines = file.section_lines("Directories")
	except InfError as error:
		raise EngineError("kit.mismatch", f"reactos.inf: {error}", subject="i386/reactos.inf") from None
	directories = {}
	for line in directory_lines:
		number, _, value = line.partition("=")
		if number.strip().isdigit():
			directories[int(number)] = value.strip().strip('"').replace("\\", "/").strip("/")
	rows = []
	for line in source_lines:
		name, _, number = line.partition("=")
		if name.strip() and number.strip().isdigit():
			rows.append((name.strip(), int(number)))
	return rows, directories


def pair(cabinet_name: str, listed: list[tuple[str, int]], stored: list[tuple[str, int]]) -> list[int]:
	"""For each stored member, the index of the `[SourceFiles]` row it belongs to: a name that is repeated pairs in order. Raises
	`kit.mismatch` naming the file in each list when the two disagree."""
	waiting: dict[str, deque[int]] = defaultdict(deque)
	for index, (name, _) in enumerate(listed):
		waiting[name.lower()].append(index)
	order = []
	unlisted = []
	for name, _ in stored:
		queue = waiting.get(name.lower())
		if queue:
			order.append(queue.popleft())
		else:
			unlisted.append(name)
	absent = [listed[index][0] for queue in waiting.values() for index in queue]
	if absent or unlisted:
		problems = []
		if absent:
			problems.append(f"reactos.inf lists {len(absent)} file(s) that {cabinet_name} does not hold, such as {sorted(absent)[0]}")
		if unlisted:
			problems.append(f"{cabinet_name} holds {len(unlisted)} file(s) that reactos.inf does not list, such as {sorted(unlisted)[0]}")
		raise EngineError("kit.mismatch", "; ".join(problems), subject="i386/reactos.inf")
	return order


def tree_document(cabinet: Path, inf: bytes, folder: str = "i386/reactos.cab", digest: str | None = None) -> dict:
	"""The `cab-tree.json` document: every `[SourceFiles]` entry with its directory and the size and SHA-256 of what the cabinet holds."""
	_need(READER)
	listed, directories = inf_rows(inf)
	stored = members(cabinet)
	order = pair(cabinet.name, listed, stored)
	hashes: dict[int, tuple[int, str]] = {}
	with subprocess.Popen([READER, "-q", "-p", str(cabinet)], stdout=subprocess.PIPE) as stream:
		for (name, size), row in zip(stored, order, strict=True):
			hasher = hashlib.sha256()
			left = size
			while left:
				block = stream.stdout.read(min(left, BLOCK))
				if not block:
					raise EngineError("kit.mismatch", f"{cabinet.name} ended inside {name}", subject=str(cabinet))
				hasher.update(block)
				left -= len(block)
			hashes[row] = (size, hasher.hexdigest())
	files = [
		{"name": name, "dir_id": dir_id, "dir": directories.get(dir_id, ""), "size": hashes[index][0], "sha256": hashes[index][1]}
		for index, (name, dir_id) in enumerate(listed)
	]
	return {"schema": 1, "cabinet": folder, "sha256": digest or sha256_file(cabinet), "files": files}


# ---- the writing half -----------------------------------------------------------------------------------------------------------------

WRITER = "gcab"
FORBIDDEN_NAME = set('"\\/:*?<>|\r\n\t\0')


@dataclass(frozen=True)
class Member:
	"""A file for the remix cabinet: its name, its bytes and the `[Directories]` id it installs to."""

	name: str
	data: bytes
	dir_id: int


def writer_identity() -> str:
	"""The installed `gcab` as `gcab VERSION`, or `none`."""
	version = tool_version(WRITER, "--version")
	return f"gcab {version}" if version else "none"


def quote_inf_name(name: str) -> str:
	return f'"{name}"' if any(char in name for char in " ,;=[]") else name


def _directory_value(path: str) -> str:
	"""A `[Directories]` value as `reactos.inf` spells it: `"\\"` for the installation folder, else the path, quoted when it needs it."""
	if not path:
		return '"\\"'
	return f'"{path}"' if any(char in path for char in " ,;=") else path


def check_members(members: list[Member], directories: dict[int, str]) -> list[Member]:
	"""The members without repeats, or an `EngineError`: a name that is not a plain file name, an id with no directory, the same name twice
	in one directory, or two different files with one name (a cabinet is flat, and `gcab` holds one file of each name)."""
	if not members:
		raise EngineError("key.unsupported", "a cabinet needs at least one file")
	held: dict[str, bytes] = {}
	seen: set[tuple[str, int]] = set()
	unique: list[Member] = []
	for member in members:
		name = member.name
		if (
			not name
			or any(char in FORBIDDEN_NAME for char in name)
			or name != name.strip()
			or name.startswith(("-", "."))
			or len(name) > 255
		):
			raise EngineError("key.unsupported", f"{name!r} is not a plain file name for the remix cabinet", subject=name)
		if member.dir_id not in directories:
			raise EngineError(
				"key.unsupported", f"{name} installs to directory {member.dir_id}, which remix.inf does not list", subject=name
			)
		if (name.casefold(), member.dir_id) in seen:
			raise EngineError("key.unsupported", f"two files named {name} install to {directories[member.dir_id] or chr(92)}", subject=name)
		seen.add((name.casefold(), member.dir_id))
		if held.setdefault(name.casefold(), member.data) != member.data:
			raise EngineError(
				"key.unsupported",
				f"two different files are named {name}: the remix cabinet holds one file of each name, so give one of them another name",
				subject=name,
			)
		unique.append(member)
	return unique


def build_cabinet(members: list[Member], directories: dict[int, str], epoch: int, scratch: Path) -> tuple[bytes, bytes]:
	"""The remix's cabinet and the `.inf` beside it. `directories` maps each id to its path (`\\` separators, `""` for the installation
	folder). The INF lists each file under every directory id it is wanted in. Setup reads each `[Cabinets]` line in order and the later
	cabinet's copy of a file wins, so `reactos.cab` stays byte for byte as shipped. `gcab -z` writes MSZIP blocks that each inflate on their
	own, which is what Setup's decoder needs; file times are fixed and the time zone is UTC, so the cabinet is reproducible."""
	entries = check_members(members, directories)
	_need(WRITER)
	folder = scratch / "cabinet"
	if folder.exists():
		shutil.rmtree(folder)
	folder.mkdir(parents=True)
	names: dict[str, str] = {}
	for entry in entries:
		if entry.name.casefold() not in names:
			names[entry.name.casefold()] = entry.name
			(folder / entry.name).write_bytes(entry.data)
			os.utime(folder / entry.name, (epoch, epoch))
	cabinet = scratch / "remix.cab"
	cabinet.unlink(missing_ok=True)
	done = subprocess.run(
		[WRITER, "-c", "-z", str(cabinet), "--", *sorted(names.values(), key=str.casefold)],
		cwd=folder,
		capture_output=True,
		text=True,
		check=False,
		env={**os.environ, "TZ": "UTC"},
	)
	if done.returncode != 0:
		raise EngineError("tool.missing", f"gcab failed: {(done.stderr or done.stdout).strip()[-300:]}", subject=WRITER)
	used = sorted({entry.dir_id for entry in entries})
	listing = ["[Version]", 'Signature = "$Windows NT$"', "", "[Directories]"]
	listing += [f"{number} = {_directory_value(directories[number])}" for number in used]
	listing += ["", "[SourceFiles]"]
	listing += [f"{quote_inf_name(entry.name)}={entry.dir_id}" for entry in sorted(entries, key=lambda e: (e.name.casefold(), e.dir_id))]
	text = "\r\n".join(listing) + "\r\n"
	try:
		return cabinet.read_bytes(), text.encode("ascii")
	except UnicodeEncodeError:
		raise EngineError("key.unsupported", "a file name in the remix cabinet is not ASCII, which remix.inf must be") from None
