// Checks a raw disk image and its FAT32 partition before anything reads it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Every rule that fails is a [`FatCheckError`] that names the rule and says what was found, so a malformed or unexpected disk is
//! refused with a sentence, never with a failure from a read that landed outside the volume. Reading only. The image lock is the
//! host's own: an open-file-description lock (`F_OFD_SETLK`, the kind QEMU holds) on Linux, a process lock (`F_SETLK`, weaker) on
//! macOS and an exclusive open (`share_mode(0)`) on Windows. A port of `vm/fatcheck.py`.

use std::fmt;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The sector size the MBR counts in.
pub const SECTOR: u64 = 512;
const FAT32_ENTRY_MASK: u32 = 0x0FFF_FFFF;
const BAD_CLUSTER: u32 = 0x0FFF_FFF7;
const MAX_FAT32_CLUSTERS: u64 = 0x0FFF_FFF5;
const FAT32_MIN_CLUSTERS: u64 = 65525;
const FAT32_PARTITION_TYPES: [u8; 2] = [0x0B, 0x0C];
const VALID_BYTES_PER_SECTOR: [u32; 4] = [512, 1024, 2048, 4096];
const MAX_FAT_COUNT: u32 = 2;

/// A rule the image or its FAT32 partition broke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FatCheckError {
	/// The rule's name.
	pub rule: String,
	/// What was found.
	pub detail: String,
}

impl fmt::Display for FatCheckError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "{}: {}", self.rule, self.detail)
	}
}

impl std::error::Error for FatCheckError {}

fn broke(rule: &str, detail: impl Into<String>) -> FatCheckError {
	FatCheckError {
		rule: rule.into(),
		detail: detail.into(),
	}
}

/// A FAT32 partition that passed every check. Offsets are bytes from the start of the image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
	/// Where the partition starts.
	pub partition_offset: u64,
	/// Its length.
	pub partition_bytes: u64,
	/// Bytes in a sector.
	pub bytes_per_sector: u32,
	/// Sectors in a cluster.
	pub sectors_per_cluster: u32,
	/// Reserved sectors.
	pub reserved_sectors: u32,
	/// Number of FATs.
	pub fat_count: u32,
	/// Sectors in one FAT.
	pub sectors_per_fat: u32,
	/// Sectors in the volume.
	pub total_sectors: u64,
	/// The root directory's cluster.
	pub root_cluster: u32,
	/// Data clusters.
	pub cluster_count: u64,
	/// The FAT in use.
	pub active_fat: u32,
	/// Whether the FATs are mirrored.
	pub mirrored: bool,
	/// The image file's size.
	pub file_size: u64,
}

impl Volume {
	/// Bytes in a cluster.
	pub fn cluster_bytes(&self) -> u64 {
		u64::from(self.sectors_per_cluster) * u64::from(self.bytes_per_sector)
	}

	/// The first data sector.
	pub fn first_data_sector(&self) -> u64 {
		u64::from(self.reserved_sectors)
			+ u64::from(self.fat_count) * u64::from(self.sectors_per_fat)
	}

	/// Where FAT `index` starts.
	pub fn fat_offset(&self, index: u32) -> u64 {
		self.partition_offset
			+ (u64::from(self.reserved_sectors)
				+ u64::from(index) * u64::from(self.sectors_per_fat))
				* u64::from(self.bytes_per_sector)
	}

	/// Byte position of a data cluster (2 is the first).
	pub fn cluster_offset(&self, cluster: u32) -> u64 {
		self.partition_offset
			+ (self.first_data_sector()
				+ u64::from(cluster - 2) * u64::from(self.sectors_per_cluster))
				* u64::from(self.bytes_per_sector)
	}
}

