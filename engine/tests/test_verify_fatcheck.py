# Tests for the checks that run before the installed disk is read, on small FAT32 images made in the test, and for reading it with mtools.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import shutil
import struct

import pytest

from remix_engine.vm.fatcheck import FatCheckError, validate_image
from remix_engine.vm.mtools import PARTITION_OFFSET, MtoolsError
from vm_support import make_fat_image, put, write_mbr

pytestmark = pytest.mark.skipif(shutil.which("mformat") is None, reason="needs mtools")

BOOT = PARTITION_OFFSET


def poke(image, position, data):
	with open(image, "r+b") as disk:
		disk.seek(position)
		disk.write(data)


def peek(image, position, length):
	with open(image, "rb") as disk:
		disk.seek(position)
		return disk.read(length)


@pytest.fixture
def fat(tmp_path):
	return make_fat_image(tmp_path / "disk.img")


def fat_entry_position(image, fat_index, cluster):
	boot = peek(image, BOOT, 512)
	bytes_per_sector, reserved, sectors_per_fat = (
		struct.unpack_from("<H", boot, 11)[0],
		struct.unpack_from("<H", boot, 14)[0],
		struct.unpack_from("<I", boot, 36)[0],
	)
	return BOOT + (reserved + fat_index * sectors_per_fat) * bytes_per_sector + cluster * 4


def test_a_good_image_validates_with_its_geometry(fat):
	volume = validate_image(fat.image, PARTITION_OFFSET)
	assert volume.mirrored and volume.active_fat == 0 and volume.fat_count == 2
	assert volume.cluster_bytes == volume.sectors_per_cluster * volume.bytes_per_sector


def test_files_are_listed_read_and_found_without_regard_to_case(fat, tmp_path):
	put(fat, "ReactOS/system32/config/SOFTWARE", b"hive", tmp_path)
	put(fat, "Documents and Settings/Default User/NTUSER.DAT", b"user", tmp_path)
	listing = fat.list_files()
	assert "Documents and Settings/Default User/NTUSER.DAT" in listing and "ReactOS/system32/config/SOFTWARE" in listing
	assert "ReactOS/system32/" not in listing and "ReactOS/system32" not in listing  # folders are not files
	assert fat.read("reactos/SYSTEM32/config/software") == b"hive"
	assert fat.exists("ReactOS/system32") and not fat.exists("ReactOS/nothing")
	destination = tmp_path / "copy.bin"
	fat.copy_out("Documents and Settings/Default User/NTUSER.DAT", destination)
	assert destination.read_bytes() == b"user"


def test_reading_never_changes_the_image(fat, tmp_path):
	put(fat, "a.txt", b"x" * 5000, tmp_path)
	before = fat.image.read_bytes()
	fat.list_files()
	fat.read("a.txt")
	assert fat.image.read_bytes() == before


def test_contradictory_fat_mirrors_are_refused(fat):
	poke(fat.image, fat_entry_position(fat.image, 1, 9), struct.pack("<I", 0x0FFFFFFF))
	with pytest.raises(FatCheckError, match="FAT mirror"):
		validate_image(fat.image, PARTITION_OFFSET)
	with pytest.raises(MtoolsError, match="FAT mirror"):
		fat.list_files()


@pytest.mark.parametrize(
	("position", "pack", "value", "rule"),
	[
		(11, "<H", 3000, "bytes per sector"),
		(13, "<B", 3, "sectors per cluster"),
		(14, "<H", 0, "reserved sectors"),
		(16, "<B", 0, "FAT count"),
		(36, "<I", 0, "not FAT32"),
		(44, "<I", 1, "root cluster"),
		(36, "<I", 1 << 30, "FAT geometry"),
	],
)
def test_out_of_range_geometry_is_refused(fat, position, pack, value, rule):
	poke(fat.image, BOOT + position, struct.pack(pack, value))
	with pytest.raises(FatCheckError, match=rule):
		validate_image(fat.image, PARTITION_OFFSET)


def test_a_chain_that_leaves_the_data_area_is_refused(fat):
	for index in (0, 1):
		poke(fat.image, fat_entry_position(fat.image, index, 12), struct.pack("<I", 0x0FFFF000))
	with pytest.raises(FatCheckError, match="cluster chain"):
		validate_image(fat.image, PARTITION_OFFSET)


def test_a_partition_start_that_is_not_the_mbrs_is_refused(fat):
	with pytest.raises(FatCheckError, match="partition start"):
		validate_image(fat.image, PARTITION_OFFSET + 512)


def test_a_disk_without_a_partition_table_is_unsupported(tmp_path):
	path = tmp_path / "blank.img"
	path.write_bytes(bytes(PARTITION_OFFSET + 4096))
	with pytest.raises(FatCheckError, match="MBR"):
		validate_image(path, PARTITION_OFFSET)
	write_mbr(path, kind=0x07)
	with pytest.raises(FatCheckError, match="not FAT32"):
		validate_image(path, PARTITION_OFFSET)
	with pytest.raises(FatCheckError, match="not a regular file"):
		validate_image(tmp_path, PARTITION_OFFSET)
