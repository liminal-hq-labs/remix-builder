# Tests for the path lock: a second holder is refused with who has it, and a released lock is free again.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import os

import pytest

from remix_engine.errors import EngineError
from remix_engine.locks import LockBusyError, PathLock


class FakeProcs:
	def started_at(self, pid):
		return 1700000000.0


def test_a_second_holder_is_refused_with_who_has_it(tmp_path):
	path = tmp_path / "locks" / "build.lock"
	with PathLock(path, "remix build demo", procs=FakeProcs()):
		with pytest.raises(LockBusyError) as refused:
			PathLock(path, "remix build other").acquire()
		message = str(refused.value)
		assert "build.lock" in message and f"pid {os.getpid()}" in message and "started 2023-11-1" in message
		assert "remix build demo" in message
		assert isinstance(refused.value, EngineError) and refused.value.code == "build.locked"
	with PathLock(path, "remix build other"):  # released, so free again
		pass


def test_two_locks_on_different_paths_do_not_collide(tmp_path):
	with PathLock(tmp_path / "a.lock", "a"), PathLock(tmp_path / "b.lock", "b"):
		pass
