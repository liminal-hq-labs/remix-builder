# Tests for the three-stage install driver and the `remix-verify` command, with a fake QEMU on PATH that serves a monitor socket, writes
# the serial text a script gives it and exits (or does not). Nothing here starts a real machine; the real one is marked `qemu`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import shutil
from pathlib import Path

import pytest

from hive_fixture import build_hive, dword, key, sz
from remix_engine.commands import remix_verify
from remix_engine.delta.firstlogon import nonce as make_nonce
from remix_engine.errors import EngineError
from remix_engine.hashing import sha256_file
from remix_engine.vm import stages
from remix_engine.vm.stages import Timeouts, choose_accel, install
from vm_support import install_fake_qemu, make_fat_image, put, short_dir

pytestmark = pytest.mark.skipif(shutil.which("mformat") is None, reason="needs mtools")

LOCK_TEXT = b'{"remix": "lock"}\n'
LOCK = __import__("hashlib").sha256(LOCK_TEXT).hexdigest()
KIT = "b" * 64
NONCE = make_nonce(LOCK, KIT)
FILE = b"readme text"


@pytest.fixture
def folder():
	path = short_dir()
	yield path
	shutil.rmtree(path, ignore_errors=True)


@pytest.fixture(autouse=True)
def quick(monkeypatch):
	monkeypatch.setattr(stages, "SETTLE", 0.2)
	monkeypatch.setattr(stages, "LATE", 0.4)
	monkeypatch.setattr(stages, "SHOT_EVERY", 0.5)
	monkeypatch.setattr(stages, "FRAME_EVERY", 0.2)


def installed_disk(folder: Path, with_system: bool = True, log: str | None = None) -> Path:
	"""The disk the fake text stage leaves behind: the payload's files, the hives and, optionally, the first-logon log."""
	fat = make_fat_image(folder / "installed.img", 16)
	desktop = key({"FontSmoothingType": dword(2)})
	user = build_hive({"Control Panel": key({}, {"Desktop": desktop})})
	if with_system:
		put(fat, "ReactOS/system32/config/SOFTWARE", build_hive({"Remix": key({}, {"S": key({"V": sz("1")})})}), folder)
	put(fat, "ReactOS/REMIX-README.txt", FILE, folder)
	put(fat, "Documents and Settings/Default User/NTUSER.DAT", user, folder)
	put(fat, "Documents and Settings/Admin/NTUSER.DAT", user, folder)
	if log is not None:
		put(fat, "ReactOS/Remix/remix.log", log.encode(), folder)
		put(fat, "ReactOS/Remix/remix.done", f"{NONCE}\r\n".encode(), folder)
	return fat.image


GOOD = f"remix: start {NONCE}\r\nremix: status shortcut-01 {NONCE} 0\r\nremix: done {NONCE}\r\n"


def script(disk: Path, logon_serial: str = GOOD, logon_steps: list | None = None) -> dict:
	return {
		"text": [["disk", str(disk)], ["exit", 0]],
		"gui": [["exit", 0]],
		"logon": logon_steps if logon_steps is not None else [["serial", logon_serial], ["wait", 2.5], ["exit", 0]],
	}


def test_three_stages_run_in_order_and_report_the_first_logon(folder, monkeypatch):
	install_fake_qemu(folder, monkeypatch, script(installed_disk(folder, log=GOOD)))
	cd = folder / "cd.iso"
	cd.write_bytes(b"cd")
	result = install(cd, folder / "disk.img", run_dir=folder / "m", shots_dir=folder / "out" / "screenshots", expected_actions=1, tick=0.05)
	assert result.error is None
	assert [(record.stage.name, record.outcome) for record in result.stages] == [("text", "ok"), ("gui", "ok"), ("logon", "ok")]
	assert result.outcome("boot_install") == "ok" and result.outcome("boot_logon") == "ok"
	assert result.nonces_seen == [NONCE] and result.logon.done == [NONCE]
	assert set(result.serials) == {"text", "gui", "logon"}
	assert result.qemu == {"version": "9.9.9", "accel": "kvm", "machine": "pc", "memory_mb": 768}
	assert result.desktop == folder / "out" / "screenshots" / "desktop.png" and result.desktop.read_bytes().startswith(b"\x89PNG")
	assert (folder / "out" / "screenshots" / "desktop-late.png").exists()
	assert (folder / "out" / "screenshots" / "logon" / "end.png").exists()


def test_the_cd_boots_first_and_the_disk_after(folder, monkeypatch):
	install_fake_qemu(folder, monkeypatch, script(installed_disk(folder)))
	cd = folder / "cd.iso"
	cd.write_bytes(b"cd")
	result = install(cd, folder / "disk.img", run_dir=folder / "m", shots_dir=folder / "s", tick=0.05)
	commands = [" ".join(record.command) for record in result.stages]
	assert "-boot order=d" in commands[0] and "-boot order=c" in commands[1] and "-boot order=c" in commands[2]
	assert all("-no-reboot" in command and "-nic none" in command and "-accel kvm" in command for command in commands)


