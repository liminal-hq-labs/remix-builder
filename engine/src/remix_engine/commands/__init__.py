# One module per command. Each has `NAME`, `HELP`, `add_arguments(parser)` and `run(args, context) -> int`; a stub also has
# `PACKAGE` and `STUB = True`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import sys


def not_built(name: str, package: str) -> int:
	"""The answer of a command whose package has not landed."""
	print(f"remix-engine {name}: not built yet ({package})", file=sys.stderr)
	return 1
