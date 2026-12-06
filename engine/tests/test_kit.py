# Tests for the base kit on the synthetic disc: reproducible bytes, the checks `kit.open` makes, the refusals, `base.json`, the fork's
# README, the sources catalogue, the command, and that the recipe loads the kit.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import io
import json
import tarfile

import pytest

import fakedisc
from remix_engine import canonical, cli, kit, recipe
from remix_engine.errors import EngineError
from remix_engine.hashing import sha256_file
from test_kit_support import build, disc_with, fork_checkout, rewrite, tar_files
from test_recipe_support import make_remix

FIXTURE_README = b"readme\r\n"


@pytest.fixture(scope="module")
def synthetic_kit(synthetic_iso, tmp_path_factory):
	"""The synthetic disc's kit, built in a work folder of its own."""
	folder = tmp_path_factory.mktemp("kit")
	return build(synthetic_iso, folder / "kit.tar", folder / "work")


@pytest.fixture(scope="module")
def opened(synthetic_kit):
	return kit.open(synthetic_kit)


def test_the_kit_holds_every_file_the_interface_names(synthetic_kit):
	names = set(tar_files(synthetic_kit))
	assert names == {
		"SHA256SUMS",
		"kit.json",
		"disc-tree.json",
		"cab-tree.json",
		"base.json",
		"inventory.json",
		"sources.json",
		"notices/README-AFTERGLOW.txt",
		"notices/AFTERGLOW-CHANGES.txt",
		"notices/LICENSES/COPYING",
	}


def test_two_runs_give_the_same_bytes_and_the_tar_is_reproducible(synthetic_iso, synthetic_kit, tmp_path):
	again = build(synthetic_iso, tmp_path / "again.tar", tmp_path / "other-work")
	assert again.read_bytes() == synthetic_kit.read_bytes()
	with tarfile.open(synthetic_kit) as tar:
		members = tar.getmembers()
	assert [member.name.rstrip("/") for member in members] == sorted((member.name.rstrip("/") for member in members), key=str.encode)
	for member in members:
		assert (member.uid, member.gid, member.uname, member.gname, member.mtime) == (0, 0, "", "", 0)
		assert member.mode == (0o755 if member.isdir() else 0o644)
	data = synthetic_kit.read_bytes()
	assert data[257:263] == b"ustar\x00" and data[:2] != b"\x1f\x8b"  # ustar, not compressed


def test_a_second_run_reuses_the_extraction(synthetic_iso, tmp_path, capsys):
	work = tmp_path / "work"
	build(synthetic_iso, tmp_path / "one.tar", work)
	capsys.readouterr()
	build(synthetic_iso, tmp_path / "two.tar", work)
	assert "extracting" not in capsys.readouterr().err
	tree = next(path for path in (work / "extract").iterdir() if path.is_dir())
	assert tree.with_name(f"{tree.name}.complete").is_file() and not (tree / "probe").exists()
	(tree / "freeldr.ini").write_bytes(b"changed")  # a tree that no longer matches its marker is extracted again
	build(synthetic_iso, tmp_path / "three.tar", work)
	assert (tmp_path / "three.tar").read_bytes() == (tmp_path / "one.tar").read_bytes()
	assert "extracting" in capsys.readouterr().err


def test_sha256sums_match_the_files(synthetic_kit):
	files = tar_files(synthetic_kit)
	lines = files["SHA256SUMS"].decode().splitlines()
	assert lines == sorted(lines, key=lambda line: line.split("  ", 1)[1].encode())
	assert {line.split("  ", 1)[1]: line.split("  ", 1)[0] for line in lines} == {
		name: hashlib.sha256(data).hexdigest() for name, data in files.items() if name != "SHA256SUMS"
	}
	assert "SHA256SUMS" not in files["SHA256SUMS"].decode()


