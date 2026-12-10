# The recipe schema: every key a remix can set on the fork base, with its type, default, needs, lock block, explain sentence and the
# registry values it writes. `remix-engine schema --json` prints it; `recipe.py` validates against it.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
from collections.abc import Callable
from dataclasses import dataclass, field

from . import __version__
from .trim import data as trimdata

SCHEMA_VERSION = 1
BASE_KINDS = ("afterglow-fork",)
BASES = ["afterglow-fork"]

SCHEMES = (
	"dusk",
	"dusk-light",
	"ember",
	"ember-light",
	"aurora",
	"aurora-light",
	"graphite",
	"graphite-light",
	"indigo",
	"indigo-light",
)
FITS = ("fill", "fit", "stretch", "centre", "tile")
FIT_WORDS = {
	"fill": "fill the screen, cropping to keep the proportions",
	"fit": "fit inside the screen with the whole picture showing",
	"stretch": "stretch to the screen",
	"centre": "sit in the centre at their own size",
	"tile": "tile across the screen",
}

DESKTOP = "Control Panel\\Desktop"
MOUSE = "Control Panel\\Mouse"
EXPLORER = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer"
# The regitems the desktop draws: My Computer, My Documents, My Network Places, Recycle Bin, Internet Explorer.
DESKTOP_REGITEMS = (
	"{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
	"{450D8FBA-AD25-11D0-98A8-0800361B1103}",
	"{208D2C60-3AEA-1069-A2D7-08002B30309D}",
	"{645FF040-5081-101B-9F08-00AA002F954E}",
	"{871C5380-42A0-1069-A2EA-08002B30309D}",
)
RUN = "Software\\Microsoft\\Windows\\CurrentVersion\\Run"
PORCHLIGHT = "Software\\Liminal HQ\\Afterglow Porchlight"

# The characters a Windows file or link name may not hold.
NAME_PATTERN = r'[^\\/:*?"<>|]+'


@dataclass(frozen=True)
class RegWrite:
	"""One registry value a key writes. `data` maps the resolved value to the text written, or `None` for "write nothing"."""

	root: str
	key: str
	name: str
	type: str
	data: Callable[[object], str | None]
	# `(key, value)`: written only when that key resolves to that value (`desktop.hide_icons_for` picks the hive).
	when: tuple[str, str] | None = None


@dataclass(frozen=True)
class Spec:
	"""A scalar key, or one field of an array-of-tables key."""

	key: str
	type: str
	default: object = None
	summary: str = ""
	required: bool = False
	choices: tuple[str, ...] = ()
	min: int | None = None
	max: int | None = None
	of: str | None = None
	under: str | None = None
	pattern: str | None = None
	needs: tuple[str, ...] = ()
	needs_by_value: dict = field(default_factory=dict)
	unavailable: dict = field(default_factory=dict)
	when: dict | None = None
	test_only: bool = False
	lock: str = "keys"
	where: str = ""
	words: Callable[[object], str] | None = None
	regs: tuple[RegWrite, ...] = ()


@dataclass(frozen=True)
class Table:
	"""An array of tables (`[[shortcuts]]`): a list of rows, each with the named fields. A later table replaces the base's."""

	key: str
	fields: tuple[Spec, ...]
	summary: str = ""
	needs: tuple[str, ...] = ()
	test_only: bool = False
	lock: str = "remix"
	where: str = ""
	words: Callable[[list], str] | None = None


def _plural(count: int, one: str, many: str | None = None) -> str:
	return f"{count} {one if count == 1 else many or one + 's'}"


def _names(rows: list, field_name: str = "name") -> str:
	return ", ".join(str(row[field_name]) for row in rows)


def _scheme_words(value: str) -> str:
	name, _, mode = value.partition("-")
	return f"Setup and the live disc start in the {name.title()} palette, {mode or 'dark'} mode, with its wallpaper"


def files_how(destination: str) -> str:
	"""`cabinet` when text-mode Setup can copy the file (it lands under `C:\\ReactOS\\`), else `first-logon`."""
	return "cabinet" if destination.lower().startswith("c:\\reactos\\") else "first-logon"


