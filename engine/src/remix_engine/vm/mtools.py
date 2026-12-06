# Read the FAT32 partition of a raw disk image with mtools, without mounting it.
# Adapted from reactos-liminal 52b7653 `mtools.py`, reading only: the test boot never writes the installed disk.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import os
import subprocess
from pathlib import Path

from .fatcheck import FatCheckError, validate_image

PARTITION_OFFSET = 1048576  # Setup puts the one partition at 1 MiB


class MtoolsError(Exception):
	"""An mtools command that failed."""


class FatImage:
	"""The first partition of a raw disk image. Paths are inside the partition, with forward slashes: `ReactOS/system32/user32.dll`."""

	def __init__(self, image: Path, offset: int = PARTITION_OFFSET):
		self.image = Path(image)
		self.spec = f"{self.image}@@{offset}"
		self.offset = offset
		self.env = dict(os.environ, MTOOLS_SKIP_CHECK="1", TZ="UTC")
		self._validated = False

	def validate(self) -> None:
		"""Check the image and the partition offset against the MBR and the FAT32 geometry, once. `MTOOLS_SKIP_CHECK` only turns off
		mtools' own geometry comparison, which is why this runs first."""
		if self._validated:
			return
		try:
			validate_image(self.image, self.offset)
		except FatCheckError as error:
			raise MtoolsError(f"{self.image}: {error}") from error
		self._validated = True

	def run(self, tool: str, *args: str, check: bool = True) -> subprocess.CompletedProcess:
		self.validate()
		# mtools asks its questions on /dev/tty, not on stdin, so from a shell it would wait for an answer nobody can see. A new
		# session has no controlling terminal, so it cannot ask.
		done = subprocess.run(
			[tool, "-i", self.spec, *args],
			capture_output=True,
			stdin=subprocess.DEVNULL,
			start_new_session=True,
			env=self.env,
			check=False,
		)
		if check and done.returncode != 0:
			message = (done.stderr or done.stdout).decode(errors="replace").strip()
			raise MtoolsError(f"{tool} {' '.join(args)}: {message}")
		return done

	def exists(self, path: str) -> bool:
		return self.run("mdir", "-a", f"::/{path}", check=False).returncode == 0

	def list_files(self) -> list[str]:
		"""Every file on the partition, as paths with forward slashes and no leading slash (mdir lists a folder with a trailing slash)."""
		listing = self.run("mdir", "-s", "-b", "::/").stdout.decode(errors="replace")
		return [line[3:] for line in listing.splitlines() if line.startswith("::/") and not line.endswith("/")]

	def list_dirs(self) -> list[str]:
		"""Every folder on the partition, as paths with forward slashes, no leading slash and no trailing one."""
		listing = self.run("mdir", "-s", "-b", "::/").stdout.decode(errors="replace")
		return [line[3:-1] for line in listing.splitlines() if line.startswith("::/") and line.endswith("/") and len(line) > 4]

	def read(self, path: str) -> bytes:
		return self.run("mtype", f"::/{path}").stdout

	def copy_out(self, path: str, destination: Path) -> None:
		self.run("mcopy", "-n", f"::/{path}", str(destination))
