// A reader for Windows registry hive files (regf): keys, subkeys and values.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Read only and enough for the test boot's checks to compare registry values with the payload manifest; not a general registry
//! library. A port of `engine/src/remix_engine/vm/hive.py`: the same cells are read the same way, and bytes that are not what the
//! reader expects are a [`HiveError`], never a panic.

use std::fmt;

/// `REG_SZ`.
pub const REG_SZ: u32 = 1;
/// `REG_EXPAND_SZ`.
pub const REG_EXPAND_SZ: u32 = 2;
/// `REG_BINARY`.
pub const REG_BINARY: u32 = 3;
/// `REG_DWORD`.
pub const REG_DWORD: u32 = 4;
/// `REG_MULTI_SZ`.
pub const REG_MULTI_SZ: u32 = 7;
/// The most data one block of a big value holds; a longer value is a `db` cell that lists its blocks.
pub const BIG_DATA_BLOCK: usize = 0x3FD8;
/// Offsets in a hive are relative to the first hive bin, after the 4 KiB base block.
pub const HIVE_BINS_START: usize = 0x1000;
/// Set in a value's data length when the data is held in the offset field itself.
pub const INLINE_DATA: u32 = 0x8000_0000;

/// Bytes that are not a hive this reader understands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiveError(pub String);

impl fmt::Display for HiveError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

impl std::error::Error for HiveError {}

fn error(text: impl Into<String>) -> HiveError {
	HiveError(text.into())
}

/// UTF-16 little-endian bytes as text, with bad units replaced.
pub fn utf16(bytes: &[u8]) -> String {
	let units: Vec<u16> = bytes
		.as_chunks::<2>()
		.0
		.iter()
		.map(|pair| u16::from_le_bytes(*pair))
		.collect();
	String::from_utf16_lossy(&units)
}

fn latin1(bytes: &[u8]) -> String {
	bytes.iter().map(|byte| char::from(*byte)).collect()
}

fn u16_at(cell: &[u8], at: usize) -> Result<u16, HiveError> {
	cell.get(at..at + 2)
		.map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
		.ok_or_else(|| error(format!("a cell is too short to hold a value at {at:#x}")))
}

fn u32_at(cell: &[u8], at: usize) -> Result<u32, HiveError> {
	cell.get(at..at + 4)
		.map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
		.ok_or_else(|| error(format!("a cell is too short to hold a value at {at:#x}")))
}

/// A value of a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryValue {
	/// The value's name (empty for the default value).
	pub name: String,
	/// Its type (`REG_SZ` and the rest).
	pub kind: u32,
	/// Its data.
	pub data: Vec<u8>,
}

impl RegistryValue {
	/// The value as text: a string for `REG_SZ` and `REG_EXPAND_SZ`, the first string of a `REG_MULTI_SZ`; empty for any other type.
	pub fn text(&self) -> String {
		if ![REG_SZ, REG_EXPAND_SZ, REG_MULTI_SZ].contains(&self.kind) {
			return String::new();
		}
		utf16(&self.data)
			.split('\0')
			.next()
			.unwrap_or_default()
			.to_string()
	}

	/// The number of a `REG_DWORD`; `None` for any other type or a value that is not four bytes.
	pub fn dword(&self) -> Option<u32> {
		if self.kind != REG_DWORD {
			return None;
		}
		<[u8; 4]>::try_from(self.data.as_slice())
			.ok()
			.map(u32::from_le_bytes)
	}

	/// Every string of a `REG_MULTI_SZ`, without the empty ones that end the list; the one string of `REG_SZ` and `REG_EXPAND_SZ`.
	pub fn strings(&self) -> Vec<String> {
		if ![REG_SZ, REG_EXPAND_SZ, REG_MULTI_SZ].contains(&self.kind) {
			return Vec::new();
		}
		let decoded = utf16(&self.data);
		if self.kind == REG_MULTI_SZ {
			return decoded
				.split('\0')
				.filter(|part| !part.is_empty())
				.map(str::to_string)
				.collect();
		}
		vec![decoded.split('\0').next().unwrap_or_default().to_string()]
	}