def _files_words(rows: list) -> str:
	cabinet = sum(files_how(row["destination"]) == "cabinet" for row in rows)
	later = len(rows) - cabinet
	parts = [f"{who} copies {count}" for count, who in ((cabinet, "Setup"), (later, "the first logon")) if count]
	return f"{_plural(len(rows), 'file')} added to the installed system ({' and '.join(parts)})"


def files_where(rows: list) -> str:
	hows = {files_how(row["destination"]) for row in rows}
	return {"cabinet": "remix.cab", "first-logon": "first logon"}[next(iter(hows))] if len(hows) == 1 else "remix.cab and first logon"


def _reg(root, key, name, kind, data, when=None):
	return RegWrite(root, key, name, kind, data, when)


def _flag(on: str = "1", off: str | None = None):
	return lambda value: on if value else off


def _map(table: dict):
	return lambda value: table.get(value)


def _string(key, default="", summary="", **extra) -> Spec:
	return Spec(key, "string", default, summary, **extra)


_TRIM = trimdata.load()

SCALARS: tuple[Spec, ...] = (
	Spec("recipe.extends", "enum", None, "The recipe this one extends", required=True, choices=("base:afterglow",), lock="none"),
	Spec("base.kind", "enum", None, "The kind of disc the remix is made from", required=True, choices=BASE_KINDS, lock="base"),
	Spec("base.iso_path", "path", None, "The input disc", lock="base"),
	Spec("base.iso_sha256", "sha256", None, "The input disc's SHA-256", required=True, lock="base"),
	Spec("base.kit_path", "path", None, "The base kit", lock="base"),
	Spec("base.kit_sha256", "sha256", None, "The base kit's SHA-256", lock="base"),
	_string(
		"remix.title",
		None,
		"The remix's title",
		required=True,
		max=64,
		lock="remix",
		where="licence package",
		words=lambda v: f'The remix is titled "{v}" in its notices',
	),
	_string(
		"remix.author",
		"",
		"Who made the remix",
		max=64,
		lock="remix",
		where="licence package",
		words=lambda v: f"The notices credit {v} as the author",
	),
	_string(
		"remix.contact",
		"",
		"Where to reach the maker, for the source offer",
		max=128,
		lock="remix",
		where="licence package",
		words=lambda v: f"The notices give {v} as the contact for source requests",
	),
	_string(
		"remix.version",
		"",
		"The remix's own version",
		max=32,
		lock="remix",
		where="licence package",
		words=lambda v: f"The notices give the remix's version as {v}",
	),
	_string(
		"remix.pattern",
		None,
		"The pattern `remix init` started from",
		max=64,
		lock="remix",
		where="remix.toml",
		words=lambda v: f'Recorded as started from the "{v}" pattern; nothing on the disc changes',
	),
	Spec(
		"remix.distribution",
		"enum",
		"private",
		"Who the remix is for; only warnings change",
		choices=("private", "public", "commercial"),
		needs_by_value={"public": ("fork-commit",), "commercial": ("fork-commit",)},
		where="licence warnings",
		words=lambda v: f"Marked {v}: only the licence warnings change, the disc is the same",
	),
	Spec(
		"remix.target",
		"enum",
		"iso",
		"What the build makes",
		choices=("iso", "v86"),
		where="remix-image",
		words=lambda v: "Also builds a v86 browser image of the installed remix",
	),
	Spec(
		"appearance.scheme",
		"enum",
		"dusk",
		"Colour palette and mode",
		choices=SCHEMES,
		needs=("themes-10",),
		where="i386/unattend.inf [Shell]",
		words=_scheme_words,
	),
	_string(
		"wallpapers.default",
		None,
		"The default wallpaper: a base wallpaper's name or an extra's name; the theme's own when unset",
		max=64,
		pattern=NAME_PATTERN,
		needs=("themes-10",),
		where="remix.cab",
		words=lambda v: f'The desktop starts with the "{v}" wallpaper',
	),
	Spec(
		"wallpapers.fit",
		"enum",
		"fill",
		"How the wallpaper fills the screen",
		choices=FITS,
		where="remix.cab",
		words=lambda v: f"The wallpaper will {FIT_WORDS[v]}",
	),
	Spec(
		"desktop.hide_icons",
		"bool",
		False,
		"Hide the desktop's icons",
		where="i386/remixreg.inf",
		words=lambda v: "The desktop shows only its own shortcuts: the stock icons are hidden and the stock links deleted",
		regs=tuple(
			_reg(root, f"{EXPLORER}\\HideDesktopIcons\\{panel}", clsid, "REG_DWORD", _flag(), ("desktop.hide_icons_for", scope))
			for root, scope in (("HKCU", "current_user"), ("HKLM", "all_users"))
			for panel in ("NewStartPanel", "ClassicStartMenu")
			for clsid in DESKTOP_REGITEMS
		),
	),
	Spec(
		"desktop.hide_icons_for",
		"enum",
		"current_user",
		"Whose desktop hides the stock icons: the person who uses the system, or everyone who uses it",
		choices=("current_user", "all_users"),
		where="i386/remixreg.inf",
		words=lambda v: (
			"The stock icons are hidden for everyone who uses the system"
			if v == "all_users"
			else "The stock icons are hidden for the person who uses the system"
		),
	),
	Spec(
		"desktop.icon_size",
		"int",
		32,
		"Desktop icon size in pixels",
		min=16,
		max=48,
		where="i386/remixreg.inf",
		words=lambda v: f"Desktop icons are {v} pixels across",
		regs=(_reg("HKCU", DESKTOP + "\\WindowMetrics", "Shell Icon Size", "REG_SZ", str),),
	),
	Spec(
		"desktop.remove_links",
		"list",
		[],
		"Stock desktop links to delete at the first logon",
		of="string",
		max=64,
		pattern=NAME_PATTERN,
		where="first logon",
		words=lambda v: f"The first logon deletes {_plural(len(v), 'stock desktop link')}: {', '.join(v)}",
	),
	Spec(
		"startmenu.remove_links",
		"list",
		[],
		"Stock Start menu and Quick Launch links to delete at the first logon",
		of="string",
		max=64,
		pattern=NAME_PATTERN,
		where="first logon",
		words=lambda v: f"The first logon deletes {_plural(len(v), 'stock Start menu link')}: {', '.join(v)}",
	),
	Spec(
		"mouse.linear",
		"bool",
		False,
		"Turn pointer acceleration off",
		where="i386/remixreg.inf",
		words=lambda v: "Pointer acceleration is off: the pointer moves in proportion to the mouse",
		regs=(
			_reg("HKCU", MOUSE, "MouseSpeed", "REG_SZ", _flag("0")),
			_reg("HKCU", MOUSE, "MouseThreshold1", "REG_SZ", _flag("0")),
			_reg("HKCU", MOUSE, "MouseThreshold2", "REG_SZ", _flag("0")),
		),
	),
	Spec(
		"typography.ui_face",
		"enum",
		"afterglow-ui",
		"The interface typeface",
		choices=("afterglow-ui", "adwaita-sans"),
		needs=("ui-font",),
		unavailable={"adwaita-sans": "the fork disc does not carry Adwaita Sans yet"},
		where="i386/remixreg.inf",
		words=lambda v: f"The interface typeface is {v}",
	),
	Spec(
		"typography.smoothing",
		"enum",
		"standard",
		"How text edges are smoothed",
		choices=("standard", "cleartype", "off"),
		needs=("typography",),
		where="i386/remixreg.inf",
		words=lambda v: {"cleartype": "Text uses ClearType (coloured sub-pixel) smoothing", "off": "Text smoothing is off"}[v],
		regs=(
			_reg("HKCU", DESKTOP, "FontSmoothing", "REG_SZ", _map({"standard": "2", "cleartype": "2", "off": "0"})),
			_reg("HKCU", DESKTOP, "FontSmoothingType", "REG_DWORD", _map({"standard": "1", "cleartype": "2"})),
		),
	),
	Spec(
		"typography.orientation",
		"enum",
		"rgb",
		"The order of a display's sub-pixels",
		choices=("rgb", "bgr"),
		needs=("typography",),
		where="i386/remixreg.inf",
		words=lambda v: "ClearType assumes blue-green-red sub-pixels (it only matters with ClearType smoothing)",
		regs=(_reg("HKCU", DESKTOP, "FontSmoothingOrientation", "REG_DWORD", _map({"rgb": "1", "bgr": "0"})),),
	),
	Spec(
		"typography.hinting",
		"enum",
		"light",
		"How strongly glyph outlines are fitted to the pixel grid",
		choices=("light", "full", "none"),
		needs=("typography",),
		where="i386/remixreg.inf",
		words=lambda v: f"Glyph hinting is {v}",
		regs=(_reg("HKCU", DESKTOP, "AfterglowFontHinting", "REG_DWORD", _map({"light": "1", "full": "2", "none": "0"})),),
	),
	Spec(
		"typography.stem_darkening",
		"bool",
		True,
		"Darken thin glyph stems",
		needs=("typography",),
		where="i386/remixreg.inf",
		words=lambda v: "Stem darkening is on" if v else "Stem darkening is off: thin strokes stay as the font draws them",
		regs=(_reg("HKCU", DESKTOP, "AfterglowStemDarkening", "REG_DWORD", _flag("1", "0")),),
	),
	Spec(
		"typography.contrast",
		"int",
		1400,
		"Contrast of light-on-dark ClearType text",
		min=1000,
		max=2200,
		needs=("typography",),
		where="i386/remixreg.inf",
		words=lambda v: f"Light text on dark backgrounds uses a contrast of {v} (the default is 1400)",
		regs=(_reg("HKCU", DESKTOP, "FontSmoothingGamma", "REG_DWORD", str),),
	),
	Spec(
		"welcome.tour",
		"enum",
		"autostart",
		"Whether the Porchlight tour starts by itself",
		choices=("autostart", "menu", "off"),
		needs=("porchlight",),
		where="i386/remixreg.inf",
		words=lambda v: (
			"The welcome tour (Porchlight) is left off the installed system: its program, Start menu entry and Run value"
			if v == "off"
			else "The welcome tour (Porchlight) no longer starts by itself; it stays in the Start menu"
		),
		regs=(_reg("HKLM", PORCHLIGHT, "Autostart", "REG_DWORD", _map({"menu": "0"})),),
	),
	Spec(
		"registry.files",
		"list",
		[],
		"Your own .reg files, applied at install",
		of="path",
		under="reg",
		lock="reg_files",
		where="i386/remixreg.inf",
		words=lambda v: f"{_plural(len(v), 'registry file')} applied at install: {', '.join(v)}",
	),
	Spec(
		"registry.logon_files",
		"list",
		[],
		"Your own .reg files, applied again at the first logon",
		of="path",
		under="reg",
		lock="reg_files",
		where="first logon",
		words=lambda v: (
			f"{_plural(len(v), 'registry file')} applied at the first logon, for values Setup writes after the install: {', '.join(v)}"
		),
	),
	Spec(
		"sources.include",
		"list",
		[],
		"Source archives to package with the licences",
		of="string",
		max=64,
		lock="sources",
		where="licence package",
		words=lambda v: f"The source for {', '.join(v)} is packaged with the licences",
	),
	_string(
		"boot.media_title",
		None,
		"The boot menu's title on the disc",
		max=64,
		lock="keys",
		where="freeldr.ini",
		words=lambda v: f'The disc\'s boot menu is titled "{v}"',
	),
	_string(
		"boot.setup_name",
		None,
		"The disc's Setup boot entry",
		max=64,
		where="freeldr.ini",
		words=lambda v: f'The disc\'s Setup boot entry is named "{v}"',
	),
	_string(
		"boot.live_name",
		None,
		"The disc's live environment boot entry",
		max=64,
		where="freeldr.ini",
		words=lambda v: f'The disc\'s live boot entry is named "{v}"',
	),
	_string(
		"iso.volume",
		"Afterglow",
		"The disc's volume label",
		max=32,
		pattern="[A-Za-z0-9 _]+",
		where="disc volume label",
		words=lambda v: f'The disc\'s volume label is "{v}"',
	),
	_string(
		"install.computer_name",
		"",
		"Computer name for the test install CD",
		max=15,
		pattern="[A-Za-z0-9-]+",
		test_only=True,
		lock="none",
		where="test install CD",
		words=lambda v: f"Test boot only: the test install names the computer {v}",
	),
	_string(
		"install.owner_name",
		"",
		"Owner name for the test install CD",
		max=64,
		test_only=True,
		lock="none",
		where="test install CD",
		words=lambda v: f"Test boot only: the test install registers {v} as the owner",
	),
	_string(
		"install.locale",
		"",
		"Locale for the test install CD",
		max=32,
		test_only=True,
		lock="none",
		where="test install CD",
		words=lambda v: f"Test boot only: the test install uses the locale {v}",
	),
	_string(
		"install.time_zone",
		"",
		"Time zone for the test install CD",
		max=64,
		test_only=True,
		lock="none",
		where="test install CD",
		words=lambda v: f"Test boot only: the test install uses the time zone {v}",
	),
	Spec(
		"trim.profile",
		"enum",
		"full",
		"What to leave off the installed system: nothing (full) or a named set",
		choices=("full", *_TRIM.profiles),
		where="i386/reactos.inf",
	),
	Spec(
		"trim.remove",
		"list",
		[],
		"Groups to leave off, on top of the profile",
		of="enum",
		choices=_TRIM.user_groups(),
		where="i386/reactos.inf",
	),
	Spec(
		"trim.keep",
		"list",
		[],
		"Groups the profile leaves off that this remix keeps",
		of="enum",
		choices=_TRIM.user_groups(),
		where="i386/reactos.inf",
	),
	Spec(
		"trim.files",
		"list",
		[],
		"Expert: installed files to leave off, each one Setup installs from reactos.inf",
		of="string",
		max=260,
		pattern=r"[Cc]:\\(?:[Rr][Ee][Aa][Cc][Tt][Oo][Ss]|[Pp]rogram [Ff]iles)\\[^<>:\"|?*]+",
		where="i386/reactos.inf",
	),
	Spec(
		"image.size_mib",
		"int",
		4096,
		"Size of the v86 disk image in MiB",
		min=256,
		max=16384,
		when={"remix.target": "v86"},
		where="remix-image",
		words=lambda v: f"The v86 disk image is {v} MiB",
	),
	Spec(
		"image.chunk",
		"int",
		8388608,
		"Size of one v86 image part in bytes",
		min=65536,
		max=67108864,
		when={"remix.target": "v86"},
		where="remix-image",
		words=lambda v: f"The v86 image is cut into parts of {v} bytes",
	),
	Spec(
		"image.level",
		"int",
		19,
		"Zstandard level for the v86 image parts",
		min=1,
		max=22,
		when={"remix.target": "v86"},
		where="remix-image",
		words=lambda v: f"The v86 image parts are compressed at level {v}",
	),
	Spec(
		"image.audio",
		"enum",
		"ac97",
		"The sound card the v86 image installs for",
		choices=("ac97", "none"),
		when={"remix.target": "v86"},
		where="remix-image",
		words=lambda v: "The v86 image is made without a sound card" if v == "none" else f"The v86 image uses the {v} sound card",
	),
	Spec(
		"image.memory_mb",
		"int",
		256,
		"Memory of the machine the v86 image runs on, which its cold boot uses, in MiB; the install itself uses 768 MiB",
		min=64,
		max=2048,
		when={"remix.target": "v86"},
		where="remix-image",
		words=lambda v: f"The v86 image's machine has {v} MiB of memory",
	),
)

