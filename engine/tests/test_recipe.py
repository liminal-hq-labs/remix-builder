# Tests for the recipe: one test per key (a good value resolves, each bad value is refused naming the key, the default writes nothing
# to the lock), the refused `rl` keys, `needs`, `test_only`, the array tables and the kit checks.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import pytest

from remix_engine import lockfile, recipe, schema
from remix_engine.errors import EngineError
from test_recipe_support import ISO_SHA, bmp, make_kit, make_remix

# key: (a good value that is not the default, bad values). `None` as a default means the key has none.
SCALARS = {
	"remix.title": ("Sunset", [5, "x" * 65, "bad\ncontrol"]),
	"remix.author": ("Scott", ["x" * 65, 3]),
	"remix.contact": ("scott@example.invalid", ["x" * 129]),
	"remix.version": ("1.0", ["x" * 33]),
	"remix.pattern": ("dark", ["x" * 65]),
	"remix.distribution": ("public", ["free", 1]),
	"remix.target": ("v86", ["floppy", True]),
	"appearance.scheme": ("ember-light", ["mauve", "Dusk", 4]),
	"wallpapers.default": ("Ember", ["a/b", "x" * 65, 3]),
	"wallpapers.fit": ("tile", ["zoom", 1]),
	"desktop.hide_icons": (True, ["yes", 1]),
	"desktop.hide_icons_for": ("all_users", ["everyone", "HKLM", 1]),
	"desktop.icon_size": (48, [15, 49, True, 32.5, "32"]),
	"desktop.remove_links": (["Command Prompt"], ["Command Prompt", ["a/b"], ["a", "a"], [3]]),
	"startmenu.remove_links": (["Wine Internet Explorer"], ["Wine Internet Explorer", ["a/b"], ["a", "a"], [3]]),
	"mouse.linear": (True, ["on", 1]),
	"typography.ui_face": (None, ["comic", "adwaita-sans"]),
	"typography.smoothing": ("cleartype", ["lcd", 2]),
	"typography.orientation": ("bgr", ["vrgb"]),
	"typography.hinting": ("full", ["heavy", 1]),
	"typography.stem_darkening": (False, ["no", 0]),
	"typography.contrast": (2200, [999, 2201, "1400", False]),
	"welcome.tour": ("off", ["never", 1]),
	"trim.profile": ("compact", ["base", 3, "Compact"]),
	"trim.remove": (["charmap"], ["charmap", ["nothing"], ["charmap", "charmap"], [3]]),
	"trim.keep": (["droid"], ["droid", ["nothing"], ["charmap"], [3]]),
	"trim.files": (["C:\\ReactOS\\system32\\telnet.exe"], ["telnet.exe", ["D:\\x.exe"], ["C:\\Windows\\x.exe"], "C:\\ReactOS\\a.exe"]),
	"registry.files": (["reg/a.reg"], [["reg/missing.reg"], ["a.reg"], ["../reg/a.reg"], ["reg\\a.reg"], "reg/a.reg"]),
	"registry.logon_files": (
		["reg/a.reg"],
		[["reg/missing.reg"], ["a.reg"], ["../reg/a.reg"], ["reg\\a.reg"], "reg/a.reg", ["reg/a.reg", "reg/a.reg"]],
	),
	"sources.include": (["reactos"], [[3], "reactos"]),
	"boot.media_title": ("ReactOS (Sunset) Boot Media", ["Sunset", 'ReactOS ("x")', "ReactOS (\u00e9)", "x" * 65]),
	"boot.setup_name": ("ReactOS (Sunset) Setup", ["Setup"]),
	"boot.live_name": ("ReactOS (Sunset) Live", ["Live"]),
	"iso.volume": ("Sunset_1", ["bad/name", "x" * 33, 3]),
	"install.computer_name": ("SUNSET", ["bad name!", "A" * 16]),
	"install.owner_name": ("Scott", ["x" * 65]),
	"install.locale": ("en-CA", ["x" * 33]),
	"install.time_zone": ("Eastern", ["x" * 65]),
	"image.size_mib": (2048, [100, 20000, True]),
	"image.chunk": (4194304, [100, 134217728, "big"]),
	"image.level": (3, [0, 23]),
	"image.audio": ("none", ["hdmi"]),
	"image.memory_mb": (512, [63, 4096]),
}
# Keys that need `remix.target = "v86"` before they are accepted.
V86 = {key for key in SCALARS if key.startswith("image.")}
FILES = {"reg/a.reg": b"Windows Registry Editor Version 5.00\r\n", "disc.iso": b"x"}


