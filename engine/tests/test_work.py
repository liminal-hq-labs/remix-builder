# Tests for the work folder helper.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
from remix_engine.work import SUBFOLDERS, ensure


def test_ensure_makes_the_subfolder(tmp_path):
	assert ensure(tmp_path, "extract", "abc") == tmp_path / "extract" / "abc" and (tmp_path / "extract" / "abc").is_dir()
	assert "locks" in SUBFOLDERS
