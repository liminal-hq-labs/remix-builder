// The licence inventory of the fork disc: every component, its licence, its texts, its source and the paths it covers.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The licence inventory, as `inventory.py` writes it, so that every file on the disc and in `reactos.cab` belongs to exactly one
//! component (`LIC-UNKNOWN`). [`base`] builds the disc's part from the kit's trees and, when given, the fork's checkout (read with
//! `git show`, never checked out); [`with_remix`] adds the remix's own files.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use serde_json::{Map, Value, json};

use crate::core::canonical;
use crate::core::errors::EngineError;
use crate::core::hashing::sha256_file;
use crate::core::work::ensure;
use crate::disc::cab::{self, Reader};
use crate::disc::inf::{casefold, py_path, py_repr, py_repr_value};
use crate::host::process::{ToolCall, ToolRunner};
use crate::host::tools::Tools;
use crate::recipe::recipe::{Resolved, trim};

/// The inventory's schema number.
pub const SCHEMA: i64 = 1;
/// Where the cabinet's files are installed.
pub const INSTALLED: &str = "C:/ReactOS";
/// The drive the installed paths start with.
pub const INSTALLED_DRIVE: &str = "C:";
/// What the remix's files with no declared licence are listed under.
pub const UNDECLARED_GROUP: &str = "Your files (licence not declared)";
/// The kit's files the inventory reads.
pub const TREE_FILES: [&str; 5] = [
	"kit.json",
	"disc-tree.json",
	"cab-tree.json",
	"base.json",
	"sources.json",
];
const PROVENANCE: &str = "assets/afterglow/art-provenance.json";
const SAVERS: &str = "assets/afterglow/savers.toml";
const FONTS: &str = "assets/afterglow/fonts.toml";
const OPTIONAL: &str = "assets/afterglow/optional.toml";
const APPS_FILE: &str = "assets/afterglow/apps.toml";
const EXACT: i32 = 2;
const SINGLE: i32 = 1;
const DEEP: i32 = 0;
/// A path found by name or hash is the most specific there is.
const FOUND: i32 = 3;

/// The component table, valid for the proxy disc, shipped with the engine until WP-RMX-R9 moves it.
const TABLE: &str = include_str!("../../../../engine/src/remix_engine/data/fork-components.toml");

/// The tools the inventory reads the fork's checkout with.
pub struct Git<'a> {
	/// Finds `git`.
	pub tools: &'a Tools,
	/// Runs it.
	pub runner: &'a dyn ToolRunner,
}

fn mismatch(message: impl Into<String>, subject: impl Into<String>) -> EngineError {
	EngineError::new("kit.mismatch", message).with_subject(subject)
}

/// Python's truthiness of a JSON value.
pub fn truthy(value: &Value) -> bool {
	match value {
		Value::Null => false,
		Value::Bool(flag) => *flag,
		Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0),
		Value::String(text) => !text.is_empty(),
		Value::Array(items) => !items.is_empty(),
		Value::Object(map) => !map.is_empty(),
	}
}

/// `dict.get(key, default)`.
fn get_or(map: &Value, key: &str, default: Value) -> Value {
	map.get(key).cloned().unwrap_or(default)
}

/// `dict.get(key) or default`.
fn get_truthy(map: &Value, key: &str, default: Value) -> Value {
	match map.get(key) {
		Some(value) if truthy(value) => value.clone(),
		_ => default,
	}
}

fn text_of(value: &Value) -> String {
	value.as_str().unwrap_or("").to_string()
}

fn list_of(value: &Value) -> Vec<String> {
	value
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(|item| item.as_str().map(str::to_string))
		.collect()
}

// ---- the kit's files ---------------------------------------------------------------------------------------------------------------

/// The kit's `kit.json`, `disc-tree.json` and `cab-tree.json` (those present) from a folder or a `KIT.tar`.
pub fn read_kit(kit: &Path) -> Result<BTreeMap<String, Vec<u8>>, EngineError> {
	let bad = || {
		EngineError::new(
			"file.missing",
			format!("the kit {} is not a folder or a tar file", py_path(kit)),
		)
		.with_subject(py_path(kit))
	};
	let mut found = BTreeMap::new();
	if kit.is_dir() {
		for name in TREE_FILES {
			let file = kit.join(name);
			if file.is_file() {
				found.insert(name.to_string(), std::fs::read(&file).map_err(|_| bad())?);
			}
		}
		return Ok(found);
	}
	if !kit.is_file() {
		return Err(bad());
	}
	let file = std::fs::File::open(kit).map_err(|_| bad())?;
	let mut archive = tar::Archive::new(file);
	let entries = archive.entries().map_err(|_| bad())?;
	let mut any = false;
	for entry in entries {
		let mut entry = entry.map_err(|_| bad())?;
		any = true;
		let name = entry
			.path()
			.map_err(|_| bad())?
			.to_string_lossy()
			.into_owned();
		let name = name.strip_prefix("./").unwrap_or(&name).to_string();
		if TREE_FILES.contains(&name.as_str()) && entry.header().entry_type().is_file() {
			let mut bytes = Vec::new();
			std::io::Read::read_to_end(&mut entry, &mut bytes).map_err(|_| bad())?;
			found.insert(name, bytes);
		}
	}
	if !any {
		return Err(bad());
	}
	Ok(found)
}