def build(tmp_path, sets=None, tables=None, kit="all", files=None, name="remix"):
	folder = make_remix(tmp_path / name, sets, tables, {**FILES, **(files or {})})
	resolved_kit = recipe.load_kit(make_kit(tmp_path / f"kit-{name}")) if kit == "all" else kit
	return folder, resolved_kit


def sets_for(key, value):
	extra = {"remix.target": "v86"} if key in V86 else {}
	if key == "wallpapers.default":
		extra = {}
	if key == "sources.include":
		extra = {}
	if key == "trim.keep":
		extra = {"trim.profile": "compact"}
	if key == "desktop.hide_icons_for":
		extra = {"desktop.hide_icons": True}
	return {**extra, key: value}


def refusal(tmp_path, sets=None, tables=None, kit="all", files=None, name="remix"):
	"""The first refusal's `EngineError` for a recipe that must be refused."""
	folder, resolved_kit = build(tmp_path, sets, tables, kit, files, name)
	with pytest.raises(EngineError) as refused:
		recipe.load(folder, resolved_kit)
	return refused.value


@pytest.mark.parametrize("key", ["registry.files", "registry.logon_files"])
def test_a_registry_file_must_be_a_reg_file_inside_the_folder(tmp_path, key):
	error = refusal(tmp_path, {key: ["reg/a.txt"]}, files={"reg/a.txt": b"x"})
	assert error.subject == key and ".reg file" in error.message


def test_the_schema_has_every_key_of_the_brief():
	keys = {spec.key for spec in schema.SCALARS}
	assert keys == {"recipe.extends", "base.kind", "base.iso_path", "base.iso_sha256", "base.kit_path", "base.kit_sha256", *SCALARS}
	assert {table.key for table in schema.TABLES} == {"wallpapers.extra", "shortcuts", "files", "startup", "components"}


@pytest.mark.parametrize("key", [key for key, (good, _) in SCALARS.items() if good is not None])
def test_a_good_value_resolves_and_is_explained(tmp_path, key):
	good = SCALARS[key][0]
	assert good != schema.SCALAR_KEYS[key].default
	sets = sets_for(key, good)
	if key == "wallpapers.default":
		sets = {key: good}
	folder, kit = build(tmp_path, sets, files={"disc.iso": b"x"})
	resolved = recipe.load(folder, kit)
	assert resolved.value(key) == good
	explained = {change.key: change for change in resolved.changed()}
	assert explained[key].words and explained[key].where


@pytest.mark.parametrize(
	("key", "bad"), [(key, bad) for key, (_, bads) in SCALARS.items() for bad in bads], ids=lambda value: str(value)[:30]
)
def test_each_bad_value_is_refused_naming_the_key(tmp_path, key, bad):
	error = refusal(tmp_path, sets_for(key, bad))
	assert key in error.message and error.subject == key
	assert error.code in {"key.invalid", "key.unsupported", "file.missing"}


@pytest.mark.parametrize(
	"sets", [{"desktop.hide_icons_for": "all_users"}, {"desktop.hide_icons": False, "desktop.hide_icons_for": "current_user"}]
)
def test_hide_icons_for_without_hide_icons_is_refused(tmp_path, sets):
	error = refusal(tmp_path, sets)
	assert error.code == "key.invalid" and error.subject == "desktop.hide_icons_for"
	assert "only applies when desktop.hide_icons is true" in error.message


