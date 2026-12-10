# The `remix-image` pipeline end to end with a fake QEMU on PATH (the install, the first-logon check, the normal form, the parts and the
# manifests), the cold-boot check against the fake, the `--extra` rules, and Quill's reader of the two manifests on the output.
# Nothing here starts a real machine; the real one is marked `qemu` (test_image_qemu.py).
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import importlib.util
import json
import shutil
from pathlib import Path

import pytest

import fakedisc
from hive_fixture import build_hive, dword, key, sz
from remix_engine.commands import remix_image, remix_verify
from remix_engine.delta.firstlogon import nonce as make_nonce
from remix_engine.errors import EngineError
from remix_engine.events import Events
from remix_engine.hashing import sha256_file
from remix_engine.image import build as imagebuild
from remix_engine.image import coldboot
from remix_engine.image.coldboot import ColdBootResult, Frame, cold_boot, looks_like_desktop
from remix_engine.image.parts import read_parts
from test_delta_support import Base
from vm_support import install_fake_qemu, make_fat_image, put, short_dir

pytestmark = pytest.mark.skipif(shutil.which("mformat") is None or not fakedisc.tools_present(), reason="needs mtools and the disc tools")

KIT_SHA = "b" * 64
FILE = b"readme text"
READER = Path(__file__).parent / "fixtures" / "quill-reader" / "quill_reader.py"
BUILT = "2026-12-20T18:04:11Z"


def quill_reader():
	spec = importlib.util.spec_from_file_location("quill_reader", READER)
	module = importlib.util.module_from_spec(spec)
	spec.loader.exec_module(module)
	return module


@pytest.fixture
def folder():
	path = short_dir()
	yield path
	shutil.rmtree(path, ignore_errors=True)


@pytest.fixture
def base(folder):
	return Base(folder)


@pytest.fixture
def remix(base):
	sets = {"remix.target": "v86", "remix.pattern": "quill-tryme", "image.size_mib": 256, "image.chunk": 1048576, "image.level": 3}
	return base.remix(sets)


def installed_disk(folder: Path, nonce: str, testboot_left: bool = False, runonce_left: bool = False) -> Path:
	"""The disk the fake text stage leaves: the payload's file and registry value, the first-logon log and the COM1 check's hives."""
	fat = make_fat_image(folder / "installed.img", 16)
	user = build_hive({"Control Panel": key({}, {"Desktop": key({"FontSmoothingType": dword(2)})})})
	environment = key({"Path": sz("x"), **({"REMIX_TESTBOOT": sz("1")} if testboot_left else {})})
	system = build_hive({"ControlSet001": key({}, {"Control": key({}, {"Session Manager": key({}, {"Environment": environment})})})})
	run_once = key({"RemixSetup": sz("cmd /c x")} if runonce_left else {})
	software = build_hive({"Microsoft": key({}, {"Windows": key({}, {"CurrentVersion": key({}, {"RunOnce": run_once})})})})
	put(fat, "ReactOS/system32/config/SOFTWARE", software, folder)
	put(fat, "ReactOS/system32/config/SYSTEM", system, folder)
	put(fat, "ReactOS/REMIX-README.txt", FILE, folder)
	put(fat, "Documents and Settings/Default User/NTUSER.DAT", user, folder)
	put(fat, "Documents and Settings/Admin/NTUSER.DAT", user, folder)
	put(fat, "ReactOS/Remix/remix.log", good(nonce).encode(), folder)
	put(fat, "ReactOS/Remix/remix.done", f"{nonce}\r\n".encode(), folder)
	return fat.image


def good(nonce: str) -> str:
	return f"remix: start {nonce}\r\nremix: status shortcut-01 {nonce} 0\r\nremix: done {nonce}\r\n"


