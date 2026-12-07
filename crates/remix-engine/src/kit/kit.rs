// The base kit: the small archive that describes a fork disc exactly, so a remix can guard every edit and the app can list, preview and
// check without opening the disc. `build` writes it; `Kit::open` checks and reads it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Makes and reads the base kit, as `kit.py` does. The kit holds `kit.json`, `disc-tree.json`, `cab-tree.json`, `base.json`,
//! `inventory.json`, `sources.json`, the base disc's notices under `notices/` and `SHA256SUMS`, in a USTAR tar whose bytes are
//! reproducible: the same disc and tools give the same SHA-256 here as in the Python engine.
//!
//! `--measure-sources` is the engine's one network path. It lists every address, asks first (or takes `--yes`), and reads the answer
//! from an injected [`Prompt`], so a test needs no terminal.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufRead, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use regex_lite::Regex;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::inventory::{self, Git};
use super::ustar::{self, Member};
use crate::VERSION;
use crate::commands::Context;
use crate::core::canonical;
use crate::core::errors::EngineError;
use crate::core::hashing::{sha256_bytes, sha256_file};
use crate::core::log::log;
use crate::core::work::ensure;
use crate::disc::cab::{self, PathFlavour, Reader as CabReader};
use crate::disc::disctree;
use crate::disc::inf::{BOM, InfFile, lstrip, py_path, py_repr_value, strip};
use crate::disc::isoread;
use crate::disc::probe::{self, Reader as ProbeReader, splitlines};
use crate::recipe::schema::registry_targets;

/// The kit's schema number.
pub const SCHEMA: i64 = 1;
/// The kind of disc a kit is made for.
pub const KIND: &str = "afterglow-fork";
/// The fork's repository.
pub const FORK_REPOSITORY: &str = "liminal-hq-labs/afterglow-for-reactos";
/// The JSON documents a kit holds besides `SHA256SUMS` and the notices.
pub const JSON_FILES: [&str; 6] = [
	"kit.json",
	"disc-tree.json",
	"cab-tree.json",
	"base.json",
	"inventory.json",
	"sources.json",
];
/// The base disc's own notices, kept in the kit.
pub const NOTICE_NAMES: [&str; 2] = ["README-AFTERGLOW.txt", "AFTERGLOW-CHANGES.txt"];
/// The folder of licence texts on the disc, kept in the kit.
pub const NOTICE_FOLDER: &str = "LICENSES/";
/// Where the fork keeps the disc's README.
pub const README_IN_FORK: &str = "docs/disc/README-AFTERGLOW.txt";
/// The menu entry compiled into the fork's Setup (FORK-DISC.md).
pub const INSTALLED_ENTRY: &str = "ReactOS (Afterglow)";
const THEMES: &str = "reactos/Resources/Themes/Afterglow/";
const WALLPAPERS: &str = "reactos/Web/Wallpaper/";
const LIVE_DESKTOP: &str = "Profiles/All Users/Desktop/";
const NOCLOBBER: i128 = 0x2;

/// What can stop a kit: an error the engine explains, a stop the person asked for (`--measure-sources` without consent) or a failed
/// read or write.
#[derive(Debug)]
pub enum KitFailure {
	/// An error with a code.
	Engine(EngineError),
	/// A stop with its exit code and the line to print on standard error.
	Stop(i32, String),
	/// A failed read or write.
	Io(std::io::Error),
}

impl From<EngineError> for KitFailure {
	fn from(error: EngineError) -> Self {
		Self::Engine(error)
	}
}

impl From<std::io::Error> for KitFailure {
	fn from(error: std::io::Error) -> Self {
		Self::Io(error)
	}
}

fn mismatch(message: impl Into<String>, subject: impl Into<String>) -> EngineError {
	EngineError::new("kit.mismatch", message).with_subject(subject)
}

fn unusable(error: std::io::Error) -> EngineError {
	EngineError::new(
		"folder.unsafe",
		format!("the work folder cannot be used: {error}"),
	)
}

fn text_of(value: &Value) -> String {
	value.as_str().unwrap_or("").to_string()
}

// ---- the extracted disc ------------------------------------------------------------------------------------------------------------

/// Where the disc's extracted files live: `WORK/extract/<iso sha256>/`, the folder `inventory --iso` also uses.
pub fn tree_path(work: &Path, iso_sha256: &str) -> PathBuf {
	work.join("extract").join(iso_sha256)
}

/// The disc's extracted tree and its `disc-tree.json` document. A tree is reused when `.complete` holds the digest of its listing; any
/// other state is deleted and extracted again.
pub fn extract_disc(
	context: &Context,
	iso: &Path,
	iso_sha256: &str,
) -> Result<(PathBuf, Value), EngineError> {
	ensure(&context.work, &["extract"]).map_err(unusable)?;
	let tree = tree_path(&context.work, iso_sha256);
	let marker = context
		.work
		.join("extract")
		.join(format!("{iso_sha256}.complete"));
	let listing = |tree: &Path| {
		disctree::document(tree).map_err(|error| {
			mismatch(
				format!("{} cannot be listed: {error}", py_path(tree)),
				py_path(tree),
			)
		})
	};
	if tree.is_dir() && marker.is_file() {
		let document = listing(&tree)?;
		let wanted = std::fs::read_to_string(&marker).unwrap_or_default();
		if sha256_bytes(&canonical::dumps_bytes(&document, false)) == strip(&wanted) {
			return Ok((tree, document));
		}
		log(
			"kit",
			&format!(
				"{} does not match its marker; extracting again",
				py_path(&tree)
			),
		);
	}
	let _ = std::fs::remove_file(&marker);
	isoread::remove_tree(&tree);
	let name = iso
		.file_name()
		.map(|name| name.to_string_lossy().into_owned())
		.unwrap_or_default();
	log("kit", &format!("extracting {name} into {}", py_path(&tree)));
	isoread::extract_tree(&context.tools, context.runner.as_ref(), iso, &tree)?;
	let document = listing(&tree)?;
	std::fs::write(
		&marker,
		format!(
			"{}\n",
			sha256_bytes(&canonical::dumps_bytes(&document, false))
		),
	)
	.map_err(unusable)?;
	Ok((tree, document))
}