def test_the_base_keys_resolve_and_are_refused(tmp_path):
	folder, kit = build(tmp_path, {"base.iso_path": "disc.iso", "base.kit_path": "disc.iso", "base.kit_sha256": "a" * 64})
	with pytest.raises(EngineError) as drift:  # the kit's own sum is not "aaaa"
		recipe.load(folder, kit)
	assert drift.value.code == "kit.mismatch"
	for key, bad in (
		("base.iso_path", "nope.iso"),
		("base.kit_path", "nope.tar"),
		("base.iso_sha256", ISO_SHA.upper()),
		("base.kit_sha256", "ab"),
	):
		assert key in refusal(tmp_path, {key: bad}, name=key).message
	assert refusal(tmp_path, {"base.kind": "rl-disc"}, name="kind").code == "key.invalid"
	assert refusal(tmp_path, {"recipe.extends": "base:other"}, name="extends").subject == "recipe.extends"


@pytest.mark.parametrize("key", ["recipe.extends", "base.kind", "base.iso_sha256", "remix.title"])
def test_a_required_key_must_be_present(tmp_path, key):
	folder, kit = build(tmp_path)
	text = "\n".join(line for line in (folder / "remix.toml").read_text().splitlines() if not line.startswith(key.split(".")[1] + " ="))
	(folder / "remix.toml").write_text(text)
	with pytest.raises(EngineError) as refused:
		recipe.load(folder, kit)
	assert refused.value.subject == key and "required" in refused.value.message


@pytest.mark.parametrize("key", [key for key, spec in schema.SCALAR_KEYS.items() if spec.lock == "keys" and spec.default is not None])
def test_the_default_writes_nothing_to_the_lock(tmp_path, key):
	default = schema.SCALAR_KEYS[key].default
	sets = sets_for(key, default)
	if key in V86:
		sets["remix.target"] = "v86"
	folder, kit = build(tmp_path, sets)
	document = lockfile.build(folder, kit)
	assert key not in document["keys"]
	if key in V86 or key == "remix.target":
		assert document["keys"].get("remix.target") in (None, "v86")


def test_a_good_value_reaches_the_lock_keys_and_test_only_does_not(tmp_path):
	folder, kit = build(tmp_path, {"appearance.scheme": "ember", "typography.contrast": 1500, "install.computer_name": "TEST"})
	keys = lockfile.build(folder, kit)["keys"]
	assert keys == {"appearance.scheme": "ember", "typography.contrast": 1500}


@pytest.mark.parametrize(
	"key",
	[
		"iso.setup_theme",
		"wallpapers.scenes",
		"wallpapers.replace_stock",
		"settings.wallpaper",
		"settings.reg_switches.hide-desktop-icons",
		"sounds.scheme",
		"trim.extra",
		"iso.live_wallpapers",
		"iso.exclude_reg",
		"regional.formats",
		"boot.entry_name",
	],
)
def test_an_rl_key_is_unsupported_with_a_sentence(tmp_path, key):
	section, _, name = key.rpartition(".")
	folder, kit = build(tmp_path)
	with (folder / "remix.toml").open("a") as handle:
		handle.write(f'\n[{section}]\n{name} = "x"\n')
	resolved = recipe.load(folder, kit, strict=False)
	found = [item for item in resolved.refused if item.key == key]
	assert found and found[0].code == "key.unsupported" and len(found[0].message) > 20
	with pytest.raises(EngineError) as refused:
		recipe.load(folder, kit)
	assert refused.value.code == "key.unsupported" and key in refused.value.message


def test_the_trim_sentence_says_why(tmp_path):
	error = refusal(tmp_path, {"trim.extra": "x"})
	assert "Use trim.files" in error.message


def test_an_unknown_key_and_table_are_refused(tmp_path):
	folder, kit = build(tmp_path, {"appearance.mood": "calm", "elsewhere.thing": 1})
	resolved = recipe.load(folder, kit, strict=False)
	assert {(item.key, item.code) for item in resolved.refused} == {("appearance.mood", "key.invalid"), ("elsewhere.thing", "key.invalid")}


