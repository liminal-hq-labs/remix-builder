// A hand-written USTAR writer that reproduces Python's `tarfile` in `USTAR_FORMAT`, so a kit made here has the bytes of one made there.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The kit's tar. The `tar` crate writes a seven-digit checksum field and ends the archive with 1,024 zero bytes; Python's `tarfile` writes
//! six digits, a NUL and a space, and pads the archive to a whole 10,240-byte record. The kit's bytes are Python's, so the headers are
//! written here and the `tar` crate is used only to read.
//!
//! The device fields are left empty, as `tarfile` writes them for a file or a folder from Python 3.13 on (the 3.12 series wrote
//! `0000000` and a NUL in each; the Ubuntu 24.04 image's 3.12.3 does). The kit of this machine's Python, 3.14, has them empty, and the
//! tests that compare with the oracle blank them on both sides first.
//!
//! Every member is owned by uid and gid 0 with no names and a time of 0; a file is mode `0644` and a folder `0755`. A name that does not
//! fit the 100-byte field is split into the 155-byte prefix and the name at a `/`, as Python does, and a name that cannot be split is an
//! error.

use std::io::{self, Write};

const BLOCK: usize = 512;
const RECORD: usize = BLOCK * 20;
const NAME: usize = 100;
const PREFIX: usize = 155;

/// One member of the archive: a file with its bytes, or a folder.
#[derive(Debug, Clone, Copy)]
pub struct Member<'a> {
	/// The member's name, with `/` separators and no trailing `/` (a folder's is added).
	pub name: &'a str,
	/// The file's bytes, or `None` for a folder.
	pub body: Option<&'a [u8]>,
}

fn invalid(message: String) -> io::Error {
	io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// `value` as `digits` octal digits and a NUL, as `tarfile.itn` writes a USTAR number field.
fn octal(field: &mut [u8], value: u64) -> io::Result<()> {
	let digits = field.len() - 1;
	let text = format!("{value:0digits$o}");
	if text.len() > digits {
		return Err(invalid(format!(
			"{value} does not fit a {digits}-digit number field"
		)));
	}
	field[..digits].copy_from_slice(text.as_bytes());
	field[digits] = 0;
	Ok(())
}

/// Python's `TarFile._posix_split_name`: the prefix and the name, split at a `/`.
fn split_name(name: &[u8]) -> io::Result<(&[u8], &[u8])> {
	let mut cut = name.len().min(PREFIX + 1);
	while cut > 0 && name[cut - 1] != b'/' {
		cut -= 1;
	}
	let (prefix, rest) = name.split_at(cut);
	if cut == 0 || rest.len() > NAME {
		return Err(invalid(format!(
			"the name {} is too long for a USTAR tar",
			String::from_utf8_lossy(name)
		)));
	}
	Ok((&prefix[..cut - 1], rest))
}

/// The 512-byte header of one member.
pub fn header(member: &Member<'_>) -> io::Result<[u8; BLOCK]> {
	let folder = member.body.is_none();
	let mut name = member.name.as_bytes().to_vec();
	if folder && !name.ends_with(b"/") {
		name.push(b'/');
	}
	let mut block = [0u8; BLOCK];
	let (prefix, short): (&[u8], &[u8]) = if name.len() > NAME {
		split_name(&name)?
	} else {
		(&[], &name)
	};
	block[..short.len()].copy_from_slice(short);
	octal(&mut block[100..108], if folder { 0o755 } else { 0o644 })?;
	octal(&mut block[108..116], 0)?;
	octal(&mut block[116..124], 0)?;
	octal(
		&mut block[124..136],
		member.body.map_or(0, |body| body.len() as u64),
	)?;
	octal(&mut block[136..148], 0)?;
	block[148..156].fill(b' ');
	block[156] = if folder { b'5' } else { b'0' };
	block[257..265].copy_from_slice(b"ustar\x0000");
	block[345..345 + prefix.len()].copy_from_slice(prefix);
	let sum: u32 = block.iter().map(|byte| u32::from(*byte)).sum();
	block[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
	Ok(block)
}

/// Writes the members in order, then the two zero blocks that end an archive, padded to a whole record.
pub fn write(out: &mut impl Write, members: &[Member<'_>]) -> io::Result<()> {
	let mut written = 0usize;
	for member in members {
		out.write_all(&header(member)?)?;
		written += BLOCK;
		if let Some(body) = member.body {
			out.write_all(body)?;
			let padding = (BLOCK - body.len() % BLOCK) % BLOCK;
			out.write_all(&[0u8; BLOCK][..padding])?;
			written += body.len() + padding;
		}
	}
	let zeros = [0u8; BLOCK];
	out.write_all(&zeros)?;
	out.write_all(&zeros)?;
	written += 2 * BLOCK;
	let tail = (RECORD - written % RECORD) % RECORD;
	let mut left = tail;
	while left > 0 {
		let step = left.min(BLOCK);
		out.write_all(&zeros[..step])?;
		left -= step;
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn archive(members: &[Member<'_>]) -> Vec<u8> {
		let mut out = Vec::new();
		write(&mut out, members).unwrap();
		out
	}

	#[test]
	fn an_archive_is_a_whole_record_and_the_header_is_pythons() {
		let data = archive(&[
			Member {
				name: "notices",
				body: None,
			},
			Member {
				name: "notices/a.txt",
				body: Some(b"hello\n"),
			},
		]);
		assert_eq!(data.len(), 10240);
		assert_eq!(&data[..8], b"notices/");
		assert_eq!(&data[100..108], b"0000755\0");
		assert_eq!(&data[124..136], b"00000000000\0");
		assert_eq!(&data[156..157], b"5");
		assert_eq!(&data[257..265], b"ustar\x0000");
		assert_eq!(&data[329..345], &[0u8; 16]);
		let second = &data[512..1024];
		assert_eq!(&second[100..108], b"0000644\0");
		assert_eq!(&second[124..136], b"00000000006\0");
		assert_eq!(&data[1024..1030], b"hello\n");
		// The checksum is six digits, a NUL and a space, and counts itself as spaces.
		let head = &data[512..1024];
		assert_eq!(head[154], 0);
		assert_eq!(head[155], b' ');
		let mut copy = head.to_vec();
		copy[148..156].fill(b' ');
		let sum: u32 = copy.iter().map(|byte| u32::from(*byte)).sum();
		assert_eq!(&head[148..154], format!("{sum:06o}").as_bytes());
	}

	#[test]
	fn a_long_name_is_split_at_a_slash() {
		let name = format!("{}/{}", "d".repeat(120), "f".repeat(60));
		let block = header(&Member {
			name: &name,
			body: Some(b""),
		})
		.unwrap();
		assert_eq!(&block[..60], "f".repeat(60).as_bytes());
		assert_eq!(&block[345..465], "d".repeat(120).as_bytes());
		let too_long = "x".repeat(101);
		assert!(
			header(&Member {
				name: &too_long,
				body: Some(b"")
			})
			.is_err()
		);
	}

	#[test]
	fn the_tar_crate_reads_what_is_written() {
		let data = archive(&[Member {
			name: "SHA256SUMS",
			body: Some(b"x\n"),
		}]);
		let mut reader = tar::Archive::new(data.as_slice());
		let entry = reader.entries().unwrap().next().unwrap().unwrap();
		assert_eq!(entry.path().unwrap().to_str(), Some("SHA256SUMS"));
		assert_eq!(entry.header().size().unwrap(), 2);
	}
}
