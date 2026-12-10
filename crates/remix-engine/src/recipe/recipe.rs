// The remix recipe: load `remix.toml`, validate every key against the schema, resolve defaults (the kit's where it has them), and say
// what the recipe changes. `remix.toml` is the only recipe; there is no chain beyond the kit's defaults.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The recipe, as `recipe.py` resolves it: the same refusals with the same codes, subjects and sentences, in the same order.
//!
//! `remix.toml` is read as TOML 1.0, as Python's `tomllib` reads it. The `toml` crate also accepts TOML 1.1 syntax, so [`dialect_check`]
//! refuses that syntax before the crate sees it.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use regex_lite::Regex;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::schema::{self, Schema, Spec, Table};
use crate::core::canonical;
use crate::core::errors::EngineError;
use crate::core::hashing;
use crate::core::work::resolve;
use crate::disc::inf::{py_path, py_repr};

/// The recipe's file name.
pub const FILE: &str = "remix.toml";
/// The files a kit folder or tar holds that the engine reads.
pub const KIT_FILES: [&str; 5] = [
	"kit.json",
	"base.json",
	"sources.json",
	"cab-tree.json",
	"SHA256SUMS",
];
/// The need that is not a kit feature: the kit's own fork commit.
pub const FORK_COMMIT: &str = "fork-commit";

/// A key the engine will not apply, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
	/// The key, or `table[index].field`.
	pub key: String,
	/// The error code.
	pub code: &'static str,
	/// The reason.
	pub message: String,
}

impl Refusal {
	/// `{"key", "code", "message"}`.
	pub fn as_dict(&self) -> Value {
		json!({"key": self.key, "code": self.code, "message": self.message})
	}

	/// `key: message`.
	pub fn line(&self) -> String {
		format!("{}: {}", self.key, self.message)
	}
}

/// One thing the recipe changes: the key, its value, what it does in words and where on the disc or install it lands.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
	/// The key.
	pub key: String,
	/// Its value.
	pub value: Value,
	/// What it does, in words.
	pub words: String,
	/// Where it lands.
	pub where_: String,
}

impl Change {
	/// `{"key", "value", "words", "where"}`.
	pub fn as_dict(&self) -> Value {
		json!({"key": self.key, "value": self.value, "words": self.words, "where": self.where_})
	}
}

/// The parts of a base kit the recipe needs: identity, features, defaults (`base.json`) and the sources catalogue. `sha256` is the
/// tar's SHA-256, or for an unpacked folder the SHA-256 of its `SHA256SUMS`, else of each file's name and SHA-256.
#[derive(Debug, Clone)]
pub struct Kit {
	/// The kind of disc the kit is for.
	pub kind: String,
	/// What the kit offers, plus `fork-commit` when it has one.
	pub features: BTreeSet<String>,
	/// The disc's own facts (`iso` of `kit.json`).
	pub iso: Value,
	/// The fork commit the kit was built from.
	pub fork_commit: Option<String>,
	/// `base.json`.
	pub base: Value,
	/// The kit's identity.
	pub sha256: String,
	/// The sources catalogue by id, or `None` when the kit has no `sources.json`.
	pub sources: Option<BTreeMap<String, Value>>,
	/// `cab-tree.json`.
	pub cab_tree: Option<Value>,
}

fn kit_files(path: &Path) -> Result<BTreeMap<String, Vec<u8>>, EngineError> {
	let mut found = BTreeMap::new();
	if path.is_dir() {
		for name in KIT_FILES {
			let file = path.join(name);
			if file.is_file()
				&& let Ok(bytes) = std::fs::read(&file)
			{
				found.insert(name.to_string(), bytes);
			}
		}
		return Ok(found);
	}
	let bad = || {
		EngineError::new(
			"file.missing",
			format!("the kit {} is not a folder or a tar file", py_path(path)),
		)
		.with_subject(py_path(path))
	};
	if !path.is_file() {
		return Err(bad());
	}
	let file = std::fs::File::open(path).map_err(|_| bad())?;
	let mut archive = tar::Archive::new(file);
	let entries = archive.entries().map_err(|_| bad())?;
	let mut seen_any = false;
	for entry in entries {
		let mut entry = entry.map_err(|_| bad())?;
		seen_any = true;
		let name = entry
			.path()
			.map_err(|_| bad())?
			.to_string_lossy()
			.into_owned();
		let name = name.strip_prefix("./").unwrap_or(&name).to_string();
		if KIT_FILES.contains(&name.as_str()) && entry.header().entry_type().is_file() {
			let mut bytes = Vec::new();
			entry.read_to_end(&mut bytes).map_err(|_| bad())?;
			found.insert(name, bytes);
		}
	}
	if !seen_any {
		return Err(bad());
	}
	Ok(found)
}

/// Reads the kit's `kit.json`, `base.json` and (when present) `sources.json` and `cab-tree.json` from a folder or a `KIT.tar`.
pub fn load_kit(path: &Path) -> Result<Kit, EngineError> {
	let files = kit_files(path)?;
	let subject = py_path(path);
	for needed in ["kit.json", "base.json"] {
		if !files.contains_key(needed) {
			return Err(EngineError::new(
				"kit.mismatch",
				format!("the kit {subject} has no {needed}"),
			)
			.with_subject(subject));
		}
	}
	let parse = |name: &str| -> Result<Option<Value>, EngineError> {
		match files.get(name) {
			None => Ok(None),
			Some(bytes) => serde_json::from_slice(bytes).map(Some).map_err(|error| {
				EngineError::new(
					"kit.mismatch",
					format!("the kit {subject} holds a file that is not JSON: {error}"),
				)
				.with_subject(subject.clone())
			}),
		}
	};
	let info = parse("kit.json")?.unwrap_or(Value::Null);
	let base = parse("base.json")?.unwrap_or(Value::Null);
	let sources = parse("sources.json")?;
	let cab_tree = parse("cab-tree.json")?;
	let sha256 = if path.is_dir() {
		let mut digest = Sha256::new();
		match files.get("SHA256SUMS") {
			Some(sums) => digest.update(sums),
			None => {
				for (name, bytes) in &files {
					digest.update(format!("{name}\0{}\n", hashing::sha256_bytes(bytes)).as_bytes());
				}
			}
		}
		hex::encode(digest.finalize())
	} else {
		hashing::sha256_file(path).map_err(|error| {
			EngineError::new(
				"file.missing",
				format!("the kit {subject} cannot be read: {error}"),
			)
			.with_subject(subject.clone())
		})?
	};
	let commit = info
		.get("fork")
		.and_then(|fork| fork.get("commit"))
		.and_then(Value::as_str)
		.filter(|commit| !commit.is_empty())
		.map(str::to_string);
	let mut features: BTreeSet<String> = info
		.get("features")
		.and_then(Value::as_array)
		.into_iter()
		.flatten()
		.filter_map(|item| item.as_str().map(str::to_string))
		.collect();
	if commit.is_some() {
		features.insert(FORK_COMMIT.to_string());
	}
	let catalogue = match &sources {
		None => None,
		Some(document) => {
			let list = document
				.get("sources")
				.and_then(Value::as_array)
				.ok_or_else(|| {
					EngineError::new(
						"kit.mismatch",
						format!("the kit {subject} holds a sources.json with no `sources` list"),
					)
					.with_subject(subject.clone())
				})?;
			Some(
				list.iter()
					.filter_map(|entry| {
						entry
							.get("id")
							.and_then(Value::as_str)
							.map(|id| (id.to_string(), entry.clone()))
					})
					.collect(),
			)
		}
	};
	Ok(Kit {
		kind: info
			.get("kind")
			.and_then(Value::as_str)
			.unwrap_or("")
			.to_string(),
		features,
		iso: info.get("iso").cloned().unwrap_or_else(|| json!({})),
		fork_commit: commit,
		base,
		sha256,
		sources: catalogue,
		cab_tree,
	})
}

/// A value the schema refuses: `reason` finishes the sentence "key ...", `code` says which kind of refusal.
struct Bad {
	reason: String,
	code: &'static str,
}

fn bad(reason: impl Into<String>) -> Bad {
	Bad {
		reason: reason.into(),
		code: "key.invalid",
	}
}

/// Python's name for the type of a TOML value, for the messages that say "not list".
fn type_name(value: &toml::Value) -> &'static str {
	match value {
		toml::Value::String(_) => "str",
		toml::Value::Integer(_) => "int",
		toml::Value::Float(_) => "float",
		toml::Value::Boolean(_) => "bool",
		toml::Value::Datetime(date) => match (date.date.is_some(), date.time.is_some()) {
			(true, true) => "datetime",
			(true, false) => "date",
			_ => "time",
		},
		toml::Value::Array(_) => "list",
		toml::Value::Table(_) => "dict",
	}
}

/// Python's `repr` of a TOML value.
fn toml_repr(value: &toml::Value) -> String {
	match value {
		toml::Value::String(text) => py_repr(text),
		toml::Value::Integer(number) => number.to_string(),
		toml::Value::Float(number) => canonical::python_float(*number),
		toml::Value::Boolean(true) => "True".into(),
		toml::Value::Boolean(false) => "False".into(),
		toml::Value::Datetime(date) => datetime_repr(date),
		toml::Value::Array(items) => format!(
			"[{}]",
			items.iter().map(toml_repr).collect::<Vec<_>>().join(", ")
		),
		toml::Value::Table(table) => format!(
			"{{{}}}",
			table
				.iter()
				.map(|(key, item)| format!("{}: {}", py_repr(key), toml_repr(item)))
				.collect::<Vec<_>>()
				.join(", ")
		),
	}
}

fn datetime_repr(date: &toml::value::Datetime) -> String {
	let day = date
		.date
		.map(|d| format!("{}, {}, {}", d.year, d.month, d.day));
	let time = date.time.map(|t| {
		let micro = t.nanosecond / 1000;
		let mut parts = format!("{}, {}", t.hour, t.minute);
		if t.second != 0 || micro != 0 {
			parts.push_str(&format!(", {}", t.second));
		}
		if micro != 0 {
			parts.push_str(&format!(", {micro}"));
		}
		parts
	});
	let zone = date.offset.map(|offset| match offset {
		toml::value::Offset::Z | toml::value::Offset::Custom { minutes: 0 } => {
			", tzinfo=datetime.timezone.utc".to_string()
		}
		toml::value::Offset::Custom { minutes } => format!(
			", tzinfo=datetime.timezone(datetime.timedelta({}))",
			timedelta_args(i64::from(minutes) * 60)
		),
	});
	match (day, time) {
		(Some(day), Some(time)) => format!(
			"datetime.datetime({day}, {time}{})",
			zone.unwrap_or_default()
		),
		(Some(day), None) => format!("datetime.date({day})"),
		(None, Some(time)) => format!("datetime.time({time})"),
		(None, None) => String::new(),
	}
}

fn timedelta_args(seconds: i64) -> String {
	let days = seconds.div_euclid(86400);
	let rest = seconds.rem_euclid(86400);
	match (days, rest) {
		(0, rest) => format!("seconds={rest}"),
		(days, 0) => format!("days={days}"),
		(days, rest) => format!("days={days}, seconds={rest}"),
	}
}

/// The part of a spec `check` reads.
struct Check<'a> {
	key: &'a str,
	kind: &'a str,
	choices: &'a [String],
	min: Option<i64>,
	max: Option<i64>,
	of: Option<&'a str>,
	under: Option<&'a str>,
	pattern: Option<&'a str>,
	unavailable: &'a [(&'static str, &'static str)],
}

impl<'a> Check<'a> {
	fn of(spec: &'a Spec) -> Self {
		Self {
			key: &spec.key,
			kind: spec.kind,
			choices: &spec.choices,
			min: spec.min,
			max: spec.max,
			of: spec.of,
			under: spec.under,
			pattern: spec.pattern,
			unavailable: &spec.unavailable,
		}
	}

	/// The check of one element of a list: its kind, without a default or a minimum.
	fn element(&self) -> Self {
		Self {
			kind: self.of.unwrap_or("string"),
			of: None,
			min: None,
			..Self {
				key: self.key,
				kind: self.kind,
				choices: self.choices,
				min: self.min,
				max: self.max,
				of: self.of,
				under: self.under,
				pattern: self.pattern,
				unavailable: self.unavailable,
			}
		}
	}
}

/// Python's `PurePosixPath(value).parts` for a relative path.
fn posix_parts(value: &str) -> Vec<&str> {
	value
		.split('/')
		.filter(|part| !part.is_empty() && *part != ".")
		.collect()
}

fn check_path(check: &Check<'_>, value: &toml::Value, folder: &Path) -> Result<Value, Bad> {
	let value = match value {
		toml::Value::String(text) if !text.is_empty() => text,
		_ => return Err(bad("must be a path, written as text")),
	};
	let target: PathBuf = if let Some(under) = check.under {
		let parts = posix_parts(value);
		if value.contains('\\')
			|| value.starts_with('/')
			|| parts.contains(&"..")
			|| parts.len() < 2
			|| parts[0] != under
		{
			return Err(bad(format!(
				"must be a path under {under}/ in the remix folder, written with / (for example {under}/name)"
			)));
		}
		let target = folder.join(value);
		if !resolve(&target).starts_with(resolve(folder)) {
			return Err(bad(format!("{value} leads outside the remix folder")));
		}
		target
	} else if Path::new(value).is_absolute() {
		PathBuf::from(value)
	} else {
		folder.join(value)
	};
	if check.key.starts_with("registry.") && !value.to_lowercase().ends_with(".reg") {
		return Err(bad(format!("must name a .reg file, not {value}")));
	}
	if !target.is_file() {
		return Err(Bad {
			reason: format!("names {value}, which is not a file"),
			code: "file.missing",
		});
	}
	Ok(Value::String(value.clone()))
}

fn full_match(pattern: &str, text: &str) -> bool {
	Regex::new(&format!(r"\A(?:{pattern})\z")).is_ok_and(|regex| regex.is_match(text))
}

