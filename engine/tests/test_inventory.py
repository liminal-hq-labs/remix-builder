# The base inventory of the synthetic kit, the coverage gate, one test per overlap rule, the fork checkout, and the remix's part.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import json
import shutil
import subprocess
from pathlib import Path

import pytest

from inventory_support import FIXTURES, golden, make_kit, table, trees
from remix_engine import canonical, inventory, recipe
from remix_engine.errors import EngineError
from test_recipe_support import make_remix


@pytest.fixture
def kit(tmp_path):
	return make_kit(tmp_path)


def ids(result: dict) -> list[str]:
	return [component["id"] for component in result["components"]]


def owner(result: dict, path: str) -> str | None:
	found = [c["id"] for c in result["components"] if any(inventory.matches(p, path) for p in c["paths"])]
	chosen = {entry["path"]: entry["component"] for entry in result["files"]}
	return chosen.get(path) or (found[0] if len(found) == 1 else None)


def test_golden_inventory_of_the_synthetic_kit(kit):
	result = inventory.base(kit)
	assert canonical.dumps_bytes(result) == golden("inventory-synthetic.json", canonical.dumps_bytes(result))


def test_coverage_of_the_synthetic_kit_is_empty(kit):
	disc, cabinet = trees(kit)
	assert inventory.coverage(inventory.base(kit), disc, cabinet) == []
	assert inventory.missing_texts(inventory.base(kit), disc) == [
		"reactos: COPYING.ARM",
		"reactos: COPYING.LIB",
		"reactos: COPYING3",
		"reactos: COPYING3.LIB",
		"wine-gecko: COPYING.LIB",
	]


def test_the_table_is_named_in_the_output(kit):
	assert inventory.base(kit)["from"] == "table"


def test_components_the_disc_does_not_carry_are_left_out(kit):
	assert {"afterglow-porchlight", "afterfetch"}.isdisjoint(ids(inventory.base(kit)))
	assert {"reactos", "afterglow-fork", "wine-gecko", "winevdm", "droid", "afterglow-savers", "afterglow-ui-font"} <= set(
		ids(inventory.base(kit))
	)


def test_a_file_with_no_component_is_in_coverage(tmp_path):
	kit = make_kit(tmp_path)
	disc, cabinet = trees(kit)
	result = inventory.base(kit)
	disc["files"].append({"path": "extras/mystery.bin", "size": 1, "sha256": "0" * 64})
	cabinet["files"].append({"name": "mystery.dll", "dir_id": 1, "dir": "", "size": 1, "sha256": "0" * 64})
	# The stock components are broad, so narrow the base to see the gate: a table with no `reactos`.
	narrow = inventory.base(kit, table=table({"id": "only-i386", "paths": ["i386/**"], "always": True}), disc=disc, cabinet=cabinet)
	problems = inventory.coverage(narrow, disc, cabinet)
	assert "extras/mystery.bin: covered by no component" in problems
	assert "C:/ReactOS/mystery.dll: covered by no component" in problems
	assert inventory.coverage(result, disc, cabinet) == [
		"extras/mystery.bin: covered by no component",
	]


def test_a_new_cabinet_file_is_covered_by_reactos(kit):
	disc, cabinet = trees(kit)
	cabinet["files"].append({"name": "mystery.dll", "dir_id": 1, "dir": "system32", "size": 1, "sha256": "0" * 64})
	assert inventory.coverage(inventory.base(kit), disc, cabinet) == []


# ---- the overlap rules: the files list says who wins, and a tie is a coverage problem ------------------------------------------------


def overlap(tmp_path, first: dict, second: dict, paths: list[str]):
	kit = make_kit(tmp_path, extra_disc={path: b"x\n" for path in paths})
	disc, cabinet = trees(kit)
	disc["files"] = [entry for entry in disc["files"] if entry["path"] in paths]
	cabinet["files"] = []
	result = inventory.base(kit, table=table({**first, "always": True}, {**second, "always": True}), disc=disc, cabinet=cabinet)
	return result, disc, cabinet


def test_no_wildcard_beats_a_single_star(tmp_path):
	result, disc, cabinet = overlap(
		tmp_path, {"id": "a", "paths": ["reactos/*.ini"]}, {"id": "b", "paths": ["reactos/b.ini"]}, ["reactos/b.ini"]
	)
	assert result["files"] == [{"path": "reactos/b.ini", "component": "b"}]
	assert inventory.coverage(result, disc, cabinet) == []


