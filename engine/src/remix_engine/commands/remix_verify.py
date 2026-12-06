# `remix-engine remix-verify --dir REMIX --kit KIT --build STAGE --out DIR`: install the remix's test install CD onto a blank disk under
# QEMU with KVM, wait for the first logon to report its nonce, take screenshots and check the installed disk against the payload manifest.
# Writes `report.json`, `screenshots/`, `remix.log`, `serial.txt` and `qemu.log` into DIR.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse
import json
import os
import shutil
import time
from dataclasses import dataclass
from pathlib import Path

from .. import canonical
from ..errors import EngineError
from ..events import Events, open_events
from ..hashing import sha256_file
from ..locks import PathLock
from ..log import log
from ..vm import serial
from ..vm import verify as diskcheck
from ..vm.mtools import MtoolsError
from ..vm.stages import InstallResult, Timeouts, install
from ..work import ensure, resolve_work
from . import remix_iso
from .remix_iso import _descriptor

NAME = "remix-verify"
HELP = "test-boot the remix disc under QEMU and check what it installed"
SCHEMA = 1


def add_arguments(parser: argparse.ArgumentParser) -> None:
	parser.add_argument("--dir", type=Path, required=True, metavar="REMIX", help="the remix folder")
	parser.add_argument("--kit", type=Path, required=True, metavar="KIT", help="the base kit (a KIT.tar)")
	parser.add_argument("--build", type=Path, required=True, metavar="STAGE", help="the folder `remix-iso --install-cd` wrote into")
	parser.add_argument("--out", type=Path, required=True, metavar="DIR", help="the folder the report, screenshots and logs go into")
	parser.add_argument("--events", metavar="FD", help="write event lines to this file descriptor; - is standard output")
	parser.add_argument("--keep-disk", action="store_true", help="keep the installed disk in the work folder's vm/ after the run")
	parser.add_argument("--allow-tcg", action="store_true", help="run without KVM, which is very slow, instead of failing with kvm.absent")
	parser.add_argument("--timeout", type=int, metavar="SECONDS", help="how long each stage may run (default 1,800 with KVM)")


@dataclass
class VerifyResult:
	"""The report that was written and the error that failed the run, if any."""

	report: dict
	error: EngineError | None
	disk: Path | None = None


def _first_install_cd(stage: Path) -> Path | None:
	found = sorted(stage.glob("*.install-cd.iso"))
	return found[0] if found else None


def _stale(payload: Path, remix_dir: Path) -> str | None:
	"""Why the install CD in the stage folder is not this remix's, or `None` when it is."""
	lock = remix_dir / "remix.lock.json"
	try:
		recorded = json.loads(payload.read_text())["lock"]["sha256"]
	except (OSError, ValueError, KeyError):
		return f"{payload.name} cannot be read"
	if lock.is_file() and sha256_file(lock) != recorded:
		return "the remix has changed since the install CD was built"
	return None


def locate(remix_dir: Path, kit: Path, stage: Path, work: Path) -> tuple[Path, Path, Path | None]:
	"""The install CD, its payload manifest and the published disc beside them. A stage folder with no install CD, or one made from
	another lock, gets one built with the disc assembler."""
	cd = _first_install_cd(stage)
	payload = stage / cd.name.replace(".install-cd.iso", ".payload.json") if cd else None
	why = "there is no install CD in the stage folder" if cd is None else _stale(payload, remix_dir) if payload else None
	if payload is not None and not payload.is_file():
		why = f"{payload.name} is missing"
	if why:
		log("remix-verify", f"{why}; building the install CD")
		built = remix_iso.build(remix_dir, kit, stage, True, None, work)
		cd, payload = built.install_cd, built.payload
	assert cd is not None and payload is not None
	published = cd.with_name(cd.name.replace(".install-cd.iso", ".iso"))
	return cd, payload, published if published.is_file() else None


def _checks(disk: Path, payload: dict) -> tuple[dict | None, str | None]:
	try:
		return diskcheck.check_disk(disk, payload), None
	except (MtoolsError, OSError) as error:
		return None, f"the installed disk cannot be read: {error}"