def test_open_gives_typed_access(opened, synthetic_kit, synthetic_iso):
	assert opened.sha256 == sha256_file(synthetic_kit)
	assert opened.json["kind"] == "afterglow-fork" and opened.json["iso"]["sha256"] == sha256_file(synthetic_iso)
	assert opened.json["iso"]["file_name"] == "fork.iso" and opened.json["iso"]["volume"] == "Afterglow"
	assert opened.json["fork"] == {"repository": "liminal-hq-labs/afterglow-for-reactos", "commit": None, "checked": "none"}
	assert opened.json["reactos"] == {"tag": "0.4.16-release", "commit": "822e8647792a2c43f033e3e00ed273d59f163c7b"}
	assert opened.json["tools"]["cab_read_with"] == "cabextract" and opened.json["tools"]["xorriso"]
	assert opened.json["engine"] == {"name": "remix-engine", "version": "0.1.0"}
	assert [entry["path"] for entry in opened.disc_tree["files"]] == sorted(entry["path"] for entry in opened.disc_tree["files"])
	assert "i386/reactos.cab" in {entry["path"] for entry in opened.disc_tree["files"]}
	assert opened.inventory["from"] == "table" and opened.sources["schema"] == 1
	assert opened.notice("README-AFTERGLOW.txt") == (tar_files(synthetic_kit)["notices/README-AFTERGLOW.txt"])
	assert opened.notice("LICENSES/COPYING").startswith(b"")
	with pytest.raises(EngineError) as error:
		opened.notice("nope.txt")
	assert error.value.code == "file.missing"


def test_the_cab_tree_lists_the_source_files_with_their_directories(opened):
	cabinet = opened.cab_tree
	assert cabinet["cabinet"] == "i386/reactos.cab" and cabinet["sha256"] == next(
		e["sha256"] for e in opened.disc_tree["files"] if e["path"] == "i386/reactos.cab"
	)
	assert cabinet["files"] == [
		{"name": "hello.txt", "dir_id": 1, "dir": "", "size": 6, "sha256": hashlib.sha256(b"hello\n").hexdigest()},
		{"name": "world.txt", "dir_id": 1, "dir": "", "size": 6, "sha256": hashlib.sha256(b"world\n").hexdigest()},
	]


def test_open_refuses_one_changed_byte(synthetic_kit, tmp_path):
	data = synthetic_kit.read_bytes()
	position = data.index(b'"afterglow-fork"')
	broken = tmp_path / "broken.tar"
	broken.write_bytes(data[:position] + b'"afterglow-forj"' + data[position + 16 :])
	with pytest.raises(EngineError) as error:
		kit.open(broken)
	assert error.value.code == "kit.mismatch" and error.value.subject in ("kit.json", "inventory.json")


def test_open_refuses_a_missing_file_a_wrong_schema_and_a_tar_that_is_not_one(opened, synthetic_kit, tmp_path):
	info = dict(opened.json)
	info["schema"] = 2
	wrong = rewrite(synthetic_kit, tmp_path / "wrong.tar", {"kit.json": canonical.dumps_bytes(info)})
	with pytest.raises(EngineError, match="schema") as error:
		kit.open(wrong)
	assert error.value.code == "kit.mismatch"
	without = rewrite(synthetic_kit, tmp_path / "without.tar", {"base.json": None})
	with pytest.raises(EngineError, match="base.json"):
		kit.open(without)
	files = tar_files(synthetic_kit)
	del files["SHA256SUMS"]
	nosums = tmp_path / "nosums.tar"
	with tarfile.open(nosums, "w") as tar:
		for name, data in files.items():
			info_ = tarfile.TarInfo(name)
			info_.size = len(data)
			tar.addfile(info_, io.BytesIO(data))
	with pytest.raises(EngineError, match="SHA256SUMS") as error:
		kit.open(nosums)
	assert error.value.code == "kit.mismatch"
	text = tmp_path / "text.tar"
	text.write_text("not a tar")
	with pytest.raises(EngineError) as error:
		kit.open(text)
	assert error.value.code == "kit.mismatch"
	with pytest.raises(EngineError) as error:
		kit.open(tmp_path / "absent.tar")
	assert error.value.code == "file.missing"


def test_an_rl_disc_is_refused_with_base_kind(rl_iso, tmp_path):
	with pytest.raises(EngineError) as error:
		build(rl_iso, tmp_path / "rl.tar", tmp_path / "work")
	assert error.value.code == "base.kind"
	assert not (tmp_path / "rl.tar").exists()