def test_a_single_star_beats_a_double_star(tmp_path):
	result, disc, cabinet = overlap(
		tmp_path, {"id": "a", "paths": ["reactos/**"]}, {"id": "b", "paths": ["reactos/*.ini"]}, ["reactos/b.ini"]
	)
	assert result["files"] == [{"path": "reactos/b.ini", "component": "b"}]
	assert inventory.coverage(result, disc, cabinet) == []


def test_the_longer_literal_text_wins_between_equal_wildcards(tmp_path):
	result, _, _ = overlap(
		tmp_path, {"id": "a", "paths": ["reactos/**"]}, {"id": "b", "paths": ["reactos/system32/**"]}, ["reactos/system32/b.dll"]
	)
	assert result["files"] == [{"path": "reactos/system32/b.dll", "component": "b"}]


def test_a_file_found_by_hash_beats_a_literal_path_of_another_component(tmp_path):
	digest = hashlib.sha256(b"x\n").hexdigest()
	result, disc, cabinet = overlap(
		tmp_path,
		{"id": "a", "paths": ["reactos/b.ini"]},
		{"id": "b", "paths": [], "match_sha256": [digest]},
		["reactos/b.ini"],
	)
	assert result["files"] == [{"path": "reactos/b.ini", "component": "b"}]
	assert inventory.coverage(result, disc, cabinet) == []


def test_a_file_found_by_name_is_matched_without_case(tmp_path):
	result, _, _ = overlap(
		tmp_path, {"id": "a", "paths": ["reactos/**"]}, {"id": "b", "paths": [], "match_names": ["B.INI"]}, ["reactos/b.ini"]
	)
	assert result["files"] == [{"path": "reactos/b.ini", "component": "b"}]
	assert next(c for c in result["components"] if c["id"] == "b")["paths"] == ["reactos/b.ini"]


def test_two_equally_specific_components_are_a_coverage_problem(tmp_path):
	result, disc, cabinet = overlap(
		tmp_path, {"id": "a", "paths": ["reactos/*.ini"]}, {"id": "b", "paths": ["reactos/?.ini"]}, ["reactos/b.ini"]
	)
	assert result["files"] == []
	problems = inventory.coverage(result, disc, cabinet)
	assert len(problems) == 1 and problems[0].startswith("reactos/b.ini: covered by 2 components (a, b)")


def test_order_in_the_table_never_decides(tmp_path):
	first, _, _ = overlap(
		tmp_path / "one", {"id": "a", "paths": ["reactos/**"]}, {"id": "b", "paths": ["reactos/b.ini"]}, ["reactos/b.ini"]
	)
	second, _, _ = overlap(
		tmp_path / "two", {"id": "b", "paths": ["reactos/b.ini"]}, {"id": "a", "paths": ["reactos/**"]}, ["reactos/b.ini"]
	)
	assert first["files"] == second["files"] == [{"path": "reactos/b.ini", "component": "b"}]


def test_globs():
	assert inventory.matches("reactos/**", "reactos/system32/x.dll")
	assert not inventory.matches("reactos/*", "reactos/system32/x.dll")
	assert inventory.matches("reactos/system32/AG*.SCR", "reactos/system32/aglogon.scr")
	assert inventory.matches("C:/ReactOS/**", "C:/ReactOS/Fonts/x.ttf")
	assert not inventory.matches("i386/**", "i386")


# ---- the fork's checkout --------------------------------------------------------------------------------------------------------------


