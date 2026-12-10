# Tests for what a remix with settings puts on the disc: the cabinet's listing, `remixreg.inf`, `remix.theme`, `REMIX.CMD`, the live
# environment and the refusals the payload plan makes. A remix with a wallpaper, a scheme, shortcuts, a file, a startup entry and a `.reg`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import re
import subprocess
from pathlib import Path

import pytest

import fakedisc
from remix_engine import cab
from remix_engine.commands import remix_iso
from remix_engine.delta import firstlogon
from remix_engine.errors import EngineError
from test_delta_support import Base, disc_files
from test_recipe_support import bmp

pytestmark = pytest.mark.skipif(not fakedisc.tools_present(), reason="needs mkisofs, gcab and xorriso")

GOLDEN = Path(__file__).parent / "fixtures" / "delta"
REG = b'Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Software\\Quill]\r\n"Mode"=dword:00000002\r\n"Name"="Quill"\r\n'
SETS = {
	"appearance.scheme": "ember",
	"wallpapers.default": "Lake",
	"wallpapers.fit": "fit",
	"desktop.remove_links": ["Command Prompt"],
	"typography.smoothing": "cleartype",
	"registry.files": ["reg/q.reg"],
	"boot.media_title": "ReactOS (Sunset) Boot Media",
}
TABLES = {
	"shortcuts": [
		{"name": "Quill", "target": "C:\\Quill\\QUILL32.EXE"},
		{"name": "Quill help", "target": "C:\\Quill\\QUILL32.EXE", "arguments": "/help", "place": "programs", "folder": "Quill"},
	],
	"files": [{"source": "files/Quill/QUILL32.EXE", "destination": "C:\\Quill\\QUILL32.EXE", "component": "quill"}],
	"startup": [{"name": "Quill", "command": "C:\\Quill\\QUILL32.EXE /quiet"}],
	"wallpapers.extra": [{"source": "wallpapers/lake.bmp", "name": "Lake"}],
}
FILES = {"files/Quill/QUILL32.EXE": b"MZ", "wallpapers/lake.bmp": bmp(), "reg/q.reg": REG}


@pytest.fixture(scope="module")
def base(tmp_path_factory):
	return Base(tmp_path_factory.mktemp("plan"))


@pytest.fixture(scope="module")
def full(base, tmp_path_factory):
	folder = base.remix(SETS, TABLES, FILES)
	result = remix_iso.build(folder, base.kit, base.stage(), install_cd=True, work=base.work)
	out = tmp_path_factory.mktemp("cab")
	files = disc_files(result.iso)
	(out / "remix.cab").write_bytes(files["i386/remix.cab"])
	subprocess.run(["cabextract", "-q", "-d", str(out), str(out / "remix.cab")], check=True)
	return result, files, out, folder


def test_remix_inf_lists_the_directories_and_files_golden(full):
	_, files, _, _ = full
	assert files["i386/remix.inf"].decode() == (
		'[Version]\r\nSignature = "$Windows NT$"\r\n\r\n[Directories]\r\n1 = "\\"\r\n5 = Web\\Wallpaper\r\n'
		"82 = Resources\\Themes\\Afterglow\r\n"
		"83 = Remix\\payload\\Quill\r\n84 = Remix\r\n\r\n[SourceFiles]\r\nLake.bmp=5\r\nLNK01.LNK=84\r\nLNK02.LNK=84\r\nQUILL32.EXE=83\r\n"
		"REMIX-CHANGES.txt=1\r\nREMIX-README.txt=1\r\nREMIX.CMD=84\r\nremix.nonce=84\r\nremix.theme=82\r\n"
	)


def test_the_cabinet_holds_what_the_listing_says(full):
	_, _, out, _ = full
	assert sorted(path.name for path in out.iterdir() if path.name != "remix.cab") == sorted(
		[
			"Lake.bmp",
			"LNK01.LNK",
			"LNK02.LNK",
			"QUILL32.EXE",
			"REMIX-CHANGES.txt",
			"REMIX-README.txt",
			"REMIX.CMD",
			"remix.nonce",
			"remix.theme",
		]
	)
	assert (out / "QUILL32.EXE").read_bytes() == b"MZ"