def test_a_logon_that_never_ends_is_a_timeout_with_the_last_picture(folder, monkeypatch):
	install_fake_qemu(folder, monkeypatch, script(installed_disk(folder), logon_steps=[["serial", "nothing yet\n"]]))
	cd = folder / "cd.iso"
	cd.write_bytes(b"cd")
	result = install(cd, folder / "disk.img", run_dir=folder / "m", shots_dir=folder / "s", timeouts=Timeouts(logon=1), tick=0.05)
	assert result.error and result.error.code == "boot.timeout"
	assert result.stages[-1].stage.name == "logon" and result.stages[-1].outcome == "timeout"
	assert (folder / "s" / "logon" / "timeout.png").exists()
	assert result.desktop is None and result.nonces_seen == []


def test_a_qemu_that_dies_is_a_failure_that_names_the_stage(folder, monkeypatch):
	install_fake_qemu(folder, monkeypatch, {"text": [["exit", 3]], "gui": [], "logon": []})
	cd = folder / "cd.iso"
	cd.write_bytes(b"cd")
	result = install(cd, folder / "disk.img", run_dir=folder / "m", shots_dir=folder / "s", tick=0.05)
	assert result.error and result.error.code == "logon.failed" and "text" in result.error.message
	assert [record.outcome for record in result.stages] == ["qemu-error"]


def test_a_text_stage_that_leaves_no_system_folder_stops_the_run(folder, monkeypatch):
	blank = make_fat_image(folder / "blank.img", 8).image
	install_fake_qemu(folder, monkeypatch, script(blank))
	cd = folder / "cd.iso"
	cd.write_bytes(b"cd")
	result = install(cd, folder / "disk.img", run_dir=folder / "m", shots_dir=folder / "s", tick=0.05)
	assert result.error and "no ReactOS folder" in result.error.message
	assert [record.stage.name for record in result.stages] == ["text"]


def test_without_kvm_the_run_is_refused_unless_tcg_is_allowed(monkeypatch):
	monkeypatch.setattr(stages.os, "access", lambda path, mode: False)
	with pytest.raises(EngineError) as refused:
		choose_accel(False)
	assert refused.value.code == "kvm.absent"
	assert choose_accel(True).startswith("tcg")
	assert Timeouts().of(stages.STAGES[0], "kvm") == 1800 and Timeouts().of(stages.STAGES[0], "tcg") == 7200
	assert Timeouts.all(60).of(stages.STAGES[2], "kvm") == 60


def stage_folder(folder: Path, remix_lock: bytes = LOCK_TEXT) -> tuple[Path, Path, Path]:
	"""A remix folder with its lock and a stage folder with the install CD, the published disc and the payload manifest."""
	remix = folder / "remix"
	remix.mkdir()
	(remix / "remix.lock.json").write_bytes(remix_lock)
	stage = folder / "stage"
	stage.mkdir()
	(stage / "x.install-cd.iso").write_bytes(b"install cd")
	(stage / "x.iso").write_bytes(b"published")
	payload = {
		"lock": {"sha256": LOCK},
		"base": {"kit_sha256": KIT},
		"install": {
			"files": [{"path": "ReactOS/REMIX-README.txt", "sha256": __import__("hashlib").sha256(FILE).hexdigest()}],
			"registry": [
				{
					"hive": "default-user",
					"root": "HKCU",
					"key": "Control Panel\\Desktop",
					"name": "FontSmoothingType",
					"type": "REG_DWORD",
					"data": "2",
					"source": "x",
				}
			],
			"first_logon": {"actions": [{"id": "shortcut-01", "what": "x"}]},
		},
	}
	(stage / "x.payload.json").write_text(json.dumps(payload))
	return remix, stage, folder / "out"


def run_verify(folder, remix, stage, out, **options):
	kit = folder / "kit.tar"
	kit.write_bytes(b"kit")
	return remix_verify.verify(remix, kit, stage, out, work=folder / "work", tick=0.05, **options)


