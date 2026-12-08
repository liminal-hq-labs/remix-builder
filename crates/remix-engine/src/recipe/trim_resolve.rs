// From the recipe's `[trim]` keys to the groups and the `[SourceFiles]` entries to leave off, with the refusals that go with them.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The trim's selection and its words live in `recipe::recipe::trim`, where the recipe, the lock and `explain` need them first; this
//! module is their front for the build and adds what only the build asks: what the remix uses that the selection removes (`needed`),
//! where an entry lands on the installed system (`installed_path`) and the add-on switch's value (`switch_wanted`).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::recipe::Resolved;
pub use super::recipe::trim::{
	ADDONS_KEY, ADDONS_SWITCH, ADDONS_VALUE, FULL, Inputs, ROOTS, Selection, addons_allowed,
	entry_for, features_of, megabytes, problems, select, switch_wanted, totals, windows_parts,
	words,
};
use super::schema::trimdata::Entry;
use crate::disc::inf::{casefold, strip};

/// The selection for a resolved recipe on its kit.
pub fn selection_of(resolved: &Resolved) -> Result<Selection, crate::core::errors::EngineError> {
	select(
		&Inputs::of(&|key| resolved.value(key)),
		resolved.kit.as_ref(),
	)
}

/// Where an entry lands, relative to the system drive: `ReactOS/system32/sol.exe`, or `Program Files/Afterglow/Porchlight/AGPORCH.EXE` for
/// the fork's absolute folders. `dir_ids` is the kit's `base.json` table (`/` separators).
pub fn installed_path(entry: &Entry, dir_ids: &Value) -> String {
	let folder = dir_ids
		.get(entry.dir_id.to_string())
		.and_then(Value::as_str)
		.unwrap_or("");
	if casefold(folder).starts_with("program files") {
		return format!("{folder}/{}", entry.name);
	}
	["ReactOS", folder, entry.name.as_str()]
		.iter()
		.filter(|part| !part.is_empty())
		.copied()
		.collect::<Vec<_>>()
		.join("/")
}

fn windows(path: &str) -> String {
	casefold(strip(path).trim_matches('"').replace('/', "\\").as_str())
}

/// The program in a command line: a quoted first token, or the first word.
fn command_path(command: &str) -> String {
	let text = strip(command);
	match text.strip_prefix('"') {
		Some(rest) => rest.split('"').next().unwrap_or("").to_string(),
		None => text.split(' ').next().unwrap_or("").to_string(),
	}
}

/// What in the selection `path` (a Windows path) is: the removed file's name or the folder a group leaves empty, or `None`.
fn hit(path: &str, selection: &Selection, dir_ids: &Value) -> Option<String> {
	let wanted = windows(path);
	let relative = wanted.strip_prefix("c:\\")?.replace('\\', "/");
	for entry in &selection.entries {
		if casefold(&installed_path(entry, dir_ids)) == relative {
			return Some(entry.name.clone());
		}
	}
	for id in &selection.groups {
		let Some(group) = selection.data.group(id) else {
			continue;
		};
		for folder in &group.absent_after_install {
			let folded = casefold(folder);
			if relative == folded || relative.starts_with(&format!("{folded}/")) {
				return Some(folder.clone());
			}
		}
	}
	None
}

/// The folders (relative to the Windows folder, without case) that the base's `[SourceFiles]` fills only with files the selection
/// removes, with the folder's name for the message.
fn only_removed_folders(
	selection: &Selection,
	cab_tree: &Value,
	dir_ids: &Value,
) -> BTreeMap<String, String> {
	let mut by_dir: BTreeMap<i64, Vec<(String, i64)>> = BTreeMap::new();
	for row in cab_tree["files"].as_array().into_iter().flatten() {
		let dir_id = row["dir_id"].as_i64().unwrap_or(0);
		by_dir
			.entry(dir_id)
			.or_default()
			.push((casefold(row["name"].as_str().unwrap_or("")), dir_id));
	}
	let removed = selection.keys();
	let mut made = BTreeMap::new();
	for (dir_id, rows) in by_dir {
		let path = dir_ids
			.get(dir_id.to_string())
			.and_then(Value::as_str)
			.unwrap_or("");
		if !path.is_empty() && rows.iter().all(|row| removed.contains(row)) {
			made.insert(casefold(path), path.replace('/', "\\"));
		}
	}
	made
}