TABLES: tuple[Table, ...] = (
	Table(
		"wallpapers.extra",
		(
			Spec("source", "path", None, required=True, under="wallpapers"),
			Spec("name", "string", None, required=False, max=64, pattern=NAME_PATTERN),
			Spec("component", "string", "", max=64),
			Spec("original", "path", None, under="wallpapers"),
		),
		"Your own wallpapers, as 24-bit BMP files",
		lock="wallpapers",
		where="remix.cab",
		words=lambda rows: f"{_plural(len(rows), 'wallpaper')} added to the Wallpaper folder: {_names(rows)}",
	),
	Table(
		"shortcuts",
		(
			Spec("name", "string", None, required=True, max=64, pattern=NAME_PATTERN),
			Spec("target", "string", None, required=True, max=260),
			Spec("arguments", "string", "", max=1024),
			Spec("working_dir", "string", "", max=260),
			Spec("description", "string", "", max=256),
			Spec("icon", "string", "", max=260),
			Spec("icon_index", "int", 0, min=0, max=65535),
			Spec("place", "enum", "desktop", choices=("desktop", "programs")),
			Spec("folder", "string", "", max=64, pattern=NAME_PATTERN),
		),
		"Shortcuts made at the first logon",
		lock="shortcuts",
		where="first logon",
		words=lambda rows: f"{_plural(len(rows), 'shortcut')} made at the first logon: {_names(rows)}",
	),
	Table(
		"files",
		(
			Spec("source", "path", None, required=True, under="files"),
			Spec("destination", "string", None, required=True, max=260),
			Spec("component", "string", "", max=64),
		),
		"Files added to the installed system",
		lock="files",
		where="",
		words=_files_words,
	),
	Table(
		"startup",
		(Spec("name", "string", None, required=True, max=64), Spec("command", "string", None, required=True, max=260)),
		"Programs that start at every new user's logon",
		lock="remix",
		where="i386/remixreg.inf",
		words=lambda rows: f"Every new user's logon starts {_plural(len(rows), 'program')}: {_names(rows)}",
	),
	Table(
		"components",
		(
			Spec("id", "string", None, required=True, max=64, pattern="[a-z0-9][a-z0-9-]*"),
			Spec("name", "string", None, max=128),
			Spec("licence", "string", "", max=256),
			Spec("copyright", "string", "", max=256),
			Spec("licence_files", "list", [], of="path", under="licences"),
			Spec("source", "string", "", max=512),
			Spec("source_note", "string", "", max=512),
			Spec("homepage", "string", "", max=512),
		),
		"The components your remix adds, for the licence notices",
		lock="components",
		where="licence package",
		words=lambda rows: f"{_plural(len(rows), 'component')} declared in the licence notices: {_names(rows, 'id')}",
	),
)

