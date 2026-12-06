// The image view: a picture scaled to fit, crisp at any scale, with alt text.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! An image view with alt text (RMX-37).
//!
//! **Workaround.** `lintel_core::widget::PaintCx` offers fills, strokes, clips and text, but no way to put a
//! raster picture in the display list (`DisplayList::image` is not reachable from a widget). Until Lintel adds
//! `PaintCx::image`, the view averages the picture onto a grid of whole logical pixels (at most [`MAX_CELLS`] cells
//! unless a caller asks for more) and paints equal neighbours as one rectangle, across and down, which is crisp at
//! every scale because every edge sits on a whole logical pixel. It is meant for flat pictures, the mock desktop and
//! thumbnails, not for photographs at full size. [`draw_picture`] is the one place to change.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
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

	/// This picture shrunk (or stretched) to `width` by `height`: each new pixel is the mean of the pixels under it.
	pub fn shrunk(&self, width: u32, height: u32) -> Picture {
		let (width, height) = (width.max(1), height.max(1));
		let mut bytes = Vec::with_capacity((width * height * 4) as usize);
		for y in 0..height {
			let (y0, y1) = (y * self.height / height, (y + 1) * self.height / height);
			for x in 0..width {
				let (x0, x1) = (x * self.width / width, (x + 1) * self.width / width);
				let colour = mean(self, x0, x1, y0, y1);
				bytes.extend_from_slice(&[colour[0], colour[1], colour[2], 255]);
			}
		}
		Picture {
			width,
			height,
			rgba: bytes.into(),
		}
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

/// The grid a picture is painted on: whole-pixel cells in a box `width` by `height` logical pixels.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Grid {
	columns: u32,
	rows: u32,
	cell: f32,
	width: f32,
	height: f32,
}

/// One painted rectangle, in logical pixels from the view's top left corner.
type Block = ([f32; 4], [u8; 3]);

/// What the painter remembers: the rectangles of a picture on a grid, so a frame does not sample the picture again.
struct Remembered {
	rgba: Arc<[u8]>,
	size: (u32, u32),
	grid: (u32, u32, u32),
	blocks: Rc<Vec<Block>>,
}

/// How many pictures' rectangles are kept.
const REMEMBERED: usize = 24;

thread_local! {
	static BLOCKS: RefCell<Vec<Remembered>> = const { RefCell::new(Vec::new()) };
}

/// The mean colour of the source pixels `x0..x1` by `y0..y1`, so a picture shrunk to a thumbnail is averaged, not
/// sampled (a sampled mock desktop loses its text to speckle).
fn mean(picture: &Picture, x0: u32, x1: u32, y0: u32, y1: u32) -> [u8; 3] {
	let (x1, y1) = (
		x1.max(x0 + 1).min(picture.width),
		y1.max(y0 + 1).min(picture.height),
	);
	let (x0, y0) = (x0.min(x1 - 1), y0.min(y1 - 1));
	let mut sum = [0_u64; 3];
	for y in y0..y1 {
		let row = (y * picture.width) as usize * 4;
		for x in x0..x1 {
			let at = row + x as usize * 4;
			sum[0] += u64::from(picture.rgba[at]);
			sum[1] += u64::from(picture.rgba[at + 1]);
			sum[2] += u64::from(picture.rgba[at + 2]);
		}
	}
	let count = u64::from((x1 - x0) * (y1 - y0));
	[
		((sum[0] + count / 2) / count) as u8,
		((sum[1] + count / 2) / count) as u8,
		((sum[2] + count / 2) / count) as u8,
	]
}

