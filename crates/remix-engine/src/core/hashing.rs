// SHA-256 of a file and `sha256sum`-format sums: write them for a folder of outputs, and check a file of them.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! SHA-256 hashing and `sha256sum` files.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// A sums file or input that cannot be read.
#[derive(Debug)]
pub struct SumsError(pub String);

impl fmt::Display for SumsError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

impl std::error::Error for SumsError {}

/// The lower-case hex SHA-256 of the bytes.
pub fn sha256_bytes(bytes: &[u8]) -> String {
	hex::encode(Sha256::digest(bytes))
}

/// The lower-case hex SHA-256 of a file, read in 1 MiB blocks.
pub fn sha256_file(path: &Path) -> io::Result<String> {
	let mut source = File::open(path)?;
	let mut digest = Sha256::new();
	let mut block = vec![0u8; 1 << 20];
	loop {
		let read = source.read(&mut block)?;
		if read == 0 {
			break;
		}
		digest.update(&block[..read]);
	}
	Ok(hex::encode(digest.finalize()))
}

/// What a check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckResult {
	/// Files that were present and hashed.
	pub checked: usize,
	/// Names whose hash differs.
	pub failed: Vec<String>,
	/// Names that are not files.
	pub missing: Vec<String>,
}

impl CheckResult {
	/// Nothing failed or is missing.
	pub fn ok(&self) -> bool {
		self.failed.is_empty() && self.missing.is_empty()
	}
}

fn files_under(folder: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
	for entry in fs::read_dir(folder)? {
		let entry = entry?;
		let path = entry.path();
		let kind = entry.file_type()?;
		if kind.is_dir() {
			files_under(&path, files)?;
		} else if path.is_file() {
			files.push(path);
		}
	}
	Ok(())
}

/// The files named, with each folder replaced by the files under it, sorted by path (component by component).
pub fn list_files(paths: &[PathBuf]) -> Result<Vec<PathBuf>, SumsError> {
	let mut files = Vec::new();
	for path in paths {
		if path.is_dir() {
			files_under(path, &mut files)
				.map_err(|error| SumsError(format!("{}: {error}", path.display())))?;
		} else if path.is_file() {
			files.push(path.clone());
		} else {
			return Err(SumsError(format!(
				"{}: no such file or folder",
				path.display()
			)));
		}
	}
	files.sort();
	Ok(files)
}

/// `sha256sum`-format lines (`HASH  NAME`, binary mode off). Names are relative to `base` when given.
pub fn sums_text(paths: &[PathBuf], base: Option<&Path>) -> Result<String, SumsError> {
	let mut text = String::new();
	for path in list_files(paths)? {
		let name = match base {
			Some(base) => path.strip_prefix(base).map_err(|_| {
				SumsError(format!(
					"{} is not under {}",
					path.display(),
					base.display()
				))
			})?,
			None => path.as_path(),
		};
		let digest = sha256_file(&path)
			.map_err(|error| SumsError(format!("{}: {error}", path.display())))?;
		let name = name
			.to_string_lossy()
			.replace(std::path::MAIN_SEPARATOR, "/");
		text.push_str(&format!("{digest}  {name}\n"));
	}
	Ok(text)
}

/// Checks every line of a sums file. Names are relative to `base`, else to the sums file's folder.
pub fn check_sums(sums_file: &Path, base: Option<&Path>) -> Result<CheckResult, SumsError> {
	let root = match base {
		Some(base) => base.to_path_buf(),
		None => sums_file
			.parent()
			.map(Path::to_path_buf)
			.unwrap_or_default(),
	};
	let text = fs::read_to_string(sums_file)
		.map_err(|error| SumsError(format!("{}: {error}", sums_file.display())))?;
	let mut result = CheckResult {
		checked: 0,
		failed: Vec::new(),
		missing: Vec::new(),
	};
	for (index, line) in text.lines().enumerate() {
		if line.trim().is_empty() {
			continue;
		}
		let Some((expected, name)) = line
			.split_once("  ")
			.filter(|(expected, _)| expected.chars().count() == 64)
		else {
			return Err(SumsError(format!(
				"{}, line {}: not a sha256sum line",
				sums_file.display(),
				index + 1
			)));
		};
		let target = root.join(name.trim_start_matches('*'));
		if !target.is_file() {
			result.missing.push(name.to_string());
			continue;
		}
		result.checked += 1;
		let found = sha256_file(&target)
			.map_err(|error| SumsError(format!("{}: {error}", target.display())))?;
		if found != expected {
			result.failed.push(name.to_string());
		}
	}
	Ok(result)
}

#[cfg(test)]
mod tests {
	use super::*;

	const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

	#[test]
	fn sha256_file_hashes_the_bytes() {
		let folder = tempfile::tempdir().unwrap();
		fs::write(folder.path().join("abc"), b"abc").unwrap();
		assert_eq!(sha256_file(&folder.path().join("abc")).unwrap(), ABC);
		assert_eq!(sha256_bytes(b"abc"), ABC);
	}

	#[test]
	fn sums_text_lists_folders_sorted_with_relative_names() {
		let folder = tempfile::tempdir().unwrap();
		let root = folder.path();
		fs::create_dir(root.join("b")).unwrap();
		fs::write(root.join("b/two"), b"abc").unwrap();
		fs::write(root.join("a"), b"abc").unwrap();
		fs::write(root.join("a.txt"), b"abc").unwrap();
		// Sorted by path component, so `a`, `a.txt`, then `b/two`.
		assert_eq!(
			sums_text(&[root.to_path_buf()], Some(root)).unwrap(),
			format!("{ABC}  a\n{ABC}  a.txt\n{ABC}  b/two\n")
		);
		assert_eq!(sums_text(&[], None).unwrap(), "");
	}

	#[test]
	fn a_missing_input_is_an_error() {
		let folder = tempfile::tempdir().unwrap();
		let error = list_files(&[folder.path().join("nope")]).unwrap_err();
		assert!(error.0.contains("no such file"), "{error}");
	}

	#[test]
	fn check_sums_reports_failures_missing_files_and_bad_lines() {
		let folder = tempfile::tempdir().unwrap();
		let root = folder.path();
		fs::write(root.join("good"), b"abc").unwrap();
		fs::write(root.join("bad"), b"abd").unwrap();
		let sums = root.join("SHA256SUMS");
		fs::write(&sums, format!("{ABC}  good\n{ABC}  bad\n{ABC}  gone\n\n")).unwrap();
		let result = check_sums(&sums, None).unwrap();
		assert_eq!(
			(
				result.checked,
				result.failed.clone(),
				result.missing.clone(),
				result.ok()
			),
			(2, vec!["bad".to_string()], vec!["gone".to_string()], false)
		);
		fs::write(&sums, format!("{ABC}  good\n")).unwrap();
		assert!(check_sums(&sums, None).unwrap().ok());
		fs::write(&sums, "not a sum\n").unwrap();
		assert!(check_sums(&sums, None).unwrap_err().0.contains("line 1"));
	}
}