/// `(key, reason)` for every thing the remix uses that the selection removes. The keys the remix sets that name files: `[[shortcuts]]`
/// target and icon, `[[startup]]` programs, `[[files]]` folders only a removed group made, `wallpapers.default` and the wallpaper of the
/// chosen scheme, and Porchlight while the tour is not off.
pub fn needed(resolved: &Resolved, selection: &Selection) -> Vec<(String, String)> {
	if !selection.any() {
		return Vec::new();
	}
	let kit = resolved.kit.as_ref();
	let null = Value::Null;
	let dir_ids = kit.map_or(&null, |kit| &kit.base["dir_ids"]);
	let mut found: Vec<(String, String)> = Vec::new();
	for (index, row) in resolved.tables("shortcuts").iter().enumerate() {
		for field in ["target", "icon"] {
			let text = row[field].as_str().unwrap_or("");
			let found_hit = if text.is_empty() {
				None
			} else {
				hit(text, selection, dir_ids)
			};
			if let Some(what) = found_hit {
				found.push((
					format!("shortcuts[{index}].{field}"),
					format!(
						"the shortcut {} uses {what}, which the trim leaves off",
						row["name"].as_str().unwrap_or("")
					),
				));
			}
		}
	}
	for (index, row) in resolved.tables("startup").iter().enumerate() {
		let program = command_path(row["command"].as_str().unwrap_or(""));
		if let Some(what) = hit(&program, selection, dir_ids) {
			found.push((
				format!("startup[{index}].command"),
				format!(
					"the startup program {} uses {what}, which the trim leaves off",
					row["name"].as_str().unwrap_or("")
				),
			));
		}
	}
	if let Some(kit) = kit
		&& let Some(cab_tree) = &kit.cab_tree
	{
		let made = only_removed_folders(selection, cab_tree, dir_ids);
		for (index, row) in resolved.tables("files").iter().enumerate() {
			let destination = row["destination"].as_str().unwrap_or("");
			let parts = windows_parts(destination);
			let folder = if parts.len() >= 2 {
				casefold(&parts[..parts.len() - 1].join("/"))
			} else {
				String::new()
			};
			if let Some(name) = made.get(&folder) {
				found.push((
					format!("files[{index}].destination"),
					format!("{destination} goes into {name}, a folder only a removed group makes"),
				));
			}
		}
	}
	let chosen = resolved.value("wallpapers.default");
	let removed_names: BTreeSet<String> = selection
		.entries
		.iter()
		.map(|entry| casefold(&entry.name))
		.collect();
	if let Some(kit) = kit {
		if let Some(chosen) = chosen.as_str() {
			let file = kit.base["wallpapers"]
				.as_array()
				.into_iter()
				.flatten()
				.find(|item| casefold(item["name"].as_str().unwrap_or("")) == casefold(chosen))
				.and_then(|item| item["file"].as_str())
				.unwrap_or("");
			if removed_names.contains(&casefold(file)) {
				found.push((
					"wallpapers.default".into(),
					format!("{chosen} is a wallpaper the trim leaves off"),
				));
			}
		}
		let scheme = resolved.text("appearance.scheme");
		for item in kit.base["themes"].as_array().into_iter().flatten() {
			if item["id"].as_str() == Some(scheme.as_str()) {
				let file = item["file"].as_str().unwrap_or("");
				let base_name = casefold(file.rsplit('/').next().unwrap_or(""));
				let wallpaper = match &item["wallpaper"] {
					Value::Null => String::new(),
					Value::String(text) => text.clone(),
					other => other.to_string(),
				};
				let paper = casefold(wallpaper.rsplit('\\').next().unwrap_or(""));
				if removed_names.contains(&base_name) || removed_names.contains(&paper) {
					found.push((
						"appearance.scheme".into(),
						format!(
							"the {scheme} scheme's theme file or wallpaper is left off by the trim"
						),
					));
				}
			}
		}
	}
	if resolved.text("welcome.tour") != "off"
		&& !selection.groups.iter().any(|id| id == "porchlight")
		&& let Some(porch) = selection.data.group("porchlight")
	{
		let keys = selection.keys();
		if porch.files.iter().any(|entry| keys.contains(&entry.key())) {
			found.push((
				"welcome.tour".into(),
				"Porchlight starts at the first logon, and the trim leaves it off; set welcome.tour to off".into(),
			));
		}
	}
	found
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	fn entry(name: &str, dir_id: i64) -> Entry {
		Entry {
			name: name.into(),
			dir_id,
		}
	}

	#[test]
	fn an_entry_lands_under_reactos_or_in_the_forks_absolute_folder() {
		let dirs = json!({"1": "", "2": "system32", "83": "Program Files/Afterglow/Porchlight"});
		assert_eq!(installed_path(&entry("a.txt", 1), &dirs), "ReactOS/a.txt");
		assert_eq!(
			installed_path(&entry("sol.exe", 2), &dirs),
			"ReactOS/system32/sol.exe"
		);
		assert_eq!(
			installed_path(&entry("AGPORCH.EXE", 83), &dirs),
			"Program Files/Afterglow/Porchlight/AGPORCH.EXE"
		);
		assert_eq!(installed_path(&entry("x", 9), &dirs), "ReactOS/x");
	}

	#[test]
	fn a_command_names_its_program_quoted_or_not() {
		assert_eq!(command_path("\"C:\\a b\\x.exe\" /s"), "C:\\a b\\x.exe");
		assert_eq!(command_path("C:\\x.exe /s"), "C:\\x.exe");
		assert_eq!(
			windows(" \"C:/ReactOS/System32/X.EXE\" "),
			"c:\\reactos\\system32\\x.exe"
		);
	}
}
