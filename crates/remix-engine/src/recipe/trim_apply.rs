// Apply a trim selection to the disc's files: the filtered `i386/reactos.inf` and `i386/registry.inf`, filtered copies of the INFs that live
// in `reactos.cab` (to go into `remix.cab` under the same name and directory id), and the record of everything removed.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `trim/apply.py`. Nothing is written here; `delta::build` puts the bytes into the tree. The registry INF's lines are read by a
//! small reader with the rules of Python's `csv` module (one line, a comma, double quotes, initial spaces skipped).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Value, json};

use super::trim_filter::{self as filter, NamePattern};
use super::trim_resolve::{Selection, installed_path};
use crate::core::errors::EngineError;
use crate::delta::edits;
use crate::disc::cab::Reader;
use crate::disc::inf::{InfFile, casefold, lstrip, strip};
use crate::kit::kit::Kit;
use crate::recipe::schema::trimdata::Entry;

/// `reactos.inf` on the disc.
pub const REACTOS_INF: &str = "i386/reactos.inf";
/// `registry.inf` on the disc.
pub const REGISTRY_INF: &str = "i386/registry.inf";
/// The cabinet.
pub const CABINET: &str = "i386/reactos.cab";
/// The INFs of `reactos.cab` the audit always reads.
pub const CABINET_INFS: [&str; 4] = [
	"shortcuts.inf",
	"rosapps_shortcuts.inf",
	"syssetup.inf",
	"afterglow_shortcuts.inf",
];
const FLAG_KEYONLY: i64 = 0x10;
const FLAG_DELETE_VALUE: i64 = 0x4;
const FLAG_DELETE_KEY: i64 = 0x8;
/// The licence component the base's own files belong to.
pub const COMPONENT: &str = "reactos";

fn hive(root: &str) -> Option<&'static str> {
	match root {
		"HKLM" => Some("machine"),
		"HKCU" => Some("default-user"),
		"HKCR" => Some("classes"),
		_ => None,
	}
}

/// An INF of `reactos.cab` the trim filtered: its name, directory id and directory, and the bytes `remix.cab` carries instead.
#[derive(Debug, Clone)]
pub struct Replaced {
	/// The file name.
	pub name: String,
	/// The directory id.
	pub dir_id: i64,
	/// The directory (`/` separators).
	pub folder: String,
	/// The filtered bytes.
	pub data: Vec<u8>,
}

/// Everything the trim did, for the plan, the payload, the lock and the notices.
#[derive(Debug, Clone)]
pub struct Applied {
	/// The selection it was made from.
	pub selection: Selection,
	/// The filtered `reactos.inf`.
	pub reactos_inf: Vec<u8>,
	/// The filtered `registry.inf`.
	pub registry_inf: Vec<u8>,
	/// The INFs of the cabinet that were filtered.
	pub replaced: Vec<Replaced>,
	/// Every file left off: `path`, `sha256`, `size`, `component`.
	pub removed: Vec<Value>,
	/// Folders that are empty once the install is done.
	pub absent: Vec<String>,
	/// The shortcut lines taken out: `inf`, `section`, `line`.
	pub shortcuts_removed: Vec<Value>,
	/// The registry values taken out: `hive`, `key`, `name`.
	pub registry_removed: Vec<Value>,
	/// The `syssetup.inf` lines taken out.
	pub syssetup_removed: Vec<String>,
	/// The `[Directories]` ids dropped.
	pub directories_dropped: Vec<i64>,
}

impl Applied {
	/// The `(name, directory id)` of every `[SourceFiles]` line the trim took out of `reactos.inf`, the replaced INFs included.
	pub fn taken_out(&self) -> BTreeSet<(String, i64)> {
		let mut keys = self.selection.keys();
		keys.extend(
			self.replaced
				.iter()
				.map(|item| (casefold(&item.name), item.dir_id)),
		);
		keys
	}

	/// The filtered INFs as installed files: their path from the drive's root and bytes.
	pub fn files_installed(&self) -> Vec<(String, Vec<u8>)> {
		self.replaced
			.iter()
			.map(|item| {
				let path = if item.folder.is_empty() {
					format!("ReactOS/{}", item.name)
				} else {
					format!("ReactOS/{}/{}", item.folder, item.name)
				};
				(path, item.data.clone())
			})
			.collect()
	}
}

