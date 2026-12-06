# The real `remix-image` on the proxy disc, by hand: `REMIX_PROXY_ISO=... timeout 3600 python3 -m pytest -m qemu tests/test_image_qemu.py`
# (not under `ulimit -v`, which QEMU's own mappings exceed; the engine process is capped with `setrlimit` here instead, and QEMU lifts it).
# It makes the image of the identity remix with `remix.target = "v86"`, then joins the parts it wrote back into a disk and cold-boots that
# disk, so the normal form is proved by a boot and not only by the engine's own check. One QEMU at a time.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import os
import resource
import shutil
import subprocess
from pathlib import Path

import pytest

from remix_engine import kit, lockfile, recipe
from remix_engine.commands import remix_iso
from remix_engine.image import build as imagebuild
from remix_engine.image.coldboot import cold_boot
from remix_engine.image.parts import part_name

pytestmark = pytest.mark.qemu

SCRATCH = Path(os.environ.get("REMIX_SCRATCH", "/mnt/games/scratch/remix-builder/wp-15"))
KIT = Path(os.environ.get("REMIX_PROXY_KIT", "/mnt/games/scratch/remix-builder/kits/afterglow-65534646-kit-fork-checked.tar"))


@pytest.fixture(autouse=True)
def capped():
	before = resource.getrlimit(resource.RLIMIT_AS)
	resource.setrlimit(resource.RLIMIT_AS, (3 << 30, before[1]))
	yield
	resource.setrlimit(resource.RLIMIT_AS, before)


def join_parts(parts_dir: Path, image: Path) -> None:
	"""Decompress the parts into a sparse raw disk, one chunk at a time."""
	manifest = json.loads((parts_dir / "manifest.json").read_text())
	with open(image, "wb") as disk:
		for start in range(0, manifest["size"], manifest["chunk"]):
			data = subprocess.run(
				["zstd", "-d", "-q", "-c", str(parts_dir / part_name(start, manifest["chunk"]))], capture_output=True, check=True
			)
			if any(data.stdout):
				disk.seek(start)
				disk.write(data.stdout)
		disk.truncate(manifest["size"])


def boot_parts(parts_dir: Path, folder: Path, memory_mb: int = 256, audio: bool = True):
	"""Join `parts_dir` into a disk under `folder` and cold-boot it with the sound card; the disk is deleted afterwards."""
	image = folder / "joined.img"
	join_parts(parts_dir, image)
	try:
		return cold_boot(image, folder / "boot-from-parts", devices=("-device", "AC97") if audio else (), memory_mb=memory_mb, timeout=600)
	finally:
		image.unlink(missing_ok=True)


def test_the_identity_remix_makes_parts_whose_image_cold_boots_to_the_desktop(proxy_iso):
	if not KIT.is_file():
		pytest.skip(f"the proxy kit is not at {KIT}")
	work = SCRATCH / "work"
	folder = SCRATCH / "remixes" / "qemu-image-identity"
	shutil.rmtree(folder, ignore_errors=True)
	(folder / ".remix").mkdir(parents=True)
	(folder / ".remix" / "owned").write_text("owned\n")
	sha = kit.open(KIT).json["iso"]["sha256"]
	(folder / "remix.toml").write_text(
		f'[recipe]\nextends = "base:afterglow"\n\n[base]\nkind = "afterglow-fork"\niso_path = "{proxy_iso}"\niso_sha256 = "{sha}"\n\n'
		'[remix]\ntitle = "Identity v86"\ntarget = "v86"\n'
	)
	lockfile.write(folder, recipe.load_kit(KIT), work)
	stage, out = SCRATCH / "out" / "image-identity-stage", SCRATCH / "out" / "image-identity"
	remix_iso.build(folder, KIT, stage, True, None, work)
	result = imagebuild.build(folder, KIT, stage, out, work=work, shots=SCRATCH / "evidence" / "image-identity")
	manifest = json.loads((out / "parts" / "manifest.json").read_text())
	assert manifest["parts"] == 512 and manifest["normalForm"] == 1 and result.desktop is not None
	boot = boot_parts(out / "parts", SCRATCH / "out")
	assert boot.ok, boot.detail
	assert boot.serial_remix_lines == ()