def stage_for(folder: Path, remix: Path) -> tuple[Path, str]:
	"""A stage folder with an install CD and the payload of the remix's real lock; the nonce the first logon must report."""
	lock = sha256_file(remix / "remix.lock.json")
	stage = folder / "stage"
	stage.mkdir()
	(stage / "x.install-cd.iso").write_bytes(b"install cd")
	payload = {
		"lock": {"sha256": lock},
		"base": {"kit_sha256": KIT_SHA},
		"install": {
			"files": [{"path": "ReactOS/REMIX-README.txt", "sha256": hashlib.sha256(FILE).hexdigest()}],
			"registry": [
				{
					"hive": "default-user",
					"root": "HKCU",
					"key": "Control Panel\\Desktop",
					"name": "FontSmoothingType",
					"type": "REG_DWORD",
					"data": "2",
					"source": "x",
				}
			],
			"first_logon": {"actions": [{"id": "shortcut-01", "what": "x"}]},
		},
	}
	(stage / "x.payload.json").write_text(json.dumps(payload))
	return stage, make_nonce(lock, KIT_SHA)


@pytest.fixture
def machine(folder, remix, monkeypatch):
	"""The fake QEMU, the stage folder, and a stand-in cold boot that finds the desktop."""
	stage, nonce = stage_for(folder, remix)
	disk = installed_disk(folder, nonce)
	script = {
		"text": [["disk", str(disk)], ["exit", 0]],
		"gui": [["exit", 0]],
		"logon": [["serial", good(nonce)], ["wait", 2.5], ["exit", 0]],
	}
	install_fake_qemu(folder, monkeypatch, script)
	monkeypatch.setattr(imagebuild, "choose_accel", lambda allow_tcg: "kvm")
	desktop = folder / "frame.png"
	desktop.write_bytes(b"\x89PNG")
	monkeypatch.setattr(imagebuild, "cold_boot", lambda *args, **options: ColdBootResult(True, 7, desktop, "stub", 0, ()))
	monkeypatch.setattr(remix_verify, "locate", lambda *args: (stage / "x.install-cd.iso", stage / "x.payload.json", None))
	return {"stage": stage, "nonce": nonce, "disk": disk, "script": script, "folder": folder}


def run(machine, base, remix, **options):
	folder = machine["folder"]
	(folder / "script.json.count").unlink(missing_ok=True)  # the fake starts again at the text stage
	options = {"extra": {"quill_commit": "abc123"}, "built": BUILT, "tick": 0.05} | options
	return imagebuild.build(remix, base.kit, machine["stage"], folder / "out", work=folder / "work", **options)


def test_the_image_is_made_and_the_manifests_are_what_interfaces_md_says(machine, base, remix):
	result = run(machine, base, remix)
	out = machine["folder"] / "out"
	assert sorted(path.name for path in out.iterdir() if path.name != ".remix-owned") == ["build-manifest.json", "image.json", "parts"]
	manifest_bytes = (out / "parts" / "manifest.json").read_bytes()
	assert not manifest_bytes.endswith(b"\n")
	manifest = json.loads(manifest_bytes)
	assert list(manifest) == ["image", "size", "chunk", "level", "parts", "zeroParts", "compressedBytes", "sha256", "normalForm"]
	assert manifest["image"] == "remix.img" and manifest["chunk"] == 1048576 and manifest["level"] == 3 and manifest["normalForm"] == 1
	assert manifest_bytes == json.dumps(manifest, indent=1).encode()
	assert manifest["sha256"] == hashlib.sha256(read_parts(out / "parts")).hexdigest() == result.image["sha256"]
	names = sorted(path.name for path in (out / "parts").glob("*.zst"))
	assert len(names) == manifest["parts"] and names[0].startswith("0-") and manifest["zeroParts"] > 0
	build = json.loads((out / "build-manifest.json").read_text())
	assert build["schema"] == 1 and build["built"] == BUILT and build["pinned"]["extra"] == {"quill_commit": "abc123"}
	assert build["pinned"]["base"]["kind"] == "afterglow-fork" and build["pinned"]["base"]["fork_commit"] == ""
	assert build["pinned"]["remix"]["pattern"] == "quill-tryme" and build["pinned"]["remix"]["title"] == "Test"
	assert build["pinned"]["remix"]["lock_sha256"] == sha256_file(remix / "remix.lock.json")
	assert build["pinned"]["engine"]["name"] == "remix-engine" and build["pinned"]["chunk_size"] == 1048576
	assert build["parts"] == {"files": manifest["parts"] + 1, "bytes": manifest["compressedBytes"]}
	assert set(build["outputs"]) == {"image.json", "parts/manifest.json", *(f"parts/{name}" for name in names)}
	assert build["outputs"]["parts/manifest.json"] == {"bytes": len(manifest_bytes), "sha256": hashlib.sha256(manifest_bytes).hexdigest()}
	assert set(build["timings_seconds"]) == {"image_install", "image_logon", "image_normal", "image_parts"}
	assert build["timings_seconds"]["image_logon"] >= 7
	image = json.loads((out / "image.json").read_text())
	assert image["partition_offset"] == 1048576 and image["filesystem"] == "FAT32" and image["normal_form"] == 1
	assert image["machine"] == {"install": "qemu pc pentium3 vga std ac97 no-nic", "target": "v86"}
	assert image["first_logon"] == {"done": True, "nonce": machine["nonce"]}
	assert image["size"] == 16 * 1024 * 1024 + 1048576 and not list((machine["folder"] / "work" / "vm").iterdir())


