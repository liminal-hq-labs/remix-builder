# The `v86` image: the unattended install of the remix's test install CD on a sparse raw disk, a cold boot of the finished disk, the normal
# form of a copy of it and the zstd parts, with the manifests Quill's Try ReactOS page reads (INTERFACES.md, "The `v86` output").
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import datetime
import json
import os
import pkgutil
import re
import shutil
import subprocess
import time
from dataclasses import dataclass, field
from pathlib import Path

from .. import __version__, canonical, recipe
from .. import kit as kitmod
from ..commands import remix_verify
from ..delta.build import EPOCH
from ..errors import EngineError
from ..events import Events
from ..hashing import sha256_file
from ..locks import PathLock
from ..log import log
from ..safepaths import MARKER, StagedOutput, validate_output
from ..vm import serial
from ..vm import verify as diskcheck
from ..vm.fatcheck import FatCheckError
from ..vm.hive import Hive, HiveError
from ..vm.mtools import FatImage, MtoolsError
from ..vm.stages import InstallResult, Timeouts, choose_accel, install
from ..work import ensure, resolve_work
from .coldboot import cold_boot
from .normalform import NORMAL_FORM_VERSION, NormalFormError, apply_normal_form
from .partition import partition_offset
from .parts import PartsError, make_parts, read_back
from .zerofree import ZeroFreeError, dig_holes, zero_free_clusters

SCHEMA = 1
STAGES = (
	("image_install", "Install the remix on a disk"),
	("image_logon", "Log on and boot the finished disk"),
	("image_normal", "Put a copy of the disk into its normal form"),
	("image_parts", "Write and check the parts"),
)
EXTRA_KEY = re.compile(r"[a-z0-9_]+")
EXTRA_VALUE = re.compile(r"[\x20-\x7e]{0,200}")
INSTALL_MEMORY_MB = 768  # Setup's own need; the machine the image runs on is `[image] memory_mb`
FILESYSTEM = "FAT32"
WINLOGON = r"Microsoft\Windows NT\CurrentVersion\Winlogon"


def validate_extra(pairs: list[str] | dict[str, str] | None) -> dict[str, str]:
	"""`--extra KEY=VALUE` as a dict: a key of `[a-z0-9_]+`, a value of printable ASCII up to 200 characters, each key once."""
	items = (
		list(pairs.items())
		if isinstance(pairs, dict)
		else [tuple(pair.partition("=")[::2]) if "=" in pair else (pair, None) for pair in pairs or []]
	)
	found: dict[str, str] = {}
	for key, value in items:
		if value is None or not EXTRA_KEY.fullmatch(key):
			raise EngineError(
				"key.invalid", f"--extra wants KEY=VALUE with a key of lower-case letters, digits and underscores, not {key!r}"
			)
		if not EXTRA_VALUE.fullmatch(value):
			raise EngineError("key.invalid", f"--extra {key}: the value must be printable ASCII of at most 200 characters")
		if key in found:
			raise EngineError("key.invalid", f"--extra {key} is given twice")
		found[key] = value
	return found


def engine_commit() -> str:
	"""The commit the engine runs from: `git rev-parse HEAD` of its checkout, else the one a zipapp recorded in its `COMMIT` file, else
	an empty string."""
	root = Path(__file__).resolve().parents[4]
	if Path(__file__).parent.is_dir() and (root / ".git").exists():
		done = subprocess.run(["git", "-C", str(root), "rev-parse", "HEAD"], capture_output=True, text=True, check=False)
		if done.returncode == 0 and re.fullmatch(r"[0-9a-f]{40}", done.stdout.strip()):
			return done.stdout.strip()
	try:
		recorded = pkgutil.get_data("remix_engine", "COMMIT")
	except OSError:
		recorded = None
	return recorded.decode("ascii", errors="replace").strip() if recorded else ""


class _Stages:
	"""Presents the install driver's two stage events (`boot_install`, `boot_logon`) as `image_install` and `image_logon` of four, and
	passes its screenshot events on."""

	def __init__(self, events: Events | None):
		self.events = events

	def stage(self, identifier: str, _number: int, _of: int, _title: str) -> None:
		if self.events:
			index = {"boot_install": 0, "boot_logon": 1}[identifier]
			self.events.stage(STAGES[index][0], index + 1, len(STAGES), STAGES[index][1])

	def artefact(self, kind_of: str, path: str, sha256: str) -> None:
		if self.events:
			self.events.artefact(kind_of, path, sha256)


