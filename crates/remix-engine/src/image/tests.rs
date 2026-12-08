// The normal form, the zero-free step and the parts: ports of `test_image_normal.py` and `test_image_parts.py`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

use std::path::{Path, PathBuf};
use std::sync::Arc;

use remix_engine_testkit::fat::{PARTITION_OFFSET, fat_image, write_mbr};
use remix_engine_testkit::image::{
	CONFIG, EPOCH, build_image, key_times, put_at, sam_hive, software_hive,
};
use remix_engine_testkit::{find_tool, tools_or_skip};
use sha2::{Digest, Sha256};

use super::fatwalk::{read_entries, walk_directories};
use super::hivenormal::{HiveNormalError, checksum, filetime, normalise_hive};
use super::normalform::{NORMAL_FORM_VERSION, apply_normal_form, dos_date_and_time};
use super::parts::{Zstd, make_parts, part_name, read_back, read_parts, workers_for};
use super::zerofree::{copy_sparse, dig_holes, zero_free_clusters};
use crate::host::memory::Memory;
use crate::host::process::SystemRunner;
use crate::vm::fatcheck::{open_checked, read_fat};
use crate::vm::hive::Hive;

const MTOOLS: [&str; 6] = ["mformat", "mcopy", "mmd", "mdir", "mtype", "mdel"];
const MIB: u64 = 1024 * 1024;

fn zstd() -> Zstd {
	Zstd::at(
		find_tool("zstd").expect("zstd"),
		Arc::new(SystemRunner::new(Arc::new(Memory::new()))),
	)
}

fn sha(data: &[u8]) -> String {
	hex::encode(Sha256::digest(data))
}

// ---- the hive normal form ---------------------------------------------------------------------------------------------------------

#[test]
fn the_hive_normal_form_sets_times_zeroes_free_cells_and_fixes_the_checksum() {
	let mut data = software_hive();
	let size = data.len();
	let report = normalise_hive(&mut data, EPOCH, "SOFTWARE", "SOFTWARE").unwrap();
	assert_eq!(data.len(), size);
	assert_eq!(key_times(&data), vec![filetime(EPOCH)]);
	assert!(report.keys_stamped >= 6);
	assert_eq!(data[12..20], filetime(EPOCH).to_le_bytes());
	assert_eq!(report.free_cells_zeroed, 1);
	assert!(!data.windows(4).any(|window| window == b"junk"));
	assert_eq!(
		u32::from_le_bytes(data[0x1FC..0x200].try_into().unwrap()),
		checksum(&data)
	);
	let hive = Hive::new(data.clone()).unwrap();
	let profile = hive
		.open_key(&format!(
			r"Microsoft\Windows NT\CurrentVersion\ProfileList\{}",
			remix_engine_testkit::image::SID
		))
		.unwrap()
		.unwrap();
	let low = profile.value("ProfileLoadTimeLow").unwrap().unwrap();
	let high = profile.value("ProfileLoadTimeHigh").unwrap().unwrap();
	assert_eq!(low.dword(), Some((filetime(EPOCH) & 0xFFFF_FFFF) as u32));
	assert_eq!(high.dword(), Some((filetime(EPOCH) >> 32) as u32));
	assert_eq!(report.profile_times, 1); // the profile that never loaded keeps its zeros
}

#[test]
fn the_hive_normal_form_is_idempotent_and_ignores_the_host_clock() {
	let (mut first, mut other) = (software_hive(), software_hive());
	for byte in &mut other[12..20] {
		*byte ^= 0x5A; // the same hive, stamped at another time
	}
	normalise_hive(&mut first, EPOCH, "a", "SOFTWARE").unwrap();
	normalise_hive(&mut other, EPOCH, "b", "SOFTWARE").unwrap();
	assert_eq!(first, other);
	let mut again = first.clone();
	let report = normalise_hive(&mut again, EPOCH, "a", "SOFTWARE").unwrap();
	assert_eq!(report.free_cells_zeroed, 0);
	assert_eq!(again, first);
	assert_ne!(software_hive(), first);
}