/// The value, checked against `check`; says why not when it does not fit.
fn check_value(check: &Check<'_>, value: &toml::Value, folder: &Path) -> Result<Value, Bad> {
	match check.kind {
		"list" => {
			let toml::Value::Array(items) = value else {
				return Err(bad(format!("must be a list, not {}", type_name(value))));
			};
			let element = check.element();
			let mut checked = Vec::new();
			for item in items {
				checked.push(check_value(&element, item, folder)?);
			}
			let mut seen = BTreeSet::new();
			for item in &checked {
				if !seen.insert(item.to_string()) {
					return Err(bad("names the same item twice"));
				}
			}
			Ok(Value::Array(checked))
		}
		"bool" => match value {
			toml::Value::Boolean(flag) => Ok(Value::Bool(*flag)),
			_ => Err(bad("must be true or false")),
		},
		"int" => {
			let toml::Value::Integer(number) = value else {
				return Err(bad("must be a whole number"));
			};
			if check.min.is_some_and(|min| *number < min)
				|| check.max.is_some_and(|max| *number > max)
			{
				let show = |limit: Option<i64>| limit.map_or("None".to_string(), |n| n.to_string());
				return Err(bad(format!(
					"must be from {} to {}, not {number}",
					show(check.min),
					show(check.max)
				)));
			}
			Ok(json!(number))
		}
		"enum" => {
			if let toml::Value::String(text) = value
				&& let Some((_, why)) = check.unavailable.iter().find(|(name, _)| name == text)
			{
				return Err(Bad {
					reason: format!("\"{text}\" is not available: {why}"),
					code: "key.unsupported",
				});
			}
			match value {
				toml::Value::String(text) if check.choices.contains(text) => {
					Ok(Value::String(text.clone()))
				}
				_ => Err(bad(format!(
					"must be one of {}, not {}",
					check.choices.join(", "),
					toml_repr(value)
				))),
			}
		}
		"sha256" => match value {
			toml::Value::String(text)
				if text.len() == 64
					&& text
						.bytes()
						.all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) =>
			{
				Ok(Value::String(text.clone()))
			}
			_ => Err(bad("must be 64 lowercase hexadecimal digits")),
		},
		"path" => check_path(check, value, folder),
		_ => {
			let toml::Value::String(text) = value else {
				return Err(bad("must be text"));
			};
			let length = text.chars().count();
			if let Some(max) = check.max
				&& length as i64 > max
			{
				return Err(bad(format!(
					"must be at most {max} characters, not {length}"
				)));
			}
			if text.chars().any(|c| (c as u32) < 32) {
				return Err(bad("must not hold control characters"));
			}
			if let Some(pattern) = check.pattern
				&& !text.is_empty()
				&& !full_match(pattern, text)
			{
				return Err(bad(format!(
					"\"{text}\" holds characters it may not (the pattern is {pattern})"
				)));
			}
			if ["boot.media_title", "boot.setup_name", "boot.live_name"].contains(&check.key) {
				check_boot_name(text)?;
			}
			Ok(Value::String(text.clone()))
		}
	}
}

/// RMX-9's rule, read against the base's own names ("ReactOS (Afterglow) Boot Media" is one): it starts "ReactOS (", has the closing
/// bracket, holds printable ASCII and nothing that breaks a quoted `freeldr.ini` value.
fn check_boot_name(value: &str) -> Result<(), Bad> {
	let ok = value.starts_with("ReactOS (")
		&& value[9..].contains(')')
		&& value.bytes().all(|b| (0x20..0x7f).contains(&b))
		&& !value.contains('"');
	if ok {
		Ok(())
	} else {
		Err(bad(
			"must start \"ReactOS (\", close that bracket, hold printable ASCII and no double quote (RMX-9)",
		))
	}
}

fn check_bmp(path: &Path) -> Result<(), Bad> {
	let name = path
		.file_name()
		.map(|name| name.to_string_lossy().into_owned())
		.unwrap_or_default();
	let mut header = Vec::new();
	if let Ok(file) = std::fs::File::open(path) {
		let _ = file.take(34).read_to_end(&mut header);
	}
	if header.len() < 34 || &header[..2] != b"BM" {
		return Err(bad(format!("{name} is not a BMP file")));
	}
	let bits = u16::from_le_bytes([header[28], header[29]]);
	let compression = u32::from_le_bytes([header[30], header[31], header[32], header[33]]);
	if bits != 24 || compression != 0 {
		return Err(bad(format!(
			"{name} must be an uncompressed 24-bit BMP (the front end converts other pictures)"
		)));
	}
	Ok(())
}

fn check_destination(value: &str) -> Result<(), Bad> {
	let chars: Vec<char> = value.chars().collect();
	let shape = chars.len() > 3
		&& matches!(chars[0], 'c' | 'C')
		&& chars[1] == ':'
		&& chars[2] == '\\'
		&& chars[3..]
			.iter()
			.all(|c| !"<>:\"|?*".contains(*c) && (*c as u32) >= 0x20);
	if !shape {
		return Err(bad(
			"must be a Windows path under C:\\, such as C:\\Quill\\QUILL32.EXE",
		));
	}
	let rest: String = chars[3..].iter().collect();
	if rest
		.split('\\')
		.any(|part| matches!(part, "" | "." | "..") || part != part.trim_end_matches([' ', '.']))
	{
		return Err(bad(
			"must not hold empty, dot or dot-dot parts, or parts that end in a space or a dot",
		));
	}
	Ok(())
}

/// Every dotted name below `prefix`: a table's keys one level at a time, so a refusal names the key a person wrote.
fn leaves(prefix: &str, value: &toml::Value, out: &mut Vec<String>) {
	match value {
		toml::Value::Table(table) if !table.is_empty() => {
			for (name, inner) in table {
				leaves(&format!("{prefix}.{name}"), inner, out);
			}
		}
		_ => out.push(prefix.to_string()),
	}
}

/// A validated recipe: every scalar key's value (defaults filled in), each array table's rows, the keys that were refused and the needs
/// that could not be checked for want of a kit.
#[derive(Debug, Clone)]
pub struct Resolved {
	/// The remix folder.
	pub folder: PathBuf,
	/// The kit, when one was given.
	pub kit: Option<Kit>,
	/// Every scalar key's value.
	pub values: BTreeMap<String, Value>,
	/// Every scalar key's default (the kit's where it has one).
	pub defaults: BTreeMap<String, Value>,
	/// The scalar keys the recipe set.
	pub present: BTreeSet<String>,
	/// The rows of every array table.
	pub rows: BTreeMap<String, Vec<Value>>,
	/// The keys that were refused, sorted by key and code.
	pub refused: Vec<Refusal>,
	/// The needs that could not be checked, as `{"key", "needs"}`.
	pub unchecked_needs: Vec<Value>,
}

impl Resolved {
	/// The resolved value of a scalar key.
	pub fn value(&self, key: &str) -> Value {
		self.values.get(key).cloned().unwrap_or(Value::Null)
	}

	/// The resolved text of a scalar key, or "" when it is not text.
	pub fn text(&self, key: &str) -> String {
		self.values
			.get(key)
			.and_then(Value::as_str)
			.unwrap_or("")
			.to_string()
	}

	/// The rows of an array table, each with its defaults filled in.
	pub fn tables(&self, name: &str) -> Vec<Value> {
		self.rows.get(name).cloned().unwrap_or_default()
	}

	/// Whether a scalar key is at its default.
	pub fn is_default(&self, key: &str) -> bool {
		self.values.get(key) == self.defaults.get(key)
	}

	/// Everything not at its default that the recipe says in words, in schema order.
	pub fn changed(&self) -> Vec<Change> {
		let schema = schema::schema();
		let mut changes = Vec::new();
		for spec in &schema.scalars {
			if spec.key.starts_with("trim.") {
				if !self.is_default(&spec.key) {
					changes.push(Change {
						key: spec.key.clone(),
						value: self.value(&spec.key),
						words: self.trim_words(&spec.key),
						where_: spec.where_.to_string(),
					});
				}
			} else if let Some(words) = spec.words
				&& !self.is_default(&spec.key)
			{
				changes.push(Change {
					key: spec.key.clone(),
					value: self.value(&spec.key),
					words: words(&self.value(&spec.key)),
					where_: spec.where_.to_string(),
				});
			}
		}
		for table in &schema.tables {
			let rows = self.tables(table.key);
			if !rows.is_empty() {
				let where_ = if table.key == "files" {
					schema::files_where(&rows)
				} else {
					table.where_
				};
				changes.push(Change {
					key: table.key.to_string(),
					value: Value::Array(rows.clone()),
					words: (table.words)(&rows),
					where_: where_.to_string(),
				});
			}
		}
		changes
	}

	/// The sentence for a `[trim]` key: the first one set carries the whole effect, the others say what they add.
	fn trim_words(&self, key: &str) -> String {
		let first = ["trim.profile", "trim.remove", "trim.keep", "trim.files"]
			.into_iter()
			.find(|name| !self.is_default(name))
			.unwrap_or("trim.profile");
		if key == first {
			return trim::words(
				&trim::Inputs::of(&|name| self.value(name)),
				self.kit.as_ref(),
			);
		}
		let value = self.value(key);
		let list = || {
			value
				.as_array()
				.map(|items| items.iter().map(schema::py_str).collect::<Vec<_>>())
				.unwrap_or_default()
		};
		match key {
			"trim.remove" if !list().is_empty() => format!("Also leaves off {}", list().join(", ")),
			"trim.keep" if !list().is_empty() => format!(
				"Keeps {}, which the profile would leave off",
				list().join(", ")
			),
			"trim.files" if !list().is_empty() => format!(
				"Leaves off {} installed file{} by path; a removal outside the named groups is not tested, so boot it",
				list().len(),
				if list().len() != 1 { "s" } else { "" }
			),
			"trim.profile" => format!("Uses the {} profile", schema::py_str(&value)),
			_ => String::new(),
		}
	}

	/// The resolved recipe as nested tables, as `remix.toml` writes it.
	pub fn document(&self, with_base: bool) -> Value {
		let mut document = Map::new();
		let rows = self
			.rows
			.iter()
			.map(|(key, rows)| (key.clone(), Value::Array(rows.clone())));
		let values = self
			.values
			.iter()
			.map(|(key, value)| (key.clone(), value.clone()));
		let merged: BTreeMap<String, Value> = values.chain(rows).collect();
		for (key, value) in merged {
			if key.starts_with("base.") && !with_base {
				continue;
			}
			if key.starts_with("trim.") && self.is_default(&key) {
				continue; // a remix that does not trim keeps the recipe hash, and so the nonce and the lock, it had before the keys existed
			}
			let mut parts: Vec<&str> = key.split('.').collect();
			let leaf = parts.pop().unwrap_or("");
			let mut node = &mut document;
			for part in parts {
				node = node
					.entry(part.to_string())
					.or_insert_with(|| Value::Object(Map::new()))
					.as_object_mut()
					.expect("a table");
			}
			node.insert(leaf.to_string(), value);
		}
		Value::Object(document)
	}

	/// The SHA-256 of the canonical JSON of the resolved recipe minus `[base]` (`remix.sha256` in the lock).
	pub fn sha256(&self) -> String {
		hex::encode(Sha256::digest(canonical::dumps_bytes(
			&self.document(false),
			false,
		)))
	}

	/// Every published scalar key whose value differs from its default, as the lock's `keys` holds them.
	pub fn scalar_keys(&self) -> Value {
		let mut keys = Map::new();
		for spec in &schema::schema().scalars {
			if spec.lock == "keys" && !spec.test_only && !self.is_default(&spec.key) {
				keys.insert(spec.key.clone(), self.value(&spec.key));
			}
		}
		Value::Object(keys)
	}
}

fn defaults_for(schema: &Schema, kit: Option<&Kit>) -> BTreeMap<String, Value> {
	let mut defaults: BTreeMap<String, Value> = schema
		.scalars
		.iter()
		.map(|spec| (spec.key.clone(), spec.default.clone()))
		.collect();
	if let Some(kit) = kit {
		let boot = kit.base.get("boot").cloned().unwrap_or_else(|| json!({}));
		let entries = boot.get("entries").cloned().unwrap_or_else(|| json!({}));
		let get = |value: &Value, key: &str| value.get(key).cloned().unwrap_or(Value::Null);
		defaults.insert("boot.media_title".into(), get(&boot, "title"));
		defaults.insert("boot.setup_name".into(), get(&entries, "Setup"));
		defaults.insert("boot.live_name".into(), get(&entries, "LiveImg"));
		let volume = kit
			.iso
			.get("volume")
			.cloned()
			.unwrap_or_else(|| defaults["iso.volume"].clone());
		defaults.insert("iso.volume".into(), volume);
	}
	defaults
}

struct Collector<'a> {
	schema: &'static Schema,
	folder: &'a Path,
	kit: Option<&'a Kit>,
	refused: Vec<Refusal>,
	unchecked: Vec<Value>,
	present: BTreeSet<String>,
	defaults: BTreeMap<String, Value>,
	values: BTreeMap<String, Value>,
	rows: BTreeMap<String, Vec<Value>>,
}

impl<'a> Collector<'a> {
	fn new(folder: &'a Path, kit: Option<&'a Kit>) -> Self {
		let schema = schema::schema();
		let defaults = defaults_for(schema, kit);
		Self {
			schema,
			folder,
			kit,
			refused: Vec::new(),
			unchecked: Vec::new(),
			present: BTreeSet::new(),
			values: defaults.clone(),
			defaults,
			rows: schema
				.tables
				.iter()
				.map(|table| (table.key.to_string(), Vec::new()))
				.collect(),
		}
	}

	fn refuse(&mut self, key: &str, code: &'static str, message: impl Into<String>) {
		self.refused.push(Refusal {
			key: key.to_string(),
			code,
			message: message.into(),
		});
	}

	fn walk(&mut self, data: &toml::Table) {
		for (section, body) in data {
			if let Some(table) = self.schema.table(section) {
				self.table(table, body);
			} else if let toml::Value::Table(body) = body {
				for (name, value) in body {
					let dotted = format!("{section}.{name}");
					if let Some(table) = self.schema.table(&dotted) {
						self.table(table, value);
					} else if let Some(spec) = self.schema.scalar(&dotted) {
						self.scalar(spec, value);
					} else {
						self.unknown(&dotted, value);
					}
				}
			} else {
				self.unknown(section, body);
			}
		}
	}

	fn unknown(&mut self, dotted: &str, value: &toml::Value) {
		let mut found = Vec::new();
		leaves(dotted, value, &mut found);
		for leaf in found {
			if let Some(reason) = schema::rl_reason(&leaf) {
				self.refuse(&leaf, "key.unsupported", reason);
			} else if self
				.schema
				.is_section(dotted.split('.').next().unwrap_or(""))
			{
				self.refuse(&leaf, "key.invalid", "is not a recipe key");
			} else {
				self.refuse(
					&leaf,
					"key.invalid",
					"is not a recipe key, and its table is not one of the recipe's",
				);
			}
		}
	}

	fn scalar(&mut self, spec: &Spec, value: &toml::Value) {
		match check_value(&Check::of(spec), value, self.folder) {
			Ok(checked) => {
				self.values.insert(spec.key.clone(), checked);
				self.present.insert(spec.key.clone());
			}
			Err(refusal) => self.refuse(&spec.key, refusal.code, refusal.reason),
		}
	}

