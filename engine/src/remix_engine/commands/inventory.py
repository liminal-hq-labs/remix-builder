# `remix-engine inventory`: write the licence inventory. Not built yet; the package that builds it replaces this stub.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse

from . import not_built

NAME = "inventory"
PACKAGE = "WP-RMX-4a"
HELP = "write the licence inventory (not built yet, WP-RMX-4a)"
STUB = True


def add_arguments(parser: argparse.ArgumentParser) -> None:
	"""A stub accepts whatever its package will define, so the usage error is the package's to give."""


def run(args: argparse.Namespace, context) -> int:
	return not_built(NAME, PACKAGE)