#[test]
fn sam_last_logon_is_set_only_for_an_account_that_has_one() {
	let mut data = sam_hive();
	let report = normalise_hive(&mut data, EPOCH, "SAM", "SAM").unwrap();
	let hive = Hive::new(data).unwrap();
	let users = hive
		.open_key(r"SAM\Domains\Account\Users")
		.unwrap()
		.unwrap();
	let mut logons = Vec::new();
	for user in users.subkeys().unwrap() {
		if let Some(value) = user.value("F").unwrap() {
			logons.push((
				user.name.clone(),
				u64::from_le_bytes(value.data[8..16].try_into().unwrap()),
			));
		}
	}
	assert_eq!(
		logons,
		vec![
			("000001F4".to_string(), filetime(EPOCH)),
			("000001F5".to_string(), 0)
		]
	);
	assert_eq!(report.last_logons, 1);
}

#[test]
fn a_dirty_or_broken_hive_is_refused() {
	let mut dirty = software_hive();
	dirty[4..8].copy_from_slice(&7u32.to_le_bytes());
	let error = normalise_hive(&mut dirty, EPOCH, "SYSTEM", "SYSTEM").unwrap_err();
	assert!(error.0.contains("dirty"), "{error}");
	let mut torn = software_hive();
	torn[0x28..0x2C].copy_from_slice(&10_000_000u32.to_le_bytes());
	let error = normalise_hive(&mut torn, EPOCH, "SYSTEM", "SYSTEM").unwrap_err();
	assert!(error.0.contains("bins end"), "{error}");
	let mut plain = [b"MZ".as_slice(), &[0u8; 8000]].concat();
	assert_eq!(
		normalise_hive(&mut plain, EPOCH, "x", ""),
		Err(HiveNormalError("x is not a registry hive".into()))
	);
}

// ---- the normal form of a disk ----------------------------------------------------------------------------------------------------

#[test]
fn the_dos_date_of_the_epoch() {
	let (date, time) = dos_date_and_time(EPOCH).unwrap();
	assert_eq!((date >> 9) + 1980, 2026);
	assert_eq!((date >> 5) & 15, 12);
	assert_eq!(date & 31, 1);
	assert_eq!(time, 0);
	assert!(dos_date_and_time(100).is_err());
}

/// Every live entry's (create time to access date, modify) bytes and every deleted slot's bytes, by path.
fn directory_times(image: &Path) -> Vec<(String, Vec<u8>)> {
	let (mut disk, volume) = open_checked(image, PARTITION_OFFSET, false).unwrap();
	let fat = read_fat(&mut disk, &volume, None).unwrap();
	let mut found = Vec::new();
	walk_directories(&mut disk, &volume, &fat, &mut |_, directory| {
		for entry in read_entries(&directory.data) {
			let raw = &directory.data[entry.offset..entry.offset + 32];
			let path = format!("{}/{}", directory.path, entry.name)
				.trim_start_matches('/')
				.to_string();
			if entry.deleted {
				found.push((
					format!("{}/<deleted {}>", directory.path, entry.offset)
						.trim_start_matches('/')
						.to_string(),
					raw.to_vec(),
				));
			} else if !entry.is_long_name_part() && !entry.is_label() {
				found.push((path, [&raw[13..20], &raw[22..26]].concat()));
			}
		}
		Ok(())
	})
	.unwrap();
	found
}

#[test]
fn the_walker_sees_long_names_and_folders() {
	if !tools_or_skip(&MTOOLS) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let image = build_image(dir.path(), "disk.img", 1_000_000_000, 40, "PAGEFILE.SYS");
	let names: Vec<String> = directory_times(&image)
		.into_iter()
		.map(|(name, _)| name)
		.collect();
	assert!(
		names.contains(&"ReactOS/SYSTEM32/CONFIG/SOFTWARE".to_string())
			|| names.iter().any(|name| name.ends_with("/SOFTWARE")),
		"{names:?}"
	);
	assert!(
		names
			.iter()
			.any(|name| name.ends_with("/A Longer Name.txt"))
	);
	assert!(names.iter().any(|name| name.contains("<deleted")));
}

#[test]
fn the_normal_form_stamps_every_entry_blanks_deleted_ones_and_normalises_hives() {
	if !tools_or_skip(&MTOOLS) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let image = build_image(dir.path(), "disk.img", 1_000_000_000, 40, "PAGEFILE.SYS");
	let report = apply_normal_form(&image, EPOCH, None).unwrap();
	let (date, time) = dos_date_and_time(EPOCH).unwrap();
	let mut expected = vec![0u8];
	expected.extend(time.to_le_bytes());
	expected.extend(date.to_le_bytes());
	expected.extend(date.to_le_bytes());
	expected.extend(time.to_le_bytes());
	expected.extend(date.to_le_bytes());
	let after = directory_times(&image);
	let live: Vec<_> = after
		.iter()
		.filter(|(path, _)| !path.contains("<deleted"))
		.collect();
	assert!(!live.is_empty() && live.iter().all(|(_, value)| *value == expected));
	let mut blank = vec![0xE5u8];
	blank.extend([0u8; 31]);
	assert!(
		after
			.iter()
			.filter(|(path, _)| path.contains("<deleted"))
			.all(|(_, value)| *value == blank)
	);
	assert_eq!((report.deleted_entries_blanked, report.hives), (1, 2));
	assert!(report.entries_stamped > 0);
}

