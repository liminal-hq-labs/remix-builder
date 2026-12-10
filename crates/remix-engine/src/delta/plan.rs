// The payload plan: from the resolved recipe, the base kit and the extracted tree, every file the remix installs, the registry
// operations, the theme, the first-logon actions, and what the live environment gets. Nothing is written here.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `delta/plan.py`. `[[files]]` under `C:\ReactOS\` go in `remix.cab` with the directory id `reactos.inf` gives that folder, or a
//! new directory entry in `remix.inf`; files elsewhere (`C:\Quill\...`) go in the cabinet under `Remix\payload\...` and `REMIX.CMD` copies
//! them at the first logon.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use super::edits;
use super::firstlogon::{self, Action, check_text, mkdir_chain};
use super::hiveinf;
use super::lnk::{Link, make_lnk};
use super::regtoinf::{DELETE, REG_DWORD, REG_SZ, RegOp};
use super::theme;
use crate::core::errors::EngineError;
use crate::disc::cab::Reader;
use crate::disc::cab_write::Member;
use crate::disc::inf::{casefold, py_path};
use crate::kit::inventory::text_name;
use crate::kit::kit::Kit;
use crate::recipe::recipe::Resolved;
use crate::recipe::trim_apply::{self, Applied};
use crate::recipe::trim_resolve::{self, switch_wanted, windows_parts};

/// The folder the installed system lives in, under the drive's root.
pub const INSTALL_ROOT: &str = "ReactOS";
const WALLPAPER_DIR: &str = "Web\\Wallpaper";
const THEME_DIR: &str = "Resources\\Themes\\Afterglow";
const LIVE_WALLPAPERS: &str = "reactos/Web/Wallpaper/";
const LIVE_THEMES: &str = "reactos/Resources/Themes/Afterglow/";
const LIVE_DESKTOP: &str = "Profiles/All Users/Desktop/";
const ALL_USERS: &str = "%ALLUSERSPROFILE%";
/// Where Setup puts a Quick Launch link (shortcuts.inf `QuickLaunchShortcuts`, CSIDL 26 under the profile's Application Data), after the profile's folder.
const QUICK_LAUNCH: &str = "\\Microsoft\\Internet Explorer\\Quick Launch";
/// The links the fork's setup puts on the desktop (shortcuts.inf and afterglow's own; the install CD adds Install ReactOS).
const STOCK_LINKS: [&str; 4] = [
	"Afterglow Read Me",
	"Applications Manager",
	"Command Prompt",
	"Install ReactOS",
];
const STAGING: &str = "Remix\\payload";
/// The licence component the remix's own files belong to.
pub const REMIX_COMPONENT: &str = "remix";

/// The `[Directories]` of `remix.inf`: the ids `reactos.inf` already gives (from the kit's `dir_ids`) and new ids for the rest, which start
/// after the highest and are handed out in the order they are asked for.
#[derive(Debug, Clone, Default)]
pub struct Directories {
	/// Each id's path (`\` separators).
	pub paths: BTreeMap<i64, String>,
	/// The ids the base already has.
	pub known: BTreeSet<i64>,
	by_path: BTreeMap<String, i64>,
	next: i64,
}

impl Directories {
	/// The table of `dir_ids` (`{"1": "", "2": "system32"}`).
	pub fn new(dir_ids: &Value) -> Self {
		let mut paths = BTreeMap::new();
		for (number, path) in dir_ids.as_object().into_iter().flatten() {
			if let Ok(number) = number.parse::<i64>() {
				paths.insert(number, path.as_str().unwrap_or("").replace('/', "\\"));
			}
		}
		let known = paths.keys().copied().collect();
		let by_path = paths
			.iter()
			.map(|(number, path)| (casefold(path), *number))
			.collect();
		let next = paths.keys().max().copied().unwrap_or(0) + 1;
		Self {
			paths,
			known,
			by_path,
			next,
		}
	}

