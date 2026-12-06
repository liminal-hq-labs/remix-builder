// add wallpaper: keep the picture and the 24-bit BMP the build will use.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix add wallpaper IMAGE --name N [--component ID] [--default]` (RMX-72). The picture is
//! kept as given (`original`) and a 24-bit BMP (`source`) is written beside it. Until
//! `remix-preview` converts other formats, only a 24-bit BMP is accepted, kept as both.

use std::path::Path;

use remix_model::RemixFolder;

use super::super::{absolute, argv, edit_reply};
use crate::error::CliError;
use crate::output::Reply;

/// The picture as 24-bit BMP bytes, or `image.unreadable` with the reason.
fn to_bmp(path: &Path) -> Result<Vec<u8>, CliError> {
	let unreadable = |reason: &str| {
		CliError::new(
			"image.unreadable",
			format!(
				"{} could not be read as a picture: {reason}",
				path.display()
			),
		)
		.arg("path", path.display().to_string())
	};
	let bytes = std::fs::read(path).map_err(|error| {
		CliError::new("file.missing", format!("{}: {error}", path.display()))
			.arg("path", path.display().to_string())
	})?;
	if bytes.len() < 54 || &bytes[..2] != b"BM" {
		return Err(unreadable(
			"only 24-bit BMP files are accepted until picture conversion lands",
		));
	}
	let bits = u16::from_le_bytes([bytes[28], bytes[29]]);
	let compression = u32::from_le_bytes([bytes[30], bytes[31], bytes[32], bytes[33]]);
	if bits != 24 || compression != 0 {
		return Err(unreadable("the BMP must be 24-bit and uncompressed"));
	}
	Ok(bytes)
}

/// Runs the command.
pub fn run(
	folder: &mut RemixFolder,
	image: &Path,
	name: &str,
	component: Option<&str>,
	default: bool,
) -> Result<Reply, CliError> {
	let image = absolute(image);
	let bmp = to_bmp(&image)?;
	let mut words = argv(&["add", "wallpaper"]);
	words.push(image.to_string_lossy().to_string());
	words.push("--name".to_string());
	words.push(name.to_string());
	if let Some(component) = component {
		words.push("--component".to_string());
		words.push(component.to_string());
	}
	if default {
		words.push("--default".to_string());
	}
	let change = folder.transaction(words.clone(), |tx| {
		tx.add_wallpaper(&image, &bmp, name, component, default)
	})?;
	Ok(edit_reply(&words, &change))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn bmp(bits: u16) -> Vec<u8> {
		let mut bytes = vec![0u8; 60];
		bytes[0] = b'B';
		bytes[1] = b'M';
		bytes[28..30].copy_from_slice(&bits.to_le_bytes());
		bytes
	}

	#[test]
	fn only_a_24_bit_bmp_is_accepted() {
		let dir = tempfile::tempdir().unwrap();
		let good = dir.path().join("a.bmp");
		std::fs::write(&good, bmp(24)).unwrap();
		assert!(to_bmp(&good).is_ok());
		let deep = dir.path().join("b.bmp");
		std::fs::write(&deep, bmp(32)).unwrap();
		assert_eq!(to_bmp(&deep).unwrap_err().code, "image.unreadable");
		let jpg = dir.path().join("c.jpg");
		std::fs::write(
			&jpg,
			b"\xff\xd8\xff\xe0 not a bmp at all, padding padding padding padding",
		)
		.unwrap();
		assert_eq!(to_bmp(&jpg).unwrap_err().code, "image.unreadable");
		assert_eq!(
			to_bmp(&dir.path().join("none.bmp")).unwrap_err().code,
			"file.missing"
		);
	}
}