fn read_exact_at(
	disk: &mut File,
	position: u64,
	length: u64,
	what: &str,
) -> Result<Vec<u8>, FatCheckError> {
	let mut data = Vec::new();
	let outcome = disk
		.seek(SeekFrom::Start(position))
		.and_then(|_| disk.by_ref().take(length).read_to_end(&mut data));
	if let Err(error) = outcome {
		return Err(broke(
			"unreadable",
			format!("the {what} cannot be read: {error}"),
		));
	}
	if data.len() as u64 != length {
		return Err(broke(
			"truncated",
			format!(
				"the image ends inside the {what} (wanted {length} bytes at {position}, found {})",
				data.len()
			),
		));
	}
	Ok(data)
}

fn le16(data: &[u8], at: usize) -> u32 {
	u32::from(u16::from_le_bytes([data[at], data[at + 1]]))
}

fn le32(data: &[u8], at: usize) -> u32 {
	u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

/// The used entries of the MBR as (type, first byte, byte length), checked to lie inside the file and not to overlap.
pub fn partition_table(
	disk: &mut File,
	file_size: u64,
) -> Result<Vec<(u8, u64, u64)>, FatCheckError> {
	if file_size < SECTOR {
		return Err(broke(
			"unsupported image",
			format!("the file is {file_size} bytes, smaller than one sector"),
		));
	}
	let sector = read_exact_at(disk, 0, SECTOR, "MBR")?;
	if sector[510..512] != [0x55, 0xAA] {
		return Err(broke(
			"unsupported image",
			"no boot sector (MBR) signature at the start of the disk, so there is no partition table to trust",
		));
	}
	let mut entries = Vec::new();
	for slot in 0..4usize {
		let at = 446 + 16 * slot;
		let (status, kind) = (sector[at], sector[at + 4]);
		let (first, count) = (le32(&sector, at + 8), le32(&sector, at + 12));
		if kind == 0 && first == 0 && count == 0 {
			continue;
		}
		if status != 0x00 && status != 0x80 {
			return Err(broke(
				"mbr",
				format!(
					"partition {} has the status byte {status:#04x}, not 0x00 or 0x80",
					slot + 1
				),
			));
		}
		if kind == 0 || first == 0 || count == 0 {
			return Err(broke(
				"mbr",
				format!(
					"partition {} is half empty (type {kind:#04x}, start {first}, {count} sectors)",
					slot + 1
				),
			));
		}
		let (start, length) = (u64::from(first) * SECTOR, u64::from(count) * SECTOR);
		if start + length > file_size {
			return Err(broke(
				"partition bounds",
				format!(
					"partition {} ends at byte {} but the file is {file_size} bytes",
					slot + 1,
					start + length
				),
			));
		}
		entries.push((kind, start, length));
	}
	entries.sort_by_key(|entry| entry.1);
	for pair in entries.windows(2) {
		if pair[0].1 + pair[0].2 > pair[1].1 {
			return Err(broke(
				"mbr",
				format!(
					"the partitions starting at bytes {} and {} overlap",
					pair[0].1, pair[1].1
				),
			));
		}
	}
	Ok(entries)
}

/// Checks the MBR, the boot sector, the FAT geometry, the active FAT, the mirrors and every chain. Reads only.
pub fn validate_volume(disk: &mut File, partition_offset: u64) -> Result<Volume, FatCheckError> {
	let file_size = disk
		.metadata()
		.map_err(|error| {
			broke(
				"unreadable",
				format!("the image cannot be examined: {error}"),
			)
		})?
		.len();
	if !partition_offset.is_multiple_of(SECTOR) || partition_offset == 0 {
		return Err(broke(
			"unsupported image",
			format!(
				"the partition offset {partition_offset} is not a positive multiple of {SECTOR}"
			),
		));
	}
	let entries = partition_table(disk, file_size)?;
	let Some(&(kind, _, partition_bytes)) =
		entries.iter().find(|entry| entry.1 == partition_offset)
	else {
		let starts: Vec<String> = entries.iter().map(|entry| entry.1.to_string()).collect();
		let starts = if starts.is_empty() {
			"none".to_string()
		} else {
			starts.join(", ")
		};
		return Err(broke(
			"partition start",
			format!(
				"no partition starts at byte {partition_offset}; the MBR's partitions start at: {starts}"
			),
		));
	};
	if !FAT32_PARTITION_TYPES.contains(&kind) {
		let types: Vec<String> = FAT32_PARTITION_TYPES
			.iter()
			.map(|one| format!("{one:#04x}"))
			.collect();
		return Err(broke(
			"not FAT32",
			format!(
				"the partition type is {kind:#04x}, not FAT32 ({})",
				types.join(", ")
			),
		));
	}
	let boot = read_exact_at(disk, partition_offset, SECTOR, "boot sector")?;
	if boot[510..512] != [0x55, 0xAA] {
		return Err(broke(
			"boot sector",
			"the partition's boot sector has no 0x55AA signature",
		));
	}
	let bytes_per_sector = le16(&boot, 11);
	let sectors_per_cluster = u32::from(boot[13]);
	let reserved = le16(&boot, 14);
	let fat_count = u32::from(boot[16]);
	let root_entries = le16(&boot, 17);
	let total16 = le16(&boot, 19);
	let fat16_sectors = le16(&boot, 22);
	let total32 = le32(&boot, 32);
	let sectors_per_fat = le32(&boot, 36);
	let ext_flags = le16(&boot, 40);
	let root_cluster = le32(&boot, 44);
	let fsinfo_sector = le16(&boot, 48);
	if !VALID_BYTES_PER_SECTOR.contains(&bytes_per_sector) {
		return Err(broke(
			"bytes per sector",
			format!("{bytes_per_sector} is not one of (512, 1024, 2048, 4096)"),
		));
	}
	if !(1..=128).contains(&sectors_per_cluster)
		|| sectors_per_cluster & (sectors_per_cluster - 1) != 0
	{
		return Err(broke(
			"sectors per cluster",
			format!("{sectors_per_cluster} is not a power of two from 1 to 128"),
		));
	}
	if root_entries != 0 || fat16_sectors != 0 || sectors_per_fat == 0 {
		return Err(broke(
			"not FAT32",
			"the boot sector has a FAT12/16 root directory or no 32-bit FAT size",
		));
	}
	if reserved < 1 {
		return Err(broke(
			"reserved sectors",
			"the boot sector reserves no sectors",
		));
	}
	if !(1..=MAX_FAT_COUNT).contains(&fat_count) {
		return Err(broke(
			"FAT count",
			format!("{fat_count} FATs; expected 1 or {MAX_FAT_COUNT}"),
		));
	}
	let total_sectors = u64::from(if total16 != 0 { total16 } else { total32 });
	if total_sectors == 0 {
		return Err(broke(
			"total sectors",
			"the boot sector records no volume size",
		));
	}
	let bps = u64::from(bytes_per_sector);
	if total_sectors * bps > partition_bytes {
		return Err(broke(
			"total sectors",
			format!(
				"the volume claims {} bytes but its partition holds {partition_bytes}",
				total_sectors * bps
			),
		));
	}
	if partition_offset + total_sectors * bps > file_size {
		return Err(broke(
			"truncated",
			"the image file ends before the end of the volume",
		));
	}
	let first_data = u64::from(reserved) + u64::from(fat_count) * u64::from(sectors_per_fat);
	if first_data >= total_sectors {
		return Err(broke(
			"FAT geometry",
			format!(
				"the reserved area and FATs ({first_data} sectors) leave no room in a {total_sectors}-sector volume"
			),
		));
	}
	let cluster_count = (total_sectors - first_data) / u64::from(sectors_per_cluster);
	if !(1..=MAX_FAT32_CLUSTERS).contains(&cluster_count) {
		return Err(broke(
			"not FAT32",
			format!("{cluster_count} clusters is outside what FAT32 can address"),
		));
	}
	if cluster_count < FAT32_MIN_CLUSTERS && &boot[82..87] != b"FAT32" {
		return Err(broke(
			"not FAT32",
			format!(
				"{cluster_count} clusters and no FAT32 label: the specification calls a volume this small FAT16"
			),
		));
	}
	if (cluster_count + 2) * 4 > u64::from(sectors_per_fat) * bps {
		return Err(broke(
			"FAT capacity",
			format!(
				"each FAT holds {} entries but {} are needed for {cluster_count} clusters",
				u64::from(sectors_per_fat) * bps / 4,
				cluster_count + 2
			),
		));
	}
	if !(2..=cluster_count + 1).contains(&u64::from(root_cluster)) {
		return Err(broke(
			"root cluster",
			format!(
				"cluster {root_cluster} is outside the data area (2 to {})",
				cluster_count + 1
			),
		));
	}
	let mirrored = ext_flags & 0x80 == 0;
	let active = if mirrored { 0 } else { ext_flags & 0x0F };
	if active >= fat_count {
		return Err(broke(
			"active FAT",
			format!("the boot sector selects FAT {active} but there are {fat_count}"),
		));
	}
	let volume = Volume {
		partition_offset,
		partition_bytes,
		bytes_per_sector,
		sectors_per_cluster,
		reserved_sectors: reserved,
		fat_count,
		sectors_per_fat,
		total_sectors,
		root_cluster,
		cluster_count,
		active_fat: active,
		mirrored,
		file_size,
	};
	check_fsinfo(disk, &volume, fsinfo_sector)?;
	let fat = read_fat(disk, &volume, None)?;
	check_mirrors(disk, &volume, &fat)?;
	check_chains(&volume, &fat)?;
	Ok(volume)
}

fn check_fsinfo(disk: &mut File, volume: &Volume, fsinfo_sector: u32) -> Result<(), FatCheckError> {
	if fsinfo_sector == 0 || fsinfo_sector == 0xFFFF || fsinfo_sector >= volume.reserved_sectors {
		return Ok(());
	}
	let sector = read_exact_at(
		disk,
		volume.partition_offset + u64::from(fsinfo_sector) * u64::from(volume.bytes_per_sector),
		SECTOR,
		"FSInfo sector",
	)?;
	if &sector[0..4] != b"RRaA" || &sector[484..488] != b"rrAa" {
		// A stale or missing FSInfo is a hint that was never written, not a reason to refuse.
		return Ok(());
	}
	let free = le32(&sector, 488);
	if free != 0xFFFF_FFFF && u64::from(free) > volume.cluster_count {
		return Err(broke(
			"free count",
			format!(
				"the FSInfo free count {free} is more than the {} clusters",
				volume.cluster_count
			),
		));
	}
	Ok(())
}

/// The entries 0 to cluster_count + 1 of one FAT (the active one by default), as 32-bit values.
pub fn read_fat(
	disk: &mut File,
	volume: &Volume,
	index: Option<u32>,
) -> Result<Vec<u32>, FatCheckError> {
	let count = volume.cluster_count + 2;
	let raw = read_exact_at(
		disk,
		volume.fat_offset(index.unwrap_or(volume.active_fat)),
		count * 4,
		"FAT",
	)?;
	Ok(raw
		.as_chunks::<4>()
		.0
		.iter()
		.map(|chunk| u32::from_le_bytes(*chunk))
		.collect())
}

fn check_mirrors(disk: &mut File, volume: &Volume, active: &[u32]) -> Result<(), FatCheckError> {
	if !volume.mirrored {
		return Ok(());
	}
	for index in 1..volume.fat_count {
		let other = read_fat(disk, volume, Some(index))?;
		if other == active {
			continue;
		}
		// Entries 0 and 1 carry media and shutdown flags and the top four bits of an entry are reserved; neither is a contradiction.
		for cluster in 2..(volume.cluster_count + 2) as usize {
			if (other[cluster] ^ active[cluster]) & FAT32_ENTRY_MASK != 0 {
				return Err(broke(
					"FAT mirror",
					format!(
						"mirroring is on but FAT 0 and FAT {index} disagree at cluster {cluster} ({:#x} against {:#x}); no FAT can be trusted",
						active[cluster] & FAT32_ENTRY_MASK,
						other[cluster] & FAT32_ENTRY_MASK
					),
				));
			}
		}
	}
	Ok(())
}

fn check_chains(volume: &Volume, fat: &[u32]) -> Result<(), FatCheckError> {
	let last = volume.cluster_count + 1;
	for (cluster, entry) in fat.iter().enumerate().take(last as usize + 1).skip(2) {
		let value = entry & FAT32_ENTRY_MASK;
		if value == 0 || value >= BAD_CLUSTER || (2..=last).contains(&u64::from(value)) {
			continue;
		}
		return Err(broke(
			"cluster chain",
			format!("cluster {cluster} points to {value:#x}, outside the data area (2 to {last})"),
		));
	}
	if fat[volume.root_cluster as usize] & FAT32_ENTRY_MASK == 0 {
		return Err(broke(
			"root cluster",
			format!(
				"cluster {} is marked free in the active FAT",
				volume.root_cluster
			),
		));
	}
	Ok(())
}

fn in_use() -> FatCheckError {
	broke(
		"image in use",
		"another process holds a lock on the image (a running machine or another tool)",
	)
}

/// Takes the host's own lock over the whole file, the kind QEMU holds on a disk it runs. Another holder refuses it. A file system
/// that cannot lock is not an error.
#[cfg(target_os = "linux")]
fn lock_whole_file(disk: &File, writable: bool) -> Result<(), FatCheckError> {
	use nix::errno::Errno;
	use nix::fcntl::{FcntlArg, fcntl};
	let request = nix::libc::flock {
		l_type: (if writable {
			nix::libc::F_WRLCK
		} else {
			nix::libc::F_RDLCK
		}) as _,
		l_whence: nix::libc::SEEK_SET as _,
		l_start: 0,
		l_len: 0,
		l_pid: 0,
	};
	match fcntl(disk, FcntlArg::F_OFD_SETLK(&request)) {
		Ok(_) => Ok(()),
		Err(Errno::EAGAIN | Errno::EACCES) => Err(in_use()),
		Err(Errno::EINVAL | Errno::ENOLCK | Errno::EOPNOTSUPP) => Ok(()),
		Err(error) => Err(broke(
			"unreadable",
			format!("the image cannot be locked: {error}"),
		)),
	}
}

/// macOS has no open-file-description locks; a process lock is the weaker form QEMU there uses, or none.
#[cfg(target_os = "macos")]
fn lock_whole_file(disk: &File, writable: bool) -> Result<(), FatCheckError> {
	use nix::errno::Errno;
	use nix::fcntl::{FcntlArg, fcntl};
	let request = nix::libc::flock {
		l_start: 0,
		l_len: 0,
		l_pid: 0,
		l_type: (if writable {
			nix::libc::F_WRLCK
		} else {
			nix::libc::F_RDLCK
		}) as _,
		l_whence: nix::libc::SEEK_SET as _,
	};
	match fcntl(disk, FcntlArg::F_SETLK(&request)) {
		Ok(_) => Ok(()),
		Err(Errno::EAGAIN | Errno::EACCES) => Err(in_use()),
		Err(Errno::EINVAL | Errno::ENOLCK | Errno::EOPNOTSUPP) => Ok(()),
		Err(error) => Err(broke(
			"unreadable",
			format!("the image cannot be locked: {error}"),
		)),
	}
}

/// Windows locks by the open itself (`share_mode(0)`), so there is nothing more to take.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn lock_whole_file(_disk: &File, _writable: bool) -> Result<(), FatCheckError> {
	Ok(())
}

