# Shared fixtures: a work folder outside any checkout, and the synthetic fork disc, built once per session.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import os
from pathlib import Path

import pytest

import fakedisc

PROXY_DEFAULT = Path("/mnt/games/scratch/remix-builder/base/afterglow-65534646.iso")


@pytest.fixture
def work(tmp_path):
	return tmp_path / "work"


@pytest.fixture(scope="session")
def synthetic_iso(tmp_path_factory):
	if not fakedisc.tools_present():
		pytest.skip("needs mkisofs, gcab and xorriso")
	folder = tmp_path_factory.mktemp("fork")
	return fakedisc.make_fork_disc(folder / "fork.iso", folder)


@pytest.fixture(scope="session")
def rl_iso(tmp_path_factory):
	if not fakedisc.tools_present():
		pytest.skip("needs mkisofs, gcab and xorriso")
	folder = tmp_path_factory.mktemp("rl")
	return fakedisc.make_fork_disc(folder / "rl.iso", folder, rl=True)


@pytest.fixture(scope="session")
def proxy_iso():
	path = Path(os.environ.get("REMIX_PROXY_ISO", PROXY_DEFAULT))
	if not path.is_file():
		pytest.skip(f"the proxy disc is not at {path}")
	return path
