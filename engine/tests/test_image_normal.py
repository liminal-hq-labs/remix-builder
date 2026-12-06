# The normal form: the FAT walker, the in-place hive rewrite and the whole thing on a small FAT32 image, as `rl`'s tests ran it, plus
# the partition offset read from the MBR.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import struct

import pytest

from remix_engine.image.fatwalk import read_entries, walk_directories
from remix_engine.image.hivenormal import HiveNormalError, checksum, filetime, normalise_hive
from remix_engine.image.normalform import NormalFormError, apply_normal_form, dos_date_and_time
from remix_engine.image.partition import partition_offset
from remix_engine.vm.fatcheck import FatCheckError, open_checked, read_fat
from remix_engine.vm.hive import Hive
from remix_engine.vm.mtools import PARTITION_OFFSET
from test_image_support import CONFIG, EPOCH, build_image, key_times, put, sam_hive, software_hive
from vm_support import write_mbr

SID = "S-1-5-21-1-2-3-500"


def test_the_hive_normal_form_sets_times_zeroes_free_cells_and_fixes_the_checksum():
	data = software_hive()
	size = len(data)
	report = normalise_hive(data, EPOCH, "SOFTWARE", "SOFTWARE")
	assert len(data) == size
	assert key_times(data) == {filetime(EPOCH)} and report.keys_stamped >= 6
	assert struct.unpack_from("<Q", data, 12)[0] == filetime(EPOCH)
	assert report.free_cells_zeroed == 1 and b"junk" not in data
	assert struct.unpack_from("<I", data, 0x1FC)[0] == checksum(data)
	profile = Hive(bytes(data)).open_key(r"Microsoft\Windows NT\CurrentVersion\ProfileList\\" + SID)
	assert profile.value("ProfileLoadTimeLow").dword() == filetime(EPOCH) & 0xFFFFFFFF
	assert profile.value("ProfileLoadTimeHigh").dword() == filetime(EPOCH) >> 32
	assert report.profile_times == 1  # the profile that never loaded keeps its zeros


def test_the_hive_normal_form_is_idempotent_and_ignores_the_host_clock():
	first, other = software_hive(), software_hive()
	for index in range(12, 20):  # the same hive, stamped at another time
		other[index] ^= 0x5A
	normalise_hive(first, EPOCH, "a", "SOFTWARE")
	normalise_hive(other, EPOCH, "b", "SOFTWARE")
	assert first == other
	again = bytearray(first)
	assert normalise_hive(again, EPOCH, "a", "SOFTWARE").free_cells_zeroed == 0 and again == first
	assert software_hive() != first


def test_sam_last_logon_is_set_only_for_an_account_that_has_one():
	data = sam_hive()
	report = normalise_hive(data, EPOCH, "SAM", "SAM")
	users = Hive(bytes(data)).open_key(r"SAM\Domains\Account\Users")
	logons = {user.name: struct.unpack_from("<Q", user.value("F").data, 8)[0] for user in users.subkeys() if user.value("F")}
	assert logons == {"000001F4": filetime(EPOCH), "000001F5": 0} and report.last_logons == 1


def test_a_dirty_or_broken_hive_is_refused():
	dirty = software_hive()
	struct.pack_into("<I", dirty, 4, 7)
	with pytest.raises(HiveNormalError, match="dirty"):
		normalise_hive(dirty, EPOCH, "SYSTEM", "SYSTEM")
	torn = software_hive()
	struct.pack_into("<I", torn, 0x28, 10_000_000)
	with pytest.raises(HiveNormalError, match="bins end"):
		normalise_hive(torn, EPOCH, "SYSTEM", "SYSTEM")
	with pytest.raises(HiveNormalError, match="not a registry hive"):
		normalise_hive(bytearray(b"MZ" + bytes(8000)), EPOCH, "x", "")


def test_the_dos_date_of_the_epoch():
	date, time = dos_date_and_time(EPOCH)
	assert (date >> 9) + 1980 == 2026 and (date >> 5) & 15 == 12 and date & 31 == 1 and time == 0
	with pytest.raises(NormalFormError):
		dos_date_and_time(100)


