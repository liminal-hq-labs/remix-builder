# Tests for `schema` and `explain`: the committed schema equals the command's output byte for byte, its shape is INTERFACES.md's, and
# `explain` says what a remix changes in plain text and JSON.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import shutil
import time
from pathlib import Path

import pytest

from remix_engine import canonical, cli, schema
from test_recipe_support import FIXTURES, make_kit, make_remix

COMMITTED = Path(__file__).resolve().parent.parent / "schema" / "recipe-schema.json"


def run(capsys, *argv):
	code = cli.main(["--work", str(Path(argv[0])), *argv[1:]])
	out = capsys.readouterr()
	return code, out.out, out.err


def test_the_committed_schema_equals_the_command_output(tmp_path, capsys):
	code, out, _ = run(capsys, tmp_path / "work", "schema", "--json")
	assert code == 0
	assert out.encode() == COMMITTED.read_bytes() == canonical.dumps_bytes(schema.document())


def test_the_schema_has_the_shape_of_interfaces_md():
	document = schema.document()
	assert document["schema"] == 1 and document["base_kinds"] == ["afterglow-fork"]
	assert document["engine"] == {"name": "remix-engine", "version": "0.1.0"}
	by_key = {entry["key"]: entry for entry in document["keys"]}
	scheme = by_key["appearance.scheme"]
	assert scheme["kind"] == "value" and scheme["type"] == "enum" and len(scheme["choices"]) == 10 and scheme["default"] == "dusk"
	assert (
		scheme["needs"] == ["themes-10"]
		and scheme["lock"] == "keys"
		and scheme["test_only"] is False
		and scheme["bases"] == ["afterglow-fork"]
	)
	contrast = by_key["typography.contrast"]
	assert (contrast["min"], contrast["max"], contrast["default"], contrast["needs"]) == (1000, 2200, 1400, ["typography"])
	shortcuts = by_key["shortcuts"]
	assert shortcuts["kind"] == "array-table" and shortcuts["merge"] == "replace" and shortcuts["lock"] == "shortcuts"
	fields = {field["key"]: field for field in shortcuts["fields"]}
	assert fields["name"] == {"key": "name", "type": "string", "required": True, "max": 64, "pattern": schema.NAME_PATTERN}
	assert fields["place"]["choices"] == ["desktop", "programs"] and fields["place"]["default"] == "desktop"
	assert by_key["install.computer_name"]["test_only"] is True
	assert {entry["type"] for entry in document["keys"] if entry["kind"] == "value"} <= {
		"string",
		"bool",
		"int",
		"enum",
		"path",
		"list",
		"sha256",
	}


def test_the_schema_command_is_fast(tmp_path, capsys):
	started = time.perf_counter()
	run(capsys, tmp_path / "work", "schema", "--json")
	assert time.perf_counter() - started < 0.2


def test_the_schema_command_prints_a_summary_without_json(tmp_path, capsys):
	code, out, _ = run(capsys, tmp_path / "work", "schema")
	assert code == 0 and "appearance.scheme: enum (default 'dusk')" in out and "shortcuts: array of tables" in out


def test_registry_targets_and_writes():
	targets = schema.registry_targets()
	assert ("HKCU", "Control Panel\\Desktop", "FontSmoothingGamma") in targets
	assert ("HKLM", "Software\\Liminal HQ\\Afterglow Porchlight", "Autostart") in targets
	assert len(targets) == len(set(targets)) == 22
	assert schema.registry_writes("typography.contrast", 1400) == []
	assert schema.registry_writes("typography.contrast", 1600) == [
		{
			"root": "HKCU",
			"key": "Control Panel\\Desktop",
			"name": "FontSmoothingGamma",
			"type": "REG_DWORD",
			"data": "1600",
			"source": "typography.contrast",
		}
	]
	assert [w["data"] for w in schema.registry_writes("mouse.linear", True)] == ["0", "0", "0"]
	assert [(w["name"], w["data"]) for w in schema.registry_writes("typography.smoothing", "cleartype")] == [
		("FontSmoothing", "2"),
		("FontSmoothingType", "2"),
	]
	assert [(w["name"], w["data"]) for w in schema.registry_writes("typography.smoothing", "off")] == [("FontSmoothing", "0")]
	assert [w["data"] for w in schema.registry_writes("welcome.tour", "menu")] == ["0"]
	assert [w["data"] for w in schema.registry_writes("typography.hinting", "none")] == ["0"]
	assert [w["data"] for w in schema.registry_writes("typography.stem_darkening", False)] == ["0"]
	run_values = schema.registry_writes("startup", [{"name": "Quill", "command": "q.exe"}])
	assert run_values[0]["name"] == "Quill" and run_values[0]["data"] == "q.exe"


