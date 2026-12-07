// The configuration patterns: small recipes remix init copies into a new folder.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Patterns (`docs/recipe-keys.md` "Configuration patterns"). A pattern is a recipe plus a
//! `[pattern]` table the tool reads and strips. The files in `patterns/` are embedded at build
//! time by `build.rs`; [`from_dir`] reads a folder instead, for tests and for `REMIX_PATTERNS`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use toml_edit::{DocumentMut, Item};

use crate::error::ModelError;

mod embedded {
	include!(concat!(env!("OUT_DIR"), "/patterns.rs"));
}

/// What no base can apply: nothing now. The trim on the disc (`trim-on-disc`) was listed here until
/// the engine could leave programs off the installed system (WP-RMX-14).
pub const UNSUPPORTED_NEEDS: [&str; 0] = [];

/// Needs the engine itself meets on any `afterglow-fork` base, so a kit's feature list does not
/// carry them and a missing feature is not a refusal: `trim-on-disc` (`docs/trim.md`).
pub const ENGINE_NEEDS: [&str; 1] = ["trim-on-disc"];

/// A pattern.
#[derive(Clone, Debug)]
pub struct Pattern {
	/// Its id, `dark`.
	pub id: String,
	/// Its title.
	pub title: String,
	/// One line for people.
	pub summary: String,
	/// What it needs: `trim-on-disc`, or kit features.
	pub needs: Vec<String>,
	/// The recipe tables, without `[pattern]`.
	pub recipe: DocumentMut,
	/// Files `init` copies into the folder, by path relative to it.
	pub files: Vec<(String, Vec<u8>)>,
}

impl Pattern {
	/// Reads a pattern from its TOML text.
	pub fn parse(text: &str) -> Result<Pattern, ModelError> {
		let mut recipe: DocumentMut = text.parse().map_err(|error: toml_edit::TomlError| {
			ModelError::invalid("pattern", error.to_string())
		})?;
		let header = recipe
			.remove("pattern")
			.and_then(|item| item.into_table().ok())
			.ok_or_else(|| ModelError::invalid("pattern", "a pattern needs a [pattern] table"))?;
		let text_of = |name: &str| {
			header
				.get(name)
				.and_then(Item::as_str)
				.map(str::to_string)
				.ok_or_else(|| ModelError::invalid("pattern", format!("[pattern] needs {name}")))
		};
		let needs = header
			.get("needs")
			.and_then(Item::as_array)
			.map(|array| {
				array
					.iter()
					.filter_map(|value| value.as_str().map(str::to_string))
					.collect()
			})
			.unwrap_or_default();
		Ok(Pattern {
			id: text_of("id")?,
			title: text_of("title")?,
			summary: text_of("summary")?,
			needs,
			recipe,
			files: Vec::new(),
		})
	}

	/// Why the pattern cannot be used on this base, when it cannot: a need the base lacks. With
	/// `features` unknown only the needs the base can never meet are checked. The engine's own
	/// capabilities ([`ENGINE_NEEDS`]) are never looked for in the kit's features.
	pub fn unmet_need(&self, features: Option<&BTreeSet<String>>) -> Option<&str> {
		self.needs.iter().map(String::as_str).find(|need| {
			UNSUPPORTED_NEEDS.contains(need)
				|| (!ENGINE_NEEDS.contains(need)
					&& features.is_some_and(|set| !set.contains(*need)))
		})
	}
}

/// Every pattern embedded in the binary, sorted by id.
pub fn all() -> Vec<Pattern> {
	let mut patterns: Vec<Pattern> = embedded::PATTERN_TOMLS
		.iter()
		.map(|text| Pattern::parse(text).expect("an embedded pattern is valid"))
		.collect();
	for pattern in &mut patterns {
		for (id, path, bytes) in embedded::PATTERN_FILES {
			if *id == pattern.id {
				pattern.files.push((path.to_string(), bytes.to_vec()));
			}
		}
	}
	patterns.sort_by(|a, b| a.id.cmp(&b.id));
	patterns
}