	fn table(&mut self, table: &Table, rows: &toml::Value) {
		let list = match rows {
			toml::Value::Array(items) if items.iter().all(toml::Value::is_table) => items,
			_ => {
				self.refuse(
					table.key,
					"key.invalid",
					format!("must be written as an array of tables, [[{}]]", table.key),
				);
				return;
			}
		};
		let mut checked = Vec::new();
		for (index, row) in list.iter().enumerate() {
			if let Some(resolved) = self.row(table, index, row.as_table().expect("a table")) {
				checked.push(resolved);
			}
		}
		self.unique(table, &checked);
		self.rows.insert(table.key.to_string(), checked);
	}

	fn row(&mut self, table: &Table, index: usize, row: &toml::Table) -> Option<Value> {
		let mut ok = true;
		let mut out = Map::new();
		for (name, value) in row {
			let label = format!("{}[{index}].{name}", table.key);
			let Some(spec) = table.fields.iter().find(|spec| spec.key == *name) else {
				let fields: Vec<&str> = table.fields.iter().map(|spec| spec.key.as_str()).collect();
				self.refuse(
					&label,
					"key.invalid",
					format!(
						"is not a field of [[{}]] (the fields are {})",
						table.key,
						fields.join(", ")
					),
				);
				ok = false;
				continue;
			};
			let checked = match check_value(&Check::of(spec), value, self.folder) {
				Ok(checked) => checked,
				Err(refusal) => {
					self.refuse(&label, refusal.code, refusal.reason);
					ok = false;
					continue;
				}
			};
			// The value is kept even when a row rule then refuses it, as `row()` in `recipe.py` assigns before it checks.
			let rule = self.row_rules(table, name, &checked);
			out.insert(name.clone(), checked);
			if let Err(refusal) = rule {
				self.refuse(&label, refusal.code, refusal.reason);
				ok = false;
			}
		}
		for spec in &table.fields {
			if !out.contains_key(&spec.key) {
				if spec.required {
					self.refuse(
						&format!("{}[{index}].{}", table.key, spec.key),
						"key.invalid",
						"is required",
					);
					ok = false;
				} else {
					out.insert(spec.key.clone(), spec.default.clone());
				}
			}
		}
		if ok {
			self.row_defaults(table, &mut out, index);
		}
		ok.then_some(Value::Object(out))
	}

	fn row_rules(&self, table: &Table, name: &str, value: &Value) -> Result<(), Bad> {
		let text = value.as_str().unwrap_or("");
		if table.key == "files" && name == "destination" {
			check_destination(text)?;
		}
		if table.key == "wallpapers.extra" && name == "source" {
			check_bmp(&self.folder.join(text))?;
		}
		Ok(())
	}

	fn row_defaults(&mut self, table: &Table, row: &mut Map<String, Value>, index: usize) {
		if table.key == "wallpapers.extra" && row["name"].is_null() {
			let source = row["source"].as_str().unwrap_or("");
			let name = source.rsplit('/').next().unwrap_or("");
			let stem = match name.rfind('.') {
				Some(dot) if dot > 0 && dot < name.len() - 1 => &name[..dot],
				_ => name,
			};
			row.insert("name".into(), json!(stem));
		}
		if table.key == "components" && row["name"].is_null() {
			let id = row["id"].clone();
			row.insert("name".into(), id);
		}
		if table.key == "shortcuts"
			&& row["folder"]
				.as_str()
				.is_some_and(|folder| !folder.is_empty())
			&& row["place"] != "programs"
		{
			self.refuse(
				&format!("shortcuts[{index}].folder"),
				"key.invalid",
				"only applies when place is \"programs\"",
			);
		}
	}

	fn unique(&mut self, table: &Table, rows: &[Value]) {
		let identity: &[&str] = match table.key {
			"wallpapers.extra" => &["name"],
			"components" => &["id"],
			"startup" => &["name"],
			"files" => &["destination"],
			"shortcuts" => &["place", "folder", "name"],
			_ => &[],
		};
		let mut seen: BTreeSet<Vec<String>> = BTreeSet::new();
		for (index, row) in rows.iter().enumerate() {
			let marker: Vec<String> = identity
				.iter()
				.map(|name| schema::py_str(&row[*name]).to_lowercase())
				.collect();
			if !identity.is_empty() && seen.contains(&marker) {
				self.refuse(
					&format!("{}[{index}]", table.key),
					"key.invalid",
					format!(
						"repeats an earlier row ({} must be different)",
						identity.join(", ")
					),
				);
			}
			seen.insert(marker);
		}
	}

	fn finish(&mut self) {
		for spec in &self.schema.scalars {
			if spec.required
				&& !self.present.contains(&spec.key)
				&& !self.refused.iter().any(|item| item.key == spec.key)
			{
				let more = if spec.key == "recipe.extends" {
					format!(" and must be \"{}\"", spec.choices[0])
				} else {
					String::new()
				};
				self.refused.push(Refusal {
					key: spec.key.clone(),
					code: "key.invalid",
					message: format!("is required{more}"),
				});
			}
		}
		self.when_and_published();
		self.needs();
		self.against_kit();
		self.rules();
	}

	fn when_and_published(&mut self) {
		let present: Vec<String> = self.present.iter().cloned().collect();
		for key in present {
			let spec = self.schema.scalar(&key).expect("a known key");
			if let Some((other, wanted)) = spec.when
				&& self.values[other] != json!(wanted)
			{
				self.refuse(
					&key,
					"key.unsupported",
					format!("is only available with {other} = \"{wanted}\""),
				);
			}
			if spec.test_only && self.values["remix.distribution"] != json!("private") {
				let distribution = self.values["remix.distribution"].clone();
				self.refuse(
					&key,
					"key.unsupported",
					format!(
						"is for the test install CD only, so a \"{}\" remix cannot set it",
						schema::py_str(&distribution)
					),
				);
			}
		}
	}

	fn needs(&mut self) {
		let mut wanted: Vec<(String, Vec<&'static str>)> = Vec::new();
		for spec in &self.schema.scalars {
			let value = &self.values[&spec.key];
			if *value != self.defaults[&spec.key] {
				let by_value = value.as_str().unwrap_or("");
				let mut needs: Vec<&'static str> = Vec::new();
				let extra = spec
					.needs_by_value
					.iter()
					.find(|(name, _)| *name == by_value)
					.map(|(_, needs)| needs.clone())
					.unwrap_or_default();
				for need in spec.needs.iter().copied().chain(extra) {
					if !needs.contains(&need) {
						needs.push(need);
					}
				}
				if !needs.is_empty() {
					wanted.push((spec.key.clone(), needs));
				}
			}
		}
		for table in &self.schema.tables {
			if !table.needs.is_empty() && !self.rows[table.key].is_empty() {
				wanted.push((table.key.to_string(), table.needs.clone()));
			}
		}
		for (key, needs) in wanted {
			let Some(kit) = self.kit else {
				self.unchecked.push(json!({"key": key, "needs": needs}));
				continue;
			};
			for need in needs {
				if !kit.features.contains(need) {
					let message = if need == FORK_COMMIT {
						"needs a kit built with a fork commit (a kit without one builds only private remixes)".to_string()
					} else {
						format!("needs the kit feature `{need}`, which this kit does not have")
					};
					self.refuse(&key, "key.unsupported", message);
				}
			}
		}
	}

	fn against_kit(&mut self) {
		let Some(kit) = self.kit else {
			return;
		};
		let wanted = |key: &str| {
			self.values[key]
				.as_str()
				.filter(|text| !text.is_empty())
				.map(str::to_string)
		};
		let mut found: Vec<(&str, &'static str, String)> = Vec::new();
		if let Some(kind) = wanted("base.kind")
			&& kind != kit.kind
		{
			let shown = if kit.kind.is_empty() {
				"no known kind"
			} else {
				&kit.kind
			};
			found.push((
				"base.kind",
				"base.kind",
				format!("is {kind} but the kit is for {shown}"),
			));
		}
		if let (Some(wanted_iso), Some(iso)) = (
			wanted("base.iso_sha256"),
			kit.iso
				.get("sha256")
				.and_then(Value::as_str)
				.filter(|s| !s.is_empty()),
		) && wanted_iso != iso
		{
			found.push((
				"base.iso_sha256",
				"base.mismatch",
				format!("is {wanted_iso} but the kit is for the disc {iso}"),
			));
		}
		if let Some(pinned) = wanted("base.kit_sha256")
			&& pinned != kit.sha256
		{
			found.push((
				"base.kit_sha256",
				"kit.mismatch",
				format!("is {pinned} but the kit given has {}", kit.sha256),
			));
		}
		for (key, code, message) in found {
			self.refuse(key, code, message);
		}
	}

	fn rules(&mut self) {
		let chosen = self.values["wallpapers.default"]
			.as_str()
			.map(str::to_string);
		if let (Some(chosen), Some(kit)) = (chosen, self.kit) {
			let mut names: BTreeSet<String> = self.rows["wallpapers.extra"]
				.iter()
				.filter_map(|row| row["name"].as_str().map(str::to_lowercase))
				.collect();
			names.extend(
				kit.base
					.get("wallpapers")
					.and_then(Value::as_array)
					.into_iter()
					.flatten()
					.filter_map(|entry| {
						entry
							.get("name")
							.and_then(Value::as_str)
							.map(str::to_lowercase)
					}),
			);
			if !names.contains(&chosen.to_lowercase()) {
				self.refuse(
					"wallpapers.default",
					"key.invalid",
					format!("\"{chosen}\" is neither one of the base wallpapers nor an extra"),
				);
			}
		}
		if let Some(sources) = self.kit.and_then(|kit| kit.sources.as_ref()) {
			let included: Vec<String> = self.values["sources.include"]
				.as_array()
				.into_iter()
				.flatten()
				.filter_map(|item| item.as_str().map(str::to_string))
				.collect();
			for source in included {
				if !sources.contains_key(&source) {
					self.refuse(
						"sources.include",
						"key.invalid",
						format!("\"{source}\" is not a source the kit lists"),
					);
				}
			}
		}
		let trim_keys = [
			"trim.profile",
			"trim.remove",
			"trim.keep",
			"trim.files",
			"welcome.tour",
		];
		if trim_keys.iter().any(|key| self.present.contains(*key)) {
			let inputs = trim::Inputs::of(&|key| self.values[key].clone());
			for (key, code, message) in trim::problems(&inputs, self.kit, &self.schema.trim) {
				self.refuse(&key, code, message);
			}
		}
		if self.present.contains("desktop.hide_icons_for")
			&& self.values["desktop.hide_icons"].as_bool() != Some(true)
		{
			self.refuse(
				"desktop.hide_icons_for",
				"key.invalid",
				"only applies when desktop.hide_icons is true".to_string(),
			);
		}
		let size = self.values["image.size_mib"].as_i64().unwrap_or(0);
		let chunk = self.values["image.chunk"].as_i64().unwrap_or(1);
		let touched =
			self.present.contains("image.size_mib") || self.present.contains("image.chunk");
		if touched && chunk != 0 && (size * 1_048_576) % chunk != 0 {
			self.refuse(
				"image.chunk",
				"key.invalid",
				format!("must divide the image size ({size} MiB) exactly"),
			);
		}
	}
}

/// Why `text` is not TOML 1.0, or `None` when it is (as far as the syntax the `toml` crate also accepts goes): TOML 1.1's `\e` and
/// `\xHH` escapes, newlines and trailing commas in inline tables, times without seconds, and a byte order mark.
pub fn dialect_check(text: &str) -> Option<&'static str> {
	let chars: Vec<char> = text.chars().collect();
	if chars.first() == Some(&'\u{feff}') {
		return Some("a byte order mark is not TOML 1.0");
	}
	let mut stack: Vec<char> = Vec::new();
	let mut at_start = true;
	let mut in_header = false;
	let mut at = 0;
	let string_end = |from: usize, quote: char, multi: bool| -> Result<usize, &'static str> {
		let mut at = from;
		while at < chars.len() {
			let c = chars[at];
			if quote == '"' && c == '\\' {
				match chars.get(at + 1) {
					Some('e') | Some('x') => return Err("this escape is TOML 1.1, not 1.0"),
					Some(_) => at += 2,
					None => at += 1,
				}
				continue;
			}
			if c == quote {
				if !multi {
					return Ok(at + 1);
				}
				if chars.get(at + 1) == Some(&quote) && chars.get(at + 2) == Some(&quote) {
					let mut end = at + 3;
					while end < chars.len() && chars[end] == quote && end < at + 5 {
						end += 1;
					}
					return Ok(end);
				}
			} else if c == '\n' && !multi {
				return Ok(at);
			}
			at += 1;
		}
		Ok(chars.len())
	};
	while at < chars.len() {
		let c = chars[at];
		match c {
			'#' => {
				while at < chars.len() && chars[at] != '\n' {
					at += 1;
				}
				continue;
			}
			'"' | '\'' => {
				at_start = false;
				let multi = chars.get(at + 1) == Some(&c) && chars.get(at + 2) == Some(&c);
				let from = if multi { at + 3 } else { at + 1 };
				match string_end(from, c, multi) {
					Ok(end) => at = end,
					Err(why) => return Some(why),
				}
				continue;
			}
			'\n' => {
				if stack.last() == Some(&'{') {
					return Some("a newline inside an inline table is TOML 1.1, not 1.0");
				}
				if stack.is_empty() {
					at_start = true;
					in_header = false;
				}
			}
			' ' | '\t' | '\r' => {}
			'[' => {
				if stack.is_empty() && at_start && !in_header {
					in_header = true;
				} else if !in_header {
					stack.push('[');
				}
				at_start = false;
			}
			']' => {
				if !in_header {
					stack.pop();
				}
				at_start = false;
			}
			'{' => {
				stack.push('{');
				at_start = false;
			}
			'}' => {
				stack.pop();
				at_start = false;
			}
			',' => {
				at_start = false;
				if stack.last() == Some(&'{') {
					let mut look = at + 1;
					while look < chars.len() {
						match chars[look] {
							' ' | '\t' | '\r' | '\n' => look += 1,
							'#' => {
								while look < chars.len() && chars[look] != '\n' {
									look += 1;
								}
							}
							_ => break,
						}
					}
					if chars.get(look) == Some(&'}') {
						return Some("a trailing comma in an inline table is TOML 1.1, not 1.0");
					}
				}
			}
			digit if digit.is_ascii_digit() => {
				at_start = false;
				let word = |i: usize| chars.get(i).copied().unwrap_or(' ');
				let before = if at == 0 { ' ' } else { chars[at - 1] };
				if !before.is_ascii_digit()
					&& !matches!(before, ':' | '+' | '-')
					&& word(at + 1).is_ascii_digit()
					&& word(at + 2) == ':'
					&& word(at + 3).is_ascii_digit()
					&& word(at + 4).is_ascii_digit()
					&& word(at + 5) != ':'
				{
					return Some("a time without seconds is TOML 1.1, not 1.0");
				}
			}
			_ => at_start = false,
		}
		at += 1;
	}
	None
}

