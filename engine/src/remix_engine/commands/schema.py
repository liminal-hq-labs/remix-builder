# `remix-engine schema [--json]`: the recipe schema, every key a remix can set.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse

from .. import canonical, schema

NAME = "schema"
HELP = "print the recipe schema: every key a remix can set"


def add_arguments(parser: argparse.ArgumentParser) -> None:
	parser.add_argument("--json", action="store_true", help="print the schema as JSON (the form the Rust side reads)")


def run(args: argparse.Namespace, context) -> int:
	document = schema.document()
	if args.json:
		print(canonical.dumps(document), end="")
		return 0
	for entry in document["keys"]:
		kind = entry["type"] if entry["kind"] == "value" else "array of tables"
		default = f" (default {entry['default']!r})" if entry["kind"] == "value" and entry.get("default") is not None else ""
		print(f"{entry['key']}: {kind}{default}. {entry['summary']}")
	return 0
