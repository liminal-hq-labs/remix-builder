# `remix-engine explain --dir REMIX [--kit KIT] [--json]`: the resolved recipe and, for each key not at its default, what it changes.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse
import sys
from pathlib import Path

from .. import canonical, recipe

NAME = "explain"
HELP = "say what a remix's recipe resolves to and what each setting changes"
SCHEMA_VERSION = 1


def add_arguments(parser: argparse.ArgumentParser) -> None:
	parser.add_argument("--dir", type=Path, required=True, metavar="REMIX", help="the remix folder")
	parser.add_argument("--kit", type=Path, metavar="KIT", help="the base kit (a KIT.tar or an unpacked folder), to check each key's needs")
	parser.add_argument("--json", action="store_true", help="print the explanation as JSON")


def document(resolved: recipe.Resolved) -> dict:
	return {
		"schema": SCHEMA_VERSION,
		"resolved": resolved.document(),
		"changes": [change.as_dict() for change in resolved.changed()],
		"refused": [item.as_dict() for item in resolved.refused],
		"unchecked_needs": resolved.unchecked_needs,
	}


def run(args: argparse.Namespace, context) -> int:
	kit = recipe.load_kit(args.kit) if args.kit else None
	resolved = recipe.load(args.dir, kit, strict=False)
	explained = document(resolved)
	if args.json:
		print(canonical.dumps(explained), end="")
	else:
		print(f"{resolved.value('remix.title') or args.dir}: {resolved.value('remix.target')} remix of {resolved.value('base.kind')}")
		print("What it changes:" if explained["changes"] else "It changes nothing: the disc is the base as it is.")
		for change in resolved.changed():
			print(f"  {change.key} ({change.where}): {change.words}")
		if explained["refused"]:
			print("Refused:")
			for item in resolved.refused:
				print(f"  {item.key} [{item.code}]: {item.message}")
		for item in explained["unchecked_needs"]:
			print(f"Not checked, no kit given: {item['key']} needs {', '.join(item['needs'])}")
	if resolved.refused:
		print(f"remix-engine explain: {len(resolved.refused)} key(s) refused", file=sys.stderr)
	return 0
