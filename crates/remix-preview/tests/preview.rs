// Tests for the preview crate: goldens, wallpaper conversion, BMP format and icon frames.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Goldens, wallpaper conversion, BMP format and icon frames.

use std::path::PathBuf;

use image::codecs::bmp::BmpEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder, ImageFormat, Rgb, RgbImage};
use remix_preview::{
	DesktopIcon, DesktopSpec, Fit, WALLPAPER_EXTENSIONS, convert_wallpaper, convert_wallpaper_on,
	crop_rect, encode_png, ico_frames, image_to_png, render_desktop, scheme_colours, scheme_ids,
};

const RED: [u8; 3] = [200, 30, 30];
const GREEN: [u8; 3] = [30, 200, 30];
const BLUE: [u8; 3] = [30, 30, 200];
const YELLOW: [u8; 3] = [220, 220, 30];
const MAGENTA: [u8; 3] = [255, 0, 255];
const CYAN: [u8; 3] = [0, 255, 255];
const BARS: [u8; 3] = [9, 14, 42];

fn png_of(image: &RgbImage) -> Vec<u8> {
	let mut out = Vec::new();
	PngEncoder::new(&mut out)
		.write_image(
			image.as_raw(),
			image.width(),
			image.height(),
			ExtendedColorType::Rgb8,
		)
		.unwrap();
	out
}

fn bmp_pixels(bmp: &[u8]) -> RgbImage {
	image::load_from_memory_with_format(bmp, ImageFormat::Bmp)
		.unwrap()
		.into_rgb8()
}

/// A picture of four solid quarters with a four-pixel magenta strip on the left and a cyan one on the right.
fn quarters(w: u32, h: u32) -> RgbImage {
	RgbImage::from_fn(w, h, |x, y| {
		let rgb = if x < 4 {
			MAGENTA
		} else if x >= w - 4 {
			CYAN
		} else {
			match (x < w / 2, y < h / 2) {
				(true, true) => RED,
				(false, true) => GREEN,
				(true, false) => BLUE,
				(false, false) => YELLOW,
			}
		};
		Rgb(rgb)
	})
}

/// True when each channel of `a` is within 40 of `b`: resampling blends at edges.
fn near(a: [u8; 3], b: [u8; 3]) -> bool {
	a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 40)
}

fn px(img: &RgbImage, x: u32, y: u32) -> [u8; 3] {
	img.get_pixel(x, y).0
}

// ---- Fill's crop ----

#[test]
fn fill_crop_is_the_centre_crop_to_the_target_aspect() {
	// The rule, written out: keep the whole of the shorter side and the middle of the longer.
	let cases = [
		((4000, 3000), (0, 0, 4000, 3000)),
		((1920, 1080), (240, 0, 1440, 1080)),
		((800, 1200), (0, 300, 800, 600)),
		((1024, 768), (0, 0, 1024, 768)),
	];
	for (src, expected) in cases {
		assert_eq!(crop_rect(src, (1024, 768)), expected, "{src:?}");
		let (_, _, w, h) = expected;
		assert_eq!(w * 768, h * 1024, "{src:?} keeps 4:3");
	}
}

#[test]
fn a_picture_already_the_target_size_is_not_resampled() {
	let img = RgbImage::from_fn(1024, 768, |x, y| {
		Rgb([
			(x * 7 % 256) as u8,
			(y * 13 % 256) as u8,
			((x ^ y) % 256) as u8,
		])
	});
	let converted = convert_wallpaper(&png_of(&img), (1024, 768), Fit::Fill).unwrap();
	let mut direct = Vec::new();
	BmpEncoder::new(&mut direct)
		.write_image(img.as_raw(), 1024, 768, ExtendedColorType::Rgb8)
		.unwrap();
	assert_eq!(converted, direct);
}

#[test]
fn fill_of_a_wide_picture_drops_the_edges() {
	let out = bmp_pixels(&convert_wallpaper(&png_of(&quarters(16, 8)), (8, 8), Fit::Fill).unwrap());
	assert_eq!(out.dimensions(), (8, 8));
	// The crop is columns 4..12, so the magenta and cyan strips are gone and nothing is resampled.
	assert_eq!(
		[
			px(&out, 0, 0),
			px(&out, 7, 0),
			px(&out, 0, 7),
			px(&out, 7, 7)
		],
		[RED, GREEN, BLUE, YELLOW]
	);
}

// ---- The other fits ----

