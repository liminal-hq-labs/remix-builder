// The installed-disk check: the FAT32 disk compared with the remix's payload manifest.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Reads the installed disk with mtools and compares it with the payload manifest (`NAME.payload.json`, `remix-payload/1`): every
//! file the install should hold with its SHA-256, every registry value from the hive that should hold it, the first-logon log the
//! script left, and for a trimmed remix what the trim promised. Nothing here writes the disk. A port of `vm/verify.py`.

use std::collections::{BTreeSet, HashMap};

use serde_json::{Value, json};

use super::hive::{
	Hive, REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_MULTI_SZ, REG_SZ, RegistryValue,
};
use super::mtools::{FatImage, MtoolsError};
use super::serial;
use crate::core::hashing::sha256_bytes;

const CONFIG: &str = "ReactOS/system32/config";
const DEFAULT_USER: &str = "Documents and Settings/Default User/NTUSER.DAT";
const PROFILES: &str = "Documents and Settings";
const NOT_USERS: [&str; 4] = [
	"default user",
	"all users",
	"localservice",
	"networkservice",
];
const LOGS: [&str; 2] = ["remix.log", "remix.done"];
/// The folder under the Windows folder that the first-logon script writes to.
const REMIX_FOLDER: &str = "Remix";
const LINK_FOLDERS: [&str; 3] = [
	"desktop",
	"start menu",
	"application data/microsoft/internet explorer/quick launch",
];
/// Folders Setup makes empty on every install, with or without a trim.
const EMPTY_BY_DESIGN: [&str; 2] = ["startup", "administrative tools"];

/// The nonce a build of this lock on this kit carries in its `REMIX.CMD` and its `remix.log`: sixteen hex digits from the lock's
/// SHA-256 and the kit's. (The disc assembler has its own copy; the two must agree.)
pub fn nonce(lock_sha256: &str, kit_sha256: &str) -> String {
	sha256_bytes(format!("{lock_sha256}\n{kit_sha256}\n").as_bytes())[..16].to_string()
}

/// The nonce of a payload manifest.
pub fn expected_nonce(payload: &Value) -> String {
	let field = |a: &str, b: &str| payload[a][b].as_str().unwrap_or_default().to_string();
	nonce(&field("lock", "sha256"), &field("base", "kit_sha256"))
}

fn type_name(kind: u32) -> String {
	match kind {
		REG_SZ => "REG_SZ".into(),
		REG_EXPAND_SZ => "REG_EXPAND_SZ".into(),
		REG_BINARY => "REG_BINARY".into(),
		REG_DWORD => "REG_DWORD".into(),
		REG_MULTI_SZ => "REG_MULTI_SZ".into(),
		other => format!("type {other}"),
	}
}

/// A value as the payload manifest writes its `data`: a number in decimal, bytes as lower-case hex, a list one item to a line.
pub fn value_text(value: &RegistryValue) -> String {
	match value.kind {
		REG_SZ | REG_EXPAND_SZ => value.text(),
		REG_DWORD => value
			.dword()
			.map_or_else(|| hex::encode(&value.data), |number| number.to_string()),
		REG_MULTI_SZ => value.strings().join("\n"),
		_ => hex::encode(&value.data),
	}
}

/// The installed disk's hives, each read once. A hive the disk does not hold or that is not a hive is `None`.
pub struct Hives<'a> {
	fat: &'a FatImage,
	paths: HashMap<String, String>,
	loaded: HashMap<String, Option<Hive>>,
	problems: HashMap<String, String>,
}

impl<'a> Hives<'a> {
	/// The hives of a disk whose files are `listing`.
	pub fn new(fat: &'a FatImage, listing: &[String]) -> Self {
		Self {
			fat,
			paths: listing
				.iter()
				.map(|path| (path.to_lowercase(), path.clone()))
				.collect(),
			loaded: HashMap::new(),
			problems: HashMap::new(),
		}
	}

	fn load(&mut self, path: &str) -> Option<&Hive> {
		if !self.loaded.contains_key(path) {
			let hive = match self.paths.get(&path.to_lowercase()).cloned() {
				None => {
					self.problems
						.insert(path.to_string(), format!("{path} is not on the disk"));
					None
				}
				Some(actual) => {
					match self
						.fat
						.read(&actual)
						.map_err(|error| error.to_string())
						.and_then(|bytes| Hive::new(bytes).map_err(|error| error.to_string()))
					{
						Ok(hive) => Some(hive),
						Err(error) => {
							self.problems.insert(
								path.to_string(),
								format!("{path} cannot be read: {error}"),
							);
							None
						}
					}
				}
			};
			self.loaded.insert(path.to_string(), hive);
		}
		self.loaded[path].as_ref()
	}

