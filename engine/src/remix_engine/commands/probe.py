# `remix-engine probe ISO [--json]`: what disc this is.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse
from pathlib import Path

from .. import canonical
from ..probe import probe

NAME = "probe"
HELP = "say what a disc is and list what it holds"


def add_arguments(parser: argparse.ArgumentParser) -> None:
	parser.add_argument("iso", type=Path, help="the disc image to read")
	parser.add_argument("--json", action="store_true", help="print the probe document as JSON")


def run(args: argparse.Namespace, context) -> int:
	document = probe(args.iso, context.work)
	if args.json:
		print(canonical.dumps(document), end="")
		return 0
	iso = document["iso"]
	boot = document["boot"]
	print(f"{args.iso}: {document['kind']}")
	print(f"  volume    {iso['volume']!r}, {iso['size']} bytes, sha256 {iso['sha256']}")
	print(f"  publisher {iso['publisher']!r}, created {iso['created']}")
	if boot:
		print(f"  boot      {boot['platform']} {boot['image']} (load size {boot['load_size']}, emulation {boot['emulation']})")
	setup = document["setup"]
	print(f"  setup     cabinets {', '.join(setup['cabinets']) or 'none'}; hive INFs {', '.join(setup['hive_infs']) or 'none'}")
	print(f"  features  {', '.join(document['features']) or 'none'}")
	print(f"  files     {document['files']}")
	return 0
