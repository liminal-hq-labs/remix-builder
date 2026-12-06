# The zipapp build: reproducible bytes, the generated `_build.py`, `--version`, `doctor`'s mode, and the data files inside the archive.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tomllib
import zipfile
from pathlib import Path

import pytest

from remix_engine import VERSION_LINE, __version__
from remix_engine.commands import doctor

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts" / "build-engine.sh"
SOURCE = ROOT / "engine" / "src"
GIT_COMMIT = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "HEAD"], capture_output=True, text=True, check=False).stdout.strip()

pytestmark = pytest.mark.skipif(shutil.which("bash") is None, reason="needs bash")


def build(out: Path, **environment) -> Path:
	subprocess.run(["bash", str(SCRIPT), str(out)], check=True, capture_output=True, env={**os.environ, **environment})
	return out / "remix-engine.pyz"


def run(pyz: Path, *argv: str, cwd: Path | None = None) -> subprocess.CompletedProcess:
	"""Runs the way `remix` does: `python3 -P -m remix_engine` with the archive on `PYTHONPATH`."""
	environment = {**os.environ, "PYTHONPATH": str(pyz), "PYTHONDONTWRITEBYTECODE": "1", "PYTHONUTF8": "1"}
	return subprocess.run([sys.executable, "-P", "-m", "remix_engine", *argv], capture_output=True, text=True, env=environment, cwd=cwd)


@pytest.fixture(scope="module")
def pyz(tmp_path_factory):
	return build(tmp_path_factory.mktemp("engine-a"))


def test_the_fallback_names_an_unknown_commit_and_the_version_matches_the_other_files():
	assert VERSION_LINE.startswith(f"remix-engine {__version__} (")
	assert tomllib.loads((ROOT / "engine.toml").read_text())["engine"]["version"] == __version__
	assert tomllib.loads((ROOT / "engine" / "pyproject.toml").read_text())["project"]["version"] == __version__
	assert not (SOURCE / "remix_engine" / "_build.py").exists()


def test_two_builds_give_the_same_bytes_whatever_the_umask_zone_and_folder(pyz, tmp_path):
	other = tmp_path / "b"
	previous = os.umask(0o077)
	try:
		second = build(other, TZ="Pacific/Auckland")
	finally:
		os.umask(previous)
	assert second.read_bytes() == pyz.read_bytes()
	assert (other / "remix-engine.pyz.sha256").read_text() == f"{hashlib.sha256(pyz.read_bytes()).hexdigest()}  remix-engine.pyz\n"


def test_the_archive_is_sorted_dated_1980_and_holds_no_bytecode(pyz):
	assert pyz.read_bytes().startswith(b"#!/usr/bin/env python3\n")
	assert pyz.stat().st_size < 1_000_000
	with zipfile.ZipFile(pyz) as archive:
		infos = archive.infolist()
		names = [info.filename for info in infos]
		rest = [name for name in names if name != "__main__.py"]
		assert rest == sorted(rest)
		assert {info.date_time for info in infos} == {(1980, 1, 1, 0, 0, 0)}
		assert not [name for name in names if "__pycache__" in name or name.endswith(".pyc")]
		assert {"remix_engine/_build.py", "remix_engine/data/fork-components.toml", "remix_engine/schema.py"} <= set(names)
		generated = archive.read("remix_engine/_build.py").decode()
	assert f"VERSION = {__version__!r}" in generated and "xorriso" in generated


def test_version_names_the_commit(pyz, tmp_path):
	done = run(pyz, "--version", cwd=tmp_path)
	assert done.returncode == 0 and done.stdout == f"remix-engine {__version__} ({GIT_COMMIT or 'unknown'})\n"


def test_doctor_says_zipapp_or_checkout(pyz, tmp_path):
	archive = json.loads(run(pyz, "--work", str(tmp_path / "w"), "doctor", "--json").stdout)["engine"]
	assert archive == {"version": __version__, "commit": GIT_COMMIT or "unknown", "mode": "zipapp"}
	checkout = subprocess.run(
		[sys.executable, "-P", "-m", "remix_engine", "--work", str(tmp_path / "w"), "doctor", "--json"],
		capture_output=True,
		text=True,
		env={**os.environ, "PYTHONPATH": str(SOURCE)},
	)
	assert json.loads(checkout.stdout)["engine"] == {"version": __version__, "commit": "unknown", "mode": "checkout"}


def test_doctor_warns_on_a_different_tool_version_and_not_on_a_matching_one():
	tools = [
		{"name": "xorriso", "version": "1.5.6", "ok": True},
		{"name": "gcab", "version": "1.6", "ok": True},
		{"name": "mcopy", "version": "4.0.50", "ok": True},
		{"name": "zstd", "version": None, "ok": False},
	]
	pins = {"xorriso": "1.5.8", "gcab": "1.6", "mtools": "4", "zstd": "1.5.7"}
	assert doctor.differences(tools, pins) == ["xorriso 1.5.6 differs from the tested 1.5.8"]
	assert doctor.pinned_tools()["xorriso"] == tomllib.loads((ROOT / "engine.toml").read_text())["tools"]["xorriso"]


def test_the_data_files_inside_the_archive_are_read_by_kit_and_inventory(pyz, synthetic_iso, tmp_path):
	"""`kit` and `inventory` read `data/fork-components.toml`; the archive's answer equals the checkout's."""
	results = {}
	for name, root in (("pyz", pyz), ("checkout", SOURCE)):
		out = tmp_path / name
		out.mkdir()
		work = str(out / "work")
		environment = {**os.environ, "PYTHONPATH": str(root)}
		for argv in (
			["kit", "--iso", str(synthetic_iso), "--out", str(out / "kit.tar")],
			["inventory", "--kit", str(out / "kit.tar"), "--out", str(out / "inv.json")],
		):
			done = subprocess.run(
				[sys.executable, "-P", "-m", "remix_engine", "--work", work, *argv], capture_output=True, text=True, env=environment
			)
			assert done.returncode == 0, done.stderr
		results[name] = (out / "inv.json").read_bytes()
	assert results["pyz"] == results["checkout"]
	table = subprocess.run(
		[sys.executable, "-P", "-c", "from remix_engine import inventory; print(len(inventory.load_table()))"],
		capture_output=True,
		text=True,
		env={**os.environ, "PYTHONPATH": str(pyz)},
	)
	assert table.returncode == 0 and int(table.stdout) > 0, table.stderr


def test_the_archive_protects_itself_and_not_the_folders_around_it(pyz, tmp_path):
	"""A checkout protects its repository; a zipapp protects its own file, so an output beside or above it is fine."""
	script = (
		"from pathlib import Path; from remix_engine import safepaths; from remix_engine.image import build; import sys; "
		"print(safepaths.REPO); out = Path(sys.argv[1]); safepaths.validate_output(out, [], Path(sys.argv[2]), 'dir'); "
		"print(build.engine_commit())"
	)
	home = tmp_path / "home"
	(home / ".git").mkdir(parents=True)
	(home / "bin").mkdir()
	shutil.copy(pyz, home / "bin" / "remix-engine.pyz")
	archive = home / "bin" / "remix-engine.pyz"
	done = subprocess.run(
		[sys.executable, "-P", "-c", script, str(home / "out"), str(tmp_path / "work")],
		capture_output=True,
		text=True,
		env={**os.environ, "PYTHONPATH": str(archive)},
	)
	assert done.returncode == 0, done.stderr
	assert done.stdout.splitlines() == [str(archive), GIT_COMMIT]
