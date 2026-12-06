# An exclusive lock on a shared path (a disk, a cache folder), held by an open file description so it ends with the process. A lock
# file records who holds it, so a refusal can say so. Adapted from reactos-liminal 52b7653 `vmlock.py`; the process-start lookup
# is the part of its `procinfo.py` the lock needs.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import fcntl
import json
import os
import time
from pathlib import Path

from .errors import EngineError


class LockBusyError(EngineError):
	"""Another process holds the lock."""

	def __init__(self, message: str):
		super().__init__("build.locked", message)


class ProcTable:
	"""The real /proc, behind a small interface so a test can fake the clock."""

	def started_at(self, pid: int) -> float | None:
		"""The process's start as seconds since the epoch, or None. The name field may hold spaces and brackets, so the fields of
		/proc/PID/stat are counted from the last closing bracket."""
		try:
			text = Path(f"/proc/{pid}/stat").read_text()
			boot_time = next(int(line.split()[1]) for line in Path("/proc/stat").read_text().splitlines() if line.startswith("btime "))
		except (OSError, StopIteration):
			return None
		ticks = int(text[text.rindex(")") + 2 :].split()[19])
		return boot_time + ticks / os.sysconf("SC_CLK_TCK")


def describe_start(started_at: float | None) -> str:
	return time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(started_at)) if started_at else "at an unknown time"


class PathLock:
	"""`with PathLock(path, "what it protects"):`. The lock file stays on disk; only the flock matters."""

	def __init__(self, path: Path, purpose: str, procs: ProcTable | None = None):
		self.path = Path(path)
		self.purpose = purpose
		self.procs = procs or ProcTable()
		self._handle = None

	def holder(self) -> dict:
		try:
			return json.loads(self.path.read_text())
		except (OSError, ValueError):
			return {}

	def acquire(self) -> "PathLock":
		self.path.parent.mkdir(parents=True, exist_ok=True)
		handle = open(self.path, "a+")  # noqa: SIM115 (held until release)
		try:
			fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
		except OSError as error:
			handle.close()
			held = self.holder()
			who = f"pid {held['pid']}, started {describe_start(held.get('started_at'))}, for {held.get('purpose', 'something')}"
			raise LockBusyError(f"{self.path} is in use by {who if 'pid' in held else 'another process'}") from error
		pid = os.getpid()
		handle.seek(0)
		handle.truncate()
		handle.write(json.dumps({"pid": pid, "started_at": self.procs.started_at(pid) or time.time(), "purpose": self.purpose}))
		handle.flush()
		self._handle = handle
		return self

	def release(self) -> None:
		if self._handle is not None:
			self._handle.close()  # closing drops the flock
			self._handle = None

	def __enter__(self) -> "PathLock":
		return self.acquire()

	def __exit__(self, *_exc) -> None:
		self.release()
