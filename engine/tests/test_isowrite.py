# Tests for the disc writer: the fork's flags, reproducible bytes, the boot entry and hybrid record, the volume and publisher, the
# names FreeLoader cannot read, and the read-back that refuses a disc that does not match its tree.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import os
import struct
from pathlib import Path

import pytest

import fakedisc
from remix_engine import isoread, isowrite
from remix_engine.errors import EngineError

pytestmark = pytest.mark.skipif(not fakedisc.tools_present(), reason="needs mkisofs, gcab and xorriso")
EPOCH = 1796083200
PUBLISHER = "Liminal HQ Labs (unofficial ReactOS remaster)"


def listing(tree: Path) -> dict[str, tuple[int, str]]:
	return {
		path.relative_to(tree).as_posix(): (path.stat().st_size, hashlib.sha256(path.read_bytes()).hexdigest())
		for path in tree.rglob("*")
		if path.is_file()
	}


@pytest.fixture
def tree(tmp_path):
	return fakedisc.build_tree(tmp_path / "tree", tmp_path / "cab")


def write(tree, out, scratch, volume="Sunset", **options):
	return isowrite.write_iso(tree, out, scratch, isowrite.detect_writer(), EPOCH, volume, PUBLISHER, listing(tree), **options)


def test_two_writes_of_one_tree_are_byte_identical(tree, tmp_path):
	one = write(tree, tmp_path / "one.iso", tmp_path / "s1")
	os.utime(tree / "freeldr.ini", (1, 1))
	two = write(tree, tmp_path / "two.iso", tmp_path / "s2")
	assert one.read_bytes() == two.read_bytes()


def test_the_boot_entry_the_hybrid_record_the_publisher_and_the_volume(tree, tmp_path):
	iso = write(tree, tmp_path / "a.iso", tmp_path / "s")
	media, load, lba, platform = isoread.boot_entry(iso)
	assert (media, load, platform) == (0, 4, 0)
	assert isoread.read_primary_tree(iso)["loader/isoboot.bin"].extent == lba
	raw = iso.read_bytes()
	assert raw[510:512] == b"\x55\xaa" and raw[446 + 4] == 0x96 and struct.unpack_from("<I", raw, 432)[0] == lba * 4
	descriptor = raw[16 * 2048 : 17 * 2048]
	assert descriptor[40:72].rstrip() == b"Sunset" and descriptor[318:446].rstrip() == PUBLISHER.encode()
	assert descriptor[446:574].rstrip() == PUBLISHER.encode() and descriptor[190:222].rstrip() == b"Sunset"
	assert b"MKI " not in raw[17 * 2048 : 18 * 2048]


def test_the_boot_files_come_first_on_the_disc(tree, tmp_path):
	iso = write(tree, tmp_path / "a.iso", tmp_path / "s")
	records = isoread.read_primary_tree(iso)
	first = min((record.extent, path) for path, record in records.items() if not record.is_folder)
	assert first[1] in ("boot.catalog", "loader/isoboot.bin")
	assert records["loader/isoboot.bin"].extent < records["freeldr.ini"].extent


def test_the_written_disc_has_no_joliet_no_rock_ridge_and_no_boot_info_table(tree, tmp_path):
	iso = write(tree, tmp_path / "a.iso", tmp_path / "s")
	raw = iso.read_bytes()
	escapes = [raw[(16 + n) * 2048 + 88 : (16 + n) * 2048 + 91] for n in range(1, 4)]
	assert not any(escape in (b"%/@", b"%/C", b"%/E") for escape in escapes)  # no Joliet; level 4 writes the ISO 9660:1999 tree
	assert b"RRIP" not in raw[:200_000] and b"SP\x07\x01\xbe\xef" not in raw[:200_000]
	boot = isoread.read_primary_tree(iso)["loader/isoboot.bin"]
	assert raw[boot.extent * 2048 : boot.extent * 2048 + boot.size] == (tree / "loader/isoboot.bin").read_bytes()