#[test]
fn the_normal_form_is_idempotent_and_two_images_differing_only_in_times_reach_the_same_bytes() {
	if !tools_or_skip(&MTOOLS) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let first = build_image(dir.path(), "one.img", 1_000_000_000, 40, "PAGEFILE.SYS");
	let second = build_image(dir.path(), "two.img", 1_700_000_000, 40, "OTHER.TMP");
	assert_ne!(
		std::fs::read(&first).unwrap(),
		std::fs::read(&second).unwrap()
	);
	apply_normal_form(&first, EPOCH, None).unwrap();
	apply_normal_form(&second, EPOCH, None).unwrap();
	assert_eq!(
		std::fs::read(&first).unwrap(),
		std::fs::read(&second).unwrap()
	);
	let once = sha(&std::fs::read(&first).unwrap());
	assert_eq!(
		apply_normal_form(&first, EPOCH, None)
			.unwrap()
			.entries_stamped,
		0
	);
	assert_eq!(sha(&std::fs::read(&first).unwrap()), once);
}

#[test]
fn a_dirty_hive_stops_the_normal_form() {
	if !tools_or_skip(&MTOOLS) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let image = build_image(dir.path(), "disk.img", 1_000_000_000, 40, "PAGEFILE.SYS");
	let mut dirty = software_hive();
	dirty[4..8].copy_from_slice(&9u32.to_le_bytes());
	put_at(
		&image,
		&format!("{CONFIG}/SOFTWARE"),
		&dirty,
		dir.path(),
		1_000_000_000,
	);
	let error = apply_normal_form(&image, EPOCH, None).unwrap_err();
	assert!(error.0.contains("dirty"), "{error}");
}

// ---- zeroing free clusters and sparse files ---------------------------------------------------------------------------------------

#[test]
fn deleted_data_is_zeroed_and_live_data_is_kept() {
	if !tools_or_skip(&MTOOLS) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let image = dir.path().join("z.img");
	fat_image(&image, 8);
	let (secret, kept) = (b"DELETED-DATA-".repeat(4000), b"LIVE-DATA-".repeat(4000));
	put_at(&image, "gone.bin", &secret, dir.path(), 1_700_000_000);
	put_at(&image, "live.bin", &kept, dir.path(), 1_700_000_000);
	let spec = remix_engine_testkit::fat::spec(&image);
	let deleted = std::process::Command::new(find_tool("mdel").unwrap())
		.args(["-i", &spec, "::/gone.bin"])
		.env("MTOOLS_SKIP_CHECK", "1")
		.output()
		.unwrap();
	assert!(deleted.status.success());
	let holds = |needle: &[u8]| {
		std::fs::read(&image)
			.unwrap()
			.windows(needle.len())
			.any(|window| window == needle)
	};
	assert!(holds(&secret[..13])); // a delete leaves the data behind
	let result = zero_free_clusters(&image, None).unwrap();
	assert!(result.zeroed_clusters > 0 && result.free_clusters >= result.zeroed_clusters);
	assert!(!holds(b"DELETED-DATA-"));
	assert!(holds(b"LIVE-DATA-"));
	assert_eq!(zero_free_clusters(&image, None).unwrap().zeroed_clusters, 0);
}

#[test]
fn a_disk_without_a_partition_is_refused() {
	let dir = tempfile::tempdir().unwrap();
	let blank = dir.path().join("blank.img");
	std::fs::write(&blank, vec![0u8; PARTITION_OFFSET as usize + 4096]).unwrap();
	assert!(zero_free_clusters(&blank, None).is_err());
}