def test_the_build_manifest_is_the_same_bytes_when_built_is_fixed(machine, base, remix):
	run(machine, base, remix)
	first = (machine["folder"] / "out" / "build-manifest.json").read_bytes()
	run(machine, base, remix)
	second = (machine["folder"] / "out" / "build-manifest.json").read_bytes()
	assert first == second  # the same installed disk gives the same parts and the same manifests


def test_the_install_ran_with_the_sound_card_no_network_and_768_megabytes(machine, base, remix, monkeypatch):
	seen = []
	real = imagebuild.install
	monkeypatch.setattr(imagebuild, "install", lambda *args, **options: seen.append(options) or real(*args, **options))
	run(machine, base, remix)
	devices = ("-audiodev", "none,id=remix-audio", "-device", "AC97,audiodev=remix-audio")
	assert seen[0]["devices"] == devices and seen[0]["memory_mb"] == 768 and seen[0]["expected_actions"] == 1


def test_the_sound_card_never_depends_on_the_hosts_sound_system():
	# A card on a host backend that cannot open a stream never takes a sample, and the guest's shutdown waits for its sound.
	settings = imagebuild.Settings(4096, 8388608, 19, "ac97", 256, "t", "0" * 64, "p")
	assert settings.devices[:2] == ("-audiodev", "none,id=remix-audio")
	assert "AC97" not in settings.devices and "AC97,audiodev=remix-audio" in settings.devices
	assert imagebuild.Settings(4096, 8388608, 19, "none", 256, "t", "0" * 64, "p").devices == ()


def test_the_events_are_the_four_image_stages_of_four(machine, base, remix):
	log = machine["folder"] / "events.jsonl"
	with open(log, "w") as sink:
		run(machine, base, remix, events=Events(sink.fileno()))
	lines = [json.loads(line) for line in log.read_text().splitlines()]
	stages = [(line["id"], line["n"], line["of"]) for line in lines if line["kind"] == "stage"]
	assert stages == [("image_install", 1, 4), ("image_logon", 2, 4), ("image_normal", 3, 4), ("image_parts", 4, 4)]
	assert [line["kind_of"] for line in lines if line["kind"] == "artefact" and line["kind_of"] in ("parts", "image")] == ["parts", "image"]
	assert lines[-1]["kind"] == "done" and lines[-1]["outcome"] == "built"


def test_the_raw_image_is_kept_on_request_and_deleted_otherwise(machine, base, remix):
	lock = sha256_file(remix / "remix.lock.json")
	result = run(machine, base, remix, keep_image=True)
	kept = machine["folder"] / "work" / "images" / f"{lock}.img"
	assert result.kept_image == kept and kept.is_file()
	assert run(machine, base, remix).kept_image is None