/// The embedded pattern called `id`.
pub fn find(id: &str) -> Option<Pattern> {
	all().into_iter().find(|pattern| pattern.id == id)
}

/// Reads every `*.toml` in `dir` as a pattern, with the files under `dir/<id>/`.
pub fn from_dir(dir: &Path) -> Result<Vec<Pattern>, ModelError> {
	let mut patterns = Vec::new();
	let entries = fs::read_dir(dir).map_err(|error| ModelError::io(dir, error))?;
	let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
	paths.sort();
	for path in paths {
		if path.extension().is_some_and(|ext| ext == "toml") {
			let text = fs::read_to_string(&path).map_err(|error| ModelError::io(&path, error))?;
			let mut pattern = Pattern::parse(&text)?;
			let folder = dir.join(&pattern.id);
			if folder.is_dir() {
				collect_files(&folder, &folder, &mut pattern.files)?;
			}
			patterns.push(pattern);
		}
	}
	patterns.sort_by(|a, b| a.id.cmp(&b.id));
	Ok(patterns)
}

fn collect_files(
	root: &Path,
	dir: &Path,
	out: &mut Vec<(String, Vec<u8>)>,
) -> Result<(), ModelError> {
	let mut paths: Vec<_> = fs::read_dir(dir)
		.map_err(|error| ModelError::io(dir, error))?
		.flatten()
		.map(|entry| entry.path())
		.collect();
	paths.sort();
	for path in paths {
		if path.is_dir() {
			collect_files(root, &path, out)?;
		} else {
			let relative = path.strip_prefix(root).unwrap_or(&path);
			let bytes = fs::read(&path).map_err(|error| ModelError::io(&path, error))?;
			out.push((relative.to_string_lossy().replace('\\', "/"), bytes));
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn fixtures() -> std::path::PathBuf {
		Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/patterns")
	}

	#[test]
	fn fixture_patterns_read() {
		let patterns = from_dir(&fixtures()).unwrap();
		let ids: Vec<_> = patterns.iter().map(|p| p.id.as_str()).collect();
		assert_eq!(ids, ["dark", "kiosk", "trim"]);
		let dark = &patterns[0];
		assert_eq!(dark.title, "Dark");
		assert!(dark.recipe.get("pattern").is_none());
		assert!(dark.recipe.to_string().contains("# The palette."));
		let kiosk = &patterns[1];
		assert_eq!(kiosk.files.len(), 1);
		assert_eq!(kiosk.files[0].0, "files/Kiosk/README.TXT");
	}

	#[test]
	fn needs_the_base_lacks_are_reported() {
		let patterns = from_dir(&fixtures()).unwrap();
		assert_eq!(patterns[2].unmet_need(None), None);
		let kit_without: BTreeSet<String> = BTreeSet::new();
		assert_eq!(patterns[2].unmet_need(Some(&kit_without)), None);
		assert_eq!(patterns[0].unmet_need(None), None);
		let mut wants = patterns[0].clone();
		wants.needs = vec!["typography".to_string()];
		assert_eq!(wants.unmet_need(None), None);
		let features: BTreeSet<String> = BTreeSet::new();
		assert_eq!(wants.unmet_need(Some(&features)), Some("typography"));
	}

	#[test]
	fn a_pattern_without_a_header_is_refused() {
		assert!(Pattern::parse("[recipe]\nextends = \"base:afterglow\"\n").is_err());
	}

	#[test]
	fn the_embedded_list_is_sorted_and_may_be_empty() {
		let ids: Vec<_> = all().into_iter().map(|p| p.id).collect();
		let mut sorted = ids.clone();
		sorted.sort();
		assert_eq!(ids, sorted);
		assert!(find("no-such-pattern").is_none());
	}
}
