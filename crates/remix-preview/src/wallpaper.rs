// Wallpaper conversion: a picture to the 24-bit BMP the build puts on the disc.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

use std::io::Cursor;

use image::imageops::{self, FilterType};
use image::{ExtendedColorType, ImageEncoder, ImageReader, Limits, Rgb, RgbImage};

use crate::{Fit, PreviewError};

/// The file extensions, lower case, of the pictures [`convert_wallpaper_on`] reads: PNG, JPEG and BMP. A
/// chooser for a wallpaper offers exactly these.
pub const WALLPAPER_EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "bmp"];

/// The largest picture the preview will open, a side in pixels.
const MAX_SIDE: u32 = 16_384;
/// Re-encodes a PNG, JPEG or BMP as a deterministic PNG at its own size, for showing a stored wallpaper
/// (the BMP the build writes) in a viewer that does not read BMP. Transparency is flattened onto black.
pub fn image_to_png(image: &[u8]) -> Result<Vec<u8>, PreviewError> {
	let flat = decode_flat(image, [0, 0, 0])?;
	Ok(crate::encode_png(
		&image::DynamicImage::ImageRgb8(flat).into_rgba8(),
	))
}

/// The largest size the preview will make.
const MAX_TARGET: u32 = 8_192;

/// Decodes `bytes` (PNG, JPEG or BMP) and flattens any transparency onto `background`.
pub(crate) fn decode_flat(bytes: &[u8], background: [u8; 3]) -> Result<RgbImage, PreviewError> {
	let unreadable = |e: &dyn std::fmt::Display| PreviewError::Unreadable(e.to_string());
	let mut reader = ImageReader::new(Cursor::new(bytes))
		.with_guessed_format()
		.map_err(|e| unreadable(&e))?;
	let mut limits = Limits::default();
	limits.max_image_width = Some(MAX_SIDE);
	limits.max_image_height = Some(MAX_SIDE);
	limits.max_alloc = Some(768 * 1024 * 1024);
	reader.limits(limits);
	let decoded = reader.decode().map_err(|e| unreadable(&e))?;
	if !decoded.color().has_alpha() {
		return Ok(decoded.into_rgb8());
	}
	let rgba = decoded.into_rgba8();
	let mut flat = RgbImage::new(rgba.width(), rgba.height());
	for (from, to) in rgba.pixels().zip(flat.pixels_mut()) {
		let alpha = u32::from(from[3]);
		for i in 0..3 {
			let over = u32::from(from[i]) * alpha + u32::from(background[i]) * (255 - alpha);
			to[i] = ((over + 127) / 255) as u8;
		}
	}
	Ok(flat)
}

/// The rectangle `(x, y, width, height)` of a `src`-sized picture that `Fill` keeps for a `target`: the
/// centre crop to the target's aspect ratio, before it is scaled.
pub fn crop_rect(src: (u32, u32), target: (u32, u32)) -> (u32, u32, u32, u32) {
	let (sw, sh) = (u64::from(src.0), u64::from(src.1));
	let (tw, th) = (u64::from(target.0.max(1)), u64::from(target.1.max(1)));
	if sw * th > sh * tw {
		// Wider than the target: keep the full height and the centre columns.
		let w = ((sh * tw) / th).max(1);
		(((sw - w) / 2) as u32, 0, w as u32, sh as u32)
	} else {
		let h = ((sw * th) / tw).max(1);
		(0, ((sh - h) / 2) as u32, sw as u32, h as u32)
	}
}

fn resized(src: &RgbImage, w: u32, h: u32) -> RgbImage {
	if src.dimensions() == (w, h) {
		return src.clone();
	}
	imageops::resize(src, w, h, FilterType::Triangle)
}

