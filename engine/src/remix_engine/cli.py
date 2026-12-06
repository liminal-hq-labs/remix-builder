# The command line: `remix-engine [--work DIR] COMMAND [ARGS...]`. Exit 0 on success, 1 when the command failed, 2 on a usage error.
# Standard output carries results only; messages go to standard error.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse
import sys
from dataclasses import dataclass
from pathlib import Path

from . import __version__
from .commands import doctor, explain, inventory, kit, lock, probe, remix_image, remix_iso, remix_verify, schema
from .errors import EngineError
from .work import resolve_work

COMMANDS = (probe, doctor, schema, explain, lock, inventory, kit, remix_iso, remix_verify, remix_image)


@dataclass(frozen=True)
class Context:
	"""What every command receives: the resolved work folder."""

	work: Path


def build_parser() -> argparse.ArgumentParser:
	parser = argparse.ArgumentParser(prog="remix-engine", description="The Remix Builder engine.")
	parser.add_argument("--version", action="version", version=f"remix-engine {__version__}")
	parser.add_argument("--work", metavar="DIR", help="the work folder (default $REMIX_WORK, else ~/.cache/remix-builder)")
	subcommands = parser.add_subparsers(dest="command", metavar="COMMAND", required=True)
	for module in COMMANDS:
		sub = subcommands.add_parser(module.NAME, help=module.HELP, description=module.HELP)
		module.add_arguments(sub)
		sub.set_defaults(module=module)
	return parser


def main(argv: list[str] | None = None) -> int:
	parser = build_parser()
	args, extra = parser.parse_known_args(argv)
	if extra and not getattr(args.module, "STUB", False):
		parser.error(f"unrecognized arguments: {' '.join(extra)}")
	try:
		if getattr(args.module, "STUB", False):
			return args.module.run(args, None)
		return args.module.run(args, Context(work=resolve_work(args.work)))
	except EngineError as error:
		print(f"remix-engine {args.command}: {error.message} [{error.code}]", file=sys.stderr)
		if error.detail:
			print(f"  {error.detail}", file=sys.stderr)
		return 1
	except BrokenPipeError:
		return 1
