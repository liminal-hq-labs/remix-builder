// The packaged sources a build reads: the kit's catalogue, the cache and what to copy into the package.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The sources the recipe asks to package (`sources.include`), over the `remix-sources` crate.
//! The catalogue is the kit's `sources.json`; the cache is `WORK/sources/<sha256>` and is filled by
//! `remix licences fetch` (downloads are asked for first, RMX-23), never by a build, which opens no
//! socket. [`package`] puts the cached files into `licences/source/` with a manifest.

use std::path::Path;

use remix_model::kit::KitFiles;
use remix_sources::{Cache, CacheState, SourceEntry, write_package_sources};

use crate::error::CliError;

/// The sources the kit lists; none when the kit has no readable `sources.json`.
pub fn catalogue(kit: &KitFiles) -> Vec<SourceEntry> {
	kit.file("sources.json")
		.and_then(|bytes| remix_sources::Catalogue::from_json(bytes).ok())
		.map(|catalogue| catalogue.sources)
		.unwrap_or_default()
}

/// Whether the cache holds the source whole and checked.
pub fn fetched(work: &Path, source: &SourceEntry) -> bool {
	Cache::new(work).state(source) == CacheState::Fetched
}

/// Puts the cached sources into `package/source/` and writes `source/manifest.json`. Returns the
/// ids packaged; a source that is not in the cache is `sources.unfetched`.
pub fn package(
	work: &Path,
	sources: &[&SourceEntry],
	package: &Path,
) -> Result<Vec<String>, CliError> {
	let manifest =
		write_package_sources(sources, &Cache::new(work), None, package).map_err(|error| {
			let mut mapped = CliError::new(error.code(), error.to_string());
			if let remix_sources::SourcesError::NotFetched { id } = &error {
				mapped = mapped.arg("name", id.clone());
			}
			mapped
		})?;
	Ok(manifest.sources.into_iter().map(|entry| entry.id).collect())
}

#[cfg(test)]
mod tests {
	use super::*;
	use remix_model::kit::build_test_kit;
	use serde_json::Value;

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
		let sha = "ab".repeat(32);
		let kit = kit(
			dir.path(),
			&format!(
				r#"{{"schema":1,"sources":[{{"id":"reactos","name":"ReactOS","url":"https://example.invalid/r.tar","sha256":"{sha}","size":3,"licence":"GPL-2.0-or-later","covers":[],"fetchable":true}},{{"id":"wine","name":"Wine","url":null,"sha256":null,"size":null,"licence":"LGPL-2.1-or-later","covers":[],"fetchable":false}}]}}"#
			),
		);
		let all = catalogue(&kit);
		assert_eq!(all.len(), 2);
		assert!(!all[1].fetchable);
		assert!(!fetched(dir.path(), &all[0]));
		let error = package(dir.path(), &[&all[0]], &dir.path().join("none")).unwrap_err();
		assert_eq!(error.code, "sources.unfetched");
		let path = dir.path().join("sources").join(&sha);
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
		assert_eq!(manifest["sources"][0]["file"], "reactos-abababab.tar");
		assert_eq!(manifest["sources"][0]["size"], 3);
	}

	#[test]
	fn a_kit_without_a_readable_catalogue_lists_nothing() {
		let dir = tempfile::tempdir().unwrap();
		assert!(catalogue(&kit(dir.path(), "not json")).is_empty());
	}
}
