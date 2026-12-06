// add wallpaper: keep the picture and the 24-bit BMP the build will use.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix add wallpaper IMAGE --name N [--component ID] [--default]` (RMX-72). The picture is
//! kept as given (`original`) and `remix-preview` converts it to the 24-bit BMP (`source`) the
//! build puts on the disc: 1024 × 768, placed as `wallpapers.fit` says (`Fill` unless set), with
//! the scheme's desktop colour behind a `Fit` or `Centre` picture so the bars match the preview.

use std::path::Path;

use remix_model::RemixFolder;
use remix_preview::{MOCK_SIZE, convert_wallpaper_on, scheme_colours};

use super::super::preview;
use super::super::{absolute, argv, edit_reply};
use crate::error::CliError;
use crate::output::Reply;

/// The picture as 24-bit BMP bytes, or `image.unreadable` with the reason.
fn to_bmp(path: &Path, recipe: &toml::Table) -> Result<Vec<u8>, CliError> {
	let bytes = std::fs::read(path).map_err(|error| {
		CliError::new("file.missing", format!("{}: {error}", path.display()))
			.arg("path", path.display().to_string())
	})?;
	let scheme = preview::scheme_of(recipe);
	let background = scheme_colours(&scheme).map_or([0, 0, 0], |colours| colours.desktop);
	convert_wallpaper_on(&bytes, MOCK_SIZE, preview::fit_of(recipe), background)
		.map_err(|error| preview::error(&path.display().to_string(), error))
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
	let bmp = to_bmp(&image, &preview::table_of(folder))?;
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

	fn recipe(text: &str) -> toml::Table {
		text.parse().unwrap()
	}

	fn bmp_size(bytes: &[u8]) -> (u32, u32, u16) {
		let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
		(
			word(18),
			word(22),
			u16::from_le_bytes([bytes[28], bytes[29]]),
		)
	}

	#[test]
	fn a_jpeg_and_a_png_become_a_1024_by_768_24_bit_bmp() {
		let dir = tempfile::tempdir().unwrap();
		let picture = image::RgbImage::from_pixel(40, 30, image::Rgb([200, 40, 40]));
		for name in ["a.png", "b.jpg", "c.bmp"] {
			let path = dir.path().join(name);
			picture.save(&path).unwrap();
			let bmp = to_bmp(&path, &recipe("")).unwrap();
			assert_eq!(bmp_size(&bmp), (1024, 768, 24), "{name}");
		}
	}

	#[test]
	fn fit_bars_take_the_schemes_desktop_colour() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("wide.png");
		image::RgbImage::from_pixel(200, 50, image::Rgb([255, 255, 255]))
			.save(&path)
			.unwrap();
		let recipe = recipe("[appearance]\nscheme = \"ember\"\n[wallpapers]\nfit = \"fit\"\n");
		let bmp = to_bmp(&path, &recipe).unwrap();
		let desktop = scheme_colours("ember").unwrap().desktop;
		// The first stored row is the bottom row: a bar.
		let offset = u32::from_le_bytes(bmp[10..14].try_into().unwrap()) as usize;
		assert_eq!(
			[bmp[offset + 2], bmp[offset + 1], bmp[offset]],
			desktop,
			"the bar is the desktop colour"
		);
	}

	#[test]
	fn what_is_not_a_picture_and_what_is_missing_are_refused() {
		let dir = tempfile::tempdir().unwrap();
		let text = dir.path().join("c.jpg");
		std::fs::write(
			&text,
			b"\xff\xd8\xff\xe0 not a picture at all, padding padding",
		)
		.unwrap();
		assert_eq!(
			to_bmp(&text, &recipe("")).unwrap_err().code,
			"image.unreadable"
		);
		assert_eq!(
			to_bmp(&dir.path().join("none.bmp"), &recipe(""))
				.unwrap_err()
				.code,
			"file.missing"
		);
	}
}