fn json_of(
	files: &BTreeMap<String, Vec<u8>>,
	name: &str,
	kit: &Path,
) -> Result<Value, EngineError> {
	let Some(bytes) = files.get(name) else {
		return Err(mismatch(
			format!("the kit {} has no {name}", py_path(kit)),
			py_path(kit),
		));
	};
	serde_json::from_slice(bytes).map_err(|error| {
		mismatch(
			format!(
				"the kit {} holds a {name} that is not JSON: {error}",
				py_path(kit)
			),
			py_path(kit),
		)
	})
}

// ---- the cabinet listing (until the kit writes cab-tree.json itself) ----------------------------------------------------------------

/// `cab-tree.json` for a cabinet and its sibling `reactos.inf`: `cabextract -l` for the listing, one `cabextract -p` stream split by
/// size for the hashes (so nothing is extracted), the directories from the INF. Cached in the work folder by the cabinet's SHA-256.
pub fn cab_tree(
	reader: &Reader<'_>,
	cabinet: &Path,
	inf: &[u8],
	work: &Path,
) -> Result<Value, EngineError> {
	if reader.tools.find(cab::READER).is_none() {
		return Err(EngineError::new(
			"tool.missing",
			format!("{} is not installed; it lists the cabinet", cab::READER),
		)
		.with_subject(cab::READER));
	}
	let io = |error: std::io::Error| {
		EngineError::new(
			"folder.unsafe",
			format!("the work folder cannot be used: {error}"),
		)
	};
	let digest = sha256_file(cabinet).map_err(|error| {
		mismatch(
			format!("{} cannot be read: {error}", py_path(cabinet)),
			py_path(cabinet),
		)
	})?;
	let cache = ensure(work, &["extract", &digest])
		.map_err(io)?
		.join("cab-tree.json");
	if let Ok(text) = std::fs::read(&cache)
		&& let Ok(document) = serde_json::from_slice::<Value>(&text)
	{
		return Ok(document);
	}
	let stored = cab::members(reader, cabinet)?;
	let (rows, _) = cab::inf_rows(inf)?;
	let name = cabinet
		.file_name()
		.map(|name| name.to_string_lossy().into_owned())
		.unwrap_or_default();
	if stored
		.iter()
		.map(|(name, _)| name)
		.ne(rows.iter().map(|(name, _)| name))
	{
		return Err(mismatch(
			format!("{name} and its reactos.inf list different files"),
			py_path(cabinet),
		));
	}
	// The same stream split by size as `cab::tree_document`, with the order of the rows as listed.
	let document = cab::tree_document(reader, cabinet, inf, "i386/reactos.cab", Some(&digest))?;
	std::fs::write(&cache, canonical::dumps_bytes(&document, false)).map_err(io)?;
	Ok(document)
}

// ---- globs -------------------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
	Literal(char),
	One,
	Star,
	Deep,
}

fn fold(c: char) -> char {
	c.to_lowercase().next().unwrap_or(c)
}

/// A glob over disc paths: `*` stays inside a folder, `**` crosses folders, `?` is one character, and case is ignored.
#[derive(Debug, Clone)]
pub struct Glob {
	tokens: Vec<Token>,
	rank: (i32, usize),
}

impl Glob {
	/// Reads a pattern.
	pub fn new(pattern: &str) -> Self {
		let chars: Vec<char> = pattern.chars().collect();
		let mut tokens = Vec::new();
		let mut at = 0;
		while at < chars.len() {
			if chars[at] == '*' && chars.get(at + 1) == Some(&'*') {
				tokens.push(Token::Deep);
				at += 2;
				continue;
			}
			tokens.push(match chars[at] {
				'*' => Token::Star,
				'?' => Token::One,
				other => Token::Literal(fold(other)),
			});
			at += 1;
		}
		let literal = pattern.chars().filter(|c| *c != '*' && *c != '?').count();
		let rank = if !pattern.contains('*') && !pattern.contains('?') {
			(EXACT, literal)
		} else if pattern.contains("**") {
			(DEEP, literal)
		} else {
			(SINGLE, literal)
		};
		Self { tokens, rank }
	}

	/// How specific the glob is: no wildcard beats `*` only beats `**`, then the longer literal text wins.
	pub fn rank(&self) -> (i32, usize) {
		self.rank
	}

