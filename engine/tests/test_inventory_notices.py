# The notices of the licence package: byte-equal goldens, CRLF, ASCII, and the unofficial line word for word.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import re
import shutil

import pytest

from inventory_support import CATALOGUE, FIXTURES, golden, make_kit
from remix_engine import inventory, notices, recipe, schema

UNOFFICIAL = b"It is not made, endorsed or supported by the ReactOS Project."


@pytest.fixture
def kit(tmp_path):
	return make_kit(tmp_path)


def remix(tmp_path, kit, name: str = "sunset", include: list[str] | None = None):
	folder = tmp_path / name
	shutil.copytree(FIXTURES / "remixes" / name, folder)
	if include is not None:
		text = (folder / "remix.toml").read_text()
		(folder / "remix.toml").write_text(text + f"\n[sources]\ninclude = {json.dumps(include)}\n")
	return recipe.load(folder, recipe.load_kit(kit))


def info(kit) -> tuple[dict, dict]:
	return json.loads((kit / "kit.json").read_text()), json.loads((kit / "base.json").read_text())


def check_text(data: bytes) -> None:
	data.decode("ascii")
	assert data.endswith(b"\r\n")
	assert b"\n" not in data.replace(b"\r\n", b"")


def test_the_readme_is_unofficial_and_not_legal_advice(tmp_path, kit):
	data = notices.render_readme(remix(tmp_path, kit), info(kit)[0])
	check_text(data)
	flat = b" ".join(data.split())
	assert UNOFFICIAL in flat
	assert b"This remix is unofficial." in flat
	assert b"It is not legal advice." in flat
	assert data == golden("readme-sunset.txt", data)


def test_the_changes_come_from_explain(tmp_path, kit):
	resolved = remix(tmp_path, kit)
	data = notices.render_changes(resolved)
	check_text(data)
	for change in resolved.changed():
		assert change.words.rstrip(".").encode() in b" ".join(data.split())
	assert data == golden("changes-sunset.txt", data)


def test_a_plain_remix_changes_only_its_title(tmp_path, kit):
	data = notices.render_changes(remix(tmp_path, kit, "minimal"))
	assert b'The remix is titled "Plain" in its notices.' in data
	assert data == golden("changes-minimal.txt", data)


def test_a_remix_with_no_changes_says_so():
	class Nothing:
		kit = None

		def value(self, key):
			return schema.SCALAR_KEYS[key].default if key in schema.SCALAR_KEYS and key.startswith("trim.") else "Same"

		def changed(self):
			return []

	assert b"This remix changes nothing: the disc is the base as it is." in notices.render_changes(Nothing())


@pytest.mark.parametrize(
	("variant", "include"),
	[("none", []), ("some", ["reactos"]), ("all", ["reactos", "winevdm", "wine-gecko"])],
)
def test_source_in_its_three_variants(tmp_path, kit, variant, include):
	resolved = remix(tmp_path, kit, include=include)
	assert notices.packaging(resolved, CATALOGUE) == variant
	result = inventory.with_remix(inventory.base(kit), resolved)
	data = notices.render_source(resolved, info(kit)[0], result, CATALOGUE)
	check_text(data)
	assert b"Written offer" in data
	flat = b" ".join(data.split())
	if variant == "none":
		assert b"No source archives are packaged" in flat
	else:
		assert b"source/reactos-abababab.tar" in data
		assert (b"The rest are not packaged" in flat) == (variant == "some")
	assert data == golden(f"source-{variant}-sunset.txt", data)


@pytest.mark.parametrize(
	("entry", "name"),
	[
		(
			{"id": "reactos", "url": "https://x.invalid/a/reactos-0.4.16.tar.gz?dl=1", "sha256": "3f2a9c41" + "0" * 56},
			"reactos-3f2a9c41.tar.gz",
		),
		({"id": "wine-gecko", "url": "https://x.invalid/gecko.TAR.BZ2", "sha256": "cd" * 32}, "wine-gecko-cdcdcdcd.tar.bz2"),
		({"id": "odd_id.x", "url": "https://x.invalid/blob", "sha256": "ef" * 32}, "odd-id-x-efefefef.tar"),
		({"id": "remix-folder", "url": None, "sha256": None}, "remix-folder.tar"),
	],
)
def test_packaged_names_are_the_ones_remix_sources_writes(entry, name):
	# The same vectors are in `crates/remix-sources/src/package.rs`, which makes the files.
	assert notices.packaged_name(entry) == name


@pytest.mark.parametrize("include", [["reactos", "winevdm", "wine-gecko"], ["reactos"]])
def test_every_file_source_txt_names_is_one_remix_sources_writes(tmp_path, kit, include):
	resolved = remix(tmp_path, kit, include=include)
	result = inventory.with_remix(inventory.base(kit), resolved)
	data = notices.render_source(resolved, info(kit)[0], result, CATALOGUE).decode()
	named = sorted(set(re.findall(r"source/(\S+?)\s", data)))
	written = sorted(name for name in (notices.packaged_name(e) for e in CATALOGUE if e["id"] in include) if name)
	assert named == written


def test_a_source_not_yet_measured_is_not_given_a_file_name(tmp_path, kit):
	resolved = remix(tmp_path, kit, include=["winevdm"])
	result = inventory.with_remix(inventory.base(kit), resolved)
	data = notices.render_source(resolved, info(kit)[0], result, CATALOGUE)
	assert b"named once its SHA-256 is measured" in b" ".join(data.split())
	assert b"source/winevdm" not in data


def test_the_source_carries_the_remixers_contact(tmp_path, kit):
	resolved = remix(tmp_path, kit)
	result = inventory.base(kit)
	assert b"scott@example.invalid" in notices.render_source(resolved, info(kit)[0], result)
	assert b"contact" not in notices.render_source(remix(tmp_path, kit, "minimal"), info(kit)[0], result)


def test_credits_name_every_wallpaper(tmp_path, kit):
	resolved = remix(tmp_path, kit)
	kit_info, base_info = info(kit)
	result = inventory.with_remix(inventory.base(kit), resolved)
	data = notices.render_credits(resolved, result, base_info)
	check_text(data)
	for name in ("Dusk", "Ember", "Lake"):
		assert f"* {name}:".encode() in data
	assert b"Lake: added by Scott Morris, licence not declared, from wallpapers/lake.jpg" in b" ".join(data.split())
	assert data == golden("credits-sunset.txt", data)


def test_non_ascii_text_becomes_ascii(tmp_path, kit):
	assert notices.ascii_text("Café — 日本") == "Cafe - ??"
	folder = tmp_path / "accent"
	shutil.copytree(FIXTURES / "remixes" / "minimal", folder)
	(folder / "remix.toml").write_text((folder / "remix.toml").read_text().replace("Plain", "Café"))
	data = notices.render_readme(recipe.load(folder, recipe.load_kit(kit)), info(kit)[0])
	data.decode("ascii")
	assert b"Cafe" in data
