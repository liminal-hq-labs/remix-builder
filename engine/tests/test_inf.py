# Tests for INF reading and editing: byte-for-byte round trips in ANSI and UTF-16LE, and insertion that stays inside its section.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import pytest

from fakedisc import FIXTURE
from remix_engine.inf import BOM, InfError, InfFile

TXTSETUP = (
	b'[Version]\r\nSignature = "$Windows NT$"\r\n\r\n[Cabinets]\r\nCabinet = reactos.cab\r\n\r\n'
	b"[HiveInfs.Install]\r\nAddReg = caroots.inf,AddReg\r\nAddReg = registry.inf,AddReg\r\n\r\n"
	b'[HiveInfs.Upgrade]\r\nDelReg = registry.inf,DelReg\r\nAddReg = registry.inf,AddReg\r\n\r\n[Strings]\r\ncdname = "Caf\xe9"\r\n'
)


def utf16(text: str) -> bytes:
	return BOM + text.encode("utf-16-le")


def test_an_ansi_file_round_trips_byte_for_byte_including_high_bytes_and_mixed_line_ends():
	for data in (TXTSETUP, b"[A]\nx=1\r\ny=2\rz=\xff", b"", b"no sections\n", b"[A]\r\nlast line has no end"):
		assert InfFile(data).to_bytes() == data


def test_a_utf16_file_round_trips_byte_for_byte():
	data = utf16('[Version]\r\nSignature = "$Windows NT$"\r\n\r\n[AddReg]\r\nHKCU,"Software\\Café","x",0x10001,1\r\n')
	inf = InfFile(data)
	assert inf.utf16 and inf.to_bytes() == data
	assert (FIXTURE / "i386/registry.inf").read_bytes().startswith(BOM)
	fixture = (FIXTURE / "i386/registry.inf").read_bytes()
	assert InfFile(fixture).to_bytes() == fixture and "AddReg" in InfFile(fixture).sections()


def test_insert_after_a_line_keeps_everything_else_and_uses_the_files_line_end():
	inf = InfFile(TXTSETUP)
	inf.insert_after("Cabinets", "Cabinet = reactos.cab", "Cabinet = remix.cab")
	assert inf.section_lines("Cabinets") == ["Cabinet = reactos.cab", "Cabinet = remix.cab", ""]
	assert inf.to_bytes() == TXTSETUP.replace(b"Cabinet = reactos.cab\r\n", b"Cabinet = reactos.cab\r\nCabinet = remix.cab\r\n")


def test_insert_at_a_sections_end_when_the_same_line_sits_in_another_section_too():
	inf = InfFile(TXTSETUP)
	inf.insert_at_end("HiveInfs.Install", "AddReg = remixreg.inf,AddReg")
	install = inf.section_lines("HiveInfs.Install")
	assert install == ["AddReg = caroots.inf,AddReg", "AddReg = registry.inf,AddReg", "AddReg = remixreg.inf,AddReg", ""]
	assert inf.section_lines("HiveInfs.Upgrade") == ["DelReg = registry.inf,DelReg", "AddReg = registry.inf,AddReg", ""]
	# `AddReg = registry.inf,AddReg` is in both sections; an insert after it lands only in the section asked for.
	inf = InfFile(TXTSETUP)
	inf.insert_after("HiveInfs.Upgrade", "AddReg = registry.inf,AddReg", "AddReg = remixreg.inf,AddReg")
	assert inf.section_lines("HiveInfs.Upgrade")[-2] == "AddReg = remixreg.inf,AddReg"
	assert inf.section_lines("HiveInfs.Install")[-2] == "AddReg = registry.inf,AddReg"


def test_a_utf16_file_keeps_its_encoding_and_line_ends_after_an_edit():
	data = utf16("[HiveInfs.Install]\r\nAddReg = a.inf,AddReg\r\n[X]\r\n")
	inf = InfFile(data)
	inf.insert_at_end("HiveInfs.Install", "AddReg = b.inf,AddReg")
	assert inf.to_bytes() == utf16("[HiveInfs.Install]\r\nAddReg = a.inf,AddReg\r\nAddReg = b.inf,AddReg\r\n[X]\r\n")


def test_insert_into_the_last_section_of_a_file_with_no_final_line_end():
	inf = InfFile(b"[A]\nx=1")
	inf.insert_at_end("A", "y=2")
	assert inf.to_bytes() == b"[A]\nx=1\ny=2\n"


def test_names_are_compared_without_case_and_missing_ones_are_errors():
	inf = InfFile(TXTSETUP)
	assert inf.section_lines("cabinets")[0] == "Cabinet = reactos.cab"
	inf.insert_after("CABINETS", "cabinet = REACTOS.CAB", "Cabinet = x.cab")
	with pytest.raises(InfError, match="no section"):
		inf.section_span("Nope")
	with pytest.raises(InfError, match="no line"):
		inf.find_line("Cabinets", "Cabinet = other.cab")