#[test]
fn stretch_keeps_the_whole_picture() {
	let out =
		bmp_pixels(&convert_wallpaper(&png_of(&quarters(16, 8)), (8, 8), Fit::Stretch).unwrap());
	assert!(near(px(&out, 0, 0), MAGENTA));
	assert!(near(px(&out, 7, 7), CYAN));
	assert!(near(px(&out, 2, 1), RED));
	assert!(near(px(&out, 5, 6), YELLOW));
}

#[test]
fn fit_puts_bars_in_the_given_colour() {
	let png = png_of(&quarters(16, 8));
	let out = bmp_pixels(&convert_wallpaper_on(&png, (8, 8), Fit::Fit, BARS).unwrap());
	// 16 by 8 inside 8 by 8 is 8 by 4, two rows down.
	assert_eq!(
		[
			px(&out, 0, 0),
			px(&out, 7, 1),
			px(&out, 0, 6),
			px(&out, 7, 7)
		],
		[BARS; 4]
	);
	assert!(near(px(&out, 0, 2), MAGENTA));
	assert!(near(px(&out, 7, 5), CYAN));
	assert!(near(px(&out, 2, 2), RED));
	assert!(near(px(&out, 5, 5), YELLOW));
	let plain = bmp_pixels(&convert_wallpaper(&png, (8, 8), Fit::Fit).unwrap());
	assert_eq!(px(&plain, 0, 0), [0, 0, 0]);
}

#[test]
fn centre_keeps_the_size_and_crops_a_larger_picture() {
	let small = RgbImage::from_fn(4, 2, |x, _| Rgb(if x < 2 { RED } else { GREEN }));
	let out =
		bmp_pixels(&convert_wallpaper_on(&png_of(&small), (8, 8), Fit::Centre, BARS).unwrap());
	// Offset (2, 3).
	assert_eq!(px(&out, 0, 0), BARS);
	assert!(near(px(&out, 2, 3), RED));
	assert_eq!(px(&out, 5, 4), GREEN);
	assert_eq!(px(&out, 6, 3), BARS);
	assert_eq!(px(&out, 2, 5), BARS);
	let big =
		bmp_pixels(&convert_wallpaper(&png_of(&quarters(16, 8)), (8, 8), Fit::Centre).unwrap());
	assert_eq!(
		[
			px(&big, 0, 0),
			px(&big, 7, 0),
			px(&big, 0, 7),
			px(&big, 7, 7)
		],
		[RED, GREEN, BLUE, YELLOW]
	);
}

#[test]
fn tile_repeats_from_the_top_left() {
	let tile = RgbImage::from_fn(4, 2, |x, y| Rgb([x as u8 * 50, y as u8 * 100, 7]));
	let out = bmp_pixels(&convert_wallpaper(&png_of(&tile), (8, 8), Fit::Tile).unwrap());
	for (x, y) in [(0, 0), (3, 1), (4, 0), (7, 7), (5, 6), (2, 3)] {
		assert_eq!(px(&out, x, y), px(&tile, x % 4, y % 2), "({x}, {y})");
	}
}

#[test]
fn transparency_shows_the_background() {
	let mut rgba = image::RgbaImage::new(2, 2);
	rgba.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
	let mut png = Vec::new();
	PngEncoder::new(&mut png)
		.write_image(rgba.as_raw(), 2, 2, ExtendedColorType::Rgba8)
		.unwrap();
	let out = bmp_pixels(&convert_wallpaper_on(&png, (2, 2), Fit::Stretch, BARS).unwrap());
	assert_eq!(px(&out, 0, 0), [255, 0, 0]);
	assert_eq!(px(&out, 1, 1), BARS);
}

#[test]
fn jpeg_and_bmp_sources_are_read() {
	let img = quarters(32, 24);
	let mut jpeg = Vec::new();
	JpegEncoder::new_with_quality(&mut jpeg, 95)
		.write_image(img.as_raw(), 32, 24, ExtendedColorType::Rgb8)
		.unwrap();
	assert_eq!(
		bmp_pixels(&convert_wallpaper(&jpeg, (16, 12), Fit::Stretch).unwrap()).dimensions(),
		(16, 12)
	);
	let bmp = convert_wallpaper(&png_of(&img), (32, 24), Fit::Stretch).unwrap();
	assert_eq!(convert_wallpaper(&bmp, (32, 24), Fit::Fill).unwrap(), bmp);
}