	/// The value in the form a `.reg` file shows it, long binary data cut short.
	pub fn describe(&self) -> String {
		if self.kind == REG_SZ || self.kind == REG_EXPAND_SZ {
			return format!("\"{}\"", self.text());
		}
		if self.kind == REG_MULTI_SZ {
			let parts: Vec<String> = self
				.strings()
				.iter()
				.map(|part| format!("\"{part}\""))
				.collect();
			return format!("multi {}", parts.join("; "));
		}
		if let Some(number) = self.dword() {
			return format!("dword:{number:08x}");
		}
		let bytes: Vec<String> = self
			.data
			.iter()
			.take(24)
			.map(|byte| format!("{byte:02x}"))
			.collect();
		let more = if self.data.len() > 24 { "..." } else { "" };
		format!("hex({:x}):{}{more}", self.kind, bytes.join(","))
	}
}

/// A hive held in memory. [`open_key`](Self::open_key) takes a backslash path from the root.
#[derive(Debug, Clone)]
pub struct Hive {
	data: Vec<u8>,
	root_offset: u32,
}

impl Hive {
	/// A hive from its bytes.
	pub fn new(data: Vec<u8>) -> Result<Self, HiveError> {
		if data.len() < HIVE_BINS_START + 0x20 || &data[..4] != b"regf" {
			return Err(error("not a registry hive"));
		}
		let root_offset = u32_at(&data, 0x24)?;
		Ok(Self { data, root_offset })
	}

	fn cell(&self, offset: u32) -> Result<&[u8], HiveError> {
		let start = HIVE_BINS_START + offset as usize;
		let size = self
			.data
			.get(start..start + 4)
			.map(|bytes| i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
			.ok_or_else(|| error(format!("cell {offset:#x} is outside the hive")))?;
		let end = (start + size.unsigned_abs() as usize).min(self.data.len());
		let from = (start + 4).min(end);
		Ok(&self.data[from..end])
	}

	/// The root key.
	pub fn root(&self) -> Result<Key<'_>, HiveError> {
		Key::new(self, self.root_offset)
	}

	/// The key at a backslash path from the root (names compared without regard to case), or `None`.
	pub fn open_key(&self, path: &str) -> Result<Option<Key<'_>>, HiveError> {
		let mut key = self.root()?;
		for part in path.split('\\').filter(|piece| !piece.is_empty()) {
			match key.subkey(part)? {
				Some(next) => key = next,
				None => return Ok(None),
			}
		}
		Ok(Some(key))
	}
}

/// A key of a [`Hive`].
#[derive(Debug, Clone)]
pub struct Key<'a> {
	hive: &'a Hive,
	/// The key's own name.
	pub name: String,
	subkey_count: u32,
	subkey_list: u32,
	value_count: u32,
	value_list: u32,
}

impl<'a> Key<'a> {
	fn new(hive: &'a Hive, offset: u32) -> Result<Self, HiveError> {
		let cell = hive.cell(offset)?;
		if cell.get(..2) != Some(b"nk") {
			return Err(error(format!("cell {offset:#x} is not a key")));
		}
		let flags = u16_at(cell, 2)?;
		let name_length = u16_at(cell, 0x48)? as usize;
		let raw = cell.get(0x4C..).unwrap_or_default();
		let raw = &raw[..name_length.min(raw.len())];
		Ok(Self {
			hive,
			name: if flags & 0x20 != 0 {
				latin1(raw)
			} else {
				utf16(raw)
			},
			subkey_count: u32_at(cell, 0x14)?,
			subkey_list: u32_at(cell, 0x1C)?,
			value_count: u32_at(cell, 0x24)?,
			value_list: u32_at(cell, 0x28)?,
		})
	}