	/// The first real user's name (not Default User, All Users and the service accounts).
	pub fn first_user(&self) -> Option<String> {
		let users: BTreeSet<String> = self
			.paths
			.values()
			.filter(|path| {
				let lowered = path.to_lowercase();
				lowered.starts_with(&format!("{}/", PROFILES.to_lowercase()))
					&& lowered.ends_with("/ntuser.dat")
					&& path.matches('/').count() == 2
			})
			.filter_map(|path| path.split('/').nth(1).map(str::to_string))
			.collect();
		users
			.into_iter()
			.find(|name| !NOT_USERS.contains(&name.to_lowercase().as_str()))
	}

	/// Whether the key `key` of hive `path` has a value `name`.
	fn has_value(&mut self, path: &str, key: &str, name: &str) -> bool {
		self.load(path)
			.and_then(|hive| hive.open_key(key).ok().flatten())
			.and_then(|opened| opened.value(name).ok().flatten())
			.is_some()
	}
}

/// Where a registry record lives on the disk, as (label, hive file, key inside it): the Default User hive and the first user's for
/// a `default-user` record, the SOFTWARE or SYSTEM hive for a `machine` one, SOFTWARE's `Classes` for `classes`.
fn target(hives: &Hives, record: &Value) -> Vec<(String, String, String)> {
	let key = record["key"].as_str().unwrap_or_default();
	match record["hive"].as_str().unwrap_or_default() {
		"default-user" => {
			// Setup writes some values into the Default User hive after the INF, so a `logon_files` operation is done, and
			// checked, in the first user's hive only: that is where the first-logon script's `reg` runs.
			let mut targets = Vec::new();
			if !record["at_logon"].as_bool().unwrap_or(false) {
				targets.push(("default-user".into(), DEFAULT_USER.into(), key.into()));
			}
			let user = hives.first_user();
			targets.push((
				"first-user".into(),
				format!(
					"{PROFILES}/{}/NTUSER.DAT",
					user.as_deref().unwrap_or("(no user)")
				),
				key.into(),
			));
			targets
		}
		"classes" => vec![(
			"classes".into(),
			format!("{CONFIG}/SOFTWARE"),
			format!("Classes\\{key}"),
		)],
		_ => {
			let (first, rest) = key.split_once('\\').unwrap_or((key, ""));
			match first.to_lowercase().as_str() {
				"software" => vec![("machine".into(), format!("{CONFIG}/SOFTWARE"), rest.into())],
				"system" => {
					let rest: Vec<&str> = rest
						.split('\\')
						.map(|part| {
							if part.eq_ignore_ascii_case("currentcontrolset") {
								"ControlSet001"
							} else {
								part
							}
						})
						.collect();
					vec![(
						"machine".into(),
						format!("{CONFIG}/SYSTEM"),
						rest.join("\\"),
					)]
				}
				_ => vec![(
					"machine".into(),
					format!("{CONFIG}/{}", first.to_uppercase()),
					rest.into(),
				)],
			}
		}
	}
}

fn compare(
	hive: Option<&Hive>,
	key: &str,
	record: &Value,
	label: &str,
	problem: Option<&String>,
) -> Option<Value> {
	let expected = json!({"hive": label, "key": record["key"], "name": record["name"], "expected": record["data"]});
	let with = |extra: Value| {
		let mut merged = expected.clone();
		if let (Some(map), Value::Object(more)) = (merged.as_object_mut(), extra) {
			map.extend(more);
		}
		merged
	};
	let name = record["name"].as_str().unwrap_or_default();
	let found = hive
		.and_then(|hive| hive.open_key(key).ok().flatten())
		.and_then(|opened| opened.value(name).ok().flatten());
	let kind = record["type"].as_str().unwrap_or_default();
	if kind == "DELETE" {
		return found
			.map(|value| with(json!({"expected": "(deleted)", "found": value_text(&value)})));
	}
	let Some(found) = found else {
		return Some(match problem {
			Some(detail) => with(json!({"found": null, "detail": detail})),
			None => with(json!({"found": null})),
		});
	};
	let found_type = type_name(found.kind);
	if found_type != kind {
		return Some(with(
			json!({"found": value_text(&found), "type": kind, "found_type": found_type}),
		));
	}
	let text = value_text(&found);
	(Some(text.as_str()) != record["data"].as_str()).then(|| with(json!({"found": text})))
}

