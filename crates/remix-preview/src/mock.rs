// The desktop mock: a labelled picture of the desktop in a scheme's colours.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::{ExtendedColorType, ImageEncoder, Rgba, RgbaImage};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use crate::wallpaper::place_bytes;
use crate::{
	DesktopIcon, DesktopSpec, Fit, LABEL, PreviewError, SchemeColours, ico_frames, scheme_colours,
};

static FONT_BYTES: &[u8] = include_bytes!("../assets/AfterglowUI-Regular.ttf");

const TASKBAR_HEIGHT: f32 = 30.0;
const ICON_SIDE: f32 = 32.0;
const ICON_CELL: (f32, f32) = (88.0, 84.0);
const TEXT_PX: f32 = 12.0;
const STAND_INS: [&str; 2] = ["My Computer", "Recycle Bin"];

/// A piece of text to draw once the shapes are down.
struct Text {
	text: String,
	x: f32,
	baseline: f32,
	px: f32,
	colour: [u8; 3],
	shadow: bool,
}

/// An icon picture to paste once the shapes are down.
struct Pasted {
	rgba: RgbaImage,
	x: f32,
	y: f32,
}

/// Everything drawn at 1x coordinates and scaled once.
struct Canvas {
	pixmap: Pixmap,
	scale: f32,
	texts: Vec<Text>,
	pasted: Vec<Pasted>,
}

fn colour(rgb: [u8; 3], alpha: u8) -> Color {
	Color::from_rgba8(rgb[0], rgb[1], rgb[2], alpha)
}

fn luminance(rgb: [u8; 3]) -> u32 {
	(299 * u32::from(rgb[0]) + 587 * u32::from(rgb[1]) + 114 * u32::from(rgb[2])) / 1000
}

/// Black or white, whichever reads better on `rgb`.
fn on(rgb: [u8; 3]) -> [u8; 3] {
	if luminance(rgb) > 140 {
		[0, 0, 0]
	} else {
		[255, 255, 255]
	}
}

/// `a` moved `parts` of 256 towards `b`.
fn mix(a: [u8; 3], b: [u8; 3], parts: u32) -> [u8; 3] {
	let m = |i: usize| ((u32::from(a[i]) * (256 - parts) + u32::from(b[i]) * parts) / 256) as u8;
	[m(0), m(1), m(2)]
}

impl Canvas {
	fn paint(&mut self, rgb: [u8; 3], alpha: u8, rect: (f32, f32, f32, f32), radius: f32) {
		let mut paint = Paint::default();
		paint.set_color(colour(rgb, alpha));
		paint.anti_alias = radius > 0.0;
		let (x, y, w, h) = rect;
		let transform = Transform::from_scale(self.scale, self.scale);
		if radius <= 0.0 {
			if let Some(r) = Rect::from_xywh(x, y, w, h) {
				self.pixmap.fill_rect(r, &paint, transform, None);
			}
			return;
		}
		let mut pb = PathBuilder::new();
		let r = radius.min(w / 2.0).min(h / 2.0);
		pb.move_to(x + r, y);
		pb.line_to(x + w - r, y);
		pb.quad_to(x + w, y, x + w, y + r);
		pb.line_to(x + w, y + h - r);
		pb.quad_to(x + w, y + h, x + w - r, y + h);
		pb.line_to(x + r, y + h);
		pb.quad_to(x, y + h, x, y + h - r);
		pb.line_to(x, y + r);
		pb.quad_to(x, y, x + r, y);
		pb.close();
		if let Some(path) = pb.finish() {
			self.pixmap
				.fill_path(&path, &paint, FillRule::Winding, transform, None);
		}
	}

	fn rect(&mut self, rgb: [u8; 3], rect: (f32, f32, f32, f32)) {
		self.paint(rgb, 255, rect, 0.0);
	}

