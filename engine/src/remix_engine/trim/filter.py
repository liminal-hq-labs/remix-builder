# The INF filters: take exact lines out of `reactos.inf`, `registry.inf` and the INFs in `reactos.cab`, and drop the `[Directories]` lines
# a removal leaves without a file. Every byte an edit does not mean to change is kept (`inf.py`: UTF-16LE with a byte order mark, the
# original line ends).
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import re
import subprocess
from pathlib import Path

from ..errors import EngineError
from ..inf import InfError, InfFile
from .data import Entry

READER = "cabextract"


def _unknown(subject: str, message: str) -> EngineError:
	return EngineError("trim.unknown", message, subject=subject)


def section_lines(inf: InfFile, name: str, label: str) -> tuple[int, int]:
	try:
		return inf.section_span(name)
	except InfError:
		raise _unknown(label, f"{label} has no [{name}] section") from None


def remove_source_files(inf: InfFile, entries: set[tuple[str, int]], label: str = "i386/reactos.inf") -> list[int]:
	"""Take each `name=directory id` entry out of `[SourceFiles]`, which must hold it exactly once (`trim.unknown` otherwise). Returns
	the ids of the directories that lost a file."""
	start, end = section_lines(inf, "SourceFiles", label)
	found: dict[tuple[str, int], list[int]] = {key: [] for key in entries}
	for index in range(start + 1, end):
		text = inf.lines[index][0].strip()
		name, _, number = text.rpartition("=")
		if number.strip().isdigit():
			key = (name.strip().casefold(), int(number))
			if key in found:
				found[key].append(index)
	for key, hits in sorted(found.items()):
		if len(hits) != 1:
			word = "is not in" if not hits else "is listed more than once in"
			raise _unknown(f"{key[0]}={key[1]}", f"{key[0]}={key[1]} {word} {label} [SourceFiles]")
	for index in sorted((hits[0] for hits in found.values()), reverse=True):
		del inf.lines[index]
	return sorted({key[1] for key in entries})


def prune_directories(inf: InfFile, touched: list[int], label: str = "i386/reactos.inf") -> list[int]:
	"""Drop the `[Directories]` line of each touched directory that no remaining `[SourceFiles]` line uses, so Setup does not make it empty.
	A directory that no line used before is not touched. Returns the ids dropped."""
	start, end = section_lines(inf, "SourceFiles", label)
	used = set()
	for index in range(start + 1, end):
		_, _, number = inf.lines[index][0].strip().rpartition("=")
		if number.strip().isdigit():
			used.add(int(number))
	start, end = section_lines(inf, "Directories", label)
	dropped = []
	for index in range(end - 1, start, -1):
		number, _, _ = inf.lines[index][0].partition("=")
		if number.strip().isdigit() and int(number) in touched and int(number) not in used:
			dropped.append(int(number))
			del inf.lines[index]
	return sorted(dropped)


def remove_exact(inf: InfFile, lines: list[str], label: str, section: str | None = None) -> None:
	"""Take each of `lines` (the exact text, without the line end) out of the file, or out of `section`; each must be there exactly once."""
	start, end = (0, len(inf.lines)) if section is None else section_lines(inf, section, label)
	if section is not None:
		start += 1
	for text in lines:
		hits = [index for index in range(start, end) if inf.lines[index][0] == text]
		if len(hits) != 1:
			where = label if section is None else f"{label} [{section}]"
			word = "is not in" if not hits else "is in more than once, so it cannot be told apart in"
			raise _unknown(text, f"the line {text!r} {word} {where}")
		del inf.lines[hits[0]]
		end -= 1


def content_lines(inf: InfFile, section: str, label: str) -> list[str]:
	"""A section's lines that say something: not blank and not a comment."""
	return [text for text in inf.section_lines(section) if text.strip() and not text.lstrip("﻿ \t").startswith(";")]


def empty_folder_lines(infs: dict[str, InfFile]) -> list[tuple[str, str]]:
	"""The `(file, line)` of every `[ShortcutFolders]` line, in any of `infs`, whose section holds no shortcut in any of them: Setup would
	make a Start menu folder for it and leave it empty."""
	filled = set()
	for inf in infs.values():
		for section in inf.sections():
			if section != "ShortcutFolders" and content_lines(inf, section, section):
				filled.add(section.casefold())
	empty = []
	for name, inf in infs.items():
		if "ShortcutFolders" not in inf.sections():
			continue
		for text in inf.section_lines("ShortcutFolders"):
			section = text.partition("=")[0].strip()
			if section and not text.lstrip().startswith(";") and section.casefold() not in filled:
				empty.append((name, text))
	return empty


def read_cabinet_file(cabinet: Path, name: str, row: dict) -> bytes:
	"""The file `name` of `reactos.cab` (a name it holds once), checked against the kit's size and SHA-256 for it (`guard.mismatch`)."""
	done = subprocess.run([READER, "-q", "-p", "-F", name, str(cabinet)], capture_output=True, check=False)
	if done.returncode != 0:
		raise _unknown(name, f"{READER} could not read {name} from {cabinet.name}: {done.stderr.decode(errors='replace').strip()[-200:]}")
	data = done.stdout
	if len(data) != row["size"] or hashlib.sha256(data).hexdigest() != row["sha256"]:
		raise EngineError("guard.mismatch", f"{name} in {cabinet.name} is not the file the base kit lists", subject=name)
	return data


# ---- the audit's name match -------------------------------------------------------------------------------------------------------------

_EDGE = r'\\/:*?"<>|,= \t'


def name_pattern(name: str) -> re.Pattern:
	"""A match for a file name with its extension, bounded on both sides by a character that cannot be in a file name, or by a comma, an
	equals sign, a space or the end of the line: `georgia.ttf` is found in `\\Fonts\\georgia.ttf,0`, `Georgia` is not."""
	return re.compile(rf"(?<![^{_EDGE}]){re.escape(name)}(?![^{_EDGE}])", re.IGNORECASE)


def entry_names(entries: list[Entry]) -> dict[str, re.Pattern]:
	return {entry.name: name_pattern(entry.name) for entry in entries}