/// `cab-tree.json`, cached beside the extracted tree under the cabinet's and the INF's digests.
pub fn cabinet_tree(
	context: &Context,
	tree: &Path,
	disc: &Value,
	iso_sha256: &str,
	flavour: PathFlavour,
) -> Result<Value, EngineError> {
	let by_path: HashMap<String, String> = disc["files"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|entry| (text_of(&entry["path"]), text_of(&entry["sha256"])))
		.collect();
	let (Some(cabinet), Some(inf)) = (
		by_path.get("i386/reactos.cab"),
		by_path.get("i386/reactos.inf"),
	) else {
		return Err(mismatch(
			"the disc has no i386/reactos.cab with its reactos.inf",
			"i386/reactos.cab",
		));
	};
	let cache = context.work.join("extract").join(format!(
		"{iso_sha256}.cab-tree-{}-{}.json",
		&cabinet[..16.min(cabinet.len())],
		&inf[..16.min(inf.len())]
	));
	if let Ok(bytes) = std::fs::read(&cache)
		&& let Ok(document) = serde_json::from_slice::<Value>(&bytes)
	{
		return Ok(document);
	}
	log("kit", "reading reactos.cab");
	let reader = CabReader {
		tools: &context.tools,
		runner: context.runner.as_ref(),
		flavour,
	};
	let inf_bytes = std::fs::read(tree.join("i386/reactos.inf")).map_err(|error| {
		mismatch(
			format!("i386/reactos.inf cannot be read: {error}"),
			"i386/reactos.inf",
		)
	})?;
	let document = cab::tree_document(
		&reader,
		&tree.join("i386/reactos.cab"),
		&inf_bytes,
		"i386/reactos.cab",
		Some(cabinet),
	)?;
	std::fs::write(&cache, canonical::dumps_bytes(&document, false)).map_err(unusable)?;
	Ok(document)
}

// ---- base.json ---------------------------------------------------------------------------------------------------------------------

/// Python's `str.partition("=")`.
fn partition(line: &str) -> Option<(&str, &str)> {
	line.split_once('=')
}

/// The `name=value` lines of one section of an INI file, names without case.
fn ini(data: &[u8], section: &str) -> BTreeMap<String, String> {
	let Ok(lines) = InfFile::new(data).and_then(|file| file.section_lines(section)) else {
		return BTreeMap::new();
	};
	let mut found = BTreeMap::new();
	for line in lines {
		if let Some((name, value)) = partition(&line)
			&& !lstrip(&line).starts_with(';')
			&& !strip(name).is_empty()
		{
			found.insert(strip(name).to_lowercase(), strip(value).to_string());
		}
	}
	found
}

/// The boot menu's title and entries. The entries above the `==` line are the ones people see; the debug ones below it are left out.
fn boot(freeldr: &[u8]) -> Value {
	let lines = InfFile::new(freeldr)
		.and_then(|file| file.section_lines("Operating Systems"))
		.unwrap_or_default();
	let mut entries = serde_json::Map::new();
	for line in lines {
		if strip(&line).starts_with("==") {
			break;
		}
		if let Some((name, value)) = partition(&line)
			&& !lstrip(&line).starts_with([';', '#'])
			&& !strip(name).is_empty()
		{
			entries.insert(
				strip(name).to_string(),
				json!(strip(value).trim_matches('"')),
			);
		}
	}
	let title = ini(freeldr, "Display")
		.get("titletext")
		.cloned()
		.unwrap_or_default();
	json!({"title": title, "entries": entries, "installed_entry": INSTALLED_ENTRY})
}

/// Python's `Path(text).stem`.
fn stem(text: &str) -> String {
	let name = text.rsplit('/').next().unwrap_or("");
	match name.rfind('.') {
		Some(at) if at > 0 && at < name.len() - 1 => name[..at].to_string(),
		_ => name.to_string(),
	}
}

fn themes(
	tree: &Path,
	paths: &[String],
	by_path: &HashMap<String, String>,
) -> Result<(Vec<Value>, Value), EngineError> {
	let mut themes: Vec<(String, Value)> = Vec::new();
	let mut styles: Vec<String> = Vec::new();
	for path in paths {
		let Some(rest) = path.strip_prefix(THEMES) else {
			continue;
		};
		if !(path.to_lowercase().ends_with(".theme") && !rest.contains('/')) {
			continue;
		}
		let data = std::fs::read(tree.join(path))
			.map_err(|error| mismatch(format!("{path} cannot be read: {error}"), path.clone()))?;
		let desktop = ini(&data, "Control Panel\\Desktop");
		let visual = ini(&data, "VisualStyles");
		let wallpaper = desktop.get("wallpaper").filter(|text| !text.is_empty());
		if let Some(style) = visual.get("path").filter(|text| !text.is_empty()) {
			styles.push(style.clone());
		}
		let id = stem(path);
		themes.push((
			id.clone(),
			json!({
				"id": id,
				"file": path,
				"install_path": format!("%WINDIR%\\{}", path.strip_prefix("reactos/").unwrap_or(path).replace('/', "\\")),
				"color_style": visual.get("colorstyle"),
				"wallpaper": wallpaper.map(|text| text.replace('\\', "/").rsplit('/').next().unwrap_or("").to_string()),
				"sha256": by_path.get(path),
			}),
		));
	}
	themes.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
	// `Counter.most_common(1)`: the most frequent, the first seen among equals.
	let mut counts: Vec<(&String, usize)> = Vec::new();
	for style in &styles {
		match counts.iter_mut().find(|(seen, _)| *seen == style) {
			Some(count) => count.1 += 1,
			None => counts.push((style, 1)),
		}
	}
	let mut best: Option<(&String, usize)> = None;
	for (style, count) in counts {
		if best.is_none_or(|(_, top)| count > top) {
			best = Some((style, count));
		}
	}
	Ok((
		themes.into_iter().map(|(_, theme)| theme).collect(),
		best.map_or(Value::Null, |(style, _)| json!(style)),
	))
}

