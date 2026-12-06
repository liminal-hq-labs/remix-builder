# The proxy fork disc's inventory: empty coverage problems, the optional components listed, and the checkout agreeing with the table.
# Marked `disc`: needs the proxy disc (REMIX_PROXY_ISO or the scratch folder) and, for the checkout test, the fork's clone.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import os
import shutil
import subprocess
import time
from pathlib import Path

import pytest

from inventory_support import CATALOGUE, FIXTURES, golden
from remix_engine import canonical, disctree, inventory, isoread, notices, recipe
from remix_engine.hashing import sha256_file

pytestmark = pytest.mark.disc

FORK = Path(os.environ.get("REMIX_FORK_CHECKOUT", "/mnt/games/afterglow-for-reactos"))
COMMIT = "65534646eb6cc9f537c4d5b64d4a4278086bc17d"
WORK = Path(os.environ.get("REMIX_WORK", "/mnt/games/scratch/remix-builder/work"))


@pytest.fixture(scope="session")
def proxy_kit(proxy_iso, tmp_path_factory):
	"""A kit folder (identity plus the two trees) for the proxy disc. The disc is extracted into the work folder, never into /tmp."""
	tree = WORK / "extract" / sha256_file(proxy_iso)
	if not tree.exists():
		isoread.extract_tree(proxy_iso, tree)
	disc = disctree.document(tree)
	cabinet = inventory.cab_tree(tree / "i386" / "reactos.cab", (tree / "i386" / "reactos.inf").read_bytes(), WORK)
	kit = tmp_path_factory.mktemp("proxy-kit")
	for name in ("kit.json", "base.json"):
		shutil.copy(FIXTURES / "kit-min" / name, kit / name)
	canonical.write(kit / "disc-tree.json", disc)
	canonical.write(kit / "cab-tree.json", cabinet)
	return kit


def trees(kit: Path) -> tuple[dict, dict]:
	return json.loads((kit / "disc-tree.json").read_text()), json.loads((kit / "cab-tree.json").read_text())


def test_the_proxy_inventory_has_empty_coverage_problems(proxy_kit):
	started = time.monotonic()
	result = inventory.base(proxy_kit)
	assert time.monotonic() - started < 30
	disc, cabinet = trees(proxy_kit)
	assert inventory.coverage(result, disc, cabinet) == []
	assert inventory.missing_texts(result, disc) == []
	assert result["from"] == "table"
	listed = {component["id"] for component in result["components"]}
	assert {
		"reactos",
		"afterglow-fork",
		"afterglow-themes",
		"afterglow-savers",
		"afterglow-ui-font",
		"wine-gecko",
		"winevdm",
		"droid",
	} <= listed
	assert {"afterglow-porchlight", "afterfetch"}.isdisjoint(listed)  # the proxy disc carries neither
	assert len(disc["files"]) == 1320 and len(cabinet["files"]) == 1108


def test_the_proxy_names_each_optional_file_under_its_component(proxy_kit):
	by_id = {component["id"]: component for component in inventory.base(proxy_kit)["components"]}
	assert "C:/ReactOS/winevdm_setup.exe" in by_id["winevdm"]["paths"]
	assert "C:/ReactOS/wine_gecko-2.40-x86.msi" in by_id["wine-gecko"]["paths"]
	assert (
		"reactos/system32/AGLOGON.SCR" in by_id["afterglow-savers"]["paths"]
		or "reactos/system32/AG*.SCR" in by_id["afterglow-savers"]["paths"]
	)
	assert by_id["afterglow-ui-font"]["licence_texts"] == ["OFL.txt"]
	assert by_id["afterglow-themes"]["version"] == "e87157bfa56d8283baca9d34903506257d372501"
	assert len(by_id["afterglow-themes"]["paths"]) > 100


@pytest.mark.skipif(not (FORK / ".git").exists(), reason="the fork's clone is not on this machine")
def test_the_checkout_and_the_table_agree_on_the_proxy_disc(proxy_kit, tmp_path):
	info = json.loads((proxy_kit / "kit.json").read_text())
	assert info["fork"]["commit"] == COMMIT
	from_table = inventory.base(proxy_kit)
	have = subprocess.run(["git", "-C", str(FORK), "cat-file", "-e", f"{COMMIT}^{{commit}}"], capture_output=True).returncode == 0
	if not have:
		pytest.skip("the clone does not hold the disc's commit")
	from_checkout = inventory.base(proxy_kit, FORK)
	assert from_checkout["from"] == "checkout"
	assert {**from_checkout, "from": "table"} == from_table


def test_the_notices_for_the_proxy_kit(proxy_kit, tmp_path):
	folder = tmp_path / "sunset"
	shutil.copytree(FIXTURES / "remixes" / "sunset", folder)
	resolved = recipe.load(folder, recipe.load_kit(proxy_kit))
	disc, _ = trees(proxy_kit)
	names = sorted(Path(entry["path"]).stem for entry in disc["files"] if entry["path"].startswith("reactos/Web/Wallpaper/"))
	base_info = {"wallpapers": [{"name": name} for name in names]}
	result = inventory.with_remix(inventory.base(proxy_kit), resolved)
	assert len(names) == 20
	assert canonical.dumps_bytes(result) == golden("inventory-proxy.json", canonical.dumps_bytes(result))
	credits = notices.render_credits(resolved, result, base_info)
	assert credits == golden("credits-proxy.txt", credits)
	source = notices.render_source(resolved, json.loads((proxy_kit / "kit.json").read_text()), result, CATALOGUE)
	assert source == golden("source-none-proxy.txt", source)
