// The Remix Builder logo: a disc on an afterglow gradient, drawn as vector shapes.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The logo, after `packaging/app/remix-builder.svg` (a 256 unit square): the sky is one linear gradient fill on the
//! rounded tile. Strokes have no round caps in Lintel, so the arc's ends are two small discs. The mark is the same
//! on the light and dark themes (it is a picture, not a glyph), and it is decoration: it has no node in the
//! accessibility tree, and the name beside it says what it is.

use lintel_core::element::Element;
use lintel_core::geometry::{Rect, Size};
use lintel_core::widget::{Bounds, MeasureCx, PaintCx, Widget};
use lintel_scene::{BezPath, Point, RoundedRect, Shape};
use lintel_shell::window::WindowIcon;
use lintel_tokens::Rgba;

/// The ink of the disc and the hub.
const NIGHT: [u8; 3] = [0x2b, 0x2a, 0x6e];
/// The gradient's middle.
const DUSK: [u8; 3] = [0x8a, 0x3f, 0x8f];
/// The warm end of the gradient, the hub's centre and the arc.
const EMBER: [u8; 3] = [0xf0, 0x8a, 0x4b];
/// The disc.
const PAPER: [u8; 3] = [0xf4, 0xee, 0xfb];

fn rgb(colour: [u8; 3]) -> Rgba {
	Rgba::rgb(colour[0], colour[1], colour[2])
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
	// The sky: night at the top, dusk at 60 per cent, ember at the bottom, as the master's gradient.
	let (x, from, to) = (left + at(128.0), top + at(8.0), top + at(248.0));
	cx.fill_linear_gradient(
		tile,
		Point::new(x, from),
		Point::new(x, to),
		&[(0.0, rgb(NIGHT)), (0.6, rgb(DUSK)), (1.0, rgb(EMBER))],
	);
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

/// The window icon's side in pixels.
pub const ICON_SIDE: u32 = 128;

/// The window icon: the master SVG rendered to 128 by 128 straight RGBA8 by `scripts/make-window-icon.sh` and embedded.
/// Windows and X11 show it in the title bar and the task switcher, and child windows inherit it; Wayland takes the icon
/// from the desktop file instead.
pub fn window_icon() -> Option<WindowIcon> {
	WindowIcon::new(
		ICON_SIDE,
		ICON_SIDE,
		include_bytes!("../../assets/window-icon.rgba").as_slice(),
	)
}

/// The window icon as a picture, for the app menu button in the title bar. Built once: the pixels are shared, so each
/// frame only clones a handle.
pub fn title_icon() -> Option<lintel_scene::image::Image> {
	static ICON: std::sync::OnceLock<Option<lintel_scene::image::Image>> =
		std::sync::OnceLock::new();
	ICON.get_or_init(|| {
		lintel_scene::image::Image::from_rgba8(
			ICON_SIDE,
			ICON_SIDE,
			include_bytes!("../../assets/window-icon.rgba").as_slice(),
		)
	})
	.clone()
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
	fn the_window_icon_is_the_logo_on_a_clear_corner() {
		let icon = window_icon().expect("an icon of 128 by 128");
		assert_eq!((icon.width(), icon.height()), (ICON_SIDE, ICON_SIDE));
		let pixel = |x: u32, y: u32| {
			let at = ((y * ICON_SIDE + x) * 4) as usize;
			icon.rgba()[at..at + 4].to_vec()
		};
		assert_eq!(pixel(0, 0)[3], 0, "the tile's corner is clear");
		// The disc's paper is at the centre-left of the tile, the hub's ember at the very centre.
		assert_eq!(pixel(64 - 24, 64), [0xf4, 0xee, 0xfb, 255]);
		assert_eq!(pixel(64, 64), [0xf0, 0x8a, 0x4b, 255]);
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
