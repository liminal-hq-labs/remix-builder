# `REMIX.CMD`: the script the `RunOnce` value starts at the first logon, for the few things a text-mode Setup cabinet cannot do (they need
# a user profile or a folder outside the Windows folder): copy each shortcut made at build time into `All Users`, delete the stock links
# the remix removes, and copy the remix's files to their folders. It writes `remix.log` and `remix.done` (INTERFACES.md's format) with the
# build's nonce. On the test install CD (`REMIX_TESTBOOT=1`) it also echoes each line to `COM1`, removes the test marker from the
# environment key so a `v86` image does not keep it, and shuts the machine down, holding the explorer so the `Run` programs wait for the
# next boot.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# ASCII, CRLF, no line over 1,000 characters, every path quoted. A status line is `remix: status ACTION NONCE RC` where `RC` is 0, or 1
# for any command that set an error level (the form `rl`'s `AGSETUP.CMD` proved on ReactOS, `if errorlevel 1`).
import hashlib
import re
from dataclasses import dataclass

from ..errors import EngineError

PREFIX = "remix"
SCRIPT = "REMIX.CMD"
NONCE_FILE = "remix.nonce"
FOLDER = "Remix"  # under the Windows folder, so `%SystemRoot%\Remix`
ENVIRONMENT_KEY = "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment"
SAFE = re.compile(r"[\x20-\x7e]+")
MAX_LINE = 1000
HOLD_SECONDS = 120  # how long the test boot holds the explorer in `RunOnce` while the machine shuts down (the shutdown ends it sooner)


def nonce(lock_sha256: str, kit_sha256: str) -> str:
	"""Sixteen hex digits from the lock's SHA-256 and the kit's, so two builds of one remix folder give the same disc and a changed file
	changes it."""
	return hashlib.sha256(f"{lock_sha256}\n{kit_sha256}\n".encode()).hexdigest()[:16]


@dataclass(frozen=True)
class Action:
	"""One thing the script does: its id (`shortcut-01`), what it does in words and the command lines that do it."""

	id: str
	what: str
	lines: tuple[str, ...]


def check_text(text: str, what: str) -> str:
	"""`text` if the script can carry it inside a quoted path: printable ASCII with no `%`."""
	if not SAFE.fullmatch(text) or "%" in text or '"' in text:
		raise EngineError(
			"key.unsupported",
			f"{what} {text!r} holds a character the first-logon script cannot carry (use plain printable ASCII, no %)",
			subject=text,
		)
	return text


def _report(text: str) -> list[str]:
	return [f'echo {text} >> "%LOG%"', f'if "%REMIX_TESTBOOT%"=="1" echo {text} >> COM1']


def render(token: str, actions: list[Action]) -> bytes:
	"""The bytes of `REMIX.CMD` for `actions`. On the test install CD the script ends by shutting the machine down and then holding the
	`RunOnce` (the explorer starts the `Run` programs, the host link among them, only when it returns) until the shutdown takes the session:
	a `Run` program that opens COM1 during the shutdown makes the guest take minutes to power off (360 s against 46 s with the
	host link)."""
	lines = [
		"@echo off",
		"rem First-logon script of a remix made with Remix Builder. The RunOnce value in remixreg.inf starts it.",
		f"set RX=%SystemRoot%\\{FOLDER}",
		"set LOG=%RX%\\remix.log",
		'if exist "%RX%\\remix.done" exit',
		"set FAILED=",
		*_report(f"{PREFIX}: start {token}"),
	]
	for action in actions:
		lines.append(f"rem {action.id}")
		lines.append("set RC=0")
		lines += action.lines
		lines.append("if errorlevel 1 set RC=1")
		lines.append('if not "%RC%"=="0" set FAILED=1')
		lines += _report(f"{PREFIX}: status {action.id} {token} %RC%")
	lines += [
		f'if not defined FAILED echo {PREFIX}: done {token} >> "%LOG%"',
		f'if not defined FAILED echo {token} > "%RX%\\remix.done"',
		f'if not defined FAILED if "%REMIX_TESTBOOT%"=="1" echo {PREFIX}: done {token} >> COM1',
	]
	lines += [
		f'if "%REMIX_TESTBOOT%"=="1" reg delete "{ENVIRONMENT_KEY}" /v REMIX_TESTBOOT /f',
		'if "%REMIX_TESTBOOT%"=="1" shutdown -s -t 20',
		f'if "%REMIX_TESTBOOT%"=="1" timeout /t {HOLD_SECONDS} /nobreak > nul',
		"exit",
	]
	for line in lines:
		if len(line) > MAX_LINE:
			raise EngineError("key.unsupported", f"a line of the first-logon script is {len(line)} characters, over {MAX_LINE}")
	return ("\r\n".join(lines) + "\r\n").encode("ascii")


def mkdir_chain(path: str) -> list[str]:
	"""`if not exist` and `mkdir` lines for each folder in a path such as `C:\\Quill\\Sub`, outermost first, every path quoted."""
	parts = path.split("\\")
	lines = []
	for count in range(2, len(parts) + 1):
		folder = "\\".join(parts[:count])
		lines.append(f'if not exist "{folder}" mkdir "{folder}"')
	return lines
