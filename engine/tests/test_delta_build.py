# Tests for the remix disc build on the synthetic disc: the identity remix's exact difference list, the edits to the disc's own files,
# reproducibility, every stage's refusal, the test install CD, the events and the payload manifest.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import json
import os
import subprocess
import sys

import pytest

import fakedisc
from remix_engine import cli, isoread
from remix_engine.commands import remix_iso
from remix_engine.errors import EngineError
from remix_engine.events import Events
from test_delta_support import DEBUG_LINE, Base, disc_files, rewrite_free
from test_kit_support import rewrite

pytestmark = pytest.mark.skipif(not fakedisc.tools_present(), reason="needs mkisofs, gcab and xorriso")

UNCHANGED = {"AFTERGLOW-CHANGES.txt", "README-AFTERGLOW.txt"}


@pytest.fixture(scope="module")
def base(tmp_path_factory):
	return Base(tmp_path_factory.mktemp("delta"))


@pytest.fixture(scope="module")
def identity(base):
	stage = base.stage()
	result = remix_iso.build(base.remix(), base.kit, stage, install_cd=True, work=base.work)
	return result, stage


def base_files(base):
	return disc_files(base.iso)


def test_the_identity_remix_differs_from_the_base_in_exactly_the_documented_files(base, identity):
	result, _ = identity
	before, after = base_files(base), disc_files(result.iso)
	added = sorted(set(after) - set(before))
	changed = sorted(path for path in before if path in after and before[path] != after[path])
	assert added == ["REMIX-CHANGES.txt", "REMIX-README.txt", "i386/remix.cab", "i386/remix.inf", "i386/remixreg.inf"]
	assert changed == ["i386/txtsetup.sif"]
	assert set(before) <= set(after)


def test_txtsetup_gets_two_lines_in_the_right_sections_and_nothing_else(base, identity):
	result, _ = identity
	before = base_files(base)["i386/txtsetup.sif"].decode().split("\r\n")
	after = disc_files(result.iso)["i386/txtsetup.sif"].decode().split("\r\n")
	assert [line for line in after if line not in before] == ["Cabinet = remix.cab", "AddReg = remixreg.inf,AddReg"]
	assert after.index("Cabinet = remix.cab") == after.index("Cabinet = reactos.cab") + 1
	install = after.index("[HiveInfs.Install]")
	assert after.index("AddReg = remixreg.inf,AddReg") < after.index("[HiveInfs.Upgrade]")
	assert install < after.index("AddReg = remixreg.inf,AddReg")
	upgrade = after[after.index("[HiveInfs.Upgrade]") :]
	assert "remixreg.inf" not in "\n".join(upgrade)
	assert len(after) == len(before) + 2


def test_the_identity_hive_inf_is_empty_utf16(identity):
	result, _ = identity
	raw = disc_files(result.iso)["i386/remixreg.inf"]
	assert raw[:2] == b"\xff\xfe"
	assert raw[2:].decode("utf-16-le") == '[Version]\r\nSignature = "$Windows NT$"\r\n\r\n[AddReg]\r\n'


def test_the_identity_cabinet_holds_the_notices_for_the_windows_folder(identity):
	result, _ = identity
	inf = disc_files(result.iso)["i386/remix.inf"].decode()
	assert inf == (
		'[Version]\r\nSignature = "$Windows NT$"\r\n\r\n[Directories]\r\n1 = "\\"\r\n\r\n'
		"[SourceFiles]\r\nREMIX-CHANGES.txt=1\r\nREMIX-README.txt=1\r\n"
	)


def test_the_stage_folder_holds_the_package(identity):
	result, stage = identity
	names = sorted(path.name for path in stage.iterdir())
	assert names == [
		"CREDITS.txt",
		"LICENSES",
		"REMIX-CHANGES.txt",
		"REMIX-README.txt",
		"SOURCE.txt",
		"inventory.json",
		"test.install-cd.iso",
		"test.iso",
		"test.payload.json",
	]
	assert result.name == "test" and (stage / "LICENSES" / "COPYING").is_file()
	assert (stage / "REMIX-README.txt").read_bytes() == disc_files(result.iso)["REMIX-README.txt"]


def test_two_builds_of_one_folder_are_byte_identical(base):
	folder = base.remix()
	first, second = base.stage(), base.stage()
	one = remix_iso.build(folder, base.kit, first, install_cd=True, work=base.work)
	two = remix_iso.build(folder, base.kit, second, install_cd=True, work=base.work)
	assert one.nonce == two.nonce
	for name in sorted(path.name for path in first.iterdir() if path.is_file()):
		assert (first / name).read_bytes() == (second / name).read_bytes(), name
	assert sorted(p.name for p in (first / "LICENSES").iterdir()) == sorted(p.name for p in (second / "LICENSES").iterdir())


