# The `quill-tryme` pattern resolves against the synthetic kit, refuses only the tour on a kit without Porchlight, and reaches the lock.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import shutil
from pathlib import Path

import pytest

from remix_engine import lockfile, recipe
from test_recipe_support import ALL_FEATURES, ISO_SHA, make_kit

PATTERNS = Path(__file__).resolve().parents[2] / "patterns"


@pytest.fixture
def folder(tmp_path):
	"""What `remix init --pattern quill-tryme` makes: the recipe without `[pattern]`, the disc sum and the placeholder files."""
	remix = tmp_path / "quill"
	shutil.copytree(PATTERNS / "quill-tryme", remix)
	(remix / ".remix").mkdir()
	(remix / ".remix" / "owned").write_text("owned\n")
	text = (PATTERNS / "quill-tryme.toml").read_text()
	lines = text.split("\n")
	start = lines.index("[pattern]")
	end = lines.index("", start)
	del lines[start : end + 1]
	text = "\n".join(lines).replace('kind = "afterglow-fork"', f'kind = "afterglow-fork"\niso_sha256 = "{ISO_SHA}"')
	(remix / "remix.toml").write_text(text)
	return remix


def test_it_resolves_with_the_tour_only_refused_on_a_kit_without_porchlight(folder, tmp_path):
	kit = recipe.load_kit(make_kit(tmp_path / "kit", [f for f in ALL_FEATURES if f != "porchlight"]))
	resolved = recipe.load(folder, kit, strict=False)
	assert [item.key for item in resolved.refused] == ["welcome.tour"]


def test_it_resolves_cleanly_and_its_keys_reach_the_lock(folder, tmp_path):
	kit = recipe.load_kit(make_kit(tmp_path / "kit"))
	resolved = recipe.load(folder, kit)
	assert resolved.refused == []
	lock = lockfile.build(folder, kit)
	assert lock["keys"]["remix.target"] == "v86" and lock["keys"]["remix.distribution"] == "public"
	assert lock["keys"]["mouse.linear"] is True and lock["keys"]["desktop.hide_icons"] is True
	assert lock["keys"]["wallpapers.default"] == "Quill Afterglow"
	assert [item["id"] for item in lock["components"]] == ["quill", "v86-host-link", "ghostwriter"]
	assert len(lock["files"]) == 19 and lock["reg_files"][0]["source"] == "reg/quill-errors.reg"
	assert [row["source"] for row in lock["reg_files"]][-1] == "reg/quill-state-size-logon.reg"
	assert resolved.value("registry.logon_files") == ["reg/quill-state-size-logon.reg"]
	logon = (folder / "reg/quill-state-size-logon.reg").read_text()
	assert "[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run]" in logon
	assert '"kbswitch.exe"=-' in logon and '"AfterglowPorchlight"=-' in logon
	assert [row["name"] for row in resolved.tables("startup")] == ["Quill", "HostLink", "HostLinkTray"]
	assert resolved.value("image.size_mib") == 4096 and resolved.value("image.audio") == "ac97"
	# The old Quill remix's look: two Quill shortcuts, stock links gone, the demo letter opened from `Run`.
	assert [row["name"] for row in resolved.tables("shortcuts")] == ["Quill", "Quill (Windows 3.x, slow)"]
	assert lock["keys"]["desktop.remove_links"] == ["Afterglow Read Me", "Command Prompt", "Install ReactOS"]
	assert resolved.tables("startup")[0]["command"] == '"C:\\Quill\\QUILL32.EXE" "C:\\Quill\\DEMO.QLD"'
