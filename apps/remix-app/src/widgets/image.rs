// The image view: a picture scaled to fit, crisp at any scale, with alt text.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! An image view with alt text (RMX-37).
//!
//! A [`Picture`] holds its pixels once, as a Lintel [`Image`] built when the picture is (straight RGBA8 in, premultiplied
//! out), so a frame only clones an `Arc`. The view draws it with `PaintCx::image_with`; Lintel averages a picture drawn
//! smaller than itself down to the destination's size in device pixels and keeps the averaged copy per picture and size,
//! so a 1024 by 768 mock desktop on a 165 pixel card costs one averaging, not a repaint of tens of thousands of cells.
//! [`draw_picture`] is the one place a bitmap is put on screen.

use accesskit::{Node, Role};
use lintel_core::element::Element;
use lintel_core::geometry::{Rect, Size};
use lintel_core::widget::{Access, AccessCx, Bounds, MeasureCx, PaintCx, Widget};
use lintel_i18n::UiText;
use lintel_scene::image::{Image, ImageFilter};

/// Pixels the view paints, kept as Lintel's premultiplied image.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
	/// Width in pixels.
	pub width: u32,
	/// Height in pixels.
	pub height: u32,
	image: Image,
}

impl Eq for Picture {}

impl Picture {
	/// A picture from straight RGBA8 (`width * height * 4` bytes, row by row), or `None` when the byte count does not
	/// match the size or the size is zero.
	pub fn new(width: u32, height: u32, rgba: impl AsRef<[u8]>) -> Option<Picture> {
		let image = Image::from_rgba8(width, height, rgba.as_ref())?;
		(width > 0 && height > 0).then_some(Picture {
			width,
			height,
			image,
		})
	}

	/// The picture as Lintel's image (premultiplied; an `Arc` inside, so cloning it is free).
	pub fn image(&self) -> &Image {
		&self.image
	}

	/// How many bytes of pixels the picture holds.
	pub fn bytes(&self) -> usize {
		self.image.pixels.len()
	}

	/// The pixels as straight RGBA8, for a test or a file (the picture itself keeps them premultiplied).
	pub fn rgba(&self) -> Vec<u8> {
		let mut straight = self.image.pixels.to_vec();
		for pixel in straight.as_chunks_mut::<4>().0 {
			let alpha = u32::from(pixel[3]);
			if alpha != 0 && alpha != 255 {
				for channel in &mut pixel[..3] {
					*channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
				}
			}
		}
		straight
	}

	/// This picture shrunk to `width` by `height`: each new pixel is the mean of the pixels under it.
	/// Used to keep a card's picture small in memory; Lintel does the averaging for what is drawn.
	pub fn shrunk(&self, width: u32, height: u32) -> Picture {
		let (width, height) = (width.max(1), height.max(1));
		let image = self
			.image
			.downscaled(width, height)
			.unwrap_or_else(|| self.image.clone());
		Picture {
			width: image.width,
			height: image.height,
			image,
		}
	}

	/// A picture of one colour, for a placeholder.
	pub fn solid(width: u32, height: u32, rgb: [u8; 3]) -> Picture {
		let (width, height) = (width.max(1), height.max(1));
		let mut bytes = Vec::with_capacity((width * height * 4) as usize);
		for _ in 0..width * height {
			bytes.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
		}
		Picture::new(width, height, bytes)
			.unwrap_or_else(|| unreachable!("a solid picture is whole"))
	}
}

/// A picture drawn to a width, keeping its shape.
#[derive(Clone, Debug)]
pub struct ImageView {
	picture: Picture,
	alt: UiText,
	width: f32,
}

impl ImageView {
	/// A view of `picture` described to assistive technology as `alt`, 160 logical pixels wide.
	pub fn new(picture: Picture, alt: UiText) -> ImageView {
		ImageView {
			picture,
			alt,
			width: 160.0,
		}
	}

	/// The width in logical pixels; the height follows the picture's shape.
	pub fn width(mut self, width: f32) -> ImageView {
		self.width = width.max(1.0);
		self
	}

	fn height(&self) -> f32 {
		(self.width * self.picture.height as f32 / self.picture.width as f32)
			.round()
			.max(1.0)
	}
}

/// Puts `picture` in `area`. **The one place a picture is drawn.** Every picture the app shows is a flat mock desktop, a
/// thumbnail or a screenshot drawn smaller than it is, never at a whole multiple of its size, so the filter is
/// [`ImageFilter::Smooth`]: Lintel averages it down, which keeps small text a smudge of the right colour. `Nearest`
/// would speckle it; it belongs to a picture shown at 1x or 2x of its own pixels, which the app does not have.
fn draw_picture(cx: &mut PaintCx<'_>, area: Rect, picture: &Picture) {
	cx.image_with(picture.image(), area, ImageFilter::Smooth);
}

impl<Msg: 'static> From<ImageView> for Element<Msg> {
	fn from(view: ImageView) -> Self {
		Element::new(view)
	}
}

impl<Msg: 'static> Widget<Msg> for ImageView {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(f64::from(self.width), f64::from(self.height()))
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let area = cx.rect();
		draw_picture(cx, area, &self.picture);
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Image);
		node.set_label(self.alt.resolve());
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_picture_needs_four_bytes_a_pixel() {
		assert!(Picture::new(2, 2, vec![0_u8; 16]).is_some());
		assert!(Picture::new(2, 2, vec![0_u8; 15]).is_none());
		assert!(Picture::new(0, 2, Vec::new()).is_none());
	}

	#[test]
	fn straight_pixels_survive_the_round_trip_and_a_shrink_averages() {
		let straight = vec![200, 100, 50, 255, 0, 0, 0, 255];
		let picture = Picture::new(2, 1, straight.clone()).unwrap();
		assert_eq!(picture.rgba(), straight);
		let mean = picture.shrunk(1, 1);
		assert_eq!(&mean.rgba()[..3], &[100, 50, 25]);
		assert_eq!(mean.bytes(), 4);
	}

	#[test]
	fn the_view_keeps_the_pictures_shape() {
		let view =
			ImageView::new(Picture::solid(1024, 768, [1, 2, 3]), UiText::data("x")).width(420.0);
		assert_eq!(view.height(), 315.0);
	}
}
