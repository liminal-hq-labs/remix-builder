// The checks that fail a build: what the tool itself ships must be complete.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `LIC-TEXT`, `LIC-UNKNOWN`, `LIC-CREDIT`, `LIC-SOURCE`, `LIC-PACKAGED`, `LIC-MATCH` and
//! `LIC-UNOFFICIAL` (`docs/licences.md` "Checks that fail the build").

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::Read;
use std::path::{Component as PathPart, Path, PathBuf};

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::inventory::Inventory;
use crate::licence;
use crate::{Check, Finding, PackageInput};

/// The sentence the unofficial statement must carry, word for word.
pub const UNOFFICIAL_SENTENCE: &str = "not made, endorsed or supported by the ReactOS Project";
/// The phrase every package says about itself.
pub const NOT_LEGAL_ADVICE_PHRASE: &str = "not legal advice";

fn fail(check: Check, subject: impl Into<String>, text: impl Into<String>) -> Finding {
	Finding {
		code: check.code(),
		subject: subject.into(),
		text: text.into(),
	}
}

/// SHA-256 of a file, lower-case hex.
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
	let mut file = fs::File::open(path)?;
	let mut hasher = Sha256::new();
	let mut buffer = vec![0u8; 64 * 1024];
	loop {
		let n = file.read(&mut buffer)?;
		if n == 0 {
			break;
		}
		hasher.update(&buffer[..n]);
	}
	Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
	use std::fmt::Write;
	let mut out = String::with_capacity(bytes.len() * 2);
	for byte in bytes {
		let _ = write!(out, "{byte:02x}");
	}
	out
}

/// A name in a package that cannot leave it: no separators that climb, no root, no prefix.
fn safe_relative(name: &str) -> Option<PathBuf> {
	let path = Path::new(name);
	if name.is_empty() || name.contains('\\') {
		return None;
	}
	path.components()
		.all(|part| matches!(part, PathPart::Normal(_)))
		.then(|| path.to_path_buf())
}

