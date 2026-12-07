// Read a disc: extract it with xorriso, walk the Primary Volume Descriptor's directory tree (the only tree FreeLoader reads) and read
// the El Torito boot entry.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Reading a disc, as `isoread.py` does: `extract_tree` runs `xorriso`, `read_primary_tree` and `boot_entry` read the image's own
//! structures with no tool at all.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::core::errors::EngineError;
use crate::host::process::{ToolCall, ToolRunner};
use crate::host::tools::Tools;

/// The size of a sector on a disc.
pub const SECTOR: u64 = 2048;

/// A disc that cannot be read (`base.missing` unless the caller says otherwise).
pub fn unreadable(message: impl Into<String>) -> EngineError {
	EngineError::new("base.missing", message)
}

/// The last `count` characters of `text`, as Python's `text[-count:]`.
pub fn tail_chars(text: &str, count: usize) -> String {
	let total = text.chars().count();
	text.chars().skip(total.saturating_sub(count)).collect()
}

/// Text a tool wrote, as Python's `text=True` reads it: bad bytes replaced, and `\r\n` and `\r` read as `\n`.
pub fn universal_newlines(bytes: &[u8]) -> String {
	String::from_utf8_lossy(bytes)
		.replace("\r\n", "\n")
		.replace('\r', "\n")
}

/// Read-only extraction of a disc into `tree` (which must not exist), writable afterwards. Empty folders are kept.
pub fn extract_tree(
	tools: &Tools,
	runner: &dyn ToolRunner,
	iso: &Path,
	tree: &Path,
) -> Result<(), EngineError> {
	let Some(xorriso) = tools.find("xorriso") else {
		return Err(EngineError::new(
			"tool.missing",
			"xorriso is not installed; it extracts the disc",
		)
		.with_subject("xorriso"));
	};
	if tree.exists() {
		return Err(EngineError::new(
			"folder.unsafe",
			format!("{} already exists", tree.display()),
		));
	}
	let call = ToolCall::new(
		xorriso.path,
		[
			"-osirrox".as_ref(),
			"on".as_ref(),
			"-indev".as_ref(),
			iso.as_os_str(),
			"-extract".as_ref(),
			"/".as_ref(),
			tree.as_os_str(),
		],
	);
	let output = runner.run(&call).map_err(|error| {
		unreadable(format!(
			"xorriso could not extract {}: {error}",
			iso.display()
		))
	})?;
	if output.code != Some(0) || !tree.is_dir() {
		let stderr = universal_newlines(&output.stderr);
		let said = if stderr.is_empty() {
			universal_newlines(&output.stdout)
		} else {
			stderr
		};
		return Err(unreadable(format!(
			"xorriso could not extract {}: {}",
			iso.display(),
			tail_chars(crate::disc::inf::strip(&said), 300)
		)));
	}
	make_writable(tree);
	Ok(())
}

fn writable_one(path: &Path) {
	let Ok(meta) = std::fs::symlink_metadata(path) else {
		return;
	};
	if meta.file_type().is_symlink() {
		return;
	}
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		let mut permissions = meta.permissions();
		let extra = if meta.is_dir() { 0o300 } else { 0o200 };
		permissions.set_mode(permissions.mode() | extra);
		let _ = std::fs::set_permissions(path, permissions);
	}
	#[cfg(not(unix))]
	{
		let mut permissions = meta.permissions();
		#[allow(clippy::permissions_set_readonly_false)]
		permissions.set_readonly(false);
		let _ = std::fs::set_permissions(path, permissions);
	}
}

fn walk_writable(path: &Path) {
	writable_one(path);
	if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
		&& let Ok(entries) = std::fs::read_dir(path)
	{
		for entry in entries.flatten() {
			walk_writable(&entry.path());
		}
	}
}

/// Makes every folder and file under `tree` (and `tree`) writable by its owner.
pub fn make_writable(tree: &Path) {
	walk_writable(tree);
}

/// Deletes a tree extracted from a disc, whose folders may be read-only.
pub fn remove_tree(tree: &Path) {
	if tree.exists() {
		make_writable(tree);
		let _ = std::fs::remove_dir_all(tree);
	}
}