	fn line(&mut self, rgb: [u8; 3], from: (f32, f32), to: (f32, f32), width: f32) {
		let mut paint = Paint::default();
		paint.set_color(colour(rgb, 255));
		paint.anti_alias = true;
		let mut pb = PathBuilder::new();
		pb.move_to(from.0, from.1);
		pb.line_to(to.0, to.1);
		if let Some(path) = pb.finish() {
			let stroke = Stroke {
				width,
				..Stroke::default()
			};
			self.pixmap.stroke_path(
				&path,
				&paint,
				&stroke,
				Transform::from_scale(self.scale, self.scale),
				None,
			);
		}
	}

	/// A raised 3D box in the classic style: light top and left, dark bottom and right.
	fn bevel(&mut self, face: [u8; 3], rect: (f32, f32, f32, f32)) {
		let (x, y, w, h) = rect;
		self.rect([64, 64, 64], rect);
		self.rect([255, 255, 255], (x, y, w - 1.0, h - 1.0));
		self.rect([128, 128, 128], (x + 1.0, y + 1.0, w - 2.0, h - 2.0));
		self.rect(face, (x + 1.0, y + 1.0, w - 3.0, h - 3.0));
	}

	fn text(&mut self, text: &str, x: f32, baseline: f32, rgb: [u8; 3]) {
		self.texts.push(Text {
			text: text.to_owned(),
			x,
			baseline,
			px: TEXT_PX,
			colour: rgb,
			shadow: false,
		});
	}
}

fn width_of(font: &FontRef<'_>, text: &str, px: f32) -> f32 {
	let scaled = font.as_scaled(PxScale::from(px));
	let mut width = 0.0;
	let mut previous = None;
	for ch in text.chars() {
		let id = scaled.glyph_id(ch);
		if let Some(p) = previous {
			width += scaled.kern(p, id);
		}
		width += scaled.h_advance(id);
		previous = Some(id);
	}
	width
}

fn blend(image: &mut RgbaImage, x: i64, y: i64, rgb: [u8; 3], coverage: f32) {
	if x < 0 || y < 0 || x >= i64::from(image.width()) || y >= i64::from(image.height()) {
		return;
	}
	let pixel = image.get_pixel_mut(x as u32, y as u32);
	for i in 0..3 {
		let under = f32::from(pixel[i]);
		pixel[i] = (under + (f32::from(rgb[i]) - under) * coverage)
			.round()
			.clamp(0.0, 255.0) as u8;
	}
	pixel[3] = 255;
}

/// Draws `text` with its baseline at `baseline`, in device pixels.
fn draw_text(
	image: &mut RgbaImage,
	font: &FontRef<'_>,
	text: &str,
	x: f32,
	baseline: f32,
	px: f32,
	rgb: [u8; 3],
) {
	let scaled = font.as_scaled(PxScale::from(px));
	let mut cursor = x;
	let mut previous = None;
	for ch in text.chars() {
		let id = scaled.glyph_id(ch);
		if let Some(p) = previous {
			cursor += scaled.kern(p, id);
		}
		let glyph = id.with_scale_and_position(PxScale::from(px), point(cursor, baseline));
		if let Some(outlined) = font.outline_glyph(glyph) {
			let bounds = outlined.px_bounds();
			outlined.draw(|gx, gy, c| {
				blend(
					image,
					bounds.min.x as i64 + i64::from(gx),
					bounds.min.y as i64 + i64::from(gy),
					rgb,
					c,
				);
			});
		}
		cursor += scaled.h_advance(id);
		previous = Some(id);
	}
}

fn fit_label(font: &FontRef<'_>, label: &str, max: f32) -> String {
	if width_of(font, label, TEXT_PX) <= max {
		return label.to_owned();
	}
	let mut chars: Vec<char> = label.chars().collect();
	while !chars.is_empty() {
		chars.pop();
		let trimmed: String = chars.iter().collect::<String>() + "...";
		if width_of(font, &trimmed, TEXT_PX) <= max {
			return trimmed;
		}
	}
	String::new()
}

