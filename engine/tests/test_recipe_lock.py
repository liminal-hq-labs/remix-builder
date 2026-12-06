# Tests for `lock`: the same folder locks to the same bytes twice, touching one file changes exactly its entry, `--check` names the
# drift, the lock goes through `safepaths`, and a remix with 50 files locks quickly.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import shutil
import time
from pathlib import Path

import pytest

from remix_engine import cli, lockfile, recipe
from remix_engine.errors import EngineError
from test_recipe_support import FIXTURES, make_kit, make_remix


@pytest.fixture
def sunset(tmp_path):
	remix = tmp_path / "sunset"
	shutil.copytree(FIXTURES / "remixes" / "sunset", remix)
	return remix


@pytest.fixture
def kit(tmp_path):
	return recipe.load_kit(FIXTURES / "kit-min")


def write(folder, kit, tmp_path):
	return lockfile.write(folder, kit, tmp_path / "work")


def test_the_lock_has_the_shape_of_interfaces_md(sunset, kit, tmp_path):
	path = write(sunset, kit, tmp_path)
	document = json.loads(path.read_text())
	assert path == sunset.resolve() / "remix.lock.json" and path.read_text().endswith("}\n")
	assert set(document) == {
		"schema",
		"engine",
		"base",
		"remix",
		"keys",
		"files",
		"wallpapers",
		"reg_files",
		"shortcuts",
		"components",
		"sources",
	}
	assert document["base"] == {
		"kind": "afterglow-fork",
		"iso_sha256": "832958e5f0b917b63de18b9d5f959289258383d7228111bced09c40b7080bdde",
		"iso_size": 432013312,
		"kit_sha256": kit.sha256,
		"fork_commit": "65534646eb6cc9f537c4d5b64d4a4278086bc17d",
	}
	assert document["keys"]["appearance.scheme"] == "ember" and "install.computer_name" not in document["keys"]
	assert "remix.title" not in document["keys"] and len(document["remix"]["sha256"]) == 64
	assert document["files"][0]["source"] == "files/Quill/QUILL32.EXE" and document["files"][0]["size"] == 22
	assert document["wallpapers"][0]["original"] == "wallpapers/lake.jpg" and len(document["wallpapers"][0]["original_sha256"]) == 64
	assert document["reg_files"][0]["source"] == "reg/quill-errors.reg"
	assert document["components"] == [
		{
			"id": "quill",
			"licence_files": [{"source": "licences/quill/LICENSE-MIT", "sha256": document["components"][0]["licence_files"][0]["sha256"]}],
		}
	]


def test_the_same_folder_locks_to_the_same_bytes_twice(sunset, kit, tmp_path):
	first = write(sunset, kit, tmp_path).read_bytes()
	second = write(sunset, kit, tmp_path).read_bytes()
	assert first == second
	copy = tmp_path / "copy"
	shutil.copytree(sunset, copy)
	assert write(copy, kit, tmp_path).read_bytes() == first
	assert sorted(path.name for path in sunset.iterdir()) == [
		".remix",
		"files",
		"licences",
		"reg",
		"remix.lock.json",
		"remix.toml",
		"wallpapers",
	]


@pytest.mark.parametrize("name", ["files/Quill/QUILL32.EXE", "reg/quill-errors.reg", "wallpapers/lake.jpg", "licences/quill/LICENSE-MIT"])
def test_touching_one_file_changes_exactly_its_entry(sunset, kit, tmp_path, name):
	before = json.loads(write(sunset, kit, tmp_path).read_text())
	with (sunset / name).open("ab") as handle:
		handle.write(b"changed\n")
	after = json.loads(write(sunset, kit, tmp_path).read_text())
	changed = [key for key in before if before[key] != after[key]]
	assert len(changed) == 1 and changed[0] in {"files", "reg_files", "wallpapers", "components"}
	old = {json.dumps(item, sort_keys=True) for item in before[changed[0]]}
	new = {json.dumps(item, sort_keys=True) for item in after[changed[0]]}
	assert len(old - new) == 1 == len(new - old) and name in next(iter(new - old))


def test_touching_the_recipe_changes_the_remix_sum_and_the_keys(sunset, kit, tmp_path):
	before = json.loads(write(sunset, kit, tmp_path).read_text())
	text = (sunset / "remix.toml").read_text().replace('scheme = "ember"', 'scheme = "aurora"')
	(sunset / "remix.toml").write_text(text)
	after = json.loads(write(sunset, kit, tmp_path).read_text())
	assert {key for key in before if before[key] != after[key]} == {"remix", "keys"}
	assert after["keys"]["appearance.scheme"] == "aurora"


def test_check_passes_then_names_the_drift(sunset, kit, tmp_path):
	write(sunset, kit, tmp_path)
	lockfile.check(sunset, kit)
	with (sunset / "files/Quill/QUILL32.EXE").open("ab") as handle:
		handle.write(b"x")
	with pytest.raises(EngineError) as drift:
		lockfile.check(sunset, kit)
	assert drift.value.code == "lock.drift" and "files[files/Quill/QUILL32.EXE].sha256" in drift.value.message
	write(sunset, kit, tmp_path)
	(sunset / "remix.toml").write_text((sunset / "remix.toml").read_text().replace("fit =", "# fit =").replace('"fit"', '"tile"'))
	with pytest.raises(EngineError) as moved:
		lockfile.check(sunset, kit)
	assert "keys.wallpapers.fit" in moved.value.message


