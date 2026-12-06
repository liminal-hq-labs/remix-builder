# The event writer (`--events FD`, docs/events.md version 1): one JSON object per line, flushed at once. With no `--events` the
# writer is `None`, so a caller writes `if events: events.stage(...)` or uses `emit()`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import os
from typing import IO

VERSION = 1


class Events:
	"""Writes event objects to a file descriptor it owns until `close()`."""

	def __init__(self, fd: int):
		self._out: IO[str] = os.fdopen(fd, "w", encoding="utf-8", buffering=1, closefd=False)

	def _write(self, kind: str, **fields) -> None:
		line = json.dumps({"v": VERSION, "kind": kind, **fields}, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
		self._out.write(line + "\n")
		self._out.flush()

	def stage(self, id: str, n: int, of: int, title: str) -> None:
		self._write("stage", id=id, n=n, of=of, title=title)

	def progress(self, id: str, done: int, total: int, unit: str = "bytes") -> None:
		self._write("progress", id=id, done=done, total=total, unit=unit)

	def log(self, level: str, text: str, source: str = "engine") -> None:
		self._write("log", level=level, text=text, source=source)

	def warning(self, code: str, text: str, subject: str | None = None) -> None:
		self._write("warning", code=code, text=text, subject=subject)

	def error(self, code: str, message: str, detail: str | None = None, subject: str | None = None) -> None:
		self._write("error", code=code, message=message, detail=detail, subject=subject)

	def artefact(self, kind_of: str, path: str, sha256: str) -> None:
		self._write("artefact", kind_of=kind_of, path=path, sha256=sha256)

	def done(self, outcome: str, receipt: str | None = None) -> None:
		self._write("done", outcome=outcome, receipt=receipt)

	def close(self) -> None:
		self._out.flush()


def open_events(fd: int | None) -> Events | None:
	return None if fd is None else Events(fd)
