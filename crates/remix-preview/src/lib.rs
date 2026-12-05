// The preview: the desktop mock, wallpaper conversion and shortcut icon frames.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The preview (SPEC "Preview", `docs/remix-model.md`).
//!
//! It draws a labelled mock of the desktop in the chosen scheme's colours (RMX-18), converts a
//! user's image to the 24-bit BMP the build writes (RMX-34) and reads `.ico` frames. The drawing
//! and the conversion are WP-RMX-8's; this scaffold holds the sizes and the label.

/// The label every preview carries, because it does not draw the visual style's bitmaps.
pub const LABEL: &str = "Preview, not a screenshot";

/// The mock desktop's size in pixels: the base recipe's display size.
pub const MOCK_SIZE: (u32, u32) = (1024, 768);

/// The icon frame sizes the preview reads from a shortcut's `.ico`.
pub const ICON_SIZES: [u32; 2] = [32, 16];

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
}