def fork_checkout(folder: Path, art_sha: str) -> tuple[Path, str]:
	repository = folder / "fork"
	(repository / "assets" / "afterglow").mkdir(parents=True)
	assets = repository / "assets" / "afterglow"
	(assets / "art-provenance.json").write_text(
		json.dumps(
			{
				"source": {"repo": "liminal-hq/afterglow-themes", "commit": "e" * 40},
				"files": [
					{
						"path": "media/wallpapers/Dusk.bmp",
						"sha256": art_sha,
						"licence": "Apache-2.0 OR MIT",
						"module_licence": "GPL-2.0-or-later",
					}
				],
			}
		)
	)
	(assets / "savers.toml").write_text(
		'[source]\nrepo = "liminal-hq-labs/afterglow-savers"\ncommit = "' + "5" * 40 + '"\n[[file]]\nname = "AGLOGON.SCR"\n'
	)
	(assets / "fonts.toml").write_text(
		'[source]\nurl = "https://example.invalid/Selawik.zip"\nversion = "9.9"\n[[font]]\nfile = "media/fonts/aglui.ttf"\n'
	)
	(assets / "optional.toml").write_text('[[file]]\nname = "winevdm_setup.exe"\nsource = "https://example.invalid/otvdm"\n')
	(assets / "apps.toml").write_text(
		'[source.porchlight]\nrepo = "liminal-hq-labs/afterglow-porchlight"\ncommit = "' + "7" * 40 + '"\n'
		'[[file]]\nsource = "porchlight"\nname = "AGPORCH.EXE"\n'
	)
	environment = {
		"GIT_AUTHOR_NAME": "t",
		"GIT_AUTHOR_EMAIL": "t@example.invalid",
		"GIT_COMMITTER_NAME": "t",
		"GIT_COMMITTER_EMAIL": "t@example.invalid",
	}
	subprocess.run(["git", "init", "-q", str(repository)], check=True)
	subprocess.run(["git", "-C", str(repository), "add", "."], check=True)
	subprocess.run(
		["git", "-C", str(repository), "commit", "-q", "-m", "fork"], check=True, env={**environment, "PATH": shutil.os.environ["PATH"]}
	)
	commit = subprocess.run(["git", "-C", str(repository), "rev-parse", "HEAD"], check=True, capture_output=True, text=True).stdout.strip()
	return repository, commit


def with_commit(kit: Path, commit: str) -> None:
	info = json.loads((kit / "kit.json").read_text())
	info["fork"]["commit"] = commit
	(kit / "kit.json").write_text(json.dumps(info))


def test_the_checkout_gives_the_pins_and_the_art_files(tmp_path):
	dusk = hashlib.sha256((FIXTURES / "synthetic-fork" / "reactos/Web/Wallpaper/Dusk.bmp").read_bytes()).hexdigest()
	repository, commit = fork_checkout(tmp_path, dusk)
	kit = make_kit(tmp_path, extra_disc={"reactos/system32/AGPORCH.EXE": b"tour\n"})
	with_commit(kit, commit)
	result = inventory.base(kit, repository)
	by_id = {c["id"]: c for c in result["components"]}
	assert result["from"] == "checkout"
	assert by_id["afterglow-themes"]["version"] == "e" * 40
	assert by_id["afterglow-themes"]["paths"] == ["reactos/Web/Wallpaper/Dusk.bmp"]
	assert by_id["afterglow-themes"]["credits"][-1].endswith("licence: GPL-2.0-or-later.")
	assert by_id["afterglow-savers"]["version"] == "5" * 40
	assert by_id["afterglow-porchlight"]["paths"] == ["reactos/system32/AGPORCH.EXE"]
	assert by_id["afterglow-porchlight"]["source"] == f"https://github.com/liminal-hq-labs/afterglow-porchlight/tree/{'7' * 40}"
	assert by_id["afterglow-ui-font"]["source"] == "https://example.invalid/Selawik.zip"
	assert by_id["winevdm"]["source"] == "https://example.invalid/otvdm"
	assert by_id["afterglow-fork"]["version"] == commit
	assert {"path": "reactos/Web/Wallpaper/Dusk.bmp", "component": "afterglow-themes"} in result["files"]
	disc, cabinet = trees(kit)
	assert inventory.coverage(result, disc, cabinet) == []


def test_a_checkout_without_the_commit_is_refused(tmp_path):
	repository, _ = fork_checkout(tmp_path, "0" * 64)
	kit = make_kit(tmp_path)
	with_commit(kit, "0" * 40)
	with pytest.raises(EngineError) as error:
		inventory.base(kit, repository)
	assert error.value.code == "kit.mismatch"


def test_a_kit_with_no_fork_commit_uses_the_table_even_with_a_checkout(tmp_path):
	repository, _ = fork_checkout(tmp_path, "0" * 64)
	kit = make_kit(tmp_path)
	with_commit(kit, None)
	assert inventory.base(kit, repository)["from"] == "table"


def test_reading_the_checkout_changes_nothing_in_it(tmp_path):
	repository, commit = fork_checkout(tmp_path, "0" * 64)
	kit = make_kit(tmp_path)
	with_commit(kit, commit)
	before = subprocess.run(["git", "-C", str(repository), "status", "--porcelain"], capture_output=True, text=True).stdout
	inventory.base(kit, repository)
	assert subprocess.run(["git", "-C", str(repository), "status", "--porcelain"], capture_output=True, text=True).stdout == before == ""