	/// Whether the glob covers the whole path.
	pub fn matches(&self, path: &str) -> bool {
		// The literal text at each end settles most paths without the wildcards being looked at.
		let lead = self
			.tokens
			.iter()
			.take_while(|token| matches!(token, Token::Literal(_)))
			.count();
		let mut chars = path.chars();
		for token in &self.tokens[..lead] {
			let Token::Literal(want) = token else {
				return false;
			};
			if chars.next().is_none_or(|c| fold(c) != *want) {
				return false;
			}
		}
		let middle = &self.tokens[lead..];
		let rest: Vec<char> = chars.collect();
		if middle.is_empty() {
			return rest.is_empty();
		}
		let tail = middle
			.iter()
			.rev()
			.take_while(|token| matches!(token, Token::Literal(_)))
			.count();
		if rest.len() < tail {
			return false;
		}
		let split = rest.len() - tail;
		for (token, c) in middle[middle.len() - tail..].iter().zip(&rest[split..]) {
			let Token::Literal(want) = token else {
				return false;
			};
			if fold(*c) != *want {
				return false;
			}
		}
		wildcards(&middle[..middle.len() - tail], &rest[..split])
	}
}

/// Whether the tokens cover all the characters.
fn wildcards(tokens: &[Token], chars: &[char]) -> bool {
	let mut row = vec![false; chars.len() + 1];
	let mut next = vec![false; chars.len() + 1];
	row[0] = true;
	for token in tokens {
		match token {
			Token::Literal(want) => {
				next[0] = false;
				for at in 0..chars.len() {
					next[at + 1] = row[at] && fold(chars[at]) == *want;
				}
			}
			Token::One => {
				next[0] = false;
				for at in 0..chars.len() {
					next[at + 1] = row[at] && chars[at] != '/';
				}
			}
			Token::Star => {
				for at in 0..=chars.len() {
					next[at] = row[at] || (at > 0 && next[at - 1] && chars[at - 1] != '/');
				}
			}
			Token::Deep => {
				let mut open = false;
				for at in 0..=chars.len() {
					open = open || row[at];
					next[at] = open;
				}
			}
		}
		std::mem::swap(&mut row, &mut next);
	}
	row[chars.len()]
}

/// Whether a glob covers a path: `*` stays inside a folder, `**` crosses folders, case is ignored.
pub fn matches(pattern: &str, path: &str) -> bool {
	Glob::new(pattern).matches(path)
}

fn globs(component: &Value) -> Vec<Glob> {
	list_of(&component["paths"])
		.iter()
		.map(|pattern| Glob::new(pattern))
		.collect()
}

/// The best rank among the component's globs that cover the path, or `None`.
fn score(globs: &[Glob], path: &str) -> Option<(i32, usize)> {
	globs
		.iter()
		.filter(|glob| glob.matches(path))
		.map(Glob::rank)
		.max()
}

// ---- the trees as paths ------------------------------------------------------------------------------------------------------------

/// A `cab-tree.json` entry's installed path: `C:/ReactOS/` plus its directory and name.
pub fn installed_path(entry: &Value) -> String {
	[INSTALLED, &text_of(&entry["dir"]), &text_of(&entry["name"])]
		.iter()
		.filter(|part| !part.is_empty())
		.copied()
		.collect::<Vec<_>>()
		.join("/")
}

/// Every `(path, sha256)` the inventory must cover: the disc's files, then the cabinet's as installed paths.
fn all_paths(disc_tree: &Value, cab_tree_doc: &Value) -> Vec<(String, String)> {
	let rows = |value: &Value| value["files"].as_array().cloned().unwrap_or_default();
	let mut every: Vec<(String, String)> = rows(disc_tree)
		.iter()
		.map(|entry| (text_of(&entry["path"]), text_of(&entry["sha256"])))
		.collect();
	every.extend(
		rows(cab_tree_doc)
			.iter()
			.map(|entry| (installed_path(entry), text_of(&entry["sha256"]))),
	);
	every
}

// ---- the table and the checkout ----------------------------------------------------------------------------------------------------

/// `data/fork-components.toml`, the table valid for the proxy disc.
pub fn load_table() -> Value {
	toml::from_str(TABLE).expect("the component table the engine ships is valid")
}

fn git_show(
	git: &Git<'_>,
	fork: &Path,
	commit: &str,
	path: &str,
	required: bool,
) -> Result<Option<Vec<u8>>, EngineError> {
	let Some(found) = git.tools.find("git") else {
		return Err(EngineError::new(
			"tool.missing",
			"git is not installed; it reads the fork's checkout",
		)
		.with_subject("git"));
	};
	let call = ToolCall::new(
		found.path,
		[
			"-C".into(),
			fork.as_os_str().to_owned(),
			"show".into(),
			format!("{commit}:{path}").into(),
		],
	);
	let output = git.runner.run(&call);
	match output {
		Ok(output) if output.code == Some(0) => Ok(Some(output.stdout)),
		_ if required => Err(mismatch(
			format!(
				"the fork checkout {} has no {path} at {commit}",
				py_path(fork)
			),
			path,
		)),
		_ => Ok(None),
	}
}

/// The fork's README at `commit`, as the kit checks the disc's against.
pub fn fork_file(
	git: &Git<'_>,
	fork: &Path,
	commit: &str,
	path: &str,
) -> Result<Vec<u8>, EngineError> {
	Ok(git_show(git, fork, commit, path, true)?.unwrap_or_default())
}

