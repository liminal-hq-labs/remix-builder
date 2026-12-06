# Tests for the remix disc build on the synthetic disc.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json

import pytest

import fakedisc
from remix_engine.commands import remix_iso
from test_delta_support import Base, disc_files


@pytest.fixture(scope="module")
def base(tmp_path_factory):
	if not fakedisc.tools_present():
		pytest.skip("needs mkisofs, gcab and xorriso")
	return Base(tmp_path_factory.mktemp("delta"))


def test_identity(base):
	folder = base.remix()
	stage = base.stage()
	result = remix_iso.build(folder, base.kit, stage, work=base.work)
	print(result)
	files = disc_files(result.iso)
	print(sorted(files))
	print(json.loads(result.payload.read_text())["disc"])
