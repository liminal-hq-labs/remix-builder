# Helpers for the image tests: small FAT32 disks made and edited with mtools at a chosen host time, and stained registry hives.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import os
import struct
import subprocess
from pathlib import Path

from hive_fixture import binary, build_hive, dword, key
from remix_engine.image.hivenormal import checksum, filetime
from remix_engine.vm.mtools import PARTITION_OFFSET, FatImage
from vm_support import make_fat_image

EPOCH = 1796083200  # 2026-12-01 00:00:00 UTC, the remix epoch
HOST_FILETIME = filetime(1_700_000_000)
SID = "S-1-5-21-1-2-3-500"
CONFIG = "ReactOS/system32/config"


def stained(hive: bytes) -> bytearray:
	"""The hive as a guest leaves it: a clock time in the base block and in every key, and junk in a free cell at the end of the bin."""
	data = bytearray(hive)
	struct.pack_into("<Q", data, 12, HOST_FILETIME)
	position = 0x1000 + 32
	while position < len(data):
		size = struct.unpack_from("<i", data, position)[0]
		if data[position + 4 : position + 6] == b"nk":
			struct.pack_into("<Q", data, position + 8, HOST_FILETIME)
		position += abs(size)
	data += struct.pack("<i", 64) + b"junk" * 15  # a free cell: a positive size
	struct.pack_into("<I", data, 0x1000 + 8, len(data) - 0x1000)
	struct.pack_into("<I", data, 0x28, len(data) - 0x1000)
	struct.pack_into("<I", data, 0x1FC, checksum(data))
	return data


def software_hive() -> bytearray:
	profile = key({"ProfileLoadTimeLow": dword(0x11111111), "ProfileLoadTimeHigh": dword(0x22222222)})
	never_loaded = key({"ProfileLoadTimeLow": dword(0), "ProfileLoadTimeHigh": dword(0)})
	list_key = key(children={SID: profile, "S-1-5-18": never_loaded})
	tree = {"Microsoft": key(children={"Windows NT": key(children={"CurrentVersion": key(children={"ProfileList": list_key})})})}
	return stained(build_hive(tree))


def sam_hive() -> bytearray:
	logged_on = bytes(8) + struct.pack("<Q", HOST_FILETIME) + bytes(64)
	users = key(children={"000001F4": key({"F": binary(logged_on)}), "000001F5": key({"F": binary(bytes(80))}), "Names": key()})
	return stained(build_hive({"SAM": key(children={"Domains": key(children={"Account": key(children={"Users": users})})})}))


def key_times(data: bytes) -> set[int]:
	"""The last-write time of every live key in a hive."""
	times = set()
	position = 0x1000 + 32
	while position < len(data):
		size = struct.unpack_from("<i", data, position)[0]
		if size < 0 and data[position + 4 : position + 6] == b"nk":
			times.add(struct.unpack_from("<Q", data, position + 8)[0])
		position += abs(size)
	return times


def mtools(fat: FatImage, tool: str, *args: str, host_epoch: int) -> None:
	"""Run an mtools write at a host time (`SOURCE_DATE_EPOCH`, read as UTC), as the guest's clock stamps what it writes."""
	env = dict(os.environ, MTOOLS_SKIP_CHECK="1", SOURCE_DATE_EPOCH=str(host_epoch), TZ="UTC")
	subprocess.run(
		[tool, "-i", fat.spec, *args], check=True, capture_output=True, stdin=subprocess.DEVNULL, env=env, start_new_session=True
	)


def put(fat: FatImage, folder: Path, path: str, data: bytes, host_epoch: int) -> None:
	parts = path.split("/")
	for count in range(1, len(parts)):
		env = dict(os.environ, MTOOLS_SKIP_CHECK="1", SOURCE_DATE_EPOCH=str(host_epoch), TZ="UTC")
		subprocess.run(["mmd", "-i", fat.spec, "::/" + "/".join(parts[:count])], capture_output=True, env=env, check=False)
	source = folder / "put.tmp"
	source.write_bytes(data)
	mtools(fat, "mcopy", "-o", str(source), f"::/{path}", host_epoch=host_epoch)
	source.unlink()


def build_image(
	tmp_path: Path, name: str = "disk.img", host_epoch: int = 1_000_000_000, megabytes: int = 40, scratch: str = "PAGEFILE.SYS"
) -> FatImage:
	"""A FAT32 image as an install leaves it, written at a host time: a SOFTWARE and a SAM hive, a file that is not a hive, a long name,
	a nested folder and a deleted file whose data stays behind."""
	fat = make_fat_image(tmp_path / name, megabytes=megabytes)
	with open(fat.image, "r+b") as raw:  # mformat picks the volume serial from the clock; an install fixes it
		for sector in (0, 6):  # the boot sector and its backup
			raw.seek(PARTITION_OFFSET + sector * 512 + 67)
			raw.write(b"\x21\xf3\x3c\xd0")
	for file_name, data in {"SOFTWARE": software_hive(), "SAM": sam_hive(), "notahive.txt": bytearray(b"hello")}.items():
		put(fat, tmp_path, f"{CONFIG}/{file_name}", bytes(data), host_epoch)
	put(fat, tmp_path, f"{CONFIG}/A Longer Name.txt", b"long", host_epoch)
	put(fat, tmp_path, scratch, b"x" * 5000, host_epoch)
	mtools(fat, "mdel", f"::/{scratch}", host_epoch=host_epoch)
	return fat
