# `remix-engine kit`: make the base kit. Not built yet; the package that builds it replaces this stub.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse

from . import not_built

NAME = "kit"
PACKAGE = "WP-RMX-2"
HELP = "make the base kit (not built yet, WP-RMX-2)"
STUB = True


def add_arguments(parser: argparse.ArgumentParser) -> None:
	"""A stub accepts whatever its package will define, so the usage error is the package's to give."""


def run(args: argparse.Namespace, context) -> int:
	return not_built(NAME, PACKAGE)