/// Refuses an image a private machine in its folder is running, or that a loop device backs. Reads files only; signals nothing.
/// Linux only (it needs `/proc` and `/sys`); elsewhere the lock taken on open is the check.
pub fn check_not_running(image: &Path) -> Result<(), FatCheckError> {
	#[cfg(target_os = "linux")]
	{
		let resolved = std::fs::canonicalize(image).unwrap_or_else(|_| image.to_path_buf());
		let pid_path = resolved.parent().unwrap_or(Path::new(".")).join("vm.pid");
		let pid: Option<u32> = std::fs::read_to_string(&pid_path)
			.ok()
			.and_then(|text| text.trim().parse().ok());
		if let Some(pid) = pid
			&& Path::new(&format!("/proc/{pid}")).is_dir()
		{
			let line = std::fs::read(format!("/proc/{pid}/cmdline"))
				.map(|raw| {
					let spaced: Vec<u8> = raw
						.iter()
						.map(|b| if *b == 0 { b' ' } else { *b })
						.collect();
					String::from_utf8_lossy(&spaced).into_owned()
				})
				.unwrap_or_default();
			if line.is_empty()
				|| line.contains(&resolved.display().to_string())
				|| line.contains(&image.display().to_string())
			{
				return Err(broke(
					"image in use",
					format!(
						"a machine (pid {pid}, from {}) is running with this image",
						pid_path.display()
					),
				));
			}
		}
		if let Ok(entries) = std::fs::read_dir("/sys/block") {
			for entry in entries.flatten() {
				if !entry.file_name().to_string_lossy().starts_with("loop") {
					continue;
				}
				let Ok(text) = std::fs::read_to_string(entry.path().join("loop/backing_file"))
				else {
					continue;
				};
				let target = text.trim().trim_end_matches(" (deleted)");
				if target == resolved.display().to_string() {
					return Err(broke(
						"image in use",
						format!(
							"{} has the image attached, so it may be mounted",
							entry.file_name().to_string_lossy()
						),
					));
				}
			}
		}
	}
	#[cfg(not(target_os = "linux"))]
	let _ = image;
	Ok(())
}

