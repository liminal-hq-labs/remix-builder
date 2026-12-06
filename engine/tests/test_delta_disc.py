# The remix disc on the proxy fork disc and its kit: the identity, `dark` and `quill-style` remixes build twice with the same bytes,
# inside the time budget, and the identity disc differs from the base in exactly the documented files. Marked `disc`: needs the proxy
# disc and its kit.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import os
import re
import shutil
import time
from pathlib import Path

import pytest

from remix_engine import isoread, kit, lockfile, recipe
from remix_engine.commands import remix_iso
from remix_engine.hashing import sha256_file

pytestmark = pytest.mark.disc

ROOT = Path(__file__).resolve().parents[2]
SCRATCH = Path(os.environ.get("REMIX_SCRATCH", "/mnt/games/scratch/remix-builder/wp-3"))
KIT = Path(os.environ.get("REMIX_PROXY_KIT", "/mnt/games/scratch/remix-builder/kits/afterglow-65534646-kit-fork-checked.tar"))
BUDGET_SECONDS = 240


@pytest.fixture(scope="module")
def proxy(proxy_iso):
	if not KIT.is_file():
		pytest.skip(f"the proxy kit is not at {KIT}")
	work = SCRATCH / "work"
	work.mkdir(parents=True, exist_ok=True)
	return proxy_iso, kit.open(KIT), work


def remix_from(pattern: str | None, folder: Path, iso: Path, sha: str, work: Path) -> Path:
	"""A remix folder: the pattern's recipe (without its `[pattern]` table) and files, on the proxy disc."""
	if folder.exists():
		shutil.rmtree(folder)
	folder.mkdir(parents=True)
	(folder / ".remix").mkdir()
	(folder / ".remix" / "owned").write_text("owned\n")
	text = (ROOT / "patterns" / f"{pattern}.toml").read_text() if pattern else '[recipe]\nextends = "base:afterglow"\n'
	text = re.sub(r"\[pattern\].*?(?=^\[)", "", text, flags=re.S | re.M)
	text = re.sub(r'^\[base\]\n(kind = "[^"]*"\n)?', "", text, flags=re.M)
	text += (
		f'\n[base]\nkind = "afterglow-fork"\niso_path = "{iso}"\niso_sha256 = "{sha}"\n\n[remix]\ntitle = "Proxy {pattern or "identity"}"\n'
	)
	(folder / "remix.toml").write_text(text)
	if pattern and (ROOT / "patterns" / pattern).is_dir():
		shutil.copytree(ROOT / "patterns" / pattern, folder, dirs_exist_ok=True)
	lockfile.write(folder, recipe.load_kit(KIT), work)
	return folder


def build_twice(proxy, pattern):
	iso, opened, work = proxy
	folder = remix_from(pattern, SCRATCH / "remixes" / (pattern or "identity"), iso, opened.json["iso"]["sha256"], work)
	stages = []
	for number in (1, 2):
		stage = SCRATCH / "out" / f"{pattern or 'identity'}-test-{number}"
		if stage.exists():
			shutil.rmtree(stage)
		started = time.monotonic()
		result = remix_iso.build(folder, KIT, stage, work=work)
		stages.append((result, stage, time.monotonic() - started))
	return stages


@pytest.mark.parametrize("pattern", [None, "dark", "quill-style"])
def test_the_remix_builds_twice_with_the_same_bytes_inside_the_budget(proxy, pattern):
	(one, first, seconds_one), (two, second, seconds_two) = build_twice(proxy, pattern)
	try:
		assert sha256_file(one.iso) == sha256_file(two.iso) and one.nonce == two.nonce
		for path in sorted(p for p in first.iterdir() if p.is_file()):
			assert path.read_bytes() == (second / path.name).read_bytes(), path.name
		assert max(seconds_one, seconds_two) < BUDGET_SECONDS
	finally:
		for stage in (first, second):
			shutil.rmtree(stage, ignore_errors=True)


def test_the_identity_disc_differs_from_the_base_in_exactly_the_documented_files(proxy):
	iso, opened, work = proxy
	folder = remix_from(None, SCRATCH / "remixes" / "identity", iso, opened.json["iso"]["sha256"], work)
	stage = SCRATCH / "out" / "identity-diff"
	shutil.rmtree(stage, ignore_errors=True)
	try:
		result = remix_iso.build(folder, KIT, stage, work=work)
		before, after = isoread.read_primary_tree(iso), isoread.read_primary_tree(result.iso)
		files = {path for path, record in after.items() if not record.is_folder}
		old = {path for path, record in before.items() if not record.is_folder}
		assert files - old == {"REMIX-README.txt", "REMIX-CHANGES.txt", "i386/remix.cab", "i386/remix.inf", "i386/remixreg.inf"}
		assert old - files == set()
		listing = {entry["path"]: entry["sha256"] for entry in opened.disc_tree["files"]}
		changed = [e["path"] for e in __import__("json").loads(result.payload.read_text())["disc"]["changed"]]
		assert changed == ["i386/txtsetup.sif"] and listing["i386/txtsetup.sif"]
	finally:
		shutil.rmtree(stage, ignore_errors=True)