/// A stand-in picture where an icon has no `.ico`: a small window in the scheme's colours.
fn stand_in(c: &SchemeColours, canvas: &mut Canvas, x: f32, y: f32) {
	canvas.paint(c.button_face, 255, (x + 2.0, y + 4.0, 28.0, 24.0), 3.0);
	canvas.paint(c.active_title, 255, (x + 4.0, y + 6.0, 24.0, 6.0), 1.0);
	canvas.paint(c.window, 255, (x + 4.0, y + 13.0, 24.0, 13.0), 1.0);
	canvas.paint(c.highlight, 255, (x + 7.0, y + 16.0, 12.0, 3.0), 1.0);
}

fn desktop_icon(
	c: &SchemeColours,
	font: &FontRef<'_>,
	canvas: &mut Canvas,
	index: usize,
	label: &str,
	ico: Option<&[u8]>,
) -> Result<(), PreviewError> {
	let (x, y) = (12.0, 12.0 + index as f32 * ICON_CELL.1);
	let pic_x = x + (ICON_CELL.0 - ICON_SIDE) / 2.0;
	match ico {
		Some(bytes) => {
			let frame = ico_frames(bytes)?.into_iter().find(|f| f.size == 32);
			match frame {
				Some(f) => canvas.pasted.push(Pasted {
					rgba: f.rgba,
					x: pic_x,
					y,
				}),
				None => stand_in(c, canvas, pic_x, y),
			}
		}
		None => stand_in(c, canvas, pic_x, y),
	}
	let text = fit_label(font, label, ICON_CELL.0 - 8.0);
	let tx = x + (ICON_CELL.0 - width_of(font, &text, TEXT_PX)) / 2.0;
	canvas.texts.push(Text {
		text,
		x: tx,
		baseline: y + ICON_SIDE + 16.0,
		px: TEXT_PX,
		colour: [255, 255, 255],
		shadow: true,
	});
	Ok(())
}

fn taskbar(c: &SchemeColours, font: &FontRef<'_>, canvas: &mut Canvas, size: (f32, f32)) {
	let top = size.1 - TASKBAR_HEIGHT;
	let ink = on(c.taskbar);
	canvas.rect(c.taskbar, (0.0, top, size.0, TASKBAR_HEIGHT));
	canvas.rect(mix(c.taskbar, ink, 40), (0.0, top, size.0, 1.0));
	canvas.paint(c.start, 255, (3.0, top + 3.0, 74.0, 24.0), 4.0);
	canvas.text(
		"Start",
		3.0 + (74.0 - width_of(font, "Start", TEXT_PX)) / 2.0,
		top + 19.0,
		on(c.start),
	);
	canvas.paint(
		mix(c.taskbar, ink, 28),
		255,
		(86.0, top + 4.0, 150.0, 22.0),
		3.0,
	);
	canvas.text("Preview window", 94.0, top + 19.0, ink);
	let clock = "12:00";
	canvas.text(
		clock,
		size.0 - width_of(font, clock, TEXT_PX) - 12.0,
		top + 19.0,
		ink,
	);
}

