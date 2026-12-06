# Tests for the command table: every stub exits 1 with its package, `--help` lists every command, a usage error exits 2, and the
# work folder is chosen and refused as INTERFACES.md says.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import subprocess
import sys
from pathlib import Path

import pytest

from remix_engine import cli
from remix_engine.errors import EngineError
from remix_engine.work import DEFAULT_WORK, resolve_work

STUBS: dict[str, str] = {}  # no command is a stub now: remix-image landed with WP-RMX-15
SRC = Path(__file__).resolve().parent.parent / "src"


@pytest.mark.parametrize(("name", "package"), STUBS.items())
def test_every_stub_exits_1_naming_its_package(name, package, capsys):
	assert cli.main([name, "--dir", "x", "--out", "y", "--json"]) == 1
	assert capsys.readouterr().err == f"remix-engine {name}: not built yet ({package})\n"


def test_help_lists_every_command(capsys):
	with pytest.raises(SystemExit) as done:
		cli.main(["--help"])
	assert done.value.code == 0
	out = capsys.readouterr().out
	for name in ("probe", "doctor", "schema", "explain", "lock", "inventory", "kit", "remix-iso", "remix-verify", "remix-image", *STUBS):
		assert name in out


def test_usage_errors_exit_2(capsys):
	for argv in ([], ["nope"], ["probe"], ["probe", "a.iso", "--bogus"], ["doctor", "extra"]):
		with pytest.raises(SystemExit) as done:
			cli.main(argv)
		assert done.value.code == 2


def test_version(capsys):
	with pytest.raises(SystemExit) as done:
		cli.main(["--version"])
	assert done.value.code == 0 and capsys.readouterr().out == "remix-engine 0.1.0 (unknown)\n"


def test_it_runs_as_a_module_from_src():
	done = subprocess.run([sys.executable, "-m", "remix_engine", "--version"], cwd=SRC, capture_output=True, text=True, check=False)
	assert done.returncode == 0 and done.stdout == "remix-engine 0.1.0 (unknown)\n"


def test_the_work_folder_comes_from_the_option_then_the_environment_then_the_default(tmp_path, monkeypatch):
	monkeypatch.delenv("REMIX_WORK", raising=False)
	assert resolve_work() == DEFAULT_WORK.resolve()
	monkeypatch.setenv("REMIX_WORK", str(tmp_path / "env"))
	assert resolve_work() == (tmp_path / "env").resolve()
	assert resolve_work(str(tmp_path / "arg")) == (tmp_path / "arg").resolve()


def test_the_work_folder_is_refused_inside_a_git_checkout_or_a_remix_folder(tmp_path):
	(tmp_path / "repo" / ".git").mkdir(parents=True)
	(tmp_path / "remix" / ".remix").mkdir(parents=True)
	(tmp_path / "remix" / ".remix" / "owned").write_text("")
	for inside in (tmp_path / "repo" / "work", tmp_path / "repo", tmp_path / "remix" / "work"):
		with pytest.raises(EngineError) as refused:
			resolve_work(str(inside))
		assert refused.value.code == "folder.unsafe"


def test_doctor_reports_tools_and_exits_by_what_a_build_needs(tmp_path, capsys, monkeypatch):
	from remix_engine.commands import doctor

	assert cli.main(["--work", str(tmp_path / "w"), "doctor", "--json"]) in (0, 1)
	document = json.loads(capsys.readouterr().out)
	assert document["schema"] == 1 and {"tools", "kvm", "work", "memory"} <= set(document)
	assert {t["name"] for t in document["tools"]} >= {"python3", "xorriso", "gcab", "cabextract", "mcopy", "qemu-system-i386", "zstd"}
	assert all({"name", "path", "version", "ok"} == set(t) for t in document["tools"])
	assert document["work"]["free_bytes"] > 0
	monkeypatch.setattr(doctor.shutil, "which", lambda name: None)
	assert cli.main(["--work", str(tmp_path / "w"), "doctor"]) == 1
	assert "missing xorriso, gcab, cabextract, mkisofs or genisoimage" in capsys.readouterr().err


def test_memory_max_is_accepted_before_the_command_and_sets_the_soft_limit(tmp_path, capsys):
	import resource

	before = resource.getrlimit(resource.RLIMIT_AS)
	try:
		assert cli.main(["--work", str(tmp_path / "w"), "--memory-max", "3500000000", "schema", "--json"]) == 0
		assert resource.getrlimit(resource.RLIMIT_AS)[0] == (
			3500000000 if before[1] == resource.RLIM_INFINITY else min(3500000000, before[1])
		)
		assert resource.getrlimit(resource.RLIMIT_AS)[1] == before[1]
	finally:
		resource.setrlimit(resource.RLIMIT_AS, before)
	capsys.readouterr()


def test_memory_max_must_be_a_positive_number(capsys):
	for bad in ("0", "-5", "lots"):
		with pytest.raises(SystemExit) as done:
			cli.main(["--memory-max", bad, "schema", "--json"])
		assert done.value.code == 2


def test_the_cap_reaches_a_child_and_a_lifted_child_does_not_carry_it(tmp_path):
	probe = "import resource; print(resource.getrlimit(resource.RLIMIT_AS)[0])"
	code = (
		"import subprocess, sys; from remix_engine import memory; memory.apply_limit(3000000000); "
		f"print(subprocess.run([sys.executable, '-c', {probe!r}], capture_output=True, text=True).stdout.strip()); "
		f"print(subprocess.run([sys.executable, '-c', {probe!r}], capture_output=True, text=True, "
		"preexec_fn=memory.lift_limit).stdout.strip())"
	)
	done = subprocess.run([sys.executable, "-c", code], cwd=SRC, capture_output=True, text=True, check=False)
	capped, lifted = done.stdout.split()
	assert int(capped) <= 3000000000 and int(lifted) != int(capped)
