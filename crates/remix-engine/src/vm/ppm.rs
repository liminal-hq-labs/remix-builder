// Turns the PPM that QEMU's `screendump` writes into a PNG.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A binary (P6) PPM with 8-bit samples in, a PNG (colour type 2, one `IDAT`, filter 0 on every row) out. The writer is
//! this file's own, over `flate2` and `crc32fast`; the pixels and the header equal what the Python converter writes.

use std::io::{self, Write as _};
use std::path::Path;

use flate2::Compression;
use flate2::write::ZlibEncoder;

/// A decoded picture: width, height and `width * height * 3` RGB bytes.
pub type Picture<'a> = (u32, u32, &'a [u8]);

const NOT_PPM: &str = "not an 8-bit binary PPM";

/// The width, height and RGB bytes of a binary (P6) PPM with 8-bit samples.
pub fn read_ppm(data: &[u8]) -> Result<Picture<'_>, String> {
	let mut fields: Vec<&[u8]> = Vec::new();
	let mut position = 0;
	while fields.len() < 4 {
		while data.get(position).is_some_and(u8::is_ascii_whitespace) {
			position += 1;
		}
		match data.get(position) {
			None => return Err(NOT_PPM.into()),
			Some(b'#') => {
				let end = data[position..]
					.iter()
					.position(|byte| *byte == b'\n')
					.ok_or_else(|| NOT_PPM.to_string())?;
				position += end + 1;
				continue;
			}
			Some(_) => {}
		}
		let start = position;
		while data
			.get(position)
			.is_some_and(|byte| !byte.is_ascii_whitespace())
		{
			position += 1;
		}
		fields.push(&data[start..position]);
	}
	// The single whitespace byte after the maximum value.
	position += 1;
	let number = |field: &[u8]| -> Result<u32, String> {
		std::str::from_utf8(field)
			.ok()
			.and_then(|text| text.parse().ok())
			.ok_or_else(|| NOT_PPM.to_string())
	};
	if fields[0] != b"P6" || number(fields[3])? != 255 {
		return Err(NOT_PPM.into());
	}
	let (width, height) = (number(fields[1])?, number(fields[2])?);
	let size = u64::from(width) * u64::from(height) * 3;
	let rest = data.get(position..).unwrap_or(&[]);
	match usize::try_from(size) {
		Ok(size) if rest.len() >= size => Ok((width, height, &rest[..size])),
		_ => Err("the PPM is truncated".into()),
	}
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
	let mut checksum = crc32fast::Hasher::new();
	checksum.update(kind);
	checksum.update(payload);
	out.extend_from_slice(
		&u32::try_from(payload.len())
			.unwrap_or(u32::MAX)
			.to_be_bytes(),
	);
	out.extend_from_slice(kind);
	out.extend_from_slice(payload);
	out.extend_from_slice(&checksum.finalize().to_be_bytes());
}

/// The bytes of the PNG of a picture.
pub fn png_bytes(width: u32, height: u32, pixels: &[u8]) -> io::Result<Vec<u8>> {
	let row = width as usize * 3;
	let mut raw = Vec::with_capacity((row + 1) * height as usize);
	for line in pixels.chunks(row.max(1)).take(height as usize) {
		raw.push(0);
		raw.extend_from_slice(line);
	}
	let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(6));
	encoder.write_all(&raw)?;
	let compressed = encoder.finish()?;
	let mut header = Vec::with_capacity(13);
	header.extend_from_slice(&width.to_be_bytes());
	header.extend_from_slice(&height.to_be_bytes());
	header.extend_from_slice(&[8, 2, 0, 0, 0]);
	let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
	chunk(&mut png, b"IHDR", &header);
	chunk(&mut png, b"IDAT", &compressed);
	chunk(&mut png, b"IEND", &[]);
	Ok(png)
}

