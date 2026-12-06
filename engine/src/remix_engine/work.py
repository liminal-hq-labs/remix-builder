# The work folder: where the engine keeps downloads, extractions, staging and locks, always outside any git checkout. Adapted from
# reactos-liminal 52b7653 `paths.py`, with `REMIX_WORK` for `RL_WORK`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import os
from pathlib import Path

from .errors import EngineError

DEFAULT_WORK = Path("~/.cache/remix-builder").expanduser()
SUBFOLDERS = ("dl", "kits", "extract", "stage", "vm", "locks", "sources")


def _inside_protected(work: Path) -> Path | None:
	"""The git checkout or remix folder that holds `work`, if any."""
	for folder in (work, *work.parents):
		if (folder / ".git").exists() or (folder / ".remix" / "owned").exists():
			return folder
	return None


def resolve_work(arg: str | os.PathLike | None = None) -> Path:
	"""The work folder: `--work`, else `$REMIX_WORK`, else `~/.cache/remix-builder`. Refused inside a git checkout or a remix folder."""
	raw = arg or os.environ.get("REMIX_WORK") or DEFAULT_WORK
	work = Path(raw).expanduser().resolve()
	holder = _inside_protected(work)
	if holder is not None:
		raise EngineError("folder.unsafe", f"the work folder must be outside any git checkout or remix folder ({holder}): {work}")
	return work


def ensure(work: Path, *parts: str) -> Path:
	"""Create and return a subfolder of the work folder."""
	folder = work.joinpath(*parts)
	folder.mkdir(parents=True, exist_ok=True)
	return folder