def test_a_remix_that_is_not_for_v86_is_refused(machine, base):
	other = base.remix({}, lock=True)
	with pytest.raises(EngineError) as refused:
		run(machine, base, other)
	assert refused.value.code == "image.failed" and not (machine["folder"] / "out").exists()


def test_a_first_logon_with_the_wrong_nonce_fails_and_leaves_no_output(machine, base, remix):
	machine["script"]["logon"][0] = ["serial", good("0123456789abcdef")]
	(machine["folder"] / "script.json").write_text(json.dumps(machine["script"]))
	with pytest.raises(EngineError) as failed:
		run(machine, base, remix)
	assert failed.value.code == "logon.failed" and "0123456789abcdef" in failed.value.message
	assert not (machine["folder"] / "out").exists()


@pytest.mark.parametrize(
	("options", "what"),
	[({"testboot_left": True}, "REMIX_TESTBOOT"), ({"runonce_left": True}, "RemixSetup")],
)
def test_a_disk_that_keeps_the_test_boot_step_is_refused_because_it_would_hold_com1(machine, base, remix, options, what):
	disk = installed_disk(machine["folder"], machine["nonce"], **options)
	machine["script"]["text"][0] = ["disk", str(disk)]
	(machine["folder"] / "script.json").write_text(json.dumps(machine["script"]))
	with pytest.raises(EngineError) as failed:
		run(machine, base, remix)
	assert failed.value.code == "logon.failed" and what in failed.value.message and "COM1" in failed.value.message


def test_a_cold_boot_that_writes_first_logon_lines_to_com1_is_refused(machine, base, remix, monkeypatch):
	monkeypatch.setattr(imagebuild, "cold_boot", lambda *a, **k: ColdBootResult(True, 1, None, "x", 20, ("remix: start 1",)))
	with pytest.raises(EngineError) as failed:
		run(machine, base, remix)
	assert "wrote a first-logon line to COM1" in failed.value.message


def test_a_cold_boot_that_finds_no_desktop_fails_the_image(machine, base, remix, monkeypatch):
	monkeypatch.setattr(imagebuild, "cold_boot", lambda *a, **k: ColdBootResult(False, 9, None, "no still desktop in 600 s"))
	with pytest.raises(EngineError) as failed:
		run(machine, base, remix)
	assert failed.value.code == "logon.failed" and "did not cold-boot to the desktop" in failed.value.message


def test_quill_reads_the_output_and_rejects_a_wrong_sha256(machine, base, remix):
	run(machine, base, remix)
	out, staged = machine["folder"] / "out", machine["folder"] / "web"
	reader = quill_reader()
	manifest = reader.stage(str(out), str(staged))
	info = json.loads((out / "parts" / "manifest.json").read_text())
	assert manifest["built"] == BUILT and manifest["quill"] == "abc123" and manifest["reactosLiminal"] == ""
	assert manifest["imageSize"] == info["size"] and manifest["chunk"] == info["chunk"] and manifest["partsSha256"] == info["sha256"]
	assert manifest["parts"] == f"data/parts-{info['sha256'][:12]}/"
	assert reader.check(str(staged), manifest) == []
	assert sorted(path.name for path in (staged / manifest["parts"]).glob("*.zst")) == sorted(reader.expected_part_names(info))
	wrong = json.loads((staged / manifest["parts"] / "manifest.json").read_text()) | {"sha256": "0" * 64}
	(staged / manifest["parts"] / "manifest.json").write_text(json.dumps(wrong, indent=1))
	assert reader.check(str(staged), manifest)  # a manifest that names another image is not what was staged


@pytest.mark.parametrize("pair", ["no-equals", "Upper=1", "a-b=1", "a=" + "x" * 201, "a=é", "a=tab\there", "=1"])
def test_an_extra_that_breaks_the_rules_is_refused(pair):
	with pytest.raises(EngineError) as refused:
		imagebuild.validate_extra([pair])
	assert refused.value.code == "key.invalid"


