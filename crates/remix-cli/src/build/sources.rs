// The packaged sources a build reads: the kit's catalogue, the cache and what to copy into the package.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The sources the recipe asks to package (`sources.include`). The catalogue is the kit's
//! `sources.json`; the cache is `WORK/sources/<sha256>` and is filled by `remix licences fetch`
//! (downloads are asked for first, RMX-23), never by a build. [`package`] copies the cached files
//! into `licences/source/` with a manifest.

use std::path::{Path, PathBuf};

use remix_model::kit::KitFiles;
use remix_model::{ModelError, hash_file};
use serde_json::{Value, json};

use crate::error::CliError;

/// One entry of the kit's `sources.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
	/// Its id.
	pub id: String,
	/// Its name.
	pub name: String,
	/// Where to download it.
	pub url: Option<String>,
	/// Its SHA-256, once measured.
	pub sha256: Option<String>,
	/// Its size, once measured.
	pub size: Option<u64>,
	/// Whether it may be fetched at all.
	pub fetchable: bool,
}

/// The sources the kit lists.
pub fn catalogue(kit: &KitFiles) -> Vec<Source> {
	let Some(document) = kit
		.file("sources.json")
		.and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok())
	else {
		return Vec::new();
	};
	document
		.get("sources")
		.and_then(Value::as_array)
		.into_iter()
		.flatten()
		.filter_map(|entry| {
			let text = |key: &str| entry.get(key).and_then(Value::as_str).map(str::to_string);
			Some(Source {
				id: text("id")?,
				name: text("name").unwrap_or_else(|| text("id").unwrap_or_default()),
				url: text("url"),
				sha256: text("sha256"),
				size: entry.get("size").and_then(Value::as_u64),
				fetchable: entry
					.get("fetchable")
					.and_then(Value::as_bool)
					.unwrap_or(true),
			})
		})
		.collect()
}

/// Where a fetched source lives.
pub fn cache_path(work: &Path, sha256: &str) -> PathBuf {
	work.join("sources").join(sha256)
}

/// Whether the cache holds the source whole.
pub fn fetched(work: &Path, source: &Source) -> bool {
	source.sha256.as_deref().is_some_and(|sha| {
		let path = cache_path(work, sha);
		path.is_file()
			&& source
				.size
				.is_none_or(|size| path.metadata().is_ok_and(|meta| meta.len() == size))
	})
}

/// Copies the cached sources into `package/source/` and writes `source/manifest.json`.
/// Returns the ids packaged.
pub fn package(work: &Path, sources: &[&Source], package: &Path) -> Result<Vec<String>, CliError> {
	let folder = package.join("source");
	std::fs::create_dir_all(&folder).map_err(|error| ModelError::io(&folder, error))?;
	let mut manifest = Vec::new();
	let mut ids = Vec::new();
	for source in sources {
		let Some(sha) = source.sha256.as_deref() else {
			continue;
		};
		let from = cache_path(work, sha);
		let file = format!("{}-{}", source.id, &sha[..sha.len().min(12)]);
		let to = folder.join(&file);
		std::fs::copy(&from, &to).map_err(|error| ModelError::io(&from, error))?;
		let (found, size) = hash_file(&to)?;
		manifest.push(json!({
			"id": source.id,
			"name": source.name,
			"file": file,
			"url": source.url,
			"sha256": found,
			"size": size,
		}));
		ids.push(source.id.clone());
	}
	let text = serde_json::to_string_pretty(&json!({"schema": 1, "sources": manifest}))
		.expect("a manifest serializes");
	let path = folder.join("manifest.json");
	std::fs::write(&path, text + "\n").map_err(|error| ModelError::io(&path, error))?;
	Ok(ids)
}

#[cfg(test)]
mod tests {
	use super::*;
	use remix_model::kit::build_test_kit;

	fn kit(dir: &Path, sources: &str) -> KitFiles {
		let bytes = build_test_kit(&[
			(
				"kit.json",
				br#"{"kind":"afterglow-fork","iso":{"sha256":"a"}}"#,
			),
			("sources.json", sources.as_bytes()),
		]);
		let path = dir.join("kit.tar");
		std::fs::write(&path, bytes).unwrap();
		KitFiles::open(&path).unwrap()
	}

	#[test]
	fn the_catalogue_reads_the_kit_and_the_cache_decides_what_is_fetched() {
		let dir = tempfile::tempdir().unwrap();
		let kit = kit(
			dir.path(),
			r#"{"schema":1,"sources":[{"id":"reactos","name":"ReactOS","url":"https://example.invalid/r.tar","sha256":"abcdef0123456789","size":3,"fetchable":true},{"id":"wine","name":"Wine","url":null,"sha256":null,"size":null,"fetchable":false}]}"#,
		);
		let all = catalogue(&kit);
		assert_eq!(all.len(), 2);
		assert!(!all[1].fetchable);
		assert!(!fetched(dir.path(), &all[0]));
		let path = cache_path(dir.path(), "abcdef0123456789");
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, "abc").unwrap();
		assert!(fetched(dir.path(), &all[0]));
		assert!(!fetched(dir.path(), &all[1]));
		let out = dir.path().join("pkg");
		let ids = package(dir.path(), &[&all[0]], &out).unwrap();
		assert_eq!(ids, ["reactos"]);
		let manifest: Value =
			serde_json::from_slice(&std::fs::read(out.join("source/manifest.json")).unwrap())
				.unwrap();
		assert_eq!(manifest["sources"][0]["file"], "reactos-abcdef012345");
		assert_eq!(manifest["sources"][0]["size"], 3);
	}
}