SCALAR_KEYS = {spec.key: spec for spec in SCALARS}
TABLE_KEYS = {table.key: table for table in TABLES}
SECTIONS = frozenset(key.split(".")[0] for key in (*SCALAR_KEYS, *TABLE_KEYS))

# Keys `rl`'s recipes carried that the fork disc cannot apply, each refused with the sentence that says why.
_RL_SETTINGS = (
	"rl's settings files (guest/reg/) do not exist on the fork disc; use the named keys (desktop.*, mouse.*, typography.*) "
	"or your own .reg files under [registry] files"
)
RL_PREFIXES = {
	"settings.": _RL_SETTINGS,
	"sounds.": (
		"Sound schemes are not part of the fork disc's recipe; add sound files with [[files]] and a .reg file under [registry] files"
	),
	"regional.": "Regional formats are not a recipe key on the fork disc; set them in a .reg file under [registry] files",
}
RL_KEYS = {
	"trim.extra": "Use trim.files, which names installed paths (each one a file Setup installs from reactos.inf), or a trim.remove group",
	"iso.setup_theme": "The visual style comes from appearance.scheme on the fork disc; there is no separate setting to turn it off",
	"iso.live_wallpapers": "The live disc takes the same wallpapers as the installed system; there is no separate setting",
	"iso.exclude_reg": "rl's settings files do not exist on the fork disc, so there is nothing to leave out",
	"wallpapers.scenes": (
		"The fork disc carries its own twenty wallpapers; add yours with [[wallpapers.extra]] and choose one with wallpapers.default"
	),
	"wallpapers.replace_stock": "The fork disc has no stock wallpapers to replace; add yours with [[wallpapers.extra]]",
	"boot.entry_name": (
		"The installed boot entry is compiled into Setup and stays ReactOS (Afterglow); "
		"only the disc's own entries can be renamed (boot.media_title, boot.setup_name, boot.live_name)"
	),
}


