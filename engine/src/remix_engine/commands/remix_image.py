# `remix-engine remix-image --dir REMIX --kit KIT --build STAGE --out DIR [--extra KEY=VALUE]... [--events FD] [--keep-image]`: install the
# remix of a `v86` target on a raw disk under QEMU, boot the finished disk to its desktop, put a copy into its normal form and write the
# zstd parts Quill's Try ReactOS page reads, with `build-manifest.json` and `image.json` (docs/v86.md).
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse
from pathlib import Path

from ..errors import EngineError
from ..events import open_events
from ..image import build as imagebuild
from ..log import log
from ..vm.stages import Timeouts
from .remix_iso import _descriptor

NAME = "remix-image"
HELP = "make the v86 image: install the remix under QEMU, normalise it and write the parts"


def _extra(text: str) -> str:
	try:
		imagebuild.validate_extra([text])
	except EngineError as error:
		raise argparse.ArgumentTypeError(error.message) from None
	return text


def add_arguments(parser: argparse.ArgumentParser) -> None:
	parser.add_argument("--dir", type=Path, required=True, metavar="REMIX", help="the remix folder (remix.target must be v86)")
	parser.add_argument("--kit", type=Path, required=True, metavar="KIT", help="the base kit (a KIT.tar)")
	parser.add_argument("--build", type=Path, required=True, metavar="STAGE", help="the folder `remix-iso --install-cd` wrote into")
	parser.add_argument(
		"--out", type=Path, required=True, metavar="DIR", help="the folder parts/, build-manifest.json and image.json go into"
	)
	parser.add_argument(
		"--extra", action="append", default=[], type=_extra, metavar="KEY=VALUE", help="a fact to pin in build-manifest.json"
	)
	parser.add_argument("--events", metavar="FD", help="write event lines to this file descriptor; - is standard output")
	parser.add_argument("--keep-image", action="store_true", help="keep the installed raw disk at $REMIX_WORK/images/<lock sha256>.img")
	parser.add_argument("--allow-tcg", action="store_true", help="run without KVM, which is very slow, instead of failing with kvm.absent")
	parser.add_argument("--timeout", type=int, metavar="SECONDS", help="how long each install stage may run (default 1,800 with KVM)")
	parser.add_argument("--shots", type=Path, metavar="DIR", help="copy the install's and the cold boot's pictures here")


def run(args: argparse.Namespace, context) -> int:
	events = open_events(_descriptor(args.events))
	timeouts = Timeouts.all(args.timeout) if args.timeout else None
	try:
		result = imagebuild.build(
			args.dir,
			args.kit,
			args.build,
			args.out,
			events,
			context.work,
			extra=args.extra,
			keep_image=args.keep_image,
			allow_tcg=args.allow_tcg,
			timeouts=timeouts,
			shots=args.shots,
		)
	except EngineError as error:
		if events:
			events.error(**error.as_event())
			events.done("failed")
		raise
	log("remix-image", f"wrote {result.out} ({result.manifest['parts']} parts, {result.build_manifest['parts']['bytes']} bytes compressed)")
	return 0