/// An open image holding the host's lock on it. Dropping it unlocks the image explicitly: an open-file-description lock lasts until
/// every duplicate of the description is closed, and a child another thread has forked but not yet exec'd holds one for that
/// instant, so closing the file alone would leave the image looking in use to the next open.
#[derive(Debug)]
pub struct LockedImage {
	file: File,
}

impl std::ops::Deref for LockedImage {
	type Target = File;

	fn deref(&self) -> &File {
		&self.file
	}
}

impl std::ops::DerefMut for LockedImage {
	fn deref_mut(&mut self) -> &mut File {
		&mut self.file
	}
}

impl Drop for LockedImage {
	fn drop(&mut self) {
		unlock_whole_file(&self.file);
	}
}

/// Releases the lock [`lock_whole_file`] took, whoever else still holds a copy of the descriptor. Best effort: the close that
/// follows releases it anyway when no copy exists.
#[cfg(target_os = "linux")]
fn unlock_whole_file(disk: &File) {
	use nix::fcntl::{FcntlArg, fcntl};
	let request = nix::libc::flock {
		l_type: nix::libc::F_UNLCK as _,
		l_whence: nix::libc::SEEK_SET as _,
		l_start: 0,
		l_len: 0,
		l_pid: 0,
	};
	let _ = fcntl(disk, FcntlArg::F_OFD_SETLK(&request));
}

