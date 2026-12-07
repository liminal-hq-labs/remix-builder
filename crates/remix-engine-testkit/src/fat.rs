// A small FAT32 disk image made with mtools, for the test-boot tests.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `make_fat_image`, `write_mbr` and `put` of `engine/tests/vm_support.py`: a raw image with an MBR and one FAT32
//! partition at 1 MiB, made with `mformat`, and files put in with `mmd` and `mcopy` (never the code under test).

use std::path::{Path, PathBuf};
use std::process::Command;

/// Where the partition starts in the image.
pub const PARTITION_OFFSET: u64 = 1024 * 1024;

fn mtools(tool: &str) -> Command {
	let mut command = Command::new(crate::find_tool(tool).unwrap_or_else(|| PathBuf::from(tool)));
	command.env("MTOOLS_SKIP_CHECK", "1");
	command
}

/// The `-i` argument mtools takes for the partition of `image`.
pub fn spec(image: &Path) -> String {
	format!("{}@@{PARTITION_OFFSET}", image.display())
}

/// Writes a one-partition MBR: the partition is `kind`, from `start` for `length` bytes (to the end of the file when `None`).
pub fn write_mbr(image: &Path, start: u64, length: Option<u64>, kind: u8) {
	let length = length
		.unwrap_or_else(|| std::fs::metadata(image).expect("the image is there").len() - start);
	let mut sector = [0u8; 512];
	sector[446] = 0x80;
	sector[450] = kind;
	sector[454..458].copy_from_slice(&((start / 512) as u32).to_le_bytes());
	sector[458..462].copy_from_slice(&((length / 512) as u32).to_le_bytes());
	sector[510] = 0x55;
	sector[511] = 0xAA;
	use std::io::Write;
	let mut file = std::fs::OpenOptions::new()
		.write(true)
		.open(image)
		.expect("the image opens");
	file.write_all(&sector).expect("the sector is written");
}

/// A raw disk image with an MBR and one small FAT32 partition at 1 MiB, made with `mformat`. Needs mtools.
pub fn fat_image(path: &Path, megabytes: u64) {
	let file = std::fs::File::create(path).expect("the image can be made");
	file.set_len(PARTITION_OFFSET + megabytes * 1024 * 1024)
		.expect("the image can grow");
	drop(file);
	let output = mtools("mformat")
		.args([
			"-i",
			&spec(path),
			"-F",
			"-T",
			&(megabytes * 2048).to_string(),
			"-h",
			"1",
			"-s",
			"1",
			"::",
		])
		.output()
		.expect("mformat runs");
	assert!(
		output.status.success(),
		"mformat: {}",
		String::from_utf8_lossy(&output.stderr)
	);
	write_mbr(path, PARTITION_OFFSET, None, 0x0C);
}

/// Writes `data` to `name` inside the image, making its folders.
pub fn put(image: &Path, name: &str, data: &[u8], scratch: &Path) {
	let parts: Vec<&str> = name.split('/').collect();
	for count in 1..parts.len() {
		let _ = mtools("mmd")
			.args([
				"-i",
				&spec(image),
				&format!("::/{}", parts[..count].join("/")),
			])
			.output();
	}
	let source = scratch.join("put.tmp");
	std::fs::write(&source, data).expect("the file can be written");
	let output = mtools("mcopy")
		.args(["-o", "-i", &spec(image)])
		.arg(&source)
		.arg(format!("::/{name}"))
		.output()
		.expect("mcopy runs");
	assert!(
		output.status.success(),
		"mcopy: {}",
		String::from_utf8_lossy(&output.stderr)
	);
	let _ = std::fs::remove_file(source);
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn an_image_has_an_mbr_and_holds_what_was_put_in() {
		if !crate::tools_or_skip(&["mformat", "mcopy", "mmd"]) {
			return;
		}
		let dir = tempfile::tempdir().unwrap();
		let image = dir.path().join("disk.img");
		fat_image(&image, 8);
		put(&image, "a/b/c.txt", b"hello", dir.path());
		let bytes = std::fs::read(&image).unwrap();
		assert_eq!(&bytes[510..512], b"\x55\xaa");
		assert_eq!(bytes.len() as u64, PARTITION_OFFSET + 8 * 1024 * 1024);
		let output = mtools("mtype")
			.args(["-i", &spec(&image), "::/a/b/c.txt"])
			.output()
			.unwrap();
		assert_eq!(output.stdout, b"hello");
	}
}
