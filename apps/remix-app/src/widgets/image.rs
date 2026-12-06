// The image view: a picture scaled to fit, crisp at any scale, with alt text.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! An image view with alt text (RMX-37).
//!
//! **Workaround.** `lintel_core::widget::PaintCx` offers fills, strokes, clips and text, but no way to put a
//! raster picture in the display list (`DisplayList::image` is not reachable from a widget). Until Lintel adds
//! `PaintCx::image`, the view paints the picture as runs of equal-coloured rectangles on a coarse grid
//! (at most [`MAX_CELLS`] cells), which is crisp at every scale because every edge sits on a whole logical pixel.
//! It is meant for thumbnails and the labelled desktop preview, not for photographs at full size.

use std::sync::Arc;

use accesskit::{Node, Role};
use lintel_core::element::Element;
use lintel_core::geometry::{Rect, Size};
use lintel_core::widget::{Access, AccessCx, Bounds, MeasureCx, PaintCx, Widget};
use lintel_i18n::UiText;
use lintel_tokens::Rgba;

/// The most rectangles one view paints before it coarsens its grid.
pub const MAX_CELLS: u32 = 9000;

/// Pixels the view paints: straight RGBA8, row by row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
	/// Width in pixels.
	pub width: u32,
	/// Height in pixels.
	pub height: u32,
	/// `width * height * 4` bytes.
	pub rgba: Arc<[u8]>,
}

impl Picture {
	/// A picture, or `None` when the byte count does not match the size.
	pub fn new(width: u32, height: u32, rgba: impl Into<Arc<[u8]>>) -> Option<Picture> {
		let rgba = rgba.into();
		(rgba.len() as u64 == u64::from(width) * u64::from(height) * 4 && width > 0 && height > 0)
			.then_some(Picture {
				width,
				height,
				rgba,
			})
	}

	/// A picture of one colour, for a placeholder.
	pub fn solid(width: u32, height: u32, rgb: [u8; 3]) -> Picture {
		let mut bytes = Vec::with_capacity((width * height * 4) as usize);
		for _ in 0..width * height {
			bytes.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
		}
		Picture {
			width,
			height,
			rgba: bytes.into(),
		}
	}

	fn at(&self, x: u32, y: u32) -> [u8; 3] {
		let index = ((y.min(self.height - 1) * self.width + x.min(self.width - 1)) * 4) as usize;
		[self.rgba[index], self.rgba[index + 1], self.rgba[index + 2]]
	}
}

/// A picture drawn to a width, keeping its shape.
#[derive(Clone, Debug)]
pub struct ImageView {
	picture: Picture,
	alt: UiText,
	width: f32,
	budget: u32,
}

impl ImageView {
	/// A view of `picture` described to assistive technology as `alt`, 160 logical pixels wide.
	pub fn new(picture: Picture, alt: UiText) -> ImageView {
		ImageView {
			picture,
			alt,
			width: 160.0,
			budget: MAX_CELLS,
		}
	}

	/// The width in logical pixels; the height follows the picture's shape.
	pub fn width(mut self, width: f32) -> ImageView {
		self.width = width.max(1.0);
		self
	}

	/// The most rectangles to paint, for a picture that needs a finer grid than a thumbnail.
	pub fn max_cells(mut self, cells: u32) -> ImageView {
		self.budget = cells.max(1);
		self
	}

	fn height(&self) -> f32 {
		(self.width * self.picture.height as f32 / self.picture.width as f32)
			.round()
			.max(1.0)
	}

	/// The grid the painter uses: columns and rows of cells, each a whole number of logical pixels.
	pub fn grid(&self) -> (u32, u32, f32) {
		let (width, height) = (self.width, self.height());
		let mut cell = 1.0_f32;
		while (width / cell).ceil() * (height / cell).ceil() > self.budget as f32 {
			cell += 1.0;
		}
		(
			(width / cell).ceil() as u32,
			(height / cell).ceil() as u32,
			cell,
		)
	}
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
		let (columns, rows, cell) = self.grid();
		let (width, height) = (self.width, self.height());
		cx.push_clip(area);
		for row in 0..rows {
			let top = row as f32 * cell;
			let bottom = (top + cell).min(height);
			let source_y = (((top + bottom) / 2.0) / height * self.picture.height as f32) as u32;
			let mut start = 0;
			let mut run = self.picture.at(0, source_y);
			for column in 1..=columns {
				let colour = (column < columns).then(|| {
					let left = column as f32 * cell;
					let right = (left + cell).min(width);
					self.picture.at(
						(((left + right) / 2.0) / width * self.picture.width as f32) as u32,
						source_y,
					)
				});
				if colour == Some(run) {
					continue;
				}
				let rect = Rect::new(
					area.x0 + f64::from(start as f32 * cell),
					area.y0 + f64::from(top),
					area.x0 + f64::from((column as f32 * cell).min(width)),
					area.y0 + f64::from(bottom),
				);
				cx.fill(rect, Rgba::rgb(run[0], run[1], run[2]));
				if let Some(colour) = colour {
					start = column;
					run = colour;
				}
			}
		}
		cx.pop_clip();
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
	fn the_grid_stays_under_the_cell_budget_on_whole_pixels() {
		let view =
			ImageView::new(Picture::solid(1024, 768, [1, 2, 3]), UiText::data("x")).width(900.0);
		let (columns, rows, cell) = view.grid();
		assert!(columns * rows <= MAX_CELLS);
		assert_eq!(cell.fract(), 0.0);
	}
}