/// macOS locks are per process and Windows locks by the open, so the close is the release there.
#[cfg(not(target_os = "linux"))]
fn unlock_whole_file(_disk: &File) {}

/// Opens the image, refuses one in use, locks it, validates it and returns the locked image and its [`Volume`].
pub fn open_checked(
	image: &Path,
	partition_offset: u64,
	write: bool,
) -> Result<(LockedImage, Volume), FatCheckError> {
	if !image.is_file() {
		return Err(broke(
			"unsupported image",
			format!("{} is not a regular file", image.display()),
		));
	}
	check_not_running(image)?;
	let mut options = std::fs::OpenOptions::new();
	options.read(true).write(write);
	#[cfg(windows)]
	{
		use std::os::windows::fs::OpenOptionsExt;
		options.share_mode(0);
	}
	let disk = options.open(image).map_err(|error| {
		if cfg!(windows) && error.raw_os_error() == Some(32) {
			in_use()
		} else {
			broke(
				"unreadable",
				format!("{} cannot be opened: {error}", image.display()),
			)
		}
	})?;
	lock_whole_file(&disk, write)?;
	let mut disk = LockedImage { file: disk };
	let volume = validate_volume(&mut disk, partition_offset)?;
	Ok((disk, volume))
}

/// Validates an image without changing it.
pub fn validate_image(image: &Path, partition_offset: u64) -> Result<Volume, FatCheckError> {
	open_checked(image, partition_offset, false).map(|(_, volume)| volume)
}

