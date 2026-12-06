# The unattended install on a raw disk, as `rl install` ran it: QEMU three times on one disk, each run ended by the guest itself
# (`-no-reboot` turns a restart into an exit). Text-mode Setup (boot the CD), the graphical second stage (boot the disk) and the first
# logon (boot the disk), where the first-logon script reports on COM1 and powers the guest off. Adapted from reactos-liminal 52b7653
# `install.py`; the answers, the disc and what to check afterwards belong to the caller.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import os
import shutil
import time
from dataclasses import dataclass, field
from pathlib import Path

from ..errors import EngineError
from ..events import Events
from ..hashing import sha256_file
from ..log import log
from . import serial
from .mtools import FatImage, MtoolsError
from .procinfo import ProcTable
from .vm import ExitRecord, PrivateVm, VmError, VmSpec

DISK_BYTES = 4 * 1024 * 1024 * 1024
SHOT_EVERY = 60  # seconds between numbered screenshots
FRAME_EVERY = 10  # seconds between the rolling frame that becomes a stage's last picture
SETTLE = 5  # seconds from the last first-logon status to the desktop picture
LATE = 12  # and to a second desktop picture, inside the guest's 20 s shutdown delay
KVM_TIMEOUT = 1800
TCG_TIMEOUT = 7200


@dataclass(frozen=True)
class Stage:
	name: str  # the folder of its screenshots and its machine
	boot_order: str  # `d` the CD, `c` the disk
	event: str  # `boot_install` or `boot_logon`


STAGES = (Stage("text", "d", "boot_install"), Stage("gui", "c", "boot_install"), Stage("logon", "c", "boot_logon"))


@dataclass(frozen=True)
class Timeouts:
	"""Seconds each stage may run. The default is 1,800 with KVM and 7,200 without."""

	text: int = 0
	gui: int = 0
	logon: int = 0

	def of(self, stage: Stage, accel: str) -> int:
		return getattr(self, stage.name) or (KVM_TIMEOUT if accel == "kvm" else TCG_TIMEOUT)

	@classmethod
	def all(cls, seconds: int) -> "Timeouts":
		return cls(seconds, seconds, seconds)


@dataclass
class Shot:
	"""A screenshot: its file and the event id of the stage it was taken in."""

	path: Path
	stage: str


@dataclass
class StageRecord:
	stage: Stage
	seconds: int
	outcome: str  # ok, timeout or qemu-error
	reason: str  # how the machine ended
	command: list[str] = field(default_factory=list)
	machine_log: str = ""


@dataclass
class InstallResult:
	"""What the three runs left: each stage's record, every serial log by stage, the screenshots in order, the desktop picture (if the
	first logon got that far), the nonces the first-logon log carried and the machine's identity. `error` is set when a stage failed."""

	stages: list[StageRecord] = field(default_factory=list)
	serials: dict[str, Path] = field(default_factory=dict)
	screenshots: list[Shot] = field(default_factory=list)
	desktop: Path | None = None
	nonces_seen: list[str] = field(default_factory=list)
	logon: serial.LogonLog = field(default_factory=serial.LogonLog)
	qemu: dict = field(default_factory=dict)
	error: EngineError | None = None

	@property
	def serial_path(self) -> Path | None:
		return self.serials.get("logon")

	def seconds(self, event: str) -> int:
		return sum(record.seconds for record in self.stages if record.stage.event == event)

	def outcome(self, event: str) -> str | None:
		records = [record for record in self.stages if record.stage.event == event]
		if not records:
			return None
		return next((record.outcome for record in records if record.outcome != "ok"), "ok")


def choose_accel(allow_tcg: bool) -> str:
	if os.access("/dev/kvm", os.W_OK):
		return "kvm"
	if allow_tcg:
		return "tcg,thread=multi"
	raise EngineError("kvm.absent", "/dev/kvm is not usable, and the test boot needs KVM (pass --allow-tcg to run it, slowly, without)")