def rl_reason(key: str) -> str | None:
	"""Why an `rl`-only key is refused, or `None` when `key` is not one."""
	if key in RL_KEYS:
		return RL_KEYS[key]
	for prefix, reason in RL_PREFIXES.items():
		if key.startswith(prefix):
			return reason
	return None


def _spec_json(spec: Spec, in_table: bool = False) -> dict:
	out: dict = {"key": spec.key.split(".")[-1] if in_table else spec.key, "type": spec.type, "required": spec.required}
	if not spec.required or not in_table:
		out["default"] = spec.default
	for name, value in (("choices", list(spec.choices)), ("min", spec.min), ("max", spec.max), ("of", spec.of)):
		if value not in (None, []):
			out[name] = value
	for name in ("under", "pattern", "when"):
		if getattr(spec, name):
			out[name] = getattr(spec, name)
	if spec.unavailable:
		out["unavailable"] = dict(sorted(spec.unavailable.items()))
	if in_table:
		return out
	out.update(
		{
			"kind": "value",
			"bases": BASES,
			"needs": list(spec.needs),
			"test_only": spec.test_only,
			"lock": spec.lock,
			"summary": spec.summary,
		}
	)
	if spec.needs_by_value:
		out["needs_by_value"] = {value: list(needs) for value, needs in sorted(spec.needs_by_value.items())}
	return out