/// The fields of one line as Python's `csv.reader` reads it with `skipinitialspace=True` (a comma, double quotes, a doubled quote inside a
/// quoted field, an unterminated quote taken as it stands), or `None` where it raises `csv.Error`.
pub fn csv_fields(line: &str) -> Option<Vec<String>> {
	#[derive(PartialEq, Clone, Copy)]
	enum State {
		StartField,
		InField,
		InQuoted,
		QuoteInQuoted,
		EatNewline,
	}
	let mut fields: Vec<String> = Vec::new();
	let mut field = String::new();
	let mut state = State::StartField;
	for c in line.chars() {
		match state {
			State::StartField => match c {
				'\n' | '\r' => {
					fields.push(std::mem::take(&mut field));
					state = State::EatNewline;
				}
				'"' => state = State::InQuoted,
				' ' => {}
				',' => fields.push(std::mem::take(&mut field)),
				other => {
					field.push(other);
					state = State::InField;
				}
			},
			State::InField => match c {
				'\n' | '\r' => {
					fields.push(std::mem::take(&mut field));
					state = State::EatNewline;
				}
				',' => {
					fields.push(std::mem::take(&mut field));
					state = State::StartField;
				}
				other => field.push(other),
			},
			State::InQuoted => {
				if c == '"' {
					state = State::QuoteInQuoted;
				} else {
					field.push(c);
				}
			}
			State::QuoteInQuoted => match c {
				'"' => {
					field.push('"');
					state = State::InQuoted;
				}
				',' => {
					fields.push(std::mem::take(&mut field));
					state = State::StartField;
				}
				'\n' | '\r' => {
					fields.push(std::mem::take(&mut field));
					state = State::EatNewline;
				}
				other => {
					field.push(other);
					state = State::InField;
				}
			},
			State::EatNewline => {
				if c != '\n' && c != '\r' {
					return None;
				}
			}
		}
	}
	match state {
		State::StartField | State::InField | State::QuoteInQuoted => fields.push(field),
		State::InQuoted => fields.push(field),
		State::EatNewline => {}
	}
	Some(fields)
}

/// Python's `int(text, 0)`: a sign, then `0x`, `0o` or `0b` digits, or decimal digits with no leading zero (unless all zero), with single
/// underscores between digits allowed.
pub fn int_base0(text: &str) -> Option<i64> {
	let text = strip(text);
	let (negative, body) = match text.strip_prefix('-') {
		Some(rest) => (true, rest),
		None => (false, text.strip_prefix('+').unwrap_or(text)),
	};
	let lowered = body.to_ascii_lowercase();
	let (radix, digits) = if let Some(rest) = lowered.strip_prefix("0x") {
		(16, rest.to_string())
	} else if let Some(rest) = lowered.strip_prefix("0o") {
		(8, rest.to_string())
	} else if let Some(rest) = lowered.strip_prefix("0b") {
		(2, rest.to_string())
	} else {
		(10, lowered.clone())
	};
	let prefixed = radix != 10;
	let digits = if prefixed {
		digits.strip_prefix('_').unwrap_or(&digits).to_string()
	} else {
		digits
	};
	if digits.is_empty()
		|| digits.starts_with('_')
		|| digits.ends_with('_')
		|| digits.contains("__")
	{
		return None;
	}
	let clean: String = digits.chars().filter(|c| *c != '_').collect();
	if radix == 10 && clean.len() > 1 && clean.starts_with('0') && clean.chars().any(|c| c != '0') {
		return None;
	}
	let value = i64::from_str_radix(&clean, radix).ok()?;
	Some(if negative { -value } else { value })
}

/// The root, key, value name and flags of a registry INF line that writes a value, or `None` for anything else (a comment, a section
/// header, a line that only makes a key or deletes something).
pub fn parse_addreg(line: &str) -> Option<(String, String, String, String)> {
	let text = line.trim_start_matches(['\u{feff}', ' ', '\t']);
	if text.is_empty() || text.starts_with(';') || text.starts_with('[') {
		return None;
	}
	let fields = csv_fields(text)?;
	if fields.len() < 4 {
		return None;
	}
	let root = fields[0].to_uppercase();
	let hive = hive(&root)?;
	let flags = int_base0(&fields[3])?;
	if flags & (FLAG_KEYONLY | FLAG_DELETE_KEY | FLAG_DELETE_VALUE) != 0 {
		return None;
	}
	Some((hive.to_string(), root, fields[1].clone(), fields[2].clone()))
}