def qemu_facts(vm: PrivateVm, memory_mb: int) -> dict:
	"""The report's `qemu` object, from the machine's identity record."""
	meta = vm.metadata() or {}
	words = (meta.get("qemu_version") or "").split()
	version = words[words.index("version") + 1] if "version" in words and words.index("version") + 1 < len(words) else ""
	return {
		"version": version,
		"accel": str(meta.get("accel", "")).split(",")[0],
		"machine": meta.get("machine", ""),
		"memory_mb": memory_mb,
	}


class _Watch:
	"""Watches the logon stage's serial log and takes the desktop pictures once the last first-logon action has reported."""

	def __init__(self, serial_path: Path, folder: Path, expected: int, result: InstallResult, event: str):
		self.path, self.folder, self.expected, self.result, self.event = serial_path, folder, expected, result, event
		self.ready: float | None = None
		self.taken = 0

	def poll(self, vm: PrivateVm, now: float, emit) -> None:
		try:
			text = self.path.read_text(errors="replace")
		except OSError:
			return
		logged = serial.parse(text)
		finished = bool(logged.done) or (self.expected > 0 and len(logged.statuses) >= self.expected)
		if finished and self.ready is None:
			self.ready = now
		if self.ready is None:
			return
		due = (SETTLE, LATE)[self.taken] if self.taken < 2 else None
		if due is not None and now - self.ready >= due:
			name = "desktop.png" if self.taken == 0 else "desktop-late.png"
			target = self.folder.parent / name
			if vm.screenshot(target):
				if self.taken == 0:
					self.result.desktop = target
				emit(target)
			self.taken += 1


def _describe(vm: PrivateVm, argv: list[str]) -> str:
	parts = [f"$ {' '.join(argv)}"]
	for label, path in (("vm.log", vm.log_path), ("vm.err", vm.error_path)):
		try:
			text = path.read_text(errors="replace").strip()
		except OSError:
			text = ""
		if text:
			parts.append(f"-- {label}\n{text}")
	if vm.exit_record is not None:
		parts.append(f"-- exit: status {vm.exit_record.status}, {vm.exit_record.reason}")
	return "\n".join(parts) + "\n"


def run_stage(
	vm: PrivateVm,
	spec: VmSpec,
	stage: Stage,
	shots: Path,
	timeout: int,
	result: InstallResult,
	events: Events | None,
	watch: _Watch | None = None,
	tick: float = 2.0,
) -> StageRecord:
	"""Run one stage to its end: the guest's own exit, a timeout or a QEMU failure. Takes a numbered picture every minute and a last one
	at the end, and stops the machine (by its confirmed identity) if it is still there."""
	folder = shots / stage.name
	folder.mkdir(parents=True, exist_ok=True)
	for stale in folder.glob("*.png"):
		stale.unlink()

	def emit(path: Path) -> None:
		result.screenshots.append(Shot(path, stage.event))
		if events:
			events.artefact("screenshot", str(path.relative_to(shots.parent)), sha256_file(path))

	started = last_shot = last_frame = time.monotonic()
	pid = vm.start(spec)
	argv = vm.command(spec)
	log("vm", f"{stage.name}: started (pid {pid}, {spec.accel}, boot {spec.boot_order})")
	count = 0
	outcome = "ok"
	try:
		while vm.running():
			time.sleep(tick)
			now = time.monotonic()
			if watch is not None:
				watch.poll(vm, now, emit)
			if now - last_shot >= SHOT_EVERY:
				last_shot = last_frame = now
				count += 1
				if vm.screenshot(folder / f"{count:03d}.png"):
					emit(folder / f"{count:03d}.png")
			elif now - last_frame >= FRAME_EVERY:
				last_frame = now
				vm.screenshot(folder / "last.png")
			if now - started > timeout:
				outcome = "timeout"
				if vm.screenshot(folder / "timeout.png"):
					emit(folder / "timeout.png")
				break
	finally:
		vm.stop()
	last = folder / "last.png"
	if outcome == "ok" and last.exists():
		last.replace(folder / "end.png")
		emit(folder / "end.png")
	last.unlink(missing_ok=True)
	record = vm.exit_record or ExitRecord(None, "gone")
	if outcome == "ok" and record.unexpected:
		outcome = "qemu-error"
	seconds = int(time.monotonic() - started)
	log("vm", f"{stage.name}: {outcome} after {seconds}s ({record.reason})")
	return StageRecord(stage, seconds, outcome, record.reason, argv, _describe(vm, argv))


