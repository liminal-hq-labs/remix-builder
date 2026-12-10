# The payload plan: from the resolved recipe, the base kit and the extracted tree, every file the remix installs (with its bytes and
# destination), the registry operations, the theme, the first-logon actions, and what the live environment gets. Nothing is written here.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# `[[files]]` under `C:\ReactOS\` go in `remix.cab` with the directory id `reactos.inf` gives that folder, or a new directory entry in
# `remix.inf`; files elsewhere (`C:\Quill\...`) go in the cabinet under `Remix\payload\...` and `REMIX.CMD` copies them at the first logon.
from dataclasses import dataclass, field
from pathlib import Path, PureWindowsPath

from .. import inventory
from ..cab import Member
from ..errors import EngineError
from ..trim import apply as trimapply
from ..trim import resolve as trimresolve
from . import edits, firstlogon, hiveinf, regtoinf, theme
from .lnk import make_lnk
from .regtoinf import RegOp

INSTALL_ROOT = "ReactOS"
WALLPAPER_DIR = "Web\\Wallpaper"
THEME_DIR = "Resources\\Themes\\Afterglow"
LIVE_WALLPAPERS = "reactos/Web/Wallpaper/"
LIVE_THEMES = "reactos/Resources/Themes/Afterglow/"
LIVE_DESKTOP = "Profiles/All Users/Desktop/"
ALL_USERS = "%ALLUSERSPROFILE%"
# Where Setup puts a Quick Launch link (shortcuts.inf `QuickLaunchShortcuts`, CSIDL 26 under the profile's Application Data).
QUICK_LAUNCH = "{}\\Microsoft\\Internet Explorer\\Quick Launch"
# The links the fork's setup puts on the desktop (shortcuts.inf and afterglow's own; the install CD adds Install ReactOS).
STOCK_LINKS = ("Afterglow Read Me", "Applications Manager", "Command Prompt", "Install ReactOS")
STAGING = "Remix\\payload"
REMIX_COMPONENT = "remix"


class Directories:
	"""The `[Directories]` of `remix.inf`: the ids `reactos.inf` already gives (from the kit's `dir_ids`) and new ids for the rest, which
	start after the highest and are handed out in the order they are asked for."""

	def __init__(self, dir_ids: dict[str, str]):
		self.paths = {int(number): path.replace("/", "\\") for number, path in dir_ids.items()}
		self.known = set(self.paths)
		self.by_path = {path.casefold(): number for number, path in self.paths.items()}
		self.next = max(self.paths, default=0) + 1

	def lookup(self, path: str) -> int:
		"""The id of `path` (`\\` separators, `""` for the Windows folder), made new if no directory has it."""
		number = self.by_path.get(path.casefold())
		if number is None:
			number = self.next
			self.next += 1
			self.paths[number] = path
			self.by_path[path.casefold()] = number
		return number

	def root_id(self) -> int:
		return self.lookup("")


@dataclass
class Installed:
	"""A file the installed system holds: where, how it gets there, its bytes and its component."""

	path: str  # relative to the system drive's root: `ReactOS/Web/Wallpaper/Lake.bmp`, `Quill/QUILL32.EXE`
	how: str  # `cabinet` or `first-logon`
	data: bytes
	component: str


@dataclass
class Plan:
	members: list[Member] = field(default_factory=list)
	directories: Directories | None = None
	installed: list[Installed] = field(default_factory=list)
	ops: list[RegOp] = field(default_factory=list)
	actions: list[firstlogon.Action] = field(default_factory=list)
	script: bytes | None = None
	theme_value: str | None = None  # `%WINDIR%\Resources\Themes\Afterglow\remix.theme`, or a scheme's own `.theme`
	theme_file: bytes | None = None  # `remix.theme`, when the plan makes one
	live_files: list[tuple[str, bytes]] = field(default_factory=list)  # paths on the disc, with their bytes
	live_removed: list[str] = field(default_factory=list)
	testcd_only: list[str] = field(default_factory=list)
	notes: list[str] = field(default_factory=list)
	trim: trimapply.Applied | None = None  # what the trim left off, or `None` for a remix that trims nothing


