// Zeroes every free cluster of the FAT32 partition in a raw disk image, and makes the image sparse again.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Deleted files leave their data behind; zeroing it lets the image compress and split into tiny parts. Holes are dug by rewriting the
//! file in Rust rather than with `fallocate --dig-holes`, so it works on every host; on Windows the file is not sparse, which costs
//! disk and not bytes. A port of `image/zerofree.py`, with the sparse copy `cp --sparse=always` made.

use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::partition::partition_offset;
use crate::vm::fatcheck::{FatCheckError, Volume, open_checked, read_fat};

/// The mask of a FAT32 entry's cluster number.
const FAT32_ENTRY_MASK: u32 = 0x0FFF_FFFF;
/// The block a sparse write skips when it is all zeros.
const HOLE_BLOCK: usize = 4096;
/// Free clusters read and compared in one run.
const RUN_CLUSTERS: usize = 256;

/// The image is not a FAT32 disk this can safely change; the message names the rule that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZeroFreeError(pub String);

impl fmt::Display for ZeroFreeError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter.write_str(&self.0)
	}
}

impl std::error::Error for ZeroFreeError {}

/// What zeroing found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZeroFreeResult {
	/// Free clusters.
	pub free_clusters: u64,
	/// Free clusters that held bytes and were cleared.
	pub zeroed_clusters: u64,
	/// Bytes in a cluster.
	pub cluster_bytes: u64,
}

fn failed(image: &Path, text: impl fmt::Display) -> ZeroFreeError {
	ZeroFreeError(format!("{}: {text}", image.display()))
}

/// Every cluster the active FAT marks free; all of them are inside the data area.
pub fn free_clusters(volume: &Volume, fat: &[u32]) -> Vec<u32> {
	(2..volume.cluster_count + 2)
		.filter(|cluster| {
			fat.get(*cluster as usize)
				.is_some_and(|entry| entry & FAT32_ENTRY_MASK == 0)
		})
		.map(|cluster| cluster as u32)
		.collect()
}

fn zero_runs(disk: &mut File, volume: &Volume, free: &[u32]) -> Result<(u64, u64), FatCheckError> {
	let size = volume.cluster_bytes() as usize;
	let zeros = vec![0u8; size];
	let (mut counted, mut zeroed) = (0u64, 0u64);
	let mut at = 0;
	let unreadable = |error: io::Error| FatCheckError {
		rule: "unreadable".into(),
		detail: format!("the disk cannot be read or written: {error}"),
	};
	while at < free.len() {
		// A run of consecutive clusters is read at once and compared a cluster at a time.
		let mut end = at + 1;
		while end < free.len() && end - at < RUN_CLUSTERS && free[end] == free[end - 1] + 1 {
			end += 1;
		}
		for cluster in &free[at..end] {
			let position = volume.cluster_offset(*cluster);
			if position + volume.cluster_bytes() > volume.partition_offset + volume.partition_bytes
			{
				return Err(FatCheckError {
					rule: "cluster bounds".into(),
					detail: format!("cluster {cluster} ends outside its partition"),
				});
			}
		}
		let start = volume.cluster_offset(free[at]);
		let mut block = Vec::with_capacity((end - at) * size);
		disk.seek(SeekFrom::Start(start)).map_err(unreadable)?;
		(&*disk)
			.take(((end - at) * size) as u64)
			.read_to_end(&mut block)
			.map_err(unreadable)?;
		for index in 0..end - at {
			let piece = block.get(index * size..(index + 1) * size).unwrap_or(&[]);
			if piece != zeros.as_slice() {
				disk.seek(SeekFrom::Start(start + (index * size) as u64))
					.map_err(unreadable)?;
				disk.write_all(&zeros).map_err(unreadable)?;
				zeroed += 1;
			}
			counted += 1;
		}
		at = end;
	}
	Ok((counted, zeroed))
}

