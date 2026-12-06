# `remix-engine kit --iso ISO [--fork DIR --fork-commit SHA] --out KIT.tar`: make the base kit of a fork disc.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse
import sys
from pathlib import Path

from .. import kit

NAME = "kit"
HELP = "make the base kit of a fork disc"


def add_arguments(parser: argparse.ArgumentParser) -> None:
	parser.add_argument("--iso", type=Path, required=True, metavar="ISO", help="the fork disc")
	parser.add_argument("--out", type=Path, required=True, metavar="KIT.tar", help="where to write the kit")
	parser.add_argument("--fork", type=Path, metavar="DIR", help="the fork's checkout, read with git show (never changed)")
	parser.add_argument("--fork-commit", metavar="SHA", help="the fork commit the disc was built from; the kit records it")
	parser.add_argument("--measure-sources", action="store_true", help="download each source to fill its sha256 and size (asks first)")
	parser.add_argument("--yes", action="store_true", help="agree to --measure-sources without asking")


def run(args: argparse.Namespace, context) -> int:
	if args.fork is not None and not args.fork_commit:
		print("remix-engine kit: --fork needs --fork-commit", file=sys.stderr)
		return 2
	if args.yes and not args.measure_sources:
		print("remix-engine kit: --yes only goes with --measure-sources", file=sys.stderr)
		return 2
	kit.build(args.iso, args.out, context.work, args.fork, args.fork_commit, args.measure_sources, args.yes)
	return 0