def _table_json(table: Table) -> dict:
	return {
		"key": table.key,
		"kind": "array-table",
		"merge": "replace",
		"fields": [_spec_json(spec, in_table=True) for spec in table.fields],
		"bases": BASES,
		"needs": list(table.needs),
		"test_only": table.test_only,
		"lock": table.lock,
		"summary": table.summary,
	}


def _trim_json() -> dict:
	"""What the app shows for the trim: the profiles and the groups a remix may name, with the words and sizes of the data."""
	return {
		"profiles": [
			{"id": "full", "title": "Full", "summary": "Nothing is left off", "groups": []},
			*(
				{"id": item.id, "title": item.title, "summary": item.summary, "groups": list(item.groups)}
				for item in _TRIM.profiles.values()
			),
		],
		"groups": [
			{
				"id": group.id,
				"title": group.title,
				"summary": group.summary,
				"needs": list(group.needs),
				"addon": group.addon,
				"installed_bytes": group.installed_bytes,
				"parts_bytes": group.parts_bytes,
			}
			for group in sorted(_TRIM.groups.values(), key=lambda item: item.id)
			if group.user
		],
	}


def document() -> dict:
	"""The schema in INTERFACES.md's shape: what `remix-engine schema --json` prints."""
	return {
		"schema": SCHEMA_VERSION,
		"engine": {"name": "remix-engine", "version": __version__},
		"base_kinds": list(BASE_KINDS),
		"keys": [*(_spec_json(spec) for spec in SCALARS), *(_table_json(table) for table in TABLES)],
		"trim": _trim_json(),
	}


def registry_targets() -> list[tuple[str, str, str]]:
	"""The `(root, key, name)` of every fixed registry value the schema's keys write, in schema order, for the kit's `base.json`."""
	seen: list[tuple[str, str, str]] = []
	for spec in SCALARS:
		for write in spec.regs:
			target = (write.root, write.key, write.name)
			if target not in seen:
				seen.append(target)
	return seen


def registry_writes(key: str, value, resolved=None) -> list[dict]:
	"""The registry values a key writes at `value` (empty at its default, or for a value that writes nothing). `startup` rows
	write one `Run` value each. Each item names the key that owns it in `source`."""
	if key == "startup":
		return [{"root": "HKCU", "key": RUN, "name": row["name"], "type": "REG_SZ", "data": row["command"], "source": key} for row in value]
	spec = SCALAR_KEYS.get(key)
	if spec is None or value == spec.default:
		return []
	writes = []
	for write in spec.regs:
		if write.when is not None and (resolved is None or resolved.value(write.when[0]) != write.when[1]):
			continue
		data = write.data(value)
		if data is not None:
			writes.append({"root": write.root, "key": write.key, "name": write.name, "type": write.type, "data": data, "source": key})
	return writes