def test_the_payload_manifest_for_the_identity_remix(base, identity):
	result, _ = identity
	document = json.loads(result.payload.read_text())
	assert document["schema"] == "remix-payload/1"
	assert document["base"]["kind"] == "afterglow-fork" and document["base"]["iso_sha256"] == base.sha
	assert [entry["path"] for entry in document["disc"]["added"]] == [
		"REMIX-CHANGES.txt",
		"REMIX-README.txt",
		"i386/remix.cab",
		"i386/remix.inf",
		"i386/remixreg.inf",
	]
	changed = document["disc"]["changed"]
	assert [entry["path"] for entry in changed] == ["i386/txtsetup.sif"]
	assert changed[0]["base_sha256"] == hashlib.sha256(base_files(base)["i386/txtsetup.sif"]).hexdigest()
	assert document["disc"]["removed"] == []
	install = document["install"]
	assert install["first_logon"] is None and install["registry"] == [] and install["theme"] is None
	assert install["testcd_only"] == ["ReactOS/Remix/REMIX.CMD", "ReactOS/Remix/remix.nonce"]
	assert [item["path"] for item in install["files"]] == ["ReactOS/REMIX-CHANGES.txt", "ReactOS/REMIX-README.txt"]
	assert document["live"] == {"files": [], "theme": None}
	for entry in document["disc"]["added"]:
		data = disc_files(result.iso)[entry["path"]]
		assert entry["sha256"] == hashlib.sha256(data).hexdigest() and entry["size"] == len(data)


def test_the_disc_reads_back_as_the_fork_disc_boots(identity):
	result, _ = identity
	media, load_size, lba, platform = isoread.boot_entry(result.iso)
	assert (media, load_size, platform) == (0, 4, 0)
	boot = isoread.read_primary_tree(result.iso)["loader/isoboot.bin"]
	assert boot.extent == lba
	with open(result.iso, "rb") as image:
		mbr = image.read(512)
	assert mbr[446 + 4] == 0x96 and mbr[510:512] == b"\x55\xaa"


def run_failing(base, folder, code, kit_path=None):
	with pytest.raises(EngineError) as refused:
		remix_iso.build(folder, kit_path or base.kit, base.stage(), work=base.work)
	assert refused.value.code == code
	return refused.value


def test_a_refused_key_stops_the_build_at_the_folder_stage(base):
	folder = base.remix({"iso.setup_theme": "x"}, lock=False)
	run_failing(base, folder, "key.unsupported")


def test_a_drifted_lock_stops_the_build(base):
	folder = base.remix()
	(folder / "remix.toml").write_text((folder / "remix.toml").read_text() + "\n[desktop]\nhide_icons = true\n")
	with pytest.raises(EngineError):
		remix_iso.build(folder, base.kit, base.stage(), work=base.work)


def test_a_missing_base_disc_is_refused_naming_the_path(base):
	folder = base.remix({"base.iso_path": str(base.folder / "nowhere.iso")}, lock=False)
	refused = run_failing(base, folder, "file.missing")
	assert "nowhere.iso" in refused.message


def test_the_wrong_disc_is_base_mismatch(base, tmp_path):
	other = tmp_path / "other"
	other.mkdir()
	wrong = fakedisc.make_fork_disc(other / "wrong.iso", other, publisher="Liminal HQ Labs (unofficial ReactOS remaster)")
	folder = base.remix({"base.iso_path": str(wrong)})
	run_failing(base, folder, "base.mismatch")


def test_an_rl_disc_is_base_kind(base, rl_iso):
	folder = base.remix({"base.iso_path": str(rl_iso)})
	run_failing(base, folder, "base.kind")


def test_a_tampered_kit_is_refused(base, tmp_path):
	files = rewrite_free(base.kit)
	data = bytearray(base.kit.read_bytes())
	tampered = tmp_path / "tampered.tar"
	data[600:604] = b"XXXX"
	tampered.write_bytes(bytes(data))
	assert files
	with pytest.raises(EngineError):
		remix_iso.build(base.remix(), tampered, base.stage(), work=base.work)


