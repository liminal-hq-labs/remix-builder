// The package's `source/` folder and its manifest.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! [`write_package_sources`]: puts each included archive into `out/licences/source/` (a hard
//! link within one file system, else a copy) and writes `source/manifest.json`.

use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::cache::{Cache, CacheState};
use crate::catalogue::{REMIX_FOLDER, SourceEntry};
use crate::error::SourcesError;

/// One line of `source/manifest.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEntry {
	/// The source's id.
	pub id: String,
	/// Its file name in `source/`.
	pub file: String,
	/// Where it came from; absent for the remix folder.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub url: Option<String>,
	/// Its SHA-256.
	pub sha256: String,
	/// Its size in bytes.
	pub size: u64,
	/// Its licence.
	pub licence: String,
	/// The inventory component ids it covers.
	pub covers: Vec<String>,
}

/// `source/manifest.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceManifest {
	/// Always 1.
	pub schema: u32,
	/// One entry per packaged source, by id.
	pub sources: Vec<ManifestEntry>,
}

impl SourceManifest {
	/// The manifest as written: tabs, a trailing newline.
	pub fn to_json(&self) -> String {
		let mut out = Vec::new();
		let formatter = serde_json::ser::PrettyFormatter::with_indent(b"\t");
		let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
		self.serialize(&mut serializer)
			.expect("a manifest always serializes");
		let mut text = String::from_utf8(out).expect("JSON is UTF-8");
		text.push('\n');
		text
	}
}

/// Writes the sources in `include` into `licences_out/source/` and the manifest beside them, and
/// removes anything else from `source/`. An id other than the remix folder must be in `cache`
/// (`sources.unfetched` otherwise); the remix folder needs `folder_tar`, the archive
/// [`crate::folder_tar`] made.
pub fn write_package_sources(
	include: &[&SourceEntry],
	cache: &Cache,
	folder_tar: Option<&Path>,
	licences_out: &Path,
) -> Result<SourceManifest, SourcesError> {
	let mut planned: Vec<(ManifestEntry, PathBuf)> = Vec::new();
	for entry in include {
		if entry.id == REMIX_FOLDER {
			let tar = folder_tar.ok_or_else(|| {
				SourcesError::Folder("the remix folder is included and its tar was not made".into())
			})?;
			let (sha256, size) = hash_file(tar)?;
			planned.push((
				ManifestEntry {
					id: entry.id.clone(),
					file: format!("{REMIX_FOLDER}.tar"),
					url: None,
					sha256,
					size,
					licence: entry.licence.clone(),
					covers: entry.covers.clone(),
				},
				tar.to_path_buf(),
			));
			continue;
		}
		let (Some(path), Some(sha256)) = (cache.file_path(entry), entry.sha256.clone()) else {
			return Err(SourcesError::NotFetched {
				id: entry.id.clone(),
			});
		};
		if cache.state(entry) != CacheState::Fetched {
			return Err(SourcesError::NotFetched {
				id: entry.id.clone(),
			});
		}
		let size = fs::metadata(&path)
			.map_err(|error| SourcesError::io(&path, error))?
			.len();
		planned.push((
			ManifestEntry {
				id: entry.id.clone(),
				file: file_name(entry, &sha256),
				url: entry.url.clone(),
				sha256,
				size,
				licence: entry.licence.clone(),
				covers: entry.covers.clone(),
			},
			path,
		));
	}
	planned.sort_by(|a, b| a.0.id.cmp(&b.0.id));

	let folder = licences_out.join("source");
	fs::create_dir_all(&folder).map_err(|error| SourcesError::io(&folder, error))?;
	let keep: BTreeSet<&str> = planned
		.iter()
		.map(|(entry, _)| entry.file.as_str())
		.collect();
	for stale in fs::read_dir(&folder).map_err(|error| SourcesError::io(&folder, error))? {
		let stale = stale.map_err(|error| SourcesError::io(&folder, error))?;
		let name = stale.file_name().to_string_lossy().to_string();
		let path = stale.path();
		let is_file = stale
			.file_type()
			.is_ok_and(|kind| kind.is_file() || kind.is_symlink());
		if is_file && !keep.contains(name.as_str()) {
			fs::remove_file(&path).map_err(|error| SourcesError::io(&path, error))?;
		}
	}
	for (entry, from) in &planned {
		let to = folder.join(&entry.file);
		if fs::symlink_metadata(&to).is_ok() {
			fs::remove_file(&to).map_err(|error| SourcesError::io(&to, error))?;
		}
		if fs::hard_link(from, &to).is_err() {
			fs::copy(from, &to).map_err(|error| SourcesError::io(&to, error))?;
		}
	}
	let manifest = SourceManifest {
		schema: 1,
		sources: planned.into_iter().map(|(entry, _)| entry).collect(),
	};
	let path = folder.join("manifest.json");
	fs::write(&path, manifest.to_json()).map_err(|error| SourcesError::io(&path, error))?;
	Ok(manifest)
}

