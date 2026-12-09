// Writes the review pictures for the preview: `RMX_EVIDENCE_DIR=DIR cargo test -p remix-preview -- --ignored evidence`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The review pictures for WP-RMX-8.

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder, ImageFormat, Rgb, RgbImage};
use remix_preview::{
	DesktopIcon, DesktopSpec, Fit, convert_wallpaper_on, encode_png, render_desktop,
	scheme_colours, scheme_ids,
};

/// A 1920 by 1080 sunset-like picture with a sun, so a 4:3 crop is easy to see.
fn source() -> RgbImage {
	RgbImage::from_fn(1920, 1080, |x, y| {
		let t = y as f32 / 1080.0;
		let mut rgb = [40.0 + 200.0 * t, 30.0 + 90.0 * t, 110.0 - 40.0 * t];
		let (dx, dy) = (x as f32 - 960.0, y as f32 - 640.0);
		if dx * dx + dy * dy < 160.0 * 160.0 {
			rgb = [255.0, 214.0, 120.0];
		}
		if !(240..1680).contains(&x) {
			rgb = [rgb[0] * 0.55, rgb[1] * 0.55, rgb[2] * 0.7];
		}
		Rgb([rgb[0] as u8, rgb[1] as u8, rgb[2] as u8])
	})
}

#[test]
#[ignore = "writes files for review"]
fn evidence() {
	let dir =
		std::path::PathBuf::from(std::env::var("RMX_EVIDENCE_DIR").expect("set RMX_EVIDENCE_DIR"));
	std::fs::create_dir_all(&dir).unwrap();
	let src = source();
	let mut png = Vec::new();
	PngEncoder::new(&mut png)
		.write_image(src.as_raw(), 1920, 1080, ExtendedColorType::Rgb8)
		.unwrap();
	std::fs::write(dir.join("wallpaper-source-1920x1080.png"), &png).unwrap();
	for fit in [Fit::Fill, Fit::Fit, Fit::Stretch, Fit::Centre, Fit::Tile] {
		let bmp = convert_wallpaper_on(
			&png,
			(1024, 768),
			fit,
			scheme_colours("dusk").unwrap().desktop,
		)
		.unwrap();
		let name = format!("{fit:?}").to_lowercase();
		std::fs::write(dir.join(format!("wallpaper-{name}-1024x768.bmp")), &bmp).unwrap();
		let shown = image::load_from_memory_with_format(&bmp, ImageFormat::Bmp)
			.unwrap()
			.into_rgba8();
		std::fs::write(
			dir.join(format!("wallpaper-{name}-1024x768.png")),
			encode_png(&shown),
		)
		.unwrap();
	}
	for id in scheme_ids() {
		let spec = DesktopSpec {
			scheme: id.to_owned(),
			size: (1024, 768),
			wallpaper: Some(png.clone()),
			fit: Fit::Fill,
			icons: vec![
				DesktopIcon {
					label: "My Computer".to_owned(),
					ico: None,
				},
				DesktopIcon {
					label: "Recycle Bin".to_owned(),
					ico: None,
				},
			],
			hide_stock_icons: false,
		};
		std::fs::write(
			dir.join(format!("mock-{id}@1x.png")),
			encode_png(&render_desktop(&spec, 1).unwrap()),
		)
		.unwrap();
		if id == "ember" {
			std::fs::write(
				dir.join(format!("mock-{id}@2x.png")),
				encode_png(&render_desktop(&spec, 2).unwrap()),
			)
			.unwrap();
			let plain = DesktopSpec {
				wallpaper: None,
				..spec
			};
			std::fs::write(
				dir.join(format!("mock-{id}-plain@1x.png")),
				encode_png(&render_desktop(&plain, 1).unwrap()),
			)
			.unwrap();
		}
	}
}
