# Write the synthetic fork tree into an ISO with mkisofs and the fork's flags, so a test works against a real disc file without any
# ReactOS binary.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import shutil
import subprocess
from pathlib import Path

FIXTURE = Path(__file__).parent / "fixtures" / "synthetic-fork"
PUBLISHER = "Liminal HQ Labs (unofficial ReactOS remaster)"


def tools_present() -> bool:
	return all(shutil.which(tool) for tool in ("gcab", "xorriso")) and any(shutil.which(tool) for tool in ("mkisofs", "genisoimage"))


def make_cabinet(path: Path, work: Path, members: dict[str, bytes]) -> None:
	"""A real MSZIP cabinet of the named files, made with gcab."""
	source = work / f"cab-{path.stem}"
	source.mkdir(parents=True)
	for name, data in members.items():
		(source / name).write_bytes(data)
	subprocess.run(["gcab", "-c", "-z", "-n", str(path), *(str(source / name) for name in members)], check=True, capture_output=True)


def build_tree(tree: Path, work: Path, rl: bool = False, drop: tuple[str, ...] = ()) -> Path:
	"""Copy the fixture to `tree`, add `i386/reactos.cab` (and `i386/afterglow.cab` for an old-pipeline look), remove `drop`."""
	shutil.copytree(FIXTURE, tree)
	make_cabinet(tree / "i386" / "reactos.cab", work, {"hello.txt": b"hello\n", "world.txt": b"world\n"})
	if rl:
		make_cabinet(tree / "i386" / "afterglow.cab", work, {"extra.txt": b"extra\n"})
	for name in drop:
		(tree / name).unlink()
	return tree


def write_iso(tree: Path, out: Path, publisher: str = PUBLISHER) -> Path:
	"""The fork's mkisofs flags (FORK-DISC.md), a hidden boot catalogue and an isohybrid-style boot signature. cdrtools and cdrkit spell
	the boot options differently, so the flags follow whichever writer is installed."""
	path = shutil.which("mkisofs") or shutil.which("genisoimage")
	banner = subprocess.run([path, "-version"], capture_output=True, text=True, check=False)
	cdrtools = "genisoimage" not in banner.stdout + banner.stderr  # the cdrkit link reports `mkisofs 2.01` and names genisoimage after it
	command = [path, "-quiet", "-iso-level", "4", "-publisher", publisher, "-preparer", publisher, "-volid", "Afterglow"]
	command += ["-volset", "Afterglow"]
	if cdrtools:
		command += ["-eltorito-platform", "x86", "-eltorito-boot", "loader/isoboot.bin", "-eltorito-catalog", "boot.catalog"]
		command += ["-duplicates-once"]
	else:
		command += ["-b", "loader/isoboot.bin", "-c", "boot.catalog"]
	command += ["-no-emul-boot", "-boot-load-size", "4", "-hide", "boot.catalog", "-no-cache-inodes", "-o", str(out), str(tree)]
	subprocess.run(command, check=True, capture_output=True)
	with open(out, "r+b") as image:
		image.seek(510)
		image.write(b"\x55\xaa")
	return out


def make_fork_disc(out: Path, work: Path, rl: bool = False, publisher: str = PUBLISHER) -> Path:
	tree = build_tree(work / "tree", work, rl=rl)
	return write_iso(tree, out, publisher)