/// One directory record: its raw name, where its data starts, its size and whether it is a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
	/// The name as the disc spells it.
	pub raw: Vec<u8>,
	/// The first sector of its data.
	pub extent: u32,
	/// Its size in bytes.
	pub size: u32,
	/// Whether it is a folder.
	pub is_folder: bool,
}

fn le32(data: &[u8], at: usize) -> Option<u32> {
	data.get(at..at + 4)
		.map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_at(image: &mut File, at: u64, length: usize) -> std::io::Result<Vec<u8>> {
	image.seek(SeekFrom::Start(at))?;
	let mut data = Vec::new();
	image.take(length as u64).read_to_end(&mut data)?;
	Ok(data)
}

/// The directory records of one folder, skipping `.` and `..`.
pub fn read_records(
	image: &mut File,
	extent: u32,
	length: u32,
) -> Result<Vec<Record>, EngineError> {
	let data = read_at(image, u64::from(extent) * SECTOR, length as usize)
		.map_err(|error| unreadable(format!("the disc cannot be read: {error}")))?;
	let mut records = Vec::new();
	let mut offset = 0usize;
	while offset < data.len() {
		let record_length = usize::from(data[offset]);
		if record_length == 0 {
			offset = (offset / SECTOR as usize + 1) * SECTOR as usize;
			continue;
		}
		let end = (offset + record_length).min(data.len());
		let record = &data[offset..end];
		let name_length = usize::from(*record.get(32).unwrap_or(&0));
		let name = record.get(33..33 + name_length).unwrap_or(&[]);
		if name != [0u8] && name != [1u8] {
			let (Some(start), Some(size), Some(flags)) =
				(le32(record, 2), le32(record, 10), record.get(25))
			else {
				return Err(unreadable("a directory record on the disc is too short"));
			};
			records.push(Record {
				raw: name.to_vec(),
				extent: start,
				size,
				is_folder: flags & 2 != 0,
			});
		}
		offset += record_length;
	}
	Ok(records)
}

/// Every path in the Primary Volume Descriptor's tree, keyed by the raw names joined with `/`, in the order they were found.
#[derive(Debug, Default, Clone)]
pub struct PrimaryTree {
	/// The paths in discovery order, each with its record.
	pub entries: Vec<(String, Record)>,
	index: HashMap<String, usize>,
}

impl PrimaryTree {
	/// The record at `path`.
	pub fn get(&self, path: &str) -> Option<&Record> {
		self.index.get(path).map(|&at| &self.entries[at].1)
	}

	/// Whether `path` is in the tree.
	pub fn contains(&self, path: &str) -> bool {
		self.index.contains_key(path)
	}

	fn insert(&mut self, path: String, record: Record) {
		match self.index.get(&path) {
			Some(&at) => self.entries[at].1 = record,
			None => {
				self.index.insert(path.clone(), self.entries.len());
				self.entries.push((path, record));
			}
		}
	}
}

/// Reads the whole tree of the disc at `iso`.
pub fn read_primary_tree(iso: &Path) -> Result<PrimaryTree, EngineError> {
	let mut image = File::open(iso)
		.map_err(|error| unreadable(format!("{} cannot be read: {error}", iso.display())))?;
	let descriptor = read_at(&mut image, 16 * SECTOR, SECTOR as usize)
		.map_err(|error| unreadable(format!("{} cannot be read: {error}", iso.display())))?;
	if descriptor.get(1..6) != Some(b"CD001") || descriptor.first() != Some(&1) {
		return Err(unreadable(format!(
			"{} has no primary volume descriptor at sector 16",
			iso.display()
		)));
	}
	let (Some(extent), Some(length)) = (le32(&descriptor, 158), le32(&descriptor, 166)) else {
		return Err(unreadable(format!(
			"{} has no primary volume descriptor at sector 16",
			iso.display()
		)));
	};
	let mut tree = PrimaryTree::default();
	let mut stack = vec![(String::new(), extent, length)];
	while let Some((prefix, extent, length)) = stack.pop() {
		for record in read_records(&mut image, extent, length)? {
			let path: String = prefix
				.chars()
				.chain(record.raw.iter().map(|&byte| char::from(byte)))
				.collect();
			if record.is_folder {
				stack.push((format!("{path}/"), record.extent, record.size));
			}
			tree.insert(path, record);
		}
	}
	Ok(tree)
}

/// The El Torito default entry: boot media type, load size in sectors, image LBA and platform id.
pub fn boot_entry(iso: &Path) -> Result<(u8, u16, u32, u8), EngineError> {
	let mut image = File::open(iso)
		.map_err(|error| unreadable(format!("{} cannot be read: {error}", iso.display())))?;
	let record = read_at(&mut image, 17 * SECTOR, SECTOR as usize)
		.map_err(|error| unreadable(format!("{} cannot be read: {error}", iso.display())))?;
	if record.get(7..30) != Some(b"EL TORITO SPECIFICATION") {
		return Err(unreadable(format!(
			"{} has no El Torito boot record at sector 17",
			iso.display()
		)));
	}
	let catalog = le32(&record, 71).unwrap_or(0);
	let block = read_at(&mut image, u64::from(catalog) * SECTOR, 64)
		.map_err(|error| unreadable(format!("{} cannot be read: {error}", iso.display())))?;
	let at = |index: usize| block.get(index).copied().unwrap_or(0);
	let platform = at(1);
	let media = at(32 + 1);
	let load_size = u16::from_le_bytes([at(32 + 6), at(32 + 7)]);
	let lba = le32(&block, 32 + 8).unwrap_or(0);
	Ok((media, load_size, lba, platform))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_file_that_is_not_a_disc_is_refused() {
		let folder = tempfile::tempdir().unwrap();
		let text = folder.path().join("x.iso");
		std::fs::write(&text, vec![0u8; 40000]).unwrap();
		assert_eq!(read_primary_tree(&text).unwrap_err().code, "base.missing");
		assert_eq!(boot_entry(&text).unwrap_err().code, "base.missing");
	}

	#[test]
	fn a_missing_file_is_base_missing() {
		let folder = tempfile::tempdir().unwrap();
		let gone = folder.path().join("gone.iso");
		assert_eq!(read_primary_tree(&gone).unwrap_err().code, "base.missing");
	}

	#[test]
	fn the_records_of_a_folder_skip_dot_and_dotdot_and_the_sector_padding() {
		let folder = tempfile::tempdir().unwrap();
		let path = folder.path().join("x.iso");
		let mut data = vec![0u8; 3 * SECTOR as usize];
		let mut put = |at: usize, name: &[u8], extent: u32, size: u32, flags: u8| {
			let length = 33 + name.len();
			data[at] = length as u8;
			data[at + 2..at + 6].copy_from_slice(&extent.to_le_bytes());
			data[at + 10..at + 14].copy_from_slice(&size.to_le_bytes());
			data[at + 25] = flags;
			data[at + 32] = name.len() as u8;
			data[at + 33..at + 33 + name.len()].copy_from_slice(name);
			at + length
		};
		let next = put(2 * SECTOR as usize, &[0], 2, 2048, 2);
		let next = put(next, &[1], 2, 2048, 2);
		let next = put(next, b"A.TXT;1", 9, 5, 0);
		put(next, b"SUB", 10, 2048, 2);
		std::fs::write(&path, &data).unwrap();
		let mut image = File::open(&path).unwrap();
		let records = read_records(&mut image, 2, 2048).unwrap();
		assert_eq!(records.len(), 2);
		assert_eq!(records[0].raw, b"A.TXT;1");
		assert!(!records[0].is_folder && records[1].is_folder);
		assert_eq!((records[0].extent, records[0].size), (9, 5));
	}

	#[test]
	fn tail_and_newline_rules_follow_python() {
		assert_eq!(tail_chars("abcdef", 3), "def");
		assert_eq!(tail_chars("ab", 3), "ab");
		assert_eq!(universal_newlines(b"a\r\nb\rc\n"), "a\nb\nc\n");
	}
}