	/// The id of `path` (`\` separators, `""` for the Windows folder), made new if no directory has it.
	pub fn lookup(&mut self, path: &str) -> i64 {
		if let Some(number) = self.by_path.get(&casefold(path)) {
			return *number;
		}
		let number = self.next;
		self.next += 1;
		self.paths.insert(number, path.to_string());
		self.by_path.insert(casefold(path), number);
		number
	}

	/// The id of the Windows folder itself.
	pub fn root_id(&mut self) -> i64 {
		self.lookup("")
	}
}

/// A file the installed system holds: where, how it gets there, its bytes and its component.
#[derive(Debug, Clone)]
pub struct Installed {
	/// Relative to the system drive's root: `ReactOS/Web/Wallpaper/Lake.bmp`, `Quill/QUILL32.EXE`.
	pub path: String,
	/// `cabinet` or `first-logon`.
	pub how: &'static str,
	/// Its bytes.
	pub data: Vec<u8>,
	/// Its licence component.
	pub component: String,
}

/// Everything the remix installs and changes.
#[derive(Debug, Clone, Default)]
pub struct Plan {
	/// The cabinet's members.
	pub members: Vec<Member>,
	/// The cabinet's directory table.
	pub directories: Directories,
	/// The installed files.
	pub installed: Vec<Installed>,
	/// The registry operations.
	pub ops: Vec<RegOp>,
	/// The first-logon actions.
	pub actions: Vec<Action>,
	/// `REMIX.CMD`, when the plan has one.
	pub script: Option<Vec<u8>>,
	/// `%WINDIR%\Resources\Themes\Afterglow\remix.theme`, or a scheme's own `.theme`.
	pub theme_value: Option<String>,
	/// `remix.theme`, when the plan makes one.
	pub theme_file: Option<Vec<u8>>,
	/// Paths on the disc, with their bytes.
	pub live_files: Vec<(String, Vec<u8>)>,
	/// Paths on the disc taken away.
	pub live_removed: Vec<String>,
	/// Files only the test install CD's cabinet carries.
	pub testcd_only: Vec<String>,
	/// Notes the build warns about.
	pub notes: Vec<String>,
	/// What the trim left off, or `None` for a remix that trims nothing.
	pub trim: Option<Applied>,
}

fn fail(key: &str, message: impl std::fmt::Display, subject: Option<&str>) -> EngineError {
	EngineError::new("key.unsupported", format!("{key}: {message}"))
		.with_subject(subject.unwrap_or(key))
}

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
	row[key].as_str().unwrap_or("")
}

fn read(path: &Path) -> Result<Vec<u8>, EngineError> {
	std::fs::read(path).map_err(|error| {
		EngineError::new(
			"file.missing",
			format!("{} cannot be read: {error}", py_path(path)),
		)
		.with_subject(py_path(path))
	})
}

/// Python's `Path(text).stem`.
fn stem(source: &str) -> String {
	let name = source.rsplit('/').next().unwrap_or(source);
	match name.rfind('.') {
		Some(at) if at > 0 && at + 1 < name.len() => name[..at].to_string(),
		_ => name.to_string(),
	}
}