/// Every `install.registry` record read from its hive. A value the first logon consumes (the `RunOnce` that starts `REMIX.CMD`) is
/// not checked: the guest deletes it when it runs.
pub fn check_registry(hives: &mut Hives, records: &[Value]) -> Value {
	let (mut different, mut checked) = (Vec::new(), 0);
	for record in records {
		if record["source"].as_str() == Some("first-logon") {
			continue;
		}
		checked += 1;
		for (label, path, key) in target(hives, record) {
			let hive = hives.load(&path).cloned();
			let problem = hives.problems.get(&path).cloned();
			if let Some(result) = compare(hive.as_ref(), &key, record, &label, problem.as_ref()) {
				different.push(result);
			}
		}
	}
	json!({"checked": checked, "different": different})
}

/// Every `install.files` entry exists on the disk with its SHA-256.
pub fn check_files(
	fat: &FatImage,
	listing: &[String],
	entries: &[Value],
) -> Result<Value, MtoolsError> {
	let present: HashMap<String, &String> = listing
		.iter()
		.map(|path| (path.to_lowercase(), path))
		.collect();
	let (mut missing, mut different) = (Vec::new(), Vec::new());
	for entry in entries {
		let path = entry["path"].as_str().unwrap_or_default();
		let Some(actual) = present.get(&path.to_lowercase()) else {
			missing.push(json!(path));
			continue;
		};
		let found = sha256_bytes(&fat.read(actual)?);
		if Some(found.as_str()) != entry["sha256"].as_str() {
			different.push(json!({"path": path, "expected": entry["sha256"], "found": found}));
		}
	}
	Ok(json!({"checked": entries.len(), "missing": missing, "different": different}))
}

/// `remix.log` and `remix.done` from the Windows folder's `Remix`, as text, or `None` for one that is not there.
pub fn read_logs(
	fat: &FatImage,
	listing: &[String],
) -> Result<Vec<(String, Option<String>)>, MtoolsError> {
	let present: HashMap<String, &String> = listing
		.iter()
		.map(|path| (path.to_lowercase(), path))
		.collect();
	let mut logs = Vec::new();
	for name in LOGS {
		let key = format!("reactos/{REMIX_FOLDER}/{name}").to_lowercase();
		let text = match present.get(&key) {
			Some(actual) => Some(
				fat.read(actual)?
					.iter()
					.map(|byte| {
						if byte.is_ascii() {
							char::from(*byte)
						} else {
							'\u{fffd}'
						}
					})
					.collect(),
			),
			None => None,
		};
		logs.push((name.to_string(), text));
	}
	Ok(logs)
}

fn log_text<'a>(logs: &'a [(String, Option<String>)], name: &str) -> Option<&'a str> {
	logs.iter()
		.find(|(found, _)| found == name)
		.and_then(|(_, text)| text.as_deref())
}

/// The report's `first_logon`: `done` when `remix.done` holds the nonce and the log's `done` line has it, with each action's `rc`.
pub fn first_logon(logs: &[(String, Option<String>)], nonce: &str) -> Value {
	let logged = log_text(logs, "remix.log")
		.filter(|text| !text.is_empty())
		.map(serial::parse)
		.unwrap_or_default();
	let marker = log_text(logs, "remix.done").unwrap_or_default().trim();
	json!({"done": marker == nonce && logged.done.iter().any(|seen| seen == nonce), "actions": logged.actions()})
}

fn exists(present: &BTreeSet<String>, path: &str) -> bool {
	let lowered = path.to_lowercase();
	let lowered = lowered.trim_end_matches('/');
	present.contains(lowered)
		|| present
			.iter()
			.any(|item| item.starts_with(&format!("{lowered}/")))
}

/// Whether the Windows path a link names is on the disk: `None` for one that cannot be mapped (another drive, an unexpanded `%`).
fn link_target_on_disk(present: &BTreeSet<String>, target: &str) -> Option<bool> {
	let bytes = target.as_bytes();
	if bytes.len() < 3 || &target[1..3.min(target.len())] != ":\\" || target.contains('%') {
		return None;
	}
	if !target[..1].eq_ignore_ascii_case("c") {
		return None;
	}
	Some(exists(present, &target[3..].replace('\\', "/")))
}

