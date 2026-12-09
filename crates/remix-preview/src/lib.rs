// The preview: the desktop mock, wallpaper conversion and shortcut icon frames.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The preview (SPEC "Preview", `docs/remix-model.md`).
//!
//! It draws a labelled mock of the desktop in the chosen scheme's colours (RMX-18), converts a
//! user's image to the 24-bit BMP the build writes (RMX-34) and reads `.ico` frames. Nothing here
//! needs a GPU or a toolkit, and every output is deterministic, so goldens compare bytes.
//!
//! **Font.** The label and the mock's text use Afterglow UI (`assets/AfterglowUI-Regular.ttf`,
//! 36 KB), the Remaster's own UI face: Selawik 1.01 scaled by 12/11 and renamed, under the SIL
//! Open Font License 1.1 (`assets/OFL.txt`). Selawik's reserved name is not used for it.
//!
//! **Colours.** `src/schemes.rs` is generated from the fork's visual style by
//! `scripts/gen_schemes.py`; its header says which commit.

mod ico;
mod mock;
mod schemes;
mod wallpaper;

pub use image::RgbaImage;

pub use ico::ico_frames;
pub use mock::{encode_png, render_desktop};
pub use wallpaper::{
	WALLPAPER_EXTENSIONS, convert_wallpaper, convert_wallpaper_on, crop_rect, image_to_png,
};

/// The label every preview carries, because it does not draw the visual style's bitmaps.
pub const LABEL: &str = "Preview, not a screenshot";

/// The mock desktop's size in pixels: the base recipe's display size.
pub const MOCK_SIZE: (u32, u32) = (1024, 768);

/// The icon frame sizes the preview reads from a shortcut's `.ico`.
pub const ICON_SIZES: [u32; 2] = [32, 16];

/// How a wallpaper is placed on the desktop (RMX-34), the same five as `wallpapers.fit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Fit {
	/// Scale to cover and crop the centre. The default, and the rule the Remaster's wallpapers use.
	#[default]
	Fill,
	/// Scale to sit inside, with bars in the desktop colour.
	Fit,
	/// Scale to the screen's size and shape, ignoring the picture's.
	Stretch,
	/// The picture's own size, centred and cropped if larger.
	Centre,
	/// The picture's own size, repeated from the top left.
	Tile,
}

/// What the desktop mock shows.
#[derive(Debug, Clone)]
pub struct DesktopSpec {
	/// A scheme id such as `dusk` or `ember-light`.
	pub scheme: String,
	/// The desktop's size in pixels at 1x.
	pub size: (u32, u32),
	/// The wallpaper's source image bytes (PNG, JPEG or BMP), or none for the plain desktop colour.
	pub wallpaper: Option<Vec<u8>>,
	/// How the wallpaper is placed.
	pub fit: Fit,
	/// The desktop icons, top to bottom. Empty shows two stand-ins, unless `hide_stock_icons` is set.
	pub icons: Vec<DesktopIcon>,
	/// The recipe hides the stock desktop icons: draw only `icons`, and an empty desktop when there are none.
	pub hide_stock_icons: bool,
}

impl Default for DesktopSpec {
	fn default() -> Self {
		Self {
			scheme: "dusk".to_owned(),
			size: MOCK_SIZE,
			wallpaper: None,
			fit: Fit::Fill,
			icons: Vec::new(),
			hide_stock_icons: false,
		}
	}
}

/// One desktop icon.
#[derive(Debug, Clone)]
pub struct DesktopIcon {
	/// The label under the icon.
	pub label: String,
	/// The `.ico` file's bytes, or none for a stand-in picture.
	pub ico: Option<Vec<u8>>,
}

/// One frame of an `.ico`.
#[derive(Debug, Clone)]
pub struct IconFrame {
	/// The frame's side in pixels: 32 or 16.
	pub size: u32,
	/// The decoded pixels.
	pub rgba: RgbaImage,
}

/// The colours a scheme gives the desktop, as the visual style states them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchemeColours {
	/// The desktop behind the wallpaper.
	pub desktop: [u8; 3],
	/// A window's client area.
	pub window: [u8; 3],
	/// Text in a window.
	pub window_text: [u8; 3],
	/// The active title bar.
	pub active_title: [u8; 3],
	/// Text on the active title bar.
	pub active_title_text: [u8; 3],
	/// A button's face and a window's frame.
	pub button_face: [u8; 3],
	/// Text on a button.
	pub button_text: [u8; 3],
	/// A selected item.
	pub highlight: [u8; 3],
	/// Text on a selected item.
	pub highlight_text: [u8; 3],
	/// The taskbar, sampled from the style's taskbar bitmap.
	pub taskbar: [u8; 3],
	/// The Start button, sampled from the style's Start bitmap (an addition to the brief's list).
	pub start: [u8; 3],
}

/// The scheme ids, in the order the Remaster lists them.
pub fn scheme_ids() -> impl Iterator<Item = &'static str> {
	schemes::SCHEMES.iter().map(|(id, _)| *id)
}

/// The colours of the scheme `id`, or none for an id the Remaster does not have.
pub fn scheme_colours(id: &str) -> Option<&'static SchemeColours> {
	schemes::SCHEMES
		.iter()
		.find(|(name, _)| *name == id)
		.map(|(_, colours)| colours)
}

/// Why a preview could not be made.
#[derive(Debug, thiserror::Error)]
pub enum PreviewError {
	/// A wallpaper or icon could not be decoded.
	#[error("the image could not be read: {0}")]
	Unreadable(String),
	/// The scheme id is not one of the ten.
	#[error("there is no colour scheme called {0}")]
	UnknownScheme(String),
	/// The target size is empty or too large.
	#[error("{0} by {1} is not a size the preview can make")]
	BadSize(u32, u32),
}

impl PreviewError {
	/// The code from the error catalogue.
	pub fn code(&self) -> &'static str {
		match self {
			Self::Unreadable(_) => "image.unreadable",
			Self::UnknownScheme(_) | Self::BadSize(..) => "key.invalid",
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_mock_is_four_by_three() {
		assert_eq!(MOCK_SIZE.0 * 3, MOCK_SIZE.1 * 4);
	}

	#[test]
	fn the_label_is_sentence_case() {
		let first = LABEL.chars().next().unwrap_or_default();
		assert!(first.is_uppercase());
		assert!(!LABEL[1..].chars().any(char::is_uppercase));
	}

	#[test]
	fn all_ten_schemes_resolve() {
		assert_eq!(scheme_ids().count(), 10);
		for id in scheme_ids() {
			assert!(scheme_colours(id).is_some(), "{id}");
		}
		assert!(scheme_colours("nope").is_none());
	}

	#[test]
	fn light_schemes_have_dark_title_text() {
		let light = scheme_colours("dusk-light").map(|c| c.active_title_text);
		assert_eq!(light, Some([31, 37, 84]));
	}
}
