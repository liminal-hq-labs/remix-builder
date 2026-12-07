// `remix.lock.json`: what a remix was made from, pinned by hash, so a later build can tell what drifted. Written through `safepaths`
// into a remix folder that holds `.remix/owned`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The lock, as `lockfile.py` writes and checks it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::recipe::{self, Kit, Resolved, trim};
use crate::VERSION;
use crate::core::canonical;
use crate::core::errors::EngineError;
use crate::core::hashing::sha256_file;
use crate::core::safepaths::{Kind, Policy, StagedOutput, validate_output};
use crate::core::work::resolve;
use crate::disc::inf::{casefold, py_path};

/// The lock's file name.
pub const NAME: &str = "remix.lock.json";
/// The lock's schema version.
pub const SCHEMA_VERSION: i64 = 1;

fn missing(path: &Path, error: &std::io::Error) -> EngineError {
	EngineError::new(
		"file.missing",
		format!("{} cannot be read: {error}", py_path(path)),
	)
	.with_subject(py_path(path))
}

fn hash(path: &Path) -> Result<String, EngineError> {
	sha256_file(path).map_err(|error| missing(path, &error))
}

fn file(folder: &Path, source: &str) -> Result<Value, EngineError> {
	let path = folder.join(source);
	let size = std::fs::metadata(&path)
		.map_err(|error| missing(&path, &error))?
		.len();
	Ok(json!({"sha256": hash(&path)?, "size": size}))
}

fn iso_size(resolved: &Resolved) -> Value {
	if let Some(size) = resolved
		.kit
		.as_ref()
		.and_then(|kit| kit.iso.get("size"))
		.filter(|size| !size.is_null())
	{
		return size.clone();
	}
	let path = resolved.text("base.iso_path");
	if !path.is_empty() {
		let disc = if Path::new(&path).is_absolute() {
			PathBuf::from(&path)
		} else {
			resolved.folder.join(&path)
		};
		if disc.is_file() {
			return std::fs::metadata(&disc).map_or(Value::Null, |meta| json!(meta.len()));
		}
	}
	Value::Null
}

fn source(resolved: &Resolved, id: &str) -> Value {
	let entry = resolved
		.kit
		.as_ref()
		.and_then(|kit| kit.sources.as_ref())
		.and_then(|sources| sources.get(id));
	let get = |key: &str| {
		entry
			.and_then(|entry| entry.get(key))
			.cloned()
			.unwrap_or(Value::Null)
	};
	json!({"id": id, "url": get("url"), "sha256": get("sha256"), "size": get("size")})
}

/// The lock's `trim` block: the data file's hash, the groups and the files left off with their hashes. `None` for a remix that trims
/// nothing, so its lock is the one it had before trimming existed.
fn trim_block(resolved: &Resolved) -> Result<Option<Value>, EngineError> {
	let inputs = trim::Inputs::of(&|key| resolved.value(key));
	let selection = trim::select(&inputs, resolved.kit.as_ref())?;
	if !selection.any() {
		return Ok(None);
	}
	let rows: std::collections::BTreeMap<(String, i64), Value> = resolved
		.kit
		.as_ref()
		.and_then(|kit| kit.cab_tree.as_ref())
		.and_then(|tree| tree.get("files"))
		.and_then(Value::as_array)
		.into_iter()
		.flatten()
		.filter_map(|row| {
			Some((
				(
					casefold(row.get("name")?.as_str()?),
					row.get("dir_id")?.as_i64()?,
				),
				row.get("sha256").cloned().unwrap_or(Value::Null),
			))
		})
		.collect();
	Ok(Some(json!({
		"data_sha256": selection.data.sha256,
		"groups": selection.groups,
		"removed": selection.entries.iter().map(|entry| json!({
			"name": entry.name,
			"dir_id": entry.dir_id,
			"sha256": rows.get(&entry.key()).cloned().unwrap_or(Value::Null),
		})).collect::<Vec<_>>(),
	})))
}

