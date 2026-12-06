# The guarded edits to the disc's own text files: `txtsetup.sif` (the second cabinet and the hive INF), both `unattend.inf` files (the
# theme), `freeldr.ini` (the boot menu's names), the test install CD's answers, and `check_no_answers`. Every edit reads the file through
# `read_guarded`, which checks its SHA-256 against the kit's, and leaves every byte it does not mean to change as it was (`inf.py`).
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import os
from pathlib import Path

from ..errors import EngineError
from ..inf import InfError, InfFile

TXTSETUP = "i386/txtsetup.sif"
UNATTEND = "i386/unattend.inf"
LIVE_UNATTEND = "reactos/unattend.inf"
FREELDR = "freeldr.ini"
CABINET_LINE = "Cabinet = remix.cab"
AFTER_LINE = "Cabinet = reactos.cab"
HIVE_LINE = "AddReg = remixreg.inf,AddReg"
THEME_KEY = "CustomDefaultThemeFile"
THEME_FOLDER = "%WINDIR%\\Resources\\Themes\\Afterglow\\"
NO_DEBUG = '"/NODEBUG"'
PUBLISHED_FORBIDDEN = ("guirunonce", "env", "setupparams")  # sections that make Setup run something unattended


def read_guarded(tree: Path, path: str, expected: str) -> bytes:
	"""The file's bytes, after checking that its SHA-256 is the one the kit lists for the disc's copy (`guard.mismatch` otherwise)."""
	data = (tree / path).read_bytes()
	if hashlib.sha256(data).hexdigest() != expected:
		raise EngineError("guard.mismatch", f"{path} is not the file the base kit lists, so the edit to it would not be safe", subject=path)
	return data


def replace_file(tree: Path, path: str, data: bytes) -> None:
	"""Write `data` as the file, as a new file: the extracted tree may hold hard links, and a write in place would change both names."""
	target = tree / path
	target.parent.mkdir(parents=True, exist_ok=True)
	if os.path.lexists(target):
		target.unlink()
	target.write_bytes(data)


def _section(inf: InfFile, name: str, path: str) -> tuple[int, int]:
	try:
		return inf.section_span(name)
	except InfError:
		raise EngineError("guard.mismatch", f"{path} has no [{name}] section", subject=path) from None


def _key_of(line: str) -> str:
	text = line.strip()
	return "" if text.startswith((";", "#")) else text.partition("=")[0].strip().lower()


def set_line(inf: InfFile, section: str, key: str, text: str, path: str, add: bool = True) -> None:
	"""Replace the first line of `section` whose key is `key` by `text`, keeping its line end; or, with `add`, put `text` at the end of
	the section when there is no such line."""
	start, end = _section(inf, section, path)
	for index in range(start + 1, end):
		if _key_of(inf.lines[index][0]) == key.lower():
			inf.lines[index][0] = text
			return
	if not add:
		raise EngineError("guard.mismatch", f"{path} has no {key} line in [{section}]", subject=path)
	inf.insert_at_end(section, text)


def add_section(inf: InfFile, header: str, lines: list[str]) -> None:
	"""Append a section at the end of the file."""
	if inf.lines and not inf.lines[-1][1]:
		inf.lines[-1][1] = inf.eol
	inf.lines.append(["", inf.eol])
	inf.lines.append([f"[{header}]", inf.eol])
	inf.lines += [[line, inf.eol] for line in lines]


def add_remix_cabinet(txtsetup: bytes) -> bytes:
	"""`Cabinet = remix.cab` after `Cabinet = reactos.cab` in `[Cabinets]`, and `AddReg = remixreg.inf,AddReg` at the end of
	`[HiveInfs.Install]` (not `[HiveInfs.Upgrade]`, which also lists `registry.inf`)."""
	inf = InfFile(txtsetup)
	try:
		inf.insert_after("Cabinets", AFTER_LINE, CABINET_LINE)
		inf.insert_at_end("HiveInfs.Install", HIVE_LINE)
	except InfError as error:
		raise EngineError("guard.mismatch", f"{TXTSETUP}: {error}", subject=TXTSETUP) from None
	return inf.to_bytes()


def theme_path(theme_file: str) -> str:
	"""The theme's path as the answer files spell it: `%WINDIR%\\Resources\\Themes\\Afterglow\\NAME`."""
	return THEME_FOLDER + theme_file


def set_theme(unattend: bytes, theme: str, path: str) -> bytes:
	"""`[Shell] CustomDefaultThemeFile` set to `theme` (a `theme_path`), in an `unattend.inf` of the disc."""
	inf = InfFile(unattend)
	set_line(inf, "Shell", THEME_KEY, f'{THEME_KEY} = "{theme}"', path)
	return inf.to_bytes()