/// One line as Python's `csv.reader(..., skipinitialspace=True)` reads it.
fn csv_line(text: &str) -> Vec<String> {
	#[derive(PartialEq)]
	enum State {
		Start,
		Field,
		Quoted,
		Quote,
	}
	if text.is_empty() {
		return Vec::new();
	}
	let (mut fields, mut cell, mut state) = (Vec::new(), String::new(), State::Start);
	for c in text.chars() {
		match state {
			State::Start => match c {
				'"' => state = State::Quoted,
				',' => fields.push(std::mem::take(&mut cell)),
				' ' => {}
				other => {
					cell.push(other);
					state = State::Field;
				}
			},
			State::Field => {
				if c == ',' {
					fields.push(std::mem::take(&mut cell));
					state = State::Start;
				} else {
					cell.push(c);
				}
			}
			State::Quoted => {
				if c == '"' {
					state = State::Quote;
				} else {
					cell.push(c);
				}
			}
			State::Quote => match c {
				'"' => {
					cell.push('"');
					state = State::Quoted;
				}
				',' => {
					fields.push(std::mem::take(&mut cell));
					state = State::Start;
				}
				other => {
					cell.push(other);
					state = State::Field;
				}
			},
		}
	}
	fields.push(cell);
	fields
}

/// Python's `int(text, 0)`.
pub fn py_int(text: &str) -> Option<i128> {
	let text = strip(text);
	let (negative, digits) = match text.strip_prefix('-') {
		Some(rest) => (true, rest),
		None => (false, text.strip_prefix('+').unwrap_or(text)),
	};
	let lower = digits.to_ascii_lowercase();
	let (radix, body) = match lower.get(..2) {
		Some("0x") => (16, &lower[2..]),
		Some("0o") => (8, &lower[2..]),
		Some("0b") => (2, &lower[2..]),
		_ => (10, lower.as_str()),
	};
	let prefixed = radix != 10;
	let body = if prefixed {
		body.strip_prefix('_').unwrap_or(body)
	} else {
		body
	};
	if body.is_empty() || body.starts_with('_') || body.ends_with('_') || body.contains("__") {
		return None;
	}
	let clean: String = body.chars().filter(|c| *c != '_').collect();
	if !prefixed && clean.len() > 1 && clean.starts_with('0') && clean.chars().any(|c| c != '0') {
		return None;
	}
	let value = i128::from_str_radix(&clean, radix).ok()?;
	Some(if negative { -value } else { value })
}

/// The lines of an INF file, without their line ends: UTF-16LE after a BOM, else Latin-1, as `InfFile` reads them. A large file is read
/// here in one pass, because `InfFile` also works out the file's commonest line end, which takes a while on `registry.inf`.
fn inf_lines(data: &[u8]) -> Result<Vec<String>, String> {
	let text: String = if data.starts_with(&BOM) {
		let body = &data[BOM.len()..];
		if !body.len().is_multiple_of(2) {
			return Err("the UTF-16 file ends in the middle of a character".into());
		}
		let units: Vec<u16> = body
			.as_chunks::<2>()
			.0
			.iter()
			.map(|pair| u16::from_le_bytes(*pair))
			.collect();
		String::from_utf16(&units)
			.map_err(|_| "the UTF-16 file holds an unpaired surrogate".to_string())?
	} else {
		data.iter().map(|&byte| char::from(byte)).collect()
	};
	let mut lines = Vec::new();
	let mut rest = text.as_str();
	while !rest.is_empty() {
		let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
		let (line, tail) = rest.split_at(end);
		lines.push(line.to_string());
		let eol = if tail.starts_with("\r\n") {
			2
		} else {
			usize::from(!tail.is_empty())
		};
		rest = &tail[eol..];
	}
	Ok(lines)
}

/// From `registry.inf`'s `[AddReg]` sections, every value the schema's keys own, in the schema's order and spelling.
fn registry(data: &[u8]) -> Result<Vec<Value>, EngineError> {
	type Target = (String, String, String);
	let mut order: Vec<Target> = Vec::new();
	let mut wanted: HashMap<Target, (String, String, String)> = HashMap::new();
	for (root, key, name) in registry_targets() {
		let target = (root.to_uppercase(), key.to_lowercase(), name.to_lowercase());
		if !wanted.contains_key(&target) {
			order.push(target.clone());
		}
		wanted.insert(target, (root, key, name));
	}
	let mut found: HashMap<Target, Value> = HashMap::new();
	let lines = inf_lines(data)
		.map_err(|error| mismatch(format!("i386/registry.inf: {error}"), "i386/registry.inf"))?;
	let mut inside = false;
	for line in &lines {
		let text = strip(line);
		if text.starts_with('[') {
			inside = text.to_lowercase().starts_with("[addreg]");
			continue;
		}
		if !inside || text.is_empty() || text.starts_with(';') {
			continue;
		}
		let cells: Vec<String> = csv_line(text)
			.iter()
			.map(|cell| strip(cell).to_string())
			.collect();
		if cells.len() < 4 {
			continue;
		}
		let target = (
			cells[0].to_uppercase(),
			cells[1].to_lowercase(),
			cells[2].to_lowercase(),
		);
		if !wanted.contains_key(&target) {
			continue;
		}
		let flags_text = if cells[3].is_empty() { "0" } else { &cells[3] };
		let Some(flags) = py_int(flags_text) else {
			continue;
		};
		if flags & NOCLOBBER != 0 && found.contains_key(&target) {
			continue;
		}
		let kind = match flags & 0x30001 {
			0x1 => "REG_BINARY",
			0x10000 => "REG_MULTI_SZ",
			0x20000 => "REG_EXPAND_SZ",
			0x10001 => "REG_DWORD",
			0x20001 => "REG_NONE",
			_ => "REG_SZ",
		};
		let mut value = cells.get(4).cloned().unwrap_or_default();
		if kind == "REG_DWORD"
			&& let Some(number) = py_int(&value)
		{
			value = number.to_string();
		}
		let (root, key, name) = &wanted[&target];
		found.insert(
			target,
			json!({"root": root, "key": key, "name": name, "type": kind, "data": value}),
		);
	}
	Ok(order
		.into_iter()
		.filter_map(|target| found.remove(&target))
		.collect())
}