	fn subkey_offsets(&self, list_offset: u32) -> Result<Vec<u32>, HiveError> {
		let cell = self.hive.cell(list_offset)?;
		let count = u16_at(cell, 2)? as usize;
		match cell.get(..2) {
			Some(b"lf" | b"lh") => (0..count).map(|i| u32_at(cell, 4 + 8 * i)).collect(),
			Some(b"li") => (0..count).map(|i| u32_at(cell, 4 + 4 * i)).collect(),
			Some(b"ri") => {
				let mut offsets = Vec::new();
				for index in 0..count {
					offsets.extend(self.subkey_offsets(u32_at(cell, 4 + 4 * index)?)?);
				}
				Ok(offsets)
			}
			other => Err(error(format!("unknown subkey list {other:?}"))),
		}
	}

	/// The key's subkeys, in stored order.
	pub fn subkeys(&self) -> Result<Vec<Key<'a>>, HiveError> {
		if self.subkey_count == 0 || self.subkey_list == 0xFFFF_FFFF {
			return Ok(Vec::new());
		}
		self.subkey_offsets(self.subkey_list)?
			.into_iter()
			.map(|offset| Key::new(self.hive, offset))
			.collect()
	}

	/// The subkey with this name, compared without regard to case.
	pub fn subkey(&self, name: &str) -> Result<Option<Key<'a>>, HiveError> {
		let wanted = name.to_lowercase();
		Ok(self
			.subkeys()?
			.into_iter()
			.find(|key| key.name.to_lowercase() == wanted))
	}

	/// The key's values, in stored order.
	pub fn values(&self) -> Result<Vec<RegistryValue>, HiveError> {
		if self.value_count == 0 || self.value_list == 0xFFFF_FFFF {
			return Ok(Vec::new());
		}
		let cell = self.hive.cell(self.value_list)?;
		(0..self.value_count as usize)
			.map(|index| self.value_at(u32_at(cell, 4 * index)?))
			.collect()
	}

	fn value_at(&self, offset: u32) -> Result<RegistryValue, HiveError> {
		let cell = self.hive.cell(offset)?;
		if cell.get(..2) != Some(b"vk") {
			return Err(error(format!("cell {offset:#x} is not a value")));
		}
		let name_length = u16_at(cell, 2)? as usize;
		let length_field = u32_at(cell, 4)?;
		let data_offset = u32_at(cell, 8)?;
		let kind = u32_at(cell, 12)?;
		let flags = u16_at(cell, 16)?;
		let raw = cell.get(0x14..).unwrap_or_default();
		let raw = &raw[..name_length.min(raw.len())];
		let name = if flags & 1 != 0 {
			latin1(raw)
		} else {
			utf16(raw)
		};
		let length = (length_field & !INLINE_DATA) as usize;
		let data = if length_field & INLINE_DATA != 0 {
			data_offset.to_le_bytes()[..length.min(4)].to_vec()
		} else if length > BIG_DATA_BLOCK {
			self.big_data(data_offset, length)?
		} else {
			let block = self.hive.cell(data_offset)?;
			block[..length.min(block.len())].to_vec()
		};
		Ok(RegistryValue { name, kind, data })
	}

	/// A value too large for one cell: a `db` cell names a list of blocks that hold it in order.
	fn big_data(&self, offset: u32, length: usize) -> Result<Vec<u8>, HiveError> {
		let cell = self.hive.cell(offset)?;
		if cell.get(..2) != Some(b"db") {
			return Err(error(format!("cell {offset:#x} is not a big data cell")));
		}
		let count = u16_at(cell, 2)? as usize;
		let blocks = self.hive.cell(u32_at(cell, 4)?)?;
		let mut data = Vec::new();
		for index in 0..count {
			let block = self.hive.cell(u32_at(blocks, 4 * index)?)?;
			let take = BIG_DATA_BLOCK.min(length.saturating_sub(data.len()));
			data.extend_from_slice(&block[..take.min(block.len())]);
		}
		Ok(data)
	}

	/// Where a value's data sits in the hive's bytes, as (position, length), for a writer that changes it in place. `None` when there
	/// is no such value or its data is a big-data block list.
	pub fn value_data_location(&self, name: &str) -> Result<Option<(usize, usize)>, HiveError> {
		if self.value_count == 0 || self.value_list == 0xFFFF_FFFF {
			return Ok(None);
		}
		let wanted = name.to_lowercase();
		let list = self.hive.cell(self.value_list)?;
		for index in 0..self.value_count as usize {
			let offset = u32_at(list, 4 * index)?;
			let cell = self.hive.cell(offset)?;
			if cell.get(..2) != Some(b"vk") {
				return Err(error(format!("cell {offset:#x} is not a value")));
			}
			let name_length = u16_at(cell, 2)? as usize;
			let length_field = u32_at(cell, 4)?;
			let data_offset = u32_at(cell, 8)?;
			let flags = u16_at(cell, 16)?;
			let raw = cell.get(0x14..).unwrap_or_default();
			let raw = &raw[..name_length.min(raw.len())];
			let found = if flags & 1 != 0 {
				latin1(raw)
			} else {
				utf16(raw)
			};
			if found.to_lowercase() != wanted {
				continue;
			}
			let length = (length_field & !INLINE_DATA) as usize;
			if length_field & INLINE_DATA != 0 {
				return Ok(Some((HIVE_BINS_START + offset as usize + 4 + 8, length)));
			}
			if length > BIG_DATA_BLOCK {
				return Ok(None);
			}
			return Ok(Some((HIVE_BINS_START + data_offset as usize + 4, length)));
		}
		Ok(None)
	}

	/// This key and every key below it, each with its path from here (this key's own is empty), depth first in stored order.
	pub fn walk(&self) -> Result<Vec<(String, Key<'a>)>, HiveError> {
		let mut found = vec![(String::new(), self.clone())];
		for child in self.subkeys()? {
			for (path, key) in child.walk()? {
				let full = if path.is_empty() {
					child.name.clone()
				} else {
					format!("{}\\{path}", child.name)
				};
				found.push((full, key));
			}
		}
		Ok(found)
	}

	/// The value with this name, compared without regard to case.
	pub fn value(&self, name: &str) -> Result<Option<RegistryValue>, HiveError> {
		let wanted = name.to_lowercase();
		Ok(self
			.values()?
			.into_iter()
			.find(|value| value.name.to_lowercase() == wanted))
	}
}

