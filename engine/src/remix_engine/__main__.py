# `python3 -P -m remix_engine` and the zipapp `remix-engine.pyz` run the command line.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import sys

from . import VERSION_LINE


def main() -> None:
	"""The zipapp's entry point: the exit code is the command's."""
	if sys.argv[1:] == ["--version"]:
		# `remix` asks once per run, so this answers before the commands are imported.
		print(VERSION_LINE)
		sys.exit(0)
	from .cli import main as run

	sys.exit(run())


if __name__ == "__main__":
	main()