/// The rectangles that paint `picture` on `grid`: each cell takes the mean of the pixels under it, runs of equal
/// cells along a row are one rectangle, and a run that repeats the one above it with the same ends makes that
/// rectangle taller. A flat desktop is a few dozen rectangles, not thousands.
fn blocks(picture: &Picture, grid: Grid) -> Vec<Block> {
	let Grid {
		columns,
		rows,
		cell,
		width,
		height,
	} = grid;
	let across = |column: u32| (column as f32 * cell).min(width);
	let source_x =
		|edge: f32| ((edge / width * picture.width as f32).round() as u32).min(picture.width);
	let source_y =
		|edge: f32| ((edge / height * picture.height as f32).round() as u32).min(picture.height);
	let mut done: Vec<Block> = Vec::new();
	// Rectangles still growing downwards: (first column, end column, colour) and the row they began on.
	let mut open: HashMap<(u32, u32, [u8; 3]), u32> = HashMap::new();
	let close = |key: (u32, u32, [u8; 3]), top: u32, bottom: u32, into: &mut Vec<Block>| {
		let (start, end, colour) = key;
		let (top, bottom) = (top as f32 * cell, (bottom as f32 * cell).min(height));
		into.push(([across(start), top, across(end), bottom], colour));
	};
	for row in 0..rows {
		let (y0, y1) = (
			source_y(row as f32 * cell),
			source_y(((row + 1) as f32 * cell).min(height)),
		);
		let mut runs: Vec<(u32, u32, [u8; 3])> = Vec::new();
		let mut start = 0;
		let mut run = mean(picture, source_x(0.0), source_x(across(1)), y0, y1);
		for column in 1..=columns {
			let colour = (column < columns).then(|| {
				mean(
					picture,
					source_x(across(column)),
					source_x(across(column + 1)),
					y0,
					y1,
				)
			});
			if colour == Some(run) {
				continue;
			}
			runs.push((start, column, run));
			if let Some(colour) = colour {
				start = column;
				run = colour;
			}
		}
		let mut next: HashMap<(u32, u32, [u8; 3]), u32> = HashMap::new();
		for key in &runs {
			next.insert(*key, open.remove(key).unwrap_or(row));
		}
		for (key, top) in open.drain() {
			close(key, top, row, &mut done);
		}
		open = next;
	}
	for (key, top) in open.drain() {
		close(key, top, rows, &mut done);
	}
	// Painting order is the reading order, so a frame is the same on every run.
	done.sort_by(|a, b| {
		(a.0[1], a.0[0])
			.partial_cmp(&(b.0[1], b.0[0]))
			.unwrap_or(std::cmp::Ordering::Equal)
	});
	done
}

/// The rectangles for `picture` on `grid`, from the memory when this picture was painted on this grid before.
fn remembered_blocks(picture: &Picture, grid: Grid) -> Rc<Vec<Block>> {
	let key = (grid.columns, grid.rows, grid.cell.to_bits());
	BLOCKS.with(|memory| {
		let mut memory = memory.borrow_mut();
		let found = memory.iter().position(|item| {
			Arc::ptr_eq(&item.rgba, &picture.rgba)
				&& item.size == (picture.width, picture.height)
				&& item.grid == key
		});
		if let Some(at) = found {
			let item = memory.remove(at);
			let blocks = Rc::clone(&item.blocks);
			memory.push(item);
			return blocks;
		}
		let blocks = Rc::new(blocks(picture, grid));
		if memory.len() >= REMEMBERED {
			memory.remove(0);
		}
		memory.push(Remembered {
			rgba: Arc::clone(&picture.rgba),
			size: (picture.width, picture.height),
			grid: key,
			blocks: Rc::clone(&blocks),
		});
		blocks
	})
}

/// Puts `picture` in `area`. **The one place a picture is drawn.** It paints rectangles because a widget cannot draw a
/// bitmap; when Lintel's `PaintCx::image(Image, Rect)` exists, the whole body is
/// `cx.image(Image::new(picture.width, picture.height, picture.rgba.clone())?, area)` and [`Grid`], [`blocks`] and
/// the memory go (docs/lintel.md, "Fixes wanted from Lintel").
fn draw_picture(cx: &mut PaintCx<'_>, area: Rect, picture: &Picture, grid: Grid) {
	let blocks = remembered_blocks(picture, grid);
	cx.push_clip(area);
	for ([left, top, right, bottom], colour) in blocks.iter() {
		let rect = Rect::new(
			area.x0 + f64::from(*left),
			area.y0 + f64::from(*top),
			area.x0 + f64::from(*right),
			area.y0 + f64::from(*bottom),
		);
		cx.fill(rect, Rgba::rgb(colour[0], colour[1], colour[2]));
	}
	cx.pop_clip();
}

/// How many rectangles `picture` is painted as in a view `width` logical pixels wide with room for `cells` cells: for
/// the numbers in the Lintel request and the tests.
pub fn block_count(picture: &Picture, width: f32, cells: u32) -> usize {
	let view = ImageView::new(picture.clone(), UiText::data(""))
		.width(width)
		.max_cells(cells);
	let (columns, rows, cell) = view.grid();
	blocks(
		picture,
		Grid {
			columns,
			rows,
			cell,
			width: view.width,
			height: view.height(),
		},
	)
	.len()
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
		draw_picture(
			cx,
			area,
			&self.picture,
			Grid {
				columns,
				rows,
				cell,
				width: self.width,
				height: self.height(),
			},
		);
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