fn read(folder: &Path) -> Result<toml::Table, EngineError> {
	let path = folder.join(FILE);
	let subject = py_path(&path);
	if !path.is_file() {
		return Err(EngineError::new(
			"file.missing",
			format!("there is no {FILE} in {}", py_path(folder)),
		)
		.with_subject(subject));
	}
	let unreadable = |why: String| {
		EngineError::new("key.invalid", format!("{FILE} cannot be read: {why}"))
			.with_subject(subject.clone())
	};
	let bytes = std::fs::read(&path).map_err(|error| unreadable(error.to_string()))?;
	let text = String::from_utf8(bytes).map_err(|error| unreadable(error.to_string()))?;
	// Python's text mode reads `\r\n` and a lone `\r` as `\n`.
	let text = text.replace("\r\n", "\n").replace('\r', "\n");
	if let Some(why) = dialect_check(&text) {
		return Err(unreadable(why.to_string()));
	}
	text.parse::<toml::Table>()
		.map_err(|error| unreadable(error.to_string()))
}

/// Loads and resolves the remix in `folder`. With `strict` the first refused key is an `EngineError` naming the key and the reason,
/// with the rest in its detail; without it, the refused keys are on the result and the rest still resolves.
pub fn load(folder: &Path, kit: Option<&Kit>, strict: bool) -> Result<Resolved, EngineError> {
	let data = read(folder)?;
	let mut collector = Collector::new(folder, kit);
	collector.walk(&data);
	collector.finish();
	let mut refused = std::mem::take(&mut collector.refused);
	refused.sort_by(|a, b| (&a.key, a.code).cmp(&(&b.key, b.code)));
	if strict && let Some(first) = refused.first() {
		let rest = refused[1..]
			.iter()
			.map(Refusal::line)
			.collect::<Vec<_>>()
			.join("\n  ");
		let mut error = EngineError::new(first.code, first.line()).with_subject(first.key.clone());
		if !rest.is_empty() {
			error = error.with_detail(rest);
		}
		return Err(error);
	}
	Ok(Resolved {
		folder: folder.to_path_buf(),
		kit: kit.cloned(),
		values: collector.values,
		defaults: collector.defaults,
		present: collector.present,
		rows: collector.rows,
		refused,
		unchecked_needs: collector.unchecked,
	})
}

/// What the recipe's `[trim]` keys come to: the groups and `[SourceFiles]` entries to leave off, with the refusals that go with them.
/// Pure: nothing here reads the disc, so `explain`, the lock and the build agree on what a recipe removes.
///
/// Order: the profile's groups, minus `keep`, plus `remove`, plus the internal groups other keys imply (`welcome.tour = "off"` adds
/// `porchlight`), then `files`. On the `iso` target without the kit feature `addons-switch`, the add-on groups (Gecko, WineVDM) are kept
/// even when the profile names them: an attended Setup finding the installer missing would ask to download it.
pub mod trim {
	use std::collections::BTreeSet;

	use serde_json::Value;

	use super::Kit;
	use crate::core::errors::EngineError;
	use crate::disc::inf::casefold;
	use crate::recipe::schema::trimdata::{Data, Entry};

	/// The profile that leaves nothing off.
	pub const FULL: &str = "full";
	/// The kit feature that lets a disc skip a missing add-on installer without asking.
	pub const ADDONS_SWITCH: &str = "addons-switch";
	/// The machine value the fork's Setup reads (`OfferAddons` 0 skips an add-on whose installer is missing, quietly): its key.
	pub const ADDONS_KEY: &str = "Software\\Liminal HQ\\Afterglow Setup";
	/// The machine value the fork's Setup reads: its name.
	pub const ADDONS_VALUE: &str = "OfferAddons";
	/// The folders a `trim.files` path may start with.
	pub const ROOTS: [&str; 2] = ["c:\\reactos\\", "c:\\program files\\"];
	const ISO_ADDON_WHY: &str = "Setup would ask to download it on a disc installed by hand, because its installer is missing; the fork's switch (addons-switch) lifts this";

	/// What a recipe leaves off: the groups (sorted), the add-on groups the `iso` rule kept, the `trim.files` entries and every entry.
	#[derive(Debug, Clone)]
	pub struct Selection {
		/// The profile's name.
		pub profile: String,
		/// The groups left off, sorted.
		pub groups: Vec<String>,
		/// The add-on groups the `iso` rule kept.
		pub kept_addons: Vec<String>,
		/// The entries `trim.files` names.
		pub extra: Vec<Entry>,
		/// Every entry left off, sorted by name without case and directory.
		pub entries: Vec<Entry>,
		/// The data the selection is from.
		pub data: &'static Data,
	}

	impl Selection {
		/// Whether anything is left off.
		pub fn any(&self) -> bool {
			!self.entries.is_empty()
		}

		/// The identities of every entry left off.
		pub fn keys(&self) -> BTreeSet<(String, i64)> {
			self.entries.iter().map(Entry::key).collect()
		}
	}

	/// The recipe values the trim reads.
	#[derive(Debug, Clone)]
	pub struct Inputs {
		/// `trim.profile`.
		pub profile: String,
		/// `trim.remove`.
		pub remove: Vec<String>,
		/// `trim.keep`.
		pub keep: Vec<String>,
		/// `trim.files`.
		pub files: Vec<String>,
		/// `welcome.tour`.
		pub tour: String,
		/// `remix.target`.
		pub target: String,
	}

	impl Inputs {
		/// The inputs from a recipe's values.
		pub fn of(get: &dyn Fn(&str) -> Value) -> Self {
			let text = |key: &str| get(key).as_str().unwrap_or("").to_string();
			let list = |key: &str| -> Vec<String> {
				get(key)
					.as_array()
					.into_iter()
					.flatten()
					.filter_map(|item| item.as_str().map(str::to_string))
					.collect()
			};
			Self {
				profile: text("trim.profile"),
				remove: list("trim.remove"),
				keep: list("trim.keep"),
				files: list("trim.files"),
				tour: text("welcome.tour"),
				target: text("remix.target"),
			}
		}
	}

	/// The kit's features, or `None` when there is no kit to ask (every `needs` is then taken as met).
	pub fn features_of(kit: Option<&Kit>) -> Option<&BTreeSet<String>> {
		kit.map(|kit| &kit.features)
	}

	/// Whether the add-on groups may be left off on this target with these features.
	pub fn addons_allowed(target: &str, features: Option<&BTreeSet<String>>) -> bool {
		target == "v86" || features.is_some_and(|set| set.contains(ADDONS_SWITCH))
	}

	/// Whether the remix writes `OfferAddons = 0`: the kit has the fork's switch and the selection leaves at least one add-on group off, on any
	/// target (the test install CD and the `v86` image are unattended and never ask, so the value is harmless there and the three outputs hold
	/// the same registry).
	pub fn switch_wanted(selection: &Selection, features: Option<&BTreeSet<String>>) -> bool {
		features.is_some_and(|set| set.contains(ADDONS_SWITCH))
			&& selection
				.groups
				.iter()
				.any(|id| selection.data.group(id).is_some_and(|group| group.addon))
	}

	fn missing<'a>(needs: &'a [String], features: Option<&BTreeSet<String>>) -> Option<&'a String> {
		needs
			.iter()
			.find(|need| features.is_some_and(|set| !set.contains(*need)))
	}

	/// The Windows path's parts as `PureWindowsPath(path).parts[1:]` reads them.
	pub fn windows_parts(path: &str) -> Vec<String> {
		path.replace('/', "\\")
			.split('\\')
			.filter(|part| !part.is_empty() && *part != ".")
			.skip(1)
			.map(str::to_string)
			.collect()
	}

	/// The `[SourceFiles]` entry that installs the Windows path `path` (`C:\ReactOS\system32\telnet.exe`), or `None`.
	pub fn entry_for(path: &str, kit: &Kit) -> Option<Entry> {
		let lowered = casefold(path);
		if !ROOTS.iter().any(|root| lowered.starts_with(root)) {
			return None;
		}
		let parts = windows_parts(path);
		if parts.len() < 2 {
			return None;
		}
		let (folder, name) = if casefold(&parts[0]) == "reactos" {
			(parts[1..parts.len() - 1].join("/"), &parts[parts.len() - 1])
		} else {
			(parts[..parts.len() - 1].join("/"), &parts[parts.len() - 1])
		};
		let ids: BTreeSet<String> = kit
			.base
			.get("dir_ids")
			.and_then(Value::as_object)
			.into_iter()
			.flatten()
			.filter(|(_, text)| {
				text.as_str()
					.is_some_and(|text| casefold(text) == casefold(&folder))
			})
			.map(|(number, _)| number.clone())
			.collect();
		kit.cab_tree
			.as_ref()?
			.get("files")?
			.as_array()?
			.iter()
			.find_map(|row| {
				let row_name = row.get("name")?.as_str()?;
				let dir_id = row.get("dir_id")?.as_i64()?;
				(casefold(row_name) == casefold(name) && ids.contains(&dir_id.to_string())).then(
					|| Entry {
						name: row_name.to_string(),
						dir_id,
					},
				)
			})
	}

	/// The `(key, code, message)` of everything wrong with the `[trim]` keys against the kit and the data: a group the kit cannot offer, a
	/// `keep` the profile does not need, an add-on on the `iso` target, a `trim.files` path that is not a `[SourceFiles]` entry or is
	/// protected.
	pub fn problems(
		inputs: &Inputs,
		kit: Option<&Kit>,
		data: &Data,
	) -> Vec<(String, &'static str, String)> {
		let mut found = Vec::new();
		let features = features_of(kit);
		let profile_groups: Vec<String> = if inputs.profile == FULL {
			Vec::new()
		} else {
			data.profile(&inputs.profile)
				.map(|profile| profile.groups.clone())
				.unwrap_or_default()
		};
		for group_id in &inputs.keep {
			if !profile_groups.contains(group_id) {
				found.push((
					"trim.keep".to_string(),
					"key.invalid",
					format!(
						"{group_id} is not removed by the {} profile, so there is nothing to keep",
						inputs.profile
					),
				));
			}
		}
		for group_id in &inputs.remove {
			let Some(group) = data.group(group_id) else {
				continue;
			};
			if let Some(need) = missing(&group.needs, features) {
				found.push((
					"trim.remove".to_string(),
					"key.unsupported",
					format!(
						"{group_id} needs the kit feature `{need}`, which this kit does not have"
					),
				));
			} else if group.addon && !addons_allowed(&inputs.target, features) {
				found.push((
					"trim.remove".to_string(),
					"key.unsupported",
					format!("{group_id} stays on a disc made for the iso target: {ISO_ADDON_WHY}"),
				));
			}
		}
		if let Some(kit) = kit
			&& !inputs.files.is_empty()
			&& kit.cab_tree.is_some()
		{
			for path in &inputs.files {
				match entry_for(path, kit) {
					None => found.push((
						"trim.files".to_string(),
						"trim.unknown",
						format!(
							"{path} is not a file this base disc's Setup installs from reactos.inf"
						),
					)),
					Some(entry) if data.is_protected(&entry.name) => found.push((
						"trim.files".to_string(),
						"trim.protected",
						format!("{path} is a licence text or a file the system needs, so it stays"),
					)),
					Some(_) => {}
				}
			}
		}
		found
	}

	/// The selection for `inputs`. The first problem is an `EngineError`, as the build's stage raises it; `recipe` reports them as refusals.
	pub fn select(inputs: &Inputs, kit: Option<&Kit>) -> Result<Selection, EngineError> {
		let data: &'static Data = &crate::recipe::schema::schema().trim;
		if let Some((key, code, message)) = problems(inputs, kit, data).into_iter().next() {
			return Err(EngineError::new(code, format!("{key}: {message}")).with_subject(key));
		}
		let features = features_of(kit);
		let profile_groups: Vec<String> = if inputs.profile == FULL {
			Vec::new()
		} else {
			data.profile(&inputs.profile)
				.map(|profile| profile.groups.clone())
				.unwrap_or_default()
		};
		let mut chosen: Vec<String> = profile_groups
			.into_iter()
			.filter(|id| !inputs.keep.contains(id))
			.filter(|id| {
				data.group(id)
					.is_some_and(|group| missing(&group.needs, features).is_none())
			})
			.collect();
		let mut kept = Vec::new();
		if !addons_allowed(&inputs.target, features) {
			kept = chosen
				.iter()
				.filter(|id| data.group(id).is_some_and(|group| group.addon))
				.cloned()
				.collect();
			chosen.retain(|id| !kept.contains(id));
		}
		for id in &inputs.remove {
			if !chosen.contains(id) {
				chosen.push(id.clone());
			}
		}
		if inputs.tour == "off"
			&& !chosen.iter().any(|id| id == "porchlight")
			&& features.is_none_or(|set| set.contains("porchlight"))
		{
			chosen.push("porchlight".to_string());
		}
		let extra: Vec<Entry> = match kit {
			Some(kit) if !inputs.files.is_empty() && kit.cab_tree.is_some() => inputs
				.files
				.iter()
				.filter_map(|path| entry_for(path, kit))
				.collect(),
			_ => Vec::new(),
		};
		let mut entries: std::collections::BTreeMap<(String, i64), Entry> = Default::default();
		for id in &chosen {
			if let Some(group) = data.group(id) {
				for entry in &group.files {
					entries.insert(entry.key(), entry.clone());
				}
			}
		}
		for entry in &extra {
			entries.entry(entry.key()).or_insert_with(|| entry.clone());
		}
		let mut entries: Vec<Entry> = entries.into_values().collect();
		entries.sort_by_key(|entry| (casefold(&entry.name), entry.dir_id));
		chosen.sort();
		kept.sort();
		Ok(Selection {
			profile: inputs.profile.clone(),
			groups: chosen,
			kept_addons: kept,
			extra,
			entries,
			data,
		})
	}

	/// `1,234 MB` of a byte count, rounded to even as Python's `round` does.
	pub fn megabytes(count: i64) -> String {
		let rounded = (count as f64 / 1e6).round_ties_even() as i64;
		let digits = rounded.abs().to_string();
		let mut grouped = String::new();
		for (index, digit) in digits.chars().enumerate() {
			if index > 0 && (digits.len() - index).is_multiple_of(3) {
				grouped.push(',');
			}
			grouped.push(digit);
		}
		format!("{}{grouped} MB", if rounded < 0 { "-" } else { "" })
	}

	/// What a selection is worth: groups, files and bytes on each output.
	pub fn totals(selection: &Selection) -> [i64; 5] {
		let groups: Vec<_> = selection
			.groups
			.iter()
			.filter_map(|id| selection.data.group(id))
			.collect();
		[
			groups.len() as i64,
			selection.entries.len() as i64,
			groups.iter().map(|group| group.installed_bytes).sum(),
			groups.iter().map(|group| group.parts_bytes).sum(),
			groups.iter().map(|group| group.disc_bytes).sum(),
		]
	}

	/// The explain sentence for the trim: what it leaves off and what that is worth on each output.
	pub fn words(inputs: &Inputs, kit: Option<&Kit>) -> String {
		let selection = match select(inputs, kit) {
			Ok(selection) => selection,
			Err(error) => return format!("Cannot be applied: {}", error.message),
		};
		if !selection.any() {
			let held = if selection.kept_addons.is_empty() {
				String::new()
			} else {
				format!(" ({} stay on this disc)", selection.kept_addons.join(", "))
			};
			return format!("Leaves nothing off the installed system{held}");
		}
		let [groups, files, installed, parts, _disc] = totals(&selection);
		let mut text = format!(
			"Leaves {groups} group{} ({files} files) off the installed system: about {} less installed; the published disc keeps its size because reactos.cab is unchanged; the v86 image's parts are about {} smaller",
			if groups != 1 { "s" } else { "" },
			megabytes(installed),
			megabytes(parts)
		);
		if !selection.kept_addons.is_empty() {
			let names = selection
				.kept_addons
				.iter()
				.filter_map(|id| selection.data.group(id).map(|group| group.title.clone()))
				.collect::<Vec<_>>()
				.join(" and ");
			let many = selection.kept_addons.len() > 1;
			let (stay, them, it) = (
				if many { "stay" } else { "stays" },
				if many { "them" } else { "it" },
				if many { "them" } else { "it" },
			);
			text.push_str(&format!(
				". {names} {stay} on this disc: without {them} Setup would ask to download {it} (the fork's {ADDONS_SWITCH} switch lifts this); a remix for the v86 target leaves {it} off"
			));
		} else if switch_wanted(&selection, features_of(kit)) {
			let left = selection
				.groups
				.iter()
				.filter_map(|id| selection.data.group(id))
				.filter(|group| group.addon)
				.map(|group| group.title.clone())
				.collect::<Vec<_>>();
			let many = left.len() > 1;
			text.push_str(&format!(
				". {} {} Setup would offer to download once {} gone, so the remix also writes {ADDONS_VALUE} = 0 (REG_DWORD) under HKLM\\{ADDONS_KEY} in remixreg.inf, and the fork's Setup then skips {} without asking, on every target",
				left.join(" and "),
				if many { "are add-ons" } else { "is an add-on" },
				if many { "their installers are" } else { "its installer is" },
				if many { "them" } else { "it" },
			));
		}
		text
	}
}

