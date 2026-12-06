# The parts writer and zeroing free clusters: names, zero chunks, the manifest's bytes, a round trip and the read-back check, on a small
# FAT32 image (64 MiB, 1 MiB chunks) made with mtools.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import json
import shutil

import pytest

from remix_engine.image.hivenormal import filetime
from remix_engine.image.normalform import NORMAL_FORM_VERSION, apply_normal_form
from remix_engine.image.parts import PartsError, make_parts, part_name, read_back, read_parts, workers_for
from remix_engine.image.zerofree import ZeroFreeError, dig_holes, zero_free_clusters
from remix_engine.vm.mtools import PARTITION_OFFSET, FatImage
from test_image_support import CONFIG, EPOCH, build_image, key_times, mtools, put
from vm_support import make_fat_image

pytestmark = pytest.mark.skipif(shutil.which("zstd") is None, reason="needs zstd")

MIB = 1024 * 1024


def raw_image(tmp_path, pieces, name="disk.img"):
	"""A raw image from (kind, length) pieces: 'zero' or 'data' (bytes that repeat, so the image is the same in every run)."""
	data = b"".join(bytes(length) if kind == "zero" else bytes((index * 7 + 3) % 251 for index in range(length)) for kind, length in pieces)
	path = tmp_path / name
	path.write_bytes(data)
	return path, data


def parts_in(tmp_path, name="parts"):
	folder = tmp_path / name
	folder.mkdir()
	return folder


def test_names_are_byte_ranges():
	assert part_name(0, 8388608) == "0-8388608.img.zst"
	assert part_name(8388608, 8388608) == "8388608-16777216.img.zst"


def test_every_chunk_gets_a_part_and_they_join_back_to_the_image(tmp_path):
	image, data = raw_image(tmp_path, [("data", MIB), ("zero", MIB * 2), ("data", MIB + 1000)])
	out = parts_in(tmp_path)
	result = make_parts(image, out, MIB, level=3)
	assert result.size == len(data) and result.parts == 5 and result.zero_parts == 2
	names = sorted(path.name for path in out.iterdir())
	assert names == sorted(["manifest.json", *(part_name(start, MIB) for start in range(0, len(data), MIB))])
	assert read_parts(out) == data
	assert result.sha256 == hashlib.sha256(data).hexdigest() == read_back(out)


def test_the_manifest_bytes_are_those_rl_wrote(tmp_path):
	image, data = raw_image(tmp_path, [("data", MIB), ("zero", MIB * 3)])
	out = parts_in(tmp_path)
	result = make_parts(image, out, MIB, level=3, normal_form=NORMAL_FORM_VERSION)
	golden = (
		'{\n "image": "remix.img",\n "size": 4194304,\n "chunk": 1048576,\n "level": 3,\n "parts": 4,\n "zeroParts": 3,\n'
		f' "compressedBytes": {result.compressed_bytes},\n "sha256": "{hashlib.sha256(data).hexdigest()}",\n "normalForm": 1\n}}'
	)
	assert (out / "manifest.json").read_bytes() == golden.encode()  # json.dumps(indent=1), this key order, no trailing newline
	assert result.compressed_bytes == sum(path.stat().st_size for path in out.glob("*.zst"))


def test_the_normal_form_key_is_left_out_when_none_was_applied(tmp_path):
	image, _ = raw_image(tmp_path, [("zero", MIB)])
	out = parts_in(tmp_path)
	make_parts(image, out, MIB, level=3)
	assert "normalForm" not in json.loads((out / "manifest.json").read_text())


def test_a_short_last_chunk_holds_only_its_bytes(tmp_path):
	image, data = raw_image(tmp_path, [("zero", MIB + 10)])
	out = parts_in(tmp_path)
	make_parts(image, out, MIB, level=3)
	assert read_parts(out) == data and read_back(out) == hashlib.sha256(data).hexdigest()