#[test]
fn a_stored_wallpaper_is_shown_as_a_png_of_the_same_pixels() {
	let img = quarters(32, 24);
	let bmp = convert_wallpaper(&png_of(&img), (32, 24), Fit::Stretch).unwrap();
	let png = image_to_png(&bmp).unwrap();
	assert_eq!(png, image_to_png(&bmp).unwrap(), "deterministic");
	let back = image::load_from_memory_with_format(&png, ImageFormat::Png)
		.unwrap()
		.into_rgb8();
	assert_eq!(back, bmp_pixels(&bmp));
	assert_eq!(
		image_to_png(b"not a picture").unwrap_err().code(),
		"image.unreadable"
	);
}

#[test]
fn rubbish_is_unreadable_not_a_panic() {
	for bytes in [&b""[..], b"not a picture", &png_of(&quarters(8, 8))[..20]] {
		let err = convert_wallpaper(bytes, (8, 8), Fit::Fill).unwrap_err();
		assert_eq!(err.code(), "image.unreadable");
	}
}

// ---- The BMP's format ----

#[test]
fn the_bmp_is_24_bit_bottom_up_with_padded_rows() {
	let img = RgbImage::from_fn(5, 3, |x, y| Rgb([x as u8 * 40 + 1, y as u8 * 70 + 2, 3]));
	let bmp = convert_wallpaper(&png_of(&img), (5, 3), Fit::Stretch).unwrap();
	let u16_at = |at: usize| u16::from_le_bytes([bmp[at], bmp[at + 1]]);
	let u32_at = |at: usize| u32::from_le_bytes([bmp[at], bmp[at + 1], bmp[at + 2], bmp[at + 3]]);
	let i32_at = |at: usize| u32_at(at) as i32;
	let stride = (5 * 3usize).next_multiple_of(4);
	assert_eq!(&bmp[..2], b"BM");
	assert_eq!(u32_at(2) as usize, bmp.len());
	assert_eq!(u32_at(10), 54);
	assert_eq!(u32_at(14), 40);
	assert_eq!(i32_at(18), 5);
	assert_eq!(i32_at(22), 3, "a positive height is bottom-up");
	assert_eq!(u16_at(26), 1);
	assert_eq!(u16_at(28), 24);
	assert_eq!(u32_at(30), 0, "no compression");
	assert_eq!(bmp.len(), 54 + stride * 3);
	// The first stored row is the picture's bottom row, as blue, green, red.
	assert_eq!(
		&bmp[54..57],
		&[3, img.get_pixel(0, 2)[1], img.get_pixel(0, 2)[0]]
	);
	assert_eq!(
		&bmp[54 + stride..54 + stride + 3],
		&[3, img.get_pixel(0, 1)[1], img.get_pixel(0, 1)[0]]
	);
	assert!(
		bmp[54 + 15..54 + stride].iter().all(|b| *b == 0),
		"padding is zero"
	);
	assert_eq!(bmp_pixels(&bmp), img);
}

// ---- Icons ----

fn dib(side: u32, bits: u16, rgb: [u8; 3]) -> Vec<u8> {
	let mut out = Vec::new();
	out.extend_from_slice(&40u32.to_le_bytes());
	out.extend_from_slice(&side.to_le_bytes());
	out.extend_from_slice(&(side * 2).to_le_bytes());
	out.extend_from_slice(&1u16.to_le_bytes());
	out.extend_from_slice(&bits.to_le_bytes());
	out.extend_from_slice(&[0; 24]);
	let pixel_bytes = (bits / 8) as usize;
	let stride = (side as usize * pixel_bytes).next_multiple_of(4);
	for _ in 0..side {
		let mut row = Vec::new();
		for _ in 0..side {
			row.extend_from_slice(&[rgb[2], rgb[1], rgb[0]]);
			if pixel_bytes == 4 {
				row.push(255);
			}
		}
		row.resize(stride, 0);
		out.extend_from_slice(&row);
	}
	out.extend(std::iter::repeat_n(
		0u8,
		(side as usize).div_ceil(32) * 4 * side as usize,
	));
	out
}

fn png_frame(side: u32, rgb: [u8; 3]) -> Vec<u8> {
	png_of(&RgbImage::from_pixel(side, side, Rgb(rgb)))
}

