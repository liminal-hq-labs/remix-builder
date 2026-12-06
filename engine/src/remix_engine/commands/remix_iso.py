# `remix-engine remix-iso --dir REMIX --kit KIT --out STAGE [--install-cd] [--events FD]`: build the remix disc from the fork disc and the
# kit, and write it, its payload manifest and the licence package into STAGE.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse
from pathlib import Path

from ..delta.build import BuildResult
from ..delta.build import build as _build
from ..delta.firstlogon import nonce as _nonce
from ..errors import EngineError
from ..events import Events, open_events
from ..log import log

NAME = "remix-iso"
HELP = "build the remix disc from the fork disc and the base kit"

__all__ = ["BuildResult", "build", "nonce"]


def add_arguments(parser: argparse.ArgumentParser) -> None:
	parser.add_argument("--dir", type=Path, required=True, metavar="REMIX", help="the remix folder")
	parser.add_argument("--kit", type=Path, required=True, metavar="KIT", help="the base kit (a KIT.tar)")
	parser.add_argument(
		"--out", type=Path, required=True, metavar="STAGE", help="the folder the build writes into (the engine writes only there)"
	)
	parser.add_argument("--install-cd", action="store_true", help="also write the test install CD, NAME.install-cd.iso")
	parser.add_argument("--events", metavar="FD", help="write event lines to this file descriptor; - is standard output")


def build(
	remix_dir: str | Path,
	kit: str | Path,
	stage: str | Path,
	install_cd: bool = False,
	events: Events | None = None,
	work: Path | None = None,
) -> BuildResult:
	"""Build the remix disc of `remix_dir` on `kit` into `stage`. The Python API of WP-RMX-9 and WP-RMX-15."""
	return _build(remix_dir, kit, stage, install_cd, events, work)


def nonce(lock_sha256: str, kit_sha256: str) -> str:
	"""The nonce a build of this lock on this kit carries in its `REMIX.CMD` and its `remix.log`."""
	return _nonce(lock_sha256, kit_sha256)


def _descriptor(text: str | None) -> int | None:
	if text is None:
		return None
	if text == "-":
		return 1
	if not text.isdigit():
		raise EngineError("file.missing", f"--events wants a file descriptor number or -, not {text!r}")
	return int(text)


def run(args: argparse.Namespace, context) -> int:
	events = open_events(_descriptor(args.events))
	try:
		result = build(args.dir, args.kit, args.out, args.install_cd, events, context.work)
	except EngineError as error:
		if events:
			events.error(**error.as_event())
			events.done("failed")
		raise
	log("remix-iso", f"wrote {result.iso} (nonce {result.nonce}, {result.writer})")
	return 0
