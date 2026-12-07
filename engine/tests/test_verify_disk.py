# Tests for the installed-disk check: a FAT32 image made in the test holds payload files (one wrong, one missing), hive fixtures for the
# Default User, the first user and the machine, and the first-logon log; the report's `files`, `registry` and `first_logon` are what the
# payload says they should be.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import shutil

import pytest

from hive_fixture import binary, build_hive, dword, expand, key, multi, sz
from remix_engine.delta.firstlogon import nonce as make_nonce
from remix_engine.vm.verify import check_disk, expected_nonce
from vm_support import make_fat_image, put

pytestmark = pytest.mark.skipif(shutil.which("mformat") is None, reason="needs mtools")

LOCK, KIT = "a" * 64, "b" * 64
NONCE = make_nonce(LOCK, KIT)


def sha(data: bytes) -> str:
	return hashlib.sha256(data).hexdigest()


def record(hive, root, path, name, kind, data, source="schema"):
	return {"hive": hive, "root": root, "key": path, "name": name, "type": kind, "data": data, "source": source}


DESKTOP = "Control Panel\\Desktop"
PAYLOAD = {
	"base": {"kit_sha256": KIT},
	"lock": {"sha256": LOCK},
	"install": {
		"files": [
			{"path": "ReactOS/REMIX-README.txt", "sha256": sha(b"readme")},
			{"path": "ReactOS/Web/Wallpaper/Lake.bmp", "sha256": sha(b"the right bytes")},
			{"path": "Quill/QUILL.EXE", "sha256": sha(b"quill")},
		],
		"registry": [
			record("default-user", "HKCU", DESKTOP, "FontSmoothingType", "REG_DWORD", "2"),
			record("default-user", "HKCU", DESKTOP, "Wallpaper", "REG_SZ", "C:\\Lake.bmp"),
			record("machine", "HKLM", "Software\\Remix\\Settings", "Path", "REG_EXPAND_SZ", "%SystemRoot%\\Remix"),
			record("machine", "HKLM", "Software\\Remix\\Settings", "Blob", "REG_BINARY", "0a0b"),
			record("machine", "HKLM", "Software\\Remix\\Settings", "List", "REG_MULTI_SZ", "one\ntwo"),
			record(
				"machine",
				"HKLM",
				"Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce",
				"RemixSetup",
				"REG_EXPAND_SZ",
				"x",
				"first-logon",
			),
			record("classes", "HKCR", ".remix", "", "REG_SZ", "remixfile"),
		],
	},
}


def hives():
	user_ok = build_hive({"Control Panel": key({}, {"Desktop": key({"FontSmoothingType": dword(2), "Wallpaper": sz("C:\\Lake.bmp")})})})
	user_different = build_hive(
		{"Control Panel": key({}, {"Desktop": key({"FontSmoothingType": dword(1), "Wallpaper": sz("C:\\Lake.bmp")})})}
	)
	machine = build_hive(
		{
			"Remix": key(
				{}, {"Settings": key({"Path": expand("%SystemRoot%\\Remix"), "Blob": binary(b"\x0a\x0b"), "List": multi("one", "two")})}
			),
			"Classes": key({}, {".remix": key({"": sz("remixfile")})}),
		}
	)
	return user_ok, user_different, machine


def disk(tmp_path, first_user_hive=None, log=None, done=None):
	fat = make_fat_image(tmp_path / "disk.img", 16)
	user_ok, user_different, machine = hives()
	put(fat, "ReactOS/REMIX-README.txt", b"readme", tmp_path)
	put(fat, "ReactOS/Web/Wallpaper/Lake.bmp", b"the wrong bytes", tmp_path)
	put(fat, "ReactOS/system32/config/SOFTWARE", machine, tmp_path)
	put(fat, "Documents and Settings/Default User/NTUSER.DAT", user_ok, tmp_path)
	put(fat, "Documents and Settings/All Users/placeholder.txt", b"x", tmp_path)
	put(fat, "Documents and Settings/Administrator/NTUSER.DAT", first_user_hive or user_different, tmp_path)
	if log is not None:
		put(fat, "ReactOS/Remix/remix.log", log.encode(), tmp_path)
	if done is not None:
		put(fat, "ReactOS/Remix/remix.done", done.encode(), tmp_path)
	return fat.image


LOG = f"remix: start {NONCE}\r\nremix: status shortcut-01 {NONCE} 0\r\nremix: done {NONCE}\r\n"


def test_the_nonce_is_the_builds(tmp_path):
	assert expected_nonce(PAYLOAD) == NONCE


