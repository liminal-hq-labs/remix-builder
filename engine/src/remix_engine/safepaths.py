# Safe outputs: check every input and output path before anything is written, build into a fresh sibling staging folder, and promote
# it only when every step has finished, so a failed run leaves the previous complete output and the input untouched. Adapted from
# reactos-liminal 52b7653 `safepaths.py`; the golden-disk rules and the image sidecars belong to `rl` and are not carried over.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Ownership: a folder is owned when it is empty or holds the marker file `.remix-owned`. A file is owned when it has a sidecar
# `NAME.remix-owned` beside it. Replacing anything else needs `overwrite`, which still refuses the protected paths (the repository,
# the work folder, and every ancestor of them).
#
# Promotion: a lock file `.NAME.remix-lock` (holding the pid) in the output's parent stops two runs from writing one output. A file
# is promoted with one atomic rename. A folder is promoted in two renames (the old one to `.NAME.remix-previous`, then the staging
# folder to NAME), and the recovery rule, applied under the lock at the start of the next run, makes an interruption between them
# harmless: when `.NAME.remix-previous` exists and NAME does not, the previous output is moved back; when both exist the promotion
# finished and the leftover is removed.
import os
import shutil
import tempfile
from pathlib import Path

from .errors import EngineError
from .log import log
from .work import DEFAULT_WORK

MARKER = ".remix-owned"
_PACKAGE = Path(__file__).resolve().parent
# The protected place: the repository root in a checkout, or the zipapp file itself (the package's "folder" is then a path through it).
REPO = _PACKAGE.parents[2] if _PACKAGE.is_dir() else _PACKAGE.parent


class UnsafePathError(EngineError):
	"""A path that must not be read from, written to or replaced."""

	def __init__(self, message: str):
		super().__init__("folder.unsafe", message)


def _is_within(path: Path, root: Path) -> bool:
	return path == root or root in path.parents


def _same_file(first: Path, second: Path) -> bool:
	try:
		return os.path.samefile(first, second)
	except OSError:
		return False


def is_owned_directory(path: Path) -> bool:
	return path.is_dir() and ((path / MARKER).is_file() or not any(path.iterdir()))


def _sidecar(path: Path) -> Path:
	return path.with_name(path.name + MARKER)


def is_owned_file(path: Path) -> bool:
	return path.is_file() and _sidecar(path).is_file()


def validate_output(
	out: Path, inputs: list[Path], work: Path, kind: str, overwrite: bool = False, may_hold_output: list[Path] | None = None
) -> Path:
	"""Check an output (`kind` is "dir" or "file") against its inputs and the protected paths before anything is written. Returns
	the resolved output path, which is the one to write. An input in `may_hold_output` is a folder the output may sit inside (the
	remix folder and the build's stage, where `remix build` writes the image before it promotes the stage whole), never the output
	itself or a folder the output holds."""
	holders = [path.expanduser().resolve() for path in (may_hold_output or [])]
	resolved = out.expanduser().resolve()
	if _is_within(resolved, REPO) or _is_within(REPO, resolved):
		raise UnsafePathError(f"the output {resolved} overlaps the protected path {REPO}")
	for root in (work.resolve(), DEFAULT_WORK.resolve()):
		if _is_within(root, resolved) or _is_within(resolved, root):
			raise UnsafePathError(f"the output {resolved} is, or holds, or sits in the work folder {root}")
	for source in inputs:
		resolved_source = source.expanduser().resolve()
		if resolved == resolved_source:
			raise UnsafePathError(f"the output and the input are the same path: {resolved}")
		if _is_within(resolved_source, resolved) or (_is_within(resolved, resolved_source) and resolved_source not in holders):
			raise UnsafePathError(f"the output {resolved} and the input {resolved_source} overlap")
		if resolved.exists() and _same_file(resolved, resolved_source):
			raise UnsafePathError(f"the output {resolved} is a link to the input {resolved_source}")
	if kind == "file":
		if resolved.is_dir():
			raise UnsafePathError(f"the output {resolved} is a directory, not a file")
		if resolved.exists():
			if resolved.stat().st_nlink > 1 and any(_same_file(resolved, other) for other in inputs):
				raise UnsafePathError(f"the output {resolved} is a hard link to an input")
			if not resolved.is_file():
				raise UnsafePathError(f"the output {resolved} is not a regular file")
			if not is_owned_file(resolved) and not overwrite:
				raise UnsafePathError(
					f"{resolved} exists and was not made by remix-engine (no `{_sidecar(resolved).name}` beside it); "
					"pass --overwrite to replace it"
				)
	else:
		if resolved.exists() and not resolved.is_dir():
			raise UnsafePathError(f"the output {resolved} exists and is not a directory")
		if resolved.is_dir():
			for source in inputs:
				for current, _, names in os.walk(resolved):
					for name in names:
						if _same_file(Path(current) / name, source):
							raise UnsafePathError(f"{Path(current) / name} inside the output is a link to the input {source}")
			if not is_owned_directory(resolved) and not overwrite:
				raise UnsafePathError(
					f"{resolved} exists and is not owned by remix-engine (no `{MARKER}` and not empty); pass --overwrite to replace it"
				)
	return resolved


