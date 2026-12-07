// The synthetic fork disc: the fixture tree, a real cabinet and an ISO written with the fork's flags.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `engine/tests/fakedisc.py`, so a test works against a real disc file without any ReactOS binary. Unlike the Python
//! one, two builds are byte for byte the same: every file time is one fixed moment and the writer's own dates are set to it too
//! (what `isowrite.py` does for a real build).

use std::path::{Path, PathBuf};
use std::process::Command;

use filetime::FileTime;

/// The publisher the fork's own builds name.
pub const PUBLISHER: &str = "Liminal HQ Labs (unofficial ReactOS remaster)";
/// The moment every file and every date on the disc has.
pub const EPOCH: i64 = 1_700_000_000;
const SECTOR: usize = 2048;

/// The fixture tree in the repository.
pub fn fixture() -> PathBuf {
	crate::repo_root().join("engine/tests/fixtures/synthetic-fork")
}

/// Whether the tools that make the disc are present: `gcab`, `xorriso` and `mkisofs` or `genisoimage`.
pub fn tools_present() -> bool {
	["gcab", "xorriso"]
		.iter()
		.all(|tool| crate::find_tool(tool).is_some())
		&& writer().is_some()
}

fn writer() -> Option<PathBuf> {
	crate::find_tool("mkisofs").or_else(|| crate::find_tool("genisoimage"))
}

fn copy_tree(from: &Path, to: &Path) {
	std::fs::create_dir_all(to).expect("the folder can be made");
	for entry in std::fs::read_dir(from)
		.expect("the fixture is there")
		.flatten()
	{
		let target = to.join(entry.file_name());
		if entry.path().is_dir() {
			copy_tree(&entry.path(), &target);
		} else {
			std::fs::copy(entry.path(), &target).expect("the file can be copied");
		}
	}
}

fn freeze(path: &Path) {
	let time = FileTime::from_unix_time(EPOCH, 0);
	if path.is_dir() {
		for entry in std::fs::read_dir(path)
			.expect("the folder can be read")
			.flatten()
		{
			freeze(&entry.path());
		}
	}
	filetime::set_file_mtime(path, time).expect("the time can be set");
}

/// A real MSZIP cabinet of the named files, made with `gcab`, at `path`.
pub fn make_cabinet(path: &Path, work: &Path, members: &[(&str, &[u8])]) {
	let stem = path.file_stem().expect("a name").to_string_lossy();
	let source = work.join(format!("cab-{stem}"));
	std::fs::create_dir_all(&source).expect("the folder can be made");
	for (name, data) in members {
		std::fs::write(source.join(name), data).expect("the member can be written");
	}
	freeze(&source);
	let output = Command::new(crate::find_tool("gcab").expect("gcab is installed"))
		.args(["-c", "-z", "-n"])
		.arg(path)
		.args(members.iter().map(|(name, _)| source.join(name)))
		.output()
		.expect("gcab runs");
	assert!(
		output.status.success(),
		"gcab: {}",
		String::from_utf8_lossy(&output.stderr)
	);
}

/// Copies the fixture to `tree`, adds `i386/reactos.cab` (and `i386/afterglow.cab` for an old-pipeline look when `rl`), and removes
/// the `drop` paths.
pub fn build_tree(tree: &Path, work: &Path, rl: bool, drop: &[&str]) -> PathBuf {
	copy_tree(&fixture(), tree);
	let members: [(&str, &[u8]); 2] = [("hello.txt", b"hello\n"), ("world.txt", b"world\n")];
	make_cabinet(&tree.join("i386/reactos.cab"), work, &members);
	if rl {
		make_cabinet(
			&tree.join("i386/afterglow.cab"),
			work,
			&[("extra.txt", b"extra\n")],
		);
	}
	for name in drop {
		std::fs::remove_file(tree.join(name)).expect("the file is there");
	}
	freeze(tree);
	tree.to_path_buf()
}

/// Whether the writer is cdrtools (its `-version` names no genisoimage; the cdrkit link reports `mkisofs 2.01` and names it after).
fn is_cdrtools(writer: &Path) -> bool {
	let output = Command::new(writer)
		.arg("-version")
		.output()
		.expect("the writer runs");
	let text = format!(
		"{}{}",
		String::from_utf8_lossy(&output.stdout),
		String::from_utf8_lossy(&output.stderr)
	);
	!text.contains("genisoimage")
}

/// The ISO's `mkisofs` argument list for `tree`, the fork's flags (`FORK-DISC.md`): cdrtools and cdrkit spell the boot options
/// differently, so the flags follow whichever writer is installed.
pub fn writer_args(cdrtools: bool, out: &Path, tree: &Path, publisher: &str) -> Vec<String> {
	let mut args: Vec<String> = [
		"-quiet",
		"-iso-level",
		"4",
		"-publisher",
		publisher,
		"-preparer",
		publisher,
		"-volid",
		"Afterglow",
		"-volset",
		"Afterglow",
	]
	.iter()
	.map(ToString::to_string)
	.collect();
	let rest: &[&str] = if cdrtools {
		&[
			"-eltorito-platform",
			"x86",
			"-eltorito-boot",
			"loader/isoboot.bin",
			"-eltorito-catalog",
			"boot.catalog",
			"-duplicates-once",
		]
	} else {
		&["-b", "loader/isoboot.bin", "-c", "boot.catalog"]
	};
	args.extend(rest.iter().map(ToString::to_string));
	args.extend(
		[
			"-no-emul-boot",
			"-boot-load-size",
			"4",
			"-hide",
			"boot.catalog",
			"-no-cache-inodes",
			"-o",
		]
		.iter()
		.map(ToString::to_string),
	);
	args.push(out.display().to_string());
	args.push(tree.display().to_string());
	args
}