fn parsed_json(bytes: &[u8], path: &str, commit: &str) -> Result<Value, EngineError> {
	serde_json::from_slice(bytes)
		.map_err(|error| mismatch(format!("{path} at {commit} is not JSON: {error}"), path))
}

fn parsed_toml(bytes: &[u8], path: &str, commit: &str) -> Result<Value, EngineError> {
	let bad = |error: String| mismatch(format!("{path} at {commit} cannot be read: {error}"), path);
	let text = std::str::from_utf8(bytes).map_err(|error| bad(error.to_string()))?;
	toml::from_str::<Value>(text).map_err(|error| bad(error.to_string()))
}

/// The value at `key` of a table of the fork's, or the error that names the missing key.
fn need<'a>(
	value: &'a Value,
	keys: &[&str],
	path: &str,
	commit: &str,
) -> Result<&'a Value, EngineError> {
	let mut node = value;
	for key in keys {
		node = node.get(*key).ok_or_else(|| {
			mismatch(
				format!("{path} at {commit} has no {}", keys.join(".")),
				path,
			)
		})?;
	}
	Ok(node)
}

fn sorted_strings(mut items: Vec<String>) -> Value {
	items.sort();
	json!(items)
}

/// Replaces the table's pins and file lists with what the fork says at the kit's commit.
fn from_checkout(
	raws: &mut BTreeMap<String, Map<String, Value>>,
	git: &Git<'_>,
	fork: &Path,
	commit: &str,
) -> Result<(), EngineError> {
	let read = |path: &str, required: bool| git_show(git, fork, commit, path, required);
	let component =
		|raws: &mut BTreeMap<String, Map<String, Value>>, id: &str| -> Result<(), EngineError> {
			if raws.contains_key(id) {
				Ok(())
			} else {
				Err(mismatch(format!("the component table has no {id}"), id))
			}
		};
	let provenance = parsed_json(
		&read(PROVENANCE, true)?.unwrap_or_default(),
		PROVENANCE,
		commit,
	)?;
	component(raws, "afterglow-themes")?;
	let files: Vec<Value> = need(&provenance, &["files"], PROVENANCE, commit)
		.map(|value| value.as_array().cloned().unwrap_or_default())
		.unwrap_or_default();
	let themes = raws.get_mut("afterglow-themes").expect("checked");
	themes.insert(
		"commit".into(),
		need(&provenance, &["source", "commit"], PROVENANCE, commit)?.clone(),
	);
	themes.insert(
		"repository".into(),
		need(&provenance, &["source", "repo"], PROVENANCE, commit)?.clone(),
	);
	let unique = |key: &str| -> Result<Vec<String>, EngineError> {
		let mut seen = BTreeSet::new();
		for entry in &files {
			seen.insert(text_of(need(entry, &[key], PROVENANCE, commit)?));
		}
		Ok(seen.into_iter().collect())
	};
	themes.insert("match_sha256".into(), json!(unique("sha256")?));
	themes.insert("module_licences".into(), json!(unique("module_licence")?));

	let savers = parsed_toml(&read(SAVERS, true)?.unwrap_or_default(), SAVERS, commit)?;
	component(raws, "afterglow-savers")?;
	let saver_names: Vec<String> = savers
		.get("file")
		.and_then(Value::as_array)
		.into_iter()
		.flatten()
		.map(|entry| need(entry, &["name"], SAVERS, commit).map(text_of))
		.collect::<Result<_, _>>()?;
	let entry = raws.get_mut("afterglow-savers").expect("checked");
	entry.insert(
		"commit".into(),
		need(&savers, &["source", "commit"], SAVERS, commit)?.clone(),
	);
	entry.insert(
		"repository".into(),
		need(&savers, &["source", "repo"], SAVERS, commit)?.clone(),
	);
	entry.insert("match_names".into(), sorted_strings(saver_names));

	let fonts = parsed_toml(&read(FONTS, true)?.unwrap_or_default(), FONTS, commit)?;
	component(raws, "afterglow-ui-font")?;
	let font_names: Vec<String> = fonts
		.get("font")
		.and_then(Value::as_array)
		.into_iter()
		.flatten()
		.map(|entry| {
			need(entry, &["file"], FONTS, commit)
				.map(|file| text_of(file).rsplit('/').next().unwrap_or("").to_string())
		})
		.collect::<Result<_, _>>()?;
	let font = raws.get_mut("afterglow-ui-font").expect("checked");
	font.insert("match_names".into(), sorted_strings(font_names));
	font.insert(
		"source".into(),
		need(&fonts, &["source", "url"], FONTS, commit)?.clone(),
	);
	let version = need(&fonts, &["source", "version"], FONTS, commit)?;
	font.insert(
		"version".into(),
		json!(format!("Selawik {}, scaled and renamed", py_str(version))),
	);

	let optional = parsed_toml(&read(OPTIONAL, true)?.unwrap_or_default(), OPTIONAL, commit)?;
	let mut by_name: HashMap<String, Value> = HashMap::new();
	for entry in optional
		.get("file")
		.and_then(Value::as_array)
		.into_iter()
		.flatten()
	{
		by_name.insert(
			text_of(need(entry, &["name"], OPTIONAL, commit)?),
			entry.clone(),
		);
	}
	for (id, name) in [
		("wine-gecko", "wine_gecko-2.40-x86.msi"),
		("winevdm", "winevdm_setup.exe"),
		("droid", "DroidSansFallback.ttf"),
	] {
		if let Some(entry) = by_name.get(name) {
			component(raws, id)?;
			raws.get_mut(id).expect("checked").insert(
				"source".into(),
				need(entry, &["source"], OPTIONAL, commit)?.clone(),
			);
		}
	}

	if let Some(bytes) = read(APPS_FILE, false)?
		&& !bytes.is_empty()
	{
		let apps = parsed_toml(&bytes, APPS_FILE, commit)?;
		for (source, id) in [
			("porchlight", "afterglow-porchlight"),
			("afterfetch", "afterfetch"),
		] {
			let Some(pin) = apps.get("source").and_then(|sources| sources.get(source)) else {
				continue;
			};
			component(raws, id)?;
			let mut names: BTreeSet<String> = BTreeSet::new();
			for entry in apps
				.get("file")
				.and_then(Value::as_array)
				.into_iter()
				.flatten()
			{
				if text_of(need(entry, &["source"], APPS_FILE, commit)?) == source {
					names.insert(text_of(need(entry, &["name"], APPS_FILE, commit)?));
				}
			}
			let entry = raws.get_mut(id).expect("checked");
			names.extend(list_of(entry.get("match_names").unwrap_or(&Value::Null)));
			entry.insert(
				"commit".into(),
				need(pin, &["commit"], APPS_FILE, commit)?.clone(),
			);
			entry.insert(
				"repository".into(),
				need(pin, &["repo"], APPS_FILE, commit)?.clone(),
			);
			entry.insert(
				"match_names".into(),
				json!(names.into_iter().collect::<Vec<_>>()),
			);
		}
	}
	Ok(())
}

