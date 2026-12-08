// Puts a registry hive into a normal form in place, at the same size.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The times the guest's clock wrote (the base block's, every key's last write, the profile load times and the Administrator's last
//! logon) are set to one moment, the free cells are zeroed and the base block's checksum is recomputed. Nothing is moved, so every
//! offset in the hive stays valid. A hive that is not clean (its two sequence numbers differ) is refused, because its log may hold
//! changes the primary file does not yet. A port of `image/hivenormal.py`.

use std::fmt;

use crate::vm::hive::{HIVE_BINS_START, Hive};

const FILETIME_UNIX_DELTA: i64 = 11_644_473_600;
const BASE_BLOCK_BYTES: usize = HIVE_BINS_START;
const SEQUENCE_PRIMARY: usize = 4;
const SEQUENCE_SECONDARY: usize = 8;
const TIMESTAMP_AT: usize = 12;
const BINS_LENGTH_AT: usize = 0x28;
const CHECKSUM_AT: usize = 0x1FC;
const CHECKSUM_WORDS: usize = 127;
const BIN_HEADER_BYTES: usize = 32;
const PROFILE_LIST: &str = r"Microsoft\Windows NT\CurrentVersion\ProfileList";
const SAM_USERS: &str = r"SAM\Domains\Account\Users";
const LAST_LOGON_AT: usize = 8;
const LAST_LOGON_VALUE_BYTES: usize = 16;

/// A hive that cannot be put into its normal form safely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiveNormalError(pub String);

impl fmt::Display for HiveNormalError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter.write_str(&self.0)
	}
}

impl std::error::Error for HiveNormalError {}

/// What a hive's normal form changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HiveNormalReport {
	/// Keys whose last-write time was set.
	pub keys_stamped: u64,
	/// Free cells that held bytes and now hold zeros.
	pub free_cells_zeroed: u64,
	/// Profile load times set.
	pub profile_times: u64,
	/// Last logons set.
	pub last_logons: u64,
}

/// A Unix time as a Windows FILETIME (100 ns ticks since 1601).
pub fn filetime(epoch: i64) -> u64 {
	((epoch + FILETIME_UNIX_DELTA) * 10_000_000) as u64
}

fn u32_at(data: &[u8], at: usize) -> Result<u32, HiveNormalError> {
	data.get(at..at + 4)
		.map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
		.ok_or_else(|| short(at, 4, data.len()))
}

fn short(at: usize, need: usize, have: usize) -> HiveNormalError {
	HiveNormalError(format!(
		"unpack_from requires a buffer of at least {} bytes for unpacking {need} bytes at offset {at} (actual buffer size is {have})",
		at + need
	))
}

fn put(data: &mut [u8], at: usize, bytes: &[u8]) -> Result<(), HiveNormalError> {
	let have = data.len();
	data.get_mut(at..at + bytes.len())
		.ok_or_else(|| short(at, bytes.len(), have))?
		.copy_from_slice(bytes);
	Ok(())
}

/// The base block's checksum: the XOR of its first 127 dwords, with 0 and 0xFFFFFFFF stored as 1 and 0xFFFFFFFE.
pub fn checksum(data: &[u8]) -> u32 {
	let mut value = 0u32;
	for index in 0..CHECKSUM_WORDS {
		value ^= u32::from_le_bytes([
			data[index * 4],
			data[index * 4 + 1],
			data[index * 4 + 2],
			data[index * 4 + 3],
		]);
	}
	match value {
		0xFFFF_FFFF => 0xFFFF_FFFE,
		0 => 1,
		other => other,
	}
}

/// Whether the bytes are a registry hive's (a base block and the `regf` signature).
pub fn is_hive(data: &[u8]) -> bool {
	data.len() >= BASE_BLOCK_BYTES && &data[..4] == b"regf"
}

fn walk_cells(
	data: &mut [u8],
	report: &mut HiveNormalReport,
	stamp: u64,
) -> Result<(), HiveNormalError> {
	let bins_end = BASE_BLOCK_BYTES + u32_at(data, BINS_LENGTH_AT)? as usize;
	if bins_end > data.len() {
		return Err(HiveNormalError(format!(
			"the base block says the bins end at {bins_end} but the hive is {} bytes",
			data.len()
		)));
	}
	let mut position = BASE_BLOCK_BYTES;
	while position < bins_end {
		if data.get(position..position + 4) != Some(b"hbin") {
			return Err(HiveNormalError(format!("no bin header at {position:#x}")));
		}
		let bin_size = u32_at(data, position + 8)? as usize;
		if bin_size < BIN_HEADER_BYTES || position + bin_size > bins_end {
			return Err(HiveNormalError(format!(
				"the bin at {position:#x} has the size {bin_size}, which leaves the hive"
			)));
		}
		let mut cell_at = position + BIN_HEADER_BYTES;
		while cell_at < position + bin_size {
			let cell_size = u32_at(data, cell_at)? as i32;
			let length = cell_size.unsigned_abs() as usize;
			if length < 8 || !length.is_multiple_of(8) || cell_at + length > position + bin_size {
				return Err(HiveNormalError(format!(
					"the cell at {cell_at:#x} has the size {cell_size}, which does not fit its bin"
				)));
			}
			if cell_size > 0 {
				if data[cell_at + 4..cell_at + length]
					.iter()
					.any(|byte| *byte != 0)
				{
					data[cell_at + 4..cell_at + length].fill(0);
					report.free_cells_zeroed += 1;
				}
			} else if &data[cell_at + 4..cell_at + 6] == b"nk" {
				// an nk cell: signature, flags, then the last-write time
				put(data, cell_at + 8, &stamp.to_le_bytes())?;
				report.keys_stamped += 1;
			}
			cell_at += length;
		}
		position += bin_size;
	}
	Ok(())
}

