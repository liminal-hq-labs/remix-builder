// The base kit: a reproducible tar of JSON documents and notices the engine makes beside a disc.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The kit reader (`docs/briefs/engine/INTERFACES.md` "The kit"). It reads the tar whole, checks
//! `SHA256SUMS` against every other file, and gives the documents and notices as bytes. The kit
//! holds JSON and text, a few megabytes at most, so nothing is streamed.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::error::ModelError;

/// The identity and pins in `kit.json`.
#[derive(Clone, Debug, Deserialize)]
pub struct KitInfo {
	/// The base kind the kit was made for.
	pub kind: String,
	/// The disc the kit describes.
	pub iso: KitIso,
	/// The features detected on the disc.
	#[serde(default)]
	pub features: Vec<String>,
}

/// The disc a kit names.
#[derive(Clone, Debug, Deserialize)]
pub struct KitIso {
	/// Its SHA-256.
	pub sha256: String,
	/// Its size in bytes.
	#[serde(default)]
	pub size: u64,
}

/// A kit read into memory and checked against its own sums.
#[derive(Debug)]
pub struct KitFiles {
	files: BTreeMap<String, Vec<u8>>,
	info: KitInfo,
	sha256: String,
}

impl KitFiles {
	/// Reads the kit at `path`. A failure of its own sums is `kit.mismatch`.
	pub fn open(path: &Path) -> Result<KitFiles, ModelError> {
		let file = File::open(path).map_err(|error| ModelError::io(path, error))?;
		let mut bytes = Vec::new();
		let mut reader = std::io::BufReader::new(file);
		reader
			.read_to_end(&mut bytes)
			.map_err(|error| ModelError::io(path, error))?;
		let sha256 = hex::encode(Sha256::digest(&bytes));
		let mismatch = |detail: String| ModelError::KitMismatch { detail };
		let mut files = BTreeMap::new();
		let mut archive = tar::Archive::new(bytes.as_slice());
		for entry in archive
			.entries()
			.map_err(|error| mismatch(format!("not a tar file: {error}")))?
		{
			let mut entry = entry.map_err(|error| mismatch(format!("bad tar entry: {error}")))?;
			if !entry.header().entry_type().is_file() {
				continue;
			}
			let name = entry
				.path()
				.map_err(|error| mismatch(format!("bad name: {error}")))?
				.to_string_lossy()
				.trim_start_matches("./")
				.to_string();
			let mut data = Vec::new();
			entry
				.read_to_end(&mut data)
				.map_err(|error| mismatch(format!("{name}: {error}")))?;
			files.insert(name, data);
		}
		let sums = files
			.get("SHA256SUMS")
			.ok_or_else(|| mismatch("the kit has no SHA256SUMS".to_string()))?;
		check_sums(&files, sums)?;
		let info: KitInfo = serde_json::from_slice(
			files
				.get("kit.json")
				.ok_or_else(|| mismatch("the kit has no kit.json".to_string()))?,
		)
		.map_err(|error| mismatch(format!("kit.json: {error}")))?;
		Ok(KitFiles {
			files,
			info,
			sha256,
		})
	}

	/// The kit's identity and pins.
	pub fn info(&self) -> &KitInfo {
		&self.info
	}

	/// The SHA-256 of the kit file itself.
	pub fn sha256(&self) -> &str {
		&self.sha256
	}

	/// The features the kit's disc has.
	pub fn features(&self) -> BTreeSet<String> {
		self.info.features.iter().cloned().collect()
	}

	/// One file of the kit by name (`disc-tree.json`, `notices/README-AFTERGLOW.txt`).
	pub fn file(&self, name: &str) -> Option<&[u8]> {
		self.files.get(name).map(Vec::as_slice)
	}

	/// The names of the files under `notices/`, without the folder.
	pub fn notices(&self) -> Vec<String> {
		self.files
			.keys()
			.filter_map(|name| name.strip_prefix("notices/"))
			.map(str::to_string)
			.collect()
	}

	/// Fails with `kit.mismatch` unless the kit describes the disc with this SHA-256.
	pub fn check_disc(&self, iso_sha256: &str) -> Result<(), ModelError> {
		if self.info.iso.sha256 == iso_sha256 {
			Ok(())
		} else {
			Err(ModelError::KitMismatch {
				detail: "the kit was made for another disc".to_string(),
			})
		}
	}
}