#[cfg(test)]
mod tests {
	use remix_engine_testkit::fat::{PARTITION_OFFSET, fat_image, write_mbr};
	use remix_engine_testkit::tools_or_skip;

	use super::*;

	const TOOLS: [&str; 3] = ["mformat", "mcopy", "mmd"];

	fn image(dir: &Path) -> std::path::PathBuf {
		let path = dir.join("disk.img");
		fat_image(&path, 8);
		path
	}

	fn poke(image: &Path, position: u64, data: &[u8]) {
		use std::io::Write as _;
		let mut disk = std::fs::OpenOptions::new().write(true).open(image).unwrap();
		disk.seek(SeekFrom::Start(position)).unwrap();
		disk.write_all(data).unwrap();
	}

	fn peek(image: &Path, position: u64, length: usize) -> Vec<u8> {
		let mut disk = File::open(image).unwrap();
		disk.seek(SeekFrom::Start(position)).unwrap();
		let mut data = vec![0; length];
		disk.read_exact(&mut data).unwrap();
		data
	}

	fn fat_entry_position(image: &Path, fat_index: u64, cluster: u64) -> u64 {
		let boot = peek(image, PARTITION_OFFSET, 512);
		let (bytes_per_sector, reserved, sectors_per_fat) = (
			u64::from(le16(&boot, 11)),
			u64::from(le16(&boot, 14)),
			u64::from(le32(&boot, 36)),
		);
		PARTITION_OFFSET + (reserved + fat_index * sectors_per_fat) * bytes_per_sector + cluster * 4
	}