/// Builds an `.ico` from `(side, bits, data)` entries.
fn ico_of(entries: &[(u32, u16, Vec<u8>)]) -> Vec<u8> {
	let mut out = vec![0, 0, 1, 0];
	out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
	let mut offset = 6 + 16 * entries.len();
	for (side, bits, data) in entries {
		out.extend_from_slice(&[*side as u8, *side as u8, 0, 0, 1, 0]);
		out.extend_from_slice(&bits.to_le_bytes());
		out.extend_from_slice(&(data.len() as u32).to_le_bytes());
		out.extend_from_slice(&(offset as u32).to_le_bytes());
		offset += data.len();
	}
	for (_, _, data) in entries {
		out.extend_from_slice(data);
	}
	out
}

fn fixture_ico() -> Vec<u8> {
	ico_of(&[
		(16, 32, dib(16, 32, RED)),
		(32, 24, dib(32, 24, BLUE)),
		(32, 32, png_frame(32, GREEN)),
		(48, 32, dib(48, 32, YELLOW)),
	])
}

#[test]
fn an_ico_gives_the_32_and_16_frames_at_the_best_depth() {
	let frames = ico_frames(&fixture_ico()).unwrap();
	assert_eq!(frames.iter().map(|f| f.size).collect::<Vec<_>>(), [32, 16]);
	// 32: the 32-bit PNG frame beats the 24-bit BMP one. 16: the BMP frame.
	assert_eq!(frames[0].rgba.dimensions(), (32, 32));
	assert_eq!(frames[0].rgba.get_pixel(5, 5).0, [30, 200, 30, 255]);
	assert_eq!(frames[1].rgba.dimensions(), (16, 16));
	assert_eq!(frames[1].rgba.get_pixel(5, 5).0, [200, 30, 30, 255]);
}

#[test]
fn a_missing_size_is_scaled_from_the_next_larger_frame() {
	let frames = ico_frames(&ico_of(&[(48, 32, dib(48, 32, YELLOW))])).unwrap();
	assert_eq!(frames[0].rgba.dimensions(), (32, 32));
	assert_eq!(frames[1].rgba.dimensions(), (16, 16));
	assert_eq!(frames[1].rgba.get_pixel(8, 8).0, [220, 220, 30, 255]);
}

#[test]
fn a_truncated_or_wrong_ico_is_unreadable() {
	let whole = fixture_ico();
	for len in [0, 3, 5, 6, 20, 70, whole.len() - 1] {
		let err = ico_frames(&whole[..len]).unwrap_err();
		assert_eq!(err.code(), "image.unreadable", "{len} bytes");
	}
	assert!(ico_frames(b"MZ not an icon at all, really").is_err());
	assert!(
		ico_frames(&ico_of(&[(16, 32, dib(16, 32, RED))])).is_err(),
		"nothing for 32 and nothing larger"
	);
}

// ---- Goldens ----

fn golden_check(name: &str, bytes: &[u8]) {
	let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
		.join("tests/golden")
		.join(name);
	if std::env::var_os("RMX_UPDATE_GOLDEN").is_some() {
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, bytes).unwrap();
		return;
	}
	let want = std::fs::read(&path)
		.unwrap_or_else(|_| panic!("{name} is missing; run with RMX_UPDATE_GOLDEN=1"));
	assert!(
		want == bytes,
		"{name} differs from its golden; run with RMX_UPDATE_GOLDEN=1 and look at the change"
	);
}

/// A deterministic 1600 by 900 wallpaper of diagonal bands.
fn wallpaper() -> Vec<u8> {
	let bands = [[24, 40, 90], [90, 50, 120], [200, 90, 80], [250, 190, 110]];
	png_of(&RgbImage::from_fn(1600, 900, |x, y| {
		Rgb(bands[(((x + y) / 120) % 4) as usize])
	}))
}

fn spec(scheme: &str, with_wallpaper: bool) -> DesktopSpec {
	DesktopSpec {
		scheme: scheme.to_owned(),
		size: (1024, 768),
		wallpaper: with_wallpaper.then(wallpaper),
		fit: Fit::Fill,
		icons: vec![
			DesktopIcon {
				label: "Notes".to_owned(),
				ico: Some(fixture_ico()),
			},
			DesktopIcon {
				label: "Photos and a rather long label".to_owned(),
				ico: None,
			},
		],
		hide_stock_icons: false,
	}
}

#[test]
fn the_mock_matches_its_goldens() {
	for scheme in ["dusk", "ember-light"] {
		for (with, tag) in [(false, "plain"), (true, "wallpaper")] {
			for scale in [1, 2] {
				let image = render_desktop(&spec(scheme, with), scale).unwrap();
				assert_eq!(image.dimensions(), (1024 * scale, 768 * scale));
				golden_check(&format!("{scheme}-{tag}@{scale}x.png"), &encode_png(&image));
			}
		}
	}
}