fn cab_row<'a>(kit: &'a Kit, name: &str) -> Result<&'a Value, EngineError> {
	let rows: Vec<&Value> = kit.cab_tree["files"]
		.as_array()
		.into_iter()
		.flatten()
		.filter(|row| casefold(row["name"].as_str().unwrap_or("")) == casefold(name))
		.collect();
	if rows.len() != 1 {
		return Err(EngineError::new(
			"trim.unknown",
			format!("{name} is not a file reactos.cab holds exactly once"),
		)
		.with_subject(name));
	}
	Ok(rows[0])
}

fn guarded(root: &Path, kit: &Kit, path: &str) -> Result<Vec<u8>, EngineError> {
	let expected = kit.disc_tree["files"]
		.as_array()
		.into_iter()
		.flatten()
		.find(|item| item["path"].as_str() == Some(path))
		.and_then(|item| item["sha256"].as_str());
	let Some(expected) = expected else {
		return Err(
			EngineError::new("guard.mismatch", format!("{path} is not in the kit"))
				.with_subject(path),
		);
	};
	edits::read_guarded(root, path, expected)
}

fn inf_of(data: &[u8], name: &str) -> Result<InfFile, EngineError> {
	InfFile::new(data).map_err(|error| {
		EngineError::new("trim.unknown", format!("{name} cannot be read: {error}"))
			.with_subject(name)
	})
}

fn registry_key(hive: &str, key: &str, name: &str) -> (String, String, String) {
	(hive.to_string(), casefold(key), casefold(name))
}