	fn refused(image: &Path, rule: &str) {
		let error = validate_image(image, PARTITION_OFFSET).unwrap_err();
		assert!(
			error.to_string().contains(rule),
			"{error} should name {rule}"
		);
	}

	#[test]
	fn a_good_image_validates_with_its_geometry() {
		if !tools_or_skip(&TOOLS) {
			return;
		}
		let dir = tempfile::tempdir().unwrap();
		let volume = validate_image(&image(dir.path()), PARTITION_OFFSET).unwrap();
		assert!(volume.mirrored && volume.active_fat == 0 && volume.fat_count == 2);
		assert_eq!(
			volume.cluster_bytes(),
			u64::from(volume.sectors_per_cluster) * u64::from(volume.bytes_per_sector)
		);
	}

	#[test]
	fn contradictory_fat_mirrors_are_refused() {
		if !tools_or_skip(&TOOLS) {
			return;
		}
		let dir = tempfile::tempdir().unwrap();
		let disk = image(dir.path());
		poke(
			&disk,
			fat_entry_position(&disk, 1, 9),
			&0x0FFF_FFFFu32.to_le_bytes(),
		);
		refused(&disk, "FAT mirror");
	}

	#[test]
	fn out_of_range_geometry_is_refused() {
		if !tools_or_skip(&TOOLS) {
			return;
		}
		let cases: [(u64, Vec<u8>, &str); 7] = [
			(11, 3000u16.to_le_bytes().to_vec(), "bytes per sector"),
			(13, vec![3], "sectors per cluster"),
			(14, 0u16.to_le_bytes().to_vec(), "reserved sectors"),
			(16, vec![0], "FAT count"),
			(36, 0u32.to_le_bytes().to_vec(), "not FAT32"),
			(44, 1u32.to_le_bytes().to_vec(), "root cluster"),
			(36, (1u32 << 30).to_le_bytes().to_vec(), "FAT geometry"),
		];
		for (position, bytes, rule) in cases {
			let dir = tempfile::tempdir().unwrap();
			let disk = image(dir.path());
			poke(&disk, PARTITION_OFFSET + position, &bytes);
			refused(&disk, rule);
		}
	}

