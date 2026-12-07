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