/// Reads the PPM at `source` and writes its PNG to `destination`. A file that is not a PPM is an `InvalidData` error.
pub fn ppm_to_png(source: &Path, destination: &Path) -> io::Result<()> {
	let data = std::fs::read(source)?;
	let (width, height, pixels) =
		read_ppm(&data).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
	std::fs::write(destination, png_bytes(width, height, pixels)?)
}

#[cfg(test)]
mod tests {
	use std::io::Read as _;

	use super::*;

	/// The header and the inflated pixel data of a PNG, after checking every chunk's checksum.
	fn decode_png(data: &[u8]) -> ((u32, u32, [u8; 5]), Vec<u8>) {
		assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"));
		let (mut position, mut header, mut pixels) = (8, None, Vec::new());
		while position < data.len() {
			let length =
				u32::from_be_bytes(data[position..position + 4].try_into().unwrap()) as usize;
			let kind = &data[position + 4..position + 8];
			let payload = &data[position + 8..position + 8 + length];
			let stored = u32::from_be_bytes(
				data[position + 8 + length..position + 12 + length]
					.try_into()
					.unwrap(),
			);
			let mut checksum = crc32fast::Hasher::new();
			checksum.update(kind);
			checksum.update(payload);
			assert_eq!(checksum.finalize(), stored);
			match kind {
				b"IHDR" => {
					header = Some((
						u32::from_be_bytes(payload[..4].try_into().unwrap()),
						u32::from_be_bytes(payload[4..8].try_into().unwrap()),
						payload[8..13].try_into().unwrap(),
					));
				}
				b"IDAT" => pixels.extend_from_slice(payload),
				_ => {}
			}
			position += 12 + length;
		}
		let mut raw = Vec::new();
		flate2::read::ZlibDecoder::new(&pixels[..])
			.read_to_end(&mut raw)
			.unwrap();
		(header.unwrap(), raw)
	}

	#[test]
	fn a_small_picture_round_trips() {
		let pixels = [255, 0, 0, 0, 255, 0, 0, 0, 255, 9, 8, 7];
		let dir = tempfile::tempdir().unwrap();
		let (source, target) = (dir.path().join("s.ppm"), dir.path().join("s.png"));
		let mut ppm = b"P6\n# a comment\n2 2\n255\n".to_vec();
		ppm.extend_from_slice(&pixels);
		std::fs::write(&source, ppm).unwrap();
		ppm_to_png(&source, &target).unwrap();
		let (header, raw) = decode_png(&std::fs::read(&target).unwrap());
		assert_eq!(header, (2, 2, [8, 2, 0, 0, 0]));
		let mut wanted = vec![0];
		wanted.extend_from_slice(&pixels[..6]);
		wanted.push(0);
		wanted.extend_from_slice(&pixels[6..]);
		assert_eq!(raw, wanted);
	}

	#[test]
	fn bad_input_is_refused() {
		assert!(read_ppm(b"P5\n1 1\n255\n\x00").is_err());
		assert_eq!(
			read_ppm(b"P6\n2 2\n255\n\x00\x00").unwrap_err(),
			"the PPM is truncated"
		);
		assert!(read_ppm(b"P6\n2 2").is_err());
		assert!(read_ppm(b"P6\n2 2\n65535\n").is_err());
	}

	#[test]
	fn the_conversion_matches_the_golden_picture() {
		// The golden PNG was written by the Python converter from a 4 by 2 gradient; the pixels and the header must stay as they
		// are, whatever zlib's compressor makes of them.
		let mut ppm = b"P6\n4 2\n255\n".to_vec();
		ppm.extend(0..24u8);
		let (width, height, pixels) = read_ppm(&ppm).unwrap();
		let ours = png_bytes(width, height, pixels).unwrap();
		let golden = std::fs::read(
			std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
				.join("../../engine/tests/golden/gradient-4x2.png"),
		)
		.unwrap();
		assert_eq!(decode_png(&ours), decode_png(&golden));
	}
}