/// `base.json`: the base's defaults as data.
pub fn base_document(tree: &Path, disc: &Value) -> Result<Value, EngineError> {
	let by_path: HashMap<String, String> = disc["files"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|entry| (text_of(&entry["path"]), text_of(&entry["sha256"])))
		.collect();
	let mut paths: Vec<String> = by_path.keys().cloned().collect();
	paths.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
	let lower: HashMap<String, &String> = paths
		.iter()
		.map(|path| (path.to_lowercase(), path))
		.collect();
	let need = |name: &str| -> Result<Vec<u8>, EngineError> {
		let Some(path) = lower.get(&name.to_lowercase()) else {
			return Err(mismatch(format!("the disc has no {name}"), name));
		};
		std::fs::read(tree.join(path))
			.map_err(|error| mismatch(format!("{path} cannot be read: {error}"), name))
	};
	let (themes, default_theme) = themes(tree, &paths, &by_path)?;
	let wallpapers: Vec<Value> = paths
		.iter()
		.filter_map(|path| {
			let rest = path.strip_prefix(WALLPAPERS)?;
			(!rest.contains('/')).then(
				|| json!({"name": stem(path), "file": rest, "live_path": path, "sha256": by_path[path]}),
			)
		})
		.collect();
	let (_, directories) = {
		let (rows, directories) = cab::inf_rows(&need("i386/reactos.inf")?)?;
		(rows, directories)
	};
	let boot = boot(&need("freeldr.ini")?);
	let live_links: Vec<Value> = paths
		.iter()
		.filter(|path| path.starts_with(LIVE_DESKTOP) && path.to_lowercase().ends_with(".lnk"))
		.map(|path| json!({"path": path, "sha256": by_path[path]}))
		.collect();
	let registry = registry(&need("i386/registry.inf")?)?;
	let dir_ids: serde_json::Map<String, Value> = directories
		.into_iter()
		.map(|(number, value)| (number.to_string(), json!(value)))
		.collect();
	Ok(json!({
		"schema": SCHEMA,
		"themes": themes,
		"default_theme": default_theme,
		"wallpapers": wallpapers,
		"boot": boot,
		"live_links": live_links,
		"registry": registry,
		"dir_ids": dir_ids,
	}))
}

// ---- sources.json ------------------------------------------------------------------------------------------------------------------

/// A catalogue entry for a component: a pinned commit becomes its archive, a release archive stays as it is, anything else is listed but
/// never fetched.
fn source(component: &Value, source_id: &str, name: Option<&str>) -> Value {
	let tree = Regex::new(r"^https://github\.com/([^/]+/[^/]+)/tree/([0-9a-f]{40})$")
		.expect("a valid pattern");
	let archive = Regex::new(r"(\.tar(\.\w+)?|\.zip)$").expect("a valid pattern");
	let mut url = text_of(&component["source"]);
	let pinned = tree.captures(&url).map(|found| {
		format!(
			"https://github.com/{}/archive/{}.tar.gz",
			&found[1], &found[2]
		)
	});
	let fetchable = pinned.is_some() || archive.is_match(&url);
	if let Some(pinned) = pinned {
		url = pinned;
	}
	json!({
		"id": source_id,
		"name": name.map_or_else(|| component["name"].clone(), |name| json!(name)),
		"url": url,
		"sha256": null,
		"size": null,
		"licence": component["licence"],
		"covers": [component["id"]],
		"fetchable": fetchable,
	})
}

/// `sources.json`: the catalogue of the sources the kit's inventory names.
pub fn sources_document(base_inventory: &Value, fork_commit: Option<&str>) -> Value {
	let by_id: HashMap<String, &Value> = base_inventory["components"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|component| (text_of(&component["id"]), component))
		.collect();
	let mut catalogue = Vec::new();
	for (component_id, source_id, name) in [
		("reactos", "reactos", None),
		(
			"afterglow-fork",
			"afterglow-for-reactos",
			Some("Afterglow for ReactOS (the fork)"),
		),
		("afterglow-themes", "afterglow-themes", None),
		("afterglow-savers", "afterglow-savers", None),
		("afterglow-porchlight", "afterglow-porchlight", None),
		("afterfetch", "afterfetch", None),
		("wine-gecko", "wine-gecko", None),
		("winevdm", "winevdm", None),
	] {
		if let Some(component) = by_id.get(component_id)
			&& (component_id != "afterglow-fork" || fork_commit.is_some_and(|c| !c.is_empty()))
		{
			catalogue.push(source(component, source_id, name));
		}
	}
	catalogue.push(json!({
		"id": "remix-folder",
		"name": "The remix folder",
		"url": null,
		"sha256": null,
		"size": null,
		"licence": "as declared by the remix",
		"covers": ["remix"],
		"fetchable": false,
	}));
	json!({"schema": SCHEMA, "sources": catalogue})
}

