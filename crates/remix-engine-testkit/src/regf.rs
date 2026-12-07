// A registry hive writer for tests: the keys and values of a small tree, laid out as regf cells.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `engine/tests/hive_fixture.py`: the same cells in the same order, so the bytes are the same.

const REG_SZ: u32 = 1;
const REG_EXPAND_SZ: u32 = 2;
const REG_BINARY: u32 = 3;
const REG_DWORD: u32 = 4;
const REG_MULTI_SZ: u32 = 7;
/// The size of one block of a big value.
pub const BIG_DATA_BLOCK: usize = 0x3FD8;

/// A value: its registry type and its bytes.
#[derive(Clone, Debug)]
pub struct Value {
	kind: u32,
	data: Vec<u8>,
}

fn utf16(text: &str) -> Vec<u8> {
	text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// A `REG_SZ` value.
pub fn sz(text: &str) -> Value {
	Value {
		kind: REG_SZ,
		data: utf16(&format!("{text}\0")),
	}
}

/// A `REG_EXPAND_SZ` value.
pub fn expand(text: &str) -> Value {
	Value {
		kind: REG_EXPAND_SZ,
		data: utf16(&format!("{text}\0")),
	}
}

/// A `REG_DWORD` value.
pub fn dword(number: u32) -> Value {
	Value {
		kind: REG_DWORD,
		data: number.to_le_bytes().to_vec(),
	}
}

/// A `REG_BINARY` value.
pub fn binary(data: &[u8]) -> Value {
	Value {
		kind: REG_BINARY,
		data: data.to_vec(),
	}
}

/// A `REG_MULTI_SZ` value.
pub fn multi(texts: &[&str]) -> Value {
	Value {
		kind: REG_MULTI_SZ,
		data: utf16(&format!("{}\0\0", texts.join("\0"))),
	}
}

/// A key: its values and its subkeys, both in the order they are written.
#[derive(Clone, Debug, Default)]
pub struct Key {
	values: Vec<(String, Value)>,
	children: Vec<(String, Key)>,
}

/// A key with these values (`name`, value) and subkeys (`name`, key).
pub fn key(values: Vec<(&str, Value)>, children: Vec<(&str, Key)>) -> Key {
	Key {
		values: values
			.into_iter()
			.map(|(name, value)| (name.to_string(), value))
			.collect(),
		children: children
			.into_iter()
			.map(|(name, key)| (name.to_string(), key))
			.collect(),
	}
}

struct Cells {
	data: Vec<u8>,
}

impl Cells {
	fn add(&mut self, body: &[u8]) -> u32 {
		let offset = self.data.len() as u32;
		let size = (4 + body.len() + 7) & !7;
		self.data.extend_from_slice(&(-(size as i32)).to_le_bytes());
		self.data.extend_from_slice(body);
		self.data.resize(self.data.len() + size - 4 - body.len(), 0);
		offset
	}
}

fn put32(buffer: &mut [u8], at: usize, value: u32) {
	buffer[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn add_key(cells: &mut Cells, name: &str, key: &Key, parent: u32) -> u32 {
	let mut value_offsets = Vec::new();
	for (value_name, value) in &key.values {
		let data = &value.data;
		let (length_field, data_offset) = if data.len() <= 4 {
			let mut padded = [0u8; 4];
			padded[..data.len()].copy_from_slice(data);
			(data.len() as u32 | 0x8000_0000, u32::from_le_bytes(padded))
		} else if data.len() > BIG_DATA_BLOCK {
			let blocks: Vec<u32> = data
				.chunks(BIG_DATA_BLOCK)
				.map(|chunk| cells.add(chunk))
				.collect();
			let list: Vec<u8> = blocks
				.iter()
				.flat_map(|block| block.to_le_bytes())
				.collect();
			let block_list = cells.add(&list);
			let mut header = b"db".to_vec();
			header.extend_from_slice(&(blocks.len() as u16).to_le_bytes());
			header.extend_from_slice(&block_list.to_le_bytes());
			(data.len() as u32, cells.add(&header))
		} else {
			(data.len() as u32, cells.add(data))
		};
		let mut body = b"vk".to_vec();
		body.extend_from_slice(&(value_name.len() as u16).to_le_bytes());
		body.extend_from_slice(&length_field.to_le_bytes());
		body.extend_from_slice(&data_offset.to_le_bytes());
		body.extend_from_slice(&value.kind.to_le_bytes());
		body.extend_from_slice(&1u16.to_le_bytes());
		body.extend_from_slice(&[0, 0]);
		body.extend_from_slice(value_name.as_bytes());
		value_offsets.push(cells.add(&body));
	}
	let value_list = if value_offsets.is_empty() {
		0xFFFF_FFFF
	} else {
		let list: Vec<u8> = value_offsets
			.iter()
			.flat_map(|offset| offset.to_le_bytes())
			.collect();
		cells.add(&list)
	};
	let child_offsets: Vec<u32> = key
		.children
		.iter()
		.map(|(child_name, child)| add_key(cells, child_name, child, 0))
		.collect();
	let mut subkey_list = 0xFFFF_FFFF;
	if !child_offsets.is_empty() {
		let mut body = b"lf".to_vec();
		body.extend_from_slice(&(child_offsets.len() as u16).to_le_bytes());
		for offset in &child_offsets {
			body.extend_from_slice(&offset.to_le_bytes());
			body.extend_from_slice(&0u32.to_le_bytes());
		}
		subkey_list = cells.add(&body);
	}
	let mut body = vec![0u8; 0x4C + name.len()];
	body[0..2].copy_from_slice(b"nk");
	body[2..4].copy_from_slice(&0x20u16.to_le_bytes());
	put32(&mut body, 0x10, parent);
	put32(&mut body, 0x14, child_offsets.len() as u32);
	put32(&mut body, 0x1C, subkey_list);
	put32(&mut body, 0x24, value_offsets.len() as u32);
	put32(&mut body, 0x28, value_list);
	body[0x48..0x4A].copy_from_slice(&(name.len() as u16).to_le_bytes());
	body[0x4C..].copy_from_slice(name.as_bytes());
	cells.add(&body)
}

/// A hive whose root holds the keys of `tree`, the names and keys in the order they are written.
pub fn build_hive(tree: Vec<(&str, Key)>) -> Vec<u8> {
	let mut cells = Cells {
		data: [b"hbin".as_slice(), &[0u8; 28]].concat(),
	};
	let root = key(Vec::new(), tree);
	let root = add_key(&mut cells, "ROOT", &root, 0xFFFF_FFFF);
	let length = cells.data.len() as u32;
	put32(&mut cells.data, 8, length);
	let mut base = vec![0u8; 0x1000];
	base[0..4].copy_from_slice(b"regf");
	put32(&mut base, 0x24, root);
	put32(&mut base, 0x28, length);
	base.extend_from_slice(&cells.data);
	base
}

/// A hive with every kind of value, a nested key and a value of three big-data blocks: the one the golden below and the parity
/// test (`tests/parity.rs`, which builds it with `hive_fixture.py` too) use.
pub fn sample() -> Vec<u8> {
	let big: Vec<u8> = (0..(BIG_DATA_BLOCK * 2 + 100))
		.map(|n| (n % 251) as u8)
		.collect();
	build_hive(vec![
		(
			"Software",
			key(
				vec![
					("Name", sz("Afterglow")),
					("Path", expand("%SystemRoot%\\system32")),
					("Flags", dword(0xDEAD_BEEF)),
					("Short", binary(&[1, 2])),
					("Blob", binary(&big)),
					("List", multi(&["one", "two"])),
				],
				vec![("Inner", key(vec![("Deep", sz("é"))], vec![]))],
			),
		),
		("Empty", key(vec![], vec![])),
	])
}

#[cfg(test)]
mod tests {
	use super::*;
	use sha2::{Digest, Sha256};

	/// The SHA-256 of what `hive_fixture.build_hive` makes from the same tree (made once with Python; the live comparison in
	/// `tests/parity.rs` repeats it whenever the oracle is on).
	const GOLDEN: &str = include_str!("../tests/golden/hive-sample.sha256");

	#[test]
	fn the_sample_hive_equals_the_python_writers() {
		assert_eq!(hex::encode(Sha256::digest(sample())), GOLDEN.trim());
	}

	#[test]
	fn a_hive_has_the_regf_signature_and_the_length_of_its_bins() {
		let hive = sample();
		assert_eq!(&hive[0..4], b"regf");
		assert_eq!(
			u32::from_le_bytes(hive[0x28..0x2C].try_into().unwrap()) as usize,
			hive.len() - 0x1000
		);
	}
}
