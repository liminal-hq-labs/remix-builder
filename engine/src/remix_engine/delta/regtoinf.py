# Read `.reg` text into registry operations, and write operations as `AddReg` lines for text-mode Setup. Adapted from reactos-liminal
# 52b7653 `regtoinf.py` and the `.reg` line patterns of its `regcheck.py`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# An `AddReg` line says what a `.reg` line says with a root, a key, a value name, a flags word and the data:
# `HKLM,"Software\Key","Name",0x00010001,0x00000001`. The flags are setupapi's (REG_SZ is 0, REG_BINARY 0x1, REG_DWORD 0x10001,
# REG_MULTI_SZ 0x10000, REG_EXPAND_SZ 0x20000, and 0x4 deletes the value). The reader takes string, dword and `hex(N)` values, a
# trailing-backslash continuation, and `"name"=-`, which deletes a value. It refuses, with the file and the line, what an INF cannot say:
# a deleted key, a QWORD or other exotic type, a MULTI_SZ with an empty string, a key with no subkey, and a root text-mode Setup does not
# write (`HKU`).
#
# Unlike the live system's `syssetup.inf`, text-mode Setup does not expand `%` in a value (the disc's own `registry.inf` stores
# `%SystemRoot%\system32\...` with one `%`), so a `%` is written as it is. A double quote is doubled.
import re
from collections.abc import Mapping
from dataclasses import dataclass

from ..errors import EngineError

REG_SZ = "REG_SZ"
REG_EXPAND_SZ = "REG_EXPAND_SZ"
REG_BINARY = "REG_BINARY"
REG_DWORD = "REG_DWORD"
REG_MULTI_SZ = "REG_MULTI_SZ"
DELETE = "DELETE"
FLAGS = {REG_SZ: 0x0, REG_BINARY: 0x1, REG_DWORD: 0x10001, REG_MULTI_SZ: 0x10000, REG_EXPAND_SZ: 0x20000}
FLAG_DELETE_VALUE = 0x4
BY_NUMBER = {1: REG_SZ, 2: REG_EXPAND_SZ, 3: REG_BINARY, 4: REG_DWORD, 7: REG_MULTI_SZ}
ROOTS = {
	"HKEY_LOCAL_MACHINE": "HKLM",
	"HKLM": "HKLM",
	"HKEY_CURRENT_USER": "HKCU",
	"HKCU": "HKCU",
	"HKEY_CLASSES_ROOT": "HKCR",
	"HKCR": "HKCR",
}
HIVES = {"HKLM": "machine", "HKCU": "default-user", "HKCR": "classes"}
NAMED_VALUE = re.compile(r'^"((?:[^"\\]|\\.)*)"=(.*)$')
HEX_VALUE = re.compile(r"^hex(?:\(([0-9a-fA-F]+)\))?:(.*)$")
HEX_START = re.compile(r"=hex(?:\([0-9a-fA-F]+\))?:")


@dataclass(frozen=True)
class RegOp:
	"""One write or one value deletion. `type` is a `REG_*` name or `DELETE`; `value` is a `str` (SZ, EXPAND_SZ), an `int` (DWORD),
	`bytes` (BINARY), a `list[str]` (MULTI_SZ) or `None` for a deletion. `source` names the key or file it came from. `at_logon` marks an
	operation of `[registry] logon_files`, which the first-logon script does again in the first user's hive."""

	root: str
	key: str
	name: str
	type: str
	value: str | int | bytes | list[str] | None
	source: str = ""
	at_logon: bool = False

	def identity(self) -> tuple[str, str, str]:
		return (self.root, self.key.casefold(), self.name.casefold())

	@property
	def hive(self) -> str:
		return HIVES[self.root]

	def data_text(self) -> str:
		"""The value as text for the payload manifest: a number in decimal, bytes as lower-case hex, a list one item to a line."""
		if self.value is None:
			return ""
		if isinstance(self.value, bytes):
			return self.value.hex()
		if isinstance(self.value, list):
			return "\n".join(self.value)
		return str(self.value)


def _fail(source: str, line: str, why: str) -> EngineError:
	return EngineError("key.invalid", f"{source or 'registry text'}: {why}: {line[:80]!r}", subject=source or None)


def decode_reg(raw: bytes, source: str = "") -> str:
	"""A `.reg` file's text: UTF-16 with a byte order mark (regedit's own), else UTF-8 (with or without one)."""
	if raw.startswith((b"\xff\xfe", b"\xfe\xff")):
		return raw.decode("utf-16")
	try:
		return raw.decode("utf-8-sig")
	except UnicodeDecodeError:
		raise EngineError("key.invalid", f"{source or 'the registry file'} is not UTF-8 or UTF-16 text", subject=source or None) from None


def _join_continuations(text: str) -> list[str]:
	"""The lines of a `.reg` file with a trailing-backslash continuation (used by long `hex:` values) joined to one."""
	lines = []
	pending = ""
	for raw in text.lstrip("﻿").splitlines():
		line = raw.strip()
		if pending:
			line = pending + line
			pending = ""
		if line.endswith("\\") and HEX_START.search(line):
			pending = line[:-1]
			continue
		lines.append(line)
	if pending:
		lines.append(pending)
	return lines


def _split_key(text: str, source: str, line: str) -> tuple[str, str]:
	root, _, key = text.partition("\\")
	short = ROOTS.get(root.upper())
	if short is None:
		raise _fail(source, line, f"registry root {root!r} cannot be written by text-mode Setup")
	if not key:
		raise _fail(source, line, "a key with no subkey cannot be written")
	return short, key