/// Where `--measure-sources` reads its answer: a terminal or a test's script.
pub trait Prompt {
	/// Whether the answer would come from a person at a terminal.
	fn is_terminal(&self) -> bool;
	/// Shows `question` (without a line end) and reads one line, or `None` at the end of the input.
	fn ask(&mut self, question: &str) -> Option<String>;
}

/// The process's standard input.
pub struct StdinPrompt;

impl Prompt for StdinPrompt {
	fn is_terminal(&self) -> bool {
		std::io::stdin().is_terminal()
	}

	fn ask(&mut self, question: &str) -> Option<String> {
		let mut out = std::io::stdout().lock();
		let _ = out.write_all(question.as_bytes());
		let _ = out.flush();
		let mut line = String::new();
		match std::io::stdin().lock().read_line(&mut line) {
			Ok(0) | Err(_) => None,
			Ok(_) => Some(line),
		}
	}
}

/// How a source is fetched: the engine's one network path.
pub trait Opener {
	/// The body at `url`.
	fn open(&self, url: &str) -> std::io::Result<Box<dyn Read>>;
}

/// HTTP and HTTPS over `ureq` with rustls, configured as `remix-sources` configures it.
pub struct HttpOpener;

impl Opener for HttpOpener {
	fn open(&self, url: &str) -> std::io::Result<Box<dyn Read>> {
		// Another part of the process may have installed a provider already; either is fine.
		#[allow(deprecated)]
		let _ = rustls::crypto::ring::default_provider().install_default();
		let config = ureq::Agent::config_builder()
			.input_buffer_size(64 * 1024)
			.output_buffer_size(64 * 1024)
			.timeout_connect(Some(Duration::from_secs(30)))
			.timeout_recv_response(Some(Duration::from_secs(60)))
			.user_agent("remix-builder")
			.build();
		let agent = ureq::Agent::new_with_config(config);
		let response = agent
			.get(url)
			.call()
			.map_err(|error| std::io::Error::other(error.to_string()))?;
		Ok(Box::new(
			response
				.into_body()
				.into_with_config()
				.limit(u64::MAX)
				.reader(),
		))
	}
}

/// Downloads each fetchable source into `WORK/sources/` and fills its `sha256` and `size`, after listing every URL and asking.
pub fn measure_sources(
	document: &mut Value,
	work: &Path,
	yes: bool,
	opener: &dyn Opener,
	prompt: &mut dyn Prompt,
) -> Result<(), KitFailure> {
	let wanted: Vec<usize> = document["sources"]
		.as_array()
		.into_iter()
		.flatten()
		.enumerate()
		.filter(|(_, entry)| {
			entry["fetchable"].as_bool().is_some_and(|flag| flag)
				&& entry["url"].as_str().is_some_and(|url| !url.is_empty())
		})
		.map(|(at, _)| at)
		.collect();
	for at in &wanted {
		log(
			"kit",
			&format!(
				"would download {}",
				text_of(&document["sources"][*at]["url"])
			),
		);
	}
	if !yes {
		if !prompt.is_terminal() {
			return Err(KitFailure::Stop(
				2,
				"remix-engine kit: --measure-sources downloads files; pass --yes to agree when not on a terminal".into(),
			));
		}
		let answer = prompt
			.ask(&format!(
				"Download {} source(s) from the addresses above? [y/N] ",
				wanted.len()
			))
			.unwrap_or_default();
		if !["y", "yes"].contains(&strip(&answer).to_lowercase().as_str()) {
			return Err(KitFailure::Stop(
				1,
				"remix-engine kit: nothing downloaded".into(),
			));
		}
	}
	let folder = ensure(work, &["sources"]).map_err(unusable)?;
	for at in wanted {
		let (id, url) = {
			let entry = &document["sources"][at];
			(text_of(&entry["id"]), text_of(&entry["url"]))
		};
		let part = folder.join(format!("{id}.part"));
		let mut hasher = Sha256::new();
		let mut size = 0u64;
		{
			let mut body = opener.open(&url).map_err(|error| {
				EngineError::new(
					"file.missing",
					format!("{url} could not be fetched: {error}"),
				)
				.with_subject(url.clone())
			})?;
			let mut target = std::fs::File::create(&part)?;
			let mut block = vec![0u8; 1 << 20];
			loop {
				let got = body.read(&mut block)?;
				if got == 0 {
					break;
				}
				hasher.update(&block[..got]);
				target.write_all(&block[..got])?;
				size += got as u64;
			}
		}
		let digest = hex::encode(hasher.finalize());
		document["sources"][at]["sha256"] = json!(digest);
		document["sources"][at]["size"] = json!(size);
		std::fs::rename(&part, folder.join(&digest))?;
		log("kit", &format!("{id}: {size} bytes, {digest}"));
	}
	Ok(())
}

// ---- the fork's checkout -----------------------------------------------------------------------------------------------------------

/// `readme` when the disc's README equals the fork's at `commit`; else `kit.mismatch` naming the file.
pub fn check_fork(
	git: &Git<'_>,
	fork: &Path,
	commit: &str,
	disc_readme: &[u8],
) -> Result<&'static str, EngineError> {
	let theirs = inventory::fork_file(git, fork, commit, README_IN_FORK)?;
	if theirs != disc_readme {
		return Err(mismatch(
			format!("README-AFTERGLOW.txt on the disc is not {README_IN_FORK} at {commit}"),
			README_IN_FORK,
		));
	}
	Ok("readme")
}

// ---- the tar -----------------------------------------------------------------------------------------------------------------------