fn window(c: &SchemeColours, font: &FontRef<'_>, canvas: &mut Canvas, size: (f32, f32)) {
	let w = (size.0 * 0.44).min(size.0 - 140.0).max(240.0);
	let h = (size.1 * 0.42).max(180.0);
	let x = (size.0 * 0.30).min(size.0 - w - 12.0).max(100.0);
	let y = size.1 * 0.16;
	canvas.rect([0, 0, 0], (x - 1.0, y - 1.0, w + 2.0, h + 2.0));
	canvas.rect(c.button_face, (x, y, w, h));
	canvas.rect(c.active_title, (x + 3.0, y + 3.0, w - 6.0, 24.0));
	canvas.text("Your remix", x + 10.0, y + 19.0, c.active_title_text);
	let close = (x + w - 25.0, y + 6.0, 19.0, 17.0);
	canvas.bevel(c.button_face, close);
	let (cx, cy) = (close.0 + 9.0, close.1 + 8.0);
	canvas.line(
		c.button_text,
		(cx - 3.5, cy - 3.5),
		(cx + 3.5, cy + 3.5),
		1.5,
	);
	canvas.line(
		c.button_text,
		(cx - 3.5, cy + 3.5),
		(cx + 3.5, cy - 3.5),
		1.5,
	);
	let client = (x + 3.0, y + 30.0, w - 6.0, h - 33.0);
	canvas.rect(mix(c.window, [0, 0, 0], 90), client);
	canvas.rect(
		c.window,
		(
			client.0 + 1.0,
			client.1 + 1.0,
			client.2 - 2.0,
			client.3 - 2.0,
		),
	);
	canvas.text(
		"This is how the colours sit together.",
		client.0 + 14.0,
		client.1 + 28.0,
		c.window_text,
	);
	canvas.rect(
		c.highlight,
		(client.0 + 10.0, client.1 + 42.0, client.2 - 20.0, 20.0),
	);
	canvas.text(
		"A selected line",
		client.0 + 14.0,
		client.1 + 57.0,
		c.highlight_text,
	);
	canvas.text(
		"An ordinary line",
		client.0 + 14.0,
		client.1 + 82.0,
		c.window_text,
	);
	let button = (
		client.0 + client.2 - 92.0,
		client.1 + client.3 - 38.0,
		80.0,
		26.0,
	);
	canvas.bevel(c.button_face, button);
	let label = "OK";
	canvas.text(
		label,
		button.0 + (button.2 - width_of(font, label, TEXT_PX)) / 2.0,
		button.1 + 17.0,
		c.button_text,
	);
}

/// The label on its plate, top right: near black with white text, so it reads on any desktop.
fn label_plate(font: &FontRef<'_>, canvas: &mut Canvas, size: (f32, f32)) {
	let text_w = width_of(font, LABEL, TEXT_PX);
	let (w, h) = (text_w + 20.0, 24.0);
	let (x, y) = (size.0 - w - 10.0, 10.0);
	canvas.paint(
		[255, 255, 255],
		120,
		(x - 1.0, y - 1.0, w + 2.0, h + 2.0),
		5.0,
	);
	canvas.paint([12, 12, 16], 240, (x, y, w, h), 4.0);
	canvas.text(LABEL, x + 10.0, y + 16.5, [255, 255, 255]);
}

fn paste(image: &mut RgbaImage, icon: &RgbaImage, x: f32, y: f32, scale: u32) {
	for (ix, iy, p) in icon.enumerate_pixels() {
		let alpha = f32::from(p[3]) / 255.0;
		if alpha == 0.0 {
			continue;
		}
		for dy in 0..scale {
			for dx in 0..scale {
				let px = (x as i64) * i64::from(scale) + i64::from(ix * scale + dx);
				let py = (y as i64) * i64::from(scale) + i64::from(iy * scale + dy);
				blend(image, px, py, [p[0], p[1], p[2]], alpha);
			}
		}
	}
}

