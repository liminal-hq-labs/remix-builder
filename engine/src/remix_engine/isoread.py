# Read a disc: extract it with xorriso, walk the Primary Volume Descriptor's directory tree (the only tree FreeLoader reads) and read
# the El Torito boot entry. Adapted from reactos-liminal 52b7653 `isobuild.py` (`extract_tree`, `read_primary_tree`, `boot_entry`,
# and the helpers they use).
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import shutil
import struct
import subprocess
from dataclasses import dataclass
from pathlib import Path

from .errors import EngineError

SECTOR = 2048


class IsoReadError(EngineError):
	"""A disc that cannot be read."""

	def __init__(self, message: str, code: str = "base.missing"):
		super().__init__(code, message)


def extract_tree(iso: Path, tree: Path) -> None:
	"""Read-only extraction of a disc into `tree` (which must not exist), writable afterwards. Empty folders are kept."""
	if shutil.which("xorriso") is None:
		raise EngineError("tool.missing", "xorriso is not installed; it extracts the disc", subject="xorriso")
	if tree.exists():
		raise IsoReadError(f"{tree} already exists", "folder.unsafe")
	done = subprocess.run(
		["xorriso", "-osirrox", "on", "-indev", str(iso), "-extract", "/", str(tree)], capture_output=True, text=True, check=False
	)
	if done.returncode != 0 or not tree.is_dir():
		raise IsoReadError(f"xorriso could not extract {iso}: {(done.stderr or done.stdout).strip()[-300:]}")
	make_writable(tree)


def make_writable(tree: Path) -> None:
	for path in [tree, *tree.rglob("*")]:
		if not path.is_symlink():
			path.chmod(path.stat().st_mode | 0o200 | (0o100 if path.is_dir() else 0))


def remove_tree(tree: Path) -> None:
	"""Delete a tree extracted from a disc, whose folders may be read-only."""
	if tree.exists():
		make_writable(tree)
		shutil.rmtree(tree)


@dataclass(frozen=True)
class Record:
	raw: bytes
	extent: int
	size: int
	is_folder: bool


def read_records(image, extent: int, length: int) -> list[Record]:
	"""The directory records of one folder, skipping `.` and `..`."""
	image.seek(extent * SECTOR)
	data = image.read(length)
	records = []
	offset = 0
	while offset < len(data):
		record_length = data[offset]
		if record_length == 0:
			offset = (offset // SECTOR + 1) * SECTOR
			continue
		record = data[offset : offset + record_length]
		name = record[33 : 33 + record[32]]
		if name not in (b"\x00", b"\x01"):
			start, size = struct.unpack_from("<I", record, 2)[0], struct.unpack_from("<I", record, 10)[0]
			records.append(Record(name, start, size, bool(record[25] & 2)))
		offset += record_length
	return records


def read_primary_tree(iso: Path) -> dict[str, Record]:
	"""Every path in the Primary Volume Descriptor's tree, keyed by the raw names joined with `/`."""
	paths: dict[str, Record] = {}
	with open(iso, "rb") as image:
		image.seek(16 * SECTOR)
		descriptor = image.read(SECTOR)
		if descriptor[1:6] != b"CD001" or descriptor[0] != 1:
			raise IsoReadError(f"{iso} has no primary volume descriptor at sector 16")
		root = (struct.unpack_from("<I", descriptor, 158)[0], struct.unpack_from("<I", descriptor, 166)[0])
		stack = [("", root)]
		while stack:
			prefix, (extent, length) = stack.pop()
			for record in read_records(image, extent, length):
				path = prefix + record.raw.decode("latin-1")
				paths[path] = record
				if record.is_folder:
					stack.append((path + "/", (record.extent, record.size)))
	return paths


def boot_entry(iso: Path) -> tuple[int, int, int, int]:
	"""The El Torito default entry: (boot media type, load size in sectors, image LBA, platform id)."""
	with open(iso, "rb") as image:
		image.seek(17 * SECTOR)
		record = image.read(SECTOR)
		if record[7:30] != b"EL TORITO SPECIFICATION":
			raise IsoReadError(f"{iso} has no El Torito boot record at sector 17")
		catalog = struct.unpack_from("<I", record, 71)[0]
		image.seek(catalog * SECTOR)
		block = image.read(64)
	platform = block[1]
	media = block[32 + 1]
	load_size = struct.unpack_from("<H", block, 32 + 6)[0]
	lba = struct.unpack_from("<I", block, 32 + 8)[0]
	return media, load_size, lba, platform