def test_explain_the_sunset_fixture_as_json(tmp_path, capsys):
	remix = tmp_path / "sunset"
	shutil.copytree(FIXTURES / "remixes" / "sunset", remix)
	code, out, err = run(capsys, tmp_path / "work", "explain", "--dir", str(remix), "--kit", str(FIXTURES / "kit-min"), "--json")
	document = json.loads(out)
	assert code == 0 and err == "" and out == canonical.dumps(document)
	assert set(document) == {"schema", "resolved", "changes", "refused", "unchecked_needs"}
	assert document["resolved"]["appearance"]["scheme"] == "ember" and document["resolved"]["remix"]["target"] == "iso"
	assert document["refused"] == [] and document["unchecked_needs"] == []
	scheme = next(change for change in document["changes"] if change["key"] == "appearance.scheme")
	assert scheme == {
		"key": "appearance.scheme",
		"value": "ember",
		"words": "Setup and the live disc start in the Ember palette, dark mode, with its wallpaper",
		"where": "i386/unattend.inf [Shell]",
	}
	wheres = {change["where"] for change in document["changes"]}
	assert {"i386/remixreg.inf", "i386/unattend.inf [Shell]", "remix.cab", "first logon", "freeldr.ini"} <= wheres


def test_explain_names_a_key_at_its_default_nowhere(tmp_path, capsys):
	remix = make_remix(tmp_path / "plain", {"appearance.scheme": "dusk"})
	code, out, _ = run(capsys, tmp_path / "work", "explain", "--dir", str(remix))
	assert code == 0 and "appearance.scheme" not in out and "remix.title" in out


def test_explain_reports_refused_keys_and_unchecked_needs(tmp_path, capsys):
	remix = make_remix(tmp_path / "bad", {"welcome.tour": "menu", "trim.extra": "x", "desktop.icon_size": 99})
	code, out, err = run(capsys, tmp_path / "work", "explain", "--dir", str(remix), "--json")
	document = json.loads(out)
	assert code == 0 and "2 key(s) refused" in err
	assert [item["key"] for item in document["refused"]] == ["desktop.icon_size", "trim.extra"]
	assert document["refused"][1] == {
		"key": "trim.extra",
		"code": "key.unsupported",
		"message": "Use trim.files, which names installed paths (each one a file Setup installs from reactos.inf), or a trim.remove group",
	}
	assert document["unchecked_needs"] == [{"key": "welcome.tour", "needs": ["porchlight"]}]
	code, text, _ = run(capsys, tmp_path / "work", "explain", "--dir", str(remix))
	assert "Refused:" in text and "trim.extra [key.unsupported]" in text and "Not checked, no kit given: welcome.tour" in text


def test_explain_says_test_boot_only(tmp_path, capsys):
	remix = make_remix(tmp_path / "test", {"install.computer_name": "TEST"})
	kit = make_kit(tmp_path / "kit")
	code, out, _ = run(capsys, tmp_path / "work", "explain", "--dir", str(remix), "--kit", str(kit))
	assert code == 0 and "Test boot only" in out and "test install CD" in out


def test_explain_a_missing_remix_exits_1(tmp_path, capsys):
	code, _, err = run(capsys, tmp_path / "work", "explain", "--dir", str(tmp_path / "nowhere"))
	assert code == 1 and "file.missing" in err


@pytest.mark.parametrize("command", ["explain", "lock"])
def test_the_commands_need_a_dir(tmp_path, command):
	with pytest.raises(SystemExit) as done:
		cli.main(["--work", str(tmp_path / "work"), command])
	assert done.value.code == 2