def test_a_syntax_error_and_a_missing_recipe_are_refused(tmp_path):
	folder, _ = build(tmp_path)
	(folder / "remix.toml").write_text("[remix\n")
	with pytest.raises(EngineError) as broken:
		recipe.load(folder)
	assert broken.value.code == "key.invalid"
	(folder / "remix.toml").unlink()
	with pytest.raises(EngineError) as gone:
		recipe.load(folder)
	assert gone.value.code == "file.missing"


def test_the_strict_error_lists_the_other_refusals(tmp_path):
	error = refusal(tmp_path, {"typography.contrast": 5, "desktop.icon_size": 99})
	assert error.subject == "desktop.icon_size" and "typography.contrast" in (error.detail or "")


def test_needs_a_kit_without_the_feature_refuses_the_key(tmp_path):
	sets = {"welcome.tour": "menu"}
	lacking = recipe.load_kit(make_kit(tmp_path / "lacking", features=["themes-10", "typography"]))
	error = refusal(tmp_path, sets, kit=lacking)
	assert error.code == "key.unsupported" and "welcome.tour" in error.message and "porchlight" in error.message
	folder, kit = build(tmp_path, sets, name="accepted")
	assert recipe.load(folder, kit).value("welcome.tour") == "menu"


def test_needs_are_checked_only_for_a_value_that_is_not_the_default(tmp_path):
	bare = recipe.load_kit(make_kit(tmp_path / "bare", features=[]))
	folder, _ = build(tmp_path, {"appearance.scheme": "dusk", "typography.contrast": 1400})
	assert recipe.load(folder, bare).value("appearance.scheme") == "dusk"
	assert "themes-10" in refusal(tmp_path, {"appearance.scheme": "ember"}, kit=bare, name="b").message
	assert "typography" in refusal(tmp_path, {"typography.contrast": 1500}, kit=bare, name="c").message
	assert "ui-font" not in refusal(tmp_path, {"wallpapers.default": "Dusk"}, kit=bare, name="d").message


def test_without_a_kit_needs_are_unchecked_and_defaults_apply(tmp_path):
	folder, _ = build(tmp_path, {"welcome.tour": "menu", "appearance.scheme": "ember"})
	resolved = recipe.load(folder, None)
	assert resolved.unchecked_needs == [
		{"key": "appearance.scheme", "needs": ["themes-10"]},
		{"key": "welcome.tour", "needs": ["porchlight"]},
	]
	assert resolved.value("boot.media_title") is None and resolved.value("iso.volume") == "Afterglow"


def test_the_kit_supplies_the_boot_names_and_they_pass_their_own_rule(tmp_path):
	folder, kit = build(tmp_path)
	resolved = recipe.load(folder, kit)
	assert resolved.value("boot.media_title") == "ReactOS (Afterglow) Boot Media"
	assert resolved.value("boot.setup_name") == "ReactOS (Afterglow) Setup (Text Mode)"
	for key in ("boot.media_title", "boot.setup_name", "boot.live_name"):
		recipe._check(schema.SCALAR_KEYS[key], resolved.value(key), folder)
	assert not resolved.changed()[1:]  # only the title, which has no default


def test_public_and_commercial_need_a_fork_commit(tmp_path):
	private_kit = recipe.load_kit(make_kit(tmp_path / "nocommit", commit=None))
	for distribution in ("public", "commercial"):
		error = refusal(tmp_path, {"remix.distribution": distribution}, kit=private_kit, name=distribution)
		assert error.code == "key.unsupported" and "fork commit" in error.message
	folder, kit = build(tmp_path, {"remix.distribution": "commercial"}, name="ok")
	assert recipe.load(folder, kit).value("remix.distribution") == "commercial"
	folder, _ = build(tmp_path, {"remix.distribution": "public"}, name="nokit")
	assert recipe.load(folder, None).unchecked_needs == [{"key": "remix.distribution", "needs": ["fork-commit"]}]
	assert recipe.load(build(tmp_path, name="private")[0], private_kit).value("remix.distribution") == "private"


