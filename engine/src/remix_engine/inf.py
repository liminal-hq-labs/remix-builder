# Read and edit an INF or SIF file without disturbing what it does not touch: ANSI or UTF-16LE with a BOM, the original line ends,
# and every line the edit leaves alone come back byte for byte.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# An ANSI file is decoded as Latin-1, which maps every byte to one character and back, so an edit never changes a byte it did not
# mean to. Sections and keys are compared without case, as Setup does.
import re

BOM = b"\xff\xfe"
_HEADER = re.compile(r"^\s*\[([^\]]*)\]")


class InfError(Exception):
	"""A section or line the edit named is not in the file."""


class InfFile:
	def __init__(self, data: bytes):
		self.utf16 = data.startswith(BOM)
		text = data[len(BOM) :].decode("utf-16-le") if self.utf16 else data.decode("latin-1")
		# Each entry is [text, line end]; the last line may have no line end.
		self.lines: list[list[str]] = [[m.group(1), m.group(2)] for m in re.finditer(r"([^\r\n]*)(\r\n|\n|\r|$)", text) if m.group(0)]
		ends = [line[1] for line in self.lines if line[1]]
		self.eol = max(set(ends), key=ends.count) if ends else "\r\n"

	def to_bytes(self) -> bytes:
		text = "".join(line + eol for line, eol in self.lines)
		return BOM + text.encode("utf-16-le") if self.utf16 else text.encode("latin-1")

	def sections(self) -> list[str]:
		return [m.group(1).strip() for line, _ in self.lines if (m := _HEADER.match(line))]

	def section_span(self, name: str) -> tuple[int, int]:
		"""The line index of a section's header and the index after its last line (the next header, or the end of the file)."""
		start = None
		for index, (line, _) in enumerate(self.lines):
			match = _HEADER.match(line)
			if match is None:
				continue
			if start is not None:
				return start, index
			if match.group(1).strip().lower() == name.lower():
				start = index
		if start is None:
			raise InfError(f"no section [{name}]")
		return start, len(self.lines)

	def section_lines(self, name: str) -> list[str]:
		start, end = self.section_span(name)
		return [line for line, _ in self.lines[start + 1 : end]]

	def find_line(self, section: str, text: str) -> int:
		"""The index of the first line in the section whose text, trimmed, equals `text` trimmed (without case)."""
		start, end = self.section_span(section)
		for index in range(start + 1, end):
			if self.lines[index][0].strip().lower() == text.strip().lower():
				return index
		raise InfError(f"no line {text!r} in [{section}]")

	def _insert(self, index: int, text: str) -> None:
		if index > 0 and not self.lines[index - 1][1]:
			self.lines[index - 1][1] = self.eol  # the file's last line had no line end
		self.lines.insert(index, [text, self.eol])

	def insert_after(self, section: str, after: str, text: str) -> None:
		"""Insert `text` on the line after the first line of `section` that equals `after`."""
		self._insert(self.find_line(section, after) + 1, text)

	def insert_at_end(self, section: str, text: str) -> None:
		"""Insert `text` after the last non-blank line of `section`, so blank lines before the next header stay where they were."""
		start, end = self.section_span(section)
		index = end
		while index > start + 1 and not self.lines[index - 1][0].strip():
			index -= 1
		self._insert(index, text)
