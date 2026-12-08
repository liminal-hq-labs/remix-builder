// Write a disc from a file tree the way the fork's own build does, and read it back: ISO 9660:1999 names (level 4), no Rock Ridge, no
// Joliet, the no-emulation El Torito entry for `loader/isoboot.bin` and the isohybrid boot record from `loader/isombr.bin`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The disc writer, as `isowrite.py` has it. FreeLoader reads only the Primary Volume Descriptor's directory tree, compares each name with
//! `_stricmp` after cutting at `;`, and does not remove the trailing dot that ISO 9660 levels 1 to 3 add to a name with no extension, so a
//! writer's default `SYSTEM.;1` is never `system`. The fork's `mkisofs -iso-level 4` stores names exactly as given. FreeLoader also copies a
//! name into a 32-byte buffer with no bounds check, so a name of 32 characters or more in a folder it searches overflows its stack.
//! `-boot-info-table` is never used: it overwrites boot code in `isoboot.bin`. See `docs/iso.md`.
//!
//! Two writes of one tree with one writer are byte for byte the same: every file time is the epoch, the volume descriptors' dates and every
//! directory record's date are the epoch, cdrtools' "MKI" sector (the build time and the command line) is blanked, files are given to the
//! writer in a fixed order with a fixed weight, and the hybrid boot record has a fixed disk id. The writer is also told its system
//! identifier (`-sysid LINUX`), which it would otherwise take from the host's name, so a Windows or macOS engine writes the Linux bytes.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::cab::PathFlavour;
use super::inf::{is_space, py_path, strip};
use super::isoread::{
	Record, SECTOR, boot_entry, read_primary_tree, read_records, tail_chars, universal_newlines,
};
use crate::core::errors::EngineError;
use crate::core::log::civil;
use crate::host::process::{ToolCall, ToolRunner};
use crate::host::tools::Tools;

/// The boot image's path on the disc.
pub const BOOT_IMAGE: &str = "loader/isoboot.bin";
/// The isohybrid boot code's path in the tree.
pub const HYBRID_CODE: &str = "loader/isombr.bin";
/// The boot catalogue's name, hidden from the directory tree.
pub const BOOT_CATALOG: &str = "boot.catalog";
/// The boot sector's own files first on the disc, as the fork's `bootfiles.sort` orders them.
pub const SORT_FILES: [(&str, i64); 3] = [
	(BOOT_CATALOG, 4),
	(BOOT_IMAGE, 3),
	("loader/isobtrt.bin", 2),
];
const HYBRID_HEADS: u64 = 64;
const HYBRID_SECTORS: u64 = 32;
const HYBRID_PARTITION_TYPE: u8 = 0x96;
/// Fixed, so the output is reproducible; isohybrid picks a random one.
const HYBRID_DISK_ID: u32 = 0x4C49_4847;
/// FreeLoader copies a name into `CHAR Name[32]`, so a name of this many characters or more overflows it.
pub const FREELOADER_NAME_LIMIT: usize = 32;
/// The folders FreeLoader reads while it boots Setup and the live environment.
pub const FREELOADER_FOLDERS: [&str; 10] = [
	"",
	"loader",
	"i386",
	"i386/system32",
	"i386/system32/config",
	"i386/system32/drivers",
	"reactos",
	"reactos/system32",
	"reactos/system32/config",
	"reactos/system32/drivers",
];
/// The files FreeLoader and Setup open by name; each must be found under FreeLoader's own comparison.
pub const BOOT_PATH: [&str; 8] = [
	"loader/freeldr.sys",
	"freeldr.ini",
	"i386/txtsetup.sif",
	"i386/unattend.inf",
	"i386/reactos.cab",
	"reactos/system32/config/system",
	"reactos/system32/ntoskrnl.exe",
	"reactos/system32/drivers/cdfs.sys",
];
/// The writers, in the order they are looked for.
pub const WRITER_NAMES: [&str; 2] = ["mkisofs", "genisoimage"];
/// The system identifier every write is given: the name the Linux writers use for themselves.
pub const SYSTEM_ID: &str = "LINUX";
const BLOCK: usize = 1 << 20;

/// Each file's `(size, sha256)` by its path on the disc.
pub type Planned = BTreeMap<String, (u64, String)>;

/// The ISO writer program: cdrtools `mkisofs` (version 3) or cdrkit `genisoimage` (1.1.x, also installed as `mkisofs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Writer {
	/// The program's real path.
	pub path: PathBuf,
	/// `mkisofs` or `genisoimage`.
	pub name: String,
	/// The version it reports.
	pub version: String,
}

impl Writer {
	/// `mkisofs 3.02a09`.
	pub fn identity(&self) -> String {
		format!("{} {}", self.name, self.version)
	}

	/// cdrtools has `-duplicates-once` and `-eltorito-boot`; cdrkit has `-b` and `-c`.
	pub fn cdrtools(&self) -> bool {
		self.name == "mkisofs"
	}
}

