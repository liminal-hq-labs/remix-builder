# Tests for the disc build with a trim, on the synthetic fork disc whose INFs are written from the trim data: what changes on the disc and
# in `remix.cab`, that `reactos.cab` does not, the lock, payload, inventory and notices, the install CD, and each refusal.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import shutil
import subprocess

import pytest

import fakedisc
from remix_engine import lockfile, recipe
from remix_engine.commands import remix_iso
from remix_engine.errors import EngineError
from remix_engine.inf import InfFile
from remix_engine.trim import data as trimdata
from test_delta_support import disc_files
from trim_support import DATA, GEORGIA, TrimBase

pytestmark = pytest.mark.skipif(
	not fakedisc.tools_present() or shutil.which("cabextract") is None, reason="needs mkisofs, gcab, xorriso and cabextract"
)

COMPACT = {"sets": {"remix.target": "v86", "trim.profile": "compact"}}


@pytest.fixture(scope="module")
def base(tmp_path_factory):
	return TrimBase(tmp_path_factory.mktemp("trim"))


@pytest.fixture(scope="module")
def built(base):
	stage = base.stage()
	result = remix_iso.build(base.remix(**COMPACT), base.kit, stage, install_cd=True, work=base.work)
	return result, stage


def lines(data: bytes) -> list[str]:
	return [text for text, _ in InfFile(data).lines]


def cab_member(cabinet: bytes, name: str, tmp_path) -> bytes:
	path = tmp_path / "x.cab"
	path.write_bytes(cabinet)
	done = subprocess.run(["cabextract", "-q", "-p", "-F", name, str(path)], capture_output=True, check=True)
	return done.stdout


def removed_lines(before: bytes, after: bytes) -> list[str]:
	"""The lines of `before` that are not in `after`, after checking that the rest are the same lines in the same order."""
	old, new = lines(before), lines(after)
	kept = iter(new)
	gone = []
	pending = next(kept, None)
	for text in old:
		if text == pending:
			pending = next(kept, None)
		else:
			gone.append(text)
	assert pending is None, "the filtered file holds a line the base does not"
	return gone


def test_the_disc_differs_in_the_two_inf_files_and_reactos_cab_does_not(base, built):
	result, _ = built
	before, after = disc_files(base.iso), disc_files(result.iso)
	changed = sorted(path for path in before if path in after and before[path] != after[path])
	assert changed == ["i386/reactos.inf", "i386/registry.inf", "i386/txtsetup.sif"]
	assert before["i386/reactos.cab"] == after["i386/reactos.cab"]
	assert set(before) <= set(after)


def test_reactos_inf_loses_exactly_the_groups_files_and_the_replaced_inf(base, built):
	result, _ = built
	gone = removed_lines(disc_files(base.iso)["i386/reactos.inf"], disc_files(result.iso)["i386/reactos.inf"])
	files = {f"{entry.name}={entry.dir_id}" for group_id in DATA.profiles["compact"].groups for entry in DATA.groups[group_id].files}
	listed = {text for text in gone if "=" in text and not text.split("=")[0].strip().isdigit()}
	assert listed == files | {"shortcuts.inf=6", "rosapps_shortcuts.inf=6"}
	assert len(files) == 66


def test_a_directory_goes_with_its_last_file_and_an_empty_one_stays(base, built):
	result, _ = built
	gone = removed_lines(disc_files(base.iso)["i386/reactos.inf"], disc_files(result.iso)["i386/reactos.inf"])
	directories = sorted(int(text.split("=")[0]) for text in gone if text.split("=")[0].strip().isdigit())
	assert directories == [18, 62, 64, 65]
	assert "90 = Empty" in lines(disc_files(result.iso)["i386/reactos.inf"])


def test_registry_inf_loses_only_the_droid_lines(base, built):
	result, _ = built
	gone = removed_lines(disc_files(base.iso)["i386/registry.inf"], disc_files(result.iso)["i386/registry.inf"])
	assert gone == list(DATA.groups["droid"].registry)
	assert GEORGIA in lines(disc_files(result.iso)["i386/registry.inf"])


