# The trim on the real fork disc (`afterglow-19688d0.iso`) and its kit: every line a group names exists in the base exactly once, every
# group and the compact profile resolve and audit clean, the trimmed disc is written and read back, and the time and size budgets hold.
# Marked `disc`: needs the disc and its kit (REMIX_TRIM_ISO, REMIX_TRIM_KIT).
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import os
import shutil
import time
from pathlib import Path

import pytest

from remix_engine import isoread, kit, lockfile, recipe
from remix_engine.commands import remix_iso
from remix_engine.inf import InfFile
from remix_engine.trim import apply as trimapply
from remix_engine.trim import data as trimdata
from remix_engine.trim import resolve
from remix_engine.trim.resolve import Inputs

pytestmark = pytest.mark.disc

ISO = Path(os.environ.get("REMIX_TRIM_ISO", "/mnt/games/scratch/remix-builder/base/afterglow-19688d0.iso"))
KIT = Path(os.environ.get("REMIX_TRIM_KIT", "/mnt/games/scratch/remix-builder/kits/afterglow-19688d0-kit.tar"))
SCRATCH = Path(os.environ.get("REMIX_SCRATCH", "/mnt/games/scratch/remix-builder/wp-14a/test-work"))
DATA = trimdata.load()
BASE_SIZE = 434_110_464
APPLY_BUDGET_SECONDS = 10
ROOT = Path(__file__).resolve().parents[2]


@pytest.fixture(scope="module")
def disc():
	if not ISO.is_file() or not KIT.is_file():
		pytest.skip(f"the trim disc and kit are not at {ISO} and {KIT}")
	work = SCRATCH / "work"
	work.mkdir(parents=True, exist_ok=True)
	opened = kit.open(KIT)
	tree, _ = kit.extract_disc(ISO, work, opened.json["iso"]["sha256"])
	return opened, tree, work


def cabinet_inf(opened, tree, name):
	row = next(item for item in opened.cab_tree["files"] if item["name"] == name)
	from remix_engine.trim import filter as flt

	return InfFile(flt.read_cabinet_file(tree / "i386" / "reactos.cab", name, row))


def test_the_data_was_measured_on_this_disc(disc):
	opened, _, _ = disc
	assert DATA.measured_on == opened.json["iso"]["sha256"]


def test_every_file_a_group_names_is_a_source_entry_exactly_once(disc):
	opened, _, _ = disc
	rows = [(row["name"].casefold(), row["dir_id"]) for row in opened.cab_tree["files"]]
	for group in DATA.groups.values():
		for entry in group.files:
			assert rows.count(entry.key) == 1, f"{group.id}: {entry.text()}"


def test_every_registry_and_syssetup_line_a_group_names_is_in_the_base_exactly_once(disc):
	opened, tree, _ = disc
	registry = [text for text, _ in InfFile((tree / "i386/registry.inf").read_bytes()).lines]
	syssetup = [text for text, _ in cabinet_inf(opened, tree, "syssetup.inf").lines]
	for group in DATA.groups.values():
		for line in group.registry:
			assert registry.count(line) == 1, f"{group.id}: {line}"
		for line in group.syssetup:
			assert syssetup.count(line) == 1, f"{group.id}: {line}"


def test_every_shortcut_line_a_group_names_is_in_its_section_exactly_once(disc):
	opened, tree, _ = disc
	for group in DATA.groups.values():
		for item in group.shortcuts:
			inf = cabinet_inf(opened, tree, item.inf)
			assert inf.section_lines(item.section).count(item.line) == 1, f"{group.id}: {item.line}"
		for folder in group.shortcut_folders:
			assert cabinet_inf(opened, tree, folder.inf).section_lines("ShortcutFolders").count(folder.line) == 1, (
				f"{group.id}: {folder.line}"
			)