# ---- the remix's part -----------------------------------------------------------------------------------------------------------------


def sunset(tmp_path) -> Path:
	folder = tmp_path / "sunset"
	shutil.copytree(FIXTURES / "remixes" / "sunset", folder)
	return folder


def test_a_declared_component_and_an_undeclared_file(tmp_path, kit):
	folder = sunset(tmp_path)
	text = (folder / "remix.toml").read_text()
	text += '\n[[files]]\nsource = "files/Quill/QUILL32.EXE"\ndestination = "C:\\\\Notes\\\\notes.exe"\n'
	(folder / "remix.toml").write_text(text)
	resolved = recipe.load(folder, recipe.load_kit(kit))
	result = inventory.with_remix(inventory.base(kit), resolved)
	quill = next(c for c in result["components"] if c["id"] == "quill")
	assert quill["origin"] == "remix" and quill["licence"] == "MIT"
	assert quill["licence_texts"] == ["quill-LICENSE-MIT"]
	assert quill["paths"] == ["C:/Quill/QUILL32.EXE"]
	assert {"path": "C:/Quill/QUILL32.EXE", "component": "quill"} in result["files"]
	assert [entry["path"] for entry in result["undeclared"] if entry["source"].startswith("files/")] == ["C:/Notes/notes.exe"]
	assert [(w["code"], w["subject"]) for w in inventory.warnings(result)] == [
		("WARN-UNDECLARED", "files/Quill/QUILL32.EXE"),
		("WARN-UNDECLARED", "wallpapers/lake.bmp"),
	]
	assert inventory.warnings(inventory.base(kit)) == []


def test_extra_wallpapers_are_listed_as_files(tmp_path, kit):
	resolved = recipe.load(sunset(tmp_path), recipe.load_kit(kit))
	result = inventory.with_remix(inventory.base(kit), resolved)
	assert {entry["path"] for entry in result["undeclared"]} == {"reactos/Web/Wallpaper/Lake.bmp", "C:/ReactOS/Web/Wallpaper/Lake.bmp"}


def test_a_remix_component_may_not_reuse_a_base_id(tmp_path, kit):
	folder = make_remix(tmp_path / "dup", {"remix.title": "T"}, {"components": [{"id": "reactos", "licence": "MIT"}]})
	with pytest.raises(EngineError):
		inventory.with_remix(inventory.base(kit), recipe.load(folder, recipe.load_kit(kit)))


def test_the_command_writes_the_inventory(tmp_path, kit, capsys):
	from remix_engine import cli

	out = tmp_path / "inventory.json"
	status = cli.main(["--work", str(tmp_path / "work"), "inventory", "--kit", str(kit), "--dir", str(sunset(tmp_path)), "--out", str(out)])
	assert status == 0
	written = json.loads(out.read_text())
	assert written["schema"] == 1 and "quill" in ids(written) and written["undeclared"]
	assert out.read_bytes() == canonical.dumps_bytes(written)
	assert "WARN-UNDECLARED" in capsys.readouterr().err


@pytest.mark.skipif(shutil.which("cabextract") is None or shutil.which("gcab") is None, reason="needs cabextract and gcab")
def test_the_cabinet_listing_and_its_cache(tmp_path):
	source = tmp_path / "members"
	source.mkdir()
	for name, data in {"hello.txt": b"hello\n", "world.txt": b"world\n"}.items():
		(source / name).write_bytes(data)
	cabinet = tmp_path / "reactos.cab"
	subprocess.run(["gcab", "-c", "-z", str(cabinet), "hello.txt", "world.txt"], check=True, capture_output=True, cwd=source)
	data = (FIXTURES / "synthetic-fork" / "i386" / "reactos.inf").read_bytes()
	document = inventory.cab_tree(cabinet, data, tmp_path / "work")
	assert [(f["name"], f["dir"], f["size"], f["sha256"]) for f in document["files"]] == [
		("hello.txt", "", 6, hashlib.sha256(b"hello\n").hexdigest()),
		("world.txt", "", 6, hashlib.sha256(b"world\n").hexdigest()),
	]
	cached = tmp_path / "work" / "extract" / document["sha256"] / "cab-tree.json"
	assert cached.is_file()
	assert inventory.cab_tree(cabinet, b"", tmp_path / "work") == document  # served from the cache, so the INF is not read again