/// Writes `tree` to `out` as an ISO with the fork's flags, a hidden boot catalogue and an isohybrid-style boot signature, then sets the
/// dates the writer took from the clock to [`EPOCH`].
pub fn write_iso(tree: &Path, out: &Path, publisher: &str) -> PathBuf {
	let writer = writer().expect("mkisofs or genisoimage is installed");
	let output = Command::new(&writer)
		.args(writer_args(is_cdrtools(&writer), out, tree, publisher))
		.output()
		.expect("the writer runs");
	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	let mut bytes = std::fs::read(out).expect("the disc was written");
	bytes[510] = 0x55;
	bytes[511] = 0xAA;
	freeze_dates(&mut bytes);
	std::fs::write(out, bytes).expect("the disc can be written");
	out.to_path_buf()
}

fn le32(bytes: &[u8], at: usize) -> usize {
	u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes")) as usize
}

fn record_date() -> [u8; 7] {
	// 2023-11-14 22:13:20 UTC is 1,700,000,000; the year is counted from 1900.
	[123, 11, 14, 22, 13, 20, 0]
}

/// Sets every date the writer took from the clock to [`EPOCH`]: the volume descriptors' creation, modification and effective
/// dates, every directory record's date, and cdrtools' "MKI" sector (its build time and command line) is blanked.
pub fn freeze_dates(iso: &mut [u8]) {
	let mut stamp = b"20231114221320".to_vec();
	stamp.extend_from_slice(b"00\0");
	let mut roots = Vec::new();
	for sector in 16..64 {
		let at = sector * SECTOR;
		if &iso[at + 1..at + 6] != b"CD001" {
			break;
		}
		match iso[at] {
			255 => {
				let next = (sector + 1) * SECTOR;
				if iso.get(next..next + 4) == Some(b"MKI ") {
					iso[next..next + SECTOR].fill(0);
				}
				break;
			}
			1 | 2 => {
				for offset in [813, 830, 864] {
					iso[at + offset..at + offset + 17].copy_from_slice(&stamp);
				}
				iso[at + 156 + 18..at + 156 + 25].copy_from_slice(&record_date());
				roots.push((le32(iso, at + 156 + 2), le32(iso, at + 156 + 10)));
			}
			_ => {}
		}
	}
	let mut seen = std::collections::HashSet::new();
	while let Some((extent, size)) = roots.pop() {
		if !seen.insert(extent) {
			continue;
		}
		let start = extent * SECTOR;
		let mut position = 0;
		while position < size {
			let length = iso[start + position] as usize;
			if length == 0 {
				position = (position / SECTOR + 1) * SECTOR;
				continue;
			}
			let at = start + position;
			iso[at + 18..at + 25].copy_from_slice(&record_date());
			let name_length = iso[at + 32] as usize;
			let name = &iso[at + 33..at + 33 + name_length];
			if iso[at + 25] & 2 != 0 && name != [0] && name != [1] {
				roots.push((le32(iso, at + 2), le32(iso, at + 10)));
			}
			position += length;
		}
	}
}

/// The synthetic fork disc, `fork.iso` (or `rl.iso` when `rl`) in `dir`; its working files are in `dir/work-<name>`.
pub fn synthetic_disc(dir: &Path, rl: bool) -> PathBuf {
	let name = if rl { "rl" } else { "fork" };
	let work = dir.join(format!("work-{name}"));
	std::fs::create_dir_all(&work).expect("the folder can be made");
	let tree = build_tree(&work.join("tree"), &work, rl, &[]);
	write_iso(&tree, &dir.join(format!("{name}.iso")), PUBLISHER)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_record_date_is_the_epoch() {
		// 1,700,000,000 s is Tuesday 14 November 2023, 22:13:20 UTC.
		assert_eq!(record_date(), [123, 11, 14, 22, 13, 20, 0]);
	}

	#[test]
	fn the_disc_built_twice_is_byte_for_byte_the_same() {
		if !crate::tools_or_skip(&["gcab", "xorriso"]) || writer().is_none() {
			return;
		}
		let a = tempfile::tempdir().unwrap();
		let b = tempfile::tempdir().unwrap();
		for rl in [false, true] {
			let first = std::fs::read(synthetic_disc(a.path(), rl)).unwrap();
			std::thread::sleep(std::time::Duration::from_millis(1100));
			let second = std::fs::read(synthetic_disc(b.path(), rl)).unwrap();
			assert!(first == second, "rl={rl}: the discs differ");
			assert_eq!(&first[510..512], b"\x55\xaa");
		}
	}
}