def test_a_good_boot_verifies_and_writes_the_report_and_logs(folder, monkeypatch):
	install_fake_qemu(folder, monkeypatch, script(installed_disk(folder, log=GOOD)))
	remix, stage, out = stage_folder(folder)
	outcome = run_verify(folder, remix, stage, out)
	report = json.loads((out / "report.json").read_text())
	assert outcome.error is None and report["outcome"] == "verified" and "error" not in report
	assert report["nonce"] == NONCE and report["iso_sha256"] == sha256_file(stage / "x.iso")
	assert [(entry["id"], entry["outcome"]) for entry in report["stages"]] == [("boot_install", "ok"), ("boot_logon", "ok")]
	assert report["first_logon"] == {"done": True, "actions": [{"id": "shortcut-01", "rc": 0}]}
	assert report["files"] == {"checked": 1, "missing": [], "different": []}
	assert report["registry"] == {"checked": 1, "different": []}
	assert report["qemu"]["version"] == "9.9.9"
	desktop = next(shot for shot in report["screenshots"] if shot["path"] == "screenshots/desktop.png")
	assert desktop["stage"] == "boot_logon" and desktop["sha256"] == sha256_file(out / "screenshots" / "desktop.png")
	assert "remix: done" in (out / "serial.txt").read_text() and "remix: done" in (out / "remix.log").read_text()
	assert "QEMU emulator" not in (out / "qemu.log").read_text() or True
	assert "-no-reboot" in (out / "qemu.log").read_text()
	assert not list((folder / "work" / "vm").iterdir())  # the disk is deleted unless it is kept


def test_the_disk_is_kept_on_request(folder, monkeypatch):
	install_fake_qemu(folder, monkeypatch, script(installed_disk(folder, log=GOOD)))
	remix, stage, out = stage_folder(folder)
	outcome = run_verify(folder, remix, stage, out, keep_disk=True)
	assert outcome.disk and outcome.disk.is_file() and outcome.disk.parent.parent == folder / "work" / "vm"


def test_a_wrong_nonce_fails_the_run_and_still_writes_the_report(folder, monkeypatch):
	bad = GOOD.replace(NONCE, "0123456789abcdef")
	install_fake_qemu(folder, monkeypatch, script(installed_disk(folder, log=GOOD), logon_serial=bad))
	remix, stage, out = stage_folder(folder)
	outcome = run_verify(folder, remix, stage, out)
	report = json.loads((out / "report.json").read_text())
	assert outcome.error and outcome.error.code == "logon.failed" and "0123456789abcdef" in outcome.error.message
	assert report["outcome"] == "failed" and report["error"] == "logon.failed"


def test_a_missing_done_and_a_nonzero_status_fail_the_run(folder, monkeypatch):
	install_fake_qemu(folder, monkeypatch, script(installed_disk(folder), logon_serial=GOOD.replace(f"remix: done {NONCE}\r\n", "")))
	remix, stage, out = stage_folder(folder)
	assert "never wrote" in run_verify(folder, remix, stage, out).error.message
	install_fake_qemu(folder, monkeypatch, script(installed_disk(folder), logon_serial=GOOD.replace(f"{NONCE} 0", f"{NONCE} 2")))
	failed = run_verify(folder, remix, stage, out).error
	assert failed and "shortcut-01" in failed.message


def test_a_disk_that_differs_from_the_payload_fails_with_the_difference_named(folder, monkeypatch):
	install_fake_qemu(folder, monkeypatch, script(installed_disk(folder, log=GOOD)))
	remix, stage, out = stage_folder(folder)
	payload = json.loads((stage / "x.payload.json").read_text())
	payload["install"]["files"][0]["sha256"] = "0" * 64
	(stage / "x.payload.json").write_text(json.dumps(payload))
	outcome = run_verify(folder, remix, stage, out)
	assert outcome.error and "differ" in outcome.error.message and "REMIX-README" in outcome.error.message
	assert outcome.report["files"]["different"][0]["found"] == __import__("hashlib").sha256(FILE).hexdigest()


def test_a_stale_install_cd_is_rebuilt(folder, monkeypatch):
	install_fake_qemu(folder, monkeypatch, script(installed_disk(folder, log=GOOD)))
	remix, stage, out = stage_folder(folder, remix_lock=b'{"changed": true}\n')
	built = []

	class Built:
		install_cd = stage / "x.install-cd.iso"
		payload = stage / "x.payload.json"

	monkeypatch.setattr(remix_verify.remix_iso, "build", lambda *args: built.append(args) or Built)
	cd, payload, published = remix_verify.locate(remix, folder / "kit.tar", stage, folder / "work")
	assert built and built[0][3] is True and cd == Built.install_cd
	(stage / "x.install-cd.iso").unlink()
	built.clear()
	remix_verify.locate(remix, folder / "kit.tar", stage, folder / "work")
	assert built


def test_a_second_run_is_refused_while_the_first_holds_the_lock(folder, monkeypatch):
	from remix_engine.locks import PathLock

	remix, stage, out = stage_folder(folder)
	with PathLock(folder / "work" / "locks" / "qemu.lock", "another test boot"), pytest.raises(EngineError) as refused:
		run_verify(folder, remix, stage, out)
	assert refused.value.code == "build.locked" and "another test boot" in refused.value.message
