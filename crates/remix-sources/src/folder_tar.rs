// The remix folder as a reproducible tar (RMX-41).
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! [`folder_tar`]. Only `remix.toml`, `remix.lock.json`, `files/`, `wallpapers/`, `icons/`, `reg/`
//! and `licences/` go in, as regular files in byte order of their paths, with modification time 0,
//! owner 0:0, no owner names, mode 0644 or 0755 (by the owner's execute bit) and the ustar
//! format. Neither the files' times, their modes beyond the execute bit, the umask nor the
//! account that runs the tool can change a byte.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::SourcesError;

const FILES: [&str; 2] = ["remix.toml", "remix.lock.json"];
const FOLDERS: [&str; 5] = ["files", "wallpapers", "icons", "reg", "licences"];

/// Writes the tar of `folder` to `out` and returns its SHA-256.
pub fn folder_tar(folder: &Path, out: &Path) -> Result<String, SourcesError> {
	let mut found: Vec<(String, PathBuf)> = Vec::new();
	for name in FILES {
		let path = folder.join(name);
		if fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file()) {
			found.push((name.to_string(), path));
		}
	}
	for name in FOLDERS {
		walk(&folder.join(name), name, &mut found)?;
	}
	found.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));

	let part = out.with_extension("part");
	let file = File::create(&part).map_err(|error| SourcesError::io(&part, error))?;
	let mut builder = tar::Builder::new(HashWriter {
		inner: BufWriter::with_capacity(64 * 1024, file),
		hasher: Sha256::new(),
	});
	for (name, path) in &found {
		let meta = fs::metadata(path).map_err(|error| SourcesError::io(path, error))?;
		let mut header = tar::Header::new_ustar();
		header
			.set_path(name)
			.map_err(|error| SourcesError::Folder(format!("{name} cannot be packed: {error}")))?;
		header.set_size(meta.len());
		header.set_mode(if executable(&meta) { 0o755 } else { 0o644 });
		header.set_mtime(0);
		header.set_uid(0);
		header.set_gid(0);
		header.set_entry_type(tar::EntryType::Regular);
		header.set_cksum();
		let data = File::open(path).map_err(|error| SourcesError::io(path, error))?;
		builder
			.append(&header, data)
			.map_err(|error| SourcesError::io(path, error))?;
	}
	let mut writer = builder
		.into_inner()
		.map_err(|error| SourcesError::io(&part, error))?;
	writer
		.inner
		.flush()
		.map_err(|error| SourcesError::io(&part, error))?;
	let sum = hex::encode(writer.hasher.finalize_reset());
	drop(writer);
	fs::rename(&part, out).map_err(|error| SourcesError::io(out, error))?;
	Ok(sum)
}

fn walk(dir: &Path, name: &str, found: &mut Vec<(String, PathBuf)>) -> Result<(), SourcesError> {
	let Ok(entries) = fs::read_dir(dir) else {
		return Ok(());
	};
	for entry in entries {
		let entry = entry.map_err(|error| SourcesError::io(dir, error))?;
		let path = entry.path();
		let file_name = entry.file_name().into_string().map_err(|_| {
			SourcesError::Folder(format!("{} has a name that is not text", path.display()))
		})?;
		let name = format!("{name}/{file_name}");
		let kind = entry
			.file_type()
			.map_err(|error| SourcesError::io(&path, error))?;
		if kind.is_dir() {
			walk(&path, &name, found)?;
		} else if kind.is_file() {
			found.push((name, path));
		}
	}
	Ok(())
}

#[cfg(unix)]
fn executable(meta: &fs::Metadata) -> bool {
	use std::os::unix::fs::PermissionsExt;
	meta.permissions().mode() & 0o100 != 0
}

#[cfg(not(unix))]
fn executable(_meta: &fs::Metadata) -> bool {
	false
}

/// A writer that hashes what passes through it.
struct HashWriter<W: Write> {
	inner: W,
	hasher: Sha256,
}

impl<W: Write> Write for HashWriter<W> {
	fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
		let written = self.inner.write(buf)?;
		self.hasher.update(&buf[..written]);
		Ok(written)
	}

	fn flush(&mut self) -> std::io::Result<()> {
		self.inner.flush()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn folder(dir: &Path) {
		fs::create_dir_all(dir.join("files/Sunset")).unwrap();
		fs::create_dir_all(dir.join(".remix")).unwrap();
		fs::create_dir_all(dir.join("out")).unwrap();
		fs::write(dir.join("remix.toml"), "title = \"x\"\n").unwrap();
		fs::write(dir.join("files/Sunset/B.TXT"), "b").unwrap();
		fs::write(dir.join("files/Sunset/A.TXT"), "a").unwrap();
		fs::write(dir.join(".remix/journal.toml"), "state").unwrap();
		fs::write(dir.join("out/big.iso"), "no").unwrap();
	}

	#[test]
	fn only_the_folders_named_go_in_sorted() {
		let dir = tempfile::tempdir().unwrap();
		folder(dir.path());
		let out = dir.path().join("out/f.tar");
		let sum = folder_tar(dir.path(), &out).unwrap();
		let bytes = fs::read(&out).unwrap();
		assert_eq!(sum, hex::encode(Sha256::digest(&bytes)));
		let mut archive = tar::Archive::new(bytes.as_slice());
		let names: Vec<String> = archive
			.entries()
			.unwrap()
			.map(|entry| {
				let entry = entry.unwrap();
				assert_eq!(entry.header().mtime().unwrap(), 0);
				assert_eq!(entry.header().uid().unwrap(), 0);
				assert_eq!(entry.header().gid().unwrap(), 0);
				assert_eq!(entry.header().mode().unwrap(), 0o644);
				entry.path().unwrap().to_string_lossy().to_string()
			})
			.collect();
		assert_eq!(
			names,
			["files/Sunset/A.TXT", "files/Sunset/B.TXT", "remix.toml"]
		);
	}
}