fn theme_step(
	resolved: &Resolved,
	kit: &Kit,
	tree: &Path,
	plan: &mut Plan,
	wallpapers: &BTreeMap<String, String>,
) -> Result<(), EngineError> {
	let scheme = resolved.text("appearance.scheme");
	let chosen = resolved.value("wallpapers.default");
	let custom = !chosen.is_null() || !resolved.is_default("wallpapers.fit");
	if !custom && resolved.is_default("appearance.scheme") {
		return Ok(());
	}
	let entry = kit.base["themes"]
		.as_array()
		.into_iter()
		.flatten()
		.find(|item| item["id"].as_str() == Some(scheme.as_str()))
		.ok_or_else(|| {
			fail(
				"appearance.scheme",
				format!("the base kit has no theme called {scheme}"),
				None,
			)
		})?;
	if !custom {
		plan.theme_value = Some(text(entry, "install_path").to_string());
		return Ok(());
	}
	let mut file: Option<&str> = None;
	if let Some(chosen) = chosen.as_str() {
		file = Some(
			wallpapers
				.get(&casefold(chosen))
				.map(String::as_str)
				.ok_or_else(|| {
					fail(
						"wallpapers.default",
						format!(
							"{} is neither a wallpaper of the base nor one of [[wallpapers.extra]]",
							crate::disc::inf::py_repr(chosen)
						),
						None,
					)
				})?,
		);
	}
	let base_theme = read(&tree.join(text(entry, "file")))?;
	let fit = resolved.text("wallpapers.fit");
	let made = theme::render(
		&base_theme,
		&resolved.text("remix.title"),
		file,
		if resolved.is_default("wallpapers.fit") {
			None
		} else {
			Some(fit.as_str())
		},
	)?;
	plan.theme_value = Some(edits::theme_path(theme::NAME));
	let id = plan.directories.lookup(THEME_DIR);
	plan.members
		.push(Member::new(theme::NAME, made.clone(), id));
	let theme_dir = THEME_DIR.replace('\\', "/");
	plan.installed.push(Installed {
		path: format!("{INSTALL_ROOT}/{theme_dir}/{}", theme::NAME),
		how: "cabinet",
		data: made.clone(),
		component: REMIX_COMPONENT.into(),
	});
	plan.live_files
		.push((format!("{LIVE_THEMES}{}", theme::NAME), made.clone()));
	plan.theme_file = Some(made);
	Ok(())
}

/// `[[files]]`: into the cabinet under the Windows folder, or staged for the first logon to copy.
fn files_step(
	resolved: &Resolved,
	folder: &Path,
	plan: &mut Plan,
	actions: &mut Vec<Action>,
) -> Result<(), EngineError> {
	let mut copies = 0;
	for row in resolved.tables("files") {
		let destination = text(&row, "destination");
		let source = text(&row, "source");
		let parts = windows_parts(destination);
		let data = read(&folder.join(source))?;
		let component = text(&row, "component").to_string();
		if parts.len() < 2 {
			return Err(fail(
				"files",
				format!(
					"{destination} is at the root of the drive, where only the disc's notices go"
				),
				Some(source),
			));
		}
		let last = parts[parts.len() - 1].clone();
		if casefold(&parts[0]) == casefold(INSTALL_ROOT) {
			let where_ = parts[1..parts.len() - 1].join("\\");
			let id = plan.directories.lookup(&where_);
			plan.members.push(Member::new(last, data.clone(), id));
			let mut path = vec![INSTALL_ROOT.to_string()];
			path.extend(parts[1..].iter().cloned());
			plan.installed.push(Installed {
				path: path.join("/"),
				how: "cabinet",
				data,
				component,
			});
			continue;
		}
		for part in &parts {
			check_text(part, "the file destination")?;
		}
		copies += 1;
		let mut staged = vec![STAGING.to_string()];
		staged.extend(parts[..parts.len() - 1].iter().cloned());
		let id = plan.directories.lookup(&staged.join("\\"));
		plan.members
			.push(Member::new(last.clone(), data.clone(), id));
		plan.installed.push(Installed {
			path: parts.join("/"),
			how: "first-logon",
			data,
			component,
		});
		let path = parts.join("\\");
		let target = format!("C:\\{}", parts[..parts.len() - 1].join("\\"));
		let source = format!("%RX%\\payload\\{path}");
		let mut lines = mkdir_chain(&target);
		lines.push(format!("copy /y \"{source}\" \"C:\\{path}\" > nul"));
		actions.push(Action {
			id: format!("file-{copies:02}"),
			what: format!("copy {last} to {target}"),
			lines,
		});
	}
	Ok(())
}

