// Fixtures for the `v86` image's tests: FAT32 disks as an install leaves them, and registry hives stained with a clock time.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `engine/tests/test_image_support.py`: small FAT32 disks made and edited with mtools at a chosen host time, and hives as a
//! guest leaves them (a clock time in the base block and in every key, and junk in a free cell).

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::fat::{PARTITION_OFFSET, fat_image, spec};
use crate::regf::{binary, build_hive, dword, key};

/// 2026-12-01 00:00:00 UTC, the remix epoch.
pub const EPOCH: i64 = 1_796_083_200;
/// A host clock time in FILETIME ticks (1,700,000,000 seconds).
pub const HOST_FILETIME: u64 = (1_700_000_000 + 11_644_473_600) * 10_000_000;
/// The profile the SOFTWARE hive lists.
pub const SID: &str = "S-1-5-21-1-2-3-500";
/// Where the hives are.
pub const CONFIG: &str = "ReactOS/system32/config";

fn checksum(data: &[u8]) -> u32 {
	let mut value = 0u32;
	for index in 0..127 {
		value ^= u32::from_le_bytes(data[index * 4..index * 4 + 4].try_into().unwrap());
	}
	match value {
		0xFFFF_FFFF => 0xFFFF_FFFE,
		0 => 1,
		other => other,
	}
}

/// The hive as a guest leaves it: a clock time in the base block and in every key, and junk in a free cell at the end of the bin.
pub fn stained(hive: &[u8]) -> Vec<u8> {
	let mut data = hive.to_vec();
	data[12..20].copy_from_slice(&HOST_FILETIME.to_le_bytes());
	let mut position = 0x1000 + 32;
	while position < data.len() {
		let size = i32::from_le_bytes(data[position..position + 4].try_into().unwrap());
		if &data[position + 4..position + 6] == b"nk" {
			data[position + 8..position + 16].copy_from_slice(&HOST_FILETIME.to_le_bytes());
		}
		position += size.unsigned_abs() as usize;
	}
	data.extend_from_slice(&64i32.to_le_bytes());
	data.extend(b"junk".repeat(15));
	let length = (data.len() - 0x1000) as u32;
	data[0x1000 + 8..0x1000 + 12].copy_from_slice(&length.to_le_bytes());
	data[0x28..0x2C].copy_from_slice(&length.to_le_bytes());
	let sum = checksum(&data);
	data[0x1FC..0x200].copy_from_slice(&sum.to_le_bytes());
	data
}

/// A SOFTWARE hive with one loaded profile and one that never loaded.
pub fn software_hive() -> Vec<u8> {
	let profile = key(
		vec![
			("ProfileLoadTimeLow", dword(0x1111_1111)),
			("ProfileLoadTimeHigh", dword(0x2222_2222)),
		],
		vec![],
	);
	let never = key(
		vec![
			("ProfileLoadTimeLow", dword(0)),
			("ProfileLoadTimeHigh", dword(0)),
		],
		vec![],
	);
	let list = key(vec![], vec![(SID, profile), ("S-1-5-18", never)]);
	let current = key(vec![], vec![("ProfileList", list)]);
	let nt = key(vec![], vec![("CurrentVersion", current)]);
	let windows = key(vec![], vec![("Windows NT", nt)]);
	stained(&build_hive(vec![("Microsoft", windows)]))
}

/// A SAM hive with one account that logged on and one that never did.
pub fn sam_hive() -> Vec<u8> {
	let mut logged_on = vec![0u8; 8];
	logged_on.extend_from_slice(&HOST_FILETIME.to_le_bytes());
	logged_on.extend(vec![0u8; 64]);
	let users = key(
		vec![],
		vec![
			("000001F4", key(vec![("F", binary(&logged_on))], vec![])),
			("000001F5", key(vec![("F", binary(&[0u8; 80]))], vec![])),
			("Names", key(vec![], vec![])),
		],
	);
	let account = key(vec![], vec![("Users", users)]);
	let domains = key(vec![], vec![("Account", account)]);
	let sam = key(vec![], vec![("Domains", domains)]);
	stained(&build_hive(vec![("SAM", sam)]))
}

/// The last-write time of every live key in a hive.
pub fn key_times(data: &[u8]) -> Vec<u64> {
	let mut times = Vec::new();
	let mut position = 0x1000 + 32;
	while position < data.len() {
		let size = i32::from_le_bytes(data[position..position + 4].try_into().unwrap());
		if size < 0 && &data[position + 4..position + 6] == b"nk" {
			times.push(u64::from_le_bytes(
				data[position + 8..position + 16].try_into().unwrap(),
			));
		}
		position += size.unsigned_abs() as usize;
	}
	times.sort_unstable();
	times.dedup();
	times
}

fn mtools(tool: &str, args: &[&str], host_epoch: i64) -> std::process::Output {
	Command::new(crate::find_tool(tool).unwrap_or_else(|| PathBuf::from(tool)))
		.args(args)
		.env("MTOOLS_SKIP_CHECK", "1")
		.env("SOURCE_DATE_EPOCH", host_epoch.to_string())
		.env("TZ", "UTC")
		.stdin(std::process::Stdio::null())
		.output()
		.expect("mtools runs")
}

/// Writes `data` to `name` inside the image at a host time, making its folders.
pub fn put_at(image: &Path, name: &str, data: &[u8], scratch: &Path, host_epoch: i64) {
	let parts: Vec<&str> = name.split('/').collect();
	for count in 1..parts.len() {
		mtools(
			"mmd",
			&[
				"-i",
				&spec(image),
				&format!("::/{}", parts[..count].join("/")),
			],
			host_epoch,
		);
	}
	let source = scratch.join("put.tmp");
	std::fs::write(&source, data).expect("the file can be written");
	let output = mtools(
		"mcopy",
		&[
			"-o",
			"-i",
			&spec(image),
			&source.display().to_string(),
			&format!("::/{name}"),
		],
		host_epoch,
	);
	assert!(output.status.success(), "mcopy failed");
	let _ = std::fs::remove_file(source);
}

/// A FAT32 image as an install leaves it, written at a host time: a SOFTWARE and a SAM hive, a file that is not a hive, a long name
/// and a deleted file (`scratch_name`) whose data stays behind.
pub fn build_image(
	folder: &Path,
	name: &str,
	host_epoch: i64,
	megabytes: u64,
	scratch_name: &str,
) -> PathBuf {
	let image = folder.join(name);
	fat_image(&image, megabytes);
	{
		use std::io::{Seek, SeekFrom, Write};
		let mut raw = std::fs::OpenOptions::new()
			.write(true)
			.open(&image)
			.unwrap();
		for sector in [0u64, 6] {
			// mformat picks the volume serial from the clock; an install fixes it
			raw.seek(SeekFrom::Start(PARTITION_OFFSET + sector * 512 + 67))
				.unwrap();
			raw.write_all(&[0x21, 0xf3, 0x3c, 0xd0]).unwrap();
		}
	}
	for (file, data) in [
		("SOFTWARE", software_hive()),
		("SAM", sam_hive()),
		("notahive.txt", b"hello".to_vec()),
		("A Longer Name.txt", b"long".to_vec()),
	] {
		put_at(
			&image,
			&format!("{CONFIG}/{file}"),
			&data,
			folder,
			host_epoch,
		);
	}
	put_at(&image, scratch_name, &vec![b'x'; 5000], folder, host_epoch);
	mtools(
		"mdel",
		&["-i", &spec(&image), &format!("::/{scratch_name}")],
		host_epoch,
	);
	image
}