def test_remixreg_inf_has_one_line_per_family_golden(full):
	_, files, _, _ = full
	raw = files["i386/remixreg.inf"]
	assert raw[:2] == b"\xff\xfe" and b"\r\x00\n\x00" in raw and b"\n\x00" not in raw.replace(b"\r\x00\n\x00", b"")
	assert raw[2:].decode("utf-16-le") == (
		'[Version]\r\nSignature = "$Windows NT$"\r\n\r\n[AddReg]\r\n'
		'HKCU,"Control Panel\\Desktop","FontSmoothing",0x00000000,"2"\r\n'
		'HKCU,"Control Panel\\Desktop","FontSmoothingType",0x00010001,0x00000002\r\n'
		'HKCU,"Software\\Microsoft\\Windows\\CurrentVersion\\Run","Quill",0x00000000,"C:\\Quill\\QUILL32.EXE /quiet"\r\n'
		'HKCU,"Software\\Quill","Mode",0x00010001,0x00000002\r\n'
		'HKCU,"Software\\Quill","Name",0x00000000,"Quill"\r\n'
		'HKLM,"Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce","RemixSetup",0x00020000,"cmd /c %SystemRoot%\\Remix\\REMIX.CMD"\r\n'
	)


def test_the_defaults_write_nothing(base):
	folder = base.remix({"typography.smoothing": "standard", "desktop.hide_icons": False, "mouse.linear": False})
	result = remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	assert disc_files(result.iso)["i386/remixreg.inf"][2:].decode("utf-16-le").endswith("[AddReg]\r\n")


def test_hide_icons_for_all_users_writes_the_machine_hive_instead(base):
	folder = base.remix(
		{"desktop.hide_icons": True, "desktop.hide_icons_for": "all_users", "typography.smoothing": "standard", "mouse.linear": False}
	)
	result = remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	text = disc_files(result.iso)["i386/remixreg.inf"][2:].decode("utf-16-le")
	for panel in ("NewStartPanel", "ClassicStartMenu"):
		assert (
			f'HKLM,"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\HideDesktopIcons\\{panel}","{{645FF040-5081-101B-9F08-00AA002F954E}}",0x00010001,0x00000001'
			in text
		)
	assert 'HKCU,"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\HideDesktopIcons' not in text


def test_hide_icons_writes_the_per_item_values_in_both_start_styles_and_removes_the_stock_links(base):
	folder = base.remix(
		{"desktop.hide_icons": True, "desktop.remove_links": ["Command Prompt"], "typography.smoothing": "standard", "mouse.linear": False}
	)
	result = remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	text = disc_files(result.iso)["i386/remixreg.inf"][2:].decode("utf-16-le")
	for panel in ("NewStartPanel", "ClassicStartMenu"):
		for clsid in (
			"{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
			"{208D2C60-3AEA-1069-A2D7-08002B30309D}",
			"{645FF040-5081-101B-9F08-00AA002F954E}",
		):
			assert (
				f'HKCU,"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\HideDesktopIcons\\{panel}","{clsid}",0x00010001,0x00000001'
				in text
			)
	assert '"HideIcons"' not in text
	assert 'HKLM,"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\HideDesktopIcons' not in text
	document = json.loads(result.payload.read_text())
	ids = [action["id"] for action in document["install"]["first_logon"]["actions"]]
	assert ids == ["remove-link-01", "remove-link-02", "remove-link-03", "remove-link-04"]
	assert [action["what"] for action in document["install"]["first_logon"]["actions"]][1:] == [
		f"delete {name}.lnk from the desktops" for name in ("Afterglow Read Me", "Applications Manager", "Install ReactOS")
	]


def test_remix_theme_is_golden_and_the_answer_files_name_it(full):
	_, files, out, _ = full
	assert (out / "remix.theme").read_bytes() == (GOLDEN / "remix.theme.golden").read_bytes()
	assert files["reactos/Resources/Themes/Afterglow/remix.theme"] == (out / "remix.theme").read_bytes()
	for name in ("i386/unattend.inf", "reactos/unattend.inf"):
		assert 'CustomDefaultThemeFile = "%WINDIR%\\Resources\\Themes\\Afterglow\\remix.theme"' in files[name].decode()


def test_only_a_scheme_names_its_own_theme_and_adds_no_file(base):
	folder = base.remix({"appearance.scheme": "ember"})
	result = remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	files = disc_files(result.iso)
	assert 'CustomDefaultThemeFile = "%WINDIR%\\Resources\\Themes\\Afterglow\\ember.theme"' in files["i386/unattend.inf"].decode()
	assert "reactos/Resources/Themes/Afterglow/remix.theme" not in files
	assert b"remix.theme" not in files["i386/remix.inf"]
	document = json.loads(result.payload.read_text())
	assert document["install"]["theme"].endswith("ember.theme") and document["live"]["theme"].endswith("ember.theme")


