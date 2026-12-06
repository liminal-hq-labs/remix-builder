# Where the installed system's partition starts, read from the disk's MBR instead of assumed: the first partition of a FAT type.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import os
from pathlib import Path

from ..vm.fatcheck import FatCheckError, partition_table

FAT_TYPES = frozenset({0x01, 0x04, 0x06, 0x0B, 0x0C, 0x0E, 0x96})  # FAT12/16/32 with and without LBA, and the base disc's own 0x96


def partition_offset(image: Path) -> int:
	"""The byte offset of the image's first FAT partition. Raises `FatCheckError` for an image with no usable partition table."""
	path = Path(image)
	with open(path, "rb") as disk:
		entries = partition_table(disk, os.fstat(disk.fileno()).st_size)
	for kind, start, _length in entries:
		if kind in FAT_TYPES:
			return start
	if not entries:
		raise FatCheckError("mbr", f"{path} has no partition")
	return entries[0][1]
