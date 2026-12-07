// List an extracted tree as `disc-tree.json` entries: every file with its size and SHA-256, sorted by byte order, case kept.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The file list of an extracted disc, as `disctree.py` writes it.

use std::io;
use std::path::Path;

use serde_json::{Value, json};

use crate::core::hashing::sha256_file;

/// Every file under `tree` (not symlinks), as `{"path", "size", "sha256"}` with `/` paths relative to it, sorted by the path's bytes.
pub fn list_tree(tree: &Path) -> io::Result<Vec<Value>> {
	let mut found: Vec<(String, u64, String)> = Vec::new();
	let mut stack = vec![(tree.to_path_buf(), String::new())];
	while let Some((folder, prefix)) = stack.pop() {
		for entry in std::fs::read_dir(&folder)? {
			let entry = entry?;
			let name = entry.file_name().to_string_lossy().into_owned();
			let relative = format!("{prefix}{name}");
			let meta = std::fs::symlink_metadata(entry.path())?;
			if meta.is_dir() {
				stack.push((entry.path(), format!("{relative}/")));
			} else if meta.is_file() {
				found.push((relative, meta.len(), sha256_file(&entry.path())?));
			}
		}
	}
	found.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
	Ok(found
		.into_iter()
		.map(|(path, size, sha256)| json!({"path": path, "size": size, "sha256": sha256}))
		.collect())
}

/// The whole `disc-tree.json` document.
pub fn document(tree: &Path) -> io::Result<Value> {
	Ok(json!({"schema": 1, "files": list_tree(tree)?}))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_listing_is_sorted_by_bytes_with_sizes_and_hashes() {
		let folder = tempfile::tempdir().unwrap();
		std::fs::create_dir_all(folder.path().join("i386")).unwrap();
		std::fs::write(folder.path().join("i386/b.txt"), b"hello\n").unwrap();
		std::fs::write(folder.path().join("B.TXT"), b"").unwrap();
		std::fs::write(folder.path().join("a.txt"), b"x").unwrap();
		let document = document(folder.path()).unwrap();
		assert_eq!(document["schema"], 1);
		let paths: Vec<&str> = document["files"]
			.as_array()
			.unwrap()
			.iter()
			.map(|entry| entry["path"].as_str().unwrap())
			.collect();
		assert_eq!(paths, ["B.TXT", "a.txt", "i386/b.txt"]);
		let entry = &document["files"][2];
		assert_eq!(entry["size"], 6);
		assert_eq!(
			entry["sha256"],
			"5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03"
		);
	}
}