AC97_DEVICES = ("-audiodev", "none,id=remix-audio", "-device", "AC97,audiodev=remix-audio")


@dataclass(frozen=True)
class Settings:
	"""What the recipe says about the image."""

	size_mib: int
	chunk: int
	level: int
	audio: str
	memory_mb: int
	title: str
	remix_sha256: str
	pattern: str

	@property
	def devices(self) -> tuple[str, ...]:
		"""The sound card, on QEMU's `none` backend: the guest's sound still plays in real time, and no host sound system is needed.
		Left to QEMU, a host whose backend cannot open a stream (a CI runner has no sound device) gives a card that never takes a
		sample, and the guest's shutdown waits for its logoff sound for ever (RMX-381)."""
		return AC97_DEVICES if self.audio == "ac97" else ()


@dataclass
class ImageResult:
	"""What a run made: the manifests as written, where the folder is and the facts a hand run records."""

	manifest: dict
	build_manifest: dict
	image: dict
	out: Path
	kept_image: Path | None = None
	desktop: Path | None = None
	winlogon: dict = field(default_factory=dict)
	screenshots: list[Path] = field(default_factory=list)


def install_problem(result: InstallResult, checks: dict | None, unreadable: str | None, nonce: str) -> str | None:
	"""The first thing that makes the install a failure, in words; `None` when it verified."""
	why = serial.judge(result.logon, nonce)
	if why:
		return why
	if checks is None:
		return unreadable or "the installed disk was not checked"
	if not checks["first_logon"]["done"]:
		return "remix.log on the installed disk does not end with this build's 'done' line"
	bad = [action["id"] for action in checks["first_logon"]["actions"] if action["rc"] != 0]
	if bad:
		return f"the first-logon action {bad[0]} ended with a non-zero code"
	files, registry = checks["files"], checks["registry"]
	if files["missing"]:
		return f"{len(files['missing'])} installed file(s) are missing, the first is {files['missing'][0]}"
	if files["different"]:
		return f"{len(files['different'])} installed file(s) differ from the payload, the first is {files['different'][0]['path']}"
	if registry["different"]:
		first = registry["different"][0]
		return f"{len(registry['different'])} registry value(s) differ, the first is {first['hive']} {first['key']} {first['name']}"
	return diskcheck.trim_problem(checks.get("trim"))


def winlogon_values(disk: Path, offset: int) -> dict:
	"""The automatic-logon values of the installed SOFTWARE hive, for the record: each one set and, for the password, only that it is."""
	try:
		key = Hive(FatImage(disk, offset).read("ReactOS/system32/config/SOFTWARE")).open_key(WINLOGON)
	except (MtoolsError, HiveError, OSError):
		return {}
	found = {}
	for name in ("AutoAdminLogon", "DefaultUserName", "DefaultDomainName", "DefaultPassword"):
		value = key.value(name) if key is not None else None
		if value is not None:
			found[name] = "(set)" if name == "DefaultPassword" else value.text()
	return found


ENVIRONMENT = r"ControlSet001\Control\Session Manager\Environment"
RUN_ONCE = r"Microsoft\Windows\CurrentVersion\RunOnce"
TEST_MARKER = "REMIX_TESTBOOT"


def com1_residue(disk: Path, offset: int) -> list[str]:
	"""What the test install's first-logon step may leave that would hold or write to COM1 on the image, read from the installed hives:
	the `REMIX_TESTBOOT` environment value (the script echoes to COM1 while it is set) and the `RunOnce` value that starts it. Empty
	when the image is clean. A hive that cannot be read is itself reported."""
	problems = []
	fat = FatImage(disk, offset)
	for path, key_path, name, what in (
		("SYSTEM", ENVIRONMENT, TEST_MARKER, f"the environment value {TEST_MARKER} is still set"),
		("SOFTWARE", RUN_ONCE, "RemixSetup", "the RunOnce value RemixSetup is still registered"),
	):
		try:
			key = Hive(fat.read(f"ReactOS/system32/config/{path}")).open_key(key_path)
		except (MtoolsError, HiveError, OSError) as error:
			problems.append(f"the {path} hive cannot be read: {error}")
			continue
		if key is not None and key.value(name) is not None:
			problems.append(what)
	return problems