/// Filters the disc's files for `selection`. `kit` is the opened kit and `root` the extracted tree.
pub fn apply(
	reader: &Reader<'_>,
	selection: &Selection,
	kit: &Kit,
	root: &Path,
) -> Result<Applied, EngineError> {
	let groups: Vec<_> = selection
		.groups
		.iter()
		.filter_map(|id| selection.data.group(id))
		.collect();
	let cabinet = root.join(CABINET);
	// The INFs of reactos.cab: read once each, checked against the kit.
	let mut cab_infs: BTreeMap<&str, InfFile> = BTreeMap::new();
	let mut rows: BTreeMap<&str, &Value> = BTreeMap::new();
	for name in CABINET_INFS {
		let row = cab_row(kit, name)?;
		rows.insert(name, row);
		cab_infs.insert(
			name,
			inf_of(
				&filter::read_cabinet_file(reader, &cabinet, name, row)?,
				name,
			)?,
		);
	}
	let mut touched: BTreeSet<&str> = BTreeSet::new();
	let mut shortcuts_removed: Vec<Value> = Vec::new();
	let mut syssetup_removed: Vec<String> = Vec::new();
	let not_filtered = |group: &str, inf: &str| {
		EngineError::new(
			"trim.unknown",
			format!("group {group} names the INF {inf}, which the trim does not filter"),
		)
		.with_subject(inf)
	};
	for group in &groups {
		for item in &group.shortcuts {
			let Some(inf) = cab_infs.get_mut(item.inf.as_str()) else {
				return Err(not_filtered(&group.id, &item.inf));
			};
			filter::remove_exact(
				inf,
				std::slice::from_ref(&item.line),
				&item.inf,
				Some(&item.section),
			)?;
			shortcuts_removed
				.push(json!({"inf": item.inf, "section": item.section, "line": item.line}));
			touched.insert(item.inf.as_str());
		}
		for folder in &group.shortcut_folders {
			let Some(inf) = cab_infs.get_mut(folder.inf.as_str()) else {
				return Err(not_filtered(&group.id, &folder.inf));
			};
			filter::remove_exact(
				inf,
				std::slice::from_ref(&folder.line),
				&folder.inf,
				Some("ShortcutFolders"),
			)?;
			shortcuts_removed.push(
				json!({"inf": folder.inf, "section": "ShortcutFolders", "line": folder.line}),
			);
			touched.insert(folder.inf.as_str());
		}
		if !group.syssetup.is_empty() {
			let inf = cab_infs
				.get_mut("syssetup.inf")
				.expect("syssetup.inf is read above");
			filter::remove_exact(inf, &group.syssetup, "syssetup.inf", None)?;
			syssetup_removed.extend(group.syssetup.iter().cloned());
			touched.insert("syssetup.inf");
		}
	}
	// A group that removes an INF whole (the Porchlight shortcut) is not filtered, it is not installed.
	let not_installed: BTreeSet<String> = selection
		.entries
		.iter()
		.map(|entry| casefold(&entry.name))
		.collect();
	touched.retain(|name| !not_installed.contains(&casefold(name)));
	// reactos.inf: leave out the groups' files and the INFs `remix.cab` replaces.
	let mut reactos = inf_of(&guarded(root, kit, REACTOS_INF)?, REACTOS_INF)?;
	let replaced: Vec<Entry> = touched
		.iter()
		.map(|name| Entry {
			name: rows[name]["name"].as_str().unwrap_or("").to_string(),
			dir_id: rows[name]["dir_id"].as_i64().unwrap_or(0),
		})
		.collect();
	let mut wanted = selection.keys();
	wanted.extend(replaced.iter().map(Entry::key));
	let directories = filter::remove_source_files(&mut reactos, &wanted, REACTOS_INF)?;
	let dropped = filter::prune_directories(&mut reactos, &directories, REACTOS_INF)?;
	// registry.inf: each group's lines, each exactly once.
	let mut registry = inf_of(&guarded(root, kit, REGISTRY_INF)?, REGISTRY_INF)?;
	let registry_lines: Vec<String> = groups
		.iter()
		.flat_map(|group| group.registry.iter().cloned())
		.collect();
	let mut removed_records: Vec<(String, String, String)> = Vec::new();
	if !registry_lines.is_empty() {
		filter::remove_exact(&mut registry, &registry_lines, REGISTRY_INF, None)?;
		let remaining: BTreeSet<(String, String, String)> = registry
			.lines
			.iter()
			.filter_map(|line| parse_addreg(&line.text))
			.map(|(hive, _, key, name)| registry_key(&hive, &key, &name))
			.collect();
		for line in &registry_lines {
			if let Some((hive, _, key, name)) = parse_addreg(line)
				&& !remaining.contains(&registry_key(&hive, &key, &name))
			{
				removed_records.push((hive, key, name));
			}
		}
	}
	removed_records.sort_by_key(|(hive, key, name)| registry_key(hive, key, name));
	let mut absent: Vec<String> = groups
		.iter()
		.flat_map(|group| group.absent_after_install.iter().cloned())
		.collect::<BTreeSet<_>>()
		.into_iter()
		.collect();
	absent.sort();
	let mut result = Applied {
		selection: selection.clone(),
		reactos_inf: reactos.to_bytes(),
		registry_inf: registry.to_bytes(),
		replaced: replaced
			.iter()
			.map(|item| {
				let name = touched
					.iter()
					.find(|name| casefold(name) == casefold(&item.name))
					.copied()
					.unwrap_or("");
				Replaced {
					name: item.name.clone(),
					dir_id: item.dir_id,
					folder: rows[name]["dir"].as_str().unwrap_or("").to_string(),
					data: cab_infs[name].to_bytes(),
				}
			})
			.collect(),
		removed: Vec::new(),
		absent,
		shortcuts_removed,
		registry_removed: removed_records
			.iter()
			.map(|(hive, key, name)| json!({"hive": hive, "key": key, "name": name}))
			.collect(),
		syssetup_removed,
		directories_dropped: dropped,
	};
	let mut component_of: BTreeMap<(String, i64), &str> = BTreeMap::new();
	for group in &groups {
		for entry in &group.files {
			component_of.insert(entry.key(), group.component.as_str());
		}
	}
	let sizes: BTreeMap<(String, i64), &Value> = kit.cab_tree["files"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|row| {
			(
				(
					casefold(row["name"].as_str().unwrap_or("")),
					row["dir_id"].as_i64().unwrap_or(0),
				),
				row,
			)
		})
		.collect();
	for entry in &selection.entries {
		let Some(row) = sizes.get(&entry.key()) else {
			return Err(EngineError::new(
				"trim.unknown",
				format!("{} is not a file reactos.cab holds", entry.text()),
			)
			.with_subject(entry.name.clone()));
		};
		result.removed.push(json!({
			"path": installed_path(entry, &kit.base["dir_ids"]),
			"sha256": row["sha256"],
			"size": row["size"],
			"component": component_of.get(&entry.key()).copied().unwrap_or(COMPONENT),
		}));
	}
	result
		.removed
		.sort_by_key(|item| casefold(item["path"].as_str().unwrap_or("")));
	Ok(result)
}

// ---- the audit -------------------------------------------------------------------------------------------------------------------------

