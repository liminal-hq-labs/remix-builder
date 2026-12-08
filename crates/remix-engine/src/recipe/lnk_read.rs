// Read the target of a Windows shortcut (`.lnk`): the LinkInfo block's local base path when there is one, else the relative path in the
// string data. Minimal on purpose: the installed disk check only needs to know whether a link still points at a file that exists.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `trim/lnk_read.py`.

const HEADER_SIZE: usize = 0x4C;
const HAS_ID_LIST: u32 = 1;
const HAS_LINK_INFO: u32 = 1 << 1;
const HAS_NAME: u32 = 1 << 2;
const HAS_RELATIVE_PATH: u32 = 1 << 3;
const IS_UNICODE: u32 = 1 << 7;

fn le32(data: &[u8], at: usize) -> Option<u32> {
	data.get(at..at + 4)
		.map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn le16(data: &[u8], at: usize) -> Option<usize> {
	data.get(at..at + 2)
		.map(|bytes| usize::from(u16::from_le_bytes([bytes[0], bytes[1]])))
}

fn latin1(bytes: &[u8]) -> String {
	bytes.iter().map(|&byte| char::from(byte)).collect()
}

/// The NUL-ended text at `offset` as Latin-1 (to the end of the data when there is no NUL, and empty past it).
fn cstring(data: &[u8], offset: usize) -> String {
	let tail = data.get(offset..).unwrap_or(&[]);
	let end = tail
		.iter()
		.position(|byte| *byte == 0)
		.unwrap_or(tail.len());
	latin1(&tail[..end])
}

/// The path a link points at (`C:\ReactOS\system32\sol.exe`), or `None` when the link holds no path (a shell item only) or is not a link.
pub fn target(data: &[u8]) -> Option<String> {
	if data.len() < HEADER_SIZE || le32(data, 0)? as usize != HEADER_SIZE {
		return None;
	}
	let flags = le32(data, 0x14)?;
	let mut position = HEADER_SIZE;
	if flags & HAS_ID_LIST != 0 {
		position += 2 + le16(data, position)?;
	}
	if flags & HAS_LINK_INFO != 0 {
		let size = le32(data, position)? as usize;
		let info_flags = le32(data, position + 8)?;
		let base_offset = le32(data, position + 16)? as usize;
		let suffix_offset = le32(data, position + 24)? as usize;
		if info_flags & 1 != 0 && base_offset != 0 && base_offset < size {
			let base = cstring(data, position + base_offset);
			let suffix = if suffix_offset != 0 && suffix_offset < size {
				cstring(data, position + suffix_offset)
			} else {
				String::new()
			};
			return Some(base + &suffix);
		}
		position += size;
	}
	let wide = flags & IS_UNICODE != 0;
	let mut strings: Vec<String> = Vec::new();
	for bit in [HAS_NAME, HAS_RELATIVE_PATH] {
		if flags & bit != 0 {
			let count = le16(data, position)?;
			position += 2;
			let width = if wide { 2 } else { 1 };
			let end = (position + count * width).min(data.len());
			let raw = data.get(position..end).unwrap_or(&[]);
			position += count * width;
			strings.push(if wide {
				let units: Vec<u16> = raw
					.as_chunks::<2>()
					.0
					.iter()
					.map(|pair| u16::from_le_bytes(*pair))
					.collect();
				String::from_utf16_lossy(&units)
			} else {
				latin1(raw)
			});
		} else {
			strings.push(String::new());
		}
	}
	let relative = strings.pop().unwrap_or_default();
	(!relative.is_empty()).then_some(relative)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_committed_solitaire_link_points_at_sol_exe() {
		let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../../engine/tests/fixtures/trim/solitaire.lnk");
		let data = std::fs::read(path).unwrap();
		assert_eq!(
			target(&data).as_deref(),
			Some("C:\\ReactOS\\system32\\sol.exe")
		);
	}

	#[test]
	fn text_that_is_not_a_link_has_no_target() {
		assert_eq!(target(b"cmd link"), None);
		assert_eq!(target(&[0u8; 100]), None);
		let mut short = vec![0u8; 0x4C];
		short[0] = 0x4C;
		assert_eq!(target(&short), None);
	}
}