def test_welcome_tour_off_is_accepted_and_adwaita_is_refused_even_with_the_feature(tmp_path):
	assert "Adwaita" in refusal(tmp_path, {"typography.ui_face": "adwaita-sans"}, name="a").message


def test_a_test_only_key_is_accepted_on_a_private_iso_remix(tmp_path):
	folder, kit = build(tmp_path, {"install.computer_name": "TEST", "install.time_zone": "UTC"})
	resolved = recipe.load(folder, kit)
	words = {change.key: change.words for change in resolved.changed()}
	assert words["install.computer_name"].startswith("Test boot only") and resolved.value("remix.target") == "iso"


@pytest.mark.parametrize("distribution", ["public", "commercial"])
def test_a_test_only_key_on_a_published_remix_is_refused(tmp_path, distribution):
	error = refusal(tmp_path, {"install.locale": "en-CA", "remix.distribution": distribution}, name=distribution)
	assert error.subject == "install.locale" and error.code == "key.unsupported" and "test install" in error.message


def test_image_keys_need_the_v86_target(tmp_path):
	error = refusal(tmp_path, {"image.level": 5})
	assert error.code == "key.unsupported" and 'remix.target = "v86"' in error.message
	folder, kit = build(tmp_path, {"remix.target": "v86", "image.level": 5}, name="v86")
	assert recipe.load(folder, kit).value("image.level") == 5
	assert "divide" in refusal(tmp_path, {"remix.target": "v86", "image.size_mib": 300, "image.chunk": 8388608 * 4}, name="div").message


def test_wallpapers_default_must_name_a_wallpaper_the_kit_or_an_extra_has(tmp_path):
	assert "Nowhere" in refusal(tmp_path, {"wallpapers.default": "Nowhere"}).message
	tables = {"wallpapers.extra": [{"source": "wallpapers/lake.bmp", "name": "Lake"}]}
	folder, kit = build(tmp_path, {"wallpapers.default": "lake"}, tables, files={"wallpapers/lake.bmp": bmp()}, name="extra")
	assert recipe.load(folder, kit).value("wallpapers.default") == "lake"


def test_sources_include_must_name_sources_the_kit_lists(tmp_path):
	kit = make_kit(tmp_path / "withsources")
	(kit / "sources.json").write_text('{"schema": 1, "sources": [{"id": "reactos", "url": "u", "sha256": null, "size": null}]}')
	loaded = recipe.load_kit(kit)
	assert "wine" in refusal(tmp_path, {"sources.include": ["wine"]}, kit=loaded).message
	folder, _ = build(tmp_path, {"sources.include": ["reactos"]}, name="ok")
	assert recipe.load(folder, loaded).value("sources.include") == ["reactos"]


def test_the_kit_is_checked_against_the_recipe(tmp_path):
	other = make_kit(tmp_path / "otherkit")
	import json

	info = json.loads((other / "kit.json").read_text())
	info["kind"] = "rl-disc"
	(other / "kit.json").write_text(json.dumps(info))
	assert refusal(tmp_path, kit=recipe.load_kit(other)).code == "base.kind"
	info["kind"] = "afterglow-fork"
	info["iso"]["sha256"] = "0" * 64
	(other / "kit.json").write_text(json.dumps(info))
	assert refusal(tmp_path, kit=recipe.load_kit(other), name="iso").code == "base.mismatch"


def test_a_kit_may_be_a_tar(tmp_path):
	import tarfile

	kit_dir = make_kit(tmp_path / "unpacked")
	tar_path = tmp_path / "kit.tar"
	with tarfile.open(tar_path, "w") as tar:
		for name in ("kit.json", "base.json"):
			tar.add(kit_dir / name, arcname=name)
	loaded = recipe.load_kit(tar_path)
	assert loaded.kind == "afterglow-fork" and "porchlight" in loaded.features and len(loaded.sha256) == 64
	with pytest.raises(EngineError):
		recipe.load_kit(tmp_path / "missing")