	#[test]
	fn a_chain_that_leaves_the_data_area_is_refused() {
		if !tools_or_skip(&TOOLS) {
			return;
		}
		let dir = tempfile::tempdir().unwrap();
		let disk = image(dir.path());
		for index in [0, 1] {
			poke(
				&disk,
				fat_entry_position(&disk, index, 12),
				&0x0FFF_F000u32.to_le_bytes(),
			);
		}
		refused(&disk, "cluster chain");
	}

	#[test]
	fn a_partition_start_that_is_not_the_mbrs_is_refused() {
		if !tools_or_skip(&TOOLS) {
			return;
		}
		let dir = tempfile::tempdir().unwrap();
		let disk = image(dir.path());
		let error = validate_image(&disk, PARTITION_OFFSET + 512).unwrap_err();
		assert!(error.to_string().contains("partition start"));
	}

	#[test]
	fn a_disk_without_a_partition_table_is_unsupported() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("blank.img");
		std::fs::write(&path, vec![0u8; PARTITION_OFFSET as usize + 4096]).unwrap();
		refused(&path, "MBR");
		write_mbr(&path, PARTITION_OFFSET, None, 0x07);
		refused(&path, "not FAT32");
		refused(dir.path(), "not a regular file");
	}

	#[cfg(target_os = "linux")]
	#[test]
	fn an_image_another_process_holds_a_lock_on_is_in_use() {
		if !tools_or_skip(&TOOLS) {
			return;
		}
		let dir = tempfile::tempdir().unwrap();
		let disk = image(dir.path());
		// A writer's lock conflicts with a second open file description's, as QEMU's would.
		let held = std::fs::OpenOptions::new()
			.read(true)
			.write(true)
			.open(&disk)
			.unwrap();
		lock_whole_file(&held, true).unwrap();
		refused(&disk, "image in use");
		drop(held);
		// Another test's child may hold a copy of the descriptor for the instant between its fork and its exec.
		let freed = (0..100).any(|_| {
			std::thread::sleep(std::time::Duration::from_millis(20));
			validate_image(&disk, PARTITION_OFFSET).is_ok()
		});
		assert!(freed);
	}

	/// A child another thread forks while the image is open holds a copy of the descriptor until it execs; dropping the image must
	/// still release the lock at once.
	#[cfg(target_os = "linux")]
	#[test]
	fn dropping_a_locked_image_unlocks_it_while_a_forked_child_holds_the_descriptor() {
		if !tools_or_skip(&TOOLS) {
			return;
		}
		let dir = tempfile::tempdir().unwrap();
		let disk = image(dir.path());
		let (locked, _) = open_checked(&disk, PARTITION_OFFSET, true).unwrap();
		// A child that inherited the open file description, as the forked child would for its instant before the exec.
		let copy = nix::unistd::dup(&*locked).unwrap();
		let mut child = std::process::Command::new("sleep")
			.arg("30")
			.stdin(std::process::Stdio::from(copy))
			.spawn()
			.unwrap();
		drop(locked);
		let reopened = open_checked(&disk, PARTITION_OFFSET, true);
		child.kill().unwrap();
		child.wait().unwrap();
		assert!(reopened.is_ok(), "{:?}", reopened.err());
	}
}