/// `(section, text)` for every line of an INF, in order.
pub fn inf_lines(inf: &InfFile) -> Vec<(String, String)> {
	let mut section = String::new();
	inf.lines
		.iter()
		.map(|line| {
			let text = &line.text;
			if lstrip(text).starts_with('[') && text.contains(']') {
				let stripped = strip(text).trim_matches(['[', ']']);
				section = stripped
					.split(']')
					.next()
					.unwrap_or("")
					.trim_start_matches('[')
					.to_string();
			}
			(section.clone(), text.clone())
		})
		.collect()
}

/// `(section, text)` for the lines of any INF-like file, such as a `.theme`.
pub fn text_lines(data: &[u8]) -> Result<Vec<(String, String)>, EngineError> {
	Ok(inf_lines(&inf_of(data, "an INF")?))
}

/// The `label:line number: text` of every line that still names a removed file or folder.
fn scan(
	lines: &[(String, String)],
	label: &str,
	patterns: &[NamePattern],
	allow: &BTreeSet<&str>,
) -> Vec<String> {
	let mut hits = Vec::new();
	let short = label.rsplit('/').next().unwrap_or(label);
	for (number, (section, text)) in lines.iter().enumerate() {
		let stripped = text.trim_start_matches(['\u{feff}', ' ', '\t']);
		if stripped.is_empty()
			|| stripped.starts_with(';')
			|| casefold(section).starts_with("strings")
		{
			continue;
		}
		if allow.contains(format!("{short}:{text}").as_str()) {
			continue;
		}
		if patterns.iter().any(|pattern| pattern.is_match(text)) {
			let shown: String = strip(text).chars().take(160).collect();
			hits.push(format!("{label}:{}: {shown}", number + 1));
		}
	}
	hits
}