/// A value as Python's `str()` writes it inside an f-string.
fn py_str(value: &Value) -> String {
	match value {
		Value::String(text) => text.clone(),
		other => py_repr_value(other),
	}
}

// ---- building the base inventory ---------------------------------------------------------------------------------------------------

fn component(raw: &Map<String, Value>, found: &[String], module_licences: &[String]) -> Value {
	let raw_value = Value::Object(raw.clone());
	let commit = text_of(&get_or(&raw_value, "commit", json!("")));
	let repository = text_of(&get_or(&raw_value, "repository", json!("")));
	let fallback = if !repository.is_empty() && !commit.is_empty() {
		format!("https://github.com/{repository}/tree/{commit}")
	} else if !repository.is_empty() {
		format!("https://github.com/{repository}")
	} else {
		String::new()
	};
	let source = get_truthy(&raw_value, "source", json!(fallback));
	let mut credits = list_of(&get_or(&raw_value, "credits", json!([])));
	if !module_licences.is_empty() {
		credits.push(format!(
			"Each file is also part of a ReactOS module and stays under that module's licence: {}.",
			module_licences.join(", ")
		));
	}
	let mut paths: BTreeSet<String> = list_of(&raw_value["paths"]).into_iter().collect();
	paths.extend(found.iter().cloned());
	let mut paths: Vec<String> = paths.into_iter().collect();
	paths.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
	json!({
		"id": raw["id"],
		"name": raw["name"],
		"origin": raw["origin"],
		"version": get_truthy(&raw_value, "version", json!(commit)),
		"licence": raw["licence"],
		"licence_texts": raw["licence_texts"],
		"copyright": raw["copyright"],
		"source": source,
		"paths": paths,
		"credits": credits,
		"declared": true,
	})
}

/// For each path covered by more than one component, the winner by specificity, when there is a clear one.
fn resolve(
	components: &[Value],
	paths: &[String],
	found: &HashMap<String, BTreeSet<String>>,
) -> Vec<Value> {
	let compiled: Vec<(String, Vec<Glob>)> = components
		.iter()
		.map(|component| (text_of(&component["id"]), globs(component)))
		.collect();
	let mut files: Vec<(String, String)> = Vec::new();
	for path in paths {
		let mut scores: Vec<(&str, (i32, usize))> = Vec::new();
		for (id, globs) in &compiled {
			let mut rank = score(globs, path);
			if found.get(id).is_some_and(|set| set.contains(path)) {
				rank = Some((FOUND, 0));
			}
			if let Some(rank) = rank {
				scores.push((id, rank));
			}
		}
		if scores.len() > 1 {
			let top = scores.iter().map(|(_, rank)| *rank).max().expect("scores");
			let winners: Vec<&str> = scores
				.iter()
				.filter(|(_, rank)| *rank == top)
				.map(|(id, _)| *id)
				.collect();
			if winners.len() == 1 {
				files.push((path.clone(), winners[0].to_string()));
			}
		}
	}
	files.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
	files
		.into_iter()
		.map(|(path, component)| json!({"path": path, "component": component}))
		.collect()
}