/// The writer's name and version from its `-version` output. cdrkit is `genisoimage` 1.1.x, but the `mkisofs` link it installs reports
/// itself as `mkisofs 2.01`; only cdrtools reports 3.x, so anything older is cdrkit and is named `genisoimage`.
pub fn parse_writer_version(text: &str) -> Option<(String, String)> {
	let rest = text.trim_start_matches(is_space);
	let (name, rest) = if let Some(rest) = rest.strip_prefix("mkisofs") {
		("mkisofs", rest)
	} else {
		("genisoimage", rest.strip_prefix("genisoimage")?)
	};
	let after = rest.trim_start_matches(is_space);
	if after.len() == rest.len() {
		return None; // the name must be followed by white space
	}
	let version: String = after.chars().take_while(|c| !is_space(*c)).collect();
	if version.is_empty() {
		return None;
	}
	let name = if version.starts_with("3.") {
		name
	} else {
		"genisoimage"
	};
	Some((name.to_string(), version))
}

/// The first ISO writer on the path, cdrtools first, each real path once.
pub fn detect_writer(tools: &Tools, runner: &dyn ToolRunner) -> Result<Writer, EngineError> {
	let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
	for name in WRITER_NAMES {
		let Some(found) = tools.find(name) else {
			continue;
		};
		// Debian's `mkisofs` links to `genisoimage`, and Arch's `genisoimage` to `mkisofs`.
		let path = std::fs::canonicalize(&found.path).unwrap_or(found.path);
		if !seen.insert(path.clone()) {
			continue;
		}
		let mut call = ToolCall::new(path.clone(), ["-version"]);
		call.timeout = Some(Duration::from_secs(20));
		let Ok(done) = runner.run(&call) else {
			continue;
		};
		let said = format!(
			"{}{}",
			universal_newlines(&done.stdout),
			universal_newlines(&done.stderr)
		);
		if let Some((name, version)) = parse_writer_version(&said) {
			return Ok(Writer {
				path,
				name,
				version,
			});
		}
	}
	Err(EngineError::new(
		"tool.missing",
		"no ISO writer is installed: install cdrtools (mkisofs) or cdrkit (genisoimage)",
	)
	.with_subject("mkisofs"))
}

/// The writer's command line, with the fork's own flags: level 4 names, the boot catalogue hidden, a 4-sector no-emulation boot image, no
/// Rock Ridge, no Joliet and no boot info table, and every file given by a path list in a fixed order.
pub fn writer_command(
	writer: &Writer,
	out: &OsString,
	sort_file: &OsString,
	path_list: &OsString,
	volume: &str,
	publisher: &str,
) -> Vec<OsString> {
	let mut command: Vec<OsString> = [
		"-quiet",
		"-o",
		"",
		"-iso-level",
		"4",
		"-publisher",
		publisher,
		"-preparer",
		publisher,
		"-volid",
		volume,
		"-volset",
		volume,
		"-sysid",
		SYSTEM_ID,
	]
	.iter()
	.map(OsString::from)
	.collect();
	command[2] = out.clone();
	let more: &[&str] = if writer.cdrtools() {
		&["-eltorito-platform", "x86", "-eltorito-boot", BOOT_IMAGE]
	} else {
		&["-b", BOOT_IMAGE, "-c", BOOT_CATALOG]
	};
	command.extend(more.iter().map(OsString::from));
	command.extend(
		[
			"-no-emul-boot",
			"-boot-load-size",
			"4",
			"-hide",
			BOOT_CATALOG,
			"-sort",
		]
		.iter()
		.map(OsString::from),
	);
	command.push(sort_file.clone());
	if writer.cdrtools() {
		command.push("-duplicates-once".into());
	}
	command.extend(
		["-no-cache-inodes", "-graft-points", "-path-list"]
			.iter()
			.map(OsString::from),
	);
	command.push(path_list.clone());
	command
}

/// A name or path as the writer's graft-point syntax wants it: `\` and `=` escaped.
pub fn graft_name(text: &str) -> String {
	text.replace('\\', "\\\\").replace('=', "\\=")
}

/// One thing under the tree: its `/` path from the tree, and whether it is a folder (a link is never one).
struct Item {
	name: String,
	folder: bool,
	empty: bool,
}

fn walk(base: &Path, folder: &Path, out: &mut Vec<Item>) -> std::io::Result<()> {
	for entry in std::fs::read_dir(folder)? {
		let entry = entry?;
		let path = entry.path();
		let kind = entry.file_type()?;
		let name = path
			.strip_prefix(base)
			.unwrap_or(&path)
			.components()
			.map(|part| part.as_os_str().to_string_lossy().into_owned())
			.collect::<Vec<_>>()
			.join("/");
		if kind.is_dir() {
			let empty = std::fs::read_dir(&path)?.next().is_none();
			out.push(Item {
				name,
				folder: true,
				empty,
			});
			walk(base, &path, out)?;
		} else {
			out.push(Item {
				name,
				folder: false,
				empty: false,
			});
		}
	}
	Ok(())
}