def test_the_filtered_shortcut_inf_is_in_remix_cab_under_its_own_name_and_directory(base, built, tmp_path):
	result, _ = built
	after = disc_files(result.iso)
	original = cab_member(disc_files(base.iso)["i386/reactos.cab"], "shortcuts.inf", tmp_path)
	filtered = cab_member(after["i386/remix.cab"], "shortcuts.inf", tmp_path)
	gone = removed_lines(original, filtered)
	assert sorted(gone) == sorted([item.line for item in DATA.groups["games"].shortcuts] + ["GamesShortcuts=2, %GAMES%"])
	assert filtered.startswith(b"\xff\xfe")
	listing = lines(after["i386/remix.inf"])
	assert "shortcuts.inf=6" in listing and "6 = inf" in listing


def test_the_payload_says_what_was_left_off_and_what_replaced_it(built):
	result, _ = built
	payload = json.loads(result.payload.read_text())
	trim = payload["install"]["trim"]
	assert trim["profile"] == "compact" and trim["groups"] == sorted(DATA.profiles["compact"].groups)
	assert len(trim["removed"]) == 66 and {item["component"] for item in trim["removed"]} >= {"wine-gecko", "droid-font", "reactos"}
	assert trim["absent"] == ["ReactOS/Installer", "ReactOS/system32/gecko"]
	assert trim["kept_addons"] == []
	assert [item["path"] for item in trim["replaced"]] == ["ReactOS/inf/rosapps_shortcuts.inf", "ReactOS/inf/shortcuts.inf"]
	assert len(trim["shortcuts_removed"]) == 5 and trim["registry_removed"][0]["hive"] == "machine"
	paths = {item["path"]: item for item in payload["install"]["files"]}
	assert paths["ReactOS/inf/shortcuts.inf"]["how"] == "cabinet" and paths["ReactOS/inf/shortcuts.inf"]["component"] == "reactos"
	changed = {item["path"] for item in payload["disc"]["changed"]}
	assert {"i386/reactos.inf", "i386/registry.inf"} <= changed


def test_a_remix_without_trim_has_no_trim_in_its_lock_payload_or_inventory(base):
	stage = base.stage()
	folder = base.remix()
	result = remix_iso.build(folder, base.kit, stage, work=base.work)
	payload = json.loads(result.payload.read_text())
	assert "trim" not in payload["install"] and "trim" not in json.loads((folder / "remix.lock.json").read_text())
	assert not any("installed" in component for component in json.loads((stage / "inventory.json").read_text())["components"])
	assert b"Left off the installed system" not in (stage / "REMIX-CHANGES.txt").read_bytes()
	assert result.iso.name and set(disc_files(result.iso)) - set(disc_files(base.iso)) >= {"i386/remix.cab"}


def test_the_lock_holds_the_data_hash_and_the_files_left_off_and_drifts_with_the_profile(base):
	folder = base.remix(**COMPACT)
	lock = json.loads((folder / "remix.lock.json").read_text())
	assert lock["trim"]["data_sha256"] == trimdata.load().sha256 and lock["trim"]["groups"] == sorted(DATA.profiles["compact"].groups)
	assert len(lock["trim"]["removed"]) == 66 and all(len(item["sha256"]) == 64 for item in lock["trim"]["removed"])
	assert lock["keys"]["trim.profile"] == "compact"
	text = (folder / "remix.toml").read_text().replace('profile = "compact"', 'profile = "full"')
	(folder / "remix.toml").write_text(text)
	with pytest.raises(EngineError) as drift:
		lockfile.check(folder, recipe.load_kit(base.kit))
	assert drift.value.code == "lock.drift"


