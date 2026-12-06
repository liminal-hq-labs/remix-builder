# `remix-engine remix-verify`: test-boot the remix disc. Not built yet; the package that builds it replaces this stub.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse

from . import not_built

NAME = "remix-verify"
PACKAGE = "WP-RMX-9"
HELP = "test-boot the remix disc (not built yet, WP-RMX-9)"
STUB = True


def add_arguments(parser: argparse.ArgumentParser) -> None:
	"""A stub accepts whatever its package will define, so the usage error is the package's to give."""


def run(args: argparse.Namespace, context) -> int:
	return not_built(NAME, PACKAGE)