def _hex_value(kind: int, digits: bytes, source: str, line: str) -> tuple[str, object]:
	try:
		if kind in (1, 2):
			if len(digits) % 2:
				raise _fail(source, line, "a string value has an odd number of bytes")
			text = digits.decode("utf-16-le")
			if not text.endswith("\0") or "\0" in text[:-1]:
				raise _fail(source, line, "a string value must be one string ended by one NUL")
			return BY_NUMBER[kind], text[:-1]
		if kind == 7:
			text = digits.decode("utf-16-le")
			parts = text[:-2].split("\0") if text.endswith("\0\0") else []
			if not parts or any(not part for part in parts):
				raise _fail(source, line, "an INF cannot say an empty MULTI_SZ or an empty string inside one")
			return REG_MULTI_SZ, parts
	except UnicodeDecodeError:
		raise _fail(source, line, "a string value is not UTF-16") from None
	if kind == 4:
		if len(digits) != 4:
			raise _fail(source, line, "a DWORD written as hex(4) must be four bytes")
		return REG_DWORD, int.from_bytes(digits, "little")
	if kind == 3:
		return REG_BINARY, digits
	raise _fail(source, line, f"registry type {kind} (hex({kind:x})) cannot be written in an AddReg section")


def parse_reg_ops(text: str, source: str = "") -> list[RegOp]:
	"""Every write and value deletion in a `.reg` text, in order. A deleted key, an unreadable line or a type an INF cannot say raises an
	`EngineError` (`key.invalid`) naming the file and the line."""
	ops: list[RegOp] = []
	current: tuple[str, str] | None = None
	for line in _join_continuations(text):
		if not line or line.startswith(";") or line.startswith("Windows Registry Editor") or line.upper() == "REGEDIT4":
			continue
		if line.startswith("["):
			if not line.endswith("]"):
				raise _fail(source, line, "a key header is not closed")
			if line.startswith("[-"):
				raise _fail(source, line, "deleting a key cannot be written as an AddReg line")
			current = _split_key(line[1:-1], source, line)
			continue
		if current is None:
			raise _fail(source, line, "a value before any key")
		if line.startswith("@="):
			name, raw = "", line[2:].strip()
		elif matched := NAMED_VALUE.match(line):
			name, raw = re.sub(r"\\(.)", r"\1", matched.group(1)), matched.group(2).strip()
		else:
			raise _fail(source, line, "cannot read the line")
		root, key = current
		if raw == "-":
			ops.append(RegOp(root, key, name, DELETE, None, source))
		elif len(raw) >= 2 and raw.startswith('"') and raw.endswith('"'):
			ops.append(RegOp(root, key, name, REG_SZ, re.sub(r"\\(.)", r"\1", raw[1:-1]), source))
		elif raw.lower().startswith("dword:"):
			try:
				number = int(raw[6:], 16)
			except ValueError:
				raise _fail(source, line, "a DWORD is not hexadecimal") from None
			if not 0 <= number <= 0xFFFFFFFF:
				raise _fail(source, line, "a DWORD does not fit in 32 bits")
			ops.append(RegOp(root, key, name, REG_DWORD, number, source))
		elif matched := HEX_VALUE.match(raw):
			kind = int(matched.group(1), 16) if matched.group(1) else 3
			parts = [part.strip() for part in matched.group(2).split(",") if part.strip()]
			try:
				digits = bytes(int(part, 16) for part in parts)
			except ValueError:
				raise _fail(source, line, "a hex value holds a byte that is not hexadecimal") from None
			value_type, value = _hex_value(kind, digits, source, line)
			ops.append(RegOp(root, key, name, value_type, value, source))  # type: ignore[arg-type]
		else:
			raise _fail(source, line, "cannot read the value")
	return ops


def reg_ops(texts: Mapping[str, str]) -> list[RegOp]:
	"""The operations of several `.reg` texts (`{name: text}`) applied in order, where a later write or deletion of the same key and value
	replaces an earlier one. The first occurrence keeps its place."""
	final: dict[tuple[str, str, str], RegOp] = {}
	for source, text in texts.items():
		for op in parse_reg_ops(text, source):
			final[op.identity()] = op
	return list(final.values())


def _quote(text: str, source: str) -> str:
	"""An INF quoted string: `"` doubled. A control character is refused; the file is UTF-16, so other characters are fine."""
	if any(ord(char) < 0x20 for char in text):
		raise EngineError("key.invalid", f"{source or 'registry text'}: {text[:60]!r} holds a control character an INF string cannot carry")
	return '"' + text.replace('"', '""') + '"'


def addreg_line(op: RegOp) -> str:
	"""The `AddReg` line for one operation."""
	where = f"{op.root},{_quote(op.key, op.source)},{_quote(op.name, op.source) if op.name else ''}"
	if op.type == DELETE:
		return f"{where},0x{FLAG_DELETE_VALUE:08x}"
	flags = f"0x{FLAGS[op.type]:08x}"
	value = op.value
	if op.type in (REG_SZ, REG_EXPAND_SZ):
		assert isinstance(value, str)
		return f"{where},{flags},{_quote(value, op.source)}"
	if op.type == REG_MULTI_SZ:
		assert isinstance(value, list)
		return f"{where},{flags}," + ",".join(_quote(part, op.source) for part in value)
	if op.type == REG_DWORD:
		assert isinstance(value, int)
		return f"{where},{flags},0x{value:08x}"
	assert isinstance(value, bytes)
	return f"{where},{flags}" + "".join(f",{byte:02x}" for byte in value)