#[test]
fn rendering_is_repeatable_and_png_has_no_time_chunk() {
	let a = encode_png(&render_desktop(&spec("graphite", true), 1).unwrap());
	let b = encode_png(&render_desktop(&spec("graphite", true), 1).unwrap());
	assert_eq!(a, b);
	assert!(!a.windows(4).any(|w| w == b"tIME"));
	assert!(!a.windows(4).any(|w| w == b"tEXt"));
}

#[test]
fn every_scheme_renders_and_unknown_ones_are_refused() {
	for id in scheme_ids() {
		let mut s = spec(id, false);
		s.icons.clear();
		let image = render_desktop(&s, 1).unwrap();
		// The desktop colour shows at the left edge, under the first icon's column.
		let want = scheme_colours(id).unwrap().desktop;
		assert_eq!(image.get_pixel(2, 400).0[..3], want, "{id}");
	}
	let mut s = spec("plum", false);
	s.icons.clear();
	assert_eq!(render_desktop(&s, 1).unwrap_err().code(), "key.invalid");
}

#[test]
fn hiding_the_stock_icons_draws_an_empty_desktop_not_the_stand_ins() {
	let mut shown = spec("dusk", false);
	shown.icons.clear();
	let mut hidden = shown.clone();
	hidden.hide_stock_icons = true;
	let with = render_desktop(&shown, 1).unwrap();
	let without = render_desktop(&hidden, 1).unwrap();
	assert_ne!(with.as_raw(), without.as_raw(), "the stand-ins go");
	// The first icon's cell holds the desktop colour alone once the stand-ins are hidden.
	let want = scheme_colours("dusk").unwrap().desktop;
	for (x, y) in [(10, 10), (30, 30), (40, 60), (30, 110)] {
		assert_eq!(without.get_pixel(x, y).0[..3], want, "({x}, {y})");
	}
	// The user's own icons stay.
	hidden.icons = spec("dusk", false).icons;
	let own = render_desktop(&hidden, 1).unwrap();
	assert_ne!(own.as_raw(), without.as_raw());
}

// ---- Budget ----

/// 4000 by 3000 JPEG to a 1024 by 768 BMP in under 2 s. Run with
/// `cargo test --release -p remix-preview -- --ignored budget` under `/usr/bin/time -v` for the memory.
#[test]
#[ignore = "a release-mode budget check"]
fn budget_a_4000_by_3000_jpeg_converts_quickly() {
	let img = RgbImage::from_fn(4000, 3000, |x, y| {
		let n = (x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503)) >> 24;
		Rgb([
			(x / 16) as u8,
			(y / 12) as u8,
			(n % 64) as u8 + ((x + y) / 64 % 128) as u8,
		])
	});
	let mut jpeg = Vec::new();
	JpegEncoder::new_with_quality(&mut jpeg, 85)
		.write_image(img.as_raw(), 4000, 3000, ExtendedColorType::Rgb8)
		.unwrap();
	drop(img);
	let start = std::time::Instant::now();
	let bmp = convert_wallpaper(&jpeg, (1024, 768), Fit::Fill).unwrap();
	let took = start.elapsed();
	eprintln!(
		"BUDGET: {} byte JPEG to {} byte BMP in {took:?}",
		jpeg.len(),
		bmp.len()
	);
	assert!(took.as_secs_f64() < 2.0, "{took:?}");
}

#[test]
fn the_listed_wallpaper_extensions_are_the_formats_that_convert() {
	let picture = quarters(8, 6);
	for extension in WALLPAPER_EXTENSIONS {
		let format = ImageFormat::from_extension(extension).expect("a known extension");
		let mut bytes = Vec::new();
		picture
			.write_to(&mut std::io::Cursor::new(&mut bytes), format)
			.expect("encodes");
		assert!(
			convert_wallpaper(&bytes, (16, 12), Fit::Stretch).is_ok(),
			"{extension} should convert"
		);
	}
	// What the front ends must not offer: a picture the converter cannot read.
	for extension in ["gif", "webp", "tiff", "svg"] {
		assert!(!WALLPAPER_EXTENSIONS.contains(&extension));
	}
	assert!(convert_wallpaper(b"GIF89a....", (16, 12), Fit::Stretch).is_err());
}