def test_the_base_has_no_shortcut_folder_without_a_shortcut(disc):
	from remix_engine.trim import filter as flt
	from remix_engine.trim.apply import CABINET_INFS

	opened, tree, _ = disc
	infs = {name: cabinet_inf(opened, tree, name) for name in CABINET_INFS}
	assert flt.empty_folder_lines(infs) == []


def selection_for(opened, **kwargs):
	kit_recipe = recipe.load_kit(KIT)
	return resolve.select(
		Inputs(**{"profile": "full", "remove": (), "keep": (), "files": (), "tour": "autostart", "target": "v86", **kwargs}), kit_recipe
	)


@pytest.mark.parametrize("group_id", sorted(DATA.groups))
def test_each_group_resolves_and_audits_clean_alone(disc, group_id):
	opened, tree, _ = disc
	selection = selection_for(
		opened, remove=[group_id] if DATA.groups[group_id].user else (), tour="off" if group_id == "porchlight" else "autostart"
	)
	assert group_id in selection.groups
	applied = trimapply.apply(selection, opened, tree)
	trimapply.audit(applied, opened, tree)
	assert len(applied.removed) == len(DATA.groups[group_id].files)


def test_compact_and_everything_together_resolve_and_audit_clean_inside_the_time_budget(disc):
	opened, tree, _ = disc
	for kwargs in ({"profile": "compact"}, {"profile": "compact", "remove": list(DATA.user_groups()), "tour": "off"}):
		started = time.monotonic()
		selection = selection_for(opened, **kwargs)
		applied = trimapply.apply(selection, opened, tree)
		trimapply.audit(applied, opened, tree)
		assert time.monotonic() - started < APPLY_BUDGET_SECONDS
		assert len(applied.removed) == len(selection.entries)


def make_remix(work: Path, name: str, text: str) -> Path:
	folder = SCRATCH / "remixes" / name
	if folder.exists():
		shutil.rmtree(folder)
	(folder / ".remix").mkdir(parents=True)
	(folder / ".remix" / "owned").write_text("owned\n")
	sha = kit.open(KIT).json["iso"]["sha256"]
	(folder / "remix.toml").write_text(
		f'[recipe]\nextends = "base:afterglow"\n\n[base]\nkind = "afterglow-fork"\niso_path = "{ISO}"\niso_sha256 = "{sha}"\n\n'
		f'[remix]\ntitle = "Trim {name}"\n{text}\n'
	)
	lockfile.write(folder, recipe.load_kit(KIT), work)
	return folder


def test_the_compact_disc_is_written_read_back_the_same_size_and_lists_its_groups(disc):
	_, _, work = disc
	folder = make_remix(work, "compact", 'target = "v86"\n\n[trim]\nprofile = "compact"')
	stage = SCRATCH / "out" / "compact"
	if stage.exists():
		shutil.rmtree(stage)
	started = time.monotonic()
	result = remix_iso.build(folder, KIT, stage, install_cd=True, work=work)
	seconds = time.monotonic() - started
	try:
		assert abs(result.iso.stat().st_size - BASE_SIZE) < 1_000_000 and seconds < 240
		assert isoread.read_primary_tree(result.iso)
		changes = (stage / "REMIX-CHANGES.txt").read_text()
		assert "Left off the installed system" in changes and "Games: " in changes
		payload = json.loads(result.payload.read_text())
		assert len(payload["install"]["trim"]["removed"]) == 66
		assert {item["path"] for item in payload["disc"]["changed"]} >= {"i386/reactos.inf", "i386/registry.inf"}
	finally:
		shutil.rmtree(stage, ignore_errors=True)


def test_the_identity_remix_does_not_enter_the_trim_stage(disc):
	opened, tree, work = disc
	from remix_engine.delta import plan as planmod

	folder = make_remix(work, "identity", "")
	resolved = recipe.load(folder, recipe.load_kit(KIT))
	started = time.monotonic()
	selection = resolve.selection_of(resolved)
	assert not selection and time.monotonic() - started < 0.5
	assert planmod.trimapply is trimapply