fn items(tree: &Path) -> Result<Vec<Item>, EngineError> {
	let mut found = Vec::new();
	walk(tree, tree, &mut found).map_err(|error| {
		EngineError::new(
			"folder.unsafe",
			format!("{} cannot be read: {error}", py_path(tree)),
		)
		.with_subject(py_path(tree))
	})?;
	found.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
	Ok(found)
}

fn spell(flavour: PathFlavour, path: &Path) -> String {
	flavour.arg(path).to_string_lossy().into_owned()
}

/// `-path-list` lines (`disc path=real path`) for every file and every empty folder, in byte order of the names, so a folder's place on
/// the disc follows its first name and not the filesystem's read order. A folder with files in it is not listed.
pub fn path_list_text(tree: &Path, flavour: PathFlavour) -> Result<String, EngineError> {
	let mut text = String::new();
	for item in items(tree)? {
		if item.folder && !item.empty {
			continue;
		}
		let real = spell(flavour, &tree.join(&item.name));
		text.push_str(&format!(
			"{}={}\n",
			graft_name(&item.name),
			graft_name(&real)
		));
	}
	Ok(text)
}

/// The writer's `-sort` file: a weight for every file, so the layout depends on the names and nothing else. The boot files keep their
/// weights, 4 to 2 (higher is placed first); every other file gets 1, 0, -1 and so on in byte order of its path, so no two files tie.
pub fn sort_file_text(tree: &Path, flavour: PathFlavour) -> Result<String, EngineError> {
	let base = spell(flavour, tree);
	let mut text = String::new();
	for (name, weight) in SORT_FILES {
		text.push_str(&format!("{base}/{name} {weight}\n"));
	}
	let pinned: Vec<&str> = SORT_FILES.iter().map(|(name, _)| *name).collect();
	let mut rank = 0i64;
	for item in items(tree)? {
		if item.folder || pinned.contains(&item.name.as_str()) {
			continue;
		}
		text.push_str(&format!("{base}/{} {}\n", item.name, 1 - rank));
		rank += 1;
	}
	Ok(text)
}

/// Sets the time of the tree and everything under it to `epoch`, links themselves rather than what they point at.
pub fn fix_times(tree: &Path, epoch: i64) -> std::io::Result<()> {
	let time = filetime::FileTime::from_unix_time(epoch, 0);
	fn walk(path: &Path, time: filetime::FileTime) -> std::io::Result<()> {
		filetime::set_symlink_file_times(path, time, time)?;
		if std::fs::symlink_metadata(path)?.is_dir() {
			for entry in std::fs::read_dir(path)? {
				walk(&entry?.path(), time)?;
			}
		}
		Ok(())
	}
	walk(tree, time)
}

/// Refuses a tree with a name FreeLoader would overflow its buffer on: 32 characters or more in a folder it searches.
pub fn check_tree_names(tree: &Path) -> Result<(), EngineError> {
	let mut problems: Vec<String> = Vec::new();
	for folder in FREELOADER_FOLDERS {
		let directory = if folder.is_empty() {
			tree.to_path_buf()
		} else {
			tree.join(folder)
		};
		if !directory.is_dir() {
			continue;
		}
		let mut names: Vec<String> = std::fs::read_dir(&directory)
			.map_err(|error| {
				EngineError::new(
					"folder.unsafe",
					format!("{} cannot be read: {error}", py_path(&directory)),
				)
			})?
			.flatten()
			.map(|entry| entry.file_name().to_string_lossy().into_owned())
			.collect();
		names.sort();
		for name in names {
			let length = name.chars().count();
			if length >= FREELOADER_NAME_LIMIT {
				let prefix = if folder.is_empty() {
					String::new()
				} else {
					format!("{folder}/")
				};
				problems.push(format!("{prefix}{name} ({length} characters)"));
			}
		}
	}
	if problems.is_empty() {
		return Ok(());
	}
	let subject = problems[0]
		.split(" (")
		.next()
		.unwrap_or_default()
		.to_string();
	Err(EngineError::new(
		"key.unsupported",
		format!(
			"FreeLoader copies names into a {FREELOADER_NAME_LIMIT}-byte buffer; these names in a folder it searches are too long: {}",
			problems.join(", ")
		),
	)
	.with_subject(subject))
}

/// The 17-byte volume descriptor date for `epoch`, in UTC.
pub fn iso_date(epoch: i64) -> Vec<u8> {
	let (year, month, day, hour, minute, second) = civil(epoch, 0);
	let mut stamp =
		format!("{year:04}{month:02}{day:02}{hour:02}{minute:02}{second:02}").into_bytes();
	stamp.extend_from_slice(b"00");
	stamp.push(0);
	stamp
}

