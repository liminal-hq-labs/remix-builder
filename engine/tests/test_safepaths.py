# Tests for safe outputs: refused paths, ownership, staging, promotion and recovery. Ported from reactos-liminal's `test_safe_outputs.py`
# without the golden-disk cases, which belong to `rl`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import os
import shutil
from pathlib import Path

import pytest

from remix_engine import safepaths
from remix_engine.safepaths import MARKER, StagedOutput, UnsafePathError, mark_owned_file, validate_output


def tree(folder: Path) -> dict[str, bytes]:
	return {str(p.relative_to(folder)): p.read_bytes() for p in sorted(folder.rglob("*")) if p.is_file()}


@pytest.fixture
def work(tmp_path):
	path = tmp_path / "work"
	path.mkdir()
	return path


def test_the_same_path_is_refused(tmp_path, work):
	source = tmp_path / "in.iso"
	source.write_bytes(b"x")
	with pytest.raises(UnsafePathError, match="same path"):
		validate_output(source, [source], work, "file")


def test_an_output_that_holds_the_input_or_sits_inside_it_is_refused(tmp_path, work):
	holder = tmp_path / "holder"
	source = holder / "in"
	source.mkdir(parents=True)
	with pytest.raises(UnsafePathError, match="overlap"):
		validate_output(holder, [source], work, "dir")
	with pytest.raises(UnsafePathError, match="overlap"):
		validate_output(source / "out", [source], work, "dir")


def test_an_output_may_sit_inside_a_folder_named_as_its_holder(tmp_path, work):
	remix = tmp_path / "remix"
	stage = remix / ".out.rmx-stage-x"
	stage.mkdir(parents=True)
	holders = [remix, stage]
	assert validate_output(stage / "v86", [remix, stage], work, "dir", may_hold_output=holders) == (stage / "v86").resolve()
	for out in (stage, remix):  # the holder itself, or a folder holding it, is still refused
		with pytest.raises(UnsafePathError, match="overlap|same path"):
			validate_output(out, [remix, stage], work, "dir", may_hold_output=holders)
	with pytest.raises(UnsafePathError, match="overlap"):
		validate_output(stage / "v86", [remix, stage], work, "dir")


def test_the_work_folder_and_the_repository_are_protected(tmp_path, work):
	with pytest.raises(UnsafePathError, match="work folder"):
		validate_output(work, [], work, "dir")
	with pytest.raises(UnsafePathError, match="work folder"):
		validate_output(work / "stage" / "out", [], work, "dir")
	with pytest.raises(UnsafePathError, match="protected path"):
		validate_output(safepaths.REPO / "out", [], work, "dir")


def test_an_unrelated_existing_folder_is_refused_and_kept_until_overwrite(tmp_path, work):
	out = tmp_path / "out"
	out.mkdir()
	(out / "mine.txt").write_text("keep")
	with pytest.raises(UnsafePathError, match="--overwrite"):
		validate_output(out, [], work, "dir")
	assert (out / "mine.txt").read_text() == "keep"
	assert validate_output(out, [], work, "dir", overwrite=True) == out.resolve()
	(out / MARKER).write_text("")
	assert validate_output(out, [], work, "dir") == out.resolve()


def test_an_unowned_file_needs_overwrite_and_an_owned_one_does_not(tmp_path, work):
	out = tmp_path / "remix.iso"
	out.write_bytes(b"old")
	with pytest.raises(UnsafePathError, match="not made by remix-engine"):
		validate_output(out, [], work, "file")
	mark_owned_file(out, tmp_path)
	assert validate_output(out, [], work, "file") == out.resolve()


def test_a_symlink_or_hard_link_to_the_input_is_the_same_file(tmp_path, work):
	source = tmp_path / "in.iso"
	source.write_bytes(b"x")
	(tmp_path / "soft.iso").symlink_to(source)
	with pytest.raises(UnsafePathError, match="same path"):
		validate_output(tmp_path / "soft.iso", [source], work, "file")
	os.link(source, tmp_path / "hard.iso")
	with pytest.raises(UnsafePathError, match="link to the input"):
		validate_output(tmp_path / "hard.iso", [source], work, "file")
	out = tmp_path / "out"
	out.mkdir()
	os.link(source, out / "copy.iso")
	with pytest.raises(UnsafePathError, match="inside the output is a link"):
		validate_output(out, [source], work, "dir", overwrite=True)


def test_promotion_replaces_the_output_and_keeps_the_old_one_when_the_run_fails(tmp_path):
	out = tmp_path / "out"
	out.mkdir()
	(out / "old.txt").write_text("old")
	with pytest.raises(RuntimeError), StagedOutput(out, "dir") as staged:
		(staged.path / "new.txt").write_text("new")
		raise RuntimeError("step failed")
	assert tree(out) == {"old.txt": b"old"}
	assert any(".remix-stage-" in p.name for p in tmp_path.iterdir())  # kept for diagnosis
	with StagedOutput(out, "dir") as staged:
		(staged.path / "new.txt").write_text("new")
		staged.promote()
	assert tree(out) == {"new.txt": b"new"}
	assert not (tmp_path / f".{out.name}.remix-previous").exists()


def test_a_file_is_promoted_with_its_sidecar(tmp_path):
	out = tmp_path / "remix.iso"
	with StagedOutput(out, "file") as staged:
		staged.path.write_bytes(b"iso")
		mark_owned_file(out, staged.stage)
		staged.promote()
	assert out.read_bytes() == b"iso" and (tmp_path / f"remix.iso{MARKER}").is_file()


def test_an_interrupted_promotion_is_rolled_back_at_once(tmp_path, monkeypatch):
	out = tmp_path / "out"
	out.mkdir()
	(out / "old.txt").write_text("old")
	real_rename = os.rename

	def second_rename_fails(src, dst):
		if ".remix-stage-" in Path(src).name:
			raise OSError("interrupted")
		return real_rename(src, dst)

	monkeypatch.setattr(safepaths.os, "rename", second_rename_fails)
	with pytest.raises(OSError, match="interrupted"), StagedOutput(out, "dir") as staged:
		staged.promote()
	assert tree(out) == {"old.txt": b"old"}


def test_a_crash_between_the_two_renames_is_recovered_by_the_next_run(tmp_path):
	out = tmp_path / "out"
	out.mkdir()
	(out / "old.txt").write_text("old")
	previous = tmp_path / f".{out.name}.remix-previous"
	os.rename(out, previous)
	with StagedOutput(out, "dir"):
		assert tree(out) == {"old.txt": b"old"}
	assert not previous.exists()
	shutil.copytree(out, previous)  # a finished promotion whose cleanup was interrupted
	with StagedOutput(out, "dir"):
		pass
	assert tree(out) == {"old.txt": b"old"} and not previous.exists()


def test_a_live_lock_stops_a_second_run_and_a_stale_one_is_taken_over(tmp_path):
	out = tmp_path / "out"
	lock = tmp_path / f".{out.name}.remix-lock"
	lock.write_text(str(os.getpid()))
	with pytest.raises(UnsafePathError, match="another run"):
		StagedOutput(out, "dir").__enter__()
	lock.write_text("999999999")
	with StagedOutput(out, "dir") as staged:
		assert lock.read_text() == str(os.getpid())
		staged.promote()
	assert out.is_dir() and not lock.exists()