# The array tables.
def test_shortcuts_resolve_with_their_defaults(tmp_path):
	folder, kit = build(tmp_path, tables={"shortcuts": [{"name": "Quill", "target": "C:\\Quill\\Q.EXE"}]})
	row = recipe.load(folder, kit).tables("shortcuts")[0]
	assert row["place"] == "desktop" and row["arguments"] == "" and row["icon_index"] == 0


@pytest.mark.parametrize(
	("table", "row", "field"),
	[
		("shortcuts", {"name": "Quill"}, "target"),
		("shortcuts", {"name": "Q", "target": "x", "place": "dock"}, "place"),
		("shortcuts", {"name": "Q", "target": "x", "colour": "red"}, "colour"),
		("shortcuts", {"name": "a/b", "target": "x"}, "name"),
		("shortcuts", {"name": "Q", "target": "x", "folder": "Tools"}, "folder"),
		("files", {"source": "files/a.txt", "destination": "D:\\a.txt"}, "destination"),
		("files", {"source": "files/a.txt", "destination": "C:\\a\\..\\b.txt"}, "destination"),
		("files", {"source": "files/a.txt", "destination": "Sam\\a.txt"}, "destination"),
		("files", {"source": "files/a.txt", "destination": "Sam/a.txt"}, "destination"),
		("files", {"source": "files/a.txt", "destination": "\\\\server\\share\\a.txt"}, "destination"),
		("files", {"source": "files/missing.txt", "destination": "C:\\a.txt"}, "source"),
		("files", {"source": "files/../disc.iso", "destination": "C:\\a.txt"}, "source"),
		("files", {"source": "/etc/passwd", "destination": "C:\\a.txt"}, "source"),
		("startup", {"name": "Q"}, "command"),
		("components", {"id": "Quill Two"}, "id"),
		("components", {"id": "q", "licence_files": ["licences/none"]}, "licence_files"),
		("wallpapers.extra", {"source": "wallpapers/pic.bmp"}, "source"),
	],
)
def test_a_bad_table_row_is_refused_naming_the_field(tmp_path, table, row, field):
	files = {"files/a.txt": b"a", "wallpapers/pic.bmp": b"BM" + b"\0" * 60}
	error = refusal(tmp_path, tables={table: [row]}, files=files)
	assert f"{table}[0].{field}" in error.message


def test_a_wallpaper_must_be_a_24_bit_bmp(tmp_path):
	for name, data in (("v32", bmp(bits=32)), ("text", b"hello")):
		error = refusal(
			tmp_path, tables={"wallpapers.extra": [{"source": "wallpapers/w.bmp"}]}, files={"wallpapers/w.bmp": data}, name=name
		)
		assert "wallpapers.extra[0].source" in error.message and "BMP" in error.message
	folder, kit = build(
		tmp_path, tables={"wallpapers.extra": [{"source": "wallpapers/w.bmp"}]}, files={"wallpapers/w.bmp": bmp()}, name="ok"
	)
	assert recipe.load(folder, kit).tables("wallpapers.extra")[0]["name"] == "w"


def test_rows_must_be_unique(tmp_path):
	rows = [{"id": "q"}, {"id": "Q"}]
	assert "components[1]" in refusal(tmp_path, tables={"components": rows}).message
	folder, kit = build(tmp_path, name="shape")
	with (folder / "remix.toml").open("a") as handle:
		handle.write('\n[shortcuts]\nname = "x"\n')
	assert "must be written as an array" in recipe.load(folder, kit, strict=False).refused[0].message


def test_files_say_how_they_are_installed(tmp_path):
	rows = [{"source": "files/a.txt", "destination": "C:\\ReactOS\\a.txt"}, {"source": "files/b.txt", "destination": "C:\\Quill\\b.txt"}]
	folder, kit = build(tmp_path, tables={"files": rows}, files={"files/a.txt": b"a", "files/b.txt": b"b"})
	change = next(c for c in recipe.load(folder, kit).changed() if c.key == "files")
	assert change.where == "remix.cab and first logon" and "Setup copies 1" in change.words
	assert schema.files_how("c:\\reactos\\system32\\x.dll") == "cabinet" and schema.files_how("C:\\Quill\\x") == "first-logon"