/// Refuses (`trim.dangling`) when a line of the files the trim leaves behind still names a removed file: the filtered `registry.inf`, the
/// shortcut INFs and `syssetup.inf` as they will be installed, the ten `.theme` files of the disc, and `extra` (name to bytes: the
/// remix's own `remixreg.inf` and `remix.theme`). Also when a `[ShortcutFolders]` line makes a folder for a section left empty. A name the
/// remix installs itself at the same place (`kept`) is not counted.
pub fn audit(
	reader: &Reader<'_>,
	applied: &Applied,
	kit: &Kit,
	root: &Path,
	kept: &BTreeSet<(String, i64)>,
	extra: &[(String, Vec<u8>)],
) -> Result<(), EngineError> {
	let selection = &applied.selection;
	let removed: Vec<&Entry> = selection
		.entries
		.iter()
		.filter(|entry| !kept.contains(&entry.key()))
		.collect();
	let mut patterns = filter::entry_names(&removed);
	patterns.extend(
		applied
			.absent
			.iter()
			.map(|folder| NamePattern::new(&folder.replace('/', "\\"))),
	);
	let mut allow: BTreeSet<&str> = BTreeSet::new();
	for id in &selection.groups {
		if let Some(group) = selection.data.group(id) {
			allow.extend(group.allow.iter().map(String::as_str));
		}
	}
	let mut hits: Vec<String> = Vec::new();
	hits.extend(scan(
		&inf_lines(&inf_of(&applied.registry_inf, REGISTRY_INF)?),
		REGISTRY_INF,
		&patterns,
		&allow,
	));
	let not_installed: BTreeSet<String> = selection
		.entries
		.iter()
		.map(|entry| casefold(&entry.name))
		.collect();
	let mut infs: Vec<(String, InfFile)> = Vec::new();
	for name in CABINET_INFS {
		if not_installed.contains(&casefold(name)) {
			continue; // not installed at all
		}
		let inf = match applied.replaced.iter().find(|item| item.name == name) {
			Some(item) => inf_of(&item.data, name)?,
			None => {
				let row = kit.cab_tree["files"]
					.as_array()
					.into_iter()
					.flatten()
					.find(|row| row["name"].as_str() == Some(name))
					.ok_or_else(|| {
						EngineError::new(
							"trim.unknown",
							format!("{name} is not a file reactos.cab holds exactly once"),
						)
						.with_subject(name)
					})?;
				inf_of(
					&filter::read_cabinet_file(reader, &root.join(CABINET), name, row)?,
					name,
				)?
			}
		};
		hits.extend(scan(
			&inf_lines(&inf),
			&format!("inf/{name}"),
			&patterns,
			&allow,
		));
		infs.push((name.to_string(), inf));
	}
	for (name, text) in filter::empty_folder_lines(&infs) {
		hits.push(format!(
			"inf/{name}: [ShortcutFolders] {} makes a folder for a section the trim left empty",
			strip(&text)
		));
	}
	for item in kit.base["themes"].as_array().into_iter().flatten() {
		let file = item["file"].as_str().unwrap_or("");
		let path = root.join(file);
		if path.is_file() {
			let data = std::fs::read(&path).map_err(|error| {
				EngineError::new("file.missing", format!("{file} cannot be read: {error}"))
					.with_subject(file)
			})?;
			hits.extend(scan(&text_lines(&data)?, file, &patterns, &allow));
		}
	}
	for (label, data) in extra {
		hits.extend(scan(&text_lines(data)?, label, &patterns, &allow));
	}
	if hits.is_empty() {
		return Ok(());
	}
	let shown = hits.iter().take(3).cloned().collect::<Vec<_>>().join("; ");
	let mut parts = hits[0].splitn(3, ':');
	let subject = format!(
		"{}:{}",
		parts.next().unwrap_or(""),
		parts.next().unwrap_or("")
	);
	Err(EngineError::new(
		"trim.dangling",
		format!(
			"{} line(s) still name a file the trim leaves off: {shown}",
			hits.len()
		),
	)
	.with_detail(hits.iter().take(40).cloned().collect::<Vec<_>>().join("\n"))
	.with_subject(subject))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn csv_lines_read_as_python_reads_them() {
		assert_eq!(
			csv_fields("HKLM,\"Software\\A,B\",\"Name\",0x00000000,\"x\"\"y\"").unwrap(),
			["HKLM", "Software\\A,B", "Name", "0x00000000", "x\"y"]
		);
		assert_eq!(csv_fields("a, b ,  c").unwrap(), ["a", "b ", "c"]);
		assert_eq!(csv_fields("a,,b,").unwrap(), ["a", "", "b", ""]);
		assert_eq!(csv_fields("a,\"open").unwrap(), ["a", "open"]);
		assert_eq!(csv_fields("\"q\"x,y").unwrap(), ["qx", "y"]);
		assert!(csv_fields("a\rb").is_none());
	}

	#[test]
	fn numbers_read_as_python_reads_them_with_base_zero() {
		assert_eq!(int_base0("0x10001"), Some(0x10001));
		assert_eq!(int_base0(" 0X4 "), Some(4));
		assert_eq!(int_base0("16"), Some(16));
		assert_eq!(int_base0("0"), Some(0));
		assert_eq!(int_base0("00"), Some(0));
		assert_eq!(int_base0("010"), None);
		assert_eq!(int_base0("0b101"), Some(5));
		assert_eq!(int_base0("1_0"), Some(10));
		assert_eq!(int_base0("x"), None);
		assert_eq!(int_base0(""), None);
	}

	#[test]
	fn an_addreg_line_that_writes_a_value_is_read_and_the_rest_are_not() {
		let line = "HKCU,\"Control Panel\\International\\Geo\",\"Nation\",0x00000000,\"Georgia\"";
		assert_eq!(
			parse_addreg(line),
			Some((
				"default-user".into(),
				"HKCU".into(),
				"Control Panel\\International\\Geo".into(),
				"Nation".into()
			))
		);
		assert_eq!(
			parse_addreg("hklm,\"K\",\"N\",0x10001,1").unwrap().0,
			"machine"
		);
		assert_eq!(parse_addreg("; comment"), None);
		assert_eq!(parse_addreg("[AddReg]"), None);
		assert_eq!(parse_addreg("HKLM,\"K\",\"N\",0x00000004"), None);
		assert_eq!(parse_addreg("HKLM,\"K\",,0x00000010"), None);
		assert_eq!(parse_addreg("HKLM,\"K\",\"N\",0x00000008"), None);
		assert_eq!(parse_addreg("HKU,\"K\",\"N\",0"), None);
		assert_eq!(parse_addreg("HKLM,K"), None);
	}

	#[test]
	fn section_headers_follow_the_lines_under_them() {
		let inf = InfFile::new(b"x\r\n[A]\r\ny\r\n  [B] z\r\nw\r\n").unwrap();
		let lines = inf_lines(&inf);
		let sections: Vec<&str> = lines.iter().map(|(section, _)| section.as_str()).collect();
		assert_eq!(sections, ["", "A", "A", "B", "B"]);
	}
}