/// `SHA256SUMS`: each file's digest and name, sorted by the name's bytes.
pub fn sums_text(files: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
	let mut text = String::new();
	for (name, data) in files {
		text.push_str(&format!("{}  {name}\n", sha256_bytes(data)));
	}
	text.into_bytes()
}

/// A reproducible tar of `files` plus their `SHA256SUMS`: sorted names, folders 0755 and files 0644, owner 0, no names, time 0.
pub fn tar_bytes(files: &BTreeMap<String, Vec<u8>>) -> std::io::Result<Vec<u8>> {
	let mut members = files.clone();
	members.insert("SHA256SUMS".into(), sums_text(files));
	let mut folders: BTreeSet<String> = BTreeSet::new();
	for name in members.keys() {
		let mut end = name.len();
		while let Some(at) = name[..end].rfind('/') {
			folders.insert(name[..at].to_string());
			end = at;
		}
	}
	let mut names: Vec<&String> = members.keys().chain(folders.iter()).collect();
	names.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
	let list: Vec<Member<'_>> = names
		.iter()
		.map(|name| Member {
			name,
			body: members.get(*name).map(Vec::as_slice),
		})
		.collect();
	let mut out = Vec::new();
	ustar::write(&mut out, &list)?;
	Ok(out)
}

/// Writes the kit's tar to `path` through a `.part` file.
pub fn write_tar(path: &Path, files: &BTreeMap<String, Vec<u8>>) -> std::io::Result<()> {
	let data = tar_bytes(files)?;
	let mut part = path.as_os_str().to_owned();
	part.push(".part");
	let part = PathBuf::from(part);
	std::fs::write(&part, data)?;
	std::fs::rename(&part, path)
}

// ---- building ----------------------------------------------------------------------------------------------------------------------

/// What `kit` was asked for besides the disc and where to write.
#[derive(Debug, Clone, Default)]
pub struct Options {
	/// The fork's checkout.
	pub fork: Option<PathBuf>,
	/// The fork commit the disc was built from.
	pub fork_commit: Option<String>,
	/// Download each source to fill its `sha256` and `size`.
	pub measure: bool,
	/// Agree to `measure` without asking.
	pub yes: bool,
	/// How paths are spelled to `cabextract`.
	pub flavour: PathFlavour,
}

/// Where a kit's network and questions go.
pub struct Outside<'a> {
	/// Fetches a source.
	pub opener: &'a dyn Opener,
	/// Answers the question `--measure-sources` asks.
	pub prompt: &'a mut dyn Prompt,
}

/// Writes the kit for a fork disc to `out` and returns it.
pub fn build(
	context: &Context,
	iso: &Path,
	out: &Path,
	options: &Options,
	outside: &mut Outside<'_>,
) -> Result<PathBuf, KitFailure> {
	let fork = options.fork.as_deref();
	let fork_commit = options
		.fork_commit
		.as_deref()
		.filter(|commit| !commit.is_empty());
	if let Some(fork) = fork
		&& fork_commit.is_none()
	{
		return Err(mismatch(
			"--fork needs --fork-commit, the commit the disc was built from",
			py_path(fork),
		)
		.into());
	}
	let stage = ensure(&context.work, &["stage"]).map_err(unusable)?;
	let described = {
		// probe's three files are not the tree
		let scratch = tempfile::Builder::new()
			.prefix("probe-")
			.tempdir_in(stage)
			.map_err(unusable)?;
		probe::probe(
			&ProbeReader {
				tools: &context.tools,
				runner: context.runner.as_ref(),
			},
			iso,
			scratch.path(),
		)?
	};
	let kind = text_of(&described["kind"]);
	let file_name = iso
		.file_name()
		.map(|name| name.to_string_lossy().into_owned())
		.unwrap_or_default();
	if kind != KIND {
		return Err(EngineError::new(
			"base.kind",
			format!("{file_name} is not an Afterglow fork disc ({kind})"),
		)
		.with_subject(py_path(iso))
		.into());
	}
	let sha = text_of(&described["iso"]["sha256"]);
	let (tree, disc) = extract_disc(context, iso, &sha)?;
	let cabinet = cabinet_tree(context, &tree, &disc, &sha, options.flavour)?;
	let base = base_document(&tree, &disc)?;
	let git = Git {
		tools: &context.tools,
		runner: context.runner.as_ref(),
	};
	let mut checked = "none";
	if let (Some(fork), Some(commit)) = (fork, fork_commit) {
		let readme = std::fs::read(tree.join("README-AFTERGLOW.txt")).map_err(|error| {
			EngineError::new(
				"file.missing",
				format!("README-AFTERGLOW.txt cannot be read: {error}"),
			)
			.with_subject("README-AFTERGLOW.txt")
		})?;
		checked = check_fork(&git, fork, commit, &readme)?;
	}
	let table = inventory::load_table();
	let mut tools = serde_json::Map::new();
	for (name, flag) in [
		("xorriso", "-version"),
		("gcab", "--version"),
		("cabextract", "--version"),
	] {
		if let Some(version) =
			cab::tool_version(&context.tools, context.runner.as_ref(), name, flag)
		{
			tools.insert(name.into(), json!(version));
		}
	}
	tools.insert("cab_read_with".into(), json!(cab::READER));
	let mut iso_info = serde_json::Map::new();
	for key in ["sha256", "size", "volume", "publisher"] {
		iso_info.insert(key.into(), described["iso"][key].clone());
	}
	iso_info.insert("file_name".into(), json!(file_name));
	let info = json!({
		"schema": SCHEMA,
		"kind": KIND,
		"iso": iso_info,
		"fork": {"repository": FORK_REPOSITORY, "commit": fork_commit, "checked": checked},
		"reactos": {"tag": table["reactos"]["tag"], "commit": table["reactos"]["commit"]},
		"features": described["features"],
		"engine": {"name": "remix-engine", "version": VERSION},
		"tools": tools,
	});
	let base_inventory = inventory::base_of(
		&inventory::Input {
			info: info.clone(),
			disc: disc.clone(),
			cabinet: cabinet.clone(),
			table,
		},
		fork,
		&git,
	)?;
	let problems = inventory::coverage(&base_inventory, &disc, &cabinet);
	if let Some(first) = problems.first() {
		log(
			"kit",
			&format!(
				"the licence inventory leaves {} path(s) uncovered, such as {first}",
				problems.len()
			),
		);
	}
	let mut sources = sources_document(&base_inventory, fork_commit);
	if options.measure {
		measure_sources(
			&mut sources,
			&context.work,
			options.yes,
			outside.opener,
			&mut *outside.prompt,
		)?;
	}
	let dump = |value: &Value| canonical::dumps_bytes(value, false);
	let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
	files.insert("kit.json".into(), dump(&info));
	files.insert("disc-tree.json".into(), dump(&disc));
	files.insert("cab-tree.json".into(), dump(&cabinet));
	files.insert("base.json".into(), dump(&base));
	files.insert("inventory.json".into(), dump(&base_inventory));
	files.insert("sources.json".into(), dump(&sources));
	for entry in disc["files"].as_array().into_iter().flatten() {
		let path = text_of(&entry["path"]);
		if NOTICE_NAMES.contains(&path.as_str()) || path.starts_with(NOTICE_FOLDER) {
			let data = std::fs::read(tree.join(&path)).map_err(|error| {
				EngineError::new("file.missing", format!("{path} cannot be read: {error}"))
					.with_subject(path.clone())
			})?;
			files.insert(format!("notices/{path}"), data);
		}
	}
	if let Some(parent) = out.parent().filter(|parent| !parent.as_os_str().is_empty()) {
		std::fs::create_dir_all(parent)?;
	}
	write_tar(out, &files)?;
	let size = std::fs::metadata(out).map(|meta| meta.len()).unwrap_or(0);
	log("kit", &format!("wrote {} ({size} bytes)", py_path(out)));
	Ok(out.to_path_buf())
}

