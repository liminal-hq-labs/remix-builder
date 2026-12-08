// Write a minimal Windows shell link (.lnk): a local target path, optional arguments, working folder, description and icon.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `delta/lnk.py`. The link carries no ID list, only LinkInfo with the local base path, which the Wine-derived shell32 in ReactOS
//! reads. `icon` names an .ico (or any file with icons) and `icon_index` the index inside it, instead of the target's own icon. Nothing in
//! it depends on the clock, so the bytes are the same every time.

const HAS_LINK_INFO: u32 = 0x2;
const HAS_NAME: u32 = 0x4;
const HAS_WORKING_DIR: u32 = 0x10;
const HAS_ARGUMENTS: u32 = 0x20;
const HAS_ICON_LOCATION: u32 = 0x40;
/// 00021401-0000-0000-C000-000000000046.
const LINK_CLSID: [u8; 16] = [
	0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46,
];

/// The text is not ASCII, which this link (ANSI) cannot hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotAscii;

/// StringData is UTF-16 when the IsUnicode flag is set; this link is ANSI.
fn counted(text: &str) -> Result<Vec<u8>, NotAscii> {
	if !text.is_ascii() {
		return Err(NotAscii);
	}
	let mut out = u16::try_from(text.len())
		.map_err(|_| NotAscii)?
		.to_le_bytes()
		.to_vec();
	out.extend_from_slice(text.as_bytes());
	Ok(out)
}

fn u32s(out: &mut Vec<u8>, values: &[u32]) {
	for value in values {
		out.extend_from_slice(&value.to_le_bytes());
	}
}

/// What a link says: its target and the optional parts.
#[derive(Debug, Clone, Default)]
pub struct Link<'a> {
	/// The target path.
	pub target: &'a str,
	/// Its arguments.
	pub arguments: &'a str,
	/// Its working folder.
	pub working_dir: &'a str,
	/// Its description.
	pub description: &'a str,
	/// The show command (1 is normal).
	pub show_command: u32,
	/// The icon's file, or the target's own when empty.
	pub icon: &'a str,
	/// The index of the icon in its file.
	pub icon_index: i64,
}

/// The bytes of a shell link, or `NotAscii` for text that is not ASCII.
pub fn make_lnk(link: &Link<'_>) -> Result<Vec<u8>, NotAscii> {
	let mut flags = HAS_LINK_INFO | HAS_ICON_LOCATION;
	if !link.description.is_empty() {
		flags |= HAS_NAME;
	}
	if !link.working_dir.is_empty() {
		flags |= HAS_WORKING_DIR;
	}
	if !link.arguments.is_empty() {
		flags |= HAS_ARGUMENTS;
	}
	let mut header = 0x4Cu32.to_le_bytes().to_vec();
	header.extend_from_slice(&LINK_CLSID);
	u32s(&mut header, &[flags, 0x20, 0, 0, 0, 0, 0, 0]); // attributes (archive), three FILETIMEs
	header.extend_from_slice(&0u32.to_le_bytes()); // size
	header.extend_from_slice(&(link.icon_index as i32).to_le_bytes());
	header.extend_from_slice(&link.show_command.to_le_bytes());
	header.extend_from_slice(&[0u8; 12]); // hotkey, reserved
	if !link.target.is_ascii() {
		return Err(NotAscii);
	}
	let mut base_path = link.target.as_bytes().to_vec();
	base_path.push(0);
	let volume_label = [0u8];
	let mut volume_id = Vec::new();
	u32s(&mut volume_id, &[16 + volume_label.len() as u32, 3, 0, 16]); // DRIVE_FIXED, no serial
	volume_id.extend_from_slice(&volume_label);
	let info_header_length = 28u32;
	let volume_offset = info_header_length;
	let base_offset = volume_offset + volume_id.len() as u32;
	let suffix_offset = base_offset + base_path.len() as u32;
	let mut link_info = Vec::new();
	u32s(
		&mut link_info,
		&[
			suffix_offset + 1,
			info_header_length,
			1,
			volume_offset,
			base_offset,
			0,
			suffix_offset,
		],
	);
	link_info.extend_from_slice(&volume_id);
	link_info.extend_from_slice(&base_path);
	link_info.push(0);
	let length = link_info.len() as u32;
	link_info[..4].copy_from_slice(&length.to_le_bytes());
	let mut body = header;
	body.extend_from_slice(&link_info);
	if !link.description.is_empty() {
		body.extend_from_slice(&counted(link.description)?);
	}
	if !link.working_dir.is_empty() {
		body.extend_from_slice(&counted(link.working_dir)?);
	}
	if !link.arguments.is_empty() {
		body.extend_from_slice(&counted(link.arguments)?);
	}
	body.extend_from_slice(&counted(if link.icon.is_empty() {
		link.target
	} else {
		link.icon
	})?);
	body.extend_from_slice(&0u32.to_le_bytes()); // terminal block
	Ok(body)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::recipe::lnk_read::target;

	#[test]
	fn the_link_reads_back_to_its_target_and_has_the_header_size() {
		let data = make_lnk(&Link {
			target: "C:\\Quill\\QUILL32.EXE",
			arguments: "/x",
			working_dir: "C:\\Quill",
			description: "Quill",
			show_command: 1,
			icon: "",
			icon_index: 0,
		})
		.unwrap();
		assert_eq!(&data[..4], &[0x4C, 0, 0, 0]);
		assert_eq!(target(&data).as_deref(), Some("C:\\Quill\\QUILL32.EXE"));
		assert_eq!(
			make_lnk(&Link {
				target: "C:\\é",
				..Link::default()
			}),
			Err(NotAscii)
		);
	}
}