def directory_times(image):
	"""Every live entry's (create, access, modify) fields and every deleted slot's bytes, by path."""
	found = {}
	with open_checked(image, PARTITION_OFFSET, write=False) as (disk, volume):
		fat = read_fat(disk, volume)
		for directory in walk_directories(disk, volume, fat):
			for entry in read_entries(directory.data):
				raw = bytes(directory.data[entry.offset : entry.offset + 32])
				if entry.deleted:
					found[f"{directory.path}/<deleted {entry.offset}>".lstrip("/")] = raw
				elif not entry.is_long_name_part and not entry.is_label:
					found[f"{directory.path}/{entry.name}".lstrip("/")] = (raw[13:20], raw[22:26])
	return found


@pytest.fixture
def built_image(tmp_path):
	return build_image(tmp_path)


def test_the_walker_sees_long_names_and_folders(built_image):
	times = directory_times(built_image.image)
	assert "ReactOS/SYSTEM32/CONFIG/SOFTWARE" in times and "ReactOS/SYSTEM32/CONFIG/." in times
	assert "ReactOS/SYSTEM32/CONFIG/A Longer Name.txt" in times


def test_the_normal_form_stamps_every_entry_blanks_deleted_ones_and_normalises_hives(built_image):
	before = directory_times(built_image.image)
	assert any("<deleted" in path for path in before)
	report = apply_normal_form(built_image.image, EPOCH)
	after = directory_times(built_image.image)
	date, time = dos_date_and_time(EPOCH)
	expected = (struct.pack("<BHHH", 0, time, date, date), struct.pack("<HH", time, date))
	live = {path: value for path, value in after.items() if "<deleted" not in path}
	assert live and all(value == expected for value in live.values())
	assert all(value == bytes([0xE5]) + bytes(31) for path, value in after.items() if "<deleted" in path)
	assert report.deleted_entries_blanked == 1 and report.hives == 2 and report.entries_stamped > 0
	software = built_image.read(f"{CONFIG}/SOFTWARE")
	assert key_times(software) == {filetime(EPOCH)} and b"junk" not in software
	assert built_image.read(f"{CONFIG}/notahive.txt") == b"hello"
	assert built_image.exists(f"{CONFIG}/SAM")


def test_the_normal_form_is_idempotent(built_image):
	apply_normal_form(built_image.image, EPOCH)
	once = hashlib.sha256(built_image.image.read_bytes()).hexdigest()
	assert apply_normal_form(built_image.image, EPOCH).entries_stamped == 0
	assert hashlib.sha256(built_image.image.read_bytes()).hexdigest() == once


def test_two_images_that_differ_only_in_times_and_a_deleted_entry_reach_the_same_bytes(tmp_path):
	first = build_image(tmp_path, "one.img", host_epoch=1_000_000_000)
	second = build_image(tmp_path, "two.img", host_epoch=1_700_000_000, scratch="OTHER.TMP")
	assert first.image.read_bytes() != second.image.read_bytes()
	apply_normal_form(first.image, EPOCH)
	apply_normal_form(second.image, EPOCH)
	assert first.image.read_bytes() == second.image.read_bytes()


def test_a_dirty_hive_stops_the_normal_form(built_image, tmp_path):
	dirty = software_hive()
	struct.pack_into("<I", dirty, 4, 9)
	put(built_image, tmp_path, f"{CONFIG}/SOFTWARE", bytes(dirty), 1_000_000_000)
	with pytest.raises(NormalFormError, match="dirty"):
		apply_normal_form(built_image.image, EPOCH)


def test_the_partition_offset_is_read_from_the_mbr(tmp_path):
	built = build_image(tmp_path, "one.img", megabytes=8)
	assert partition_offset(built.image) == PARTITION_OFFSET
	write_mbr(built.image, start=PARTITION_OFFSET, length=4 * 1024 * 1024, kind=0x0B)
	assert partition_offset(built.image) == PARTITION_OFFSET
	blank = tmp_path / "blank.img"
	blank.write_bytes(bytes(4096))
	with pytest.raises(FatCheckError):
		partition_offset(blank)
