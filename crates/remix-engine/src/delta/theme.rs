// `remix.theme`: the file `unattend.inf`'s `CustomDefaultThemeFile` names when the remix sets a wallpaper or a fit.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `delta/theme.py`. It is the scheme's own `.theme` file with the remix's name and its desktop values (the wallpaper,
//! `TileWallpaper`, `WallpaperStyle`) changed, so the visual style, colour style and size are the palette's exactly. The same CRLF text
//! the base's `.theme` files use.

use super::edits::set_line;
use crate::core::errors::EngineError;
use crate::disc::inf::{InfFile, Line, lstrip};
use crate::kit::notices::ascii_text;

/// The theme's file name.
pub const NAME: &str = "remix.theme";
const WALLPAPER_FOLDER: &str = "%SystemRoot%\\Web\\Wallpaper\\";
const DESKTOP: &str = "Control Panel\\Desktop";

/// `fit` to (`WallpaperStyle`, `TileWallpaper`), as Windows writes them.
pub fn style(fit: &str) -> Option<(u32, u32)> {
	match fit {
		"fill" => Some((10, 0)),
		"fit" => Some((6, 0)),
		"stretch" => Some((2, 0)),
		"centre" => Some((0, 0)),
		"tile" => Some((0, 1)),
		_ => None,
	}
}

/// `remix.theme` from the scheme's `.theme` bytes. `wallpaper_file` is the wallpaper's file name (`Lake.bmp`), `None` to keep the scheme's
/// own; `fit` is a key of [`style`], `None` to keep the scheme's own.
pub fn render(
	scheme_theme: &[u8],
	title: &str,
	wallpaper_file: Option<&str>,
	fit: Option<&str>,
) -> Result<Vec<u8>, EngineError> {
	let mut inf = InfFile::new(scheme_theme).map_err(|error| {
		EngineError::new(
			"guard.mismatch",
			format!("the scheme's theme file cannot be read: {error}"),
		)
	})?;
	while inf
		.lines
		.first()
		.is_some_and(|line| lstrip(&line.text).starts_with(';'))
	{
		inf.lines.remove(0); // the scheme's "generated, do not edit" note is not this file's
	}
	let shown = ascii_text(title);
	let eol = inf.eol.clone();
	inf.lines.insert(
		0,
		Line {
			text: format!(
				"; The Afterglow palette with the wallpaper settings of {shown}. Made by Remix Builder."
			),
			eol,
		},
	);
	set_line(
		&mut inf,
		"Theme",
		"DisplayName",
		&format!("DisplayName={shown}"),
		NAME,
		true,
	)?;
	if let Some(file) = wallpaper_file {
		set_line(
			&mut inf,
			DESKTOP,
			"Wallpaper",
			&format!("Wallpaper={WALLPAPER_FOLDER}{file}"),
			NAME,
			true,
		)?;
	}
	if let Some(fit) = fit {
		let (style, tile) = style(fit).unwrap_or((10, 0));
		set_line(
			&mut inf,
			DESKTOP,
			"TileWallpaper",
			&format!("TileWallpaper={tile}"),
			NAME,
			true,
		)?;
		set_line(
			&mut inf,
			DESKTOP,
			"WallpaperStyle",
			&format!("WallpaperStyle={style}"),
			NAME,
			true,
		)?;
	}
	let data = inf.to_bytes();
	// Normalize every line end to CRLF: `\r\n` to `\n`, then `\n` to `\r\n`.
	let mut out = Vec::with_capacity(data.len() + 64);
	let mut at = 0;
	while at < data.len() {
		match data[at] {
			b'\r' if data.get(at + 1) == Some(&b'\n') => {
				out.extend_from_slice(b"\r\n");
				at += 2;
			}
			b'\n' => {
				out.extend_from_slice(b"\r\n");
				at += 1;
			}
			other => {
				out.push(other);
				at += 1;
			}
		}
	}
	Ok(out)
}

#[cfg(test)]
mod tests {
	use super::*;

	const SCHEME: &[u8] = b"; generated\r\n\r\n[Theme]\r\nDisplayName=Afterglow Ember\r\n\r\n[Control Panel\\Desktop]\r\nWallpaper=%SystemRoot%\\Web\\Wallpaper\\Ember.bmp\r\nTileWallpaper=0\r\nWallpaperStyle=10\r\n\r\n[VisualStyles]\r\nPath=%WINDIR%\\Resources\\Themes\\Afterglow\\afterglow.msstyles\r\nColorStyle=Ember\r\nSize=Normal\r\n";

	#[test]
	fn the_golden_theme_is_the_same_bytes() {
		let made = render(SCHEME, "Test", Some("Lake.bmp"), Some("fit")).unwrap();
		let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../../engine/tests/fixtures/delta/remix.theme.golden");
		let golden = String::from_utf8(std::fs::read(path).unwrap())
			.unwrap()
			.replace("\r\n", "\n")
			.replace('\n', "\r\n");
		assert_eq!(String::from_utf8(made).unwrap(), golden);
	}

	#[test]
	fn a_scheme_with_no_change_keeps_its_wallpaper() {
		let made = String::from_utf8(render(SCHEME, "T", None, None).unwrap()).unwrap();
		assert!(made.contains("Wallpaper=%SystemRoot%\\Web\\Wallpaper\\Ember.bmp"));
		assert!(made.starts_with("; The Afterglow palette with the wallpaper settings of T."));
		assert!(!made.contains("; generated"));
	}
}