/// The 7-byte date of a directory record: years since 1900, month, day, hour, minute, second and the zone offset (UTC).
pub fn record_date(epoch: i64) -> [u8; 7] {
	let (year, month, day, hour, minute, second) = civil(epoch, 0);
	[
		u8::try_from(year - 1900).unwrap_or(0),
		month as u8,
		day as u8,
		hour as u8,
		minute as u8,
		second as u8,
		0,
	]
}

fn io_failure(iso: &Path, error: std::io::Error) -> EngineError {
	EngineError::new(
		"file.missing",
		format!("{} cannot be written: {error}", py_path(iso)),
	)
	.with_subject(py_path(iso))
}

fn read_up_to(image: &mut std::fs::File, length: usize) -> std::io::Result<Vec<u8>> {
	let mut data = Vec::new();
	image.take(length as u64).read_to_end(&mut data)?;
	Ok(data)
}

/// Sets the creation, modification and effective dates of every volume descriptor to `epoch`, and blanks cdrtools' "MKI" sector.
pub fn fix_descriptor_dates(iso: &Path, epoch: i64) -> Result<(), EngineError> {
	let stamp = iso_date(epoch);
	let fail = |error| io_failure(iso, error);
	let mut image = OpenOptions::new()
		.read(true)
		.write(true)
		.open(iso)
		.map_err(fail)?;
	for sector in 16u64..64 {
		image.seek(SeekFrom::Start(sector * SECTOR)).map_err(fail)?;
		let descriptor = read_up_to(&mut image, 7).map_err(fail)?;
		if descriptor.get(1..6) != Some(b"CD001") {
			break;
		}
		match descriptor[0] {
			255 => {
				image
					.seek(SeekFrom::Start((sector + 1) * SECTOR))
					.map_err(fail)?;
				if read_up_to(&mut image, 4).map_err(fail)? == b"MKI " {
					image
						.seek(SeekFrom::Start((sector + 1) * SECTOR))
						.map_err(fail)?;
					image.write_all(&[0u8; SECTOR as usize]).map_err(fail)?;
				}
				break;
			}
			1 | 2 => {
				for offset in [813u64, 830, 864] {
					image
						.seek(SeekFrom::Start(sector * SECTOR + offset))
						.map_err(fail)?;
					image.write_all(&stamp).map_err(fail)?;
				}
			}
			_ => {}
		}
	}
	Ok(())
}

fn le32(data: &[u8], at: usize) -> u32 {
	data.get(at..at + 4).map_or(0, |bytes| {
		u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
	})
}

/// Sets the date of every directory record, from the primary descriptor's root record down, to `epoch`: a writer may date the root's own
/// and parent records from the clock, so two writes a second apart would differ by that second.
pub fn fix_record_dates(iso: &Path, epoch: i64) -> Result<(), EngineError> {
	let stamp = record_date(epoch);
	let fail = |error| io_failure(iso, error);
	let mut image = OpenOptions::new()
		.read(true)
		.write(true)
		.open(iso)
		.map_err(fail)?;
	image
		.seek(SeekFrom::Start(16 * SECTOR + 156))
		.map_err(fail)?;
	let root = read_up_to(&mut image, 34).map_err(fail)?;
	let mut pending = vec![(le32(&root, 2), le32(&root, 10))];
	image
		.seek(SeekFrom::Start(16 * SECTOR + 156 + 18))
		.map_err(fail)?;
	image.write_all(&stamp).map_err(fail)?;
	let mut seen: BTreeSet<u32> = BTreeSet::new();
	while let Some((extent, size)) = pending.pop() {
		if !seen.insert(extent) {
			continue;
		}
		image
			.seek(SeekFrom::Start(u64::from(extent) * SECTOR))
			.map_err(fail)?;
		let mut data = read_up_to(&mut image, size as usize).map_err(fail)?;
		let mut position = 0usize;
		while position < size as usize && position < data.len() {
			let length = usize::from(data[position]);
			if length == 0 {
				// Records do not cross a sector; the rest of this sector is padding.
				position = (position / SECTOR as usize + 1) * SECTOR as usize;
				continue;
			}
			if position + 33 > data.len() {
				break;
			}
			data[position + 18..position + 25].copy_from_slice(&stamp);
			let name_length = usize::from(data[position + 32]);
			let name = data
				.get(position + 33..position + 33 + name_length)
				.unwrap_or(&[]);
			if data[position + 25] & 2 != 0 && name != [0u8] && name != [1u8] {
				pending.push((le32(&data, position + 2), le32(&data, position + 10)));
			}
			position += length;
		}
		image
			.seek(SeekFrom::Start(u64::from(extent) * SECTOR))
			.map_err(fail)?;
		image.write_all(&data).map_err(fail)?;
	}
	Ok(())
}