fn check_sums(files: &BTreeMap<String, Vec<u8>>, sums: &[u8]) -> Result<(), ModelError> {
	let mismatch = |detail: String| ModelError::KitMismatch { detail };
	let text =
		std::str::from_utf8(sums).map_err(|_| mismatch("SHA256SUMS is not text".to_string()))?;
	let mut listed = BTreeSet::new();
	for line in text.lines().filter(|line| !line.trim().is_empty()) {
		let (sum, name) = line
			.split_once("  ")
			.or_else(|| line.split_once(" *"))
			.ok_or_else(|| mismatch(format!("a bad line in SHA256SUMS: {line}")))?;
		let data = files.get(name).ok_or_else(|| {
			mismatch(format!("{name} is listed in SHA256SUMS but not in the kit"))
		})?;
		if hex::encode(Sha256::digest(data)) != sum {
			return Err(mismatch(format!("{name} does not match its sum")));
		}
		listed.insert(name.to_string());
	}
	for name in files.keys() {
		if name != "SHA256SUMS" && !listed.contains(name) {
			return Err(mismatch(format!(
				"{name} is in the kit but not in SHA256SUMS"
			)));
		}
	}
	Ok(())
}

/// Builds a kit tar the way the engine does, for tests here and in other crates.
pub fn build_test_kit(files: &[(&str, &[u8])]) -> Vec<u8> {
	let mut sums = String::new();
	let mut sorted: Vec<_> = files.to_vec();
	sorted.sort_by_key(|(name, _)| *name);
	for (name, data) in &sorted {
		sums.push_str(&format!("{}  {name}\n", hex::encode(Sha256::digest(data))));
	}
	let mut all = sorted;
	all.push(("SHA256SUMS", sums.as_bytes()));
	all.sort_by_key(|(name, _)| *name);
	let mut builder = tar::Builder::new(Vec::new());
	for (name, data) in all {
		let mut header = tar::Header::new_gnu();
		header.set_size(data.len() as u64);
		header.set_mode(0o644);
		header.set_mtime(0);
		header.set_cksum();
		builder.append_data(&mut header, name, data).unwrap();
	}
	builder.into_inner().unwrap()
}

#[cfg(test)]
mod tests {
	use super::*;

	const KIT_JSON: &str = r#"{"schema":1,"kind":"afterglow-fork","iso":{"sha256":"abc","size":3},"features":["savers","typography"]}"#;

	fn write_kit(dir: &Path, extra: &[(&str, &[u8])]) -> std::path::PathBuf {
		let mut files = vec![("kit.json", KIT_JSON.as_bytes())];
		files.extend_from_slice(extra);
		let path = dir.join("kit.tar");
		std::fs::write(&path, build_test_kit(&files)).unwrap();
		path
	}

	#[test]
	fn a_good_kit_reads() {
		let dir = tempfile::tempdir().unwrap();
		let path = write_kit(
			dir.path(),
			&[
				("sources.json", b"{}"),
				("notices/README-AFTERGLOW.txt", b"hi"),
			],
		);
		let kit = KitFiles::open(&path).unwrap();
		assert_eq!(kit.info().kind, "afterglow-fork");
		assert!(kit.features().contains("typography"));
		assert_eq!(kit.file("sources.json"), Some(&b"{}"[..]));
		assert_eq!(kit.notices(), vec!["README-AFTERGLOW.txt"]);
		assert!(kit.check_disc("abc").is_ok());
		assert_eq!(kit.check_disc("zzz").unwrap_err().code(), "kit.mismatch");
		assert_eq!(kit.sha256().len(), 64);
	}

	#[test]
	fn a_changed_file_fails_the_sums() {
		let dir = tempfile::tempdir().unwrap();
		let sums = format!("{}  a.json\n", hex::encode(Sha256::digest(b"1")));
		let mut builder = tar::Builder::new(Vec::new());
		for (name, data) in [
			("SHA256SUMS", sums.as_bytes()),
			("a.json", b"2"),
			("kit.json", KIT_JSON.as_bytes()),
		] {
			let mut header = tar::Header::new_gnu();
			header.set_size(data.len() as u64);
			header.set_mode(0o644);
			header.set_cksum();
			builder.append_data(&mut header, name, data).unwrap();
		}
		let path = dir.path().join("bad.tar");
		std::fs::write(&path, builder.into_inner().unwrap()).unwrap();
		let error = KitFiles::open(&path).unwrap_err();
		assert_eq!(error.code(), "kit.mismatch");
		assert!(error.to_string().contains("a.json"));
	}

	#[test]
	fn a_file_missing_from_the_sums_is_refused() {
		let dir = tempfile::tempdir().unwrap();
		let mut builder = tar::Builder::new(Vec::new());
		for (name, data) in [("kit.json", KIT_JSON.as_bytes()), ("SHA256SUMS", b"")] {
			let mut header = tar::Header::new_gnu();
			header.set_size(data.len() as u64);
			header.set_mode(0o644);
			header.set_cksum();
			builder.append_data(&mut header, name, data).unwrap();
		}
		let path = dir.path().join("k.tar");
		std::fs::write(&path, builder.into_inner().unwrap()).unwrap();
		assert_eq!(KitFiles::open(&path).unwrap_err().code(), "kit.mismatch");
	}

	#[test]
	fn something_that_is_not_a_tar_is_refused() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("x.tar");
		std::fs::write(&path, b"not a tar at all, just words").unwrap();
		assert_eq!(KitFiles::open(&path).unwrap_err().code(), "kit.mismatch");
	}
}
