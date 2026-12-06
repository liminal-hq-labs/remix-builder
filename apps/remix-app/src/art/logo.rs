// The Remix Builder logo: a disc on an afterglow gradient, drawn as vector shapes.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The logo, after `packaging/app/remix-builder.svg` (a 256 unit square). Lintel's `PaintCx` fills a shape with one
//! colour, so the sky gradient is a stack of thin bands clipped to the rounded tile, each a little taller than its
//! step so no seam shows. Strokes have no round caps, so the arc's ends are two small discs. The mark is the same
//! on the light and dark themes (it is a picture, not a glyph), and it is decoration: it has no node in the
//! accessibility tree, and the name beside it says what it is.

use lintel_core::element::Element;
use lintel_core::geometry::{Rect, Size};
use lintel_core::widget::{Bounds, MeasureCx, PaintCx, Widget};
use lintel_scene::{BezPath, RoundedRect, Shape};
use lintel_tokens::Rgba;

/// The ink of the disc and the hub.
const NIGHT: [u8; 3] = [0x2b, 0x2a, 0x6e];
/// The gradient's middle.
const DUSK: [u8; 3] = [0x8a, 0x3f, 0x8f];
/// The warm end of the gradient, the hub's centre and the arc.
const EMBER: [u8; 3] = [0xf0, 0x8a, 0x4b];
/// The disc.
const PAPER: [u8; 3] = [0xf4, 0xee, 0xfb];

/// The most bands a gradient is cut into.
const MAX_BANDS: u32 = 96;

fn rgb(colour: [u8; 3]) -> Rgba {
	Rgba::rgb(colour[0], colour[1], colour[2])
}

fn mix(a: [u8; 3], b: [u8; 3], at: f32) -> [u8; 3] {
	let channel =
		|i: usize| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * at).round() as u8;
	[channel(0), channel(1), channel(2)]
}

/// The sky at `at` (0 at the top of the tile, 1 at the bottom).
pub fn sky(at: f32) -> [u8; 3] {
	let at = at.clamp(0.0, 1.0);
	if at < 0.6 {
		mix(NIGHT, DUSK, at / 0.6)
	} else {
		mix(DUSK, EMBER, (at - 0.6) / 0.4)
	}
}

/// A circle as a path of two arcs.
fn circle(x: f64, y: f64, radius: f64) -> Shape {
	let path = format!(
		"M{} {y} A{radius} {radius} 0 1 0 {} {y} A{radius} {radius} 0 1 0 {} {y} Z",
		x - radius,
		x + radius,
		x - radius,
	);
	Shape::Path(BezPath::from_svg(&path).unwrap_or_default())
}

/// A ring: a circle stroked `width` wide on `radius`, as a filled path of an outer and an inner circle.
fn ring(x: f64, y: f64, radius: f64, width: f64) -> Shape {
	let outer = format!(
		"M{} {y} A{r} {r} 0 1 0 {} {y} A{r} {r} 0 1 0 {} {y} Z",
		x - radius - width / 2.0,
		x + radius + width / 2.0,
		x - radius - width / 2.0,
		r = radius + width / 2.0,
	);
	let inner = format!(
		"M{} {y} A{r} {r} 0 1 1 {} {y} A{r} {r} 0 1 1 {} {y} Z",
		x - radius + width / 2.0,
		x + radius - width / 2.0,
		x - radius + width / 2.0,
		r = radius - width / 2.0,
	);
	Shape::Path(BezPath::from_svg(&format!("{outer}{inner}")).unwrap_or_default())
}

/// Paints the logo in `area` (a square; the shorter side is used).
pub fn paint_logo(cx: &mut PaintCx<'_>, area: Rect) {
	let side = area.width().min(area.height());
	let unit = side / 256.0;
	let (left, top) = (area.x0, area.y0);
	let at = |value: f64| value * unit;
	// The tile: 8 to 248 of 256, corners 52 across.
	let tile = RoundedRect::new(
		left + at(8.0),
		top + at(8.0),
		left + at(248.0),
		top + at(248.0),
		at(52.0),
	);
	let bands = (at(240.0).round() as u32).clamp(8, MAX_BANDS);
	cx.push_clip(tile);
	let step = at(240.0) / f64::from(bands);
	for band in 0..bands {
		let y = top + at(8.0) + step * f64::from(band);
		let colour = sky((band as f32 + 0.5) / bands as f32);
		// Each band runs under the next one, which paints over it: no hairline between two.
		cx.fill(
			Rect::new(left + at(8.0), y, left + at(248.0), y + step + 1.0),
			rgb(colour),
		);
	}
	cx.pop_clip();
	let (cx0, cy0) = (left + at(128.0), top + at(128.0));
	cx.fill(circle(cx0, cy0, at(76.0)), rgb(PAPER));
	cx.fill(ring(cx0, cy0, at(76.0), at(6.0)), rgb(NIGHT));
	cx.fill(circle(cx0, cy0, at(26.0)), rgb(NIGHT));
	cx.fill(circle(cx0, cy0, at(10.0)), rgb(EMBER));
	// The arc from twelve o'clock to three o'clock, 10 wide with round ends.
	let arc = format!(
		"M{} {} A{r} {r} 0 0 1 {} {}",
		cx0,
		top + at(52.0),
		left + at(204.0),
		cy0,
		r = at(76.0),
	);
	if let Ok(path) = BezPath::from_svg(&arc) {
		cx.stroke(Shape::Path(path), at(10.0), rgb(EMBER));
	}
	cx.fill(circle(cx0, top + at(52.0), at(5.0)), rgb(EMBER));
	cx.fill(circle(left + at(204.0), cy0, at(5.0)), rgb(EMBER));
}

/// The logo as a widget `side` logical pixels square. Decoration: no node in the accessibility tree.
#[derive(Copy, Clone, Debug)]
pub struct Logo {
	side: f32,
}

impl Logo {
	/// A logo `side` logical pixels square.
	pub fn new(side: f32) -> Logo {
		Logo {
			side: side.max(8.0),
		}
	}
}

impl<Msg: 'static> From<Logo> for Element<Msg> {
	fn from(logo: Logo) -> Self {
		Element::new(logo)
	}
}

impl<Msg: 'static> Widget<Msg> for Logo {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(f64::from(self.side), f64::from(self.side))
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let area = cx.rect();
		paint_logo(cx, area);
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_sky_runs_from_night_to_ember() {
		assert_eq!(sky(0.0), NIGHT);
		assert_eq!(sky(0.6), DUSK);
		assert_eq!(sky(1.0), EMBER);
	}

	#[test]
	fn the_shapes_parse() {
		assert!(
			matches!(circle(10.0, 10.0, 4.0), Shape::Path(path) if !path.elements().is_empty())
		);
		assert!(
			matches!(ring(10.0, 10.0, 8.0, 2.0), Shape::Path(path) if path.elements().len() > 6)
		);
	}
}