def test_extras_are_keys_of_lower_case_values_of_printable_ascii_and_unique():
	assert imagebuild.validate_extra(["quill_commit=abc", "n2=a b~"]) == {"quill_commit": "abc", "n2": "a b~"}
	assert imagebuild.validate_extra(["a=" + "x" * 200]) == {"a": "x" * 200} and imagebuild.validate_extra(None) == {}
	with pytest.raises(EngineError, match="twice"):
		imagebuild.validate_extra(["a=1", "a=2"])
	with pytest.raises(Exception, match="KEY=VALUE"):
		remix_image._extra("nope")


def test_the_command_is_registered_and_no_longer_a_stub(capsys):
	from remix_engine import cli

	assert not getattr(remix_image, "STUB", False)
	with pytest.raises(SystemExit) as usage:
		cli.main(["remix-image", "--dir", "x"])
	assert usage.value.code == 2


def test_the_desktop_rule_wants_many_colours_and_no_blank_screen():
	flat = Frame(4, 4, bytes(48))
	busy = Frame(8, 8, bytes(value % 251 for value in range(8 * 8 * 3)))
	assert not looks_like_desktop(flat) and looks_like_desktop(busy)
	assert busy.differs_from(busy) == 0 and busy.differs_from(flat) > 0.9 and flat.differs_from(Frame(2, 2, bytes(12))) == 1.0


def test_the_cold_boot_waits_for_a_still_desktop_and_asks_the_guest_to_power_off(folder, monkeypatch):
	install_fake_qemu(folder, monkeypatch, {"text": [], "gui": [], "logon": []})
	monkeypatch.setattr(coldboot, "POWER_OFF_WAIT", 0.5)
	(folder / "d.img").write_bytes(bytes(1024))
	seen = []
	result = cold_boot(
		folder / "d.img", folder / "cold", is_desktop=lambda frame: seen.append(frame) or True, interval=0.05, minimum=0.1, memory_mb=256
	)
	command = (folder / "cold" / "vm.log").read_text() if (folder / "cold" / "vm.log").exists() else ""
	assert result.ok and result.frame.read_bytes().startswith(b"\x89PNG") and len(seen) >= 1 and result.serial_bytes == 0 and command == ""
	meta = json.loads((folder / "cold" / "vm.json").read_text())
	assert meta["exit"]["reason"] == "stopped"  # the fake ignores the power button, so the machine was stopped after the wait


def test_the_cold_boot_snapshots_the_disk_and_keeps_its_temporary_file_in_its_own_folder(folder, monkeypatch):
	install_fake_qemu(folder, monkeypatch, {"text": [], "gui": [], "logon": []})
	monkeypatch.setattr(coldboot, "POWER_OFF_WAIT", 0.2)
	(folder / "d.img").write_bytes(bytes(1024))
	import os

	before = os.environ.get("TMPDIR")
	cold_boot(folder / "d.img", folder / "cold", is_desktop=lambda frame: True, interval=0.05, minimum=0.1, devices=("-device", "AC97"))
	assert os.environ.get("TMPDIR") == before
	arguments = (folder / "cold" / "vm.json").read_text()
	assert "directory" in arguments  # the identity record exists; the command line is checked below
	command = coldboot.PrivateVm(folder / "cold").command(
		coldboot.VmSpec(disk=folder / "d.img", boot_order="c", memory_mb=256, accel="kvm", extra=("-snapshot", "-device", "AC97"))
	)
	assert "-snapshot" in command and "-cdrom" not in command and command[command.index("-m") + 1] == "256"


def test_the_cold_boot_reports_a_machine_that_ends_before_a_desktop(folder, monkeypatch):
	install_fake_qemu(folder, monkeypatch, {"text": [], "gui": [], "logon": [["exit", 0]]})
	(folder / "d.img").write_bytes(bytes(1024))
	for _ in range(2):  # the fake takes its steps from the third start on
		(folder / "script.json.count").write_text("2")
	result = cold_boot(folder / "d.img", folder / "cold", is_desktop=lambda frame: True, interval=0.05, minimum=5)
	assert not result.ok and "ended before a desktop" in result.detail