// ---- reading -----------------------------------------------------------------------------------------------------------------------

/// A kit that has passed its own checksums.
#[derive(Debug, Clone)]
pub struct Kit {
	/// The kit's path.
	pub path: PathBuf,
	/// The tar's SHA-256.
	pub sha256: String,
	/// `kit.json`.
	pub json: Value,
	/// `disc-tree.json`.
	pub disc_tree: Value,
	/// `cab-tree.json`.
	pub cab_tree: Value,
	/// `base.json`.
	pub base: Value,
	/// `inventory.json`.
	pub inventory: Value,
	/// `sources.json`.
	pub sources: Value,
	/// The disc's notices by name, without the `notices/` prefix.
	pub notices: BTreeMap<String, Vec<u8>>,
}

impl Kit {
	/// A notice as the disc holds it: `README-AFTERGLOW.txt`, `AFTERGLOW-CHANGES.txt` or `LICENSES/NAME`.
	pub fn notice(&self, name: &str) -> Result<&[u8], EngineError> {
		self.notices.get(name).map(Vec::as_slice).ok_or_else(|| {
			EngineError::new("file.missing", format!("the kit has no notice {name}"))
				.with_subject(name)
		})
	}

	/// Reads a kit. Every file is checked against `SHA256SUMS` first, and `kit.json`'s `schema` must be 1.
	pub fn open(path: &Path) -> Result<Self, EngineError> {
		let subject = py_path(path);
		if !path.is_file() {
			return Err(EngineError::new(
				"file.missing",
				format!("the kit {subject} is not a file"),
			)
			.with_subject(subject));
		}
		let files = read_members(path)?;
		let Some(sums) = files.get("SHA256SUMS") else {
			return Err(mismatch(
				format!("the kit {subject} has no SHA256SUMS"),
				subject,
			));
		};
		let mut listed: BTreeMap<String, String> = BTreeMap::new();
		for line in splitlines(&String::from_utf8_lossy(sums)) {
			match line.split_once("  ") {
				Some((digest, name)) if digest.chars().count() == 64 => {
					listed.insert(name.to_string(), digest.to_string());
				}
				_ => {
					return Err(mismatch(
						format!(
							"the kit {subject} has a SHA256SUMS line that is not sha256sum format"
						),
						subject,
					));
				}
			}
		}
		let others: BTreeSet<&String> = files.keys().filter(|name| *name != "SHA256SUMS").collect();
		let named: BTreeSet<&String> = listed.keys().collect();
		if others != named {
			let odd = others
				.symmetric_difference(&named)
				.next()
				.map(|name| name.to_string())
				.unwrap_or_default();
			return Err(mismatch(
				format!("the kit {subject} and its SHA256SUMS disagree about {odd}"),
				odd,
			));
		}
		for name in &others {
			if sha256_bytes(&files[*name]) != listed[*name] {
				return Err(mismatch(
					format!("{name} in the kit {subject} does not match SHA256SUMS"),
					name.to_string(),
				));
			}
		}
		let mut documents: Vec<Value> = Vec::new();
		for name in JSON_FILES {
			let Some(bytes) = files.get(name) else {
				return Err(mismatch(format!("the kit {subject} has no {name}"), name));
			};
			documents.push(serde_json::from_slice(bytes).map_err(|error| {
				mismatch(
					format!("{name} in the kit {subject} is not JSON: {error}"),
					name,
				)
			})?);
		}
		let schema = documents[0].get("schema").cloned().unwrap_or(Value::Null);
		if schema != json!(SCHEMA) {
			return Err(mismatch(
				format!(
					"the kit {subject} has schema {}, not {SCHEMA}",
					py_repr_value(&schema)
				),
				"kit.json",
			));
		}
		let notices = files
			.iter()
			.filter_map(|(name, data)| {
				name.strip_prefix("notices/")
					.map(|name| (name.to_string(), data.clone()))
			})
			.collect();
		let sha256 = sha256_file(path).map_err(|error| {
			EngineError::new(
				"file.missing",
				format!("the kit {subject} cannot be read: {error}"),
			)
			.with_subject(subject.clone())
		})?;
		let mut documents = documents.into_iter();
		let mut next = || documents.next().unwrap_or(Value::Null);
		Ok(Self {
			path: path.to_path_buf(),
			sha256,
			json: next(),
			disc_tree: next(),
			cab_tree: next(),
			base: next(),
			inventory: next(),
			sources: next(),
			notices,
		})
	}
}