/// The lock for a resolved recipe, in INTERFACES.md's shape. Hashes every file the recipe names.
pub fn document(resolved: &Resolved) -> Result<Value, EngineError> {
	let folder = resolved.folder.as_path();
	let kit = resolved.kit.as_ref();
	let trim = trim_block(resolved)?;
	let mut lock = body(resolved, folder, kit)?;
	if let Some(trim) = trim {
		lock["trim"] = trim;
	}
	Ok(lock)
}

fn strings(value: Value) -> Vec<String> {
	value
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(|item| item.as_str().map(str::to_string))
		.collect()
}

fn body(resolved: &Resolved, folder: &Path, kit: Option<&Kit>) -> Result<Value, EngineError> {
	let mut files = Vec::new();
	for row in resolved.tables("files") {
		let source = row["source"].as_str().unwrap_or("");
		let mut entry = Map::new();
		entry.insert("source".into(), json!(source));
		if let Value::Object(found) = file(folder, source)? {
			entry.extend(found);
		}
		files.push(Value::Object(entry));
	}
	let mut wallpapers = Vec::new();
	for row in resolved.tables("wallpapers.extra") {
		let source = row["source"].as_str().unwrap_or("");
		let original = match row["original"].as_str().filter(|text| !text.is_empty()) {
			Some(original) => json!(hash(&folder.join(original))?),
			None => Value::Null,
		};
		wallpapers.push(json!({
			"source": source,
			"original": row["original"],
			"sha256": hash(&folder.join(source))?,
			"original_sha256": original,
		}));
	}
	let mut reg_files = Vec::new();
	for source in strings(resolved.value("registry.files"))
		.into_iter()
		.chain(strings(resolved.value("registry.logon_files")))
	{
		reg_files.push(json!({"source": source, "sha256": hash(&folder.join(&source))?}));
	}
	let mut components = Vec::new();
	for row in resolved.tables("components") {
		let mut licences = Vec::new();
		for source in strings(row["licence_files"].clone()) {
			licences.push(json!({"source": source, "sha256": hash(&folder.join(&source))?}));
		}
		components.push(json!({"id": row["id"], "licence_files": licences}));
	}
	let mut included = strings(resolved.value("sources.include"));
	included.sort();
	Ok(json!({
		"schema": SCHEMA_VERSION,
		"engine": {"name": "remix-engine", "version": VERSION},
		"base": {
			"kind": resolved.value("base.kind"),
			"iso_sha256": resolved.value("base.iso_sha256"),
			"iso_size": iso_size(resolved),
			"kit_sha256": kit.map_or_else(|| resolved.value("base.kit_sha256"), |kit| json!(kit.sha256)),
			"fork_commit": kit.map_or(Value::Null, |kit| json!(kit.fork_commit)),
		},
		"remix": {"sha256": resolved.sha256()},
		"keys": resolved.scalar_keys(),
		"files": files,
		"wallpapers": wallpapers,
		"reg_files": reg_files,
		"shortcuts": resolved.tables("shortcuts"),
		"components": components,
		"sources": included.iter().map(|id| source(resolved, id)).collect::<Vec<_>>(),
	}))
}

/// Resolves the remix in `folder` (refusing a bad recipe) and returns its lock document.
pub fn build(folder: &Path, kit: Option<&Kit>) -> Result<Value, EngineError> {
	document(&recipe::load(folder, kit, true)?)
}

fn require_owned(folder: &Path) -> Result<(), EngineError> {
	if folder.join(".remix").join("owned").exists() {
		return Ok(());
	}
	Err(EngineError::new(
		"folder.unsafe",
		format!(
			"{} is not a remix folder this tool owns (it has no .remix/owned), so the lock is not written there",
			py_path(folder)
		),
	))
}

/// Writes `remix.lock.json` in `folder`, replacing the old one in one rename. Returns the lock's path.
pub fn write(
	folder: &Path,
	kit: Option<&Kit>,
	work: &Path,
	policy: &Policy,
) -> Result<PathBuf, EngineError> {
	let folder = resolve(folder);
	require_owned(&folder)?;
	let lock = build(&folder, kit)?;
	let target = validate_output(policy, &folder.join(NAME), &[], work, Kind::File, true)?;
	let mut staged = StagedOutput::begin(&target, Kind::File)?;
	canonical::write(staged.path(), &lock, false)
		.map_err(|error| missing(staged.path(), &error))?;
	staged.promote()?;
	Ok(target)
}

