// The desktop preview: a spec built from the open remix, drawn by `remix-preview` off the UI thread.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The preview for S2 and S3 (`remix-preview::render_desktop`). The spec is plain data so it can move to a worker
//! thread; the result comes back as a message, and a generation number lets the app drop an answer a newer
//! request has replaced. The preview always carries the label "Preview, not a screenshot".

use remix_preview::{DesktopIcon, DesktopSpec, Fit};

use crate::session::Session;
use crate::widgets::image::Picture;

/// The preview's state in the app.
#[derive(Clone, Debug, Default)]
pub struct PreviewState {
	/// The newest request's number.
	pub generation: u64,
	/// The last picture drawn.
	pub picture: Option<Picture>,
	/// Why the last request failed.
	pub error: Option<String>,
	/// A request is out.
	pub pending: bool,
}

/// The fit a recipe's text names.
pub fn fit_of(text: &str) -> Fit {
	match text {
		"fit" => Fit::Fit,
		"stretch" => Fit::Stretch,
		"centre" => Fit::Centre,
		"tile" => Fit::Tile,
		_ => Fit::Fill,
	}
}

/// What the mock desktop shows for the open remix: its scheme, its default wallpaper if it is one of the user's,
/// the fit, the shortcuts on the desktop with their icons, and whether the stock icons are hidden.
pub fn spec_for(session: &Session) -> DesktopSpec {
	let fit = session.string("wallpapers.fit");
	let default = session.string("wallpapers.default");
	let wallpaper = session
		.entries("wallpapers.extra")
		.into_iter()
		.find(|entry| entry.get("name").map(String::as_str) == Some(default.as_str()))
		.and_then(|entry| entry.get("source").cloned())
		.and_then(|source| std::fs::read(session.root().join(source)).ok());
	let icons = session
		.entries("shortcuts")
		.into_iter()
		.filter(|entry| entry.get("place").is_none_or(|place| place == "desktop"))
		.map(|entry| DesktopIcon {
			label: entry.get("name").cloned().unwrap_or_default(),
			ico: entry
				.get("icon")
				.and_then(|icon| std::fs::read(session.root().join(icon)).ok()),
		})
		.collect();
	DesktopSpec {
		scheme: session.string("appearance.scheme"),
		wallpaper,
		fit: fit_of(&fit),
		icons,
		hide_stock_icons: session.flag("desktop.hide_icons"),
		..DesktopSpec::default()
	}
}

/// The picture at `path` as the 24-bit BMP the build puts on the disc: converted exactly as `remix add wallpaper`
/// does, placed by `wallpapers.fit` on the scheme's desktop colour. `None` when it cannot be read as a picture.
pub fn wallpaper_bmp(session: &Session, path: &std::path::Path) -> Option<Vec<u8>> {
	let bytes = std::fs::read(path).ok()?;
	let scheme = session.string("appearance.scheme");
	let background =
		remix_preview::scheme_colours(&scheme).map_or([0, 0, 0], |colours| colours.desktop);
	let fit = fit_of(&session.string("wallpapers.fit"));
	remix_preview::convert_wallpaper_on(&bytes, remix_preview::MOCK_SIZE, fit, background).ok()
}

/// Draws `spec` at 1x as a picture.
pub fn draw(spec: &DesktopSpec) -> Result<Picture, String> {
	let image = remix_preview::render_desktop(spec, 1).map_err(|error| error.to_string())?;
	Picture::new(image.width(), image.height(), image.as_raw().clone())
		.ok_or_else(|| "empty".to_string())
}

/// A 24-bit uncompressed BMP as a picture, for the thumbnails of the user's wallpapers.
pub fn bmp_picture(bytes: &[u8]) -> Option<Picture> {
	if bytes.len() < 54 || &bytes[..2] != b"BM" {
		return None;
	}
	let le32 =
		|at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
	let offset = le32(10) as usize;
	let width = le32(18) as i32;
	let height = le32(22) as i32;
	let bits = u16::from_le_bytes([bytes[28], bytes[29]]);
	if bits != 24 || le32(30) != 0 || width <= 0 || height == 0 {
		return None;
	}
	let (width, rows, bottom_up) = (width as u32, height.unsigned_abs(), height > 0);
	let stride = ((width * 3).div_ceil(4) * 4) as usize;
	let mut rgba = Vec::with_capacity((width * rows * 4) as usize);
	for row in 0..rows {
		let source = if bottom_up { rows - 1 - row } else { row } as usize;
		let start = offset + source * stride;
		let line = bytes.get(start..start + (width * 3) as usize)?;
		#[allow(clippy::chunks_exact_to_as_chunks)]
		for pixel in line.chunks_exact(3) {
			rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
		}
	}
	Picture::new(width, rows, rgba)
}

/// A PNG, JPEG or BMP file as a picture, shrunk to fit the mock's size (a test-boot screenshot).
pub fn picture_of(path: &std::path::Path) -> Option<Picture> {
	let bytes = std::fs::read(path).ok()?;
	let bmp = remix_preview::convert_wallpaper_on(
		&bytes,
		remix_preview::MOCK_SIZE,
		remix_preview::Fit::Fit,
		[0, 0, 0],
	)
	.ok()?;
	bmp_picture(&bmp)
}
