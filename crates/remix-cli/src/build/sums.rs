// SHA256SUMS: the sha256sum-format list of a folder's files.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `SHA256SUMS` writers, for `out/licences/` and for `out/`.

use std::path::Path;

use remix_model::{ModelError, hash_file};

use crate::error::CliError;

/// Every file under `root` as `/`-separated relative paths, sorted, skipping the top-level names
/// in `skip` and the top-level `SHA256SUMS`.
pub fn list(root: &Path, skip: &[&str]) -> Result<Vec<String>, CliError> {
	fn walk(root: &Path, dir: &Path, skip: &[&str], out: &mut Vec<String>) -> Result<(), CliError> {
		for entry in std::fs::read_dir(dir).map_err(|error| ModelError::io(dir, error))? {
			let entry = entry.map_err(|error| ModelError::io(dir, error))?;
			let path = entry.path();
			let relative = path
				.strip_prefix(root)
				.map(|p| p.to_string_lossy().replace('\\', "/"))
				.unwrap_or_default();
			if dir == root && (relative == "SHA256SUMS" || skip.contains(&relative.as_str())) {
				continue;
			}
			let kind = entry
				.file_type()
				.map_err(|error| ModelError::io(&path, error))?;
			if kind.is_dir() {
				walk(root, &path, skip, out)?;
			} else if kind.is_file() {
				out.push(relative);
			}
		}
		Ok(())
	}
	let mut out = Vec::new();
	walk(root, root, skip, &mut out)?;
	out.sort();
	Ok(out)
}

/// Writes `root/SHA256SUMS`, last, listing every file under `root` except the names in `skip`.
pub fn write(root: &Path, skip: &[&str]) -> Result<usize, CliError> {
	let names = list(root, skip)?;
	let mut text = String::new();
	for name in &names {
		let (sum, _) = hash_file(&root.join(name))?;
		text.push_str(&format!("{sum}  {name}\n"));
	}
	let path = root.join("SHA256SUMS");
	std::fs::write(&path, text).map_err(|error| ModelError::io(&path, error))?;
	Ok(names.len())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_list_is_sorted_and_leaves_out_what_is_skipped() {
		let dir = tempfile::tempdir().unwrap();
		let root = dir.path();
		std::fs::create_dir_all(root.join("b")).unwrap();
		std::fs::create_dir_all(root.join("skipme")).unwrap();
		std::fs::write(root.join("b/two"), "2").unwrap();
		std::fs::write(root.join("a"), "1").unwrap();
		std::fs::write(root.join("skipme/x"), "x").unwrap();
		std::fs::write(root.join("receipt.json"), "r").unwrap();
		let count = write(root, &["skipme", "receipt.json"]).unwrap();
		assert_eq!(count, 2);
		let text = std::fs::read_to_string(root.join("SHA256SUMS")).unwrap();
		let names: Vec<&str> = text
			.lines()
			.map(|l| l.split_once("  ").unwrap().1)
			.collect();
		assert_eq!(names, ["a", "b/two"]);
		assert!(
			text.starts_with("6b86b273ff34fce19d6b804eff5a3f5747ada4eaa22f1d49c01e52ddb7875b4b  a")
		);
		// A second write does not list the first.
		write(root, &["skipme", "receipt.json"]).unwrap();
		assert_eq!(
			std::fs::read_to_string(root.join("SHA256SUMS")).unwrap(),
			text
		);
	}
}
