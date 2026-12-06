# Tests for the INF filters: lines come out exactly once and nothing else changes, `[Directories]` lines go only for folders that lost
# their last file, and the audit's name match stops at a file name's edge.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import shutil
import subprocess

import pytest

import fakedisc
from remix_engine.errors import EngineError
from remix_engine.inf import InfFile
from remix_engine.trim import filter as flt

REACTOS = (
	b'[Version]\r\nSignature = "$Windows NT$"\r\n\r\n[Directories]\r\n1 = "\\"\r\n2 = system32\r\n18 = Resources\\Themes\\Lautus\r\n'
	b"62 = Resources\\Themes\\Modern\r\n90 = Empty\r\n\r\n[SourceFiles]\r\nsol.exe=2\r\nnotepad.exe=2\r\nlautus.msstyles=18\r\n"
	b"modern.msstyles=62\r\nnotepad.exe=1\r\n"
)
REGISTRY = (
	'\ufeff[Version]\r\nSignature = "$Windows NT$"\r\n\r\n[AddReg]\r\nHKCR,"rtffile\\shell\\open\\command","",0x00020000,"wordpad.exe"\r\n'
	'HKCU,"Geo","Nation",0x00000000,"Georgia"\r\nHKCU,"Geo","Nation",0x00000000,"Georgia"\r\nHKLM,"K","V",0x00000000,"kept"'
)


def registry_bytes() -> bytes:
	return b"\xff\xfe" + REGISTRY.removeprefix("\ufeff").encode("utf-16-le")


def test_a_source_line_comes_out_once_and_every_other_byte_stays():
	inf = InfFile(REACTOS)
	touched = flt.remove_source_files(inf, {("sol.exe", 2)})
	assert touched == [2]
	assert inf.to_bytes() == REACTOS.replace(b"sol.exe=2\r\n", b"")


def test_a_name_listed_under_two_folders_goes_from_one_only():
	inf = InfFile(REACTOS)
	flt.remove_source_files(inf, {("notepad.exe", 1)})
	assert inf.to_bytes().count(b"notepad.exe=2") == 1 and b"notepad.exe=1" not in inf.to_bytes()


@pytest.mark.parametrize("entry", [("nothing.exe", 2), ("sol.exe", 1)])
def test_a_source_line_that_is_not_there_is_trim_unknown(entry):
	with pytest.raises(EngineError) as refused:
		flt.remove_source_files(InfFile(REACTOS), {entry})
	assert refused.value.code == "trim.unknown" and f"{entry[0]}={entry[1]}" in refused.value.message


def test_a_source_line_listed_twice_is_refused_as_ambiguous():
	with pytest.raises(EngineError) as refused:
		flt.remove_source_files(InfFile(REACTOS + b"sol.exe=2\r\n"), {("sol.exe", 2)})
	assert "more than once" in refused.value.message


def test_a_directory_goes_only_when_its_last_file_does_and_an_empty_one_stays():
	inf = InfFile(REACTOS)
	touched = flt.remove_source_files(inf, {("sol.exe", 2), ("lautus.msstyles", 18)})
	dropped = flt.prune_directories(inf, touched)
	assert dropped == [18]
	text = inf.to_bytes()
	assert b"18 = " not in text and b"2 = system32" in text and b"90 = Empty" in text and b"62 = " in text


def test_a_directory_that_was_empty_in_the_base_is_never_dropped():
	inf = InfFile(REACTOS)
	touched = flt.remove_source_files(inf, {("notepad.exe", 2), ("lautus.msstyles", 18)})
	assert flt.prune_directories(inf, touched) == [18]
	assert b"90 = Empty" in inf.to_bytes() and b"2 = system32" in inf.to_bytes()


def test_exact_lines_leave_every_other_byte_of_a_utf16_file_alone():
	data = registry_bytes()
	inf = InfFile(data)
	line = 'HKCR,"rtffile\\shell\\open\\command","",0x00020000,"wordpad.exe"'
	flt.remove_exact(inf, [line], "i386/registry.inf")
	assert inf.to_bytes() == data.replace((line + "\r\n").encode("utf-16-le"), b"")
	assert inf.to_bytes().startswith(b"\xff\xfe")