/// Renders the desktop mock at `scale` times `spec.size` (a scale of 1 to 4).
pub fn render_desktop(spec: &DesktopSpec, scale: u32) -> Result<RgbaImage, PreviewError> {
	let c = scheme_colours(&spec.scheme)
		.ok_or_else(|| PreviewError::UnknownScheme(spec.scheme.clone()))?;
	let scale = scale.clamp(1, 4);
	let (w, h) = spec.size;
	if w < 320 || h < 240 || w > 4096 || h > 4096 {
		return Err(PreviewError::BadSize(w, h));
	}
	let (dw, dh) = (w * scale, h * scale);
	let font =
		FontRef::try_from_slice(FONT_BYTES).map_err(|e| PreviewError::Unreadable(e.to_string()))?;
	let mut pixmap = Pixmap::new(dw, dh).ok_or(PreviewError::BadSize(dw, dh))?;
	// The base: the desktop colour, or the wallpaper as the guest places it.
	match &spec.wallpaper {
		None => pixmap.fill(colour(c.desktop, 255)),
		Some(bytes) => {
			// A picture kept at its own size (Centre, Tile) is placed at 1x and doubled, as a larger screen
			// would show it; the others are converted straight to the larger size.
			let own_size = matches!(spec.fit, Fit::Centre | Fit::Tile);
			let placed = if own_size {
				let small = place_bytes(bytes, spec.size, spec.fit, c.desktop)?;
				image::imageops::resize(&small, dw, dh, image::imageops::FilterType::Nearest)
			} else {
				place_bytes(bytes, (dw, dh), spec.fit, c.desktop)?
			};
			let (chunks, _) = pixmap.data_mut().as_chunks_mut::<4>();
			for (to, from) in chunks.iter_mut().zip(placed.pixels()) {
				*to = [from[0], from[1], from[2], 255];
			}
		}
	}
	let mut canvas = Canvas {
		pixmap,
		scale: scale as f32,
		texts: Vec::new(),
		pasted: Vec::new(),
	};
	let size = (w as f32, h as f32);
	let stand_ins: Vec<DesktopIcon> = STAND_INS
		.iter()
		.map(|label| DesktopIcon {
			label: (*label).to_owned(),
			ico: None,
		})
		.collect();
	let icons = if spec.icons.is_empty() && !spec.hide_stock_icons {
		&stand_ins
	} else {
		&spec.icons
	};
	let rows = (((size.1 - TASKBAR_HEIGHT - 12.0) / ICON_CELL.1) as usize).max(1);
	for (index, icon) in icons.iter().take(rows).enumerate() {
		desktop_icon(
			c,
			&font,
			&mut canvas,
			index,
			&icon.label,
			icon.ico.as_deref(),
		)?;
	}
	window(c, &font, &mut canvas, size);
	taskbar(c, &font, &mut canvas, size);
	label_plate(&font, &mut canvas, size);
	let Canvas {
		pixmap,
		scale: _,
		texts,
		pasted,
	} = canvas;
	let mut image = RgbaImage::from_raw(dw, dh, pixmap.take())
		.ok_or_else(|| PreviewError::Unreadable("the canvas has the wrong size".to_owned()))?;
	for p in &pasted {
		paste(&mut image, &p.rgba, p.x, p.y, scale);
	}
	let s = scale as f32;
	for t in &texts {
		if t.shadow {
			draw_text(
				&mut image,
				&font,
				&t.text,
				t.x * s + s,
				t.baseline * s + s,
				t.px * s,
				[0, 0, 0],
			);
		}
		draw_text(
			&mut image,
			&font,
			&t.text,
			t.x * s,
			t.baseline * s,
			t.px * s,
			t.colour,
		);
	}
	Ok(image)
}

/// Encodes `image` as a PNG with fixed settings and no time or text chunks, so equal pictures give equal
/// bytes. A picture that is fully opaque is written without an alpha channel.
pub fn encode_png(image: &RgbaImage) -> Vec<u8> {
	let mut out = Vec::new();
	let encoder =
		PngEncoder::new_with_quality(&mut out, CompressionType::Best, PngFilter::Adaptive);
	let opaque = image.pixels().all(|p| p[3] == 255);
	// Writing to a Vec cannot fail.
	let _ = if opaque {
		let rgb: Vec<u8> = image
			.pixels()
			.flat_map(|Rgba([r, g, b, _])| [*r, *g, *b])
			.collect();
		encoder.write_image(&rgb, image.width(), image.height(), ExtendedColorType::Rgb8)
	} else {
		encoder.write_image(
			image.as_raw(),
			image.width(),
			image.height(),
			ExtendedColorType::Rgba8,
		)
	};
	out
}