def test_a_listed_file_that_is_not_in_the_cabinet_fails_the_kit(tmp_path):
	inf = (fakedisc.FIXTURE / "i386/reactos.inf").read_bytes()
	iso = disc_with(tmp_path, {"i386/reactos.inf": inf + b"ghost.txt=1\r\n"})
	with pytest.raises(EngineError) as error:
		build(iso, tmp_path / "kit.tar", tmp_path / "work")
	assert error.value.code == "kit.mismatch"
	assert "ghost.txt" in error.value.message and "reactos.inf" in error.value.message and "reactos.cab" in error.value.message


def test_a_cabinet_file_that_is_not_listed_fails_the_kit(tmp_path):
	inf = (fakedisc.FIXTURE / "i386/reactos.inf").read_bytes()
	iso = disc_with(tmp_path, {"i386/reactos.inf": inf.replace(b"world.txt=1\r\n", b"")})
	with pytest.raises(EngineError) as error:
		build(iso, tmp_path / "kit.tar", tmp_path / "work")
	assert error.value.code == "kit.mismatch"
	assert "world.txt" in error.value.message and "reactos.inf" in error.value.message and "reactos.cab" in error.value.message


def test_a_name_listed_twice_pairs_with_the_cabinets_copies_in_order():
	from remix_engine import cab

	listed = [("a.exe", 1), ("b.dll", 1), ("a.exe", 2)]
	stored = [("a.exe", 10), ("A.EXE", 10), ("b.dll", 5)]
	assert cab.pair("x.cab", listed, stored) == [0, 2, 1]


def test_base_json_reads_the_themes_wallpapers_boot_links_and_registry(opened):
	base = opened.base
	assert [theme["id"] for theme in base["themes"]] == ["dusk", "ember"]
	dusk = base["themes"][0]
	assert dusk["file"] == "reactos/Resources/Themes/Afterglow/dusk.theme"
	assert dusk["install_path"] == "%WINDIR%\\Resources\\Themes\\Afterglow\\dusk.theme"
	assert (dusk["color_style"], dusk["wallpaper"]) == ("Dusk", "Dusk.bmp")
	assert dusk["sha256"] == next(e["sha256"] for e in opened.disc_tree["files"] if e["path"] == dusk["file"])
	assert base["default_theme"] is None  # the synthetic themes name no style file
	assert [(w["name"], w["file"], w["live_path"]) for w in base["wallpapers"]] == [("Dusk", "Dusk.bmp", "reactos/Web/Wallpaper/Dusk.bmp")]
	assert base["boot"] == {
		"title": "ReactOS (Afterglow) Boot Media",
		"entries": {
			"Setup": "ReactOS (Afterglow) Setup (Text Mode)",
			"LiveImg": "ReactOS (Afterglow) Live Environment (Graphics Mode)",
			"LiveImg_RamDisk": "ReactOS (Afterglow) Live Environment - RamDisk",
		},
		"installed_entry": "ReactOS (Afterglow)",
	}
	assert base["live_links"] == []
	assert base["dir_ids"] == {"1": "", "2": "system32", "4": "Fonts", "82": "Resources/Themes/Afterglow"}
	assert base["registry"] == [
		{"root": "HKCU", "key": "Control Panel\\Desktop", "name": "FontSmoothing", "type": "REG_SZ", "data": "2"},
		{"root": "HKCU", "key": "Control Panel\\Desktop", "name": "FontSmoothingGamma", "type": "REG_DWORD", "data": "1400"},
	]  # the HKLM Run value in the file is not one the schema's keys own


