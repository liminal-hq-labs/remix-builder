# Read the target of a Windows shortcut (`.lnk`): the LinkInfo block's local base path when there is one, else the relative path in the
# string data. Minimal on purpose: the installed disk check only needs to know whether a link still points at a file that exists.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import struct

HEADER_SIZE = 0x4C
HAS_ID_LIST, HAS_LINK_INFO, HAS_NAME, HAS_RELATIVE_PATH, HAS_WORKING_DIR, HAS_ARGUMENTS, HAS_ICON_LOCATION, IS_UNICODE = (
	1 << bit for bit in range(8)
)


def _cstring(data: bytes, offset: int) -> str:
	end = data.find(b"\0", offset)
	return data[offset : end if end >= 0 else len(data)].decode("latin-1")


def target(data: bytes) -> str | None:
	"""The path a link points at (`C:\\ReactOS\\system32\\sol.exe`), or `None` when the link holds no path (a shell item only) or is not a
	link."""
	if len(data) < HEADER_SIZE or struct.unpack_from("<I", data, 0)[0] != HEADER_SIZE:
		return None
	flags = struct.unpack_from("<I", data, 0x14)[0]
	position = HEADER_SIZE
	try:
		if flags & HAS_ID_LIST:
			position += 2 + struct.unpack_from("<H", data, position)[0]
		if flags & HAS_LINK_INFO:
			size, _header, info_flags, _volume, base_offset, _network, suffix_offset = struct.unpack_from("<7I", data, position)
			if info_flags & 1 and base_offset and base_offset < size:
				base = _cstring(data, position + base_offset)
				suffix = _cstring(data, position + suffix_offset) if suffix_offset and suffix_offset < size else ""
				return base + suffix
			position += size
		wide = bool(flags & IS_UNICODE)
		strings = []
		for bit in (HAS_NAME, HAS_RELATIVE_PATH):
			if flags & bit:
				count = struct.unpack_from("<H", data, position)[0]
				position += 2
				width = 2 if wide else 1
				raw = data[position : position + count * width]
				position += count * width
				strings.append(raw.decode("utf-16-le" if wide else "latin-1"))
			else:
				strings.append("")
		return strings[1] or None
	except (struct.error, IndexError):
		return None