def test_a_disc_file_that_is_not_the_kits_names_the_path_in_guard_mismatch(base, tmp_path):
	tree = json.loads(rewrite_free(base.kit)["disc-tree.json"])
	for entry in tree["files"]:
		if entry["path"] == "freeldr.ini":
			entry["sha256"] = "0" * 64
	changed = rewrite(base.kit, tmp_path / "bad-tree.tar", {"disc-tree.json": (json.dumps(tree, indent=2, sort_keys=True) + "\n").encode()})
	folder = base.remix()
	from remix_engine import lockfile, recipe

	lockfile.write(folder, recipe.load_kit(changed), base.work)
	refused = run_failing(base, folder, "guard.mismatch", changed)
	assert refused.subject == "freeldr.ini"


def test_unattended_answers_left_on_the_published_tree_fail_the_build(tmp_path):
	on = (
		b'[Unattend]\r\nSignature = "$ReactOS$"\r\nUnattendSetupEnabled = yes\r\nLocaleID = 1009\r\n\r\n'
		b"[Shell]\r\nDefaultThemesOff = no\r\n"
		b'CustomDefaultThemeFile = "%WINDIR%\\Resources\\Themes\\Afterglow\\afterglow.msstyles"\r\n'
	)
	wrong = Base(tmp_path / "answers", {"i386/unattend.inf": on})
	with pytest.raises(EngineError) as refused:
		remix_iso.build(wrong.remix(), wrong.kit, wrong.stage(), work=wrong.work)
	assert refused.value.code == "guard.mismatch" and refused.value.subject == "i386/unattend.inf"


def test_guiruno_section_left_on_the_published_tree_fails_the_build(tmp_path):
	text = b'[Unattend]\r\nUnattendSetupEnabled = no\r\n\r\n[Shell]\r\nCustomDefaultThemeFile = "x"\r\n\r\n[GuiRunOnce]\r\ncmd=1\r\n'
	wrong = Base(tmp_path / "guirunonce", {"i386/unattend.inf": text})
	with pytest.raises(EngineError) as refused:
		remix_iso.build(wrong.remix(), wrong.kit, wrong.stage(), work=wrong.work)
	assert refused.value.code == "guard.mismatch"


def test_the_install_cd_carries_answers_and_the_published_disc_does_not(base, identity):
	result, _ = identity
	cd = disc_files(result.install_cd)
	published = disc_files(result.iso)
	answers = cd["i386/unattend.inf"].decode()
	assert "UnattendSetupEnabled = yes" in answers and "AutoPartition = 1" in answers and "FormatPartition=1" in answers
	assert "FsType = 0" in answers and "BootLoaderLocation=2" in answers
	assert answers.rstrip().endswith("[Env]\r\nREMIX_TESTBOOT = 1")
	assert "DefaultOS=Setup" in cd["freeldr.ini"].decode() and "DefaultOS=LiveImg" in published["freeldr.ini"].decode()
	assert 'SetupDebugOptions = "/NODEBUG"' in cd["i386/txtsetup.sif"].decode()
	assert DEBUG_LINE.decode().strip() in published["i386/txtsetup.sif"].decode()
	assert (
		"UnattendSetupEnabled = no" in published["i386/unattend.inf"].decode()
		and "REMIX_TESTBOOT" not in published["i386/unattend.inf"].decode()
	)
	script = cd["i386/remix.cab"]
	assert script != published["i386/remix.cab"] and b"REMIX.CMD" in script
	assert b"REMIX.CMD" not in published["i386/remix.cab"]
	assert result.install_cd.parent == result.iso.parent and result.install_cd.name == "test.install-cd.iso"


def test_the_install_cd_is_only_written_when_asked(base):
	result = remix_iso.build(base.remix(), base.kit, base.stage(), work=base.work)
	assert result.install_cd is None
	assert not list(result.iso.parent.glob("*install-cd*"))


def test_the_install_cd_shares_the_cabinet_when_the_remix_needs_a_script(base):
	folder = base.remix(tables={"shortcuts": [{"name": "Cmd", "target": "C:\\ReactOS\\system32\\cmd.exe"}]})
	result = remix_iso.build(folder, base.kit, base.stage(), install_cd=True, work=base.work)
	assert disc_files(result.install_cd)["i386/remix.cab"] == disc_files(result.iso)["i386/remix.cab"]
	assert json.loads(result.payload.read_text())["install"]["testcd_only"] == []