/// `[[wallpapers.extra]]`: each into the cabinet's `Web\Wallpaper` and the live folder. Returns every wallpaper's file name by name.
fn wallpapers_step(
	resolved: &Resolved,
	kit: &Kit,
	folder: &Path,
	tree: &Path,
	plan: &mut Plan,
) -> Result<BTreeMap<String, String>, EngineError> {
	let mut names: BTreeMap<String, String> = kit.base["wallpapers"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|item| (casefold(text(item, "name")), text(item, "file").to_string()))
		.collect();
	for row in resolved.tables("wallpapers.extra") {
		let source = text(&row, "source");
		let name = match text(&row, "name") {
			"" => stem(source),
			given => given.to_string(),
		};
		let file = format!("{name}.bmp");
		if tree.join(LIVE_WALLPAPERS).join(&file).exists() || names.contains_key(&casefold(&name)) {
			return Err(fail(
				"wallpapers.extra",
				format!("the base already has a wallpaper called {name}; give yours another name"),
				Some(source),
			));
		}
		let data = read(&folder.join(source))?;
		let id = plan.directories.lookup(WALLPAPER_DIR);
		plan.members
			.push(Member::new(file.clone(), data.clone(), id));
		plan.installed.push(Installed {
			path: format!("{INSTALL_ROOT}/Web/Wallpaper/{file}"),
			how: "cabinet",
			data: data.clone(),
			component: text(&row, "component").to_string(),
		});
		plan.live_files
			.push((format!("{LIVE_WALLPAPERS}{file}"), data));
		names.insert(casefold(&name), file);
	}
	Ok(names)
}

fn shortcuts_step(
	resolved: &Resolved,
	plan: &mut Plan,
	actions: &mut Vec<Action>,
) -> Result<(), EngineError> {
	for (index, row) in resolved.tables("shortcuts").iter().enumerate() {
		let number = index + 1;
		let name = check_text(text(row, "name"), "the shortcut name")?;
		let place = text(row, "place");
		let folder = text(row, "folder");
		let link = make_lnk(&Link {
			target: text(row, "target"),
			arguments: text(row, "arguments"),
			working_dir: text(row, "working_dir"),
			description: text(row, "description"),
			show_command: 1,
			icon: text(row, "icon"),
			icon_index: row["icon_index"].as_i64().unwrap_or(0),
		})
		.map_err(|_| {
			fail(
				"shortcuts",
				format!(
					"the shortcut {name} holds text that is not ASCII, which a link made at build time must be"
				),
				Some(&name),
			)
		})?;
		let lnk = format!("LNK{number:02}.LNK");
		let id = plan.directories.lookup(firstlogon::FOLDER);
		plan.members
			.push(Member::new(lnk.clone(), link.clone(), id));
		let (target, where_) = if place == "desktop" {
			plan.live_files
				.push((format!("{LIVE_DESKTOP}{name}.lnk"), link));
			(
				format!("{ALL_USERS}\\Desktop"),
				"the All Users desktop".to_string(),
			)
		} else {
			let mut target = format!("{ALL_USERS}\\Start Menu\\Programs");
			let mut where_ = "the All Users Start menu, Programs".to_string();
			if !folder.is_empty() {
				target.push_str(&format!("\\{}", check_text(folder, "the shortcut folder")?));
				where_.push_str(&format!("\\{folder}"));
			}
			(target, where_)
		};
		let mut lines = mkdir_chain(&target);
		lines.push(format!(
			"copy /y \"%RX%\\{lnk}\" \"{target}\\{name}.lnk\" > nul"
		));
		actions.push(Action {
			id: format!("shortcut-{number:02}"),
			what: format!("copy {lnk} to {where_} as {name}.lnk"),
			lines,
		});
	}
	Ok(())
}