/// Every plain file of a kit tar by name, without checking it.
pub fn read_members(path: &Path) -> Result<BTreeMap<String, Vec<u8>>, EngineError> {
	let subject = py_path(path);
	let bad = |why: String| {
		mismatch(
			format!("{subject} is not a kit tar: {why}"),
			subject.clone(),
		)
	};
	let file = std::fs::File::open(path).map_err(|error| bad(error.to_string()))?;
	let mut archive = tar::Archive::new(file);
	let mut files = BTreeMap::new();
	let mut any = false;
	for entry in archive.entries().map_err(|error| bad(error.to_string()))? {
		let mut entry = entry.map_err(|error| bad(error.to_string()))?;
		any = true;
		let original = entry
			.path()
			.map_err(|error| bad(error.to_string()))?
			.to_string_lossy()
			.into_owned();
		let name = original.strip_prefix("./").unwrap_or(&original);
		let name = name.trim_end_matches('/').to_string();
		let kind = entry.header().entry_type();
		if kind.is_dir() {
			continue;
		}
		let plain = kind.is_file() || kind.is_contiguous();
		if !plain || name.starts_with('/') || name.split('/').any(|part| part == "..") {
			return Err(mismatch(
				format!("the kit {subject} holds {original}, which is not a plain file"),
				subject,
			));
		}
		let mut bytes = Vec::new();
		entry
			.read_to_end(&mut bytes)
			.map_err(|error| bad(error.to_string()))?;
		files.insert(name, bytes);
	}
	if !any {
		return Err(bad("empty file".into()));
	}
	Ok(files)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_csv_reader_follows_pythons_dialect() {
		assert_eq!(
			csv_line("HKCU,\"Control Panel\\Desktop\",\"FontSmoothingType\",0x00010003,0x00000001"),
			[
				"HKCU",
				"Control Panel\\Desktop",
				"FontSmoothingType",
				"0x00010003",
				"0x00000001"
			]
		);
		assert_eq!(
			csv_line("a, b,\"c,\"\"d\"\"\",e\"f"),
			["a", "b", "c,\"d\"", "e\"f"]
		);
		assert_eq!(csv_line("a,"), ["a", ""]);
		assert_eq!(csv_line("\"a\"b,c"), ["ab", "c"]);
		assert!(csv_line("").is_empty());
	}

	#[test]
	fn int_base_zero_reads_what_python_reads() {
		for (text, expected) in [
			("0x00010003", Some(0x10003)),
			("1400", Some(1400)),
			("0", Some(0)),
			("00", Some(0)),
			("010", None),
			("0o17", Some(15)),
			("0b101", Some(5)),
			("-0x10", Some(-16)),
			("1_000", Some(1000)),
			("0x_ff", Some(255)),
			("1__0", None),
			("", None),
			("x", None),
			("0x", None),
		] {
			assert_eq!(py_int(text), expected, "{text:?}");
		}
	}

	#[test]
	fn a_stem_is_pythons() {
		assert_eq!(stem("reactos/x/dusk.theme"), "dusk");
		assert_eq!(stem("a.b.theme"), "a.b");
		assert_eq!(stem(".hidden"), ".hidden");
		assert_eq!(stem("noext."), "noext.");
	}

	#[test]
	fn the_tar_has_folders_and_sums_in_byte_order() {
		let mut files = BTreeMap::new();
		files.insert("kit.json".to_string(), b"{}\n".to_vec());
		files.insert("notices/LICENSES/COPYING".to_string(), b"x".to_vec());
		let data = tar_bytes(&files).unwrap();
		let mut archive = tar::Archive::new(data.as_slice());
		let names: Vec<String> = archive
			.entries()
			.unwrap()
			.map(|entry| {
				entry
					.unwrap()
					.path()
					.unwrap()
					.to_string_lossy()
					.into_owned()
			})
			.collect();
		assert_eq!(
			names,
			[
				"SHA256SUMS",
				"kit.json",
				"notices/",
				"notices/LICENSES/",
				"notices/LICENSES/COPYING"
			]
		);
		assert_eq!(data.len() % 10240, 0);
	}

	#[test]
	fn a_pinned_commit_becomes_its_archive_and_a_release_stays() {
		let component = |id: &str, source: &str| json!({"id": id, "name": id, "licence": "L", "source": source});
		let pinned = source(
			&component(
				"reactos",
				&format!("https://github.com/reactos/reactos/tree/{}", "a".repeat(40)),
			),
			"reactos",
			None,
		);
		assert_eq!(
			pinned["url"],
			format!(
				"https://github.com/reactos/reactos/archive/{}.tar.gz",
				"a".repeat(40)
			)
		);
		assert_eq!(pinned["fetchable"], true);
		let release = source(
			&component("g", "https://dl.example/g-2.40-src.tar.bz2"),
			"g",
			None,
		);
		assert_eq!(release["fetchable"], true);
		let other = source(
			&component("w", "https://github.com/otya128/winevdm"),
			"w",
			None,
		);
		assert_eq!(other["fetchable"], false);
	}
}