class StagedOutput:
	"""Hold the lock, recover an interrupted promotion, and give a fresh staging path beside the output.

	`path` is the staging folder (kind "dir") or the file to write inside one (kind "file"). Call `promote()` once every step has
	finished. When the block raises, the staging folder is kept for diagnosis, the previous output is left as it was and the error
	carries on."""

	def __init__(self, out: Path, kind: str):
		self.out = out
		self.kind = kind
		self.lock = out.with_name(f".{out.name}.remix-lock")
		self.previous = out.with_name(f".{out.name}.remix-previous")
		self.stage: Path | None = None
		self.path: Path | None = None
		self._locked = False

	def __enter__(self) -> "StagedOutput":
		self.out.parent.mkdir(parents=True, exist_ok=True)
		self._acquire()
		try:
			self._recover()
			self.stage = Path(tempfile.mkdtemp(prefix=f".{self.out.name}.remix-stage-", dir=self.out.parent))
			self.path = self.stage if self.kind == "dir" else self.stage / self.out.name
		except BaseException:
			self._release()
			raise
		return self

	def __exit__(self, exc_type, exc, traceback) -> bool:
		if exc_type is not None and self.stage is not None and self.stage.exists():
			log("safe", f"the run failed; {self.out} is unchanged and the partial work is kept in {self.stage} for diagnosis")
		self._release()
		return False

	def _acquire(self) -> None:
		for _ in range(2):
			try:
				descriptor = os.open(self.lock, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o644)
			except FileExistsError:
				if self._lock_is_live():
					raise UnsafePathError(f"another run is writing {self.out} (lock {self.lock}); remove the lock if it is not") from None
				self.lock.unlink(missing_ok=True)  # the run that took it is gone
				continue
			with os.fdopen(descriptor, "w") as handle:
				handle.write(str(os.getpid()))
			self._locked = True
			return
		raise UnsafePathError(f"cannot take the lock {self.lock}")

	def _lock_is_live(self) -> bool:
		try:
			pid = int(self.lock.read_text().strip())
			os.kill(pid, 0)
		except (OSError, ValueError):
			return False
		return True

	def _release(self) -> None:
		if self._locked:
			self.lock.unlink(missing_ok=True)
			self._locked = False

	def _recover(self) -> None:
		if not self.previous.exists():
			return
		if self.out.exists():
			shutil.rmtree(self.previous, ignore_errors=True)  # the promotion finished; only the old copy was left
		else:
			os.rename(self.previous, self.out)
			log("safe", f"restored the previous output {self.out} after an interrupted promotion")

	def _promote_file(self) -> None:
		"""Replace the file, then carry the sidecar from the staging folder, so it always describes the file beside it."""
		assert self.stage is not None and self.path is not None
		os.replace(self.path, self.out)
		for path in sorted(self.stage.iterdir()):
			os.replace(path, self.out.with_name(path.name))
		self.stage.rmdir()

	def promote(self) -> None:
		assert self.stage is not None and self.path is not None
		if self.kind == "file":
			self._promote_file()
			return
		had_previous = self.out.exists()
		if had_previous:
			os.rename(self.out, self.previous)
		try:
			os.rename(self.stage, self.out)
		except BaseException:
			if had_previous:
				os.rename(self.previous, self.out)
			raise
		if had_previous:
			shutil.rmtree(self.previous, ignore_errors=True)


def mark_owned_file(final: Path, staging: Path) -> None:
	"""Write the sidecar that lets the next run replace `final` into its staging folder, so promotion carries it with the file."""
	(staging / (final.name + MARKER)).write_text("written by remix-engine\n")