def _trim_problem(trim: dict | None) -> str | None:
	"""The first thing the trim promised that the installed disk does not keep, in words; `None` when it kept all of it."""
	if not trim:
		return None
	if trim["removed_present"]:
		return f"{len(trim['removed_present'])} file(s) the trim leaves off were installed, the first is {trim['removed_present'][0]}"
	if trim["absent_present"]:
		return f"the install made {trim['absent_present'][0]}, which the trim leaves off"
	if trim["registry_present"]:
		first = trim["registry_present"][0]
		count = len(trim["registry_present"])
		return f"{count} registry value(s) the trim leaves off were written, the first is {first['key']} {first['name']}"
	if trim["dangling_links"]:
		first = trim["dangling_links"][0]
		return f"{len(trim['dangling_links'])} shortcut(s) point at a missing file, the first is {first['link']} to {first['target']}"
	if trim["empty_folders"]:
		return f"{len(trim['empty_folders'])} Start menu folder(s) are empty, the first is {trim['empty_folders'][0]}"
	return None


def _problems(result: InstallResult, checks: dict | None, unreadable: str | None, nonce: str) -> str | None:
	"""The first thing that makes the run a failure, in words; `None` when the boot verified. A stage error comes first."""
	if result.error is not None:
		return None
	why = serial.judge(result.logon, nonce)
	if why:
		return why
	if checks is None:
		return unreadable or "the installed disk was not checked"
	files, registry, logon = checks["files"], checks["registry"], checks["first_logon"]
	if not logon["done"]:
		return "remix.log on the installed disk does not end with this build's 'done' line"
	bad = [action["id"] for action in logon["actions"] if action["rc"] != 0]
	if bad:
		return f"the first-logon action {bad[0]} ended with a non-zero code"
	if files["missing"]:
		return f"{len(files['missing'])} installed file(s) are missing, the first is {files['missing'][0]}"
	if files["different"]:
		return f"{len(files['different'])} installed file(s) differ from the payload, the first is {files['different'][0]['path']}"
	if registry["different"]:
		first = registry["different"][0]
		return f"{len(registry['different'])} registry value(s) differ, the first is {first['hive']} {first['key']} {first['name']}"
	return _trim_problem(checks.get("trim"))


def _screenshots(result: InstallResult, out: Path) -> list[dict]:
	return [
		{"path": shot.path.relative_to(out).as_posix(), "sha256": sha256_file(shot.path), "stage": shot.stage}
		for shot in result.screenshots
		if shot.path.is_file()
	]


def build_report(payload: dict, result: InstallResult, checks: dict | None, out: Path, iso_sha256: str, error: EngineError | None) -> dict:
	"""INTERFACES.md's `test-boot/report.json`."""
	nonce = diskcheck.expected_nonce(payload)
	stages = [
		{"id": event, "seconds": result.seconds(event), "outcome": result.outcome(event)}
		for event in ("boot_install", "boot_logon")
		if result.outcome(event) is not None
	]
	logon = checks["first_logon"] if checks is not None else {"done": False, "actions": result.logon.actions}
	report = {
		"schema": SCHEMA,
		"outcome": "failed" if error else "verified",
		"nonce": nonce,
		"iso_sha256": iso_sha256,
		"stages": stages,
		"first_logon": logon,
		"files": checks["files"] if checks else {"checked": 0, "missing": [], "different": []},
		"registry": checks["registry"] if checks else {"checked": 0, "different": []},
		"screenshots": _screenshots(result, out),
		"qemu": result.qemu,
	}
	if checks is not None and "trim" in checks:
		report["trim"] = checks["trim"]
	if error:
		report["error"] = error.code
		report["message"] = error.message
	return report