def test_files_and_registry_are_checked_against_the_payload(tmp_path):
	result = check_disk(disk(tmp_path, log=LOG, done=f"{NONCE}\r\n"), PAYLOAD)
	assert result["files"]["checked"] == 3
	assert result["files"]["missing"] == ["Quill/QUILL.EXE"]
	assert result["files"]["different"] == [
		{"path": "ReactOS/Web/Wallpaper/Lake.bmp", "expected": sha(b"the right bytes"), "found": sha(b"the wrong bytes")}
	]
	registry = result["registry"]
	assert registry["checked"] == 6  # the first-logon RunOnce is consumed by the logon and not checked
	assert registry["different"] == [
		{"hive": "first-user", "key": DESKTOP, "name": "FontSmoothingType", "expected": "2", "found": "1"},
	]
	assert result["users"] == ["Administrator"]


def test_a_matching_first_user_hive_is_clean(tmp_path):
	user_ok = hives()[0]
	result = check_disk(disk(tmp_path, first_user_hive=user_ok, log=LOG), PAYLOAD)
	assert result["registry"]["different"] == []


def test_the_first_logon_log_and_marker_decide_done(tmp_path):
	result = check_disk(disk(tmp_path, log=LOG, done=f"{NONCE}\r\n"), PAYLOAD)
	assert result["first_logon"] == {"done": True, "actions": [{"id": "shortcut-01", "rc": 0}]}
	assert result["logs"]["remix.done"].strip() == NONCE and "remix: done" in result["logs"]["remix.log"]
	not_done = check_disk(disk(tmp_path, log=LOG), PAYLOAD)
	assert not_done["first_logon"]["done"] is False and not_done["logs"]["remix.done"] is None
	other = check_disk(disk(tmp_path, log=LOG, done="0123456789abcdef"), PAYLOAD)
	assert other["first_logon"]["done"] is False


def test_a_failed_action_keeps_its_code(tmp_path):
	log = LOG.replace(f"shortcut-01 {NONCE} 0", f"shortcut-01 {NONCE} 1")
	result = check_disk(disk(tmp_path, log=log, done=NONCE), PAYLOAD)
	assert result["first_logon"]["actions"] == [{"id": "shortcut-01", "rc": 1}]


def test_a_value_of_another_type_or_a_missing_hive_is_different(tmp_path):
	payload = {
		**PAYLOAD,
		"install": {
			"files": [],
			"registry": [
				record("machine", "HKLM", "Software\\Remix\\Settings", "Path", "REG_SZ", "%SystemRoot%\\Remix"),
				record("machine", "HKLM", "System\\CurrentControlSet\\Control", "X", "REG_DWORD", "1"),
				record("machine", "HKLM", "Software\\Remix\\Settings", "Gone", "DELETE", ""),
			],
		},
	}
	result = check_disk(disk(tmp_path), payload)
	different = result["registry"]["different"]
	assert different[0]["type"] == "REG_SZ" and different[0]["found_type"] == "REG_EXPAND_SZ"
	assert different[1]["found"] is None and "SYSTEM" in different[1]["detail"]
	assert len(different) == 2  # the deleted value is absent, as it should be


RUN = "Software\\Microsoft\\Windows\\CurrentVersion\\Run"


def run_value_disk(tmp_path):
	"""Setup left `kbswitch.exe` in the Default User hive after the INF; the first-logon script deleted it from the first user's."""
	fat = make_fat_image(tmp_path / "disk.img", 16)
	has = build_hive(
		{
			"Software": key(
				{},
				{
					"Microsoft": key(
						{}, {"Windows": key({}, {"CurrentVersion": key({}, {"Run": key({"kbswitch.exe": sz("kbswitch.exe")})})})}
					)
				},
			)
		}
	)
	gone = build_hive({"Software": key({}, {"Microsoft": key({}, {"Windows": key({}, {"CurrentVersion": key({}, {"Run": key({})})})})})})
	put(fat, "Documents and Settings/Default User/NTUSER.DAT", has, tmp_path)
	put(fat, "Documents and Settings/Administrator/NTUSER.DAT", gone, tmp_path)
	return fat.image


@pytest.mark.parametrize(("at_logon", "different"), [(True, 0), (False, 1)])
def test_a_logon_file_deletion_of_a_run_value_is_checked_in_the_first_users_hive(tmp_path, at_logon, different):
	row = record("default-user", "HKCU", RUN, "kbswitch.exe", "DELETE", "", "reg/l.reg")
	payload = {**PAYLOAD, "install": {"files": [], "registry": [{**row, "at_logon": True} if at_logon else row]}}
	result = check_disk(run_value_disk(tmp_path), payload)
	assert result["registry"]["checked"] == 1
	assert [(d["hive"], d["name"]) for d in result["registry"]["different"]] == [("default-user", "kbswitch.exe")][:different]