fn removals_step(
	resolved: &Resolved,
	tree: &Path,
	plan: &mut Plan,
	actions: &mut Vec<Action>,
) -> Result<(), EngineError> {
	let mut names: Vec<String> = resolved
		.value("desktop.remove_links")
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(|item| item.as_str().map(str::to_string))
		.collect();
	let listed = names.len();
	if resolved.value("desktop.hide_icons").as_bool() == Some(true) {
		// Hiding the icons is for a desktop with only the remix's own shortcuts, so the stock links go too.
		let have: BTreeSet<String> = names.iter().map(|name| casefold(name)).collect();
		names.extend(
			STOCK_LINKS
				.iter()
				.filter(|name| !have.contains(&casefold(name)))
				.map(|name| name.to_string()),
		);
	}
	for (index, name) in names.iter().enumerate() {
		let number = index + 1;
		check_text(name, "the link name")?;
		// Setup makes the stock links in the Default User desktop (syssetup's `DesktopShortcuts` use CSIDL_DESKTOP), which the first logon
		// copies into the user's profile; the live disc keeps them in All Users. A link can be in any of the three, so each is cleared.
		let places = [
			format!("{ALL_USERS}\\Desktop"),
			"%USERPROFILE%\\Desktop".to_string(),
			format!("{ALL_USERS}\\..\\Default User\\Desktop"),
		];
		actions.push(Action {
			id: format!("remove-link-{number:02}"),
			what: format!("delete {name}.lnk from the desktops"),
			lines: places
				.iter()
				.map(|place| {
					format!("if exist \"{place}\\{name}.lnk\" del /f /q \"{place}\\{name}.lnk\"")
				})
				.collect(),
		});
		let live = format!("{LIVE_DESKTOP}{name}.lnk");
		if tree.join(&live).is_file() {
			plan.live_removed.push(live);
		} else if number <= listed {
			// Only a link the recipe names is worth a note; the stock links `hide_icons` adds itself may not be on the live desktop.
			plan.notes
				.push(format!("the live desktop has no link called {name}"));
		}
	}
	Ok(())
}

/// `startmenu.remove_links`: the links Setup puts in the Start menu's Programs folder and in Quick Launch. Setup may make them in the All
/// Users or the Default User profile, and the first logon copies the Default User's into the user's, so each name is cleared from all
/// three (Quick Launch from the user's and the Default User's). The installed system only: the live environment is left as the disc has it.
fn menu_removals_step(resolved: &Resolved, actions: &mut Vec<Action>) -> Result<(), EngineError> {
	let places = [
		format!("{ALL_USERS}\\Start Menu\\Programs"),
		"%USERPROFILE%\\Start Menu\\Programs".to_string(),
		format!("{ALL_USERS}\\..\\Default User\\Start Menu\\Programs"),
		format!("%APPDATA%{QUICK_LAUNCH}"),
		format!("{ALL_USERS}\\..\\Default User\\Application Data{QUICK_LAUNCH}"),
	];
	let value = resolved.value("startmenu.remove_links");
	let names = value
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(|item| item.as_str().map(str::to_string));
	for (index, name) in names.enumerate() {
		check_text(&name, "the link name")?;
		actions.push(Action {
			id: format!("remove-menu-link-{:02}", index + 1),
			what: format!("delete {name}.lnk from the Start menu and Quick Launch"),
			lines: places
				.iter()
				.map(|place| {
					format!("if exist \"{place}\\{name}.lnk\" del /f /q \"{place}\\{name}.lnk\"")
				})
				.collect(),
		});
	}
	Ok(())
}

/// `[registry] logon_files`: each write or value deletion as one `reg` command of the first-logon script.
fn logon_registry_step(resolved: &Resolved, actions: &mut Vec<Action>) -> Result<(), EngineError> {
	for (index, op) in hiveinf::logon_ops(resolved)?.iter().enumerate() {
		let number = index + 1;
		check_text(&op.key, "the registry key")?;
		if !op.name.is_empty() {
			check_text(&op.name, "the registry value name")?;
		}
		let key = format!("\"{}\\{}\"", op.root, op.key);
		let name = if op.name.is_empty() {
			"/ve".to_string()
		} else {
			format!("/v \"{}\"", op.name)
		};
		let shown = if op.name.is_empty() {
			"(default)"
		} else {
			op.name.as_str()
		};
		let (line, what) = if op.kind == DELETE {
			(
				format!("reg delete {key} {name} /f > nul"),
				format!("delete {shown} from {}\\{}", op.root, op.key),
			)
		} else if op.kind == REG_DWORD {
			(
				format!(
					"reg add {key} {name} /t REG_DWORD /d {} /f > nul",
					op.data_text()
				),
				format!("set {shown} in {}\\{}", op.root, op.key),
			)
		} else if op.kind == REG_SZ {
			check_text(&op.data_text(), "the registry value")?;
			(
				format!(
					"reg add {key} {name} /t REG_SZ /d \"{}\" /f > nul",
					op.data_text()
				),
				format!("set {shown} in {}\\{}", op.root, op.key),
			)
		} else {
			return Err(fail(
				"registry.logon_files",
				format!(
					"{shown} in {} is a {} value; the first logon writes only DWORD and string values and deletions",
					op.key, op.kind
				),
				Some(&op.source),
			));
		};
		actions.push(Action {
			id: format!("registry-{number:02}"),
			what,
			lines: vec![line],
		});
	}
	Ok(())
}