def test_a_base_wallpaper_by_name_makes_a_theme_without_a_wallpaper_file(base):
	folder = base.remix({"wallpapers.default": "Ember", "wallpapers.fit": "tile"})
	result = remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	files = disc_files(result.iso)
	theme = files["reactos/Resources/Themes/Afterglow/remix.theme"].decode()
	assert "Wallpaper=%SystemRoot%\\Web\\Wallpaper\\Ember.bmp" in theme and "TileWallpaper=1" in theme and "WallpaperStyle=0" in theme


def test_remix_cmd_is_golden_with_the_nonce(full):
	result, _, out, _ = full
	golden = (GOLDEN / "REMIX.CMD.golden").read_bytes().replace(b"@NONCE@", result.nonce.encode())
	assert (out / "REMIX.CMD").read_bytes() == golden
	script = golden
	assert script.endswith(b"\r\n") and b"\n" not in script.replace(b"\r\n", b"") and script.isascii()
	assert max(len(line) for line in script.split(b"\r\n")) < 1000
	assert (out / "remix.nonce").read_text().strip() == result.nonce


def test_the_nonce_is_stable_for_one_folder_and_changes_when_a_file_changes(base, full):
	result, _, _, folder = full
	again = remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	assert again.nonce == result.nonce and re.fullmatch(r"[0-9a-f]{16}", result.nonce)
	changed = base.remix(SETS, TABLES, {**FILES, "files/Quill/QUILL32.EXE": b"MZ2"})
	assert remix_iso.build(changed, base.kit, base.stage(), work=base.work).nonce != result.nonce


def test_the_live_environment_gets_the_wallpaper_shortcut_and_loses_the_link(full):
	_, files, _, _ = full
	assert files["reactos/Web/Wallpaper/Lake.bmp"] == bmp()
	assert "Profiles/All Users/Desktop/Quill.lnk" in files
	assert "Profiles/All Users/Desktop/Command Prompt.lnk" not in files
	assert "Profiles/All Users/Desktop/Afterglow Read Me.lnk" in files
	assert "Quill help" not in "".join(files)  # a Start menu shortcut reaches only the installed system
	assert b"Boot Media" in files["freeldr.ini"] and b"ReactOS (Sunset) Boot Media" in files["freeldr.ini"]
	assert b'Setup="ReactOS (Afterglow) Setup (Text Mode)"' in files["freeldr.ini"]


def test_the_manifest_lists_installed_files_actions_and_live_files(full):
	result, _, _, _ = full
	document = json.loads(result.payload.read_text())
	how = {item["path"]: item["how"] for item in document["install"]["files"]}
	assert how["Quill/QUILL32.EXE"] == "first-logon" and how["ReactOS/Web/Wallpaper/Lake.bmp"] == "cabinet"
	assert [action["id"] for action in document["install"]["first_logon"]["actions"]] == [
		"file-01",
		"shortcut-01",
		"shortcut-02",
		"remove-link-01",
	]
	assert [item["path"] for item in document["live"]["files"]] == [
		"Profiles/All Users/Desktop/Quill.lnk",
		"reactos/Resources/Themes/Afterglow/remix.theme",
		"reactos/Web/Wallpaper/Lake.bmp",
	]
	assert {"hive": "machine", "root": "HKLM"}.items() <= document["install"]["registry"][-1].items()
	assert document["disc"]["removed"] == [{"path": "Profiles/All Users/Desktop/Command Prompt.lnk"}]


def test_the_cabinet_is_reproducible_with_the_time_zone_changed(tmp_path, monkeypatch):
	members = [cab.Member("a.txt", b"a", 1), cab.Member("B.txt", b"b", 1)]
	one = cab.build_cabinet(members, {1: ""}, 1796083200, tmp_path / "one")
	monkeypatch.setenv("TZ", "Asia/Tokyo")
	two = cab.build_cabinet(list(reversed(members)), {1: ""}, 1796083200, tmp_path / "two")
	assert one == two
	assert (
		one[1].decode()
		== '[Version]\r\nSignature = "$Windows NT$"\r\n\r\n[Directories]\r\n1 = "\\"\r\n\r\n[SourceFiles]\r\na.txt=1\r\nB.txt=1\r\n'
	)


def test_a_cabinet_refuses_the_same_name_twice_in_one_directory(tmp_path):
	with pytest.raises(EngineError) as refused:
		cab.build_cabinet([cab.Member("a.txt", b"a", 1), cab.Member("A.TXT", b"a", 1)], {1: ""}, 1796083200, tmp_path)
	assert refused.value.code == "key.unsupported" and "A.TXT" in refused.value.message


