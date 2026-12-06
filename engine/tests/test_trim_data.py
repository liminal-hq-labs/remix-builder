# Tests for the trim data file: it loads, every profile and group in it is consistent, and a bad file is refused with the right code.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import re
from pathlib import Path

import pytest

from remix_engine.errors import EngineError
from remix_engine.trim import data as trimdata

GOOD = (Path(__file__).parent / "fixtures" / "trim" / "good.toml").read_bytes()


def test_the_engines_data_loads_and_is_stamped_with_its_disc():
	data = trimdata.load()
	assert data.base_kind == "afterglow-fork"
	assert re.fullmatch(r"[0-9a-f]{64}", data.measured_on) and len(data.sha256) == 64
	assert set(data.profiles) == {"compact"}
	assert data.profiles["compact"].groups == (
		"gecko",
		"droid",
		"games",
		"directx-helpers",
		"fonts-extra",
		"wallpapers-stepped",
		"styles-other",
	)
	assert set(data.user_groups()) == set(data.groups) - {"porchlight"}


def test_the_groups_have_the_files_the_brief_names():
	groups = trimdata.load().groups
	counts = {group_id: len(group.files) for group_id, group in groups.items()}
	assert counts == {
		"gecko": 1,
		"winevdm": 1,
		"droid": 2,
		"games": 4,
		"directx-helpers": 20,
		"fonts-extra": 25,
		"wallpapers-stepped": 10,
		"styles-other": 4,
		"charmap": 2,
		"accessories": 12,
		"net-tools": 7,
		"fs-extra": 6,
		"porchlight": 15,
	}
	assert [group_id for group_id, group in groups.items() if group.addon] == ["gecko", "winevdm"]
	assert groups["gecko"].absent_after_install == ("ReactOS/system32/gecko", "ReactOS/Installer")
	assert groups["winevdm"].absent_after_install == ("Program Files/otvdm",)


def test_no_group_reaches_a_protected_file_and_none_shares_a_file():
	data = trimdata.load()
	seen = set()
	for group in data.groups.values():
		for entry in group.files:
			assert not data.is_protected(entry.name), entry.name
			assert entry.key not in seen
			seen.add(entry.key)


def test_btrfs_sys_and_licence_texts_are_never_a_group_file():
	names = {entry.name.casefold() for group in trimdata.load().groups.values() for entry in group.files}
	assert "btrfs.sys" not in names and "copying" not in names and "readme-afterglow.txt" not in names


@pytest.mark.parametrize(
	("name", "expected"),
	[
		("COPYING", True),
		("copying.lib", True),
		("README-AFTERGLOW.txt", True),
		("iexplore.exe", True),
		("aglui.ttf", True),
		("AGLUIB.ttf", True),
		("tahomabd.ttf", True),
		("shortcuts.inf", True),
		("georgia.ttf", False),
		("sol.exe", False),
		("NOTICE_for_Droid_Font.txt", False),
	],
)
def test_protected_names(name, expected):
	assert trimdata.load().is_protected(name) is expected


def test_a_good_fixture_parses_and_its_hash_follows_its_bytes():
	data = trimdata.parse(GOOD)
	assert data.groups["games"].files[0].text() == "sol.exe=2"
	assert trimdata.parse(GOOD + b"\n# more\n").sha256 != data.sha256


@pytest.mark.parametrize(
	("old", "new", "code"),
	[
		('id = "games"\n', 'id = "Games"\n', "trim.unknown"),
		('files = ["sol.exe=2", "cards.dll=2"]', 'files = ["sol.exe=2", "sol.exe=2"]', "trim.unknown"),
		('files = ["sol.exe=2", "cards.dll=2"]', 'files = ["sol.exe", "cards.dll=2"]', "trim.unknown"),
		('files = ["sol.exe=2", "cards.dll=2"]', "files = []", "trim.unknown"),
		('files = ["sol.exe=2", "cards.dll=2"]', 'files = ["sol.exe=2", "cmd.exe=2"]', "trim.protected"),
		('files = ["sol.exe=2", "cards.dll=2"]', 'files = ["COPYING=1"]', "trim.protected"),
		('groups = ["games"]', 'groups = ["nothing"]', "trim.unknown"),
		('groups = ["games"]', 'groups = ["porch"]', "trim.unknown"),
		('title = "Games"\n', "", "trim.unknown"),
		("disc_bytes = 0", 'disc_bytes = "none"', "trim.unknown"),
		('base_kind = "afterglow-fork"\n', "", "trim.unknown"),
		('id = "compact"', 'id = "full"', "trim.unknown"),
		('[[group]]\nid = "games"', '[[group]]\nid = "games"\ntitle = "x"\n[[group]]\nid = "games"', "trim.unknown"),
	],
)
def test_a_bad_file_is_refused(old, new, code):
	text = GOOD.decode()
	assert old in text, old
	with pytest.raises(EngineError) as refused:
		trimdata.parse(text.replace(old, new, 1).encode())
	assert refused.value.code == code


def test_a_file_in_two_groups_is_refused():
	text = GOOD.decode() + '\n[[group]]\nid = "other"\ntitle = "Other"\nsummary = "s"\ncomponent = "reactos"\nfiles = ["sol.exe=2"]\n'
	with pytest.raises(EngineError) as refused:
		trimdata.parse(text.encode())
	assert refused.value.code == "trim.unknown" and "also in group games" in refused.value.message


def test_a_file_that_is_not_toml_is_refused():
	with pytest.raises(EngineError) as refused:
		trimdata.parse(b"[[group\n")
	assert refused.value.code == "trim.unknown"


def test_a_group_that_empties_a_start_menu_folder_names_the_folder_line_in_every_inf_that_makes_it():
	groups = trimdata.load().groups
	for group_id in ("games", "accessories"):
		infs = {item.inf for item in groups[group_id].shortcut_folders}
		assert infs == {"shortcuts.inf", "rosapps_shortcuts.inf"}, group_id