/// The trim: refuse what the remix uses, filter the INFs, put the filtered copies of the cabinet's own INFs into `remix.cab` under the same
/// name and directory id (their lines are out of `reactos.inf`), and audit what is left.
fn trim_step(
	reader: &Reader<'_>,
	resolved: &Resolved,
	kit: &Kit,
	tree: &Path,
	plan: &mut Plan,
	selection: &trim_resolve::Selection,
) -> Result<(), EngineError> {
	if !selection.any() {
		return Ok(());
	}
	if let Some((key, reason)) = trim_resolve::needed(resolved, selection).into_iter().next() {
		return Err(EngineError::new("trim.needed", format!("{key}: {reason}")).with_subject(key));
	}
	let own: BTreeSet<(String, i64)> = plan
		.members
		.iter()
		.map(|member| (casefold(&member.name), member.dir_id))
		.collect();
	let applied = trim_apply::apply(reader, selection, kit, tree)?;
	let mut extra: Vec<(String, Vec<u8>)> =
		vec![("i386/remixreg.inf".to_string(), hiveinf::render(&plan.ops)?)];
	if let Some(file) = &plan.theme_file {
		extra.push(("remix.theme".to_string(), file.clone()));
	}
	trim_apply::audit(reader, &applied, kit, tree, &own, &extra)?;
	for item in &applied.replaced {
		plan.members.push(Member::new(
			item.name.clone(),
			item.data.clone(),
			item.dir_id,
		));
	}
	for (path, data) in applied.files_installed() {
		plan.installed.push(Installed {
			path,
			how: "cabinet",
			data,
			component: trim_apply::COMPONENT.into(),
		});
	}
	plan.trim = Some(applied);
	Ok(())
}

/// Refuses a file `reactos.cab` already installs to the same place: the later cabinet's copy would win and change the base. A file the
/// trim leaves out of `reactos.inf` is not installed from `reactos.cab`, so a remix may supply its own at that place.
fn cabinet_collisions(plan: &Plan, kit: &Kit) -> Result<(), EngineError> {
	let mut held: BTreeSet<(String, i64)> = kit.cab_tree["files"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|entry| {
			(
				casefold(text(entry, "name")),
				entry["dir_id"].as_i64().unwrap_or(0),
			)
		})
		.collect();
	if let Some(applied) = &plan.trim {
		for key in applied.taken_out() {
			held.remove(&key);
		}
	}
	for member in &plan.members {
		if plan.directories.known.contains(&member.dir_id)
			&& held.contains(&(casefold(&member.name), member.dir_id))
		{
			let where_ = plan.directories.paths[&member.dir_id].clone();
			let where_ = if where_.is_empty() {
				"\\".to_string()
			} else {
				where_
			};
			return Err(fail(
				"files",
				format!(
					"reactos.cab already installs {} to {where_}; remix.cab must not replace it",
					member.name
				),
				Some(&member.name),
			));
		}
	}
	Ok(())
}