/// The label a list item goes by: its `source` or `id`, when it is text.
fn label(item: &Value) -> Option<String> {
	let object = item.as_object()?;
	["source", "id"]
		.iter()
		.find_map(|name| object.get(*name).and_then(Value::as_str))
		.map(str::to_string)
}

/// `json.dumps(value)`: ASCII only, `, ` and `: ` between items, keys as they come.
pub fn json_dumps(value: &Value) -> String {
	match value {
		Value::String(text) => {
			let mut out = String::new();
			canonical::write_string(&mut out, text, true);
			out
		}
		Value::Array(items) => format!(
			"[{}]",
			items.iter().map(json_dumps).collect::<Vec<_>>().join(", ")
		),
		Value::Object(map) => format!(
			"{{{}}}",
			map.iter()
				.map(|(key, item)| format!(
					"{}: {}",
					json_dumps(&Value::String(key.clone())),
					json_dumps(item)
				))
				.collect::<Vec<_>>()
				.join(", ")
		),
		other => other.to_string(),
	}
}

/// What a list item is keyed by in `_first_drift`: its label or, failing that, its place.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Key {
	Name(String),
	Index(usize),
}

impl std::fmt::Display for Key {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::Name(name) => f.write_str(name),
			Self::Index(index) => write!(f, "{index}"),
		}
	}
}

fn keyed(items: &[Value]) -> Vec<(Key, &Value)> {
	let mut out: Vec<(Key, &Value)> = Vec::new();
	for (index, item) in items.iter().enumerate() {
		let key = label(item)
			.filter(|name| !name.is_empty())
			.map_or(Key::Index(index), Key::Name);
		match out.iter_mut().find(|(other, _)| *other == key) {
			Some(slot) => slot.1 = item,
			None => out.push((key, item)),
		}
	}
	out
}

/// The first place `now` differs from `locked`, in words, or `None` when they are the same.
pub fn first_drift(locked: &Value, now: &Value, path: &str) -> Option<String> {
	if let (Value::Object(old), Value::Object(new)) = (locked, now) {
		let names: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
		for name in names {
			let where_ = if path.is_empty() {
				name.clone()
			} else {
				format!("{path}.{name}")
			};
			let (Some(before), Some(after)) = (old.get(name), new.get(name)) else {
				return Some(if new.contains_key(name) {
					format!("{where_} is in the remix but not in the lock")
				} else {
					format!("{where_} is in the lock but no longer in the remix")
				});
			};
			if let Some(found) = first_drift(before, after, &where_) {
				return Some(found);
			}
		}
		return None;
	}
	if let (Value::Array(old), Value::Array(new)) = (locked, now) {
		let old = keyed(old);
		let new = keyed(new);
		for (name, _) in &new {
			if !old.iter().any(|(other, _)| other == name) {
				return Some(format!(
					"{path}[{name}] is in the remix but not in the lock"
				));
			}
		}
		for (name, _) in &old {
			if !new.iter().any(|(other, _)| other == name) {
				return Some(format!(
					"{path}[{name}] is in the lock but no longer in the remix"
				));
			}
		}
		for (name, before) in &old {
			let after = new
				.iter()
				.find(|(other, _)| other == name)
				.map(|(_, item)| *item)?;
			if let Some(found) = first_drift(before, after, &format!("{path}[{name}]")) {
				return Some(found);
			}
		}
		return None;
	}
	if locked != now {
		return Some(format!(
			"{path}: the lock has {}, the remix now has {}",
			json_dumps(locked),
			json_dumps(now)
		));
	}
	None
}