def test_base_json_stops_at_the_debug_entries_and_reads_links_and_a_style_path(tmp_path):
	freeldr = b'[Display]\r\nTitleText=T\r\n\r\n[Operating Systems]\r\nSetup="S"\r\n==\r\n;; debug\r\nSetup_Debug="D"\r\n'
	theme = (
		b"[Control Panel\\Desktop]\r\nWallpaper=%SystemRoot%\\Web\\Wallpaper\\Dusk.bmp\r\n"
		b"[VisualStyles]\r\nPath=%WINDIR%\\x.msstyles\r\nColorStyle=Dusk\r\n"
	)
	registry = (
		"[AddReg]\r\n"
		'HKCU,"Control Panel\\Desktop","FontSmoothingType",0x00010003,0x00000001\r\n'
		'hkcu,"control panel\\desktop","FontSmoothingType",0x00010003,2\r\n'
	)
	iso = disc_with(
		tmp_path,
		{
			"freeldr.ini": freeldr,
			"reactos/Resources/Themes/Afterglow/dusk.theme": theme,
			"i386/registry.inf": b"\xff\xfe" + registry.encode("utf-16-le"),
		},
	)
	tree = tmp_path / "tree-edited.iso"  # the tree disc_with made
	(tree / "Profiles/All Users/Desktop").mkdir(parents=True)
	(tree / "Profiles/All Users/Desktop/Command Prompt.lnk").write_bytes(b"lnk")
	(tree / "Profiles/All Users/Desktop/notes.txt").write_bytes(b"x")
	iso = fakedisc.write_iso(tree, tmp_path / "links.iso")
	opened = kit.open(build(iso, tmp_path / "k.tar", tmp_path / "work"))
	assert opened.base["boot"]["entries"] == {"Setup": "S"} and opened.base["boot"]["title"] == "T"
	assert opened.base["default_theme"] == "%WINDIR%\\x.msstyles"
	assert [link["path"] for link in opened.base["live_links"]] == ["Profiles/All Users/Desktop/Command Prompt.lnk"]
	assert opened.base["registry"] == [  # a value that says "no clobber" keeps the first, the name is matched without case
		{"root": "HKCU", "key": "Control Panel\\Desktop", "name": "FontSmoothingType", "type": "REG_DWORD", "data": "1"}
	]
	assert iso.exists()


def test_the_readme_is_checked_against_the_fork(synthetic_iso, tmp_path):
	readme = (fakedisc.FIXTURE / "README-AFTERGLOW.txt").read_bytes()
	repository, commit = fork_checkout(tmp_path / "equal", readme)
	made = kit.open(build(synthetic_iso, tmp_path / "equal.tar", tmp_path / "work", fork=repository, fork_commit=commit))
	assert made.json["fork"] == {"repository": "liminal-hq-labs/afterglow-for-reactos", "commit": commit, "checked": "readme"}
	assert made.inventory["from"] == "checkout"
	assert any(source["id"] == "afterglow-for-reactos" and commit in source["url"] for source in made.sources["sources"])
	repository, commit = fork_checkout(tmp_path / "different", readme + b"more\r\n")
	with pytest.raises(EngineError) as error:
		build(synthetic_iso, tmp_path / "different.tar", tmp_path / "work", fork=repository, fork_commit=commit)
	assert error.value.code == "kit.mismatch" and error.value.subject == "docs/disc/README-AFTERGLOW.txt"
	assert not (tmp_path / "different.tar").exists()
	with pytest.raises(EngineError, match="--fork-commit"):
		build(synthetic_iso, tmp_path / "nocommit.tar", tmp_path / "work", fork=repository)


def test_a_commit_without_a_checkout_is_recorded_but_not_checked(synthetic_iso, tmp_path):
	made = kit.open(build(synthetic_iso, tmp_path / "k.tar", tmp_path / "work", fork_commit="ab" * 20))
	assert made.json["fork"]["commit"] == "ab" * 20 and made.json["fork"]["checked"] == "none"


def test_the_sources_catalogue_lists_nothing_it_has_not_pinned(opened):
	by_id = {source["id"]: source for source in opened.sources["sources"]}
	assert list(by_id) == ["reactos", "remix-folder"]  # the synthetic disc carries none of the optional or Afterglow components
	reactos = by_id["reactos"]
	assert reactos["url"] == "https://github.com/reactos/reactos/archive/822e8647792a2c43f033e3e00ed273d59f163c7b.tar.gz"
	assert (reactos["sha256"], reactos["size"], reactos["fetchable"], reactos["covers"]) == (None, None, True, ["reactos"])
	assert by_id["remix-folder"]["fetchable"] is False and by_id["remix-folder"]["url"] is None