def test_an_exact_line_must_be_there_exactly_once():
	inf = InfFile(registry_bytes())
	with pytest.raises(EngineError) as missing:
		flt.remove_exact(inf, ["HKLM,nothing"], "i386/registry.inf")
	assert missing.value.code == "trim.unknown" and "is not in" in missing.value.message
	with pytest.raises(EngineError) as twice:
		flt.remove_exact(inf, ['HKCU,"Geo","Nation",0x00000000,"Georgia"'], "i386/registry.inf")
	assert "more than once" in twice.value.message


def test_a_section_scopes_the_line():
	inf = InfFile(b"[A]\r\nx\r\n[B]\r\nx\r\ny\r\n")
	flt.remove_exact(inf, ["x"], "f.inf", "B")
	assert inf.to_bytes() == b"[A]\r\nx\r\n[B]\r\ny\r\n"
	with pytest.raises(EngineError):
		flt.remove_exact(inf, ["y"], "f.inf", "A")


def test_a_shortcut_folder_for_an_empty_section_is_found():
	inf = InfFile(
		b"[ShortcutFolders]\r\nGamesShortcuts=2, %GAMES%\r\nProgramShortcuts=2,\r\n\r\n[GamesShortcuts]\r\n; none\r\n\r\n"
		b"[ProgramShortcuts]\r\nx.exe, A, B, 0\r\n"
	)
	assert flt.empty_folder_lines({"a.inf": inf}) == [("a.inf", "GamesShortcuts=2, %GAMES%")]


def test_a_shortcut_folder_line_is_not_empty_when_another_inf_fills_its_section():
	folders = InfFile(b"[ShortcutFolders]\r\nGamesShortcuts=2, %GAMES%\r\n")
	filled = InfFile(b"[GamesShortcuts]\r\nsol.exe, A, B, 0\r\n")
	assert flt.empty_folder_lines({"rosapps.inf": folders, "shortcuts.inf": filled}) == []
	assert flt.empty_folder_lines({"rosapps.inf": folders}) == [("rosapps.inf", "GamesShortcuts=2, %GAMES%")]


@pytest.mark.parametrize(
	("text", "found"),
	[
		('HKLM,"K","Font",0,"georgia.ttf"', True),
		("HKLM,K,Font,0,GEORGIA.TTF,", True),
		("%SystemRoot%\\Fonts\\georgia.ttf, x", True),
		('HKCU,"Geo","Nation",0,"Georgia"', False),
		("georgia.ttfx", False),
		("xgeorgia.ttf", False),
		("georgiab.ttf", False),
	],
)
def test_the_audit_matches_a_file_name_with_its_extension_and_stops_at_its_edge(text, found):
	assert bool(flt.name_pattern("georgia.ttf").search(text)) is found


@pytest.mark.skipif(not fakedisc.tools_present() or shutil.which("cabextract") is None, reason="needs gcab and cabextract")
def test_a_cabinet_file_is_read_and_checked_against_the_kit(tmp_path):
	cabinet = tmp_path / "reactos.cab"
	fakedisc.make_cabinet(cabinet, tmp_path / "w", {"shortcuts.inf": b"[Version]\r\n", "other.txt": b"x"})
	row = {"size": 11, "sha256": hashlib.sha256(b"[Version]\r\n").hexdigest()}
	assert flt.read_cabinet_file(cabinet, "shortcuts.inf", row) == b"[Version]\r\n"
	with pytest.raises(EngineError) as refused:
		flt.read_cabinet_file(cabinet, "shortcuts.inf", {**row, "sha256": "0" * 64})
	assert refused.value.code == "guard.mismatch"
	with pytest.raises(EngineError) as missing:
		flt.read_cabinet_file(cabinet, "nothing.inf", row)
	assert missing.value.code in ("trim.unknown", "guard.mismatch")
	assert subprocess  # the reader is a child process