def test_a_cabinet_refuses_two_different_files_with_one_name(tmp_path):
	with pytest.raises(EngineError) as refused:
		cab.build_cabinet([cab.Member("a.txt", b"a", 1), cab.Member("a.txt", b"b", 2)], {1: "", 2: "X"}, 1796083200, tmp_path)
	assert "two different files" in refused.value.message


def test_two_files_of_one_name_in_different_folders_are_refused_by_the_build(base):
	tables = {
		"files": [
			{"source": "files/a/x.txt", "destination": "C:\\ReactOS\\a\\x.txt"},
			{"source": "files/b/x.txt", "destination": "C:\\ReactOS\\b\\x.txt"},
		]
	}
	folder = base.remix(tables=tables, files={"files/a/x.txt": b"1", "files/b/x.txt": b"2"})
	with pytest.raises(EngineError) as refused:
		remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	assert refused.value.code == "key.unsupported" and refused.value.subject == "x.txt"


def test_a_file_the_base_cabinet_already_installs_is_refused(base):
	tables = {"files": [{"source": "files/hello.txt", "destination": "C:\\ReactOS\\hello.txt"}]}
	folder = base.remix(tables=tables, files={"files/hello.txt": b"mine"})
	with pytest.raises(EngineError) as refused:
		remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	assert refused.value.code == "key.unsupported" and "reactos.cab already installs hello.txt" in refused.value.message


def test_a_wallpaper_named_like_a_base_wallpaper_is_refused(base):
	tables = {"wallpapers.extra": [{"source": "wallpapers/d.bmp", "name": "Dusk"}]}
	folder = base.remix(tables=tables, files={"wallpapers/d.bmp": bmp()})
	with pytest.raises(EngineError) as refused:
		remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	assert refused.value.code == "key.unsupported"


def test_a_file_name_too_long_for_a_folder_freeloader_searches_is_refused(tmp_path):
	from remix_engine import isowrite

	tree = tmp_path / "tree"
	(tree / "i386").mkdir(parents=True)
	(tree / "i386" / ("x" * 32)).write_bytes(b"1")
	with pytest.raises(EngineError) as refused:
		isowrite.check_tree_names(tree)
	assert refused.value.code == "key.unsupported" and refused.value.subject == "i386/" + "x" * 32


LOGON_REG = (
	b"Windows Registry Editor Version 5.00\r\n\r\n"
	b"[HKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Services\\DHCP]\r\n"
	b'"Start"=dword:00000004\r\n\r\n'
	b"[HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts]\r\n"
	b'"Source Sans Pro (TrueType)"=-\r\n'
	b'"Mode"="Quiet"\r\n'
)


def test_logon_files_reach_the_inf_the_first_logon_script_the_manifest_and_the_lock(base):
	sets = {"typography.smoothing": "standard", "desktop.hide_icons": False, "mouse.linear": False, "registry.logon_files": ["reg/l.reg"]}
	folder = base.remix(sets, files={"reg/l.reg": LOGON_REG})
	result = remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	inf = disc_files(result.iso)["i386/remixreg.inf"][2:].decode("utf-16-le")
	assert 'HKLM,"SYSTEM\\CurrentControlSet\\Services\\DHCP","Start",0x00010001,0x00000004' in inf
	document = json.loads(result.payload.read_text())
	actions = document["install"]["first_logon"]["actions"]
	assert [action["id"] for action in actions] == ["registry-01", "registry-02", "registry-03"]
	assert actions[0]["what"] == "set Start in HKLM\\SYSTEM\\CurrentControlSet\\Services\\DHCP"
	assert actions[1]["what"].startswith("delete Source Sans Pro (TrueType) from HKLM\\")
	assert any(row.get("name") == "Start" and row["key"].endswith("\\DHCP") for row in document["install"]["registry"])
	lock = json.loads((folder / "remix.lock.json").read_text())
	assert [row["source"] for row in lock["reg_files"]] == ["reg/l.reg"]