/// Helpers the recipe, lock and command tests share: a remix folder written from a few keys and a copy of the fixture kit.
#[cfg(test)]
pub(crate) mod testing {
	use std::path::{Path, PathBuf};

	use serde_json::{Value, json};

	/// The fixtures of the Python engine's tests, read in place until they move.
	pub fn fixtures() -> PathBuf {
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engine/tests/fixtures")
	}

	/// The SHA-256 of the proxy disc the fixture kit is for.
	pub const ISO_SHA: &str = "832958e5f0b917b63de18b9d5f959289258383d7228111bced09c40b7080bdde";
	/// Every feature a full kit has.
	pub const ALL_FEATURES: [&str; 8] = [
		"optional-droid",
		"optional-gecko",
		"optional-winevdm",
		"porchlight",
		"savers",
		"themes-10",
		"typography",
		"ui-font",
	];

	/// A 24-bit BMP of `width` by `height`.
	pub fn bmp(width: u32, height: u32, bits: u16) -> Vec<u8> {
		let row = ((width * 3).div_ceil(4) * 4) as usize;
		let mut pixels = Vec::new();
		for _ in 0..height {
			let mut line = Vec::new();
			for _ in 0..width {
				line.extend_from_slice(&[0x10, 0x20, 0x30]);
			}
			line.resize(row, 0);
			pixels.extend(line);
		}
		let mut out = b"BM".to_vec();
		out.extend((54 + pixels.len() as u32).to_le_bytes());
		out.extend([0u8; 4]);
		out.extend(54u32.to_le_bytes());
		out.extend(40u32.to_le_bytes());
		out.extend((width as i32).to_le_bytes());
		out.extend((height as i32).to_le_bytes());
		out.extend(1u16.to_le_bytes());
		out.extend(bits.to_le_bytes());
		out.extend(0u32.to_le_bytes());
		out.extend((pixels.len() as u32).to_le_bytes());
		out.extend(2835i32.to_le_bytes());
		out.extend(2835i32.to_le_bytes());
		out.extend([0u8; 8]);
		out.extend(pixels);
		out
	}

	/// `remix.toml` text from dotted scalar keys and array tables. JSON strings, ints, booleans and lists are valid TOML.
	pub fn toml_text(sets: &[(&str, Value)], tables: &[(&str, Vec<Value>)]) -> String {
		let mut sections: Vec<(String, Vec<(String, Value)>)> = Vec::new();
		for (key, value) in sets {
			let (section, name) = key.rsplit_once('.').unwrap();
			match sections.iter_mut().find(|(found, _)| found == section) {
				Some((_, body)) => body.push((name.to_string(), value.clone())),
				None => {
					sections.push((section.to_string(), vec![(name.to_string(), value.clone())]))
				}
			}
		}
		let mut lines = Vec::new();
		for (section, body) in sections {
			lines.push(format!("[{section}]"));
			for (name, value) in body {
				lines.push(format!(
					"{name} = {}",
					serde_json::to_string(&value).unwrap()
				));
			}
			lines.push(String::new());
		}
		for (name, rows) in tables {
			for row in rows {
				lines.push(format!("[[{name}]]"));
				for (field, value) in row.as_object().unwrap() {
					lines.push(format!(
						"{field} = {}",
						serde_json::to_string(value).unwrap()
					));
				}
				lines.push(String::new());
			}
		}
		lines.join("\n")
	}

	/// A remix folder holding `.remix/owned`, the minimal recipe plus `sets` and `tables`, and `files` (path to bytes).
	pub fn make_remix(
		folder: &Path,
		sets: &[(&str, Value)],
		tables: &[(&str, Vec<Value>)],
		files: &[(&str, Vec<u8>)],
	) -> PathBuf {
		let base: Vec<(&str, Value)> = vec![
			("recipe.extends", json!("base:afterglow")),
			("base.kind", json!("afterglow-fork")),
			("base.iso_sha256", json!(ISO_SHA)),
			("remix.title", json!("Test")),
		];
		let mut merged: Vec<(&str, Value)> = base
			.into_iter()
			.filter(|(key, _)| !sets.iter().any(|(other, _)| other == key))
			.collect();
		merged.extend(sets.iter().cloned());
		std::fs::create_dir_all(folder.join(".remix")).unwrap();
		std::fs::write(folder.join(".remix/owned"), "owned\n").unwrap();
		std::fs::write(folder.join("disc.iso"), b"not a disc").unwrap();
		std::fs::write(folder.join("remix.toml"), toml_text(&merged, tables)).unwrap();
		for (name, data) in files {
			let path = folder.join(name);
			std::fs::create_dir_all(path.parent().unwrap()).unwrap();
			std::fs::write(path, data).unwrap();
		}
		folder.to_path_buf()
	}

	/// A copy of the fixture kit with the named features (all of them by default) and fork commit.
	pub fn make_kit(folder: &Path, features: Option<&[&str]>, commit: Option<&str>) -> PathBuf {
		let source = fixtures().join("kit-min");
		std::fs::create_dir_all(folder).unwrap();
		for name in ["kit.json", "base.json"] {
			std::fs::copy(source.join(name), folder.join(name)).unwrap();
		}
		let mut info: Value =
			serde_json::from_slice(&std::fs::read(folder.join("kit.json")).unwrap()).unwrap();
		let mut list: Vec<&str> = features.unwrap_or(&ALL_FEATURES).to_vec();
		list.sort_unstable();
		info["features"] = json!(list);
		info["fork"]["commit"] = commit.map_or(Value::Null, |commit| json!(commit));
		std::fs::write(
			folder.join("kit.json"),
			crate::core::canonical::dumps(&info, false),
		)
		.unwrap();
		folder.to_path_buf()
	}
}

#[cfg(test)]
mod tests {
	use serde_json::{Value, json};

	use super::testing::*;
	use super::*;
	use crate::disc::inf::casefold;