/// What the fork's `isohybrid -b isombr.bin -t 0x96` does, with a fixed disk id: the boot record's code, the boot image's LBA in 512-byte
/// sectors at offset 432, one active partition of type 0x96 over the whole image, and the image padded to a whole cylinder of 64 heads by
/// 32 sectors.
pub fn make_hybrid(iso: &Path, mbr_code: &Path) -> Result<(), EngineError> {
	let code_all = std::fs::read(mbr_code).map_err(|error| {
		EngineError::new(
			"file.missing",
			format!("{} cannot be read: {error}", py_path(mbr_code)),
		)
		.with_subject(py_path(mbr_code))
	})?;
	let code = &code_all[..code_all.len().min(432)];
	let cylinder = HYBRID_HEADS * HYBRID_SECTORS * 512;
	let size = std::fs::metadata(iso)
		.map_err(|error| io_failure(iso, error))?
		.len();
	let padding = (cylinder - size % cylinder) % cylinder;
	let cylinders = (size + padding) / cylinder;
	let last_cylinder = cylinders.min(1024);
	let (_media, _load, boot_lba, _platform) = boot_entry(iso)?;
	let last = last_cylinder.wrapping_sub(1);
	let mut entry = vec![
		0x80,
		0,
		1,
		0,
		HYBRID_PARTITION_TYPE,
		(HYBRID_HEADS - 1) as u8,
		(HYBRID_SECTORS + ((last & 0x300) >> 2)) as u8,
		(last & 0xFF) as u8,
	];
	entry.extend_from_slice(&0u32.to_le_bytes());
	entry.extend_from_slice(&((cylinders * HYBRID_HEADS * HYBRID_SECTORS) as u32).to_le_bytes());
	let mut record = code.to_vec();
	record.extend_from_slice(&boot_lba.wrapping_mul(4).to_le_bytes());
	record.extend_from_slice(&0u32.to_le_bytes());
	record.extend_from_slice(&HYBRID_DISK_ID.to_le_bytes());
	record.extend_from_slice(&[0, 0]);
	record.extend_from_slice(&entry);
	record.extend_from_slice(&[0u8; 48]);
	record.extend_from_slice(&[0x55, 0xaa]);
	if record.len() != 512 {
		return Err(EngineError::new(
			"file.missing",
			format!(
				"{} is shorter than the 432 bytes of boot code the hybrid record needs",
				py_path(mbr_code)
			),
		)
		.with_subject(py_path(mbr_code)));
	}
	let fail = |error| io_failure(iso, error);
	let mut image = OpenOptions::new().write(true).open(iso).map_err(fail)?;
	image.write_all(&record).map_err(fail)?;
	if padding > 0 {
		image
			.seek(SeekFrom::Start(size + padding - 1))
			.map_err(fail)?;
		image.write_all(&[0]).map_err(fail)?;
	}
	Ok(())
}

/// A name as FreeLoader sees it: the record's bytes up to `;`, with nothing else removed (the trailing dot stays).
pub fn freeldr_name(raw: &[u8]) -> String {
	let end = raw
		.iter()
		.position(|byte| *byte == b';')
		.unwrap_or(raw.len());
	raw[..end].iter().map(|&byte| char::from(byte)).collect()
}

/// Finds a file the way FreeLoader does: each name cut at `;` and compared without case, nothing else removed.
pub fn freeldr_lookup(iso: &Path, path: &str) -> Result<Option<Record>, EngineError> {
	let fail = |error| io_failure(iso, error);
	let mut image = std::fs::File::open(iso).map_err(fail)?;
	image.seek(SeekFrom::Start(16 * SECTOR)).map_err(fail)?;
	let descriptor = read_up_to(&mut image, SECTOR as usize).map_err(fail)?;
	let (mut extent, mut length) = (le32(&descriptor, 158), le32(&descriptor, 166));
	let mut found = None;
	for part in path.split('/') {
		let wanted = part.to_lowercase();
		let record = read_records(&mut image, extent, length)?
			.into_iter()
			.find(|record| freeldr_name(&record.raw).to_lowercase() == wanted);
		let Some(record) = record else {
			return Ok(None);
		};
		extent = record.extent;
		length = record.size;
		found = Some(record);
	}
	Ok(found)
}

fn bad(message: impl Into<String>, subject: Option<&str>) -> EngineError {
	let error = EngineError::new("guard.mismatch", message);
	match subject {
		Some(subject) => error.with_subject(subject),
		None => error,
	}
}

