# The cold-boot check of a finished disk: boot it under QEMU with no CD and no logon help, wait for a still desktop, take its picture and
# ask the guest to power off. The disk is booted read-only (`-snapshot`, its writes kept in a temporary file in the machine's folder), so
# the installed disk the normal form copies is the one the install left, not one a second boot has touched.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import contextlib
import hashlib
import os
import time
from collections.abc import Callable, Iterator
from dataclasses import dataclass
from pathlib import Path

from ..log import log
from ..vm.ppm import read_ppm
from ..vm.procinfo import ProcTable
from ..vm.vm import PrivateVm, VmError, VmSpec

INTERVAL = 4.0  # seconds between frames
MINIMUM = 30.0  # seconds of a boot before a still frame counts as the desktop
STILL_FRAMES = 3  # frames in a row that must agree
STILL_TOLERANCE = 0.01  # the share of sampled pixels that may change between two frames (a clock, a caret)
SAMPLE_STEP = 13
POWER_OFF_WAIT = 30.0
MIN_COLOURS = 24  # a boot screen or a blank frame has far fewer
MAX_SHARE = 0.92  # no one colour may cover more of the frame than this


@dataclass
class Frame:
	"""A screen as the monitor dumps it: the size and the sampled pixels, enough to tell a still desktop from a boot screen."""

	width: int
	height: int
	sample: bytes

	@property
	def digest(self) -> str:
		return hashlib.sha256(self.sample).hexdigest()

	def colours(self) -> dict[bytes, int]:
		counts: dict[bytes, int] = {}
		for index in range(0, len(self.sample) - 2, 3):
			pixel = self.sample[index : index + 3]
			counts[pixel] = counts.get(pixel, 0) + 1
		return counts

	def differs_from(self, other: "Frame") -> float:
		if (self.width, self.height) != (other.width, other.height) or len(self.sample) != len(other.sample):
			return 1.0
		pixels = len(self.sample) // 3
		changed = sum(self.sample[index : index + 3] != other.sample[index : index + 3] for index in range(0, len(self.sample) - 2, 3))
		return changed / pixels if pixels else 1.0


def read_frame(ppm: Path) -> Frame:
	width, height, pixels = read_ppm(ppm.read_bytes())
	sample = b"".join(pixels[index : index + 3] for index in range(0, len(pixels) - 2, 3 * SAMPLE_STEP))
	return Frame(width, height, sample)


def looks_like_desktop(frame: Frame) -> bool:
	"""A frame with many colours and no single one over most of it: not blank, not a text boot screen. This cannot tell a desktop from a
	logon prompt; the picture and the Winlogon values are what show that."""
	counts = frame.colours()
	total = sum(counts.values())
	return bool(total) and len(counts) >= MIN_COLOURS and max(counts.values()) / total <= MAX_SHARE


@dataclass
class ColdBootResult:
	ok: bool
	seconds: int
	frame: Path | None
	detail: str
	serial_bytes: int = 0  # what the guest wrote to COM1 during the boot
	serial_remix_lines: tuple[str, ...] = ()  # lines of it that are the first-logon step's (`remix: ...`), which must be none


@contextlib.contextmanager
def temporary_folder(folder: Path) -> Iterator[None]:
	"""QEMU's `-snapshot` writes its temporary file to `$TMPDIR`; point it at the machine's own folder, never the RAM disk."""
	folder.mkdir(parents=True, exist_ok=True)
	before = os.environ.get("TMPDIR")
	os.environ["TMPDIR"] = str(folder)
	try:
		yield
	finally:
		if before is None:
			os.environ.pop("TMPDIR", None)
		else:
			os.environ["TMPDIR"] = before


def cold_boot(
	disk: Path,
	run_dir: Path,
	*,
	devices: tuple[str, ...] = (),
	memory_mb: int = 256,
	accel: str = "kvm",
	timeout: float = 600.0,
	is_desktop: Callable[[Frame], bool] = looks_like_desktop,
	procs: ProcTable | None = None,
	interval: float = INTERVAL,
	minimum: float = MINIMUM,
) -> ColdBootResult:
	"""Boot `disk` and wait for a desktop. The result's `frame` is the picture of the desktop (or of the last frame, on a failure)."""
	machine = PrivateVm(run_dir, procs)
	spec = VmSpec(disk=disk, boot_order="c", memory_mb=memory_mb, accel=accel, extra=("-snapshot", *devices))
	frame_path = run_dir / "desktop.png"
	started = time.monotonic()
	with temporary_folder(run_dir / "tmp"):
		try:
			pid = machine.start(spec)
		except VmError as error:
			return ColdBootResult(False, 0, None, f"the finished disk could not be booted: {error}")
		log("image", f"cold boot of the finished disk started (pid {pid}, {memory_mb} MiB)")
		reason, still, previous = "", 0, None
		try:
			while True:
				time.sleep(interval)
				elapsed = time.monotonic() - started
				if not machine.running():
					reason = f"the machine ended before a desktop showed ({machine.exit_record.reason if machine.exit_record else 'gone'})"
					break
				if elapsed > timeout:
					reason = f"no still desktop in {int(timeout)} s"
					machine.screenshot(frame_path)
					break
				if not machine.screenshot(frame_path):
					continue
				try:
					current = read_frame(machine.directory / "screen.ppm")
				except (OSError, ValueError):
					continue
				still = still + 1 if previous is not None and current.differs_from(previous) <= STILL_TOLERANCE else 1
				previous = current
				if elapsed >= minimum and still >= STILL_FRAMES and is_desktop(current):
					seconds = int(elapsed)
					_power_off(machine)
					size, lines = _serial_facts(machine.serial_path)
					return ColdBootResult(True, seconds, frame_path, f"a still desktop after {seconds} s", size, lines)
		finally:
			machine.stop()
	return ColdBootResult(False, int(time.monotonic() - started), frame_path if frame_path.is_file() else None, reason)


def _serial_facts(path: Path) -> tuple[int, tuple[str, ...]]:
	"""How many bytes the guest wrote to COM1 and which lines of them are the first-logon step's. A finished image has the test step's
	`REMIX_TESTBOOT` removed, so it must write none; the host link's own packets, once it is the real helper, are not text lines."""
	try:
		data = path.read_bytes()
	except OSError:
		return 0, ()
	lines = tuple(line.strip() for line in data.decode("ascii", errors="replace").replace("\r", "\n").split("\n") if "remix: " in line)
	return len(data), lines


def _power_off(machine: PrivateVm) -> None:
	"""Ask the guest to shut down with the ACPI power button, and stop the machine if it has not ended after a wait."""
	with contextlib.suppress(VmError):
		machine.monitor(["system_powerdown"], pause=0.3)
	if machine.wait_exit(POWER_OFF_WAIT):
		log("image", "the guest powered off")
	else:
		log("image", f"the guest did not power off in {int(POWER_OFF_WAIT)} s; stopping the machine")