/// The path a shortcut points at (`C:\ReactOS\system32\sol.exe`): the LinkInfo block's local base path when there is one, else the
/// relative path in the string data; `None` when the link holds no path or is not a link. Minimal on purpose.
pub fn link_target(data: &[u8]) -> Option<String> {
	const HEADER: usize = 0x4C;
	let word = |at: usize| -> Option<u32> {
		data.get(at..at + 4)
			.map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
	};
	let short = |at: usize| -> Option<usize> {
		data.get(at..at + 2)
			.map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
	};
	let cstring = |at: usize| -> String {
		let rest = data.get(at..).unwrap_or_default();
		let end = rest
			.iter()
			.position(|byte| *byte == 0)
			.unwrap_or(rest.len());
		rest[..end].iter().map(|byte| char::from(*byte)).collect()
	};
	if data.len() < HEADER || word(0)? as usize != HEADER {
		return None;
	}
	let flags = word(0x14)?;
	let mut position = HEADER;
	if flags & 1 != 0 {
		position += 2 + short(position)?;
	}
	if flags & 2 != 0 {
		let size = word(position)? as usize;
		let info_flags = word(position + 8)?;
		let base_offset = word(position + 16)? as usize;
		let suffix_offset = word(position + 24)? as usize;
		if info_flags & 1 != 0 && base_offset != 0 && base_offset < size {
			let base = cstring(position + base_offset);
			let suffix = if suffix_offset != 0 && suffix_offset < size {
				cstring(position + suffix_offset)
			} else {
				String::new()
			};
			return Some(base + &suffix);
		}
		position += size;
	}
	let wide = flags & 0x80 != 0;
	let mut strings = Vec::new();
	for bit in [4u32, 8] {
		if flags & bit != 0 {
			let count = short(position)?;
			position += 2;
			let width = if wide { 2 } else { 1 };
			let raw = data.get(position..position + count * width)?;
			position += count * width;
			strings.push(if wide {
				super::hive::utf16(raw)
			} else {
				raw.iter().map(|byte| char::from(*byte)).collect()
			});
		} else {
			strings.push(String::new());
		}
	}
	Some(strings.remove(1)).filter(|path| !path.is_empty())
}

/// What the trim promised, against the installed disk: no removed file, nothing under a folder the install should not have made, no
/// removed registry value, no shortcut whose target is missing and no empty Start menu folder. Every list in the result should be
/// empty.
pub fn check_trim(
	fat: &FatImage,
	listing: &[String],
	hives: &mut Hives,
	trim: &Value,
) -> Result<Value, MtoolsError> {
	let present: BTreeSet<String> = listing.iter().map(|path| path.to_lowercase()).collect();
	let strings = |key: &str| -> Vec<&Value> {
		trim[key]
			.as_array()
			.map(|a| a.iter().collect())
			.unwrap_or_default()
	};
	let files: Vec<&str> = strings("removed")
		.into_iter()
		.filter_map(|entry| entry["path"].as_str())
		.filter(|path| present.contains(&path.to_lowercase()))
		.collect();
	let folders: Vec<&str> = strings("absent")
		.into_iter()
		.filter_map(Value::as_str)
		.filter(|path| {
			present
				.iter()
				.any(|item| item.starts_with(&format!("{}/", path.to_lowercase())))
		})
		.collect();
	let mut values = Vec::new();
	for record in strings("registry_removed") {
		for (label, path, key) in target(hives, record) {
			let name = record["name"].as_str().unwrap_or_default();
			if hives.has_value(&path, &key, name) {
				values.push(json!({"hive": label, "key": record["key"], "name": record["name"]}));
			}
		}
	}
	let (mut links, mut dangling) = (0, Vec::new());
	for path in listing {
		let parts: Vec<&str> = path.split('/').collect();
		if parts.len() < 3
			|| !parts[0].eq_ignore_ascii_case(PROFILES)
			|| !path.to_lowercase().ends_with(".lnk")
		{
			continue;
		}
		let inside = parts[2..].join("/").to_lowercase();
		if !LINK_FOLDERS.iter().any(|folder| inside.starts_with(folder)) {
			continue;
		}
		links += 1;
		if let Some(found) = link_target(&fat.read(path)?)
			&& link_target_on_disk(&present, &found) == Some(false)
		{
			dangling.push(json!({"link": path, "target": found}));
		}
	}
	let mut empty = Vec::new();
	for folder in fat.list_dirs()? {
		let parts: Vec<&str> = folder.split('/').collect();
		let lowered = folder.to_lowercase();
		if parts.len() < 4
			|| !parts[0].eq_ignore_ascii_case(PROFILES)
			|| !parts[2].eq_ignore_ascii_case("start menu")
		{
			continue;
		}
		let last = parts[parts.len() - 1].to_lowercase();
		if EMPTY_BY_DESIGN.contains(&last.as_str())
			|| present
				.iter()
				.any(|item| item.starts_with(&format!("{lowered}/")))
		{
			continue;
		}
		empty.push(json!(folder));
	}
	Ok(json!({
		"removed_present": files,
		"absent_present": folders,
		"registry_present": values,
		"dangling_links": dangling,
		"empty_folders": empty,
		"links_checked": links,
	}))
}