def test_the_catalogue_of_a_disc_with_the_optional_files():
	inventory_document = {
		"components": [
			{"id": "reactos", "name": "ReactOS", "licence": "GPL", "source": "https://github.com/reactos/reactos/tree/" + "a" * 40},
			{"id": "wine-gecko", "name": "Gecko", "licence": "MPL", "source": "https://dl.winehq.org/g/wine-mozilla-2.40-src.tar.bz2"},
			{"id": "winevdm", "name": "WineVDM", "licence": "GPL-2.0", "source": "https://github.com/otya128/winevdm"},
			{"id": "afterfetch", "name": "Afterfetch", "licence": "MIT", "source": "https://github.com/liminal-hq-labs/afterfetch"},
			{"id": "afterglow-fork", "name": "Fork", "licence": "GPL", "source": "https://github.com/x/y/tree/" + "b" * 40},
		]
	}
	by_id = {source["id"]: source for source in kit.sources_document(inventory_document, None)["sources"]}
	assert list(by_id) == [
		"reactos",
		"afterfetch",
		"wine-gecko",
		"winevdm",
		"remix-folder",
		# the fork's own commit is not listed without one
	]
	assert by_id["wine-gecko"]["fetchable"] is True
	assert by_id["winevdm"]["fetchable"] is False and by_id["winevdm"]["url"] == "https://github.com/otya128/winevdm"
	assert by_id["afterfetch"]["fetchable"] is False
	listed = kit.sources_document(inventory_document, "b" * 40)["sources"]
	assert [source["id"] for source in listed][:2] == ["reactos", "afterglow-for-reactos"]


class _Response(io.BytesIO):
	def __enter__(self):
		return self

	def __exit__(self, *exc):
		return False


def test_measuring_sources_asks_first_and_fills_the_digest_and_size(tmp_path, monkeypatch, capsys):
	document = {
		"sources": [
			{"id": "a", "url": "https://example.invalid/a.tar", "sha256": None, "size": None, "fetchable": True},
			{"id": "b", "url": None, "fetchable": False},
		]
	}
	fetched = []

	def opener(url, timeout):
		fetched.append(url)
		return _Response(b"archive bytes")

	monkeypatch.setattr("sys.stdin", io.StringIO(""))  # not a terminal
	with pytest.raises(SystemExit) as stop:
		kit.measure_sources(document, tmp_path, yes=False, opener=opener)
	assert stop.value.code == 2 and fetched == []
	assert "https://example.invalid/a.tar" in capsys.readouterr().err
	kit.measure_sources(document, tmp_path, yes=True, opener=opener)
	assert fetched == ["https://example.invalid/a.tar"]
	assert document["sources"][0]["size"] == 13
	assert document["sources"][0]["sha256"] == hashlib.sha256(b"archive bytes").hexdigest()
	assert (tmp_path / "sources" / document["sources"][0]["sha256"]).read_bytes() == b"archive bytes"
	assert document["sources"][1].get("sha256") is None


def test_the_command_writes_the_kit_and_refuses_bad_arguments(synthetic_iso, tmp_path, capsys):
	work = tmp_path / "work"
	out = tmp_path / "out" / "kit.tar"
	assert cli.main(["--work", str(work), "kit", "--iso", str(synthetic_iso), "--out", str(out)]) == 0
	assert kit.open(out).json["kind"] == "afterglow-fork"
	assert cli.main(["--work", str(work), "kit", "--iso", str(synthetic_iso), "--out", str(out), "--fork", str(tmp_path)]) == 2
	assert cli.main(["--work", str(work), "kit", "--iso", str(synthetic_iso), "--out", str(out), "--yes"]) == 2
	assert cli.main(["--work", str(work), "kit", "--iso", str(tmp_path / "none.iso"), "--out", str(out)]) == 1
	assert "base.missing" in capsys.readouterr().err


def test_the_recipe_loads_the_kit_and_resolves_a_remix_on_it(opened, synthetic_kit, tmp_path):
	loaded = recipe.load_kit(synthetic_kit)
	assert loaded.kind == "afterglow-fork" and loaded.iso["sha256"] == opened.json["iso"]["sha256"]
	assert loaded.sha256 == opened.sha256 and set(loaded.sources) == {"reactos", "remix-folder"}
	remix = make_remix(tmp_path / "remix", {"base.iso_sha256": loaded.iso["sha256"]})
	resolved = recipe.load(remix, loaded)
	assert resolved.value("remix.title") == "Test"
	assert json.loads(canonical.dumps(opened.json))["schema"] == 1
