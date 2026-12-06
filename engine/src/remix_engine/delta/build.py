# The remix disc: the seven stages of INTERFACES.md (`folder`, `base`, `extract`, `cabinet`, `live`, `iso`, `licences`) from a remix folder
# and its base kit to a stage folder holding the disc, its payload manifest and the licence package. `reactos.cab` is never changed, every
# edit is guarded by the kit's SHA-256 of the published file, and two builds of one folder give the same bytes.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import os
import re
import shutil
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path

from .. import cab, canonical, disctree, inventory, isoread, isowrite, lockfile, notices, probe, recipe
from .. import kit as kitmod
from ..errors import EngineError
from ..events import Events
from ..hashing import sha256_file
from ..log import log
from ..trim import apply as trimapply
from ..trim import resolve as trimresolve
from ..work import ensure, resolve_work
from . import edits, firstlogon, hiveinf, payload
from . import plan as planmod

# The time every file in the cabinet and on the disc carries: 2026-12-01 00:00:00 UTC. A constant, so the disc is a function of its inputs.
EPOCH = 1796083200
STAGES = (
	("folder", "Read the remix folder"),
	("base", "Check the base disc and kit"),
	("extract", "Extract and check the base disc"),
	("cabinet", "Write the remix cabinet"),
	("live", "Change the live environment"),
	("iso", "Write the disc"),
	("licences", "Write the licence package"),
)
CHUNK = 1 << 20


@dataclass(frozen=True)
class BuildResult:
	"""What a build made, in the stage folder: the disc, the test install CD (or `None`), the payload manifest, the build's nonce, the
	disc's name and the ISO writer's identity."""

	iso: Path
	install_cd: Path | None
	payload: Path
	nonce: str
	name: str
	writer: str


def disc_name(title: str) -> str:
	"""`NAME` of the files: the title lower-cased with spaces as hyphens, and any other character that is not a letter, digit, dot,
	underscore or hyphen as a hyphen."""
	name = re.sub(r"[^a-z0-9._-]+", "-", title.lower().replace(" ", "-")).strip("-.")
	return name or "remix"


class _Run:
	"""One build's state: the events, the stage counter and the planned disc files (`path: (size, sha256)`)."""

	def __init__(self, events: Events | None):
		self.events = events
		self.number = 0

	def stage(self, identifier: str) -> None:
		self.number += 1
		assert STAGES[self.number - 1][0] == identifier
		log("remix-iso", f"{self.number}/{len(STAGES)} {STAGES[self.number - 1][1]}")
		if self.events:
			self.events.stage(identifier, self.number, len(STAGES), STAGES[self.number - 1][1])

	def progress(self, identifier: str, done: int, total: int, unit: str = "bytes") -> None:
		if self.events:
			self.events.progress(identifier, done, total, unit)

	def warning(self, code: str, text: str, subject: str | None = None) -> None:
		log("remix-iso", f"{code}: {text}")
		if self.events:
			self.events.warning(code, text, subject)


class _Tree:
	"""The disc's files on the disk and what each should hold (`files`), changed only through `put` and `remove`."""

	def __init__(self, root: Path, files: dict[str, tuple[int, str]], guard: dict[str, str]):
		self.root = root
		self.files = files
		self.guard = guard

	def need(self, path: str) -> bytes:
		"""A file of the base, checked against the kit's SHA-256 for it."""
		return edits.read_guarded(self.root, path, self.guard[path])

	def read(self, path: str) -> bytes:
		return (self.root / path).read_bytes()

	def put(self, path: str, data: bytes) -> None:
		edits.replace_file(self.root, path, data)
		self.files[path] = (len(data), hashlib.sha256(data).hexdigest())

	def remove(self, path: str) -> None:
		(self.root / path).unlink()
		del self.files[path]

	def fork(self, root: Path) -> "_Tree":
		"""A second tree of the same files, made with hard links: an edit through `put` writes a new file, so neither tree changes the
		other."""
		for folder in [self.root, *(p for p in self.root.rglob("*") if p.is_dir())]:
			(root / folder.relative_to(self.root)).mkdir(parents=True, exist_ok=True)
		for path in self.files:
			target = root / path
			try:
				os.link(self.root / path, target)
			except OSError:
				shutil.copy2(self.root / path, target)
		return _Tree(root, dict(self.files), self.guard)


