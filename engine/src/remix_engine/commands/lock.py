# `remix-engine lock --dir REMIX [--kit KIT] [--check]`: write `remix.lock.json`, or check that the remix still matches it.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse
from pathlib import Path

from .. import lockfile, recipe
from ..log import log

NAME = "lock"
HELP = "write remix.lock.json, or with --check, name the first thing that drifted from it"


def add_arguments(parser: argparse.ArgumentParser) -> None:
	parser.add_argument("--dir", type=Path, required=True, metavar="REMIX", help="the remix folder")
	parser.add_argument("--kit", type=Path, metavar="KIT", help="the base kit (a KIT.tar or an unpacked folder)")
	parser.add_argument("--check", action="store_true", help="write nothing; exit 1 naming the first drift from the lock")


def run(args: argparse.Namespace, context) -> int:
	kit = recipe.load_kit(args.kit) if args.kit else None
	if args.check:
		lockfile.check(args.dir, kit)
		log("lock", f"{lockfile.NAME} in {args.dir} matches the remix")
		return 0
	path = lockfile.write(args.dir, kit, context.work)
	log("lock", f"wrote {path}")
	return 0