#[cfg(test)]
mod tests {
	use remix_engine_testkit::regf::{
		Key as Node, binary, build_hive, dword, expand, key, multi, sz,
	};

	use super::*;

	fn tree() -> Vec<(&'static str, Node)> {
		vec![(
			"Microsoft",
			key(
				vec![("Default", sz("x"))],
				vec![
					(
						"Run",
						key(
							vec![
								("Pad", sz("C:\\ReactOS\\notepad.exe /p")),
								("Path", expand("%SystemRoot%\\system32")),
								("Count", dword(7)),
							],
							vec![],
						),
					),
					(
						"App Paths",
						key(
							vec![],
							vec![("calc.exe", key(vec![("", sz("C:\\calc.exe"))], vec![]))],
						),
					),
				],
			),
		)]
	}

	fn hive(tree: Vec<(&str, Node)>) -> Hive {
		Hive::new(build_hive(tree)).unwrap()
	}

	#[test]
	fn keys_are_found_by_a_path_that_ignores_case() {
		let hive = hive(tree());
		assert!(hive.open_key("microsoft\\RUN").unwrap().is_some());
		assert!(hive.open_key("Microsoft\\Nothing").unwrap().is_none());
		let names: Vec<String> = hive
			.open_key("Microsoft")
			.unwrap()
			.unwrap()
			.subkeys()
			.unwrap()
			.into_iter()
			.map(|key| key.name)
			.collect();
		assert_eq!(names, ["Run", "App Paths"]);
	}

	#[test]
	fn values_have_a_name_a_type_and_text() {
		let hive = hive(tree());
		let run = hive.open_key("Microsoft\\Run").unwrap().unwrap();
		assert_eq!(
			run.value("Pad").unwrap().unwrap().text(),
			"C:\\ReactOS\\notepad.exe /p"
		);
		assert_eq!(
			run.value("Path").unwrap().unwrap().text(),
			"%SystemRoot%\\system32"
		);
		let count = run.value("Count").unwrap().unwrap();
		assert_eq!(count.text(), "");
		assert_eq!(count.data, 7u32.to_le_bytes());
	}