def _windows_parts(destination: str) -> list[str]:
	return list(PureWindowsPath(destination).parts[1:])  # without `C:\`


def _wallpaper_name(row: dict) -> str:
	return row.get("name") or Path(row["source"]).stem


def _fail(key: str, message: str, subject: str | None = None) -> EngineError:
	return EngineError("key.unsupported", f"{key}: {message}", subject=subject or key)


def _theme(resolved, kit, tree: Path, plan: Plan, wallpapers: dict[str, str]) -> None:
	"""The theme: `remix.theme` when the remix sets a wallpaper or a fit, else the scheme's own `.theme` when the scheme is not the
	default, else nothing."""
	scheme = resolved.value("appearance.scheme")
	chosen = resolved.value("wallpapers.default")
	fit = resolved.value("wallpapers.fit")
	custom = chosen is not None or not resolved.is_default("wallpapers.fit")
	if not custom and resolved.is_default("appearance.scheme"):
		return
	entry = next((item for item in kit.base["themes"] if item["id"] == scheme), None)
	if entry is None:
		raise _fail("appearance.scheme", f"the base kit has no theme called {scheme}")
	if not custom:
		plan.theme_value = entry["install_path"]
		return
	file = None
	if chosen is not None:
		file = wallpapers.get(chosen.casefold())
		if file is None:
			raise _fail("wallpapers.default", f"{chosen!r} is neither a wallpaper of the base nor one of [[wallpapers.extra]]")
	base_theme = tree / entry["file"]
	plan.theme_file = theme.render(
		base_theme.read_bytes(),
		resolved.value("remix.title"),
		file,
		None if resolved.is_default("wallpapers.fit") else fit,
	)
	plan.theme_value = edits.theme_path(theme.NAME)
	dirs = plan.directories
	plan.members.append(Member(theme.NAME, plan.theme_file, dirs.lookup(THEME_DIR)))
	theme_dir = THEME_DIR.replace("\\", "/")
	plan.installed.append(Installed(f"{INSTALL_ROOT}/{theme_dir}/{theme.NAME}", "cabinet", plan.theme_file, REMIX_COMPONENT))
	plan.live_files.append((LIVE_THEMES + theme.NAME, plan.theme_file))


def _files(resolved, folder: Path, plan: Plan, actions: list[firstlogon.Action]) -> None:
	"""`[[files]]`: into the cabinet under the Windows folder, or staged for the first logon to copy."""
	dirs = plan.directories
	copies = 0
	for row in resolved.tables("files"):
		parts = _windows_parts(row["destination"])
		data = (folder / row["source"]).read_bytes()
		component = row.get("component", "")
		if len(parts) < 2:
			raise _fail("files", f"{row['destination']} is at the root of the drive, where only the disc's notices go", row["source"])
		if parts[0].casefold() == INSTALL_ROOT.casefold():
			where = "\\".join(parts[1:-1])
			plan.members.append(Member(parts[-1], data, dirs.lookup(where)))
			plan.installed.append(Installed("/".join([INSTALL_ROOT, *parts[1:]]), "cabinet", data, component))
			continue
		for part in parts:
			firstlogon.check_text(part, "the file destination")
		copies += 1
		staged = "\\".join([STAGING, *parts[:-1]])
		plan.members.append(Member(parts[-1], data, dirs.lookup(staged)))
		plan.installed.append(Installed("/".join(parts), "first-logon", data, component))
		path = "\\".join(parts)
		target = "C:\\" + "\\".join(parts[:-1])
		source = f"%RX%\\payload\\{path}"
		actions.append(
			firstlogon.Action(
				f"file-{copies:02d}",
				f"copy {parts[-1]} to {target}",
				(*firstlogon.mkdir_chain(target), f'copy /y "{source}" "C:\\{path}" > nul'),
			)
		)


