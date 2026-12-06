# Real test boots on the proxy disc, by hand: `REMIX_PROXY_ISO=... timeout 3600 python3 -m pytest -m qemu -q` (not under `ulimit -v`, which
# QEMU's own mappings exceed; the engine process is capped with `setrlimit` here instead, and QEMU lifts it). One QEMU at a time.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import os
import re
import resource
import shutil
from pathlib import Path

import pytest

from remix_engine import kit, lockfile, recipe
from remix_engine.commands import remix_iso, remix_verify

pytestmark = pytest.mark.qemu

ROOT = Path(__file__).resolve().parents[2]
SCRATCH = Path(os.environ.get("REMIX_SCRATCH", "/mnt/games/scratch/remix-builder/wp-9"))
KIT = Path(os.environ.get("REMIX_PROXY_KIT", "/mnt/games/scratch/remix-builder/kits/afterglow-65534646-kit-fork-checked.tar"))


@pytest.fixture(autouse=True)
def capped():
	before = resource.getrlimit(resource.RLIMIT_AS)
	resource.setrlimit(resource.RLIMIT_AS, (3 << 30, before[1]))
	yield
	resource.setrlimit(resource.RLIMIT_AS, before)


def remix_from(pattern: str | None, iso: Path, sha: str, work: Path) -> Path:
	folder = SCRATCH / "remixes" / f"qemu-{pattern or 'identity'}"
	shutil.rmtree(folder, ignore_errors=True)
	(folder / ".remix").mkdir(parents=True)
	(folder / ".remix" / "owned").write_text("owned\n")
	text = (ROOT / "patterns" / f"{pattern}.toml").read_text() if pattern else '[recipe]\nextends = "base:afterglow"\n'
	text = re.sub(r"\[pattern\].*?(?=^\[)", "", text, flags=re.S | re.M)
	text = re.sub(r'^\[base\]\n(kind = "[^"]*"\n)?', "", text, flags=re.M)
	text += (
		f'\n[base]\nkind = "afterglow-fork"\niso_path = "{iso}"\niso_sha256 = "{sha}"\n\n[remix]\ntitle = "Boot {pattern or "identity"}"\n'
	)
	(folder / "remix.toml").write_text(text)
	lockfile.write(folder, recipe.load_kit(KIT), work)
	return folder


@pytest.mark.parametrize("pattern", [None, "dark"])
def test_the_remix_installs_and_verifies(proxy_iso, pattern):
	if not KIT.is_file():
		pytest.skip(f"the proxy kit is not at {KIT}")
	work = SCRATCH / "work"
	work.mkdir(parents=True, exist_ok=True)
	folder = remix_from(pattern, proxy_iso, kit.open(KIT).json["iso"]["sha256"], work)
	stage, out = SCRATCH / "out" / f"qemu-{pattern or 'identity'}", SCRATCH / "evidence" / f"qemu-{pattern or 'identity'}"
	remix_iso.build(folder, KIT, stage, True, None, work)
	outcome = remix_verify.verify(folder, KIT, stage, out, work=work)
	report = json.loads((out / "report.json").read_text())
	assert outcome.error is None, report
	assert report["outcome"] == "verified" and report["registry"]["different"] == [] and report["files"]["missing"] == []