fn read_text(path: &Path) -> Option<String> {
	fs::read(path)
		.ok()
		.map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Every file under `root`, as `/`-separated paths relative to it, sorted.
fn walk(root: &Path) -> Vec<String> {
	fn visit(dir: &Path, prefix: &str, out: &mut Vec<String>) {
		let Ok(entries) = fs::read_dir(dir) else {
			return;
		};
		for entry in entries.flatten() {
			let name = entry.file_name().to_string_lossy().into_owned();
			let relative = if prefix.is_empty() {
				name
			} else {
				format!("{prefix}/{name}")
			};
			match entry.file_type() {
				Ok(kind) if kind.is_dir() => visit(&entry.path(), &relative, out),
				Ok(kind) if kind.is_file() => out.push(relative),
				_ => {}
			}
		}
	}
	let mut out = Vec::new();
	visit(root, "", &mut out);
	out.sort();
	out
}

fn normalise(path: &str) -> String {
	let slashed = path.replace('\\', "/");
	slashed
		.trim_start_matches("./")
		.trim_start_matches('/')
		.to_string()
}

// ---- the disc and cabinet listings --------------------------------------------------------------

#[derive(Deserialize)]
struct DiscTree {
	files: Vec<DiscFile>,
}

#[derive(Deserialize)]
struct DiscFile {
	path: String,
	#[serde(default)]
	sha256: Option<String>,
}

#[derive(Deserialize)]
struct CabTree {
	files: Vec<CabFile>,
}

#[derive(Deserialize)]
struct CabFile {
	name: String,
	#[serde(default)]
	dir: String,
}

/// The path a cabinet file has once installed.
fn installed_path(file: &CabFile) -> String {
	let dir = normalise(&file.dir);
	if dir.is_empty() {
		format!("C:/ReactOS/{}", file.name)
	} else {
		format!("C:/ReactOS/{}/{}", dir.trim_end_matches('/'), file.name)
	}
}

// ---- matching paths to components ---------------------------------------------------------------

/// Every component's globs, compiled once and matched without regard to case.
struct Matcher {
	set: GlobSet,
	owner: Vec<usize>,
	overrides: HashMap<String, usize>,
}

enum Resolution {
	None,
	One,
	Many(Vec<usize>),
}

impl Matcher {
	fn build(inventory: &Inventory, failures: &mut Vec<Finding>) -> Matcher {
		let mut builder = GlobSetBuilder::new();
		let mut owner = Vec::new();
		for (index, component) in inventory.components.iter().enumerate() {
			for pattern in &component.paths {
				match GlobBuilder::new(pattern)
					.case_insensitive(true)
					.literal_separator(true)
					.build()
				{
					Ok(glob) => {
						builder.add(glob);
						owner.push(index);
					}
					Err(error) => failures.push(fail(
						Check::Unknown,
						&component.id,
						format!("The path pattern \"{pattern}\" is not a glob: {error}"),
					)),
				}
			}
		}
		let set = builder.build().unwrap_or_else(|_| GlobSet::empty());
		let mut overrides = HashMap::new();
		for file in &inventory.files {
			if let Some(index) = inventory
				.components
				.iter()
				.position(|component| component.id == file.component)
			{
				overrides.insert(normalise(&file.path).to_ascii_lowercase(), index);
			}
		}
		Matcher {
			set,
			owner,
			overrides,
		}
	}

	fn resolve(&self, path: &str) -> Resolution {
		let path = normalise(path);
		if self.overrides.contains_key(&path.to_ascii_lowercase()) {
			return Resolution::One;
		}
		let mut owners: Vec<usize> = self
			.set
			.matches(&path)
			.into_iter()
			.map(|hit| self.owner[hit])
			.collect();
		owners.sort_unstable();
		owners.dedup();
		match owners.len() {
			0 => Resolution::None,
			1 => Resolution::One,
			_ => Resolution::Many(owners),
		}
	}
}

fn is_wallpaper(path: &str) -> bool {
	let lower = normalise(path).to_ascii_lowercase();
	lower.contains("web/wallpaper/")
		&& ["bmp", "jpg", "jpeg", "png"]
			.iter()
			.any(|ext| lower.rsplit('.').next() == Some(ext))
}

/// Whether `needle` appears in `haystack` as a whole word (both lower-case).
fn has_token(haystack: &str, needle: &str) -> bool {
	let mut from = 0;
	while let Some(found) = haystack[from..].find(needle) {
		let start = from + found;
		let end = start + needle.len();
		let before = haystack[..start]
			.chars()
			.next_back()
			.is_none_or(|c| !c.is_alphanumeric());
		let after = haystack[end..]
			.chars()
			.next()
			.is_none_or(|c| !c.is_alphanumeric());
		if before && after {
			return true;
		}
		from = end;
	}
	false
}

// ---- the checks ---------------------------------------------------------------------------------

/// Runs every check over the package.
pub fn run(input: &PackageInput<'_>, inventory: &Inventory) -> Vec<Finding> {
	let mut failures = Vec::new();
	let disc: Option<DiscTree> = input
		.disc_tree
		.and_then(|path| load_listing(path, "disc-tree.json", &mut failures));
	let cab: Option<CabTree> = input
		.cab_tree
		.and_then(|path| load_listing(path, "cab-tree.json", &mut failures));
	text(input, inventory, disc.as_ref(), &mut failures);
	unknown(inventory, disc.as_ref(), cab.as_ref(), &mut failures);
	credit(input, disc.as_ref(), cab.as_ref(), &mut failures);
	source(input, inventory, &mut failures);
	packaged(input, &mut failures);
	matches(input, &mut failures);
	unofficial(input, &mut failures);
	failures
}

fn load_listing<T: for<'de> Deserialize<'de>>(
	path: &Path,
	name: &str,
	failures: &mut Vec<Finding>,
) -> Option<T> {
	let parsed = fs::read(path)
		.map_err(|error| error.to_string())
		.and_then(|bytes| serde_json::from_slice::<T>(&bytes).map_err(|error| error.to_string()));
	match parsed {
		Ok(listing) => Some(listing),
		Err(error) => {
			failures.push(fail(
				Check::Unknown,
				name,
				format!("{name} cannot be read: {error}"),
			));
			None
		}
	}
}

/// `LIC-TEXT`: each text a tool component names is in `LICENSES/` and is the recorded one.
fn text(
	input: &PackageInput<'_>,
	inventory: &Inventory,
	disc: Option<&DiscTree>,
	failures: &mut Vec<Finding>,
) {
	let recorded: HashMap<String, &str> = disc
		.map(|tree| {
			tree.files
				.iter()
				.filter_map(|file| {
					Some((
						normalise(&file.path).to_ascii_lowercase(),
						file.sha256.as_deref()?,
					))
				})
				.collect()
		})
		.unwrap_or_default();
	for component in inventory
		.components
		.iter()
		.filter(|component| !component.is_user())
	{
		let licence = component.licence.trim();
		if licence.is_empty() || licence.eq_ignore_ascii_case("undeclared") {
			failures.push(fail(
				Check::Text,
				&component.id,
				"A component the tool ships has no declared licence.",
			));
			continue;
		}
		if component.licence_texts.is_empty() && licence::read(licence).spdx {
			failures.push(fail(
				Check::Text,
				&component.id,
				format!("The licence {licence} needs a text and the component names none."),
			));
		}
		for name in &component.licence_texts {
			let subject = format!("LICENSES/{name}");
			let Some(relative) = safe_relative(name) else {
				failures.push(fail(
					Check::Text,
					&subject,
					format!(
						"{} names a text that is not a plain file name.",
						component.id
					),
				));
				continue;
			};
			let path = input.package.join("LICENSES").join(relative);
			match sha256_file(&path) {
				Err(_) => failures.push(fail(
					Check::Text,
					subject,
					format!(
						"{} needs this licence text and it is not in LICENSES/.",
						component.id
					),
				)),
				Ok(found) => {
					if let Some(want) = recorded.get(&subject.to_ascii_lowercase())
						&& !found.eq_ignore_ascii_case(want)
					{
						failures.push(fail(
							Check::Text,
							subject,
							format!("The text's SHA-256 is {found}; the base records {want}."),
						));
					}
				}
			}
		}
	}
}

/// `LIC-UNKNOWN`: every disc file and cabinet file resolves to exactly one component.
fn unknown(
	inventory: &Inventory,
	disc: Option<&DiscTree>,
	cab: Option<&CabTree>,
	failures: &mut Vec<Finding>,
) {
	if disc.is_none() && cab.is_none() {
		return;
	}
	let matcher = Matcher::build(inventory, failures);
	let mut paths: Vec<String> = Vec::new();
	if let Some(tree) = disc {
		paths.extend(tree.files.iter().map(|file| file.path.clone()));
	}
	if let Some(tree) = cab {
		paths.extend(tree.files.iter().map(installed_path));
	}
	for path in paths {
		match matcher.resolve(&path) {
			Resolution::One => {}
			Resolution::None => failures.push(fail(
				Check::Unknown,
				&path,
				"No component covers this file, so the inventory is missing it.",
			)),
			Resolution::Many(owners) => {
				let ids: Vec<&str> = owners
					.iter()
					.map(|index| inventory.components[*index].id.as_str())
					.collect();
				failures.push(fail(
					Check::Unknown,
					&path,
					format!(
						"{} components cover this file ({}); the inventory's files list must say which wins.",
						ids.len(),
						ids.join(", ")
					),
				));
			}
		}
	}
}

/// `LIC-CREDIT`: every wallpaper the tool ships has a line in `CREDITS.txt`.
fn credit(
	input: &PackageInput<'_>,
	disc: Option<&DiscTree>,
	cab: Option<&CabTree>,
	failures: &mut Vec<Finding>,
) {
	let mut wallpapers: BTreeSet<String> = BTreeSet::new();
	if let Some(tree) = disc {
		wallpapers.extend(
			tree.files
				.iter()
				.filter(|file| is_wallpaper(&file.path))
				.map(|file| normalise(&file.path)),
		);
	}
	if let Some(tree) = cab {
		wallpapers.extend(
			tree.files
				.iter()
				.map(installed_path)
				.filter(|path| is_wallpaper(path)),
		);
	}
	if wallpapers.is_empty() {
		return;
	}
	let credits = read_text(&input.package.join("CREDITS.txt"));
	let lines: Vec<String> = credits
		.as_deref()
		.map(|text| text.lines().map(str::to_ascii_lowercase).collect())
		.unwrap_or_default();
	for path in wallpapers {
		let file_name = path
			.rsplit('/')
			.next()
			.unwrap_or(&path)
			.to_ascii_lowercase();
		let stem = file_name
			.rsplit_once('.')
			.map_or(file_name.as_str(), |(stem, _)| stem)
			.to_string();
		let credited = lines
			.iter()
			.any(|line| has_token(line, &file_name) || has_token(line, &stem));
		if !credited {
			let why = if credits.is_none() {
				"CREDITS.txt is missing"
			} else {
				"CREDITS.txt has no line for it"
			};
			failures.push(fail(
				Check::Credit,
				path,
				format!("This wallpaper is shipped and {why}."),
			));
		}
	}
}

/// `LIC-SOURCE`: `SOURCE.txt` exists, every file it names under `source/` is in the package, and
/// every tool component points at its source.
fn source(input: &PackageInput<'_>, inventory: &Inventory, failures: &mut Vec<Finding>) {
	match read_text(&input.package.join("SOURCE.txt")) {
		None => failures.push(fail(
			Check::Source,
			"SOURCE.txt",
			"SOURCE.txt is missing from the package.",
		)),
		Some(text) if text.trim().is_empty() => {
			failures.push(fail(Check::Source, "SOURCE.txt", "SOURCE.txt is empty."))
		}
		Some(text) => {
			// A file the manifest lists and the folder lacks is `LIC-PACKAGED`'s finding.
			let manifest: Option<SourceManifest> =
				fs::read(input.package.join("source/manifest.json"))
					.ok()
					.and_then(|bytes| serde_json::from_slice(&bytes).ok());
			let listed = |name: &str| {
				manifest
					.as_ref()
					.is_some_and(|m| m.sources.iter().any(|item| item.file == name))
			};
			for name in named_sources(&text) {
				if !listed(&name) && !input.package.join("source").join(&name).is_file() {
					failures.push(fail(
						Check::Source,
						format!("source/{name}"),
						"SOURCE.txt names this source file and it is not in the package.",
					));
				}
			}
		}
	}
	for component in inventory
		.components
		.iter()
		.filter(|component| !component.is_user())
	{
		if component
			.source
			.as_deref()
			.map(str::trim)
			.is_none_or(str::is_empty)
		{
			failures.push(fail(
				Check::Source,
				&component.id,
				"A component the tool ships has no source pointer.",
			));
		}
	}
}

/// The file names `SOURCE.txt` gives as `source/<name>`, each once, in order.
fn named_sources(text: &str) -> Vec<String> {
	let mut names: Vec<String> = Vec::new();
	for word in text.split_whitespace() {
		let Some(name) = word.strip_prefix("source/") else {
			continue;
		};
		let name = name.trim_end_matches([',', ';', ':', ')', '.']);
		if !name.is_empty() && !name.contains(['/', '\\']) && !names.iter().any(|n| n == name) {
			names.push(name.to_string());
		}
	}
	names
}

#[derive(Deserialize)]
struct SourceManifest {
	sources: Vec<SourceItem>,
}

#[derive(Deserialize)]
struct SourceItem {
	id: String,
	file: String,
	#[serde(default)]
	sha256: Option<String>,
	#[serde(default)]
	size: Option<u64>,
}

/// `LIC-PACKAGED`: every source the user asked to package is in `source/` and matches its manifest.
fn packaged(input: &PackageInput<'_>, failures: &mut Vec<Finding>) {
	let folder = input.package.join("source");
	let manifest_path = folder.join("manifest.json");
	let manifest: Option<SourceManifest> = match fs::read(&manifest_path) {
		Err(_) => None,
		Ok(bytes) => match serde_json::from_slice(&bytes) {
			Ok(manifest) => Some(manifest),
			Err(error) => {
				failures.push(fail(
					Check::Packaged,
					"source/manifest.json",
					format!("The source manifest cannot be read: {error}"),
				));
				return;
			}
		},
	};
	let Some(manifest) = manifest else {
		for id in &input.facts.sources_include {
			failures.push(fail(
				Check::Packaged,
				id,
				"This source is included in the recipe and source/manifest.json is missing.",
			));
		}
		return;
	};
	for id in &input.facts.sources_include {
		if !manifest.sources.iter().any(|item| &item.id == id) {
			failures.push(fail(
				Check::Packaged,
				id,
				"This source is included in the recipe and the manifest does not list it.",
			));
		}
	}
	let mut listed: BTreeSet<String> = BTreeSet::new();
	for item in &manifest.sources {
		let Some(relative) = safe_relative(&item.file) else {
			failures.push(fail(
				Check::Packaged,
				&item.id,
				format!(
					"The manifest's file name \"{}\" is not a plain name.",
					item.file
				),
			));
			continue;
		};
		let subject = format!("source/{}", item.file);
		listed.insert(item.file.clone());
		let path = folder.join(relative);
		let Ok(meta) = fs::metadata(&path) else {
			failures.push(fail(
				Check::Packaged,
				subject,
				format!(
					"The source {} is in the manifest and not in source/.",
					item.id
				),
			));
			continue;
		};
		if let Some(size) = item.size
			&& size != meta.len()
		{
			failures.push(fail(
				Check::Packaged,
				&subject,
				format!(
					"The file is {} bytes; the manifest says {size}.",
					meta.len()
				),
			));
		}
		match (&item.sha256, sha256_file(&path)) {
			(Some(want), Ok(found)) if !found.eq_ignore_ascii_case(want) => failures.push(fail(
				Check::Packaged,
				&subject,
				format!("The file's SHA-256 is {found}; the manifest says {want}."),
			)),
			(None, _) => failures.push(fail(
				Check::Packaged,
				&subject,
				"The manifest gives no SHA-256 for this file.",
			)),
			_ => {}
		}
	}
	for name in walk(&folder) {
		if name != "manifest.json" && !listed.contains(&name) {
			failures.push(fail(
				Check::Packaged,
				format!("source/{name}"),
				"This file is in source/ and the manifest does not list it.",
			));
		}
	}
}

/// `LIC-MATCH`: the disc's notices equal the package's, and `SHA256SUMS` holds.
fn matches(input: &PackageInput<'_>, failures: &mut Vec<Finding>) {
	if let Some(notices) = input.disc_notices {
		let on_disc = walk(notices);
		let in_package: BTreeSet<String> = walk(input.package).into_iter().collect();
		let wanted = |name: &str| {
			name == "README-AFTERGLOW.txt"
				|| name == "AFTERGLOW-CHANGES.txt"
				|| name == "REMIX-README.txt"
				|| name == "REMIX-CHANGES.txt"
				|| name.starts_with("LICENSES/")
		};
		for name in on_disc.iter().filter(|name| wanted(name)) {
			let disc_bytes = fs::read(notices.join(name)).ok();
			let package_bytes = fs::read(input.package.join(name)).ok();
			match (disc_bytes, package_bytes) {
				(Some(a), Some(b)) if a == b => {}
				(_, None) => failures.push(fail(
					Check::Match,
					name,
					"The disc has this file and the package does not.",
				)),
				_ => failures.push(fail(
					Check::Match,
					name,
					"The disc's copy and the package's copy differ.",
				)),
			}
		}
		let on_disc: BTreeSet<&String> = on_disc.iter().collect();
		for name in in_package
			.iter()
			.filter(|name| name.starts_with("LICENSES/"))
		{
			if !on_disc.contains(name) {
				failures.push(fail(
					Check::Match,
					name,
					"The package has this licence text and the disc does not.",
				));
			}
		}
	}
	sums(input, failures);
}

fn sums(input: &PackageInput<'_>, failures: &mut Vec<Finding>) {
	let Some(text) = read_text(&input.package.join("SHA256SUMS")) else {
		failures.push(fail(
			Check::Match,
			"SHA256SUMS",
			"SHA256SUMS is missing from the package.",
		));
		return;
	};
	let mut listed: BTreeMap<String, String> = BTreeMap::new();
	for (number, line) in text.lines().enumerate() {
		if line.trim().is_empty() {
			continue;
		}
		let parsed = line
			.split_once(char::is_whitespace)
			.and_then(|(sum, rest)| {
				let name = rest.trim_start_matches(' ').trim_start_matches('*');
				(sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()) && !name.is_empty())
					.then(|| (name.to_string(), sum.to_ascii_lowercase()))
			});
		match parsed {
			Some((name, sum)) => {
				listed.insert(name, sum);
			}
			None => failures.push(fail(
				Check::Match,
				"SHA256SUMS",
				format!("Line {} is not in sha256sum format.", number + 1),
			)),
		}
	}
	for (name, want) in &listed {
		let Some(relative) = safe_relative(name) else {
			failures.push(fail(
				Check::Match,
				name,
				"SHA256SUMS names a path that leaves the package.",
			));
			continue;
		};
		match sha256_file(&input.package.join(relative)) {
			Err(_) => failures.push(fail(
				Check::Match,
				name,
				"SHA256SUMS lists this file and it is not in the package.",
			)),
			Ok(found) if &found != want => failures.push(fail(
				Check::Match,
				name,
				format!("The file's SHA-256 is {found}; SHA256SUMS says {want}."),
			)),
			Ok(_) => {}
		}
	}
	for name in walk(input.package) {
		if name != "SHA256SUMS" && !listed.contains_key(&name) {
			failures.push(fail(
				Check::Match,
				name,
				"This file is in the package and SHA256SUMS does not list it.",
			));
		}
	}
}

/// `LIC-UNOFFICIAL`: `REMIX-README.txt` carries the unofficial sentence and "not legal advice".
fn unofficial(input: &PackageInput<'_>, failures: &mut Vec<Finding>) {
	let Some(text) = read_text(&input.package.join("REMIX-README.txt")) else {
		failures.push(fail(
			Check::Unofficial,
			"REMIX-README.txt",
			"REMIX-README.txt is missing from the package.",
		));
		return;
	};
	// Line breaks and wrapping do not change the words.
	let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
	if !flat.contains(UNOFFICIAL_SENTENCE) {
		failures.push(fail(
			Check::Unofficial,
			"REMIX-README.txt",
			format!(
				"The unofficial statement is missing or changed: it must say \"{UNOFFICIAL_SENTENCE}\"."
			),
		));
	}
	if !flat.to_ascii_lowercase().contains(NOT_LEGAL_ADVICE_PHRASE) {
		failures.push(fail(
			Check::Unofficial,
			"REMIX-README.txt",
			"REMIX-README.txt does not say that the package is not legal advice.",
		));
	}
}