/// Zeroes the data of every free cluster. Only the free clusters are written; files, directories and the FAT are untouched. The image
/// is checked first (`fatcheck`): nothing is written unless the partition table, the boot sector, the FAT geometry, the mirrors and
/// every cluster chain hold up, and free clusters come from the active FAT.
pub fn zero_free_clusters(
	image: &Path,
	offset: Option<u64>,
) -> Result<ZeroFreeResult, ZeroFreeError> {
	let offset = match offset {
		Some(offset) => offset,
		None => partition_offset(image).map_err(|error| failed(image, error))?,
	};
	let (mut disk, volume) =
		open_checked(image, offset, true).map_err(|error| failed(image, error))?;
	let fat = read_fat(&mut disk, &volume, None).map_err(|error| failed(image, error))?;
	let free = free_clusters(&volume, &fat);
	let (counted, zeroed) =
		zero_runs(&mut disk, &volume, &free).map_err(|error| failed(image, error))?;
	disk.flush().map_err(|error| failed(image, error))?;
	Ok(ZeroFreeResult {
		free_clusters: counted,
		zeroed_clusters: zeroed,
		cluster_bytes: volume.cluster_bytes(),
	})
}

/// Copies `source` to `target` keeping it sparse: a block that is all zeros is left as a hole.
pub fn copy_sparse(source: &Path, target: &Path) -> io::Result<()> {
	let mut input = File::open(source)?;
	write_sparse(&mut input, target)
}

fn write_sparse(input: &mut File, target: &Path) -> io::Result<()> {
	let size = input.metadata()?.len();
	let mut output = File::create(target)?;
	output.set_len(size)?;
	let mut buffer = vec![0u8; 1 << 20];
	for (start, end) in data_extents(input, size)? {
		input.seek(SeekFrom::Start(start))?;
		let mut position = start;
		while position < end {
			let wanted = buffer.len().min((end - position) as usize);
			let read = fill(input, &mut buffer[..wanted])?;
			if read == 0 {
				break;
			}
			for (index, block) in buffer[..read].chunks(HOLE_BLOCK).enumerate() {
				if block.iter().any(|byte| *byte != 0) {
					output.seek(SeekFrom::Start(position + (index * HOLE_BLOCK) as u64))?;
					output.write_all(block)?;
				}
			}
			position += read as u64;
		}
	}
	output.flush()
}

/// The byte ranges of the file that hold data: where the file system knows its holes, the ranges between them; else the whole file.
#[cfg(target_os = "linux")]
fn data_extents(input: &File, size: u64) -> io::Result<Vec<(u64, u64)>> {
	use nix::errno::Errno;
	use nix::unistd::{Whence, lseek};
	let mut found = Vec::new();
	let mut at = 0i64;
	while (at as u64) < size {
		let start = match lseek(input, at, Whence::SeekData) {
			Ok(start) => start,
			Err(Errno::ENXIO) => break, // only a hole is left
			Err(Errno::EINVAL | Errno::EOPNOTSUPP) => return Ok(vec![(0, size)]),
			Err(error) => return Err(io::Error::from(error)),
		};
		let end = lseek(input, start, Whence::SeekHole).map_err(io::Error::from)?;
		found.push((start as u64, (end as u64).min(size)));
		at = end;
	}
	Ok(found)
}

#[cfg(not(target_os = "linux"))]
fn data_extents(_input: &File, size: u64) -> io::Result<Vec<(u64, u64)>> {
	Ok(vec![(0, size)])
}

fn fill(input: &mut File, buffer: &mut [u8]) -> io::Result<usize> {
	let mut total = 0;
	while total < buffer.len() {
		match input.read(&mut buffer[total..])? {
			0 => break,
			count => total += count,
		}
	}
	Ok(total)
}

/// Makes the all-zero blocks of the image holes by writing the file again beside itself and renaming it over the original. A host whose
/// file system has no holes gets the same bytes, not smaller.
pub fn dig_holes(image: &Path) -> Result<(), ZeroFreeError> {
	let mut name = image.as_os_str().to_os_string();
	name.push(".sparse");
	let scratch = PathBuf::from(name);
	let outcome = (|| -> io::Result<()> {
		let mut input = OpenOptions::new().read(true).open(image)?;
		write_sparse(&mut input, &scratch)?;
		std::fs::rename(&scratch, image)
	})();
	if let Err(error) = outcome {
		let _ = std::fs::remove_file(&scratch);
		return Err(ZeroFreeError(format!(
			"making {} sparse failed: {error}",
			image.display()
		)));
	}
	Ok(())
}