/// Reads the disc back and refuses one FreeLoader could not read. `planned` maps each file's path to its `(size, sha256)`. Every path in
/// the Primary Volume Descriptor's tree must be a planned file or folder under exactly its own name (no upper-casing, no `;1`, no
/// trailing dot), every file's bytes must hash to the plan, every file FreeLoader opens must be found by its own comparison, and the boot
/// entry and the hybrid boot record must be what the fork's own disc has.
pub fn read_back(iso: &Path, planned: &Planned, hybrid: bool) -> Result<(), EngineError> {
	let on_disc = read_primary_tree(iso)?;
	let folders: BTreeSet<&str> = on_disc
		.entries
		.iter()
		.filter(|(_, record)| record.is_folder)
		.map(|(path, _)| path.as_str())
		.collect();
	let files: BTreeMap<&str, &Record> = on_disc
		.entries
		.iter()
		.filter(|(path, record)| !record.is_folder && path != BOOT_CATALOG)
		.map(|(path, record)| (path.as_str(), record))
		.collect();
	let mut wanted_folders: BTreeSet<String> = BTreeSet::new();
	for name in planned.keys() {
		let mut parent = name.as_str();
		while let Some((head, _)) = parent.rsplit_once('/') {
			wanted_folders.insert(head.to_string());
			parent = head;
		}
	}
	let missing: Vec<&String> = planned
		.keys()
		.filter(|path| !files.contains_key(path.as_str()))
		.collect();
	let extra: Vec<&str> = files
		.keys()
		.copied()
		.filter(|path| !planned.contains_key(*path))
		.collect();
	if !missing.is_empty() || !extra.is_empty() {
		let (word, first) = if missing.is_empty() {
			("extra", extra[0])
		} else {
			("missing", missing[0].as_str())
		};
		return Err(bad(
			format!(
				"the disc's names differ from the tree ({} missing, {} extra), such as {word} {first}",
				missing.len(),
				extra.len()
			),
			Some(first),
		));
	}
	if let Some(path) = wanted_folders
		.iter()
		.find(|path| !folders.contains(path.as_str()))
	{
		return Err(bad(format!("the disc has no folder {path}"), Some(path)));
	}
	let mut image = std::fs::File::open(iso).map_err(|error| io_failure(iso, error))?;
	let mut order: Vec<&String> = planned.keys().collect();
	order.sort_by_key(|path| files[path.as_str()].extent);
	for path in order {
		let record = files[path.as_str()];
		let (size, digest) = &planned[path];
		if u64::from(record.size) != *size {
			return Err(bad(
				format!("{path} is {} bytes on the disc, not {size}", record.size),
				Some(path),
			));
		}
		let mut hasher = Sha256::new();
		image
			.seek(SeekFrom::Start(u64::from(record.extent) * SECTOR))
			.map_err(|error| io_failure(iso, error))?;
		let mut left = *size;
		let mut block = vec![0u8; BLOCK];
		while left > 0 {
			let want = usize::try_from(left).unwrap_or(BLOCK).min(BLOCK);
			let got = image
				.read(&mut block[..want])
				.map_err(|error| io_failure(iso, error))?;
			if got == 0 {
				return Err(bad(format!("the disc ends inside {path}"), Some(path)));
			}
			hasher.update(&block[..got]);
			left -= got as u64;
		}
		if hex::encode(hasher.finalize()) != *digest {
			return Err(bad(
				format!("{path} on the disc does not hash to the file in the tree"),
				Some(path),
			));
		}
	}
	for path in BOOT_PATH {
		if planned.contains_key(path) && freeldr_lookup(iso, path)?.is_none() {
			return Err(bad(
				format!("FreeLoader would not find {path} on the disc"),
				Some(path),
			));
		}
	}
	let (media, load_size, lba, platform) = boot_entry(iso)?;
	if media != 0 || load_size != 4 || platform != 0 {
		return Err(bad(
			format!(
				"the boot entry must be x86 no-emulation with a load size of 4 sectors (it is platform {platform}, media {media}, load {load_size})"
			),
			None,
		));
	}
	match freeldr_lookup(iso, BOOT_IMAGE)? {
		Some(boot) if boot.extent == lba => {}
		_ => {
			return Err(bad(
				format!("the boot entry does not point at /{BOOT_IMAGE}"),
				Some(BOOT_IMAGE),
			));
		}
	}
	if hybrid {
		let mbr = std::fs::File::open(iso)
			.and_then(|mut image| read_up_to(&mut image, 512))
			.map_err(|error| io_failure(iso, error))?;
		if mbr.get(510..512) != Some(&[0x55, 0xaa][..])
			|| le32(&mbr, 432) != lba.wrapping_mul(4)
			|| mbr.get(446 + 4) != Some(&HYBRID_PARTITION_TYPE)
		{
			return Err(bad(
				"the hybrid boot record is missing or does not point at the boot image",
				None,
			));
		}
	}
	Ok(())
}