#[test]
fn a_sparse_copy_and_dug_holes_keep_every_byte() {
	let dir = tempfile::tempdir().unwrap();
	let source = dir.path().join("a.img");
	let mut data = vec![0u8; 3 * MIB as usize + 123];
	data[5000..5010].copy_from_slice(b"0123456789");
	let last = data.len() - 1;
	data[last] = 9;
	std::fs::write(&source, &data).unwrap();
	let copy = dir.path().join("b.img");
	copy_sparse(&source, &copy).unwrap();
	assert_eq!(std::fs::read(&copy).unwrap(), data);
	dig_holes(&copy).unwrap();
	assert_eq!(std::fs::read(&copy).unwrap(), data);
	assert!(!dir.path().join("b.img.sparse").exists());
}

// ---- the parts --------------------------------------------------------------------------------------------------------------------

fn raw_image(dir: &Path, pieces: &[(&str, u64)], name: &str) -> (PathBuf, Vec<u8>) {
	let mut data = Vec::new();
	for (kind, length) in pieces {
		if *kind == "zero" {
			data.extend(vec![0u8; *length as usize]);
		} else {
			data.extend((0..*length).map(|index| ((index * 7 + 3) % 251) as u8));
		}
	}
	let path = dir.join(name);
	std::fs::write(&path, &data).unwrap();
	(path, data)
}

fn folder(dir: &Path, name: &str) -> PathBuf {
	let path = dir.join(name);
	std::fs::create_dir(&path).unwrap();
	path
}

#[test]
fn part_names_are_byte_ranges() {
	assert_eq!(part_name(0, 8_388_608), "0-8388608.img.zst");
	assert_eq!(part_name(8_388_608, 8_388_608), "8388608-16777216.img.zst");
}

#[test]
fn every_chunk_gets_a_part_and_they_join_back_to_the_image() {
	if !tools_or_skip(&["zstd"]) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let (image, data) = raw_image(
		dir.path(),
		&[("data", MIB), ("zero", MIB * 2), ("data", MIB + 1000)],
		"d.img",
	);
	let out = folder(dir.path(), "parts");
	let result = make_parts(&zstd(), &image, &out, MIB, 3, None, None, None).unwrap();
	assert_eq!(
		(result.size, result.parts, result.zero_parts),
		(data.len() as u64, 5, 2)
	);
	let mut names: Vec<String> = std::fs::read_dir(&out)
		.unwrap()
		.flatten()
		.map(|e| e.file_name().to_string_lossy().into_owned())
		.collect();
	names.sort();
	let mut expected: Vec<String> = (0..data.len() as u64)
		.step_by(MIB as usize)
		.map(|start| part_name(start, MIB))
		.collect();
	expected.push("manifest.json".into());
	expected.sort();
	assert_eq!(names, expected);
	assert_eq!(read_parts(&zstd(), &out).unwrap(), data);
	assert_eq!(result.sha256, sha(&data));
	assert_eq!(read_back(&zstd(), &out, None).unwrap(), result.sha256);
}

#[test]
fn the_manifest_bytes_are_those_rl_wrote() {
	if !tools_or_skip(&["zstd"]) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let (image, data) = raw_image(dir.path(), &[("data", MIB), ("zero", MIB * 3)], "d.img");
	let out = folder(dir.path(), "parts");
	let result = make_parts(
		&zstd(),
		&image,
		&out,
		MIB,
		3,
		None,
		Some(NORMAL_FORM_VERSION),
		None,
	)
	.unwrap();
	let golden = format!(
		"{{\n \"image\": \"remix.img\",\n \"size\": 4194304,\n \"chunk\": 1048576,\n \"level\": 3,\n \"parts\": 4,\n \"zeroParts\": 3,\n \"compressedBytes\": {},\n \"sha256\": \"{}\",\n \"normalForm\": 1\n}}",
		result.compressed_bytes,
		sha(&data)
	);
	assert_eq!(
		std::fs::read(out.join("manifest.json")).unwrap(),
		golden.as_bytes()
	);
	let total: u64 = std::fs::read_dir(&out)
		.unwrap()
		.flatten()
		.filter(|e| e.file_name().to_string_lossy().ends_with(".zst"))
		.map(|e| e.metadata().unwrap().len())
		.sum();
	assert_eq!(result.compressed_bytes, total);
}

#[test]
fn the_normal_form_key_is_left_out_and_a_short_last_chunk_holds_only_its_bytes() {
	if !tools_or_skip(&["zstd"]) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let (image, data) = raw_image(dir.path(), &[("zero", MIB + 10)], "d.img");
	let out = folder(dir.path(), "parts");
	make_parts(&zstd(), &image, &out, MIB, 3, None, None, None).unwrap();
	assert!(
		!std::fs::read_to_string(out.join("manifest.json"))
			.unwrap()
			.contains("normalForm")
	);
	assert_eq!(read_parts(&zstd(), &out).unwrap(), data);
	assert_eq!(read_back(&zstd(), &out, None).unwrap(), sha(&data));
}