def _wallpapers(resolved, kit, folder: Path, tree: Path, plan: Plan) -> dict[str, str]:
	"""`[[wallpapers.extra]]`: each into the cabinet's `Web\\Wallpaper` and the live folder. Returns every wallpaper's file name by name."""
	names = {item["name"].casefold(): item["file"] for item in kit.base["wallpapers"]}
	for row in resolved.tables("wallpapers.extra"):
		name = _wallpaper_name(row)
		file = f"{name}.bmp"
		if (tree / LIVE_WALLPAPERS / file).exists() or name.casefold() in names:
			raise _fail("wallpapers.extra", f"the base already has a wallpaper called {name}; give yours another name", row["source"])
		data = (folder / row["source"]).read_bytes()
		plan.members.append(Member(file, data, plan.directories.lookup(WALLPAPER_DIR)))
		plan.installed.append(Installed(f"{INSTALL_ROOT}/Web/Wallpaper/{file}", "cabinet", data, row.get("component", "")))
		plan.live_files.append((LIVE_WALLPAPERS + file, data))
		names[name.casefold()] = file
	return names


def _shortcuts(resolved, plan: Plan, actions: list[firstlogon.Action]) -> None:
	for number, row in enumerate(resolved.tables("shortcuts"), 1):
		name = firstlogon.check_text(row["name"], "the shortcut name")
		place, folder = row["place"], row.get("folder", "")
		try:
			link = make_lnk(row["target"], row["arguments"], row["working_dir"], row["description"], 1, row["icon"], row["icon_index"])
		except UnicodeEncodeError:
			raise _fail(
				"shortcuts", f"the shortcut {name} holds text that is not ASCII, which a link made at build time must be", name
			) from None
		lnk = f"LNK{number:02d}.LNK"
		plan.members.append(Member(lnk, link, plan.directories.lookup(firstlogon.FOLDER)))
		if place == "desktop":
			target = f"{ALL_USERS}\\Desktop"
			where = "the All Users desktop"
			live = LIVE_DESKTOP + f"{name}.lnk"
			plan.live_files.append((live, link))
		else:
			target = f"{ALL_USERS}\\Start Menu\\Programs" + (f"\\{firstlogon.check_text(folder, 'the shortcut folder')}" if folder else "")
			where = "the All Users Start menu, Programs" + (f"\\{folder}" if folder else "")
		actions.append(
			firstlogon.Action(
				f"shortcut-{number:02d}",
				f"copy {lnk} to {where} as {name}.lnk",
				(*firstlogon.mkdir_chain(target), f'copy /y "%RX%\\{lnk}" "{target}\\{name}.lnk" > nul'),
			)
		)


def _removals(resolved, tree: Path, plan: Plan, actions: list[firstlogon.Action]) -> None:
	names = list(resolved.value("desktop.remove_links"))
	listed = len(names)
	if resolved.value("desktop.hide_icons"):
		# Hiding the icons is for a desktop with only the remix's own shortcuts, so the stock links go too.
		names += [name for name in STOCK_LINKS if name.casefold() not in {n.casefold() for n in names}]
	for number, name in enumerate(names, 1):
		firstlogon.check_text(name, "the link name")
		# Setup makes the stock links in the Default User desktop (syssetup's `DesktopShortcuts` use
		# CSIDL_DESKTOP), which the first logon copies into the user's profile; the live disc keeps them in All Users. A link can be in any
		# of the three, so each is cleared.
		places = (f"{ALL_USERS}\\Desktop", "%USERPROFILE%\\Desktop", f"{ALL_USERS}\\..\\Default User\\Desktop")
		actions.append(
			firstlogon.Action(
				f"remove-link-{number:02d}",
				f"delete {name}.lnk from the desktops",
				tuple(f'if exist "{where}\\{name}.lnk" del /f /q "{where}\\{name}.lnk"' for where in places),
			)
		)
		live = LIVE_DESKTOP + f"{name}.lnk"
		if (tree / live).is_file():
			plan.live_removed.append(live)
		elif number <= listed:
			# Only a link the recipe names is worth a note; the stock links `hide_icons` adds itself may not be on the live desktop.
			plan.notes.append(f"the live desktop has no link called {name}")