def copy_sparse(source: Path, target: Path) -> None:
	"""A sparse copy of the disk: a reflink where the file system has them, else a copy that keeps the holes."""
	argv = ["cp", "--reflink=auto", "--sparse=always", str(source), str(target)]
	done = subprocess.run(argv, capture_output=True, text=True, check=False)
	if done.returncode != 0:
		raise EngineError("image.failed", f"copying the installed disk failed: {done.stderr.strip()}")


def list_outputs(folder: Path) -> dict:
	"""`outputs` of the build manifest: every file in the folder but the manifest itself and the ownership marker, by path."""
	found = {}
	for path in sorted(folder.rglob("*")):
		relative = path.relative_to(folder).as_posix()
		if path.is_file() and relative not in (MARKER, "build-manifest.json"):
			found[relative] = {"bytes": path.stat().st_size, "sha256": sha256_file(path)}
	return found


def settings_of(resolved) -> Settings:
	return Settings(
		size_mib=resolved.value("image.size_mib"),
		chunk=resolved.value("image.chunk"),
		level=resolved.value("image.level"),
		audio=resolved.value("image.audio"),
		memory_mb=resolved.value("image.memory_mb"),
		title=resolved.value("remix.title"),
		remix_sha256=resolved.sha256(),
		pattern=resolved.value("remix.pattern") or "",
	)


def build(
	remix_dir: str | Path,
	kit: str | Path,
	stage: str | Path,
	out: str | Path,
	events: Events | None = None,
	work: Path | None = None,
	extra: list[str] | dict[str, str] | None = None,
	keep_image: bool = False,
	allow_tcg: bool = False,
	timeouts: Timeouts | None = None,
	shots: Path | None = None,
	tick: float = 2.0,
	built: str | None = None,
	cold_boot_options: dict | None = None,
) -> ImageResult:
	"""Make the `v86` image of the remix in `remix_dir` and write `out/` (`parts/`, `build-manifest.json`, `image.json`).
	`stage` is the folder `remix-iso --install-cd` wrote into (the install CD is built there when it is missing or made from another
	lock). `shots` is a folder the pictures are copied to. `built` and `cold_boot_options` are test hooks (the one wall-clock field;
	the desktop check's timing). Raises `EngineError`: `image.failed` for what this command cannot make, and the install driver's own
	codes (`boot.timeout`, `logon.failed`, `kvm.absent`) for the machine."""
	remix_dir, kit, stage, out = Path(remix_dir), Path(kit), Path(stage), Path(out)
	work = resolve_work(None) if work is None else Path(work)
	extras = validate_extra(extra)
	resolved = recipe.load(remix_dir, recipe.load_kit(kit))
	target_name = resolved.value("remix.target")
	if target_name != "v86":
		raise EngineError("image.failed", f'remix-image makes the "v86" target; this remix has remix.target = "{target_name}"')
	settings = settings_of(resolved)
	accel = choose_accel(allow_tcg)
	target = validate_output(out, [kit, remix_dir, stage], work, "dir", may_hold_output=[remix_dir, stage])
	opened = kitmod.open(kit)
	timings = dict.fromkeys((name for name, _ in STAGES), 0)
	with PathLock(ensure(work, "locks") / "qemu.lock", f"remix-image {remix_dir}"):
		cd, payload_path, _published = remix_verify.locate(remix_dir, kit, stage, work)
		payload = json.loads(payload_path.read_text())
		lock_sha, nonce = payload["lock"]["sha256"], diskcheck.expected_nonce(payload)
		run_dir = ensure(work, "vm") / f"image-{time.strftime('%Y%m%d-%H%M%S')}-{os.getpid()}"
		run_dir.mkdir(parents=True)
		golden = run_dir / "disk.img"
		with open(golden, "wb") as blank:
			blank.truncate(settings.size_mib * 1024 * 1024)
		log("remix-image", f"installing {cd.name} (nonce {nonce}) on {golden}")
		first = payload["install"].get("first_logon")
		installed = install(
			cd,
			golden,
			run_dir=run_dir / "machines",
			shots_dir=run_dir / "shots",
			devices=settings.devices,
			memory_mb=INSTALL_MEMORY_MB,
			events=_Stages(events),
			timeouts=timeouts,
			expected_actions=len(first["actions"]) if first else 0,
			allow_tcg=allow_tcg,
			tick=tick,
		)
		timings["image_install"] = installed.seconds("boot_install")
		timings["image_logon"] = installed.seconds("boot_logon")
		done = False
		try:
			offset, desktop, winlogon = _check_install(
				installed, golden, payload, nonce, settings, accel, run_dir, timings, cold_boot_options
			)
			documents = _make_parts(golden, run_dir, settings, offset, events, timings, target, opened, lock_sha, nonce, extras, built)
			done = True
		finally:
			kept = _keep_image(golden, work, lock_sha) if keep_image else None
			copied = _copy_shots(installed, run_dir, shots)
			if done:
				shutil.rmtree(run_dir, ignore_errors=True)
			else:
				log("remix-image", f"the run failed; its logs and pictures are kept in {run_dir}")
				golden.unlink(missing_ok=True)
	if events:
		events.artefact("parts", "parts/manifest.json", sha256_file(target / "parts" / "manifest.json"))
		events.artefact("image", "image.json", sha256_file(target / "image.json"))
		events.done("built", "build-manifest.json")
	manifest, build_manifest, image = documents
	return ImageResult(manifest, build_manifest, image, target, kept, desktop, winlogon, copied)