def test_parts_are_identical_across_runs(tmp_path):
	image, _ = raw_image(tmp_path, [("data", MIB), ("zero", MIB)])
	one, two = parts_in(tmp_path, "one"), parts_in(tmp_path, "two")
	make_parts(image, one, MIB, level=3, workers=1)
	make_parts(image, two, MIB, level=3, workers=3)
	assert sorted(path.name for path in one.iterdir()) == sorted(path.name for path in two.iterdir())
	for path in one.iterdir():
		assert path.read_bytes() == (two / path.name).read_bytes()


@pytest.mark.parametrize("chunk", [1000, MIB + 1, 1024])
def test_a_bad_chunk_size_is_refused(tmp_path, chunk):
	image, _ = raw_image(tmp_path, [("zero", MIB)])
	with pytest.raises(PartsError, match="power of two"):
		make_parts(image, parts_in(tmp_path), chunk)


def test_the_read_back_finds_a_damaged_missing_or_extra_part(tmp_path):
	image, _ = raw_image(tmp_path, [("data", MIB), ("zero", MIB)])
	out = parts_in(tmp_path)
	make_parts(image, out, MIB, level=3)
	first = out / part_name(0, MIB)
	good = first.read_bytes()
	first.write_bytes(good[:-5])
	with pytest.raises(PartsError, match="zstd could not read"):
		read_back(out)
	first.write_bytes(b"not zstd at all")
	with pytest.raises(PartsError, match="zstd could not read"):
		read_back(out)
	first.unlink()
	with pytest.raises(PartsError, match="cannot be read"):
		read_back(out)
	first.write_bytes(good)
	(out / "stray.txt").write_text("x")
	with pytest.raises(PartsError, match="does not name"):
		read_back(out)


def test_the_workers_fit_the_budget():
	assert 1 <= workers_for(8 * MIB, 19) <= 8
	assert workers_for(8 * MIB, 19, budget=1) == 1


def test_deleted_data_is_zeroed_and_live_data_is_kept(tmp_path):
	fat = make_fat_image(tmp_path / "z.img", megabytes=8)
	secret, kept = b"DELETED-DATA-" * 4000, b"LIVE-DATA-" * 4000
	put(fat, tmp_path, "gone.bin", secret, 1_700_000_000)
	put(fat, tmp_path, "live.bin", kept, 1_700_000_000)
	mtools(fat, "mdel", "::/gone.bin", host_epoch=1_700_000_000)
	assert secret[:13] in fat.image.read_bytes()  # a delete leaves the data behind
	result = zero_free_clusters(fat.image)
	assert result.zeroed_clusters > 0 and result.free_clusters >= result.zeroed_clusters
	assert b"DELETED-DATA-" not in fat.image.read_bytes()
	assert fat.read("live.bin") == kept
	assert zero_free_clusters(fat.image).zeroed_clusters == 0  # nothing left to clear


def test_the_size_of_the_image_does_not_change_and_holes_can_be_punched(tmp_path):
	fat = make_fat_image(tmp_path / "z.img", megabytes=8)
	zero_free_clusters(fat.image)
	assert isinstance(dig_holes(fat.image), bool)
	assert fat.image.stat().st_size == PARTITION_OFFSET + 8 * MIB


def test_a_disk_without_a_partition_is_refused(tmp_path):
	blank = tmp_path / "blank.img"
	blank.write_bytes(bytes(PARTITION_OFFSET + 4096))
	with pytest.raises(ZeroFreeError, match="boot sector|MBR"):
		zero_free_clusters(blank)


def test_the_normalised_copy_round_trips_through_the_parts(tmp_path):
	built = build_image(tmp_path, megabytes=64)
	golden = built.image.read_bytes()
	zero_free_clusters(built.image)
	apply_normal_form(built.image, EPOCH)
	out = parts_in(tmp_path)
	result = make_parts(built.image, out, MIB, level=3, normal_form=NORMAL_FORM_VERSION)
	assert built.image.read_bytes() != golden and result.zero_parts > 40
	joined = tmp_path / "joined.img"
	joined.write_bytes(read_parts(out))
	assert joined.read_bytes() == built.image.read_bytes() and read_back(out) == result.sha256
	assert key_times(FatImage(joined).read(f"{CONFIG}/SOFTWARE")) == {filetime(EPOCH)}