def _menu_removals(resolved, actions: list[firstlogon.Action]) -> None:
	"""`startmenu.remove_links`: the links Setup puts in the Start menu's Programs folder and in Quick Launch. Setup may make them in the
	All Users or the Default User profile, and the first logon copies the Default User's into the user's, so each name is cleared from all
	three (Quick Launch from the user's and the Default User's).
	The installed system only: the live environment is left as the disc has it."""
	programs = (
		f"{ALL_USERS}\\Start Menu\\Programs",
		"%USERPROFILE%\\Start Menu\\Programs",
		f"{ALL_USERS}\\..\\Default User\\Start Menu\\Programs",
	)
	quick = (QUICK_LAUNCH.format("%APPDATA%"), QUICK_LAUNCH.format(f"{ALL_USERS}\\..\\Default User\\Application Data"))
	for number, name in enumerate(resolved.value("startmenu.remove_links"), 1):
		firstlogon.check_text(name, "the link name")
		actions.append(
			firstlogon.Action(
				f"remove-menu-link-{number:02d}",
				f"delete {name}.lnk from the Start menu and Quick Launch",
				tuple(f'if exist "{where}\\{name}.lnk" del /f /q "{where}\\{name}.lnk"' for where in (*programs, *quick)),
			)
		)


def _logon_registry(resolved, actions: list[firstlogon.Action]) -> None:
	"""`[registry] logon_files`: each write or value deletion as one `reg` command of the first-logon script."""
	for number, op in enumerate(hiveinf.logon_ops(resolved), 1):
		firstlogon.check_text(op.key, "the registry key")
		if op.name:
			firstlogon.check_text(op.name, "the registry value name")
		key = f'"{op.root}\\{op.key}"'
		name = f'/v "{op.name}"' if op.name else "/ve"
		if op.type == regtoinf.DELETE:
			line = f"reg delete {key} {name} /f > nul"
			what = f"delete {op.name or '(default)'} from {op.root}\\{op.key}"
		elif op.type == regtoinf.REG_DWORD:
			line = f"reg add {key} {name} /t REG_DWORD /d {op.value} /f > nul"
			what = f"set {op.name or '(default)'} in {op.root}\\{op.key}"
		elif op.type == regtoinf.REG_SZ:
			firstlogon.check_text(str(op.value), "the registry value")
			line = f'reg add {key} {name} /t REG_SZ /d "{op.value}" /f > nul'
			what = f"set {op.name or '(default)'} in {op.root}\\{op.key}"
		else:
			raise _fail(
				"registry.logon_files",
				f"{op.name or '(default)'} in {op.key} is a {op.type} value; "
				"the first logon writes only DWORD and string values and deletions",
				op.source,
			)
		actions.append(firstlogon.Action(f"registry-{number:02d}", what, (line,)))


def _trim(resolved, kit, tree: Path, plan: Plan, selection: trimresolve.Selection) -> None:
	"""The trim: refuse what the remix uses, filter the INFs, put the filtered copies of the cabinet's own INFs into `remix.cab` under the
	same name and directory id (their lines are out of `reactos.inf`), and audit what is left."""
	if not selection:
		return
	for key, reason in trimresolve.needed(resolved, selection):
		raise EngineError("trim.needed", f"{key}: {reason}", subject=key)
	own = {(member.name.casefold(), member.dir_id) for member in plan.members}
	applied = trimapply.apply(selection, kit, tree)
	extra = {"i386/remixreg.inf": hiveinf.render(plan.ops)}
	if plan.theme_file is not None:
		extra["remix.theme"] = plan.theme_file
	trimapply.audit(applied, kit, tree, own, extra)
	for item in applied.replaced:
		plan.members.append(Member(item.name, item.data, item.dir_id))
	for path, data in applied.files_installed():
		plan.installed.append(Installed(path, "cabinet", data, trimapply.COMPONENT))
	plan.trim = applied


