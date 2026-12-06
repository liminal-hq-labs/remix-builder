# Tests for the installed-disk check of a trim: a small FAT32 disk holds a removed file, a folder the install should not have made, a
# registry value that should be gone, a shortcut that points at nothing and an empty Start menu folder, and each is found; a clean disk
# reports nothing. Also the shortcut reader and the verify report's first-problem sentence.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import shutil
from pathlib import Path

import pytest

from hive_fixture import build_hive, key, sz
from remix_engine import probe
from remix_engine.commands.remix_verify import _trim_problem
from remix_engine.delta.firstlogon import nonce as make_nonce
from remix_engine.delta.lnk import make_lnk
from remix_engine.trim import lnk_read
from remix_engine.vm.verify import check_disk
from vm_support import make_fat_image, put

pytestmark = pytest.mark.skipif(shutil.which("mformat") is None, reason="needs mtools")

LOCK, KIT = "a" * 64, "b" * 64
START = "Documents and Settings/Default User/Start Menu/Programs"
TRIM = {
	"profile": "compact",
	"groups": ["games"],
	"removed": [{"path": "ReactOS/system32/sol.exe", "sha256": "0" * 64, "size": 1, "component": "reactos"}],
	"absent": ["ReactOS/system32/gecko"],
	"registry_removed": [{"hive": "machine", "key": "SOFTWARE\\Remix\\Old", "name": ""}],
}
PAYLOAD = {"base": {"kit_sha256": KIT}, "lock": {"sha256": LOCK}, "install": {"files": [], "registry": [], "trim": TRIM}}
FIXTURE = Path(__file__).parent / "fixtures" / "trim" / "solitaire.lnk"


def link(target: str) -> bytes:
	return make_lnk(target, "", "", "x", 1, "", 0)


def disk(tmp_path, dirty: bool):
	fat = make_fat_image(tmp_path / "disk.img", 16)
	old = {"Remix": key({}, {"Old": key({"": sz("still here")})})} if dirty else {"Remix": key({}, {"New": key({"": sz("x")})})}
	put(fat, "ReactOS/system32/config/SOFTWARE", build_hive(old), tmp_path)
	put(fat, "ReactOS/system32/notepad.exe", b"notepad", tmp_path)
	put(fat, "Documents and Settings/Default User/NTUSER.DAT", build_hive({"X": key({}, {})}), tmp_path)
	put(fat, f"{START}/Accessories/Notepad.lnk", link("C:\\ReactOS\\system32\\notepad.exe"), tmp_path)
	put(fat, "Documents and Settings/All Users/Desktop/Quill.lnk", link("C:\\Quill\\QUILL32.EXE"), tmp_path)
	put(fat, "Quill/QUILL32.EXE", b"quill", tmp_path)
	put(fat, f"{START}/Startup/.keep", b"", tmp_path)
	fat.run("mdel", f"::/{START}/Startup/.keep")
	if dirty:
		put(fat, "ReactOS/system32/sol.exe", b"cards", tmp_path)
		put(fat, "ReactOS/system32/gecko/xul.dll", b"gecko", tmp_path)
		put(fat, f"{START}/Games/Spider.lnk", link("C:\\ReactOS\\system32\\spider.exe"), tmp_path)
		put(fat, f"{START}/Communications/x.tmp", b"x", tmp_path)
		fat.run("mdel", f"::/{START}/Communications/x.tmp")
	return fat.image


def test_a_clean_disk_reports_nothing_and_counts_the_links_it_read(tmp_path):
	trim = check_disk(disk(tmp_path, dirty=False), PAYLOAD)["trim"]
	assert trim["removed_present"] == [] and trim["absent_present"] == [] and trim["registry_present"] == []
	assert trim["dangling_links"] == [] and trim["empty_folders"] == [] and trim["links_checked"] == 2
	assert _trim_problem(trim) is None


def test_each_thing_the_trim_promised_is_found_when_it_is_still_there(tmp_path):
	trim = check_disk(disk(tmp_path, dirty=True), PAYLOAD)["trim"]
	assert trim["removed_present"] == ["ReactOS/system32/sol.exe"]
	assert trim["absent_present"] == ["ReactOS/system32/gecko"]
	assert trim["registry_present"] == [{"hive": "machine", "key": "SOFTWARE\\Remix\\Old", "name": ""}]
	assert trim["dangling_links"] == [{"link": f"{START}/Games/Spider.lnk", "target": "C:\\ReactOS\\system32\\spider.exe"}]
	assert trim["empty_folders"] == [f"{START}/Communications"]


def test_a_payload_without_a_trim_is_not_checked_for_one(tmp_path):
	plain = {**PAYLOAD, "install": {"files": [], "registry": []}}
	assert "trim" not in check_disk(disk(tmp_path, dirty=True), plain)


def test_the_first_problem_is_said_in_words():
	clean = {"removed_present": [], "absent_present": [], "registry_present": [], "dangling_links": [], "empty_folders": []}
	assert "1 file(s) the trim leaves off were installed" in _trim_problem({**clean, "removed_present": ["a/b"]})
	assert "the install made ReactOS/Installer" in _trim_problem({**clean, "absent_present": ["ReactOS/Installer"]})
	assert "registry value" in _trim_problem({**clean, "registry_present": [{"key": "K", "name": "N"}]})
	assert "point at a missing file" in _trim_problem({**clean, "dangling_links": [{"link": "L", "target": "T"}]})
	assert "Start menu folder" in _trim_problem({**clean, "empty_folders": ["F"]})
	assert _trim_problem(None) is None


def test_the_nonce_helper_is_the_one_the_disk_check_uses():
	assert make_nonce(LOCK, KIT)


def test_a_link_made_by_the_engine_and_one_made_by_reactos_both_give_their_target():
	assert lnk_read.target(link("C:\\Quill\\QUILL32.EXE")) == "C:\\Quill\\QUILL32.EXE"
	assert lnk_read.target(FIXTURE.read_bytes()) == "C:\\ReactOS\\system32\\sol.exe"


@pytest.mark.parametrize("data", [b"", b"not a link", b"\x4c\x00\x00\x00" + bytes(10)])
def test_what_is_not_a_link_has_no_target(data):
	assert lnk_read.target(data) is None


def test_the_addons_switch_is_a_feature_only_when_the_fork_documents_the_value():
	assert "addons-switch" not in probe._features([], "", "Setup installs the add-ons.")
	assert "addons-switch" in probe._features([], "", "HKLM\\SOFTWARE\\Liminal HQ\\Afterglow Setup OfferAddons (REG_DWORD)")
