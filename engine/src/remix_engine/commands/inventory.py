# `remix-engine inventory --kit KIT [--dir REMIX] --out FILE`: write the licence inventory (`inventory.json`) of the base kit, and with
# `--dir` the remix's own components and files too.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse
from pathlib import Path

from .. import canonical, disctree, inventory, isoread, recipe
from ..errors import EngineError
from ..hashing import sha256_file
from ..log import log
from ..work import ensure

NAME = "inventory"
HELP = "write the licence inventory of the base kit, and of a remix on it"


def add_arguments(parser: argparse.ArgumentParser) -> None:
	parser.add_argument("--kit", type=Path, required=True, metavar="KIT", help="the base kit (a KIT.tar or an unpacked folder)")
	parser.add_argument("--dir", type=Path, metavar="REMIX", help="a remix folder, to add its components and files")
	parser.add_argument("--out", type=Path, required=True, metavar="FILE", help="where to write inventory.json")
	parser.add_argument(
		"--fork", type=Path, metavar="DIR", help="the fork's checkout, read with git show at the kit's commit (never changed)"
	)
	parser.add_argument("--iso", type=Path, metavar="ISO", help="the kit's disc, for a kit that has no disc-tree.json or cab-tree.json yet")


def _trees(kit: Path, iso: Path | None, work: Path) -> tuple[dict | None, dict | None]:
	"""The disc and cabinet listings from the disc itself, for a kit that lacks them (until WP-RMX-2 writes them)."""
	have = inventory.read_kit(kit)
	if iso is None or ("disc-tree.json" in have and "cab-tree.json" in have):
		return None, None
	tree = ensure(work, "extract") / sha256_file(iso)
	if not tree.exists():
		log("inventory", f"reading {iso.name} into {tree}")
		isoread.extract_tree(iso, tree)
	disc = disctree.document(tree)
	cab = inventory.cab_tree(tree / "i386" / "reactos.cab", (tree / "i386" / "reactos.inf").read_bytes(), work)
	return disc, cab


def run(args: argparse.Namespace, context) -> int:
	disc, cabinet = _trees(args.kit, args.iso, context.work)
	if args.fork is not None and not (args.fork / ".git").exists() and not args.fork.name.endswith(".git"):
		raise EngineError("file.missing", f"{args.fork} is not a git checkout", subject=str(args.fork))
	result = inventory.base(args.kit, args.fork, disc, cabinet)
	if args.dir is not None:
		kit = recipe.load_kit(args.kit)
		resolved = recipe.load(args.dir, kit)
		result = inventory.with_remix(result, resolved)
		for warning in inventory.warnings(result):
			log("inventory", f"{warning['code']}: {warning['text']}")
	canonical.write(args.out, result)
	log("inventory", f"wrote {args.out} ({len(result['components'])} components, from {result['from']})")
	return 0
