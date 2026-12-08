// The normal form of a disk image's low-risk differences, applied to the scratch copy the parts step zeroes.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! It is never applied to the installed (golden) disk, which keeps what the guest left. After a build the clock and the boot order
//! leave fingerprints that say nothing about the system: when a directory entry was written, when a registry key was last touched, who
//! logged on when. This sets them all to the recipe's epoch, at the same size and in the same place, so two builds from one golden
//! disk agree.
//!
//! What it changes: (1) every live directory entry's create, access and modify time, and every deleted entry (`PAGEFILE.SYS` and the
//! like are made and deleted during Setup) down to the deleted marker; (2) every registry hive: its base block time, every key's
//! last-write time, the free cells, the checksum, the profile load times and the Administrator's last logon.
//!
//! What it leaves, on purpose, because rewriting it could cost a boot: the `\??\Volume{GUID}` names in `MountedDevices`, the bodies of
//! the hives' `.LOG` files and the event logs (`docs/v86.md`, "The normal form"). A port of `image/normalform.py`.

use std::fmt;
use std::io::Write;
use std::path::Path;

use super::fatwalk::{
	ATTRIBUTE_LONG_NAME, DELETED, ENTRY_BYTES, Entry, cluster_chain, read_clusters,
	walk_directories, write_clusters,
};
use super::hivenormal::{HiveNormalReport, is_hive, normalise_hive};
use super::partition::partition_offset as find_partition_offset;
use crate::core::log::civil;
use crate::vm::fatcheck::{FatCheckError, open_checked, read_fat};

/// Written to the parts manifest as `normalForm`, so a consumer knows which bytes were rewritten.
pub const NORMAL_FORM_VERSION: i64 = 1;
/// The upper-case names of the files that are registry hives.
pub const HIVE_FILE_NAMES: [&str; 8] = [
	"SYSTEM",
	"SYSTEM.ALT",
	"SOFTWARE",
	"DEFAULT",
	"SAM",
	"SECURITY",
	"NTUSER.DAT",
	"USRCLASS.DAT",
];

/// An image the normal form cannot be applied to safely; the message says which rule or file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalFormError(pub String);

impl fmt::Display for NormalFormError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter.write_str(&self.0)
	}
}

impl std::error::Error for NormalFormError {}

/// What the normal form changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NormalFormReport {
	/// Live entries whose times were set.
	pub entries_stamped: u64,
	/// Deleted entries cut down to the marker.
	pub deleted_entries_blanked: u64,
	/// Hives normalised.
	pub hives: u64,
	/// Keys stamped.
	pub keys_stamped: u64,
	/// Free cells zeroed.
	pub free_cells_zeroed: u64,
	/// Profile load times set.
	pub profile_times: u64,
	/// Last logons set.
	pub last_logons: u64,
}

impl NormalFormReport {
	fn add_hive(&mut self, report: HiveNormalReport) {
		self.hives += 1;
		self.keys_stamped += report.keys_stamped;
		self.free_cells_zeroed += report.free_cells_zeroed;
		self.profile_times += report.profile_times;
		self.last_logons += report.last_logons;
	}

	/// One line for the log.
	pub fn describe(&self) -> String {
		format!(
			"{} directory entries set to the epoch, {} deleted entries blanked; {} hives: {} keys stamped, {} free cells zeroed, {} profile load times, {} last logons",
			self.entries_stamped,
			self.deleted_entries_blanked,
			self.hives,
			self.keys_stamped,
			self.free_cells_zeroed,
			self.profile_times,
			self.last_logons
		)
	}
}

/// A Unix time as the 16-bit date and time of a FAT directory entry (UTC, two-second resolution).
pub fn dos_date_and_time(epoch: i64) -> Result<(u16, u16), NormalFormError> {
	let (year, month, day, hour, minute, second) = civil(epoch, 0);
	if !(1980..=2107).contains(&year) {
		return Err(NormalFormError(format!(
			"the epoch {epoch} is outside the years a FAT directory entry can hold"
		)));
	}
	let date = (((year - 1980) as u16) << 9) | ((month as u16) << 5) | day as u16;
	let time = ((hour as u16) << 11) | ((minute as u16) << 5) | (second as u16 / 2);
	Ok((date, time))
}

