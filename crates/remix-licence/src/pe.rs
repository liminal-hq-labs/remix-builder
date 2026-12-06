// A small reader of a PE file's version resource, for WARN-MICROSOFT.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Reads the `CompanyName` of a PE file's version resource from its bytes. Nothing is executed or
//! loaded; every read is bounds-checked and a file that is not a well-formed PE gives `None`.

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
	let bytes = data.get(at..at.checked_add(2)?)?;
	Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
	let bytes = data.get(at..at.checked_add(4)?)?;
	Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

struct Section {
	virtual_size: u32,
	virtual_address: u32,
	raw_size: u32,
	raw_pointer: u32,
}

fn rva_to_offset(sections: &[Section], rva: u32) -> Option<usize> {
	for section in sections {
		let span = section.virtual_size.max(section.raw_size);
		if rva >= section.virtual_address && rva - section.virtual_address < span {
			return Some(section.raw_pointer as usize + (rva - section.virtual_address) as usize);
		}
	}
	None
}

/// The first entry of a resource directory, or the entry with this id when one is wanted.
fn directory_entry(data: &[u8], dir: usize, want_id: Option<u32>) -> Option<(u32, u32)> {
	let named = u16_at(data, dir + 12)? as usize;
	let ids = u16_at(data, dir + 14)? as usize;
	for index in 0..named + ids {
		let at = dir + 16 + index * 8;
		let name = u32_at(data, at)?;
		let offset = u32_at(data, at + 4)?;
		match want_id {
			Some(id) if index >= named && name == id => return Some((name, offset)),
			Some(_) => {}
			None => return Some((name, offset)),
		}
	}
	None
}

fn version_blob(data: &[u8]) -> Option<&[u8]> {
	if data.get(0..2)? != b"MZ" {
		return None;
	}
	let pe = u32_at(data, 0x3c)? as usize;
	if data.get(pe..pe + 4)? != b"PE\0\0" {
		return None;
	}
	let section_count = u16_at(data, pe + 6)? as usize;
	let optional_size = u16_at(data, pe + 20)? as usize;
	let optional = pe + 24;
	let (directories, count_at) = match u16_at(data, optional)? {
		0x10b => (optional + 96, optional + 92),
		0x20b => (optional + 112, optional + 108),
		_ => return None,
	};
	if u32_at(data, count_at)? < 3 {
		return None;
	}
	let resource_rva = u32_at(data, directories + 16)?;
	if resource_rva == 0 {
		return None;
	}
	let table = optional + optional_size;
	let mut sections = Vec::new();
	for index in 0..section_count.min(96) {
		let at = table + index * 40;
		sections.push(Section {
			virtual_size: u32_at(data, at + 8)?,
			virtual_address: u32_at(data, at + 12)?,
			raw_size: u32_at(data, at + 16)?,
			raw_pointer: u32_at(data, at + 20)?,
		});
	}
	let root = rva_to_offset(&sections, resource_rva)?;
	// Type RT_VERSION (16), then the first name, then the first language.
	let (_, type_offset) = directory_entry(data, root, Some(16))?;
	if type_offset & 0x8000_0000 == 0 {
		return None;
	}
	let names = root + (type_offset & 0x7fff_ffff) as usize;
	let (_, name_offset) = directory_entry(data, names, None)?;
	if name_offset & 0x8000_0000 == 0 {
		return None;
	}
	let languages = root + (name_offset & 0x7fff_ffff) as usize;
	let (_, entry_offset) = directory_entry(data, languages, None)?;
	if entry_offset & 0x8000_0000 != 0 {
		return None;
	}
	let entry = root + entry_offset as usize;
	let rva = u32_at(data, entry)?;
	let size = u32_at(data, entry + 4)? as usize;
	let start = rva_to_offset(&sections, rva)?;
	data.get(start..start.checked_add(size)?)
}

fn utf16_bytes(text: &str) -> Vec<u8> {
	text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// The version resource's `CompanyName`, when the bytes are a PE file that has one.
pub fn company_name(data: &[u8]) -> Option<String> {
	let blob = version_blob(data)?;
	let key = utf16_bytes("CompanyName");
	let at = blob
		.windows(key.len())
		.position(|window| window == key.as_slice())?;
	// The key ends with a NUL, and the value starts on the next 4-byte boundary of the block.
	let mut value = at + key.len() + 2;
	value = value.div_ceil(4) * 4;
	let mut units = Vec::new();
	while let Some(unit) = u16_at(blob, value + units.len() * 2) {
		if unit == 0 {
			break;
		}
		units.push(unit);
	}
	Some(String::from_utf16_lossy(&units))
}

/// Whether the bytes are a PE file whose `CompanyName` names Microsoft.
pub fn is_microsoft(data: &[u8]) -> bool {
	company_name(data).is_some_and(|name| name.to_ascii_lowercase().contains("microsoft"))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn not_a_pe_gives_none() {
		assert_eq!(company_name(b""), None);
		assert_eq!(company_name(b"MZ"), None);
		assert_eq!(company_name(&[0u8; 512]), None);
		assert!(!is_microsoft(b"just text"));
	}
}
