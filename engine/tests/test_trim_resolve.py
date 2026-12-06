# Tests for what a recipe leaves off: the order of the profile, `keep`, `remove`, the internal groups and `files`; the `iso` add-on rule;
# each refusal; and what the remix uses that the trim must not remove.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import pytest

from remix_engine import recipe
from remix_engine.errors import EngineError
from remix_engine.trim import data as trimdata
from remix_engine.trim import resolve
from remix_engine.trim.resolve import Inputs
from test_recipe_support import ALL_FEATURES, make_kit, make_remix

DATA = trimdata.load()
COMPACT = set(DATA.profiles["compact"].groups)


class Kit:
	"""The parts of a kit the trim reads: its features and, for `trim.files`, the dir ids and the cabinet's rows."""

	def __init__(self, features=None, rows=()):
		self.features = frozenset(ALL_FEATURES if features is None else features)
		self.base = {"dir_ids": {"1": "", "2": "system32", "4": "Fonts"}, "wallpapers": [], "themes": []}
		self.cab_tree = {"files": [{"name": name, "dir_id": dir_id} for name, dir_id in rows]}


def inputs(profile="full", remove=(), keep=(), files=(), tour="autostart", target="v86"):
	return Inputs(profile, tuple(remove), tuple(keep), tuple(files), tour, target)


def groups(**kwargs):
	return set(resolve.select(inputs(**kwargs), Kit()).groups)


def test_full_removes_nothing_and_compact_removes_its_groups_on_v86():
	assert not resolve.select(inputs(), Kit())
	assert groups(profile="compact") == COMPACT


def test_keep_takes_a_group_out_and_remove_adds_one():
	assert groups(profile="compact", keep=["droid"]) == COMPACT - {"droid"}
	assert groups(profile="compact", remove=["charmap", "droid"]) == COMPACT | {"charmap"}
	assert groups(remove=["accessories"]) == {"accessories"}


def test_welcome_tour_off_adds_porchlight_and_only_then():
	assert groups(tour="off") == {"porchlight"}
	assert "porchlight" not in groups(profile="compact", tour="menu")
	assert groups(profile="compact", tour="off") == COMPACT | {"porchlight"}


def test_the_entries_are_sorted_and_stable_whatever_the_order_asked():
	one = resolve.select(inputs(profile="compact", remove=["charmap", "net-tools"]), Kit())
	two = resolve.select(inputs(profile="compact", remove=["net-tools", "charmap"]), Kit())
	assert one.entries == two.entries and one.groups == two.groups
	assert list(one.entries) == sorted(one.entries, key=lambda entry: (entry.name.casefold(), entry.dir_id))
	assert len({entry.key for entry in one.entries}) == len(one.entries)


def test_on_the_iso_target_gecko_and_winevdm_stay_with_a_reason():
	selection = resolve.select(inputs(profile="compact", target="iso"), Kit())
	assert set(selection.groups) == COMPACT - {"gecko"} and selection.kept_addons == ("gecko",)
	assert "Browser engine (Wine Gecko) stay on this disc" in resolve.words(inputs(profile="compact", target="iso"), Kit())
	assert "Setup would ask to download them" in resolve.words(inputs(profile="compact", target="iso"), Kit())


def test_the_addons_switch_lifts_the_iso_rule():
	kit = Kit([*ALL_FEATURES, "addons-switch"])
	selection = resolve.select(inputs(profile="compact", target="iso"), kit)
	assert "gecko" in selection.groups and selection.kept_addons == ()


def test_naming_an_addon_on_the_iso_target_is_refused():
	problems = resolve.problems(inputs(remove=["winevdm"], target="iso"), Kit(), DATA)
	assert problems[0][:2] == ("trim.remove", "key.unsupported") and "Setup would ask to download it" in problems[0][2]
	assert resolve.problems(inputs(remove=["winevdm"], target="v86"), Kit(), DATA) == []


def test_keep_of_a_group_the_profile_does_not_remove_is_invalid():
	problems = resolve.problems(inputs(profile="compact", keep=["charmap"]), Kit(), DATA)
	assert problems[0][:2] == ("trim.keep", "key.invalid") and "charmap" in problems[0][2]
	assert resolve.problems(inputs(keep=["droid"]), Kit(), DATA)[0][1] == "key.invalid"


def test_a_group_whose_kit_feature_is_missing_is_refused_by_name_and_skipped_by_a_profile():
	kit = Kit([name for name in ALL_FEATURES if name != "optional-droid"])
	assert resolve.problems(inputs(remove=["droid"]), kit, DATA)[0][1] == "key.unsupported"
	assert "droid" not in resolve.select(inputs(profile="compact"), kit).groups


