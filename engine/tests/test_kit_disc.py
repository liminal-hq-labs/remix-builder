# The proxy fork disc's kit: 1,320 disc files, ten themes, twenty wallpapers, every `[SourceFiles]` entry, the cabinet hashes checked a
# second way, the size and the time. Marked `disc`: needs the proxy disc (REMIX_PROXY_ISO or the scratch folder).
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import os
import shutil
import subprocess
import time
from pathlib import Path

import pytest

from remix_engine import cab, inventory, kit
from remix_engine.hashing import sha256_file

pytestmark = pytest.mark.disc

WORK = Path(os.environ.get("REMIX_WORK", "/mnt/games/scratch/remix-builder/work"))
KITS = Path(os.environ.get("REMIX_KITS", "/mnt/games/scratch/remix-builder/kits"))


@pytest.fixture(scope="module")
def proxy_kit(proxy_iso):
	KITS.mkdir(parents=True, exist_ok=True)
	out = KITS / f"{proxy_iso.stem}-kit.tar"
	started = time.monotonic()
	kit.build(proxy_iso, out, WORK)
	return kit.open(out), time.monotonic() - started


def test_the_proxy_kit_lists_the_disc_the_themes_the_wallpapers_and_the_cabinet(proxy_kit):
	opened, _ = proxy_kit
	assert len(opened.disc_tree["files"]) == 1320
	assert opened.json["kind"] == "afterglow-fork" and opened.json["fork"]["commit"] is None
	assert opened.json["features"] == [
		"optional-droid",
		"optional-gecko",
		"optional-winevdm",
		"savers",
		"themes-10",
		"typography",
		"ui-font",
	]
	themes = opened.base["themes"]
	assert [theme["id"] for theme in themes] == [
		"aurora", "aurora-light", "dusk", "dusk-light", "ember", "ember-light", "graphite", "graphite-light", "indigo", "indigo-light",
	]  # fmt: skip
	assert all(theme["color_style"] and theme["wallpaper"] for theme in themes)
	assert opened.base["default_theme"] == "%WINDIR%\\Resources\\Themes\\Afterglow\\afterglow.msstyles"
	assert len(opened.base["wallpapers"]) == 20
	assert opened.base["boot"]["entries"].keys() == {"Setup", "LiveImg", "LiveImg_RamDisk"}
	assert {link["path"].rsplit("/", 1)[-1] for link in opened.base["live_links"]} == {
		"Afterglow Read Me.lnk",
		"Command Prompt.lnk",
		"Install ReactOS.lnk",
	}
	assert opened.base["dir_ids"]["82"] == "Resources/Themes/Afterglow" and len(opened.base["dir_ids"]) == 78
	assert opened.base["registry"]  # the values the schema's keys own that the disc's registry.inf sets
	inf = (kit.tree_path(WORK, opened.json["iso"]["sha256"]) / "i386/reactos.inf").read_bytes()
	listed, _ = cab.inf_rows(inf)
	assert [(e["name"], e["dir_id"]) for e in opened.cab_tree["files"]] == listed
	assert len(listed) == 1108 == len(opened.cab_tree["files"])


def test_the_inventory_covers_every_path_and_the_kit_is_small_and_quick(proxy_kit):
	opened, seconds = proxy_kit
	assert inventory.coverage(opened.inventory, opened.disc_tree, opened.cab_tree) == []
	assert opened.path.stat().st_size < 5_000_000
	assert {s["id"] for s in opened.sources["sources"]} >= {"reactos", "wine-gecko", "winevdm", "remix-folder"}
	assert seconds < 90


def test_a_second_run_with_the_extraction_cached_takes_under_ten_seconds(proxy_iso, tmp_path, proxy_kit):
	started = time.monotonic()
	again = kit.build(proxy_iso, tmp_path / "again.tar", WORK)
	assert time.monotonic() - started < 10
	assert again.read_bytes() == proxy_kit[0].path.read_bytes()


def test_the_cabinet_hashes_agree_with_a_whole_extraction(proxy_kit, tmp_path):
	"""`cabextract` into one folder keeps the last copy of a repeated name, so each name's last entry must match."""
	opened, _ = proxy_kit
	if shutil.which("cabextract") is None:
		pytest.skip("needs cabextract")
	tree = kit.tree_path(WORK, opened.json["iso"]["sha256"])
	folder = WORK / "extract" / opened.json["iso"]["sha256"] / "cab-check"
	shutil.rmtree(folder, ignore_errors=True)
	try:
		subprocess.run(["cabextract", "-q", "-L", "-d", str(folder), str(tree / "i386/reactos.cab")], check=True, capture_output=True)
		last = {entry["name"].lower(): entry for entry in opened.cab_tree["files"]}
		checked = 0
		for name, entry in last.items():
			path = folder / name
			if path.is_file():
				assert sha256_file(path) == entry["sha256"], name
				checked += 1
		assert checked > 1000
	finally:
		shutil.rmtree(folder, ignore_errors=True)


FORK = Path(os.environ.get("REMIX_FORK_CHECKOUT", "/mnt/games/afterglow-for-reactos"))
COMMIT = "65534646eb6cc9f537c4d5b64d4a4278086bc17d"


def test_the_disc_readme_equals_the_forks_at_the_commit(proxy_iso, tmp_path):
	if not (FORK / ".git").exists():
		pytest.skip(f"no fork checkout at {FORK}")
	made = kit.open(kit.build(proxy_iso, tmp_path / "fork.tar", WORK, fork=FORK, fork_commit=COMMIT))
	assert made.json["fork"]["checked"] == "readme" and made.inventory["from"] == "checkout"
	assert inventory.coverage(made.inventory, made.disc_tree, made.cab_tree) == []