/// What `write_iso` is given.
pub struct Disc<'a> {
	/// The tree to write.
	pub tree: &'a Path,
	/// Where the disc goes.
	pub out: &'a Path,
	/// A folder for the writer's sort file and path list.
	pub scratch: &'a Path,
	/// The writer.
	pub writer: &'a Writer,
	/// The moment every file and date has.
	pub epoch: i64,
	/// The volume's name.
	pub volume: &'a str,
	/// The publisher and preparer.
	pub publisher: &'a str,
	/// What each file should hold.
	pub planned: &'a Planned,
	/// Whether the disc gets the isohybrid boot record.
	pub hybrid: bool,
	/// How paths are spelled to the writer and in its two list files.
	pub flavour: PathFlavour,
}

/// Writes the tree as a disc at `out`. It is written beside `out`, read back against the plan, and only then moved into place, so a disc
/// FreeLoader could not read is never left behind.
pub fn write_iso(runner: &dyn ToolRunner, disc: &Disc<'_>) -> Result<PathBuf, EngineError> {
	let tree = disc.tree;
	check_tree_names(tree)?;
	if !tree.join(BOOT_IMAGE).is_file() {
		return Err(
			EngineError::new("file.missing", format!("the tree has no /{BOOT_IMAGE}"))
				.with_subject(BOOT_IMAGE),
		);
	}
	if disc.hybrid && !tree.join(HYBRID_CODE).is_file() {
		return Err(
			EngineError::new("file.missing", format!("the tree has no /{HYBRID_CODE}"))
				.with_subject(HYBRID_CODE),
		);
	}
	let unsafe_folder = |error: std::io::Error| {
		EngineError::new(
			"folder.unsafe",
			format!("{} cannot be written: {error}", py_path(disc.scratch)),
		)
		.with_subject(py_path(disc.scratch))
	};
	fix_times(tree, disc.epoch).map_err(unsafe_folder)?;
	std::fs::create_dir_all(disc.scratch).map_err(unsafe_folder)?;
	let sort_file = disc.scratch.join("bootfiles.sort");
	std::fs::write(&sort_file, sort_file_text(tree, disc.flavour)?).map_err(unsafe_folder)?;
	let path_list = disc.scratch.join("files.list");
	std::fs::write(&path_list, path_list_text(tree, disc.flavour)?).map_err(unsafe_folder)?;
	if let Some(parent) = disc.out.parent() {
		std::fs::create_dir_all(parent).map_err(unsafe_folder)?;
	}
	let mut name = disc.out.file_name().unwrap_or_default().to_os_string();
	name.push(".part");
	let partial = disc.out.with_file_name(name);
	let _ = std::fs::remove_file(&partial);
	let mut call = ToolCall::new(
		disc.writer.path.clone(),
		writer_command(
			disc.writer,
			&disc.flavour.arg(&partial),
			&disc.flavour.arg(&sort_file),
			&disc.flavour.arg(&path_list),
			disc.volume,
			disc.publisher,
		),
	);
	call.env.push(("TZ".into(), "UTC".into()));
	let failed = |why: String| {
		let _ = std::fs::remove_file(&partial);
		EngineError::new(
			"tool.missing",
			format!("{} failed: {why}", disc.writer.identity()),
		)
		.with_subject(py_path(&disc.writer.path))
	};
	let done = runner
		.run(&call)
		.map_err(|error| failed(error.to_string()))?;
	if done.code != Some(0) {
		let stderr = universal_newlines(&done.stderr);
		let said = if stderr.is_empty() {
			universal_newlines(&done.stdout)
		} else {
			stderr
		};
		return Err(failed(tail_chars(strip(&said), 500)));
	}
	let checked = (|| {
		fix_descriptor_dates(&partial, disc.epoch)?;
		fix_record_dates(&partial, disc.epoch)?;
		if disc.hybrid {
			make_hybrid(&partial, &tree.join(HYBRID_CODE))?;
		}
		read_back(&partial, disc.planned, disc.hybrid)
	})();
	if let Err(error) = checked {
		let _ = std::fs::remove_file(&partial);
		return Err(error);
	}
	std::fs::rename(&partial, disc.out).map_err(unsafe_folder)?;
	Ok(disc.out.to_path_buf())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn strings(args: &[OsString]) -> Vec<String> {
		args.iter()
			.map(|arg| arg.to_string_lossy().into_owned())
			.collect()
	}

	fn command(writer: &Writer) -> Vec<String> {
		strings(&writer_command(
			writer,
			&"o".into(),
			&"s".into(),
			&"p".into(),
			"V",
			"P",
		))
	}

	fn after<'a>(args: &'a [String], flag: &str) -> &'a str {
		let at = args.iter().position(|arg| arg == flag).unwrap();
		&args[at + 1]
	}

	#[test]
	fn the_writer_command_line_follows_the_fork_for_cdrtools_and_cdrkit() {
		let tools = Writer {
			path: "/x/mkisofs".into(),
			name: "mkisofs".into(),
			version: "3.02a09".into(),
		};
		let kit = Writer {
			path: "/x/genisoimage".into(),
			name: "genisoimage".into(),
			version: "1.1.11".into(),
		};
		let cdrtools = command(&tools);
		assert_eq!(after(&cdrtools, "-eltorito-platform"), "x86");
		assert!(cdrtools.contains(&"-duplicates-once".to_string()));
		assert!(!cdrtools.contains(&"-boot-info-table".to_string()));
		for flag in [
			"-iso-level",
			"-no-emul-boot",
			"-no-cache-inodes",
			"-graft-points",
			"-path-list",
		] {
			assert!(cdrtools.contains(&flag.to_string()), "{flag}");
		}
		for flag in ["-J", "-R", "-r"] {
			assert!(!cdrtools.contains(&flag.to_string()), "{flag}");
		}
		assert_eq!(after(&cdrtools, "-sysid"), "LINUX");
		let cdrkit = command(&kit);
		assert_eq!(after(&cdrkit, "-b"), "loader/isoboot.bin");
		assert!(cdrkit.contains(&"-c".to_string()));
		assert!(!cdrkit.contains(&"-duplicates-once".to_string()));
		assert_eq!(after(&cdrkit, "-boot-load-size"), "4");
		assert_eq!(after(&cdrkit, "-hide"), "boot.catalog");
		assert_eq!(after(&cdrkit, "-sysid"), "LINUX");
	}

	#[test]
	fn the_writer_version_text_names_cdrtools_and_cdrkit() {
		assert_eq!(
			parse_writer_version("mkisofs 3.02a09 (linux)"),
			Some(("mkisofs".into(), "3.02a09".into()))
		);
		assert_eq!(
			parse_writer_version("mkisofs 2.01 (cdrkit)"),
			Some(("genisoimage".into(), "2.01".into()))
		);
		assert_eq!(
			parse_writer_version("  genisoimage 1.1.11 (Linux)"),
			Some(("genisoimage".into(), "1.1.11".into()))
		);
		assert_eq!(parse_writer_version("nonsense"), None);
		assert_eq!(parse_writer_version("mkisofs"), None);
		assert_eq!(parse_writer_version("mkisofsx 3.0"), None);
	}

	#[test]
	fn graft_points_escape_backslash_and_equals() {
		assert_eq!(graft_name("a=b\\c"), "a\\=b\\\\c");
	}

	#[test]
	fn the_dates_are_the_epoch_in_utc() {
		assert_eq!(
			iso_date(1_796_083_200),
			b"20261201000000\x30\x30\0".to_vec()
		);
		assert_eq!(record_date(1_796_083_200), [126, 12, 1, 0, 0, 0, 0]);
	}

	#[test]
	fn a_name_freeloader_would_overflow_is_refused() {
		let folder = tempfile::tempdir().unwrap();
		std::fs::create_dir_all(folder.path().join("i386")).unwrap();
		std::fs::write(folder.path().join("i386").join("n".repeat(32)), b"x").unwrap();
		std::fs::write(folder.path().join("i386").join("n".repeat(31)), b"x").unwrap();
		let error = check_tree_names(folder.path()).unwrap_err();
		assert_eq!(error.code, "key.unsupported");
		assert_eq!(
			error.subject.as_deref(),
			Some(format!("i386/{}", "n".repeat(32)).as_str())
		);
	}

	#[test]
	fn the_sort_file_pins_the_boot_files_and_ranks_the_rest_by_name() {
		let folder = tempfile::tempdir().unwrap();
		let tree = folder.path();
		std::fs::create_dir_all(tree.join("loader")).unwrap();
		std::fs::create_dir_all(tree.join("empty")).unwrap();
		std::fs::write(tree.join("loader/isoboot.bin"), b"b").unwrap();
		std::fs::write(tree.join("b.txt"), b"b").unwrap();
		std::fs::write(tree.join("a.txt"), b"a").unwrap();
		let sort = sort_file_text(tree, PathFlavour::Native).unwrap();
		let base = tree.display().to_string();
		let lines: Vec<&str> = sort.lines().collect();
		assert_eq!(lines[0], format!("{base}/boot.catalog 4"));
		assert_eq!(lines[1], format!("{base}/loader/isoboot.bin 3"));
		assert_eq!(lines[2], format!("{base}/loader/isobtrt.bin 2"));
		assert_eq!(lines[3], format!("{base}/a.txt 1"));
		assert_eq!(lines[4], format!("{base}/b.txt 0"));
		assert_eq!(lines.len(), 5);
		let list = path_list_text(tree, PathFlavour::Native).unwrap();
		let real = |name: &str| graft_name(&tree.join(name).display().to_string());
		let expected: String = ["a.txt", "b.txt", "empty", "loader/isoboot.bin"]
			.iter()
			.map(|name| format!("{name}={}\n", real(name)))
			.collect();
		assert_eq!(list, expected);
	}
}
