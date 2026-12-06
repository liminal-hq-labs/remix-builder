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
	return all(shutil.which(tool) for tool in ("mkisofs", "gcab", "xorriso"))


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
	"""The fork's mkisofs flags (FORK-DISC.md), a hidden boot catalogue and an isohybrid-style boot signature."""
	command = [
		"mkisofs", "-quiet", "-iso-level", "4", "-publisher", publisher, "-preparer", publisher, "-volid", "Afterglow",
		"-volset", "Afterglow", "-eltorito-platform", "x86", "-eltorito-boot", "loader/isoboot.bin", "-no-emul-boot",
		"-boot-load-size", "4", "-eltorito-catalog", "boot.catalog", "-hide", "boot.catalog", "-duplicates-once",
		"-no-cache-inodes", "-o", str(out), str(tree),
	]  # fmt: skip
	subprocess.run(command, check=True, capture_output=True)
	with open(out, "r+b") as image:
		image.seek(510)
		image.write(b"\x55\xaa")
	return out


def make_fork_disc(out: Path, work: Path, rl: bool = False, publisher: str = PUBLISHER) -> Path:
	tree = build_tree(work / "tree", work, rl=rl)
	return write_iso(tree, out, publisher)