def _failure(stage: Stage, record: StageRecord, timeout: int, shots: Path) -> EngineError:
	if record.outcome == "timeout":
		return EngineError(
			"boot.timeout", f"the {stage.name} stage of the test boot did not end in {timeout} s", detail=f"see {shots / stage.name}"
		)
	return EngineError(
		"logon.failed",
		f"QEMU ended unexpectedly in the {stage.name} stage ({record.reason})",
		detail=record.machine_log.strip()[-400:] or None,
	)


def install(
	iso: Path,
	disk: Path,
	*,
	run_dir: Path,
	shots_dir: Path,
	devices: tuple[str, ...] = (),
	memory_mb: int = 768,
	events: Events | None = None,
	timeouts: Timeouts | None = None,
	expected_actions: int = 0,
	allow_tcg: bool = False,
	procs: ProcTable | None = None,
	tick: float = 2.0,
	stage_titles: tuple[str, str] = ("Install the test disc", "Log on for the first time"),
) -> InstallResult:
	"""Install `iso` (a test install CD) onto the raw `disk` (made 4 GiB and sparse when missing) and run it to the first logon's end.
	Never raises for what the guest did: a failed or timed-out stage is `result.error`, with every picture and log kept. A missing KVM
	raises `kvm.absent` before anything starts. `expected_actions` is how many `remix: status` lines end the first logon's work, for
	the desktop picture (zero waits for `done`)."""
	accel = choose_accel(allow_tcg)
	timeouts = timeouts or Timeouts()
	if not disk.exists():
		with open(disk, "wb") as blank:
			blank.truncate(DISK_BYTES)
	result = InstallResult()
	announced: set[str] = set()
	for stage in STAGES:
		if events and stage.event not in announced:
			announced.add(stage.event)
			events.stage(stage.event, len(announced), 2, stage_titles[len(announced) - 1])
		machine = PrivateVm(run_dir / stage.name, procs)
		spec = VmSpec(disk=disk, cdrom=iso, boot_order=stage.boot_order, memory_mb=memory_mb, accel=accel, extra=tuple(devices))
		watch = (
			_Watch(machine.serial_path, shots_dir / stage.name, expected_actions, result, stage.event) if stage.name == "logon" else None
		)
		timeout = timeouts.of(stage, accel)
		try:
			record = run_stage(machine, spec, stage, shots_dir, timeout, result, events, watch, tick)
		except VmError as error:
			result.error = EngineError("logon.failed", f"the {stage.name} stage could not run: {error}")
			break
		result.stages.append(record)
		result.serials[stage.name] = machine.serial_path
		result.qemu = qemu_facts(machine, memory_mb) or result.qemu
		if record.outcome != "ok":
			result.error = _failure(stage, record, timeout, shots_dir)
			break
		if stage.name == "text":
			try:
				if not FatImage(disk).exists("ReactOS/system32"):
					result.error = EngineError(
						"logon.failed", "text-mode Setup left no ReactOS folder on the disk", detail=f"see {shots_dir / 'text'}"
					)
					break
			except MtoolsError as error:
				result.error = EngineError("logon.failed", f"text-mode Setup left a disk that cannot be read: {error}")
				break
	logon = result.serials.get("logon")
	if logon is not None and logon.exists():
		result.logon = serial.parse(logon.read_text(errors="replace"))
		result.nonces_seen = sorted(result.logon.nonces)
	return result


def remove_run(run_dir: Path) -> None:
	shutil.rmtree(run_dir, ignore_errors=True)