/// What the base inventory is made from: the kit's `kit.json`, the disc's and the cabinet's listings and the component table.
pub struct Input {
	/// `kit.json`.
	pub info: Value,
	/// `disc-tree.json`.
	pub disc: Value,
	/// `cab-tree.json`.
	pub cabinet: Value,
	/// The component table.
	pub table: Value,
}

/// The base inventory of the kit's disc: `from` is `checkout` when the fork's checkout was read at the kit's commit, else `table`.
pub fn base_of(input: &Input, fork: Option<&Path>, git: &Git<'_>) -> Result<Value, EngineError> {
	let Input {
		info,
		disc,
		cabinet,
		table,
	} = input;
	let mut raws: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
	for entry in table["component"].as_array().cloned().unwrap_or_default() {
		let map = entry.as_object().cloned().unwrap_or_default();
		raws.insert(text_of(&entry["id"]), map);
	}
	let fork_info = info.get("fork").cloned().unwrap_or(Value::Null);
	let commit = fork_info.get("commit").cloned().unwrap_or(Value::Null);
	let mut origin = "table";
	if let Some(fork) = fork
		&& truthy(&commit)
	{
		from_checkout(&mut raws, git, fork, &text_of(&commit))?;
		origin = "checkout";
	}
	let reactos = match info.get("reactos") {
		Some(value) if truthy(value) => value.clone(),
		_ => table["reactos"].clone(),
	};
	if let Some(raw) = raws.get_mut("reactos") {
		let hash = text_of(&reactos["commit"]);
		raw.insert(
			"source".into(),
			json!(format!("https://github.com/reactos/reactos/tree/{hash}")),
		);
		raw.insert(
			"version".into(),
			json!(format!(
				"{} {}",
				text_of(&reactos["tag"]),
				hash.chars().take(8).collect::<String>()
			)),
		);
	}
	let fork_commit = get_truthy(&json!({"c": commit}), "c", table["fork"]["commit"].clone());
	let repository = get_truthy(
		&fork_info,
		"repository",
		table["fork"]["repository"].clone(),
	);
	if let Some(raw) = raws.get_mut("afterglow-fork") {
		raw.insert(
			"source".into(),
			json!(format!(
				"https://github.com/{}/tree/{}",
				py_str(&repository),
				py_str(&fork_commit)
			)),
		);
		raw.insert("version".into(), fork_commit.clone());
	}

	let every = all_paths(disc, cabinet);
	let paths: Vec<String> = every.iter().map(|(path, _)| path.clone()).collect();
	let mut found: HashMap<String, BTreeSet<String>> = HashMap::new();
	for (id, raw) in &raws {
		let raw = Value::Object(raw.clone());
		let names: BTreeSet<String> = list_of(&get_or(&raw, "match_names", json!([])))
			.iter()
			.map(|name| name.to_lowercase())
			.collect();
		let hashes: BTreeSet<String> = list_of(&get_or(&raw, "match_sha256", json!([])))
			.into_iter()
			.collect();
		for (path, digest) in &every {
			let leaf = path.rsplit('/').next().unwrap_or("").to_lowercase();
			if hashes.contains(digest) || (!names.is_empty() && names.contains(&leaf)) {
				found.entry(id.clone()).or_default().insert(path.clone());
			}
		}
	}
	let mut built = Vec::new();
	for original in table["component"].as_array().cloned().unwrap_or_default() {
		let id = text_of(&original["id"]);
		let raw = &raws[&id];
		let raw_value = Value::Object(raw.clone());
		let own: Vec<String> = found
			.get(&id)
			.map(|set| set.iter().cloned().collect())
			.unwrap_or_default();
		let patterns: Vec<Glob> = list_of(&raw_value["paths"])
			.iter()
			.map(|pattern| Glob::new(pattern))
			.collect();
		let pattern_hit = patterns
			.iter()
			.any(|glob| paths.iter().any(|path| glob.matches(path)));
		let always = raw.get("always").is_some_and(truthy);
		if !(always || !own.is_empty() || pattern_hit) {
			continue;
		}
		let literal: Vec<String> = own
			.iter()
			.filter(|path| !patterns.iter().any(|glob| glob.matches(path)))
			.cloned()
			.collect();
		let module_licences = list_of(&get_or(&raw_value, "module_licences", json!([])));
		built.push(component(raw, &literal, &module_licences));
	}
	let overlaps = resolve(&built, &paths, &found);
	Ok(json!({
		"schema": SCHEMA,
		"from": origin,
		"components": built,
		"files": overlaps,
		"undeclared": [],
	}))
}