def test_the_build_is_the_same_bytes_twice(base):
	folder = base.remix(**COMPACT)
	one = remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	two = remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	assert one.iso.read_bytes() == two.iso.read_bytes() and one.payload.read_bytes() == two.payload.read_bytes()


def test_the_install_cd_carries_the_same_trim(base, built):
	result, _ = built
	published, cd = disc_files(result.iso), disc_files(result.install_cd)
	for name in ("i386/reactos.inf", "i386/registry.inf"):
		assert published[name] == cd[name]
	assert b"shortcuts.inf" in cd["i386/remix.inf"] and b"REMIX.CMD" in cd["i386/remix.inf"]


def test_the_inventory_marks_what_is_not_installed_and_the_notices_say_so(base, built):
	_, stage = built
	components = {item["id"]: item for item in json.loads((stage / "inventory.json").read_text())["components"]}
	not_installed = {name for name, item in components.items() if item.get("installed") is False}
	assert "droid" in not_installed and "reactos" not in not_installed
	assert "On the disc, not installed by this remix." in (stage / "SOURCE.txt").read_text()
	assert "On the disc, not installed by this remix." in (stage / "CREDITS.txt").read_text()


def test_the_notices_list_the_groups_and_the_changed_reactos_files(built):
	_, stage = built
	changes = (stage / "REMIX-CHANGES.txt").read_text()
	assert "Left off the installed system" in changes and "Games: " in changes and "Browser engine (Wine Gecko)" in changes
	assert "i386/reactos.inf" in changes and "i386/registry.inf" in changes and "inf/shortcuts.inf (in remix.cab)" in changes
	assert "not installed by this remix" in (stage / "REMIX-README.txt").read_text()


def test_on_the_iso_target_gecko_stays_and_the_payload_says_why(base):
	stage = base.stage()
	result = remix_iso.build(base.remix({"trim.profile": "compact"}), base.kit, stage, work=base.work)
	payload = json.loads(result.payload.read_text())["install"]["trim"]
	assert payload["kept_addons"] == ["gecko"] and "gecko" not in payload["groups"]
	assert b"wine_gecko-2.40-x86.msi=1" in disc_files(result.iso)["i386/reactos.inf"]
	assert "Left on the disc and installed by Setup: Browser engine (Wine Gecko)" in (stage / "REMIX-CHANGES.txt").read_text()


def test_every_group_and_the_tour_off_build_and_audit_clean(base):
	remove = [group for group in DATA.user_groups()]
	sets = {"remix.target": "v86", "trim.profile": "compact", "trim.remove": remove, "welcome.tour": "off"}
	stage = base.stage()
	result = remix_iso.build(base.remix(sets), base.kit, stage, work=base.work)
	trim = json.loads(result.payload.read_text())["install"]["trim"]
	assert set(trim["groups"]) == set(DATA.groups)
	files = disc_files(result.iso)
	assert b"afterglow_shortcuts.inf" not in files["i386/reactos.inf"] and b"AGPORCH" not in files["i386/reactos.inf"]
	registry = InfFile(files["i386/registry.inf"])
	assert [text for text, _ in registry.lines if "AGPORCH" in text or "otvdm" in text] == []
	syssetup = cab_member(files["i386/remix.cab"], "syssetup.inf", stage.parent)
	assert b"shellbtrfs.dll" not in syssetup and b"zipfldr.dll" in syssetup


def test_a_line_the_audit_finds_naming_a_removed_file_stops_the_build(tmp_path):
	extra = ('HKCR,"Applications\\sol.exe\\shell\\open\\command","",0x00020000,"%SystemRoot%\\system32\\sol.exe ""%1"""',)
	trouble = TrimBase(tmp_path, extra_registry=extra)
	stage = trouble.stage()
	with pytest.raises(EngineError) as refused:
		remix_iso.build(trouble.remix(**COMPACT), trouble.kit, stage, work=trouble.work)
	assert (
		refused.value.code == "trim.dangling"
		and refused.value.subject.startswith("i386/registry.inf:")
		and "sol.exe" in refused.value.message
	)
	assert not list(stage.glob("*.iso"))