def test_startmenu_remove_links_deletes_each_name_from_the_start_menu_and_quick_launch(base, tmp_path):
	folder = base.remix({"startmenu.remove_links": ["ReactOS Applications Manager", "Wine Internet Explorer"]})
	result = remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	out = tmp_path / "cab"
	out.mkdir()
	(out / "remix.cab").write_bytes(disc_files(result.iso)["i386/remix.cab"])
	subprocess.run(["cabextract", "-q", "-d", str(out), str(out / "remix.cab")], check=True)
	script = (out / "REMIX.CMD").read_text()
	for name in ("ReactOS Applications Manager", "Wine Internet Explorer"):
		for where in (
			"%ALLUSERSPROFILE%\\Start Menu\\Programs",
			"%USERPROFILE%\\Start Menu\\Programs",
			"%ALLUSERSPROFILE%\\..\\Default User\\Start Menu\\Programs",
			"%APPDATA%\\Microsoft\\Internet Explorer\\Quick Launch",
			"%ALLUSERSPROFILE%\\..\\Default User\\Application Data\\Microsoft\\Internet Explorer\\Quick Launch",
		):
			assert f'if exist "{where}\\{name}.lnk" del /f /q "{where}\\{name}.lnk"' in script
	ids = [action["id"] for action in json.loads(result.payload.read_text())["install"]["first_logon"]["actions"]]
	assert ids == ["remove-menu-link-01", "remove-menu-link-02"]


def test_the_first_logon_script_runs_reg_for_each_logon_operation(base, tmp_path):
	sets = {"registry.logon_files": ["reg/l.reg"]}
	folder = base.remix(sets, files={"reg/l.reg": LOGON_REG})
	result = remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	out = tmp_path / "cab"
	out.mkdir()
	(out / "remix.cab").write_bytes(disc_files(result.iso)["i386/remix.cab"])
	subprocess.run(["cabextract", "-q", "-d", str(out), str(out / "remix.cab")], check=True)
	script = (out / "REMIX.CMD").read_text()
	assert 'reg add "HKLM\\SYSTEM\\CurrentControlSet\\Services\\DHCP" /v "Start" /t REG_DWORD /d 4 /f > nul' in script
	assert 'reg delete "HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts" /v "Source Sans Pro (TrueType)" /f > nul' in script
	assert 'reg add "HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts" /v "Mode" /t REG_SZ /d "Quiet" /f > nul' in script


HKCU_RUN_REG = (
	b"Windows Registry Editor Version 5.00\r\n\r\n"
	b"[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run]\r\n"
	b'"kbswitch.exe"=-\r\n'
	b'"AfterglowPorchlight"=-\r\n'
)


def test_a_logon_file_removes_hkcu_run_values_with_reg_delete_and_marks_them_for_the_check(base, tmp_path):
	sets = {"registry.logon_files": ["reg/run.reg"]}
	folder = base.remix(sets, files={"reg/run.reg": HKCU_RUN_REG})
	result = remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	out = tmp_path / "cab"
	out.mkdir()
	(out / "remix.cab").write_bytes(disc_files(result.iso)["i386/remix.cab"])
	subprocess.run(["cabextract", "-q", "-d", str(out), str(out / "remix.cab")], check=True)
	script = (out / "REMIX.CMD").read_text()
	run = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"
	assert f'reg delete "{run}" /v "kbswitch.exe" /f > nul' in script
	assert f'reg delete "{run}" /v "AfterglowPorchlight" /f > nul' in script
	rows = [row for row in json.loads(result.payload.read_text())["install"]["registry"] if row["source"] == "reg/run.reg"]
	assert [(row["name"], row["type"], row["at_logon"]) for row in rows] == [
		("kbswitch.exe", "DELETE", True),
		("AfterglowPorchlight", "DELETE", True),
	]


@pytest.mark.parametrize(
	("body", "words"),
	[
		(b'[HKEY_LOCAL_MACHINE\\SOFTWARE\\Q]\r\n"Blob"=hex:01,02\r\n', "Blob"),
		(b'[HKEY_LOCAL_MACHINE\\SOFTWARE\\Q]\r\n"Path"="%SystemRoot%"\r\n', "%"),
		(b'[HKEY_LOCAL_MACHINE\\SOFTWARE\\Q]\r\n"Say \\"hi\\""=dword:00000001\r\n', "name"),
	],
)
def test_a_logon_value_the_first_logon_cannot_write_is_refused(base, body, words):
	folder = base.remix(
		{"registry.logon_files": ["reg/l.reg"]}, files={"reg/l.reg": b"Windows Registry Editor Version 5.00\r\n\r\n" + body}
	)
	with pytest.raises(EngineError) as refused:
		remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	assert refused.value.code in {"key.unsupported", "key.invalid"} and words in refused.value.message


def test_the_test_boot_holds_the_run_key_programs_until_the_machine_is_down():
	lines = firstlogon.render("0" * 16, []).decode().split("\r\n")
	off = lines.index('if "%REMIX_TESTBOOT%"=="1" shutdown -s -t 20')
	assert lines[off + 1] == 'if "%REMIX_TESTBOOT%"=="1" timeout /t 120 /nobreak > nul'
	assert lines[off + 2] == "exit"