def rename_boot(freeldr: bytes, title: str | None, setup: str | None, live: str | None) -> bytes:
	"""The disc's boot menu names: `[Display] TitleText` and the `Setup` and `LiveImg` lines of `[Operating Systems]`. A name that is
	`None` is left as it is."""
	inf = InfFile(freeldr)
	if title is not None:
		set_line(inf, "Display", "TitleText", f"TitleText={title}", FREELDR, add=False)
	if setup is not None:
		set_line(inf, "Operating Systems", "Setup", f'Setup="{setup}"', FREELDR, add=False)
	if live is not None:
		set_line(inf, "Operating Systems", "LiveImg", f'LiveImg="{live}"', FREELDR, add=False)
	return inf.to_bytes()


def _values(inf: InfFile, section: str, key: str, path: str) -> list[str]:
	return [line.partition("=")[2].strip().strip('"').lower() for line in inf.section_lines(section) if _key_of(line) == key.lower()]


def check_no_answers(tree: Path) -> None:
	"""Refuse a tree that would put the unattended answers on a disc people receive: both `unattend.inf` files must keep
	`UnattendSetupEnabled = no` and carry no `[GuiRunOnce]`, `[Env]` or `[SetupParams]` section, and Setup must not be the default entry."""
	for path in (UNATTEND, LIVE_UNATTEND):
		if not (tree / path).is_file():
			continue
		inf = InfFile((tree / path).read_bytes())
		try:
			enabled = _values(inf, "Unattend", "UnattendSetupEnabled", path)
		except InfError:
			raise EngineError("guard.mismatch", f"{path} has no [Unattend] section", subject=path) from None
		if enabled != ["no"]:
			raise EngineError(
				"guard.mismatch",
				f"{path} does not set UnattendSetupEnabled = no: the unattended answers format disk 0 and are never on a published disc",
				subject=path,
			)
		for header in inf.sections():
			if header.lower() in PUBLISHED_FORBIDDEN:
				raise EngineError("guard.mismatch", f"{path} has a [{header}] section, which runs commands unattended", subject=path)
	freeldr = tree / FREELDR
	if freeldr.is_file() and any(
		line.strip().lower().replace(" ", "") == "defaultos=setup" for line in freeldr.read_bytes().decode("latin-1").splitlines()
	):
		raise EngineError(
			"guard.mismatch", f"{FREELDR} makes Setup the default entry: that is the install CD, not the published disc", subject=FREELDR
		)


def install_answers(unattend: bytes, install: dict) -> bytes:
	"""The test install CD's `unattend.inf`: unattended setup on, the disk partitioned and formatted, the boot loader on the system
	partition, the `[install]` keys that are set, and `[Env] REMIX_TESTBOOT = 1` so the first-logon script knows it is a test."""
	inf = InfFile(unattend)
	path = UNATTEND
	for key, text in (
		("UnattendSetupEnabled", "UnattendSetupEnabled = yes"),
		("BootLoaderLocation", "BootLoaderLocation=2"),
		("FormatPartition", "FormatPartition=1"),
		("AutoPartition", "AutoPartition = 1"),
		("FsType", "FsType = 0"),
	):
		set_line(inf, "Unattend", key, text, path)
	for key, field, template in (
		("ComputerName", "computer_name", 'ComputerName="{}"'),
		("FullName", "owner_name", 'FullName="{}"'),
		("LocaleID", "locale", "LocaleID = {}"),
		("TimeZoneIndex", "time_zone", "TimeZoneIndex={}"),
	):
		if install.get(field):
			set_line(inf, "Unattend", key, template.format(install[field]), path)
	add_section(inf, "Env", ["REMIX_TESTBOOT = 1"])
	return inf.to_bytes()


def install_freeldr(freeldr: bytes) -> bytes:
	"""Setup the default entry of the test install CD."""
	inf = InfFile(freeldr)
	start, end = _section(inf, "FREELOADER", FREELDR)
	for index in range(start + 1, end):
		if _key_of(inf.lines[index][0]) == "defaultos":
			inf.lines[index][0] = "DefaultOS=Setup"
			return inf.to_bytes()
	raise EngineError("guard.mismatch", f"{FREELDR} has no DefaultOS line", subject=FREELDR)


def install_txtsetup(txtsetup: bytes) -> bytes:
	"""Setup started without the kernel debugger on the test install CD: its serial port hangs an unattended run."""
	inf = InfFile(txtsetup)
	set_line(inf, "SetupData", "SetupDebugOptions", f"SetupDebugOptions = {NO_DEBUG}", TXTSETUP)
	return inf.to_bytes()