/// An error (`lock.drift`) naming the first difference between `remix.lock.json` and the remix as it is now.
pub fn check(folder: &Path, kit: Option<&Kit>) -> Result<(), EngineError> {
	let path = folder.join(NAME);
	let subject = py_path(&path);
	if !path.is_file() {
		return Err(EngineError::new(
			"file.missing",
			format!(
				"there is no {NAME} in {}; run `remix-engine lock` first",
				py_path(folder)
			),
		)
		.with_subject(subject));
	}
	let text = std::fs::read(&path)
		.ok()
		.and_then(|bytes| String::from_utf8(bytes).ok());
	let parsed: Result<Value, String> = match text {
		Some(text) => serde_json::from_str(&text).map_err(|error| error.to_string()),
		None => Err("the file is not UTF-8".to_string()),
	};
	let locked = parsed.map_err(|error| {
		EngineError::new(
			"lock.drift",
			format!("{NAME} is not readable JSON: {error}"),
		)
		.with_subject(subject.clone())
	})?;
	if let Some(drift) = first_drift(&locked, &build(folder, kit)?, "") {
		return Err(EngineError::new(
			"lock.drift",
			format!("the remix has drifted from {NAME}: {drift}"),
		)
		.with_subject(subject));
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;
	use crate::recipe::recipe::load_kit;
	use crate::recipe::recipe::testing::{fixtures, make_kit, make_remix};

	fn copy_tree(from: &Path, to: &Path) {
		std::fs::create_dir_all(to).unwrap();
		for entry in std::fs::read_dir(from).unwrap() {
			let entry = entry.unwrap();
			let target = to.join(entry.file_name());
			if entry.file_type().unwrap().is_dir() {
				copy_tree(&entry.path(), &target);
			} else {
				std::fs::copy(entry.path(), target).unwrap();
			}
		}
	}

	struct Fixture {
		root: tempfile::TempDir,
		sunset: PathBuf,
		kit: Kit,
	}

	fn fixture() -> Fixture {
		let root = tempfile::tempdir().unwrap();
		let sunset = root.path().join("sunset");
		copy_tree(&fixtures().join("remixes/sunset"), &sunset);
		// `.remix/owned` is a dotfile the fixture carries.
		assert!(sunset.join(".remix/owned").exists());
		let kit = load_kit(&fixtures().join("kit-min")).unwrap();
		Fixture { root, sunset, kit }
	}

	impl Fixture {
		fn work(&self) -> PathBuf {
			self.root.path().join("work")
		}

		fn write(&self) -> PathBuf {
			write(
				&self.sunset,
				Some(&self.kit),
				&self.work(),
				&Policy::process(),
			)
			.unwrap()
		}

		fn lock(&self) -> Value {
			serde_json::from_slice(&std::fs::read(self.sunset.join(NAME)).unwrap()).unwrap()
		}

		fn append(&self, name: &str, text: &[u8]) {
			use std::io::Write as _;
			let mut handle = std::fs::OpenOptions::new()
				.append(true)
				.open(self.sunset.join(name))
				.unwrap();
			handle.write_all(text).unwrap();
		}

		fn edit_recipe(&self, from: &str, to: &str) {
			let path = self.sunset.join("remix.toml");
			let text = std::fs::read_to_string(&path).unwrap();
			assert!(text.contains(from), "{from}");
			std::fs::write(path, text.replace(from, to)).unwrap();
		}
	}

	#[test]
	fn the_lock_has_the_shape_of_interfaces_md() {
		let f = fixture();
		let path = f.write();
		let text = std::fs::read_to_string(&path).unwrap();
		let document: Value = serde_json::from_str(&text).unwrap();
		assert_eq!(path, resolve(&f.sunset).join(NAME));
		assert!(text.ends_with("}\n"));
		let mut keys: Vec<&String> = document.as_object().unwrap().keys().collect();
		keys.sort();
		assert_eq!(
			keys,
			[
				"base",
				"components",
				"engine",
				"files",
				"keys",
				"reg_files",
				"remix",
				"schema",
				"shortcuts",
				"sources",
				"wallpapers"
			]
		);
		assert_eq!(
			document["base"],
			json!({
				"kind": "afterglow-fork",
				"iso_sha256": "832958e5f0b917b63de18b9d5f959289258383d7228111bced09c40b7080bdde",
				"iso_size": 432_013_312,
				"kit_sha256": f.kit.sha256,
				"fork_commit": "65534646eb6cc9f537c4d5b64d4a4278086bc17d",
			})
		);
		assert_eq!(document["keys"]["appearance.scheme"], "ember");
		assert!(document["keys"].get("install.computer_name").is_none());
		assert!(document["keys"].get("remix.title").is_none());
		assert_eq!(document["remix"]["sha256"].as_str().unwrap().len(), 64);
		assert_eq!(document["files"][0]["source"], "files/Quill/QUILL32.EXE");
		assert_eq!(document["files"][0]["size"], 22);
		assert_eq!(document["wallpapers"][0]["original"], "wallpapers/lake.jpg");
		assert_eq!(
			document["wallpapers"][0]["original_sha256"]
				.as_str()
				.unwrap()
				.len(),
			64
		);
		assert_eq!(document["reg_files"][0]["source"], "reg/quill-errors.reg");
		assert_eq!(document["components"][0]["id"], "quill");
		assert_eq!(
			document["components"][0]["licence_files"][0]["source"],
			"licences/quill/LICENSE-MIT"
		);
	}

	#[test]
	fn the_same_folder_locks_to_the_same_bytes_twice() {
		let f = fixture();
		let first = std::fs::read(f.write()).unwrap();
		let second = std::fs::read(f.write()).unwrap();
		assert_eq!(first, second);
		let copy = f.root.path().join("copy");
		copy_tree(&f.sunset, &copy);
		std::fs::remove_file(copy.join(NAME)).unwrap();
		let again = write(&copy, Some(&f.kit), &f.work(), &Policy::process()).unwrap();
		assert_eq!(std::fs::read(again).unwrap(), first);
		let mut names: Vec<String> = std::fs::read_dir(&f.sunset)
			.unwrap()
			.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
			.collect();
		names.sort();
		assert_eq!(
			names,
			[
				".remix",
				"files",
				"licences",
				"reg",
				"remix.lock.json",
				"remix.toml",
				"wallpapers"
			]
		);
	}

	#[test]
	fn touching_one_file_changes_exactly_its_entry() {
		for name in [
			"files/Quill/QUILL32.EXE",
			"reg/quill-errors.reg",
			"wallpapers/lake.jpg",
			"licences/quill/LICENSE-MIT",
		] {
			let f = fixture();
			f.write();
			let before = f.lock();
			f.append(name, b"changed\n");
			f.write();
			let after = f.lock();
			let changed: Vec<&String> = before
				.as_object()
				.unwrap()
				.keys()
				.filter(|key| before[key.as_str()] != after[key.as_str()])
				.collect();
			assert_eq!(changed.len(), 1, "{name}: {changed:?}");
			assert!(
				["files", "reg_files", "wallpapers", "components"].contains(&changed[0].as_str())
			);
			let old: BTreeSet<String> = before[changed[0].as_str()]
				.as_array()
				.unwrap()
				.iter()
				.map(Value::to_string)
				.collect();
			let new: BTreeSet<String> = after[changed[0].as_str()]
				.as_array()
				.unwrap()
				.iter()
				.map(Value::to_string)
				.collect();
			assert_eq!(
				(old.difference(&new).count(), new.difference(&old).count()),
				(1, 1)
			);
			assert!(new.difference(&old).next().unwrap().contains(name));
		}
	}

	#[test]
	fn touching_the_recipe_changes_the_remix_sum_and_the_keys() {
		let f = fixture();
		f.write();
		let before = f.lock();
		f.edit_recipe("scheme = \"ember\"", "scheme = \"aurora\"");
		f.write();
		let after = f.lock();
		let changed: BTreeSet<&str> = before
			.as_object()
			.unwrap()
			.keys()
			.map(String::as_str)
			.filter(|key| before[*key] != after[*key])
			.collect();
		assert_eq!(changed, BTreeSet::from(["remix", "keys"]));
		assert_eq!(after["keys"]["appearance.scheme"], "aurora");
	}

	#[test]
	fn check_passes_then_names_the_drift() {
		let f = fixture();
		f.write();
		check(&f.sunset, Some(&f.kit)).unwrap();
		f.append("files/Quill/QUILL32.EXE", b"x");
		let drift = check(&f.sunset, Some(&f.kit)).unwrap_err();
		assert_eq!(drift.code, "lock.drift");
		assert!(
			drift
				.message
				.contains("files[files/Quill/QUILL32.EXE].sha256")
		);
		f.write();
		let path = f.sunset.join("remix.toml");
		let text = std::fs::read_to_string(&path).unwrap();
		std::fs::write(
			&path,
			text.replace("fit =", "# fit =")
				.replace("\"fit\"", "\"tile\""),
		)
		.unwrap();
		let moved = check(&f.sunset, Some(&f.kit)).unwrap_err();
		assert!(
			moved.message.contains("keys.wallpapers.fit"),
			"{}",
			moved.message
		);
	}

	#[test]
	fn check_names_a_missing_lock_a_bad_lock_and_a_new_kit() {
		let f = fixture();
		assert_eq!(
			check(&f.sunset, Some(&f.kit)).unwrap_err().code,
			"file.missing"
		);
		std::fs::write(f.sunset.join(NAME), "{").unwrap();
		assert_eq!(
			check(&f.sunset, Some(&f.kit)).unwrap_err().code,
			"lock.drift"
		);
		f.write();
		let other = make_kit(&f.root.path().join("other"), None, Some("deadbeef"));
		let moved = check(&f.sunset, Some(&load_kit(&other).unwrap())).unwrap_err();
		assert!(
			moved.message.contains("base.fork_commit"),
			"{}",
			moved.message
		);
	}

	#[test]
	fn check_names_a_file_added_or_removed() {
		let f = fixture();
		f.write();
		std::fs::write(f.sunset.join("files/extra.txt"), "more").unwrap();
		f.append(
			"remix.toml",
			b"\n[[files]]\nsource = \"files/extra.txt\"\ndestination = \"C:\\\\extra.txt\"\n",
		);
		let added = check(&f.sunset, Some(&f.kit)).unwrap_err();
		assert!(
			added
				.message
				.contains("files[files/extra.txt] is in the remix but not in the lock"),
			"{}",
			added.message
		);
	}

	#[test]
	fn a_refused_recipe_is_not_locked() {
		let f = fixture();
		f.edit_recipe("icon_size = 24", "icon_size = 99");
		let refused = write(&f.sunset, Some(&f.kit), &f.work(), &Policy::process()).unwrap_err();
		assert_eq!(refused.subject.as_deref(), Some("desktop.icon_size"));
		assert!(!f.sunset.join(NAME).exists());
	}

	#[test]
	fn the_lock_is_written_only_in_an_owned_remix_folder() {
		let f = fixture();
		std::fs::remove_file(f.sunset.join(".remix/owned")).unwrap();
		let refused = write(&f.sunset, Some(&f.kit), &f.work(), &Policy::process()).unwrap_err();
		assert_eq!(refused.code, "folder.unsafe");
		assert!(!f.sunset.join(NAME).exists());
	}

	#[test]
	fn the_lock_is_refused_inside_the_work_folder() {
		let f = fixture();
		let work = f.root.path().join("workspace");
		let remix = make_remix(
			&work.join("remix"),
			&[],
			&[],
			&[("disc.iso", b"x".to_vec())],
		);
		let refused = write(&remix, Some(&f.kit), &work, &Policy::process()).unwrap_err();
		assert_eq!(refused.code, "folder.unsafe");
	}

	#[test]
	fn the_lock_replaces_an_old_lock_and_leaves_no_litter() {
		let f = fixture();
		std::fs::write(f.sunset.join(NAME), "old").unwrap();
		f.write();
		assert_eq!(f.lock()["schema"], 1);
		let litter: Vec<String> = std::fs::read_dir(&f.sunset)
			.unwrap()
			.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
			.filter(|name| name.starts_with(".remix.lock"))
			.collect();
		assert!(litter.is_empty(), "{litter:?}");
	}

	#[test]
	fn without_a_kit_the_lock_pins_what_the_recipe_says() {
		let root = tempfile::tempdir().unwrap();
		let remix = make_remix(
			&root.path().join("plain"),
			&[("base.kit_sha256", json!("b".repeat(64)))],
			&[],
			&[],
		);
		let document = build(&remix, None).unwrap();
		assert_eq!(document["base"]["kit_sha256"], "b".repeat(64));
		assert!(document["base"]["fork_commit"].is_null());
		assert!(document["base"]["iso_size"].is_null());
	}

	#[test]
	fn sources_are_pinned_from_the_kit() {
		let root = tempfile::tempdir().unwrap();
		let kit_dir = make_kit(&root.path().join("kit"), None, Some("65534646eb6c"));
		let entry = json!({"id": "reactos", "url": "https://example.invalid/r.tar", "sha256": "c".repeat(64), "size": 7});
		std::fs::write(
			kit_dir.join("sources.json"),
			json!({"schema": 1, "sources": [entry]}).to_string(),
		)
		.unwrap();
		let remix = make_remix(
			&root.path().join("plain"),
			&[("sources.include", json!(["reactos"]))],
			&[],
			&[],
		);
		let document = build(&remix, Some(&load_kit(&kit_dir).unwrap())).unwrap();
		assert_eq!(document["sources"], json!([entry]));
	}

	#[test]
	fn a_remix_of_fifty_files_locks_and_explains_quickly() {
		let root = tempfile::tempdir().unwrap();
		let kit = load_kit(&fixtures().join("kit-min")).unwrap();
		let files: Vec<(String, Vec<u8>)> = (0..50u8)
			.map(|index| (format!("files/f{index:02}.bin"), vec![index; 50_000]))
			.collect();
		let rows: Vec<Value> = files
			.iter()
			.map(
				|(name, _)| json!({"source": name, "destination": format!("C:\\ReactOS\\{}", &name[6..])}),
			)
			.collect();
		let borrowed: Vec<(&str, Vec<u8>)> = files
			.iter()
			.map(|(name, data)| (name.as_str(), data.clone()))
			.collect();
		let remix = make_remix(&root.path().join("big"), &[], &[("files", rows)], &borrowed);
		let started = std::time::Instant::now();
		write(
			&remix,
			Some(&kit),
			&root.path().join("work"),
			&Policy::process(),
		)
		.unwrap();
		check(&remix, Some(&kit)).unwrap();
		crate::recipe::recipe::load(&remix, Some(&kit), true)
			.unwrap()
			.changed();
		assert!(started.elapsed().as_secs_f64() < 2.0);
	}

	#[test]
	fn the_first_drift_reads_like_the_python_engines() {
		let locked = json!({"a": [{"source": "x", "n": 1}, {"id": "y"}], "b": 1, "c": "é"});
		assert_eq!(first_drift(&locked, &locked, ""), None);
		let now = json!({"a": [{"source": "x", "n": 2}, {"id": "y"}], "b": 1, "c": "é"});
		assert_eq!(
			first_drift(&locked, &now, "").unwrap(),
			"a[x].n: the lock has 1, the remix now has 2"
		);
		let gone = json!({"a": [{"id": "y"}], "b": 1, "c": "é"});
		assert_eq!(
			first_drift(&locked, &gone, "").unwrap(),
			"a[x] is in the lock but no longer in the remix"
		);
		let added = json!({"a": [], "b": 1, "c": "e", "d": null});
		assert_eq!(
			first_drift(&locked, &added, "").unwrap(),
			"a[x] is in the lock but no longer in the remix"
		);
		assert_eq!(
			first_drift(&json!({"c": "é"}), &json!({"c": "e"}), "").unwrap(),
			"c: the lock has \"\\u00e9\", the remix now has \"e\""
		);
		assert_eq!(
			first_drift(&json!({"c": 1}), &json!({"c": 1, "d": 2}), "").unwrap(),
			"d is in the remix but not in the lock"
		);
		assert_eq!(
			first_drift(&json!([1, 2]), &json!([1, 3]), "p").unwrap(),
			"p[1]: the lock has 2, the remix now has 3"
		);
	}
}