def test_files_are_mapped_to_source_entries_and_refused_otherwise():
	kit = Kit(rows=[("telnet.exe", 2), ("explorer.exe", 1), ("georgia.ttf", 4)])
	selection = resolve.select(inputs(files=["C:\\ReactOS\\system32\\telnet.exe", "c:\\reactos\\Fonts\\GEORGIA.ttf"]), kit)
	assert [entry.text() for entry in selection.entries] == ["georgia.ttf=4", "telnet.exe=2"]
	assert resolve.problems(inputs(files=["C:\\ReactOS\\system32\\btrfs.sys"]), kit, DATA)[0][:2] == ("trim.files", "trim.unknown")
	assert resolve.problems(inputs(files=["C:\\ReactOS\\explorer.exe"]), kit, DATA)[0][:2] == ("trim.files", "trim.protected")
	with pytest.raises(EngineError) as refused:
		resolve.select(inputs(files=["C:\\ReactOS\\system32\\nothing.exe"]), kit)
	assert refused.value.code == "trim.unknown" and refused.value.subject == "trim.files"


def test_the_words_say_what_it_leaves_off_and_what_it_is_worth():
	text = resolve.words(inputs(profile="compact"), Kit())
	assert text.startswith("Leaves 7 groups (66 files) off the installed system: about ")
	assert "the published disc keeps its size because reactos.cab is unchanged" in text and "v86 image's parts are about" in text
	assert resolve.words(inputs(), Kit()) == "Leaves nothing off the installed system"


def test_explain_carries_the_trim_sentence_on_the_first_key_set(tmp_path):
	folder = make_remix(tmp_path / "r", {"trim.profile": "compact", "trim.remove": ["charmap"], "remix.target": "v86"})
	resolved = recipe.load(folder, recipe.load_kit(make_kit(tmp_path / "kit")))
	changes = {change.key: change for change in resolved.changed()}
	assert changes["trim.profile"].words.startswith("Leaves 8 groups")
	assert changes["trim.remove"].words == "Also leaves off charmap"


def test_a_recipe_without_trim_keeps_its_hash(tmp_path):
	kit = recipe.load_kit(make_kit(tmp_path / "kit"))
	plain = recipe.load(make_remix(tmp_path / "a"), kit)
	assert not any(key.startswith("trim") for key in plain.document())
	assert "trim" not in plain.document()


# ---- what the remix uses ------------------------------------------------------------------------------------------------------------


def needed(tmp_path, sets=None, tables=None, kit_rows=()):
	kit = recipe.load_kit(make_kit(tmp_path / "kit"))
	base = {**kit.base, "dir_ids": {"1": "", "2": "system32", "83": "Program Files/Afterglow/Porchlight"}}
	kit = type(kit)(**{**kit.__dict__, "base": base, "cab_tree": {"files": [{"name": n, "dir_id": d} for n, d in kit_rows]}})
	folder = make_remix(tmp_path / "remix", {"remix.target": "v86", **(sets or {})}, tables)
	resolved = recipe.load(folder, kit)
	return resolve.needed(resolved, resolve.selection_of(resolved))


def test_a_shortcut_into_a_removed_folder_or_file_is_needed(tmp_path):
	row = {"name": "Old", "target": "C:\\Program Files\\otvdm\\otvdmw.exe", "place": "desktop"}
	found = needed(tmp_path, {"trim.remove": ["winevdm"]}, {"shortcuts": [row]})
	assert found[0][0] == "shortcuts[0].target" and "Program Files/otvdm" in found[0][1]


def test_a_startup_program_that_is_removed_is_needed(tmp_path):
	rows = [("sol.exe", 2)]
	found = needed(
		tmp_path, {"trim.profile": "compact"}, {"startup": [{"name": "Game", "command": '"C:\\ReactOS\\system32\\sol.exe" /x'}]}, rows
	)
	assert found[0][0] == "startup[0].command" and "sol.exe" in found[0][1]


def test_porchlight_is_needed_while_the_tour_is_not_off(tmp_path):
	kit_rows = [("AGPORCH.EXE", 83)]
	found = needed(tmp_path, {"trim.files": ["C:\\Program Files\\Afterglow\\Porchlight\\AGPORCH.EXE"]}, kit_rows=kit_rows)
	assert found[0][0] == "welcome.tour" and "set welcome.tour to off" in found[0][1]


def test_a_remix_that_trims_nothing_needs_nothing(tmp_path):
	assert (
		needed(tmp_path, tables={"shortcuts": [{"name": "A", "target": "C:\\Program Files\\otvdm\\otvdmw.exe", "place": "desktop"}]}) == []
	)