def _write_logs(result: InstallResult, checks: dict | None, out: Path) -> None:
	parts = []
	for name, path in result.serials.items():
		parts.append(f"--- serial, stage {name} ---\n" + (path.read_text(errors="replace") if path.exists() else ""))
	(out / "serial.txt").write_text("\n".join(parts))
	(out / "qemu.log").write_text("\n".join(f"--- stage {record.stage.name} ---\n{record.machine_log}" for record in result.stages))
	for name, text in (checks["logs"] if checks else {}).items():
		if text is not None:
			(out / name).write_text(text)


def verify(
	remix_dir: str | Path,
	kit: str | Path,
	stage: str | Path,
	out: str | Path,
	events: Events | None = None,
	work: Path | None = None,
	keep_disk: bool = False,
	allow_tcg: bool = False,
	timeouts: Timeouts | None = None,
	tick: float = 2.0,
	devices: tuple[str, ...] = (),
) -> VerifyResult:
	"""Test-boot the remix of `remix_dir` and write the report into `out`. The run holds `locks/qemu.lock` of the work folder, so only
	one QEMU runs at a time (`build.locked` otherwise). A failed boot or check is in the result's `error`, with the report written."""
	remix_dir, kit, stage, out = Path(remix_dir), Path(kit), Path(stage), Path(out)
	work = resolve_work(None) if work is None else Path(work)
	with PathLock(ensure(work, "locks") / "qemu.lock", f"remix-verify {remix_dir}"):
		return _verify(remix_dir, kit, stage, out, events, work, keep_disk, allow_tcg, timeouts, tick, devices)


def _verify(remix_dir, kit, stage, out, events, work, keep_disk, allow_tcg, timeouts, tick, devices) -> VerifyResult:
	cd, payload_path, published = locate(remix_dir, kit, stage, work)
	payload = json.loads(payload_path.read_text())
	nonce = diskcheck.expected_nonce(payload)
	if out.exists():
		shutil.rmtree(out / "screenshots", ignore_errors=True)
	(out / "screenshots").mkdir(parents=True, exist_ok=True)
	run_dir = ensure(work, "vm") / f"run-{time.strftime('%Y%m%d-%H%M%S')}-{os.getpid()}"
	disk = run_dir / "disk.img"
	run_dir.mkdir(parents=True)
	first = payload["install"].get("first_logon")
	log("remix-verify", f"installing {cd.name} (nonce {nonce}) on {disk}")
	result = install(
		cd,
		disk,
		run_dir=run_dir / "machines",
		shots_dir=out / "screenshots",
		devices=devices,
		events=events,
		timeouts=timeouts,
		expected_actions=len(first["actions"]) if first else 0,
		allow_tcg=allow_tcg,
		tick=tick,
	)
	checks, unreadable = (None, None)
	if disk.exists() and result.stages:
		checks, unreadable = _checks(disk, payload)
	error = result.error
	if error is None:
		why = _problems(result, checks, unreadable, nonce)
		error = EngineError("logon.failed", why) if why else None
	_write_logs(result, checks, out)
	report = build_report(payload, result, checks, out, sha256_file(published or cd), error)
	canonical.write(out / "report.json", report)
	if events:
		events.artefact("report", "report.json", sha256_file(out / "report.json"))
		if error:
			events.error(**error.as_event())
		events.done(report["outcome"], "report.json")
	if keep_disk:
		log("remix-verify", f"the installed disk is kept in {run_dir}")
	else:
		shutil.rmtree(run_dir, ignore_errors=True)
	return VerifyResult(report, error, disk if keep_disk else None)


def run(args: argparse.Namespace, context) -> int:
	events = open_events(_descriptor(args.events))
	timeouts = Timeouts.all(args.timeout) if args.timeout else None
	try:
		outcome = verify(args.dir, args.kit, args.build, args.out, events, context.work, args.keep_disk, args.allow_tcg, timeouts)
	except EngineError as error:
		if events:
			events.error(**error.as_event())
			events.done("failed")
		raise
	log("remix-verify", f"{outcome.report['outcome']}: {args.out / 'report.json'}")
	if outcome.error is not None:
		raise outcome.error
	return 0