def _check_base(resolved, kit_info: dict, remix_dir: Path, scratch: Path) -> Path:
	"""The base disc the recipe names: it exists, is a fork disc and is the kit's disc (`base.missing`, `base.kind`, `base.mismatch`)."""
	named = resolved.value("base.iso_path")
	if not named:
		raise EngineError("base.missing", "the remix names no base disc: set [base] iso_path", subject="base.iso_path")
	iso = Path(named) if Path(named).is_absolute() else remix_dir / named
	if not iso.is_file():
		raise EngineError("base.missing", f"the base disc {iso} is not a file", subject=str(iso))
	expected = kit_info["iso"]
	if resolved.value("base.iso_sha256") != expected["sha256"]:
		raise EngineError("base.mismatch", "the remix's base.iso_sha256 is not the disc the kit describes", subject="base.iso_sha256")
	if iso.stat().st_size != expected["size"] or sha256_file(iso) != expected["sha256"]:
		kind = probe.probe(iso, scratch)["kind"]
		if kind != kit_info["kind"]:
			raise EngineError("base.kind", f"{iso.name} is not an Afterglow fork disc ({kind})", subject=str(iso))
		raise EngineError("base.mismatch", f"{iso.name} is not the disc the kit describes (size or SHA-256 differ)", subject=str(iso))
	return iso


def _guard(tree: Path, disc_tree: dict, run: _Run) -> dict[str, tuple[int, str]]:
	"""Check every file of the extracted tree against `disc-tree.json` (`guard.mismatch` naming the first bad path); return the listing."""
	listing = disctree.list_tree(tree)
	run.progress("extract", len(listing), len(listing), "files")
	now = {entry["path"]: (entry["size"], entry["sha256"]) for entry in listing}
	wanted = {entry["path"]: (entry["size"], entry["sha256"]) for entry in disc_tree["files"]}
	for path in sorted({*now, *wanted}, key=str.encode):
		if now.get(path) != wanted.get(path):
			what = (
				"is not in the extracted disc"
				if path not in now
				else "is not in the kit"
				if path not in wanted
				else "does not match the kit"
			)
			raise EngineError("guard.mismatch", f"{path} {what}", subject=path)
	return now


def _copy_tree(source: Path, target: Path) -> None:
	"""A copy of the cached extraction, with reflinks where the file system allows."""
	done = subprocess.run(["cp", "-a", "--reflink=auto", str(source), str(target)], capture_output=True, text=True, check=False)
	if done.returncode != 0:
		raise EngineError("folder.unsafe", f"could not copy the extracted disc: {done.stderr.strip()[-200:]}", subject=str(target))
	isoread.make_writable(target)


def _cabinet(tree: _Tree, plan: planmod.Plan, texts: dict[str, bytes], scratch: Path, theme_unattend: bool) -> None:
	"""`remix.cab`, `remix.inf`, `remixreg.inf`, the `txtsetup.sif` lines and the theme's `unattend.inf` line, written into `tree`."""
	for name in ("i386/remix.cab", "i386/remix.inf", "i386/remixreg.inf"):
		if name in tree.files:
			raise EngineError("guard.mismatch", f"the base disc already has {name}", subject=name)
	cabinet, listing = cab.build_cabinet(plan.members, plan.directories.paths, EPOCH, scratch)
	tree.put("i386/remix.cab", cabinet)
	tree.put("i386/remix.inf", listing)
	tree.put("i386/remixreg.inf", hiveinf.render(plan.ops))
	tree.put(edits.TXTSETUP, edits.add_remix_cabinet(tree.need(edits.TXTSETUP)))
	if plan.trim is not None:
		# The trim leaves lines out of `reactos.inf` (and `registry.inf`); `reactos.cab` itself is never changed.
		tree.put(trimapply.REACTOS_INF, plan.trim.reactos_inf)
		tree.put(trimapply.REGISTRY_INF, plan.trim.registry_inf)
		count = trimresolve.totals(plan.trim.selection)
		log(
			"remix-iso",
			f"trim: {count['groups']} group(s), {count['files']} file(s) left off, {len(plan.trim.replaced)} INF(s) filtered, "
			f"{len(plan.trim.shortcuts_removed)} shortcut line(s) and {len(plan.trim.registry_removed)} registry value(s) taken out",
		)
	if theme_unattend and plan.theme_value:
		tree.put(edits.UNATTEND, edits.set_theme(tree.need(edits.UNATTEND), plan.theme_value, edits.UNATTEND))
	for name, data in texts.items():
		tree.put(f"LICENSES/{name}", data)