def test_events_run_the_seven_stages_in_order_and_end_with_done_built(base, tmp_path):
	log = tmp_path / "events.jsonl"
	with open(log, "w") as out:
		events = Events(out.fileno())
		remix_iso.build(base.remix(), base.kit, base.stage(), install_cd=True, events=events, work=base.work)
	lines = [json.loads(line) for line in log.read_text().splitlines()]
	stages = [line for line in lines if line["kind"] == "stage"]
	assert [(s["id"], s["n"], s["of"]) for s in stages] == [
		(name, number, 7) for number, name in enumerate(("folder", "base", "extract", "cabinet", "live", "iso", "licences"), 1)
	]
	assert [line["kind_of"] for line in lines if line["kind"] == "artefact"] == ["iso", "iso", "payload"]
	assert lines[-1]["kind"] == "done" and lines[-1]["outcome"] == "built"
	assert all(line["v"] == 1 for line in lines)


def test_a_failed_build_emits_error_then_done_failed(base, tmp_path, capsys):
	folder = base.remix({"base.iso_path": str(base.folder / "nowhere.iso")}, lock=False)
	log = tmp_path / "events.jsonl"
	with open(log, "w") as out:
		code = cli.main(
			[
				"--work",
				str(base.work),
				"remix-iso",
				"--dir",
				str(folder),
				"--kit",
				str(base.kit),
				"--out",
				str(base.stage()),
				"--events",
				str(out.fileno()),
			]
		)
	lines = [json.loads(line) for line in log.read_text().splitlines()]
	assert code == 1
	assert (
		lines[-2]["kind"] == "error"
		and lines[-2]["code"] == "file.missing"
		and lines[-1] == {"v": 1, "kind": "done", "outcome": "failed", "receipt": None}
	)
	assert "file.missing" in capsys.readouterr().err


def test_the_command_line_builds_and_refuses_a_bad_events_descriptor(base, capsys):
	stage = base.stage()
	argv = [
		"--work",
		str(base.work),
		"--memory-max",
		"3900000000",
		"remix-iso",
		"--dir",
		str(base.remix()),
		"--kit",
		str(base.kit),
		"--out",
		str(stage),
	]
	import resource

	original_soft = resource.getrlimit(resource.RLIMIT_AS)[0]
	try:
		assert cli.main(argv) == 0
	finally:
		resource.setrlimit(resource.RLIMIT_AS, (original_soft, resource.getrlimit(resource.RLIMIT_AS)[1]))
	assert (stage / "test.iso").is_file()
	assert cli.main([*argv, "--events", "nonsense"]) == 1


def test_it_writes_only_inside_the_stage(base, tmp_path):
	stage = tmp_path / "only-stage"
	before = {path for path in base.folder.rglob("*")}
	remix_iso.build(base.remix(), base.kit, stage, work=base.work)
	new = {path for path in base.folder.rglob("*")} - before
	assert all(
		path == stage or stage in path.parents or base.work in path.parents or "remix-" in path.parts[len(base.folder.parts)]
		for path in new
	)
	assert not os.path.lexists(base.work / "stage" / "x")
	leftovers = list((base.work / "stage").iterdir())
	assert leftovers == []


def test_the_module_runs_from_the_command_line(base):
	stage = base.stage()
	src = os.path.join(os.path.dirname(__file__), "..", "src")
	done = subprocess.run(
		[
			sys.executable,
			"-m",
			"remix_engine",
			"--work",
			str(base.work),
			"remix-iso",
			"--dir",
			str(base.remix()),
			"--kit",
			str(base.kit),
			"--out",
			str(stage),
			"--events",
			"-",
		],
		cwd=src,
		capture_output=True,
		text=True,
		check=False,
	)
	assert done.returncode == 0, done.stderr
	assert json.loads(done.stdout.splitlines()[-1])["outcome"] == "built"


def _live_warnings(base, tmp_path, sets):
	log = tmp_path / "events.jsonl"
	with open(log, "w") as out:
		events = Events(out.fileno())
		remix_iso.build(base.remix(sets), base.kit, base.stage(), events=events, work=base.work)
	lines = [json.loads(line) for line in log.read_text().splitlines()]
	return [line for line in lines if line["kind"] == "warning" and line["code"] == "WARN-LIVE"]


def test_hide_icons_does_not_warn_about_the_stock_links_it_adds_itself(base, tmp_path):
	assert _live_warnings(base, tmp_path, {"desktop.hide_icons": True}) == []


def test_a_listed_link_the_live_desktop_lacks_still_warns(base, tmp_path):
	warnings = _live_warnings(base, tmp_path, {"desktop.hide_icons": True, "desktop.remove_links": ["No Such Link"]})
	assert [w["text"] for w in warnings] == ["the live desktop has no link called No Such Link"]