	type Sets = Vec<(&'static str, Value)>;

	fn files() -> Vec<(&'static str, Vec<u8>)> {
		vec![
			(
				"reg/a.reg",
				b"Windows Registry Editor Version 5.00\r\n".to_vec(),
			),
			("disc.iso", b"x".to_vec()),
		]
	}

	struct Setup {
		root: tempfile::TempDir,
		count: std::cell::Cell<u32>,
	}

	impl Setup {
		fn new() -> Self {
			Self {
				root: tempfile::tempdir().unwrap(),
				count: std::cell::Cell::new(0),
			}
		}

		fn next(&self, what: &str) -> std::path::PathBuf {
			self.count.set(self.count.get() + 1);
			self.root.path().join(format!("{what}{}", self.count.get()))
		}

		fn remix(
			&self,
			sets: &[(&'static str, Value)],
			tables: &[(&str, Vec<Value>)],
			extra: Vec<(&'static str, Vec<u8>)>,
		) -> PathBuf {
			let mut all = files();
			all.extend(extra);
			make_remix(&self.next("remix"), sets, tables, &all)
		}

		fn kit(&self) -> Kit {
			load_kit(&make_kit(&self.next("kit"), None, Some("65534646eb6c"))).unwrap()
		}

		fn refusal(&self, sets: &[(&'static str, Value)]) -> EngineError {
			let folder = self.remix(sets, &[], vec![]);
			load(&folder, Some(&self.kit()), true).unwrap_err()
		}
	}

	/// key: (a good value that is not the default, bad values).
	fn scalars() -> Vec<(&'static str, Option<Value>, Vec<Value>)> {
		let x = |count: usize| json!("x".repeat(count));
		vec![
			(
				"remix.title",
				Some(json!("Sunset")),
				vec![json!(5), x(65), json!("bad\ncontrol")],
			),
			("remix.author", Some(json!("Scott")), vec![x(65), json!(3)]),
			(
				"remix.contact",
				Some(json!("scott@example.invalid")),
				vec![x(129)],
			),
			("remix.version", Some(json!("1.0")), vec![x(33)]),
			("remix.pattern", Some(json!("dark")), vec![x(65)]),
			(
				"remix.distribution",
				Some(json!("public")),
				vec![json!("free"), json!(1)],
			),
			(
				"remix.target",
				Some(json!("v86")),
				vec![json!("floppy"), json!(true)],
			),
			(
				"appearance.scheme",
				Some(json!("ember-light")),
				vec![json!("mauve"), json!("Dusk"), json!(4)],
			),
			(
				"wallpapers.default",
				Some(json!("Ember")),
				vec![json!("a/b"), x(65), json!(3)],
			),
			(
				"wallpapers.fit",
				Some(json!("tile")),
				vec![json!("zoom"), json!(1)],
			),
			(
				"desktop.hide_icons",
				Some(json!(true)),
				vec![json!("yes"), json!(1)],
			),
			(
				"desktop.hide_icons_for",
				Some(json!("all_users")),
				vec![json!("everyone"), json!("HKLM"), json!(1)],
			),
			(
				"desktop.icon_size",
				Some(json!(48)),
				vec![json!(15), json!(49), json!(true), json!(32.5), json!("32")],
			),
			(
				"desktop.remove_links",
				Some(json!(["Command Prompt"])),
				vec![
					json!("Command Prompt"),
					json!(["a/b"]),
					json!(["a", "a"]),
					json!([3]),
				],
			),
			(
				"startmenu.remove_links",
				Some(json!(["Wine Internet Explorer"])),
				vec![
					json!("Wine Internet Explorer"),
					json!(["a/b"]),
					json!(["a", "a"]),
					json!([3]),
				],
			),
			(
				"mouse.linear",
				Some(json!(true)),
				vec![json!("on"), json!(1)],
			),
			(
				"typography.ui_face",
				None,
				vec![json!("comic"), json!("adwaita-sans")],
			),
			(
				"typography.smoothing",
				Some(json!("cleartype")),
				vec![json!("lcd"), json!(2)],
			),
			(
				"typography.orientation",
				Some(json!("bgr")),
				vec![json!("vrgb")],
			),
			(
				"typography.hinting",
				Some(json!("full")),
				vec![json!("heavy"), json!(1)],
			),
			(
				"typography.stem_darkening",
				Some(json!(false)),
				vec![json!("no"), json!(0)],
			),
			(
				"typography.contrast",
				Some(json!(2200)),
				vec![json!(999), json!(2201), json!("1400"), json!(false)],
			),
			(
				"welcome.tour",
				Some(json!("off")),
				vec![json!("never"), json!(1)],
			),
			(
				"trim.profile",
				Some(json!("compact")),
				vec![json!("base"), json!(3), json!("Compact")],
			),
			(
				"trim.remove",
				Some(json!(["charmap"])),
				vec![
					json!("charmap"),
					json!(["nothing"]),
					json!(["charmap", "charmap"]),
					json!([3]),
				],
			),
			(
				"trim.keep",
				Some(json!(["droid"])),
				vec![
					json!("droid"),
					json!(["nothing"]),
					json!(["charmap"]),
					json!([3]),
				],
			),
			(
				"trim.files",
				Some(json!(["C:\\ReactOS\\system32\\telnet.exe"])),
				vec![
					json!("telnet.exe"),
					json!(["D:\\x.exe"]),
					json!(["C:\\Windows\\x.exe"]),
					json!("C:\\ReactOS\\a.exe"),
				],
			),
			(
				"registry.files",
				Some(json!(["reg/a.reg"])),
				vec![
					json!(["reg/missing.reg"]),
					json!(["a.reg"]),
					json!(["../reg/a.reg"]),
					json!(["reg\\a.reg"]),
					json!("reg/a.reg"),
				],
			),
			(
				"registry.logon_files",
				Some(json!(["reg/a.reg"])),
				vec![
					json!(["reg/missing.reg"]),
					json!(["a.reg"]),
					json!(["../reg/a.reg"]),
					json!(["reg\\a.reg"]),
					json!("reg/a.reg"),
					json!(["reg/a.reg", "reg/a.reg"]),
				],
			),
			(
				"sources.include",
				Some(json!(["reactos"])),
				vec![json!([3]), json!("reactos")],
			),
			(
				"boot.media_title",
				Some(json!("ReactOS (Sunset) Boot Media")),
				vec![
					json!("Sunset"),
					json!("ReactOS (\"x\")"),
					json!("ReactOS (\u{e9})"),
					x(65),
				],
			),
			(
				"boot.setup_name",
				Some(json!("ReactOS (Sunset) Setup")),
				vec![json!("Setup")],
			),
			(
				"boot.live_name",
				Some(json!("ReactOS (Sunset) Live")),
				vec![json!("Live")],
			),
			(
				"iso.volume",
				Some(json!("Sunset_1")),
				vec![json!("bad/name"), x(33), json!(3)],
			),
			(
				"install.computer_name",
				Some(json!("SUNSET")),
				vec![json!("bad name!"), json!("A".repeat(16))],
			),
			("install.owner_name", Some(json!("Scott")), vec![x(65)]),
			("install.locale", Some(json!("en-CA")), vec![x(33)]),
			("install.time_zone", Some(json!("Eastern")), vec![x(65)]),
			(
				"image.size_mib",
				Some(json!(2048)),
				vec![json!(100), json!(20000), json!(true)],
			),
			(
				"image.chunk",
				Some(json!(4_194_304)),
				vec![json!(100), json!(134_217_728), json!("big")],
			),
			("image.level", Some(json!(3)), vec![json!(0), json!(23)]),
			("image.audio", Some(json!("none")), vec![json!("hdmi")]),
			(
				"image.memory_mb",
				Some(json!(512)),
				vec![json!(63), json!(4096)],
			),
		]
	}

	/// The keys a recipe sets with `key = value`, plus what that key needs to be accepted.
	fn sets_for(key: &'static str, value: Value) -> Sets {
		let mut sets: Sets = Vec::new();
		if key.starts_with("image.") {
			sets.push(("remix.target", json!("v86")));
		}
		if key == "trim.keep" {
			sets.push(("trim.profile", json!("compact")));
		}
		if key == "desktop.hide_icons_for" {
			sets.push(("desktop.hide_icons", json!(true)));
		}
		sets.push((key, value));
		sets
	}

	#[test]
	fn the_schema_has_every_key_of_the_brief() {
		let schema = schema::schema();
		let mut keys: Vec<&str> = schema
			.scalars
			.iter()
			.map(|spec| spec.key.as_str())
			.collect();
		keys.sort_unstable();
		let mut wanted: Vec<&str> = vec![
			"recipe.extends",
			"base.kind",
			"base.iso_path",
			"base.iso_sha256",
			"base.kit_path",
			"base.kit_sha256",
		];
		wanted.extend(scalars().iter().map(|(key, _, _)| *key));
		wanted.sort_unstable();
		assert_eq!(keys, wanted);
		let tables: Vec<&str> = schema.tables.iter().map(|table| table.key).collect();
		assert_eq!(
			tables,
			[
				"wallpapers.extra",
				"shortcuts",
				"files",
				"startup",
				"components"
			]
		);
	}

	#[test]
	fn a_registry_file_must_be_a_reg_file_inside_the_folder() {
		for key in ["registry.files", "registry.logon_files"] {
			let setup = Setup::new();
			let folder = setup.remix(
				&[(key, json!(["reg/a.txt"]))],
				&[],
				vec![("reg/a.txt", b"x".to_vec())],
			);
			let error = load(&folder, Some(&setup.kit()), true).unwrap_err();
			assert_eq!(error.subject.as_deref(), Some(key));
			assert!(error.message.contains(".reg file"), "{}", error.message);
		}
	}

	#[test]
	fn a_good_value_resolves_and_is_explained() {
		for (key, good, _) in scalars() {
			let Some(good) = good else { continue };
			let setup = Setup::new();
			let sets = if key == "wallpapers.default" || key == "sources.include" {
				vec![(key, good.clone())]
			} else {
				sets_for(key, good.clone())
			};
			let folder = setup.remix(&sets, &[], vec![]);
			let kit = if key == "sources.include" {
				let kit_dir = make_kit(&setup.next("kit"), None, Some("65534646eb6c"));
				std::fs::write(
					kit_dir.join("sources.json"),
					r#"{"schema": 1, "sources": [{"id": "reactos", "url": "u", "sha256": null, "size": null}]}"#,
				)
				.unwrap();
				load_kit(&kit_dir).unwrap()
			} else {
				setup.kit()
			};
			let resolved = load(&folder, Some(&kit), true).unwrap_or_else(|e| panic!("{key}: {e}"));
			assert_eq!(resolved.value(key), good, "{key}");
			assert_ne!(schema::schema().scalar(key).unwrap().default, good, "{key}");
			let change = resolved
				.changed()
				.into_iter()
				.find(|change| change.key == key);
			let change = change.unwrap_or_else(|| panic!("{key} is not explained"));
			assert!(
				!change.words.is_empty() && !change.where_.is_empty(),
				"{key}"
			);
		}
	}

	#[test]
	fn each_bad_value_is_refused_naming_the_key() {
		for (key, _, bads) in scalars() {
			for bad in bads {
				let setup = Setup::new();
				let error = setup.refusal(&sets_for(key, bad.clone()));
				assert!(
					error.message.contains(key),
					"{key} {bad}: {}",
					error.message
				);
				assert_eq!(error.subject.as_deref(), Some(key), "{key} {bad}");
				assert!(
					["key.invalid", "key.unsupported", "file.missing"].contains(&error.code),
					"{key} {bad}: {}",
					error.code
				);
			}
		}
	}

	#[test]
	fn the_base_keys_resolve_and_are_refused() {
		let setup = Setup::new();
		let folder = setup.remix(
			&[
				("base.iso_path", json!("disc.iso")),
				("base.kit_path", json!("disc.iso")),
				("base.kit_sha256", json!("a".repeat(64))),
			],
			&[],
			vec![],
		);
		let drift = load(&folder, Some(&setup.kit()), true).unwrap_err();
		assert_eq!(drift.code, "kit.mismatch"); // the kit's own sum is not "aaaa"
		for (key, bad) in [
			("base.iso_path", json!("nope.iso")),
			("base.kit_path", json!("nope.tar")),
			("base.iso_sha256", json!(ISO_SHA.to_uppercase())),
			("base.kit_sha256", json!("ab")),
		] {
			assert!(setup.refusal(&[(key, bad)]).message.contains(key), "{key}");
		}
		assert_eq!(
			setup.refusal(&[("base.kind", json!("rl-disc"))]).code,
			"key.invalid"
		);
		assert_eq!(
			setup
				.refusal(&[("recipe.extends", json!("base:other"))])
				.subject
				.as_deref(),
			Some("recipe.extends")
		);
	}

	#[test]
	fn a_required_key_must_be_present() {
		for key in [
			"recipe.extends",
			"base.kind",
			"base.iso_sha256",
			"remix.title",
		] {
			let setup = Setup::new();
			let folder = setup.remix(&[], &[], vec![]);
			let name = key.split('.').nth(1).unwrap();
			let text: Vec<String> = std::fs::read_to_string(folder.join("remix.toml"))
				.unwrap()
				.lines()
				.filter(|line| !line.starts_with(&format!("{name} =")))
				.map(str::to_string)
				.collect();
			std::fs::write(folder.join("remix.toml"), text.join("\n")).unwrap();
			let error = load(&folder, Some(&setup.kit()), true).unwrap_err();
			assert_eq!(error.subject.as_deref(), Some(key));
			assert!(error.message.contains("required"), "{key}");
		}
	}

	#[test]
	fn the_default_writes_nothing_to_the_lock_keys() {
		for spec in &schema::schema().scalars {
			if spec.lock != "keys" || spec.default.is_null() {
				continue;
			}
			let setup = Setup::new();
			let mut sets = sets_for(
				schema::schema()
					.scalar(&spec.key)
					.map(|spec| spec.key.as_str())
					.map(|key| Box::leak(key.to_string().into_boxed_str()) as &'static str)
					.unwrap(),
				spec.default.clone(),
			);
			if spec.key.starts_with("image.") {
				sets.retain(|(key, _)| *key != "remix.target");
				sets.push(("remix.target", json!("v86")));
			}
			let folder = setup.remix(&sets, &[], vec![]);
			let resolved = load(&folder, Some(&setup.kit()), true)
				.unwrap_or_else(|e| panic!("{}: {e}", spec.key));
			assert!(
				resolved.scalar_keys().get(&spec.key).is_none(),
				"{}",
				spec.key
			);
		}
	}

	#[test]
	fn a_good_value_reaches_the_lock_keys_and_test_only_does_not() {
		let setup = Setup::new();
		let folder = setup.remix(
			&[
				("appearance.scheme", json!("ember")),
				("typography.contrast", json!(1500)),
				("install.computer_name", json!("TEST")),
			],
			&[],
			vec![],
		);
		let resolved = load(&folder, Some(&setup.kit()), true).unwrap();
		assert_eq!(
			resolved.scalar_keys(),
			json!({"appearance.scheme": "ember", "typography.contrast": 1500})
		);
	}

	#[test]
	fn an_rl_key_is_unsupported_with_a_sentence() {
		for key in [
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
		] {
			let setup = Setup::new();
			let folder = setup.remix(&[], &[], vec![]);
			let (section, name) = key.rsplit_once('.').unwrap();
			let mut text = std::fs::read_to_string(folder.join("remix.toml")).unwrap();
			text.push_str(&format!("\n[{section}]\n{name} = \"x\"\n"));
			std::fs::write(folder.join("remix.toml"), text).unwrap();
			let kit = setup.kit();
			let resolved = load(&folder, Some(&kit), false).unwrap();
			let found: Vec<_> = resolved
				.refused
				.iter()
				.filter(|item| item.key == key)
				.collect();
			assert!(
				!found.is_empty()
					&& found[0].code == "key.unsupported"
					&& found[0].message.len() > 20,
				"{key}"
			);
			let error = load(&folder, Some(&kit), true).unwrap_err();
			assert_eq!(error.code, "key.unsupported");
			assert!(error.message.contains(key), "{key}");
		}
	}

	#[test]
	fn the_trim_sentence_says_why() {
		let setup = Setup::new();
		let folder = setup.remix(&[], &[], vec![]);
		let mut text = std::fs::read_to_string(folder.join("remix.toml")).unwrap();
		text.push_str("\n[trim]\nextra = \"x\"\n");
		std::fs::write(folder.join("remix.toml"), text).unwrap();
		let error = load(&folder, Some(&setup.kit()), true).unwrap_err();
		assert!(error.message.contains("Use trim.files"));
	}

	#[test]
	fn an_unknown_key_and_table_are_refused() {
		let setup = Setup::new();
		let folder = setup.remix(
			&[
				("appearance.mood", json!("calm")),
				("elsewhere.thing", json!(1)),
			],
			&[],
			vec![],
		);
		let resolved = load(&folder, Some(&setup.kit()), false).unwrap();
		let found: Vec<(&str, &str)> = resolved
			.refused
			.iter()
			.map(|item| (item.key.as_str(), item.code))
			.collect();
		assert_eq!(
			found,
			[
				("appearance.mood", "key.invalid"),
				("elsewhere.thing", "key.invalid")
			]
		);
		assert!(resolved.refused[0].message == "is not a recipe key");
		assert!(
			resolved.refused[1]
				.message
				.contains("its table is not one of the recipe's")
		);
	}

	#[test]
	fn a_syntax_error_and_a_missing_recipe_are_refused() {
		let setup = Setup::new();
		let folder = setup.remix(&[], &[], vec![]);
		std::fs::write(folder.join("remix.toml"), "[remix\n").unwrap();
		assert_eq!(load(&folder, None, true).unwrap_err().code, "key.invalid");
		std::fs::remove_file(folder.join("remix.toml")).unwrap();
		assert_eq!(load(&folder, None, true).unwrap_err().code, "file.missing");
	}

	#[test]
	fn toml_that_is_valid_1_1_but_not_1_0_is_refused() {
		let setup = Setup::new();
		let folder = setup.remix(&[], &[], vec![]);
		let good = std::fs::read_to_string(folder.join("remix.toml")).unwrap();
		let cases = [
			("\\e escape", "\n[zzz]\na = \"\\e\"\n"),
			("\\x escape", "\n[zzz]\na = \"\\x41\"\n"),
			(
				"\\e in a multi-line string",
				"\n[zzz]\na = \"\"\"\\e\"\"\"\n",
			),
			("a newline in an inline table", "\n[zzz]\na = {\n b = 1 }\n"),
			(
				"a trailing comma in an inline table",
				"\n[zzz]\na = { b = 1, }\n",
			),
			("a time without seconds", "\n[zzz]\na = 07:32\n"),
			(
				"a date-time without seconds",
				"\n[zzz]\na = 1979-05-27T07:32Z\n",
			),
		];
		for (name, extra) in cases {
			std::fs::write(folder.join("remix.toml"), format!("{good}{extra}")).unwrap();
			let error = load(&folder, None, false).unwrap_err();
			assert_eq!(error.code, "key.invalid", "{name}");
			assert!(error.message.contains("cannot be read"), "{name}");
		}
		std::fs::write(folder.join("remix.toml"), format!("\u{feff}{good}")).unwrap();
		assert_eq!(load(&folder, None, false).unwrap_err().code, "key.invalid");
		// What 1.0 allows stays allowed.
		let fine = [
			"\n[zzz]\na = \"\\t\\u00e9\\\\ \"\nb = { c = [1,\n2,\n] }\nd = 07:32:00\ne = 1979-05-27T07:32:00-08:00\nf = '\\e'\ng = \"07:32\"\nh = 1 # 07:32\n",
		];
		for extra in fine {
			std::fs::write(folder.join("remix.toml"), format!("{good}{extra}")).unwrap();
			assert!(load(&folder, None, false).is_ok(), "{extra}");
		}
	}

	#[test]
	fn a_carriage_return_alone_ends_a_line_as_python_reads_it() {
		let setup = Setup::new();
		let folder = setup.remix(&[], &[], vec![]);
		let text = std::fs::read_to_string(folder.join("remix.toml")).unwrap();
		std::fs::write(folder.join("remix.toml"), text.replace('\n', "\r")).unwrap();
		assert!(load(&folder, None, true).is_ok());
		std::fs::write(folder.join("remix.toml"), text.replace('\n', "\r\n")).unwrap();
		assert!(load(&folder, None, true).is_ok());
	}

	#[test]
	fn the_strict_error_lists_the_other_refusals() {
		let setup = Setup::new();
		let error = setup.refusal(&[
			("typography.contrast", json!(5)),
			("desktop.icon_size", json!(99)),
		]);
		assert_eq!(error.subject.as_deref(), Some("desktop.icon_size"));
		assert!(
			error
				.detail
				.unwrap_or_default()
				.contains("typography.contrast")
		);
	}

	#[test]
	fn needs_a_kit_without_the_feature_refuses_the_key() {
		let setup = Setup::new();
		let lacking = load_kit(&make_kit(
			&setup.next("lacking"),
			Some(&["themes-10", "typography"]),
			Some("65534646eb6c"),
		))
		.unwrap();
		let folder = setup.remix(&[("welcome.tour", json!("menu"))], &[], vec![]);
		let error = load(&folder, Some(&lacking), true).unwrap_err();
		assert_eq!(error.code, "key.unsupported");
		assert!(error.message.contains("welcome.tour") && error.message.contains("porchlight"));
		let accepted = load(&folder, Some(&setup.kit()), true).unwrap();
		assert_eq!(accepted.value("welcome.tour"), json!("menu"));
	}

	#[test]
	fn needs_are_checked_only_for_a_value_that_is_not_the_default() {
		let setup = Setup::new();
		let bare = load_kit(&make_kit(
			&setup.next("bare"),
			Some(&[]),
			Some("65534646eb6c"),
		))
		.unwrap();
		let folder = setup.remix(
			&[
				("appearance.scheme", json!("dusk")),
				("typography.contrast", json!(1400)),
			],
			&[],
			vec![],
		);
		assert_eq!(
			load(&folder, Some(&bare), true)
				.unwrap()
				.value("appearance.scheme"),
			json!("dusk")
		);
		let message = |key: &'static str, value: Value| {
			let folder = setup.remix(&[(key, value)], &[], vec![]);
			load(&folder, Some(&bare), true).unwrap_err().message
		};
		assert!(message("appearance.scheme", json!("ember")).contains("themes-10"));
		assert!(message("typography.contrast", json!(1500)).contains("typography"));
		assert!(!message("wallpapers.default", json!("Dusk")).contains("ui-font"));
	}

	#[test]
	fn without_a_kit_needs_are_unchecked_and_defaults_apply() {
		let setup = Setup::new();
		let folder = setup.remix(
			&[
				("welcome.tour", json!("menu")),
				("appearance.scheme", json!("ember")),
			],
			&[],
			vec![],
		);
		let resolved = load(&folder, None, true).unwrap();
		assert_eq!(
			resolved.unchecked_needs,
			[
				json!({"key": "appearance.scheme", "needs": ["themes-10"]}),
				json!({"key": "welcome.tour", "needs": ["porchlight"]}),
			]
		);
		assert!(resolved.value("boot.media_title").is_null());
		assert_eq!(resolved.value("iso.volume"), json!("Afterglow"));
	}

	#[test]
	fn the_kit_supplies_the_boot_names_and_they_pass_their_own_rule() {
		let setup = Setup::new();
		let folder = setup.remix(&[], &[], vec![]);
		let resolved = load(&folder, Some(&setup.kit()), true).unwrap();
		assert_eq!(
			resolved.value("boot.media_title"),
			json!("ReactOS (Afterglow) Boot Media")
		);
		assert_eq!(
			resolved.value("boot.setup_name"),
			json!("ReactOS (Afterglow) Setup (Text Mode)")
		);
		for key in ["boot.media_title", "boot.setup_name", "boot.live_name"] {
			let spec = schema::schema().scalar(key).unwrap();
			let value = resolved.value(key);
			if let Some(text) = value.as_str() {
				assert!(
					check_value(&Check::of(spec), &toml::Value::String(text.into()), &folder)
						.is_ok(),
					"{key}"
				);
			}
		}
		assert_eq!(resolved.changed().len(), 1); // only the title, which has no default
	}

	#[test]
	fn public_and_commercial_need_a_fork_commit() {
		let setup = Setup::new();
		let private = load_kit(&make_kit(&setup.next("nocommit"), None, None)).unwrap();
		for distribution in ["public", "commercial"] {
			let folder = setup.remix(&[("remix.distribution", json!(distribution))], &[], vec![]);
			let error = load(&folder, Some(&private), true).unwrap_err();
			assert_eq!(error.code, "key.unsupported");
			assert!(error.message.contains("fork commit"));
		}
		let folder = setup.remix(&[("remix.distribution", json!("commercial"))], &[], vec![]);
		assert_eq!(
			load(&folder, Some(&setup.kit()), true)
				.unwrap()
				.value("remix.distribution"),
			json!("commercial")
		);
		let folder = setup.remix(&[("remix.distribution", json!("public"))], &[], vec![]);
		assert_eq!(
			load(&folder, None, true).unwrap().unchecked_needs,
			[json!({"key": "remix.distribution", "needs": ["fork-commit"]})]
		);
		let plain = setup.remix(&[], &[], vec![]);
		assert_eq!(
			load(&plain, Some(&private), true)
				.unwrap()
				.value("remix.distribution"),
			json!("private")
		);
	}

	#[test]
	fn adwaita_is_refused_even_with_the_feature() {
		let setup = Setup::new();
		assert!(
			setup
				.refusal(&[("typography.ui_face", json!("adwaita-sans"))])
				.message
				.contains("Adwaita")
		);
	}

	#[test]
	fn a_test_only_key_is_accepted_on_a_private_iso_remix() {
		let setup = Setup::new();
		let folder = setup.remix(
			&[
				("install.computer_name", json!("TEST")),
				("install.time_zone", json!("UTC")),
			],
			&[],
			vec![],
		);
		let resolved = load(&folder, Some(&setup.kit()), true).unwrap();
		let words = resolved
			.changed()
			.into_iter()
			.find(|change| change.key == "install.computer_name")
			.unwrap()
			.words;
		assert!(words.starts_with("Test boot only"));
		assert_eq!(resolved.value("remix.target"), json!("iso"));
	}

	#[test]
	fn a_test_only_key_on_a_published_remix_is_refused() {
		for distribution in ["public", "commercial"] {
			let setup = Setup::new();
			let error = setup.refusal(&[
				("install.locale", json!("en-CA")),
				("remix.distribution", json!(distribution)),
			]);
			assert_eq!(error.subject.as_deref(), Some("install.locale"));
			assert_eq!(error.code, "key.unsupported");
			assert!(error.message.contains("test install"));
		}
	}

	#[test]
	fn image_keys_need_the_v86_target() {
		let setup = Setup::new();
		let error = setup.refusal(&[("image.level", json!(5))]);
		assert_eq!(error.code, "key.unsupported");
		assert!(error.message.contains("remix.target = \"v86\""));
		let folder = setup.remix(
			&[("remix.target", json!("v86")), ("image.level", json!(5))],
			&[],
			vec![],
		);
		assert_eq!(
			load(&folder, Some(&setup.kit()), true)
				.unwrap()
				.value("image.level"),
			json!(5)
		);
		assert!(
			setup
				.refusal(&[
					("remix.target", json!("v86")),
					("image.size_mib", json!(300)),
					("image.chunk", json!(8_388_608 * 4)),
				])
				.message
				.contains("divide")
		);
	}

	#[test]
	fn wallpapers_default_must_name_a_wallpaper_the_kit_or_an_extra_has() {
		let setup = Setup::new();
		assert!(
			setup
				.refusal(&[("wallpapers.default", json!("Nowhere"))])
				.message
				.contains("Nowhere")
		);
		let folder = setup.remix(
			&[("wallpapers.default", json!("lake"))],
			&[(
				"wallpapers.extra",
				vec![json!({"source": "wallpapers/lake.bmp", "name": "Lake"})],
			)],
			vec![("wallpapers/lake.bmp", bmp(2, 2, 24))],
		);
		assert_eq!(
			load(&folder, Some(&setup.kit()), true)
				.unwrap()
				.value("wallpapers.default"),
			json!("lake")
		);
	}

	#[test]
	fn sources_include_must_name_sources_the_kit_lists() {
		let setup = Setup::new();
		let kit_dir = make_kit(&setup.next("withsources"), None, Some("65534646eb6c"));
		std::fs::write(
			kit_dir.join("sources.json"),
			r#"{"schema": 1, "sources": [{"id": "reactos", "url": "u", "sha256": null, "size": null}]}"#,
		)
		.unwrap();
		let loaded = load_kit(&kit_dir).unwrap();
		let folder = setup.remix(&[("sources.include", json!(["wine"]))], &[], vec![]);
		assert!(
			load(&folder, Some(&loaded), true)
				.unwrap_err()
				.message
				.contains("wine")
		);
		let folder = setup.remix(&[("sources.include", json!(["reactos"]))], &[], vec![]);
		assert_eq!(
			load(&folder, Some(&loaded), true)
				.unwrap()
				.value("sources.include"),
			json!(["reactos"])
		);
	}

	#[test]
	fn the_kit_is_checked_against_the_recipe() {
		let setup = Setup::new();
		let other = make_kit(&setup.next("otherkit"), None, Some("65534646eb6c"));
		let mut info: Value =
			serde_json::from_slice(&std::fs::read(other.join("kit.json")).unwrap()).unwrap();
		info["kind"] = json!("rl-disc");
		std::fs::write(other.join("kit.json"), info.to_string()).unwrap();
		let folder = setup.remix(&[], &[], vec![]);
		assert_eq!(
			load(&folder, Some(&load_kit(&other).unwrap()), true)
				.unwrap_err()
				.code,
			"base.kind"
		);
		info["kind"] = json!("afterglow-fork");
		info["iso"]["sha256"] = json!("0".repeat(64));
		std::fs::write(other.join("kit.json"), info.to_string()).unwrap();
		assert_eq!(
			load(&folder, Some(&load_kit(&other).unwrap()), true)
				.unwrap_err()
				.code,
			"base.mismatch"
		);
	}

	/// Writes `members` as a USTAR archive: a header, the data padded to a block, and two empty blocks.
	fn write_tar(path: &Path, members: &[(&str, &[u8])]) {
		let file = std::fs::File::create(path).unwrap();
		let mut builder = tar::Builder::new(file);
		for (name, data) in members {
			let mut header = tar::Header::new_gnu();
			header.set_size(data.len() as u64);
			header.set_mode(0o644);
			header.set_cksum();
			builder.append_data(&mut header, name, *data).unwrap();
		}
		builder.finish().unwrap();
	}

	#[test]
	fn a_kit_may_be_a_tar() {
		let setup = Setup::new();
		let unpacked = make_kit(&setup.next("unpacked"), None, Some("65534646eb6c"));
		let tar_path = setup.root.path().join("kit.tar");
		let kit_json = std::fs::read(unpacked.join("kit.json")).unwrap();
		let base_json = std::fs::read(unpacked.join("base.json")).unwrap();
		write_tar(
			&tar_path,
			&[("./kit.json", &kit_json), ("base.json", &base_json)],
		);
		let loaded = load_kit(&tar_path).unwrap();
		assert_eq!(loaded.kind, "afterglow-fork");
		assert!(loaded.features.contains("porchlight"));
		assert_eq!(loaded.sha256.len(), 64);
		assert_eq!(
			load_kit(&setup.root.path().join("missing"))
				.unwrap_err()
				.code,
			"file.missing"
		);
		let text = setup.root.path().join("notes.txt");
		std::fs::write(&text, "not a tar").unwrap();
		assert_eq!(load_kit(&text).unwrap_err().code, "file.missing");
	}

	#[test]
	fn a_kit_folder_without_its_files_is_a_mismatch() {
		let setup = Setup::new();
		let folder = setup.next("empty");
		std::fs::create_dir_all(&folder).unwrap();
		let error = load_kit(&folder).unwrap_err();
		assert_eq!(error.code, "kit.mismatch");
		assert!(error.message.contains("has no kit.json"));
	}

	// The array tables.

	#[test]
	fn shortcuts_resolve_with_their_defaults() {
		let setup = Setup::new();
		let folder = setup.remix(
			&[],
			&[(
				"shortcuts",
				vec![json!({"name": "Quill", "target": "C:\\Quill\\Q.EXE"})],
			)],
			vec![],
		);
		let row = load(&folder, Some(&setup.kit()), true)
			.unwrap()
			.tables("shortcuts")[0]
			.clone();
		assert_eq!(row["place"], "desktop");
		assert_eq!(row["arguments"], "");
		assert_eq!(row["icon_index"], 0);
	}

	#[test]
	fn a_bad_table_row_is_refused_naming_the_field() {
		let cases: Vec<(&str, Value, &str)> = vec![
			("shortcuts", json!({"name": "Quill"}), "target"),
			(
				"shortcuts",
				json!({"name": "Q", "target": "x", "place": "dock"}),
				"place",
			),
			(
				"shortcuts",
				json!({"name": "Q", "target": "x", "colour": "red"}),
				"colour",
			),
			("shortcuts", json!({"name": "a/b", "target": "x"}), "name"),
			(
				"shortcuts",
				json!({"name": "Q", "target": "x", "folder": "Tools"}),
				"folder",
			),
			(
				"files",
				json!({"source": "files/a.txt", "destination": "D:\\a.txt"}),
				"destination",
			),
			(
				"files",
				json!({"source": "files/a.txt", "destination": "C:\\a\\..\\b.txt"}),
				"destination",
			),
			(
				"files",
				json!({"source": "files/a.txt", "destination": "Sam\\a.txt"}),
				"destination",
			),
			(
				"files",
				json!({"source": "files/a.txt", "destination": "Sam/a.txt"}),
				"destination",
			),
			(
				"files",
				json!({"source": "files/a.txt", "destination": "\\\\server\\share\\a.txt"}),
				"destination",
			),
			(
				"files",
				json!({"source": "files/missing.txt", "destination": "C:\\a.txt"}),
				"source",
			),
			(
				"files",
				json!({"source": "files/../disc.iso", "destination": "C:\\a.txt"}),
				"source",
			),
			(
				"files",
				json!({"source": "/etc/passwd", "destination": "C:\\a.txt"}),
				"source",
			),
			("startup", json!({"name": "Q"}), "command"),
			("components", json!({"id": "Quill Two"}), "id"),
			(
				"components",
				json!({"id": "q", "licence_files": ["licences/none"]}),
				"licence_files",
			),
			(
				"wallpapers.extra",
				json!({"source": "wallpapers/pic.bmp"}),
				"source",
			),
		];
		for (table, row, field) in cases {
			let setup = Setup::new();
			let folder = setup.remix(
				&[],
				&[(table, vec![row.clone()])],
				vec![
					("files/a.txt", b"a".to_vec()),
					(
						"wallpapers/pic.bmp",
						[b"BM".to_vec(), vec![0u8; 60]].concat(),
					),
				],
			);
			let error = load(&folder, Some(&setup.kit()), true).unwrap_err();
			assert!(
				error.message.contains(&format!("{table}[0].{field}")),
				"{row}: {}",
				error.message
			);
		}
	}

	#[test]
	fn a_wallpaper_must_be_a_24_bit_bmp() {
		for (data, why) in [(bmp(2, 2, 32), "BMP"), (b"hello".to_vec(), "BMP")] {
			let setup = Setup::new();
			let folder = setup.remix(
				&[],
				&[(
					"wallpapers.extra",
					vec![json!({"source": "wallpapers/w.bmp"})],
				)],
				vec![("wallpapers/w.bmp", data)],
			);
			let error = load(&folder, Some(&setup.kit()), true).unwrap_err();
			assert!(
				error.message.contains("wallpapers.extra[0].source") && error.message.contains(why)
			);
		}
		let setup = Setup::new();
		let folder = setup.remix(
			&[],
			&[(
				"wallpapers.extra",
				vec![json!({"source": "wallpapers/w.bmp"})],
			)],
			vec![("wallpapers/w.bmp", bmp(2, 2, 24))],
		);
		let resolved = load(&folder, Some(&setup.kit()), true).unwrap();
		assert_eq!(resolved.tables("wallpapers.extra")[0]["name"], "w");
	}

	#[test]
	fn rows_must_be_unique() {
		let setup = Setup::new();
		let folder = setup.remix(
			&[],
			&[("components", vec![json!({"id": "q"}), json!({"id": "Q"})])],
			vec![],
		);
		assert!(
			load(&folder, Some(&setup.kit()), true)
				.unwrap_err()
				.message
				.contains("components[1]")
		);
		let folder = setup.remix(&[], &[], vec![]);
		let mut text = std::fs::read_to_string(folder.join("remix.toml")).unwrap();
		text.push_str("\n[shortcuts]\nname = \"x\"\n");
		std::fs::write(folder.join("remix.toml"), text).unwrap();
		let resolved = load(&folder, Some(&setup.kit()), false).unwrap();
		assert!(
			resolved.refused[0]
				.message
				.contains("must be written as an array")
		);
	}

	#[test]
	fn files_say_how_they_are_installed() {
		let setup = Setup::new();
		let rows = vec![
			json!({"source": "files/a.txt", "destination": "C:\\ReactOS\\a.txt"}),
			json!({"source": "files/b.txt", "destination": "C:\\Quill\\b.txt"}),
		];
		let folder = setup.remix(
			&[],
			&[("files", rows)],
			vec![
				("files/a.txt", b"a".to_vec()),
				("files/b.txt", b"b".to_vec()),
			],
		);
		let resolved = load(&folder, Some(&setup.kit()), true).unwrap();
		let change = resolved
			.changed()
			.into_iter()
			.find(|c| c.key == "files")
			.unwrap();
		assert_eq!(change.where_, "remix.cab and first logon");
		assert!(change.words.contains("Setup copies 1"));
		assert_eq!(schema::files_how("c:\\reactos\\system32\\x.dll"), "cabinet");
		assert_eq!(schema::files_how("C:\\Quill\\x"), "first-logon");
	}

	// The trim resolution the recipe and the lock need.

	fn trim_kit(features: Option<&[&str]>, rows: &[(&str, i64)]) -> Kit {
		let features: BTreeSet<String> = features
			.unwrap_or(&ALL_FEATURES)
			.iter()
			.map(|name| name.to_string())
			.collect();
		Kit {
			kind: "afterglow-fork".into(),
			features,
			iso: json!({}),
			fork_commit: None,
			base: json!({"dir_ids": {"1": "", "2": "system32", "4": "Fonts"}, "wallpapers": [], "themes": []}),
			sha256: String::new(),
			sources: None,
			cab_tree: Some(
				json!({"files": rows.iter().map(|(name, dir)| json!({"name": name, "dir_id": dir})).collect::<Vec<_>>()}),
			),
		}
	}

	fn inputs(
		profile: &str,
		remove: &[&str],
		keep: &[&str],
		files: &[&str],
		tour: &str,
		target: &str,
	) -> trim::Inputs {
		let list = |items: &[&str]| items.iter().map(|item| item.to_string()).collect();
		trim::Inputs {
			profile: profile.into(),
			remove: list(remove),
			keep: list(keep),
			files: list(files),
			tour: tour.into(),
			target: target.into(),
		}
	}

	fn v86(profile: &str, remove: &[&str], keep: &[&str], tour: &str) -> BTreeSet<String> {
		trim::select(
			&inputs(profile, remove, keep, &[], tour, "v86"),
			Some(&trim_kit(None, &[])),
		)
		.unwrap()
		.groups
		.into_iter()
		.collect()
	}

	fn compact() -> BTreeSet<String> {
		schema::schema()
			.trim
			.profile("compact")
			.unwrap()
			.groups
			.iter()
			.cloned()
			.collect()
	}

	fn set(items: &[&str]) -> BTreeSet<String> {
		items.iter().map(|item| item.to_string()).collect()
	}

	#[test]
	fn full_removes_nothing_and_compact_removes_its_groups_on_v86() {
		let kit = trim_kit(None, &[]);
		assert!(
			!trim::select(
				&inputs("full", &[], &[], &[], "autostart", "v86"),
				Some(&kit)
			)
			.unwrap()
			.any()
		);
		assert_eq!(v86("compact", &[], &[], "autostart"), compact());
	}

	#[test]
	fn keep_takes_a_group_out_and_remove_adds_one() {
		let mut without = compact();
		without.remove("droid");
		assert_eq!(v86("compact", &[], &["droid"], "autostart"), without);
		let mut with = compact();
		with.insert("charmap".into());
		assert_eq!(
			v86("compact", &["charmap", "droid"], &[], "autostart"),
			with
		);
		assert_eq!(
			v86("full", &["accessories"], &[], "autostart"),
			set(&["accessories"])
		);
	}

	#[test]
	fn welcome_tour_off_adds_porchlight_and_only_then() {
		assert_eq!(v86("full", &[], &[], "off"), set(&["porchlight"]));
		assert!(!v86("compact", &[], &[], "menu").contains("porchlight"));
		let mut wanted = compact();
		wanted.insert("porchlight".into());
		assert_eq!(v86("compact", &[], &[], "off"), wanted);
	}

	#[test]
	fn the_entries_are_sorted_and_stable_whatever_the_order_asked() {
		let kit = trim_kit(None, &[]);
		let pick = |remove: &[&str]| {
			trim::select(
				&inputs("compact", remove, &[], &[], "autostart", "v86"),
				Some(&kit),
			)
			.unwrap()
		};
		let (one, two) = (
			pick(&["charmap", "net-tools"]),
			pick(&["net-tools", "charmap"]),
		);
		assert_eq!(one.entries, two.entries);
		assert_eq!(one.groups, two.groups);
		let mut sorted = one.entries.clone();
		sorted.sort_by_key(|entry| (casefold(&entry.name), entry.dir_id));
		assert_eq!(one.entries, sorted);
		let keys: BTreeSet<_> = one.entries.iter().map(|entry| entry.key()).collect();
		assert_eq!(keys.len(), one.entries.len());
	}

	#[test]
	fn on_the_iso_target_gecko_and_winevdm_stay_with_a_reason() {
		let kit = trim_kit(None, &[]);
		let wanted = inputs("compact", &[], &[], &[], "autostart", "iso");
		let selection = trim::select(&wanted, Some(&kit)).unwrap();
		let mut expected = compact();
		expected.remove("gecko");
		assert_eq!(
			selection.groups.iter().cloned().collect::<BTreeSet<_>>(),
			expected
		);
		assert_eq!(selection.kept_addons, ["gecko"]);
		let words = trim::words(&wanted, Some(&kit));
		assert!(words.contains("Browser engine (Wine Gecko) stays on this disc"));
		assert!(words.contains("Setup would ask to download it"));
	}

	#[test]
	fn the_addons_switch_lifts_the_iso_rule() {
		let mut features = ALL_FEATURES.to_vec();
		features.push("addons-switch");
		let kit = trim_kit(Some(&features), &[]);
		let selection = trim::select(
			&inputs("compact", &[], &[], &[], "autostart", "iso"),
			Some(&kit),
		)
		.unwrap();
		assert!(selection.groups.contains(&"gecko".to_string()));
		assert!(selection.kept_addons.is_empty());
	}

	#[test]
	fn naming_an_addon_on_the_iso_target_is_refused() {
		let kit = trim_kit(None, &[]);
		let data = &schema::schema().trim;
		let found = trim::problems(
			&inputs("full", &["winevdm"], &[], &[], "autostart", "iso"),
			Some(&kit),
			data,
		);
		assert_eq!(
			(found[0].0.as_str(), found[0].1),
			("trim.remove", "key.unsupported")
		);
		assert!(found[0].2.contains("Setup would ask to download it"));
		assert!(
			trim::problems(
				&inputs("full", &["winevdm"], &[], &[], "autostart", "v86"),
				Some(&kit),
				data
			)
			.is_empty()
		);
	}

	#[test]
	fn keep_of_a_group_the_profile_does_not_remove_is_invalid() {
		let kit = trim_kit(None, &[]);
		let data = &schema::schema().trim;
		let found = trim::problems(
			&inputs("compact", &[], &["charmap"], &[], "autostart", "v86"),
			Some(&kit),
			data,
		);
		assert_eq!(
			(found[0].0.as_str(), found[0].1),
			("trim.keep", "key.invalid")
		);
		assert!(found[0].2.contains("charmap"));
		assert_eq!(
			trim::problems(
				&inputs("full", &[], &["droid"], &[], "autostart", "v86"),
				Some(&kit),
				data
			)[0]
			.1,
			"key.invalid"
		);
	}

	#[test]
	fn a_group_whose_kit_feature_is_missing_is_refused_by_name_and_skipped_by_a_profile() {
		let features: Vec<&str> = ALL_FEATURES
			.iter()
			.copied()
			.filter(|name| *name != "optional-droid")
			.collect();
		let kit = trim_kit(Some(&features), &[]);
		let data = &schema::schema().trim;
		assert_eq!(
			trim::problems(
				&inputs("full", &["droid"], &[], &[], "autostart", "v86"),
				Some(&kit),
				data
			)[0]
			.1,
			"key.unsupported"
		);
		let selection = trim::select(
			&inputs("compact", &[], &[], &[], "autostart", "v86"),
			Some(&kit),
		)
		.unwrap();
		assert!(!selection.groups.contains(&"droid".to_string()));
	}

	#[test]
	fn files_are_mapped_to_source_entries_and_refused_otherwise() {
		let kit = trim_kit(
			None,
			&[("telnet.exe", 2), ("explorer.exe", 1), ("georgia.ttf", 4)],
		);
		let data = &schema::schema().trim;
		let selection = trim::select(
			&inputs(
				"full",
				&[],
				&[],
				&[
					"C:\\ReactOS\\system32\\telnet.exe",
					"c:\\reactos\\Fonts\\GEORGIA.ttf",
				],
				"autostart",
				"v86",
			),
			Some(&kit),
		)
		.unwrap();
		let texts: Vec<String> = selection.entries.iter().map(|entry| entry.text()).collect();
		assert_eq!(texts, ["georgia.ttf=4", "telnet.exe=2"]);
		let unknown = trim::problems(
			&inputs(
				"full",
				&[],
				&[],
				&["C:\\ReactOS\\system32\\btrfs.sys"],
				"autostart",
				"v86",
			),
			Some(&kit),
			data,
		);
		assert_eq!(
			(unknown[0].0.as_str(), unknown[0].1),
			("trim.files", "trim.unknown")
		);
		let protected = trim::problems(
			&inputs(
				"full",
				&[],
				&[],
				&["C:\\ReactOS\\explorer.exe"],
				"autostart",
				"v86",
			),
			Some(&kit),
			data,
		);
		assert_eq!(
			(protected[0].0.as_str(), protected[0].1),
			("trim.files", "trim.protected")
		);
		let refused = trim::select(
			&inputs(
				"full",
				&[],
				&[],
				&["C:\\ReactOS\\system32\\nothing.exe"],
				"autostart",
				"v86",
			),
			Some(&kit),
		)
		.unwrap_err();
		assert_eq!(refused.code, "trim.unknown");
		assert_eq!(refused.subject.as_deref(), Some("trim.files"));
	}

	#[test]
	fn the_words_say_what_it_leaves_off_and_what_it_is_worth() {
		let kit = trim_kit(None, &[]);
		let text = trim::words(
			&inputs("compact", &[], &[], &[], "autostart", "v86"),
			Some(&kit),
		);
		assert!(
			text.starts_with("Leaves 7 groups (66 files) off the installed system: about "),
			"{text}"
		);
		assert!(
			text.contains("the published disc keeps its size because reactos.cab is unchanged")
		);
		assert!(text.contains("v86 image's parts are about"));
		assert_eq!(
			trim::words(
				&inputs("full", &[], &[], &[], "autostart", "v86"),
				Some(&kit)
			),
			"Leaves nothing off the installed system"
		);
	}

	#[test]
	fn the_megabytes_round_half_to_even_with_a_thousands_separator() {
		assert_eq!(trim::megabytes(2_500_000), "2 MB");
		assert_eq!(trim::megabytes(3_500_000), "4 MB");
		assert_eq!(trim::megabytes(1_234_567_890), "1,235 MB");
		assert_eq!(trim::megabytes(0), "0 MB");
	}

	#[test]
	fn explain_carries_the_trim_sentence_on_the_first_key_set() {
		let setup = Setup::new();
		let folder = setup.remix(
			&[
				("trim.profile", json!("compact")),
				("trim.remove", json!(["charmap"])),
				("remix.target", json!("v86")),
			],
			&[],
			vec![],
		);
		let resolved = load(&folder, Some(&setup.kit()), true).unwrap();
		let changes: BTreeMap<String, Change> = resolved
			.changed()
			.into_iter()
			.map(|change| (change.key.clone(), change))
			.collect();
		assert!(changes["trim.profile"].words.starts_with("Leaves 8 groups"));
		assert_eq!(changes["trim.remove"].words, "Also leaves off charmap");
	}

	#[test]
	fn a_recipe_without_trim_keeps_its_hash() {
		let setup = Setup::new();
		let plain = load(&setup.remix(&[], &[], vec![]), Some(&setup.kit()), true).unwrap();
		let document = plain.document(true);
		assert!(document.get("trim").is_none());
		assert!(document["remix"].get("title").is_some());
	}

	#[test]
	fn python_paths_print_the_way_str_path_does() {
		// The separator is the host's, as `str(Path)` uses it.
		let same = |path: &str| py_path(Path::new(path)).replace('\\', "/");
		assert_eq!(same("a//b/./c/"), "a/b/c");
		assert_eq!(same("./a"), "a");
		assert_eq!(same(""), ".");
	}
}