#[test]
fn parts_are_identical_across_runs_and_worker_counts() {
	if !tools_or_skip(&["zstd"]) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let (image, _) = raw_image(dir.path(), &[("data", MIB), ("zero", MIB)], "d.img");
	let (one, two) = (folder(dir.path(), "one"), folder(dir.path(), "two"));
	make_parts(&zstd(), &image, &one, MIB, 3, Some(1), None, None).unwrap();
	make_parts(&zstd(), &image, &two, MIB, 3, Some(3), None, None).unwrap();
	for entry in std::fs::read_dir(&one).unwrap().flatten() {
		assert_eq!(
			std::fs::read(entry.path()).unwrap(),
			std::fs::read(two.join(entry.file_name())).unwrap()
		);
	}
}

#[test]
fn a_bad_chunk_size_is_refused() {
	let dir = tempfile::tempdir().unwrap();
	let (image, _) = raw_image(dir.path(), &[("zero", MIB)], "d.img");
	for chunk in [1000, MIB + 1, 1024] {
		let out = folder(dir.path(), &format!("p{chunk}"));
		let zstd = Zstd::at(
			PathBuf::from("zstd"),
			Arc::new(SystemRunner::new(Arc::new(Memory::new()))),
		);
		let error = make_parts(&zstd, &image, &out, chunk, 3, None, None, None).unwrap_err();
		assert!(error.0.contains("power of two"), "{error}");
	}
}

#[test]
fn the_read_back_finds_a_damaged_missing_or_extra_part() {
	if !tools_or_skip(&["zstd"]) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let (image, _) = raw_image(dir.path(), &[("data", MIB), ("zero", MIB)], "d.img");
	let out = folder(dir.path(), "parts");
	make_parts(&zstd(), &image, &out, MIB, 3, None, None, None).unwrap();
	let first = out.join(part_name(0, MIB));
	let good = std::fs::read(&first).unwrap();
	std::fs::write(&first, &good[..good.len() - 5]).unwrap();
	assert!(
		read_back(&zstd(), &out, None)
			.unwrap_err()
			.0
			.contains("zstd could not read")
	);
	std::fs::write(&first, b"not zstd at all").unwrap();
	assert!(
		read_back(&zstd(), &out, None)
			.unwrap_err()
			.0
			.contains("zstd could not read")
	);
	std::fs::remove_file(&first).unwrap();
	assert!(
		read_back(&zstd(), &out, None)
			.unwrap_err()
			.0
			.contains("cannot be read")
	);
	std::fs::write(&first, &good).unwrap();
	std::fs::write(out.join("stray.txt"), "x").unwrap();
	assert!(
		read_back(&zstd(), &out, None)
			.unwrap_err()
			.0
			.contains("does not name")
	);
}

#[test]
fn the_workers_fit_the_budget() {
	assert!((1..=8).contains(&workers_for(8 * MIB, 19, 1 << 30)));
	assert_eq!(workers_for(8 * MIB, 19, 1), 1);
}

#[test]
fn the_normalised_copy_round_trips_through_the_parts() {
	if !tools_or_skip(&MTOOLS) || !tools_or_skip(&["zstd"]) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let image = build_image(dir.path(), "disk.img", 1_000_000_000, 64, "PAGEFILE.SYS");
	let golden = std::fs::read(&image).unwrap();
	zero_free_clusters(&image, None).unwrap();
	apply_normal_form(&image, EPOCH, None).unwrap();
	let out = folder(dir.path(), "parts");
	let result = make_parts(
		&zstd(),
		&image,
		&out,
		MIB,
		3,
		None,
		Some(NORMAL_FORM_VERSION),
		None,
	)
	.unwrap();
	assert_ne!(std::fs::read(&image).unwrap(), golden);
	assert!(result.zero_parts > 40);
	assert_eq!(
		read_parts(&zstd(), &out).unwrap(),
		std::fs::read(&image).unwrap()
	);
	assert_eq!(read_back(&zstd(), &out, None).unwrap(), result.sha256);
	write_mbr(&image, PARTITION_OFFSET, None, 0x0C);
}