def _cabinet_collisions(plan: Plan, kit) -> None:
	"""Refuse a file `reactos.cab` already installs to the same place: the later cabinet's copy would win and change the base. A file the
	trim leaves out of `reactos.inf` is not installed from `reactos.cab`, so a remix may supply its own at that place."""
	held = {(entry["name"].casefold(), entry["dir_id"]) for entry in kit.cab_tree["files"]}
	if plan.trim is not None:
		held -= {entry.key for entry in plan.trim.selection.entries} | {(item.name.casefold(), item.dir_id) for item in plan.trim.replaced}
	for member in plan.members:
		if member.dir_id in plan.directories.known and (member.name.casefold(), member.dir_id) in held:
			where = plan.directories.paths[member.dir_id] or "\\"
			raise _fail("files", f"reactos.cab already installs {member.name} to {where}; remix.cab must not replace it", member.name)


def build(resolved, kit, tree: Path, notices: dict[str, bytes], token: str, force_script: bool = False) -> Plan:
	"""The plan for `resolved` on `kit` and the extracted `tree`. `notices` maps the names of the notices the disc root and the Windows
	folder hold to their bytes; `token` is the build's nonce; `force_script` makes the plan carry `REMIX.CMD` even with nothing to do
	(the test install CD, whose boot always ends with a nonce)."""
	folder = Path(resolved.folder)
	plan = Plan(directories=Directories(kit.base["dir_ids"]))
	for name, data in notices.items():
		plan.members.append(Member(name, data, plan.directories.root_id()))
		plan.installed.append(Installed(f"{INSTALL_ROOT}/{name}", "cabinet", data, REMIX_COMPONENT))
	wallpapers = _wallpapers(resolved, kit, folder, tree, plan)
	_theme(resolved, kit, tree, plan, wallpapers)
	actions: list[firstlogon.Action] = []
	_files(resolved, folder, plan, actions)
	_shortcuts(resolved, plan, actions)
	_removals(resolved, tree, plan, actions)
	_menu_removals(resolved, actions)
	_logon_registry(resolved, actions)
	needs_script = bool(actions)
	if needs_script or force_script:
		plan.actions = actions
		plan.script = firstlogon.render(token, actions)
		root = plan.directories.lookup(firstlogon.FOLDER)
		plan.members.append(Member(firstlogon.SCRIPT, plan.script, root))
		plan.members.append(Member(firstlogon.NONCE_FILE, f"{token}\r\n".encode("ascii"), root))
		if not needs_script:
			plan.testcd_only = [
				f"{INSTALL_ROOT}/{firstlogon.FOLDER}/{firstlogon.SCRIPT}",
				f"{INSTALL_ROOT}/{firstlogon.FOLDER}/{firstlogon.NONCE_FILE}",
			]
	selection = trimresolve.selection_of(resolved)
	plan.ops = hiveinf.operations(resolved, bool(plan.script), trimresolve.switch_wanted(selection, trimresolve.features_of(resolved.kit)))
	_trim(resolved, kit, tree, plan, selection)
	_cabinet_collisions(plan, kit)
	return plan


def licence_texts(resolved) -> dict[str, bytes]:
	"""The remix's components' licence files, by the name each has in `LICENSES/` (`<id>-<file name>`)."""
	folder = Path(resolved.folder)
	texts = {}
	for row in resolved.tables("components"):
		for source in row.get("licence_files", []):
			texts[inventory.text_name(row["id"], source)] = (folder / source).read_bytes()
	return texts