def test_the_writer_command_line_follows_the_fork_for_cdrtools_and_cdrkit():
	tools = isowrite.Writer("/x/mkisofs", "mkisofs", "3.02a09")
	kit = isowrite.Writer("/x/genisoimage", "genisoimage", "1.1.11")
	args = (Path("o"), Path("s"), Path("p"), "V", "P")
	cdrtools = isowrite.writer_command(tools, *args)
	assert (
		cdrtools[cdrtools.index("-eltorito-platform") + 1] == "x86"
		and "-duplicates-once" in cdrtools
		and "-boot-info-table" not in cdrtools
	)
	assert {"-iso-level", "-no-emul-boot", "-no-cache-inodes", "-graft-points", "-path-list"} <= set(cdrtools)
	assert "-J" not in cdrtools and "-R" not in cdrtools and "-r" not in cdrtools
	cdrkit = isowrite.writer_command(kit, *args)
	assert cdrkit[cdrkit.index("-b") + 1] == "loader/isoboot.bin" and "-c" in cdrkit and "-duplicates-once" not in cdrkit
	assert cdrkit[cdrkit.index("-boot-load-size") + 1] == "4" and cdrkit[cdrkit.index("-hide") + 1] == "boot.catalog"


def test_the_writer_version_text_names_cdrtools_and_cdrkit():
	assert isowrite.parse_writer_version("mkisofs 3.02a09 (linux)") == ("mkisofs", "3.02a09")
	assert isowrite.parse_writer_version("mkisofs 2.01 (cdrkit)") == ("genisoimage", "2.01")
	assert isowrite.parse_writer_version("nonsense") is None


def test_graft_points_escape_backslash_and_equals():
	assert isowrite.graft_name("a=b\\c") == "a\\=b\\\\c"


def test_a_name_freeloader_would_overflow_is_refused(tree, tmp_path):
	(tree / "i386" / ("n" * 32)).write_bytes(b"x")
	with pytest.raises(EngineError) as refused:
		write(tree, tmp_path / "a.iso", tmp_path / "s")
	assert refused.value.code == "key.unsupported" and not (tmp_path / "a.iso").exists()


def test_a_tree_without_the_boot_image_is_refused(tree, tmp_path):
	(tree / "loader" / "isoboot.bin").unlink()
	with pytest.raises(EngineError) as refused:
		write(tree, tmp_path / "a.iso", tmp_path / "s")
	assert refused.value.code == "file.missing"


def test_the_read_back_refuses_a_disc_that_differs_from_the_plan(tree, tmp_path):
	iso = write(tree, tmp_path / "a.iso", tmp_path / "s")
	plan = listing(tree)
	isowrite.read_back(iso, plan)
	wrong = dict(plan, **{"freeldr.ini": (plan["freeldr.ini"][0], "0" * 64)})
	with pytest.raises(EngineError) as bad_hash:
		isowrite.read_back(iso, wrong)
	assert bad_hash.value.code == "guard.mismatch" and bad_hash.value.subject == "freeldr.ini"
	with pytest.raises(EngineError) as extra:
		isowrite.read_back(iso, {**plan, "zzz.txt": (1, "0" * 64)})
	assert extra.value.code == "guard.mismatch" and extra.value.subject == "zzz.txt"
	raw = bytearray(iso.read_bytes())
	raw[510:512] = b"\0\0"
	broken = tmp_path / "broken.iso"
	broken.write_bytes(bytes(raw))
	with pytest.raises(EngineError):
		isowrite.read_back(broken, plan)


def test_a_disc_is_not_left_behind_when_the_read_back_fails(tree, tmp_path):
	plan = listing(tree)
	plan["freeldr.ini"] = (plan["freeldr.ini"][0], "0" * 64)
	with pytest.raises(EngineError):
		isowrite.write_iso(tree, tmp_path / "a.iso", tmp_path / "s", isowrite.detect_writer(), EPOCH, "V", PUBLISHER, plan)
	assert not (tmp_path / "a.iso").exists() and not (tmp_path / "a.iso.part").exists()