def test_check_names_a_missing_lock_a_bad_lock_and_a_new_kit(sunset, kit, tmp_path):
	with pytest.raises(EngineError) as none:
		lockfile.check(sunset, kit)
	assert none.value.code == "file.missing"
	(sunset / "remix.lock.json").write_text("{")
	with pytest.raises(EngineError) as broken:
		lockfile.check(sunset, kit)
	assert broken.value.code == "lock.drift"
	write(sunset, kit, tmp_path)
	other = make_kit(tmp_path / "other", commit="deadbeef")
	with pytest.raises(EngineError) as moved:
		lockfile.check(sunset, recipe.load_kit(other))
	assert "base.fork_commit" in moved.value.message


def test_check_names_a_file_added_or_removed(sunset, kit, tmp_path):
	write(sunset, kit, tmp_path)
	(sunset / "files/extra.txt").write_text("more")
	text = (sunset / "remix.toml").read_text() + '\n[[files]]\nsource = "files/extra.txt"\ndestination = "C:\\\\extra.txt"\n'
	(sunset / "remix.toml").write_text(text)
	with pytest.raises(EngineError) as added:
		lockfile.check(sunset, kit)
	assert "files[files/extra.txt] is in the remix but not in the lock" in added.value.message


def test_a_refused_recipe_is_not_locked(sunset, kit, tmp_path):
	(sunset / "remix.toml").write_text((sunset / "remix.toml").read_text().replace("icon_size = 24", "icon_size = 99"))
	with pytest.raises(EngineError) as refused:
		write(sunset, kit, tmp_path)
	assert refused.value.subject == "desktop.icon_size" and not (sunset / "remix.lock.json").exists()


def test_the_lock_is_written_only_in_an_owned_remix_folder(sunset, kit, tmp_path):
	(sunset / ".remix" / "owned").unlink()
	with pytest.raises(EngineError) as refused:
		write(sunset, kit, tmp_path)
	assert refused.value.code == "folder.unsafe" and not (sunset / "remix.lock.json").exists()


def test_the_lock_is_refused_inside_the_work_folder(tmp_path, kit):
	work = tmp_path / "work"
	remix = make_remix(work / "remix")
	with pytest.raises(EngineError) as refused:
		lockfile.write(remix, kit, work)
	assert refused.value.code == "folder.unsafe"


def test_the_lock_replaces_an_old_lock_and_leaves_no_litter(sunset, kit, tmp_path):
	(sunset / "remix.lock.json").write_text("old")
	write(sunset, kit, tmp_path)
	assert json.loads((sunset / "remix.lock.json").read_text())["schema"] == 1
	assert not [path for path in sunset.iterdir() if path.name.startswith(".remix.lock")]


def test_without_a_kit_the_lock_pins_what_the_recipe_says(tmp_path):
	remix = make_remix(tmp_path / "plain", {"base.kit_sha256": "b" * 64})
	document = lockfile.build(remix, None)
	assert document["base"]["kit_sha256"] == "b" * 64 and document["base"]["fork_commit"] is None and document["base"]["iso_size"] is None


def test_sources_are_pinned_from_the_kit(tmp_path):
	kit_dir = make_kit(tmp_path / "kit")
	entry = {"id": "reactos", "url": "https://example.invalid/r.tar", "sha256": "c" * 64, "size": 7}
	(kit_dir / "sources.json").write_text(json.dumps({"schema": 1, "sources": [entry]}))
	remix = make_remix(tmp_path / "plain", {"sources.include": ["reactos"]})
	assert lockfile.build(remix, recipe.load_kit(kit_dir))["sources"] == [{k: entry[k] for k in ("id", "url", "sha256", "size")}]


def test_the_lock_command_writes_and_checks(sunset, tmp_path, capsys):
	argv = ["--work", str(tmp_path / "work"), "lock", "--dir", str(sunset), "--kit", str(FIXTURES / "kit-min")]
	assert cli.main(argv) == 0 and (sunset / "remix.lock.json").is_file()
	assert cli.main([*argv, "--check"]) == 0
	(sunset / "reg/quill-errors.reg").write_bytes(b"changed")
	capsys.readouterr()
	assert cli.main([*argv, "--check"]) == 1
	err = capsys.readouterr().err
	assert "drifted" in err and "reg_files[reg/quill-errors.reg].sha256" in err and "[lock.drift]" in err


def test_a_remix_of_fifty_files_locks_and_explains_quickly(tmp_path, kit):
	files = {f"files/f{index:02}.bin": bytes([index]) * 50_000 for index in range(50)}
	rows = [{"source": name, "destination": f"C:\\ReactOS\\{Path(name).name}"} for name in files]
	remix = make_remix(tmp_path / "big", tables={"files": rows}, files=files)
	started = time.perf_counter()
	lockfile.write(remix, kit, tmp_path / "work")
	lockfile.check(remix, kit)
	recipe.load(remix, kit).changed()
	assert time.perf_counter() - started < 2