def _keep_image(golden: Path, work: Path, lock_sha: str) -> Path | None:
	if not golden.is_file():
		return None
	kept = ensure(work, "images") / f"{lock_sha}.img"
	golden.replace(kept)
	return kept


def _copy_shots(installed: InstallResult, run_dir: Path, shots: Path | None) -> list[Path]:
	"""The install's pictures and the cold boot's desktop, copied to `shots` when it is given."""
	if shots is None:
		return []
	shots.mkdir(parents=True, exist_ok=True)
	sources = [
		(shot.path, f"{shot.path.parent.name}-{shot.path.name}")
		for shot in installed.screenshots
		if shot.path.is_file() and shot.path.parent.name != "shots"  # the desktop pictures are added below
	]
	sources += [(run_dir / "shots" / name, f"install-{name}") for name in ("desktop.png", "desktop-late.png")]
	sources.append((run_dir / "coldboot" / "desktop.png", "cold-boot-desktop.png"))
	copied = []
	for source, name in sources:
		if source.is_file():
			shutil.copyfile(source, shots / name)
			copied.append(shots / name)
	return copied


def _check_install(installed, golden, payload, nonce, settings, accel, run_dir, timings, options):
	"""The second half of `image_logon`: judge the install, then boot the finished disk and wait for its desktop. Returns the partition
	offset, the desktop picture and the Winlogon values."""
	if installed.error is not None:
		raise installed.error
	try:
		offset = partition_offset(golden)
		checks, unreadable = diskcheck.check_disk(golden, payload, offset), None
	except (FatCheckError, MtoolsError, OSError) as error:
		offset, checks, unreadable = 0, None, f"the installed disk cannot be read: {error}"
	why = install_problem(installed, checks, unreadable, nonce)
	if why:
		raise EngineError("logon.failed", why)
	residue = com1_residue(golden, offset)
	if residue:
		raise EngineError("logon.failed", f"the test install's first-logon step left something on COM1's account: {residue[0]}")
	winlogon = winlogon_values(golden, offset)
	log("remix-image", f"Winlogon values on the installed disk: {winlogon or 'none'}")
	boot = cold_boot(
		golden,
		run_dir / "coldboot",
		devices=settings.devices,
		memory_mb=settings.memory_mb,
		accel=accel,
		**({"timeout": 600.0} | (options or {})),
	)
	timings["image_logon"] += boot.seconds
	if boot.ok:
		log(
			"remix-image",
			f"cold boot: {boot.detail}; COM1 carried {boot.serial_bytes} bytes ({len(boot.serial_remix_lines)} first-logon lines)",
		)
	if boot.ok and boot.serial_remix_lines:
		raise EngineError("logon.failed", f"the cold boot wrote a first-logon line to COM1: {boot.serial_remix_lines[0]}")
	if not boot.ok:
		raise EngineError(
			"logon.failed", f"the finished disk did not cold-boot to the desktop: {boot.detail}", detail=str(boot.frame or "")
		)
	return offset, boot.frame, winlogon