/// Places `src` on a `target`-sized canvas by `fit`, with `background` wherever the picture does not reach.
pub(crate) fn place(src: &RgbImage, target: (u32, u32), fit: Fit, background: [u8; 3]) -> RgbImage {
	let (tw, th) = target;
	let (sw, sh) = src.dimensions();
	match fit {
		Fit::Fill => {
			let (x, y, w, h) = crop_rect((sw, sh), target);
			let view = imageops::crop_imm(src, x, y, w, h);
			if (w, h) == (tw, th) {
				view.to_image()
			} else {
				imageops::resize(&*view, tw, th, FilterType::Triangle)
			}
		}
		Fit::Stretch => resized(src, tw, th),
		Fit::Fit => {
			let mut canvas = RgbImage::from_pixel(tw, th, Rgb(background));
			let (w, h) = if u64::from(sw) * u64::from(th) > u64::from(sh) * u64::from(tw) {
				(
					tw,
					(u64::from(sh) * u64::from(tw) / u64::from(sw)).max(1) as u32,
				)
			} else {
				(
					(u64::from(sw) * u64::from(th) / u64::from(sh)).max(1) as u32,
					th,
				)
			};
			let scaled = resized(src, w, h);
			imageops::replace(
				&mut canvas,
				&scaled,
				i64::from((tw - w) / 2),
				i64::from((th - h) / 2),
			);
			canvas
		}
		Fit::Centre => {
			let mut canvas = RgbImage::from_pixel(tw, th, Rgb(background));
			let dx = (i64::from(tw) - i64::from(sw)).div_euclid(2);
			let dy = (i64::from(th) - i64::from(sh)).div_euclid(2);
			imageops::replace(&mut canvas, src, dx, dy);
			canvas
		}
		Fit::Tile => {
			let mut canvas = RgbImage::new(tw, th);
			for (x, y, pixel) in canvas.enumerate_pixels_mut() {
				*pixel = *src.get_pixel(x % sw, y % sh);
			}
			canvas
		}
	}
}

/// Decodes and places a wallpaper; the shared first half of the conversion and of the mock.
pub(crate) fn place_bytes(
	image: &[u8],
	target: (u32, u32),
	fit: Fit,
	background: [u8; 3],
) -> Result<RgbImage, PreviewError> {
	if target.0 == 0 || target.1 == 0 || target.0 > MAX_TARGET || target.1 > MAX_TARGET {
		return Err(PreviewError::BadSize(target.0, target.1));
	}
	let src = decode_flat(image, background)?;
	Ok(place(&src, target, fit, background))
}

/// The bytes of `image` as a 24-bit bottom-up BMP.
pub(crate) fn encode_bmp(image: &RgbImage) -> Vec<u8> {
	let mut out =
		Vec::with_capacity(54 + (image.width() as usize * 3 + 3) * image.height() as usize);
	// Writing to a Vec cannot fail; a size the BMP format cannot hold was refused by `MAX_TARGET`.
	let _ = image::codecs::bmp::BmpEncoder::new(&mut out).write_image(
		image.as_raw(),
		image.width(),
		image.height(),
		ExtendedColorType::Rgb8,
	);
	out
}

/// Converts a PNG, JPEG or BMP to the 24-bit BMP the build writes, at `size`, with bars (for `Fit`, and for
/// `Centre` of a smaller picture) in black. Use [`convert_wallpaper_on`] to give the bars the scheme's
/// desktop colour.
pub fn convert_wallpaper(
	image: &[u8],
	size: (u32, u32),
	fit: Fit,
) -> Result<Vec<u8>, PreviewError> {
	convert_wallpaper_on(image, size, fit, [0, 0, 0])
}

/// As [`convert_wallpaper`], with `background` (the scheme's desktop colour) wherever the picture does not
/// reach and under any transparency. A picture that is already `size` and `Fill`ed is not resampled.
pub fn convert_wallpaper_on(
	image: &[u8],
	size: (u32, u32),
	fit: Fit,
	background: [u8; 3],
) -> Result<Vec<u8>, PreviewError> {
	Ok(encode_bmp(&place_bytes(image, size, fit, background)?))
}