/// [`base_of`] for the kit at `kit` (a folder or a `KIT.tar`). `disc` and `cabinet` stand in for the kit's `disc-tree.json` and
/// `cab-tree.json` when it has none, and `table` for the committed component table (tests).
pub fn base(
	kit: &Path,
	fork: Option<&Path>,
	disc: Option<Value>,
	cabinet: Option<Value>,
	table: Option<Value>,
	git: &Git<'_>,
) -> Result<Value, EngineError> {
	let files = read_kit(kit)?;
	let info = json_of(&files, "kit.json", kit)?;
	let disc = match disc {
		Some(disc) => disc,
		None => json_of(&files, "disc-tree.json", kit)?,
	};
	let cabinet = match cabinet {
		Some(cabinet) => cabinet,
		None => json_of(&files, "cab-tree.json", kit)?,
	};
	let table = table.unwrap_or_else(load_table);
	base_of(
		&Input {
			info,
			disc,
			cabinet,
			table,
		},
		fork,
		git,
	)
}

// ---- the coverage gate -------------------------------------------------------------------------------------------------------------

/// Every path on the disc or in the cabinet covered by no component, or by two with no `files` entry saying which wins.
pub fn coverage(inventory: &Value, disc_tree: &Value, cab_tree_doc: &Value) -> Vec<String> {
	let chosen: HashMap<String, String> = inventory["files"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|entry| (text_of(&entry["path"]), text_of(&entry["component"])))
		.collect();
	let components: Vec<(String, Vec<Glob>)> = inventory["components"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|component| (text_of(&component["id"]), globs(component)))
		.collect();
	let mut problems = Vec::new();
	for (path, _) in all_paths(disc_tree, cab_tree_doc) {
		let owners: Vec<&str> = components
			.iter()
			.filter(|(_, globs)| globs.iter().any(|glob| glob.matches(&path)))
			.map(|(id, _)| id.as_str())
			.collect();
		if owners.is_empty() {
			problems.push(format!("{path}: covered by no component"));
		} else if owners.len() > 1
			&& !chosen
				.get(&path)
				.is_some_and(|winner| owners.contains(&winner.as_str()))
		{
			problems.push(format!(
				"{path}: covered by {} components ({}) and no `files` entry says which wins",
				owners.len(),
				owners.join(", ")
			));
		}
	}
	problems
}

/// The licence texts a component names that are not in the disc's `LICENSES/`.
pub fn missing_texts(inventory: &Value, disc_tree: &Value) -> Vec<String> {
	let present: BTreeSet<String> = disc_tree["files"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|entry| text_of(&entry["path"]))
		.filter_map(|path| path.strip_prefix("LICENSES/").map(str::to_string))
		.collect();
	let mut missing = BTreeSet::new();
	for component in inventory["components"].as_array().into_iter().flatten() {
		for text in list_of(&component["licence_texts"]) {
			if !present.contains(&text) {
				missing.insert(format!("{}: {text}", text_of(&component["id"])));
			}
		}
	}
	missing.into_iter().collect()
}

// ---- the remix's part --------------------------------------------------------------------------------------------------------------

/// `PureWindowsPath(destination).as_posix()`: separators become `/`, repeated ones and `.` parts go, a drive keeps its colon.
pub fn windows_to_path(destination: &str) -> String {
	let text = destination.replace('\\', "/");
	let (drive, rest) = match text.as_bytes() {
		[letter, b':', ..] if letter.is_ascii_alphabetic() => text.split_at(2),
		_ => ("", text.as_str()),
	};
	let rooted = rest.starts_with('/');
	let parts: Vec<&str> = rest
		.split('/')
		.filter(|part| !part.is_empty() && *part != ".")
		.collect();
	format!(
		"{drive}{}{}",
		if rooted { "/" } else { "" },
		parts.join("/")
	)
}

/// The name a remix component's licence file has in `LICENSES/`: the component's id, a hyphen and the file's own name.
pub fn text_name(component_id: &str, source: &str) -> String {
	format!(
		"{component_id}-{}",
		source.rsplit('/').next().unwrap_or(source)
	)
}

/// Python's `Path(text).stem`.
fn stem(text: &str) -> String {
	let name = text.trim_end_matches('/').rsplit('/').next().unwrap_or("");
	match name.rfind('.') {
		Some(at) if at > 0 && at < name.len() - 1 => name[..at].to_string(),
		_ => name.to_string(),
	}
}

fn by_path_bytes(entries: &mut [Value]) {
	entries.sort_by(|a, b| {
		text_of(&a["path"])
			.as_bytes()
			.cmp(text_of(&b["path"]).as_bytes())
	});
}