def _live(tree: _Tree, plan: planmod.Plan, run: _Run) -> None:
	if plan.theme_value and edits.LIVE_UNATTEND in tree.files:
		tree.put(edits.LIVE_UNATTEND, edits.set_theme(tree.need(edits.LIVE_UNATTEND), plan.theme_value, edits.LIVE_UNATTEND))
	for path, data in plan.live_files:
		tree.put(path, data)
	for path in plan.live_removed:
		tree.remove(path)
	for note in plan.notes:
		run.warning("WARN-LIVE", note)


def _boot_names(tree: _Tree, resolved) -> None:
	keys = ("boot.media_title", "boot.live_name", "boot.setup_name")
	if all(resolved.is_default(key) for key in keys):
		return
	title, live, setup = (None if resolved.is_default(key) else resolved.value(key) for key in keys)
	tree.put(edits.FREELDR, edits.rename_boot(tree.need(edits.FREELDR), title, setup, live))


def _install_cd(tree: _Tree, plan: planmod.Plan, texts: dict[str, bytes], resolved, scratch: Path, published_has_script: bool) -> None:
	"""The test install CD's tree: answers, `DefaultOS=Setup`, no debugger, and the reporting cabinet when the remix has no script."""
	if not published_has_script:
		cabinet, listing = cab.build_cabinet(plan.members, plan.directories.paths, EPOCH, scratch)
		tree.put("i386/remix.cab", cabinet)
		tree.put("i386/remix.inf", listing)
		tree.put("i386/remixreg.inf", hiveinf.render(plan.ops))
	install = {name: resolved.value(f"install.{name}") for name in ("computer_name", "owner_name", "locale", "time_zone")}
	tree.put(edits.UNATTEND, edits.install_answers(tree.read(edits.UNATTEND), install))
	tree.put(edits.FREELDR, edits.install_freeldr(tree.read(edits.FREELDR)))
	tree.put(edits.TXTSETUP, edits.install_txtsetup(tree.read(edits.TXTSETUP)))


def _write_stage(stage: Path, name: str, data: bytes) -> None:
	target = stage / name
	target.parent.mkdir(parents=True, exist_ok=True)
	target.write_bytes(data)


def build(
	remix_dir: str | Path,
	kit: str | Path,
	stage: str | Path,
	install_cd: bool = False,
	events: Events | None = None,
	work: Path | None = None,
) -> BuildResult:
	"""Build the remix disc of `remix_dir` on the base kit `kit` into `stage`, with `events` if given. `work` is the work folder (default
	`$REMIX_WORK`)."""
	remix_dir, stage, kit = Path(remix_dir), Path(stage), Path(kit)
	work = resolve_work(None) if work is None else Path(work)
	run = _Run(events)
	stage.mkdir(parents=True, exist_ok=True)
	scratch_root = Path(tempfile.mkdtemp(prefix="remix-iso-", dir=ensure(work, "stage")))
	try:
		return _build(remix_dir, kit, stage, install_cd, run, work, scratch_root)
	finally:
		isoread.remove_tree(scratch_root)


