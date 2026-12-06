# Tests for SHA-256 sums: the `sha256sum` format, relative names and what a check reports.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import pytest

from remix_engine.hashing import SumsError, check_sums, list_files, sha256_file, sums_text

ABC = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"


def test_sha256_file(tmp_path):
	path = tmp_path / "abc"
	path.write_bytes(b"abc")
	assert sha256_file(path) == ABC


def test_sums_text_lists_folders_sorted_with_relative_names(tmp_path):
	(tmp_path / "b").mkdir()
	(tmp_path / "b" / "two").write_bytes(b"abc")
	(tmp_path / "a").write_bytes(b"abc")
	assert sums_text([tmp_path], base=tmp_path) == f"{ABC}  a\n{ABC}  b/two\n"
	assert sums_text([]) == ""


def test_a_missing_input_is_an_error(tmp_path):
	with pytest.raises(SumsError, match="no such file"):
		list_files([tmp_path / "nope"])


def test_check_sums_reports_failures_missing_files_and_bad_lines(tmp_path):
	(tmp_path / "good").write_bytes(b"abc")
	(tmp_path / "bad").write_bytes(b"abd")
	sums = tmp_path / "SHA256SUMS"
	sums.write_text(f"{ABC}  good\n{ABC}  bad\n{ABC}  gone\n\n")
	result = check_sums(sums)
	assert (result.checked, result.failed, result.missing, result.ok) == (2, ["bad"], ["gone"], False)
	sums.write_text(f"{ABC}  good\n")
	assert check_sums(sums).ok
	sums.write_text("not a sum\n")
	with pytest.raises(SumsError, match="line 1"):
		check_sums(sums)