/// The base inventory plus the remix's `[[components]]`. Every file the remix adds is listed under its component in `files`, or under
/// `undeclared` ("Your files (licence not declared)") when it has none.
pub fn with_remix(base_inventory: &Value, resolved: &Resolved) -> Result<Value, EngineError> {
	let mut inventory = base_inventory.clone();
	let known: BTreeSet<String> = inventory["components"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|component| text_of(&component["id"]))
		.collect();
	let declared: BTreeSet<String> = resolved
		.tables("components")
		.iter()
		.map(|row| text_of(&row["id"]))
		.collect();
	let mut added: BTreeMap<String, Vec<String>> = BTreeMap::new();
	let mut files: Vec<Value> = inventory["files"].as_array().cloned().unwrap_or_default();
	let mut undeclared: Vec<Value> = Vec::new();
	let mut place = |path: String, source: &str, component_id: &str| {
		if !component_id.is_empty() && declared.contains(component_id) {
			added
				.entry(component_id.to_string())
				.or_default()
				.push(path.clone());
			files.push(json!({"path": path, "component": component_id}));
		} else {
			undeclared.push(json!({"path": path, "source": source, "group": UNDECLARED_GROUP}));
		}
	};
	for row in resolved.tables("files") {
		place(
			windows_to_path(&text_of(&row["destination"])),
			&text_of(&row["source"]),
			&text_of(&get_or(&row, "component", json!(""))),
		);
	}
	for row in resolved.tables("wallpapers.extra") {
		let source = text_of(&row["source"]);
		let name = match get_truthy(&row, "name", Value::Null) {
			Value::String(name) => name,
			_ => stem(&source),
		};
		let component_id = text_of(&get_or(&row, "component", json!("")));
		for path in [
			format!("reactos/Web/Wallpaper/{name}.bmp"),
			format!("{INSTALLED}/Web/Wallpaper/{name}.bmp"),
		] {
			place(path, &source, &component_id);
		}
	}
	let mut components = inventory["components"]
		.as_array()
		.cloned()
		.unwrap_or_default();
	for row in resolved.tables("components") {
		let id = text_of(&row["id"]);
		if known.contains(&id) {
			return Err(EngineError::new(
				"key.invalid",
				format!(
					"the component id {} is already a component of the base",
					py_repr(&id)
				),
			)
			.with_subject("components"));
		}
		let texts: Vec<String> = list_of(&get_or(&row, "licence_files", json!([])))
			.iter()
			.map(|source| text_name(&id, source))
			.collect();
		let mut paths = added.get(&id).cloned().unwrap_or_default();
		paths.sort();
		let homepage = get_truthy(&row, "homepage", Value::Null);
		components.push(json!({
			"id": id,
			"name": get_truthy(&row, "name", json!(id)),
			"origin": "remix",
			"version": "",
			"licence": get_truthy(&row, "licence", json!("undeclared")),
			"licence_texts": texts,
			"copyright": get_or(&row, "copyright", json!("")),
			"source": get_truthy(&row, "source", get_truthy(&row, "source_note", json!(""))),
			"paths": paths,
			"credits": if homepage.is_null() { json!([]) } else { json!([format!("Homepage: {}", py_str(&homepage))]) },
			"declared": true,
		}));
	}
	by_path_bytes(&mut files);
	by_path_bytes(&mut undeclared);
	inventory["components"] = json!(components);
	inventory["files"] = json!(files);
	inventory["undeclared"] = json!(undeclared);
	mark_trimmed(&mut inventory, resolved)?;
	Ok(inventory)
}

/// A component whose every installed path the trim leaves off gets `"installed": false`: its files are still on the disc, in
/// `reactos.cab`, so the notices keep it and say it is not installed. A remix that trims nothing changes nothing.
fn mark_trimmed(inventory: &mut Value, resolved: &Resolved) -> Result<(), EngineError> {
	let Some(kit) = &resolved.kit else {
		return Ok(());
	};
	let Some(cab_tree_doc) = &kit.cab_tree else {
		return Ok(());
	};
	let selection = trim::select(
		&trim::Inputs::of(&|key| resolved.value(key)),
		resolved.kit.as_ref(),
	)?;
	if !selection.any() {
		return Ok(());
	}
	let keys = selection.keys();
	let trimmed: BTreeSet<String> = cab_tree_doc["files"]
		.as_array()
		.into_iter()
		.flatten()
		.filter(|row| {
			keys.contains(&(
				casefold(&text_of(&row["name"])),
				row["dir_id"].as_i64().unwrap_or(-1),
			))
		})
		.map(installed_path)
		.collect();
	let prefix = format!("{INSTALLED_DRIVE}/");
	for component in inventory["components"].as_array_mut().into_iter().flatten() {
		let installed: Vec<String> = list_of(&component["paths"])
			.into_iter()
			.filter(|path| path.starts_with(&prefix))
			.collect();
		if !installed.is_empty() && installed.iter().all(|path| trimmed.contains(path)) {
			component["installed"] = json!(false);
		}
	}
	Ok(())
}

/// The `WARN-UNDECLARED` events for the files the remix added with no declared licence (never blocking), one for each source file.
pub fn warnings(inventory: &Value) -> Vec<Value> {
	let sources: BTreeSet<String> = inventory["undeclared"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|entry| text_of(&entry["source"]))
		.collect();
	sources
		.into_iter()
		.map(|source| {
			json!({
				"code": "WARN-UNDECLARED",
				"text": format!("{source} has no licence declared, so it is listed as {UNDECLARED_GROUP}"),
				"subject": source,
			})
		})
		.collect()
}

/// Whether `fork` looks like a git checkout (`inventory --fork` refuses anything else).
pub fn is_checkout(fork: &Path) -> bool {
	fork.join(".git").exists()
		|| fork
			.file_name()
			.is_some_and(|name| name.to_string_lossy().ends_with(".git"))
}