/// `<id>-<first eight of the SHA-256><extension of the URL's file>`: `reactos-3f2a9c41.tar`.
fn file_name(entry: &SourceEntry, sha256: &str) -> String {
	let last = entry
		.url
		.as_deref()
		.and_then(|url| url.split(['?', '#']).next())
		.and_then(|url| url.rsplit('/').next())
		.unwrap_or("");
	let extension = ["tar.bz2", "tar.gz", "tar.xz", "tar.zst", "tar", "zip", "7z"]
		.into_iter()
		.find(|extension| {
			last.to_ascii_lowercase()
				.ends_with(&format!(".{extension}"))
		})
		.unwrap_or("tar");
	let id: String = entry
		.id
		.chars()
		.map(|c| {
			if c.is_ascii_alphanumeric() || c == '-' {
				c
			} else {
				'-'
			}
		})
		.collect();
	format!("{id}-{}.{extension}", &sha256[..8.min(sha256.len())])
}

fn hash_file(path: &Path) -> Result<(String, u64), SourcesError> {
	let mut file = fs::File::open(path).map_err(|error| SourcesError::io(path, error))?;
	let mut hasher = Sha256::new();
	let mut buffer = vec![0u8; 64 * 1024];
	let mut size = 0u64;
	loop {
		let read = file
			.read(&mut buffer)
			.map_err(|error| SourcesError::io(path, error))?;
		if read == 0 {
			return Ok((hex::encode(hasher.finalize()), size));
		}
		hasher.update(&buffer[..read]);
		size += read as u64;
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn names_keep_the_archive_kind() {
		let mut entry = SourceEntry {
			id: "wine-gecko".to_string(),
			name: String::new(),
			url: Some("https://dl.winehq.org/x/wine-mozilla-2.40-src.tar.bz2".to_string()),
			sha256: None,
			size: None,
			licence: String::new(),
			covers: Vec::new(),
			fetchable: true,
		};
		assert_eq!(
			file_name(&entry, &"ab".repeat(32)),
			"wine-gecko-abababab.tar.bz2"
		);
		entry.url = Some("https://github.com/x/archive/822e.tar?x=1".to_string());
		assert_eq!(
			file_name(&entry, &"cd".repeat(32)),
			"wine-gecko-cdcdcdcd.tar"
		);
	}

	/// The same vectors are in the engine's `test_packaged_names_are_the_ones_remix_sources_writes`,
	/// which names these files in `SOURCE.txt`.
	#[test]
	fn names_match_the_ones_the_engine_writes_in_source_txt() {
		let named = |id: &str, url: &str, sha256: &str| {
			let entry = SourceEntry {
				id: id.to_string(),
				name: String::new(),
				url: Some(url.to_string()),
				sha256: None,
				size: None,
				licence: String::new(),
				covers: Vec::new(),
				fetchable: true,
			};
			file_name(&entry, sha256)
		};
		let long = |head: &str| format!("{head}{}", "0".repeat(56));
		assert_eq!(
			named(
				"reactos",
				"https://x.invalid/a/reactos-0.4.16.tar.gz?dl=1",
				&long("3f2a9c41")
			),
			"reactos-3f2a9c41.tar.gz"
		);
		assert_eq!(
			named(
				"wine-gecko",
				"https://x.invalid/gecko.TAR.BZ2",
				&"cd".repeat(32)
			),
			"wine-gecko-cdcdcdcd.tar.bz2"
		);
		assert_eq!(
			named("odd_id.x", "https://x.invalid/blob", &"ef".repeat(32)),
			"odd-id-x-efefefef.tar"
		);
	}
}
