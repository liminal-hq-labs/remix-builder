# Tests for reading a disc: the primary tree, the boot entry and extraction.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import pytest

from remix_engine import disctree
from remix_engine.isoread import IsoReadError, boot_entry, extract_tree, read_primary_tree, remove_tree


def test_the_primary_tree_has_every_path_under_its_own_name(synthetic_iso):
	tree = read_primary_tree(synthetic_iso)
	assert tree["i386/txtsetup.sif"].size > 0 and tree["i386"].is_folder
	assert "loader/isoboot.bin" in tree and "boot.catalog" not in tree


def test_the_boot_entry_is_no_emulation_with_load_size_4(synthetic_iso):
	media, load_size, lba, platform = boot_entry(synthetic_iso)
	assert (media, load_size, platform) == (0, 4, 0) and lba > 0


def test_a_file_that_is_not_a_disc_is_refused(tmp_path):
	text = tmp_path / "x.iso"
	text.write_bytes(bytes(40000))
	with pytest.raises(IsoReadError):
		read_primary_tree(text)
	with pytest.raises(IsoReadError):
		boot_entry(text)


def test_extraction_and_the_tree_listing_round_trip(synthetic_iso, tmp_path):
	target = tmp_path / "tree"
	extract_tree(synthetic_iso, target)
	with pytest.raises(IsoReadError):
		extract_tree(synthetic_iso, target)  # never into an existing folder
	entries = disctree.list_tree(target)
	paths = [e["path"] for e in entries]
	assert paths == sorted(paths, key=lambda p: p.encode()) and "i386/reactos.cab" in paths
	entry = next(e for e in entries if e["path"] == "loader/isombr.bin")
	assert entry["size"] == 432 and len(entry["sha256"]) == 64
	assert disctree.document(target)["schema"] == 1
	remove_tree(target)
	assert not target.exists()