	#[test]
	fn the_default_value_has_an_empty_name() {
		let hive = hive(tree());
		let calc = hive
			.open_key("Microsoft\\App Paths\\calc.exe")
			.unwrap()
			.unwrap();
		assert_eq!(calc.value("").unwrap().unwrap().text(), "C:\\calc.exe");
		assert!(calc.value("missing").unwrap().is_none());
	}

	#[test]
	fn bytes_that_are_not_a_hive_are_refused() {
		for data in [
			Vec::new(),
			[b"regf".as_slice(), &[0; 100]].concat(),
			b"not a hive".repeat(1000),
		] {
			assert!(Hive::new(data).is_err());
		}
	}

	#[test]
	fn a_hive_cut_short_is_an_error_and_not_a_panic() {
		let mut bytes = build_hive(tree());
		bytes.truncate(HIVE_BINS_START + 0x40);
		let hive = Hive::new(bytes).unwrap();
		assert!(hive.open_key("Microsoft\\Run").is_err());
	}

	#[test]
	fn every_value_type_reads_back_typed() {
		let hive = hive(vec![(
			"K",
			key(
				vec![
					("Number", dword(0x1234)),
					("Bytes", binary(&(0..10).collect::<Vec<u8>>())),
					("List", multi(&["one", "two"])),
					("Path", expand("%SystemRoot%\\x")),
					("Text", sz("hello")),
				],
				vec![],
			),
		)]);
		let k = hive.open_key("K").unwrap().unwrap();
		let values: std::collections::BTreeMap<String, RegistryValue> = k
			.values()
			.unwrap()
			.into_iter()
			.map(|value| (value.name.clone(), value))
			.collect();
		assert_eq!(values["Number"].dword(), Some(0x1234));
		assert_eq!(values["Number"].describe(), "dword:00001234");
		assert_eq!(values["Bytes"].data, (0..10).collect::<Vec<u8>>());
		assert!(values["Bytes"].describe().starts_with("hex(3):00,01"));
		assert_eq!(values["List"].strings(), ["one", "two"]);
		assert_eq!(values["List"].describe(), "multi \"one\"; \"two\"");
		assert_eq!(values["Path"].strings(), ["%SystemRoot%\\x"]);
		assert_eq!(values["Path"].describe(), "\"%SystemRoot%\\x\"");
		assert_eq!(values["Text"].dword(), None);
		assert!(values["Number"].strings().is_empty());
	}

	#[test]
	fn a_value_too_large_for_one_cell_is_read_from_its_blocks() {
		let payload: Vec<u8> = (0..40000).map(|index| (index % 251) as u8).collect();
		let hive = hive(vec![(
			"K",
			key(
				vec![("Big", binary(&payload)), ("After", sz("still here"))],
				vec![],
			),
		)]);
		let k = hive.open_key("K").unwrap().unwrap();
		assert_eq!(k.value("Big").unwrap().unwrap().data, payload);
		assert_eq!(k.value("After").unwrap().unwrap().text(), "still here");
	}

	#[test]
	fn walk_lists_every_key_below_with_its_path() {
		let hive = hive(tree());
		let paths: Vec<String> = hive
			.open_key("Microsoft")
			.unwrap()
			.unwrap()
			.walk()
			.unwrap()
			.into_iter()
			.map(|(path, _)| path)
			.collect();
		assert_eq!(paths, ["", "Run", "App Paths", "App Paths\\calc.exe"]);
	}

	#[test]
	fn a_value_is_located_in_the_hive_bytes() {
		let bytes = build_hive(vec![("K", key(vec![("N", dword(5))], vec![]))]);
		let hive = Hive::new(bytes.clone()).unwrap();
		let k = hive.open_key("K").unwrap().unwrap();
		let (at, length) = k.value_data_location("n").unwrap().unwrap();
		assert_eq!(length, 4);
		assert_eq!(&bytes[at..at + 4], &5u32.to_le_bytes());
		assert!(k.value_data_location("missing").unwrap().is_none());
	}
}