/// The plan for `resolved` on `kit` and the extracted `tree`. `notices` are the notices the disc root and the Windows folder hold, by name;
/// `token` is the build's nonce; `force_script` makes the plan carry `REMIX.CMD` even with nothing to do (the test install CD, whose boot
/// always ends with a nonce).
pub fn build(
	reader: &Reader<'_>,
	resolved: &Resolved,
	kit: &Kit,
	tree: &Path,
	notices: &[(String, Vec<u8>)],
	token: &str,
	force_script: bool,
) -> Result<Plan, EngineError> {
	let folder = resolved.folder.clone();
	let mut plan = Plan {
		directories: Directories::new(&kit.base["dir_ids"]),
		..Plan::default()
	};
	for (name, data) in notices {
		let id = plan.directories.root_id();
		plan.members
			.push(Member::new(name.clone(), data.clone(), id));
		plan.installed.push(Installed {
			path: format!("{INSTALL_ROOT}/{name}"),
			how: "cabinet",
			data: data.clone(),
			component: REMIX_COMPONENT.into(),
		});
	}
	let wallpapers = wallpapers_step(resolved, kit, &folder, tree, &mut plan)?;
	theme_step(resolved, kit, tree, &mut plan, &wallpapers)?;
	let mut actions: Vec<Action> = Vec::new();
	files_step(resolved, &folder, &mut plan, &mut actions)?;
	shortcuts_step(resolved, &mut plan, &mut actions)?;
	removals_step(resolved, tree, &mut plan, &mut actions)?;
	menu_removals_step(resolved, &mut actions)?;
	logon_registry_step(resolved, &mut actions)?;
	let needs_script = !actions.is_empty();
	if needs_script || force_script {
		let script = firstlogon::render(token, &actions)?;
		plan.actions = actions;
		let root = plan.directories.lookup(firstlogon::FOLDER);
		plan.members
			.push(Member::new(firstlogon::SCRIPT, script.clone(), root));
		plan.members.push(Member::new(
			firstlogon::NONCE_FILE,
			format!("{token}\r\n").into_bytes(),
			root,
		));
		plan.script = Some(script);
		if !needs_script {
			plan.testcd_only = vec![
				format!(
					"{INSTALL_ROOT}/{}/{}",
					firstlogon::FOLDER,
					firstlogon::SCRIPT
				),
				format!(
					"{INSTALL_ROOT}/{}/{}",
					firstlogon::FOLDER,
					firstlogon::NONCE_FILE
				),
			];
		}
	}
	let selection = trim_resolve::selection_of(resolved)?;
	let addons = switch_wanted(&selection, trim_resolve::features_of(resolved.kit.as_ref()));
	plan.ops = hiveinf::operations(resolved, plan.script.is_some(), addons)?;
	trim_step(reader, resolved, kit, tree, &mut plan, &selection)?;
	cabinet_collisions(&plan, kit)?;
	Ok(plan)
}

/// The remix's components' licence files, by the name each has in `LICENSES/` (`<id>-<file name>`).
pub fn licence_texts(resolved: &Resolved) -> Result<Vec<(String, Vec<u8>)>, EngineError> {
	let mut texts = Vec::new();
	for row in resolved.tables("components") {
		for source in row["licence_files"].as_array().into_iter().flatten() {
			let source = source.as_str().unwrap_or("");
			texts.push((
				text_name(text(&row, "id"), source),
				read(&resolved.folder.join(source))?,
			));
		}
	}
	Ok(texts)
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	#[test]
	fn new_directories_follow_the_highest_id_and_match_without_case() {
		let mut dirs = Directories::new(&json!({"1": "", "2": "system32", "10": "Web/Wallpaper"}));
		assert_eq!(dirs.lookup("SYSTEM32"), 2);
		assert_eq!(dirs.lookup("Web\\wallpaper"), 10);
		assert_eq!(dirs.lookup("Remix"), 11);
		assert_eq!(dirs.lookup("remix"), 11);
		assert_eq!(dirs.lookup("Remix\\payload"), 12);
		assert_eq!(dirs.root_id(), 1);
		assert_eq!(dirs.known.len(), 3);
		assert_eq!(dirs.paths[&10], "Web\\Wallpaper");
	}

	#[test]
	fn a_stem_is_a_file_name_without_its_last_extension() {
		assert_eq!(stem("wallpapers/lake.bmp"), "lake");
		assert_eq!(stem("a.tar.gz"), "a.tar");
		assert_eq!(stem(".hidden"), ".hidden");
		assert_eq!(stem("noext"), "noext");
		assert_eq!(stem("a."), "a.");
	}
}
