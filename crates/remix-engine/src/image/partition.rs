// Where the installed system's partition starts, read from the disk's MBR instead of assumed.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The first partition of a FAT type. A port of `image/partition.py`.

use std::fs::File;
use std::path::Path;

use crate::vm::fatcheck::{FatCheckError, partition_table};

/// FAT12/16/32 with and without LBA, and the base disc's own 0x96.
pub const FAT_TYPES: [u8; 7] = [0x01, 0x04, 0x06, 0x0B, 0x0C, 0x0E, 0x96];

/// The byte offset of the image's first FAT partition, else of its first partition. An image with no partition table is an error.
pub fn partition_offset(image: &Path) -> Result<u64, FatCheckError> {
	let unreadable = |error: std::io::Error| FatCheckError {
		rule: "unreadable".into(),
		detail: format!("{} cannot be opened: {error}", image.display()),
	};
	let mut disk = File::open(image).map_err(unreadable)?;
	let size = disk.metadata().map_err(unreadable)?.len();
	let entries = partition_table(&mut disk, size)?;
	if let Some((_, start, _)) = entries.iter().find(|entry| FAT_TYPES.contains(&entry.0)) {
		return Ok(*start);
	}
	match entries.first() {
		Some((_, start, _)) => Ok(*start),
		None => Err(FatCheckError {
			rule: "mbr".into(),
			detail: format!("{} has no partition", image.display()),
		}),
	}
}

#[cfg(test)]
mod tests {
	use remix_engine_testkit::fat::{PARTITION_OFFSET, fat_image, write_mbr};
	use remix_engine_testkit::tools_or_skip;

	use super::*;

	#[test]
	fn the_offset_is_read_from_the_mbr() {
		if !tools_or_skip(&["mformat", "mcopy", "mmd"]) {
			return;
		}
		let dir = tempfile::tempdir().unwrap();
		let image = dir.path().join("one.img");
		fat_image(&image, 8);
		assert_eq!(partition_offset(&image).unwrap(), PARTITION_OFFSET);
		write_mbr(&image, PARTITION_OFFSET, Some(4 * 1024 * 1024), 0x0B);
		assert_eq!(partition_offset(&image).unwrap(), PARTITION_OFFSET);
	}

	#[test]
	fn a_disk_with_no_partition_table_is_refused() {
		let dir = tempfile::tempdir().unwrap();
		let blank = dir.path().join("blank.img");
		std::fs::write(&blank, vec![0u8; 4096]).unwrap();
		assert!(partition_offset(&blank).is_err());
	}
}
