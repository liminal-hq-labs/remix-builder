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
			let result = check_value(&Check::of(spec), value, self.folder)
				.and_then(|checked| self.row_rules(table, name, &checked).map(|()| checked));
			match result {
				Ok(checked) => {
					out.insert(name.clone(), checked);
				}
				Err(refusal) => {
					self.refuse(&label, refusal.code, refusal.reason);
					ok = false;
				}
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

	fn missing<'a>(needs: &'a [String], features: Option<&BTreeSet<String>>) -> Option<&'a String> {
		needs
			.iter()
			.find(|need| features.is_some_and(|set| !set.contains(*need)))
	}

	/// The Windows path's parts as `PureWindowsPath(path).parts[1:]` reads them.
	fn windows_parts(path: &str) -> Vec<String> {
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
		}
		text
	}
}