def _make_parts(golden, run_dir, settings, offset, events, timings, target, opened, lock_sha, nonce, extras, built):
	"""Stages three and four and the manifests: the output folder is written under a staging name and promoted when it is whole."""
	copy = run_dir / "normal.img"
	if events:
		events.stage(STAGES[2][0], 3, len(STAGES), STAGES[2][1])
	started = time.monotonic()
	copy_sparse(golden, copy)
	try:
		zero_free_clusters(copy, offset)
		report = apply_normal_form(copy, EPOCH, offset)
	except (ZeroFreeError, NormalFormError, FatCheckError) as error:
		raise EngineError("image.failed", f"the normal form could not be applied: {error}") from error
	log("remix-image", f"normal form {NORMAL_FORM_VERSION}: {report.describe()}")
	dig_holes(copy)
	timings["image_normal"] = int(time.monotonic() - started)
	if events:
		events.stage(STAGES[3][0], 4, len(STAGES), STAGES[3][1])
	started = time.monotonic()
	total = copy.stat().st_size
	with StagedOutput(target, "dir") as staged:
		parts_dir = staged.path / "parts"
		parts_dir.mkdir()
		try:
			progress = (lambda done, size: events.progress("image_parts", done, size * 2)) if events else None
			made = make_parts(copy, parts_dir, settings.chunk, settings.level, normal_form=NORMAL_FORM_VERSION, progress=progress)
			back = (lambda done, size: events.progress("image_parts", size + done, size * 2)) if events else None
			joined = read_back(parts_dir, back)
		except PartsError as error:
			raise EngineError("image.failed", f"the parts could not be made: {error}") from error
		if joined != made.sha256:
			raise EngineError("image.failed", f"the parts read back as {joined}, not the image's {made.sha256}")
		timings["image_parts"] = int(time.monotonic() - started)
		image = {
			"schema": SCHEMA,
			"size": total,
			"partition_offset": offset,
			"filesystem": FILESYSTEM,
			"sha256": made.sha256,
			"normal_form": NORMAL_FORM_VERSION,
			"machine": {
				"install": f"qemu pc pentium3 vga std {'ac97' if settings.audio == 'ac97' else 'no-audio'} no-nic",
				"target": "v86",
			},
			"first_logon": {"done": True, "nonce": nonce},
		}
		canonical.write(staged.path / "image.json", image)
		build_manifest = {
			"schema": SCHEMA,
			"built": built or datetime.datetime.now(datetime.UTC).strftime("%Y-%m-%dT%H:%M:%SZ"),
			"pinned": {
				"base": {
					"kind": opened.json["kind"],
					"iso_sha256": opened.json["iso"]["sha256"],
					"kit_sha256": opened.sha256,
					"fork_commit": opened.json["fork"].get("commit") or "",
				},
				"remix": {"title": settings.title, "sha256": settings.remix_sha256, "lock_sha256": lock_sha, "pattern": settings.pattern},
				"engine": {"name": "remix-engine", "version": __version__, "commit": engine_commit()},
				"chunk_size": settings.chunk,
				"extra": extras,
			},
			"outputs": list_outputs(staged.path),
			"parts": {"files": made.parts + 1, "bytes": made.compressed_bytes},
			"timings_seconds": timings,
		}
		canonical.write(staged.path / "build-manifest.json", build_manifest)
		(staged.path / MARKER).write_text("written by remix-engine\n")
		manifest = json.loads((parts_dir / "manifest.json").read_text())
		staged.promote()
	copy.unlink(missing_ok=True)
	return manifest, build_manifest, image