/// The first thing the trim promised that the installed disk does not keep, in words; `None` when it kept all of it.
pub fn trim_problem(trim: Option<&Value>) -> Option<String> {
	let trim = trim.filter(|trim| trim.is_object())?;
	let list = |key: &str| trim[key].as_array().cloned().unwrap_or_default();
	let first_str = |items: &[Value]| items[0].as_str().unwrap_or_default().to_string();
	let removed = list("removed_present");
	if !removed.is_empty() {
		return Some(format!(
			"{} file(s) the trim leaves off were installed, the first is {}",
			removed.len(),
			first_str(&removed)
		));
	}
	let absent = list("absent_present");
	if !absent.is_empty() {
		return Some(format!(
			"the install made {}, which the trim leaves off",
			first_str(&absent)
		));
	}
	let registry = list("registry_present");
	if !registry.is_empty() {
		return Some(format!(
			"{} registry value(s) the trim leaves off were written, the first is {} {}",
			registry.len(),
			registry[0]["key"].as_str().unwrap_or_default(),
			registry[0]["name"].as_str().unwrap_or_default()
		));
	}
	let dangling = list("dangling_links");
	if !dangling.is_empty() {
		return Some(format!(
			"{} shortcut(s) point at a missing file, the first is {} to {}",
			dangling.len(),
			dangling[0]["link"].as_str().unwrap_or_default(),
			dangling[0]["target"].as_str().unwrap_or_default()
		));
	}
	let empty = list("empty_folders");
	if !empty.is_empty() {
		return Some(format!(
			"{} Start menu folder(s) are empty, the first is {}",
			empty.len(),
			first_str(&empty)
		));
	}
	None
}

/// What the check found on the installed disk.
#[derive(Debug, Clone)]
pub struct Checks {
	/// The report's `files`.
	pub files: Value,
	/// The report's `registry`.
	pub registry: Value,
	/// The report's `first_logon`.
	pub first_logon: Value,
	/// The text of `remix.log` and `remix.done` (`None`: not on the disk).
	pub logs: Vec<(String, Option<String>)>,
	/// The profiles found.
	pub users: Vec<String>,
	/// The report's `trim`, when the payload has `install.trim`.
	pub trim: Option<Value>,
}

/// Checks the installed disk against the payload manifest. An error is a disk that is not a readable FAT32 volume.
pub fn check_disk(fat: &FatImage, payload: &Value) -> Result<Checks, MtoolsError> {
	let listing = fat.list_files()?;
	let mut hives = Hives::new(fat, &listing);
	let logs = read_logs(fat, &listing)?;
	let install = &payload["install"];
	let items = |key: &str| install[key].as_array().cloned().unwrap_or_default();
	let files = check_files(fat, &listing, &items("files"))?;
	let registry = check_registry(&mut hives, &items("registry"));
	let first = first_logon(&logs, &expected_nonce(payload));
	let trim = match install
		.get("trim")
		.filter(|trim| !trim.is_null() && trim.as_object().is_none_or(|o| !o.is_empty()))
	{
		Some(trim) => Some(check_trim(fat, &listing, &mut hives, trim)?),
		None => None,
	};
	Ok(Checks {
		files,
		registry,
		first_logon: first,
		logs,
		users: hives.first_user().into_iter().collect(),
		trim,
	})
}
