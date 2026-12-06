// The packageable sources the kit's `sources.json` lists.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The catalogue (INTERFACES.md `sources.json`): `sha256` and `size` are `null` until measured,
//! and a source with no `sha256` or `fetchable` false is listed but never fetched.

use serde::{Deserialize, Serialize};

use crate::error::SourcesError;

/// The id of the one source this crate adds: the remix folder itself, packed at build time.
pub const REMIX_FOLDER: &str = "remix-folder";

/// One source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceEntry {
	/// Its id, such as `reactos`.
	pub id: String,
	/// What it is, for people.
	#[serde(default)]
	pub name: String,
	/// Where it is fetched from.
	#[serde(default)]
	pub url: Option<String>,
	/// Its SHA-256, once measured.
	#[serde(default)]
	pub sha256: Option<String>,
	/// Its size in bytes, once measured.
	#[serde(default)]
	pub size: Option<u64>,
	/// Its licence.
	#[serde(default)]
	pub licence: String,
	/// The inventory component ids it covers.
	#[serde(default)]
	pub covers: Vec<String>,
	/// Whether it may be fetched at all.
	#[serde(default)]
	pub fetchable: bool,
}

impl SourceEntry {
	/// Whether this source can be fetched: it says so, and it has a URL and a well-formed pin.
	pub fn is_fetchable(&self) -> bool {
		self.fetchable
			&& self.url.as_deref().is_some_and(|url| !url.is_empty())
			&& self.sha256.as_deref().is_some_and(is_sha256)
	}

	/// Whether this is the remix folder, which is made at build time and never fetched.
	pub fn is_remix_folder(&self) -> bool {
		self.id == REMIX_FOLDER
	}
}

fn is_sha256(text: &str) -> bool {
	text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The kit's `sources.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalogue {
	/// Every source, in the kit's order.
	pub sources: Vec<SourceEntry>,
}

#[derive(Deserialize)]
struct Raw {
	schema: u32,
	sources: Vec<SourceEntry>,
}

impl Catalogue {
	/// Reads the text of `sources.json`.
	pub fn from_json(bytes: &[u8]) -> Result<Catalogue, SourcesError> {
		let raw: Raw = serde_json::from_slice(bytes)
			.map_err(|error| SourcesError::Catalogue(error.to_string()))?;
		if raw.schema != 1 {
			return Err(SourcesError::Catalogue(format!(
				"schema {} is not one this reader knows (1)",
				raw.schema
			)));
		}
		let mut seen = std::collections::BTreeSet::new();
		for source in &raw.sources {
			if !seen.insert(source.id.clone()) {
				return Err(SourcesError::Catalogue(format!(
					"the id {} is listed twice",
					source.id
				)));
			}
		}
		Ok(Catalogue {
			sources: raw.sources,
		})
	}

	/// Adds the remix folder as a source of its own, covering `covers` (the user's components).
	pub fn with_remix_folder(mut self, covers: Vec<String>) -> Catalogue {
		self.sources.retain(|source| !source.is_remix_folder());
		self.sources.push(SourceEntry {
			id: REMIX_FOLDER.to_string(),
			name: "Your remix folder (recipe, lock and your files)".to_string(),
			url: None,
			sha256: None,
			size: None,
			licence: "as declared in the remix".to_string(),
			covers,
			fetchable: false,
		});
		self
	}

	/// The source with this id.
	pub fn find(&self, id: &str) -> Option<&SourceEntry> {
		self.sources.iter().find(|source| source.id == id)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const JSON: &str = r#"{"schema":1,"sources":[
		{"id":"a","name":"A","url":"http://x/a.tar","sha256":null,"size":null,"licence":"MIT","covers":["a"],"fetchable":true},
		{"id":"b","name":"B","url":"http://x/b.tar","sha256":"0000000000000000000000000000000000000000000000000000000000000000","size":3,"licence":"MIT","covers":[],"fetchable":true}]}"#;

	#[test]
	fn a_null_pin_is_listed_and_not_fetchable() {
		let catalogue = Catalogue::from_json(JSON.as_bytes()).unwrap();
		assert!(!catalogue.find("a").unwrap().is_fetchable());
		assert!(catalogue.find("b").unwrap().is_fetchable());
	}

	#[test]
	fn a_pin_that_could_name_another_path_is_not_fetchable() {
		let mut entry = Catalogue::from_json(JSON.as_bytes())
			.unwrap()
			.find("b")
			.unwrap()
			.clone();
		entry.sha256 = Some("../../etc/passwd".to_string());
		assert!(!entry.is_fetchable());
	}

	#[test]
	fn another_schema_and_repeated_ids_are_refused() {
		assert!(Catalogue::from_json(br#"{"schema":2,"sources":[]}"#).is_err());
		let twice = r#"{"schema":1,"sources":[{"id":"a"},{"id":"a"}]}"#;
		assert!(Catalogue::from_json(twice.as_bytes()).is_err());
	}

	#[test]
	fn the_remix_folder_is_added_once() {
		let catalogue = Catalogue::from_json(JSON.as_bytes())
			.unwrap()
			.with_remix_folder(vec!["mine".to_string()])
			.with_remix_folder(vec!["mine".to_string()]);
		assert_eq!(
			catalogue
				.sources
				.iter()
				.filter(|s| s.is_remix_folder())
				.count(),
			1
		);
		assert!(!catalogue.find(REMIX_FOLDER).unwrap().is_fetchable());
	}
}