def test_a_shortcut_to_a_removed_program_is_trim_needed(base):
	row = {"name": "Cards", "target": "C:\\ReactOS\\system32\\sol.exe", "place": "desktop"}
	with pytest.raises(EngineError) as refused:
		remix_iso.build(base.remix(COMPACT["sets"], {"shortcuts": [row]}), base.kit, base.stage(), work=base.work)
	assert refused.value.code == "trim.needed" and refused.value.subject == "shortcuts[0].target"


def test_winevdm_cannot_go_while_the_windows_3x_shortcut_needs_it(base):
	row = {"name": "Old", "target": "C:\\Program Files\\otvdm\\otvdmw.exe", "place": "desktop"}
	sets = {"remix.target": "v86", "trim.remove": ["winevdm"]}
	with pytest.raises(EngineError) as refused:
		remix_iso.build(base.remix(sets, {"shortcuts": [row]}), base.kit, base.stage(), work=base.work)
	assert refused.value.code == "trim.needed" and "Program Files/otvdm" in refused.value.message
	kept = remix_iso.build(base.remix(COMPACT["sets"], {"shortcuts": [row]}), base.kit, base.stage(), work=base.work)
	assert kept.iso.is_file()


def test_a_removed_files_place_may_be_taken_by_the_remix_and_otherwise_may_not(base):
	files = {"files/sol.exe": b"my game"}
	table = {"files": [{"source": "files/sol.exe", "destination": "C:\\ReactOS\\system32\\sol.exe"}]}
	with pytest.raises(EngineError) as refused:
		remix_iso.build(base.remix({"remix.target": "v86"}, table, files), base.kit, base.stage(), work=base.work)
	assert "reactos.cab already installs sol.exe" in refused.value.message
	built = remix_iso.build(base.remix(COMPACT["sets"], table, files), base.kit, base.stage(), work=base.work)
	assert built.iso.is_file()


def test_a_trim_files_path_that_is_protected_or_unknown_is_refused_when_the_recipe_loads(base):
	kit = recipe.load_kit(base.kit)
	for path, code in (("C:\\ReactOS\\explorer.exe", "trim.protected"), ("C:\\ReactOS\\system32\\nothing.exe", "trim.unknown")):
		folder = base.remix({"trim.files": [path]}, lock=False)
		with pytest.raises(EngineError) as refused:
			recipe.load(folder, kit)
		assert refused.value.code == code and refused.value.subject == "trim.files"


def test_a_trim_files_path_naming_a_file_a_shortcut_uses_is_dangling(base):
	sets = {"remix.target": "v86", "trim.files": ["C:\\ReactOS\\system32\\sol.exe"]}
	with pytest.raises(EngineError) as refused:
		remix_iso.build(base.remix(sets), base.kit, base.stage(), work=base.work)
	assert refused.value.code == "trim.dangling" and "sol.exe" in refused.value.message


def test_a_trim_files_path_removes_just_that_file_and_warns(base):
	events = []

	class Collector:
		def __getattr__(self, name):
			return lambda *args, **kwargs: events.append((name, args))

	sets = {"remix.target": "v86", "trim.files": ["C:\\ReactOS\\system32\\cards.dll"]}
	result = remix_iso.build(base.remix(sets), base.kit, base.stage(), events=Collector(), work=base.work)
	trim = json.loads(result.payload.read_text())["install"]["trim"]
	assert [item["path"] for item in trim["removed"]] == ["ReactOS/system32/cards.dll"] and trim["groups"] == []
	assert any(name == "warning" and args[0] == "WARN-TRIM-PATH" for name, args in events)


def test_the_trim_stage_is_quick_on_the_synthetic_disc(base):
	import time

	started = time.monotonic()
	remix_iso.build(base.remix(**COMPACT), base.kit, base.stage(), work=base.work)
	assert time.monotonic() - started < 20
