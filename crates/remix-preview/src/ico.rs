// Reading `.ico` files: the 32 and 16 px frames, at the best colour depth.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

use image::imageops::{self, FilterType};
use image::{ImageFormat, RgbaImage};

use crate::{ICON_SIZES, IconFrame, PreviewError};

/// One entry of the icon directory.
struct Entry {
	side: u32,
	bits: u16,
	data: Vec<u8>,
}

fn le16(bytes: &[u8], at: usize) -> Option<u16> {
	Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn le32(bytes: &[u8], at: usize) -> Option<u32> {
	Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn unreadable(why: &str) -> PreviewError {
	PreviewError::Unreadable(format!("icon: {why}"))
}

/// The directory of `ico`, each entry with its own bytes. Any entry that points outside the file makes the
/// whole file unreadable, so a truncated download is never half-used.
fn entries(ico: &[u8]) -> Result<Vec<Entry>, PreviewError> {
	if le16(ico, 0) != Some(0) || le16(ico, 2) != Some(1) {
		return Err(unreadable("not an icon file"));
	}
	let count = usize::from(le16(ico, 4).ok_or_else(|| unreadable("truncated header"))?);
	if count == 0 {
		return Err(unreadable("no images"));
	}
	let mut out = Vec::with_capacity(count);
	for i in 0..count {
		let at = 6 + i * 16;
		let dir = ico
			.get(at..at + 16)
			.ok_or_else(|| unreadable("truncated directory"))?;
		let side = |b: u8| if b == 0 { 256 } else { u32::from(b) };
		let (w, h) = (side(dir[0]), side(dir[1]));
		let len = le32(dir, 8).ok_or_else(|| unreadable("truncated directory"))? as usize;
		let offset = le32(dir, 12).ok_or_else(|| unreadable("truncated directory"))? as usize;
		let end = offset
			.checked_add(len)
			.ok_or_else(|| unreadable("bad offset"))?;
		let data = ico
			.get(offset..end)
			.ok_or_else(|| unreadable("truncated image"))?;
		out.push(Entry {
			side: w.max(h),
			bits: le16(dir, 6).unwrap_or(0),
			data: data.to_vec(),
		});
	}
	Ok(out)
}

/// Decodes one entry: a PNG frame directly, a BMP frame by wrapping it in a one-image icon file for the decoder.
fn decode(entry: &Entry) -> Result<RgbaImage, PreviewError> {
	if entry.data.starts_with(b"\x89PNG") {
		return image::load_from_memory_with_format(&entry.data, ImageFormat::Png)
			.map(|decoded| decoded.into_rgba8())
			.map_err(|e| PreviewError::Unreadable(format!("icon: {e}")));
	}
	let mut one = Vec::with_capacity(22 + entry.data.len());
	one.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
	one.push(if entry.side >= 256 {
		0
	} else {
		entry.side as u8
	});
	one.push(if entry.side >= 256 {
		0
	} else {
		entry.side as u8
	});
	one.extend_from_slice(&[0, 0, 1, 0]);
	one.extend_from_slice(&entry.bits.to_le_bytes());
	one.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
	one.extend_from_slice(&22u32.to_le_bytes());
	one.extend_from_slice(&entry.data);
	let decoded = image::load_from_memory_with_format(&one, ImageFormat::Ico)
		.map_err(|e| PreviewError::Unreadable(format!("icon: {e}")))?;
	Ok(decoded.into_rgba8())
}

/// The 32 and 16 px frames of an `.ico`, 32 first. Where a size has several frames the deepest colour wins
/// (PNG-compressed and BMP frames both count); a size with none is scaled down from the next larger frame.
pub fn ico_frames(ico: &[u8]) -> Result<Vec<IconFrame>, PreviewError> {
	let entries = entries(ico)?;
	let mut frames = Vec::new();
	for size in ICON_SIZES {
		let exact = entries
			.iter()
			.filter(|e| e.side == size)
			.max_by_key(|e| e.bits);
		let rgba = match exact {
			Some(entry) => decode(entry)?,
			None => {
				let next = entries
					.iter()
					.filter(|e| e.side > size)
					.min_by_key(|e| (e.side, std::cmp::Reverse(e.bits)))
					.ok_or_else(|| unreadable("no frame this size or larger"))?;
				imageops::resize(&decode(next)?, size, size, FilterType::Triangle)
			}
		};
		let rgba = if rgba.dimensions() == (size, size) {
			rgba
		} else {
			imageops::resize(&rgba, size, size, FilterType::Triangle)
		};
		frames.push(IconFrame { size, rgba });
	}
	Ok(frames)
}