fn stamp_entry(
	data: &mut [u8],
	entry: &Entry,
	date: u16,
	time: u16,
	report: &mut NormalFormReport,
) {
	let slot = entry.offset;
	if entry.deleted {
		let mut blank = [0u8; ENTRY_BYTES];
		blank[0] = DELETED;
		if data[slot..slot + ENTRY_BYTES] != blank {
			data[slot..slot + ENTRY_BYTES].copy_from_slice(&blank);
			report.deleted_entries_blanked += 1;
		}
		return;
	}
	if entry.attributes == ATTRIBUTE_LONG_NAME || entry.is_label() {
		return;
	}
	let before: [u8; ENTRY_BYTES] = data[slot..slot + ENTRY_BYTES]
		.try_into()
		.unwrap_or_default();
	data[slot + 13] = 0; // tenths of a second of the create time
	data[slot + 14..slot + 16].copy_from_slice(&time.to_le_bytes()); // create time
	data[slot + 16..slot + 18].copy_from_slice(&date.to_le_bytes()); // create date
	data[slot + 18..slot + 20].copy_from_slice(&date.to_le_bytes()); // access date
	data[slot + 22..slot + 24].copy_from_slice(&time.to_le_bytes()); // modify time
	data[slot + 24..slot + 26].copy_from_slice(&date.to_le_bytes()); // modify date
	if data[slot..slot + ENTRY_BYTES] != before {
		report.entries_stamped += 1;
	}
}

fn is_hive_name(name: &str) -> bool {
	HIVE_FILE_NAMES.contains(&name.to_uppercase().as_str())
}

fn broken(error: FatCheckError, image: &Path) -> NormalFormError {
	NormalFormError(format!("{}: {error}", image.display()))
}

fn io_error(error: std::io::Error, image: &Path) -> NormalFormError {
	NormalFormError(format!("{}: {error}", image.display()))
}

/// Normalises `image` in place; run it on a copy. Every hive must be clean and well formed, or nothing in that hive is written and
/// the error names it. The image is checked first with `fatcheck`, like every writer.
pub fn apply_normal_form(
	image: &Path,
	epoch: i64,
	partition_offset: Option<u64>,
) -> Result<NormalFormReport, NormalFormError> {
	let (date, time) = dos_date_and_time(epoch)?;
	let mut report = NormalFormReport::default();
	let offset = match partition_offset {
		Some(offset) => offset,
		None => find_partition_offset(image).map_err(|error| broken(error, image))?,
	};
	let (mut disk, volume) =
		open_checked(image, offset, true).map_err(|error| broken(error, image))?;
	let fat = read_fat(&mut disk, &volume, None).map_err(|error| broken(error, image))?;
	let mut hive_files: Vec<(String, Entry)> = Vec::new();
	walk_directories(&mut disk, &volume, &fat, &mut |disk, directory| {
		let entries = directory.entries.clone();
		for entry in &entries {
			stamp_entry(&mut directory.data, entry, date, time, &mut report);
			if !entry.deleted
				&& !entry.is_directory()
				&& !entry.is_long_name_part()
				&& is_hive_name(&entry.name)
			{
				hive_files.push((format!("{}/{}", directory.path, entry.name), entry.clone()));
			}
		}
		directory.save(disk, &volume)
	})
	.map_err(|error| io_error(error, image))?;
	for (path, entry) in hive_files {
		let chain = cluster_chain(&fat, entry.first_cluster, volume.cluster_count);
		let mut data =
			read_clusters(&mut disk, &volume, &chain).map_err(|error| io_error(error, image))?;
		data.truncate(entry.size as usize);
		if !is_hive(&data) {
			continue;
		}
		let done = normalise_hive(&mut data, epoch, &path, &entry.name.to_uppercase())
			.map_err(|error| NormalFormError(error.0))?;
		report.add_hive(done);
		write_clusters(&mut disk, &volume, &chain, &data)
			.map_err(|error| io_error(error, image))?;
	}
	disk.flush().map_err(|error| io_error(error, image))?;
	Ok(report)
}