def _build(remix_dir: Path, kit: Path, stage: Path, install_cd: bool, run: _Run, work: Path, scratch: Path) -> BuildResult:
	# 1. folder
	run.stage("folder")
	kit_recipe = recipe.load_kit(kit)
	resolved = recipe.load(remix_dir, kit_recipe)  # a refused key stops the build here, as `key.unsupported` or `key.invalid`
	lockfile.check(remix_dir, kit_recipe)
	lock_sha = sha256_file(remix_dir / lockfile.NAME)

	# 2. base
	run.stage("base")
	opened = kitmod.open(kit)
	if opened.json["kind"] != kitmod.KIND:
		raise EngineError("base.kind", f"the kit is for {opened.json['kind']!r}, not {kitmod.KIND!r}", subject=str(kit))
	iso = _check_base(resolved, opened.json, remix_dir, ensure(scratch, "probe"))
	token = firstlogon.nonce(lock_sha, opened.sha256)

	# 3. extract
	run.stage("extract")
	cached, _document = kitmod.extract_disc(iso, work, opened.json["iso"]["sha256"])
	root = scratch / "tree"
	_copy_tree(cached, root)
	guard = {entry["path"]: entry["sha256"] for entry in opened.disc_tree["files"]}
	listing = _guard(root, opened.disc_tree, run)
	base_files = dict(listing)
	tree = _Tree(root, listing, guard)

	# 4. cabinet
	run.stage("cabinet")
	inventory_doc = inventory.with_remix(opened.inventory, resolved)
	for warning in inventory.warnings(inventory_doc):
		run.warning(warning["code"], warning["text"], warning["subject"])
	readme = notices.render_readme(resolved, opened.json)
	changes = notices.render_changes(resolved)
	notice_files = {"REMIX-README.txt": readme, "REMIX-CHANGES.txt": changes}
	for name in notice_files:
		if name in tree.files:
			raise EngineError("guard.mismatch", f"the base disc already has {name}", subject=name)
	texts = planmod.licence_texts(resolved)
	plan = planmod.build(resolved, opened, root, notice_files, token)
	for path in resolved.value("trim.files"):
		run.warning("WARN-TRIM-PATH", f"{path} is left off outside the named groups, which is not tested: boot the remix and look", path)
	testcd_plan = plan if plan.script is not None else planmod.build(resolved, opened, root, notice_files, token, force_script=True)
	_cabinet(tree, plan, texts, scratch / "cab", theme_unattend=True)
	for name, data in notice_files.items():
		tree.put(name, data)

	# 5. live
	run.stage("live")
	_live(tree, plan, run)

	# 6. iso
	run.stage("iso")
	_boot_names(tree, resolved)
	edits.check_no_answers(root)
	writer = isowrite.detect_writer()
	log("remix-iso", f"writing with {writer.identity}")
	name = disc_name(resolved.value("remix.title"))
	publisher = opened.json["iso"]["publisher"]
	volume = resolved.value("iso.volume")
	cd_tree = tree.fork(scratch / "tree-cd") if install_cd else None
	disc_files = dict(tree.files)
	out = isowrite.write_iso(root, stage / f"{name}.iso", scratch / "iso", writer, EPOCH, volume, publisher, tree.files)
	run.progress("iso", out.stat().st_size, out.stat().st_size)
	if run.events:
		run.events.artefact("iso", out.name, sha256_file(out))
	cd_out = None
	if cd_tree is not None:
		_install_cd(cd_tree, testcd_plan, texts, resolved, scratch / "cab-cd", plan.script is not None)
		cd_out = isowrite.write_iso(
			cd_tree.root, stage / f"{name}.install-cd.iso", scratch / "iso-cd", writer, EPOCH, volume, publisher, cd_tree.files
		)
		if run.events:
			run.events.artefact("iso", cd_out.name, sha256_file(cd_out))

	# 7. licences
	run.stage("licences")
	_write_stage(stage, "inventory.json", canonical.dumps_bytes(inventory_doc))
	_write_stage(stage, "REMIX-README.txt", readme)
	_write_stage(stage, "REMIX-CHANGES.txt", changes)
	_write_stage(stage, "SOURCE.txt", notices.render_source(resolved, opened.json, inventory_doc, opened.sources["sources"]))
	_write_stage(stage, "CREDITS.txt", notices.render_credits(resolved, inventory_doc, opened.base))
	licences = stage / "LICENSES"
	if licences.exists():
		shutil.rmtree(licences)
	licences.mkdir(parents=True)
	for notice, data in opened.notices.items():
		if notice.startswith("LICENSES/"):
			_write_stage(stage, notice, data)
	for text_name, data in texts.items():
		_write_stage(stage, f"LICENSES/{text_name}", data)
	manifest = payload.manifest(
		kit_json=opened.json,
		kit_sha256=opened.sha256,
		title=resolved.value("remix.title"),
		remix_sha256=resolved.sha256(),
		lock_sha256=lock_sha,
		plan=plan,
		testcd_only=testcd_plan.testcd_only,
		base_files=base_files,
		disc_files=disc_files,
	)
	payload_path = stage / f"{name}.payload.json"
	canonical.write(payload_path, manifest)
	if run.events:
		run.events.artefact("payload", payload_path.name, sha256_file(payload_path))
		run.events.done("built")
	return BuildResult(out, cd_out, payload_path, token, name, writer.identity)