fn set_profile_times(
	data: &mut [u8],
	hive: &Hive,
	stamp: u64,
	report: &mut HiveNormalReport,
) -> Result<(), String> {
	let Some(profile_list) = hive.open_key(PROFILE_LIST).map_err(|e| e.to_string())? else {
		return Ok(());
	};
	for profile in profile_list.subkeys().map_err(|e| e.to_string())? {
		let low = profile
			.value_data_location("ProfileLoadTimeLow")
			.map_err(|e| e.to_string())?;
		let high = profile
			.value_data_location("ProfileLoadTimeHigh")
			.map_err(|e| e.to_string())?;
		let (Some(low), Some(high)) = (low, high) else {
			continue;
		};
		if low.1 != 4 || high.1 != 4 {
			continue;
		}
		let current = |at: usize| u32_at(data, at).map_err(|error| error.0);
		if current(low.0)? == 0 && current(high.0)? == 0 {
			continue; // a profile that never loaded keeps its zero
		}
		put(data, low.0, &((stamp & 0xFFFF_FFFF) as u32).to_le_bytes()).map_err(|e| e.0)?;
		put(data, high.0, &((stamp >> 32) as u32).to_le_bytes()).map_err(|e| e.0)?;
		report.profile_times += 1;
	}
	Ok(())
}

fn set_last_logons(
	data: &mut [u8],
	hive: &Hive,
	stamp: u64,
	report: &mut HiveNormalReport,
) -> Result<(), String> {
	let Some(users) = hive.open_key(SAM_USERS).map_err(|e| e.to_string())? else {
		return Ok(());
	};
	for user in users.subkeys().map_err(|e| e.to_string())? {
		let Some(location) = user.value_data_location("F").map_err(|e| e.to_string())? else {
			continue;
		};
		if location.1 < LAST_LOGON_VALUE_BYTES {
			continue;
		}
		let position = location.0 + LAST_LOGON_AT;
		let current = data
			.get(position..position + 8)
			.ok_or_else(|| short(position, 8, data.len()).0)?;
		if current.iter().any(|byte| *byte != 0) {
			// an account that never logged on keeps its zero
			put(data, position, &stamp.to_le_bytes()).map_err(|e| e.0)?;
			report.last_logons += 1;
		}
	}
	Ok(())
}

/// Rewrites `data` in place. `kind` is the hive's upper-case file name: `SOFTWARE` also gets its profile load times set and `SAM` its
/// last logons. A hive that is dirty or whose cells do not add up is refused (the caller writes the bytes back only when this
/// returns).
pub fn normalise_hive(
	data: &mut [u8],
	epoch: i64,
	name: &str,
	kind: &str,
) -> Result<HiveNormalReport, HiveNormalError> {
	if !is_hive(data) {
		return Err(HiveNormalError(format!("{name} is not a registry hive")));
	}
	if data[SEQUENCE_PRIMARY..SEQUENCE_PRIMARY + 4]
		!= data[SEQUENCE_SECONDARY..SEQUENCE_SECONDARY + 4]
	{
		return Err(HiveNormalError(format!(
			"{name} is dirty: its sequence numbers differ, so its log may hold changes the file does not"
		)));
	}
	let stamp = filetime(epoch);
	let mut report = HiveNormalReport::default();
	let wrapped = |text: String| HiveNormalError(format!("{name}: {text}"));
	let hive = Hive::new(data.to_vec()).map_err(|error| wrapped(error.to_string()))?;
	put(data, TIMESTAMP_AT, &stamp.to_le_bytes()).map_err(|error| wrapped(error.0))?;
	walk_cells(data, &mut report, stamp)?;
	if kind == "SOFTWARE" {
		set_profile_times(data, &hive, stamp, &mut report).map_err(wrapped)?;
	} else if kind == "SAM" {
		set_last_logons(data, &hive, stamp, &mut report).map_err(wrapped)?;
	}
	let sum = checksum(data);
	put(data, CHECKSUM_AT, &sum.to_le_bytes())?;
	Ok(report)
}
