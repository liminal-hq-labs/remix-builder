// `remix preview` and the wallpaper conversion of `remix add wallpaper`, through the binary.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix preview` on a folder made by `remix init`, and `add wallpaper` with each picture kind.

mod common;

use std::path::Path;

use common::World;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder, Rgb, RgbImage};
use serde_json::Value;

fn init(world: &World) {
	world.ok(&[
		"init",
		"sunset",
		"--pattern",
		"dark",
		"--base-iso",
		world.iso.to_str().unwrap(),
	]);
}

fn picture(path: &Path, width: u32, height: u32, rgb: [u8; 3]) {
	RgbImage::from_pixel(width, height, Rgb(rgb))
		.save(path)
		.unwrap();
}

/// An `.ico` with a 32 px and a 16 px PNG frame.
fn ico(path: &Path) {
	let frame = |side: u32| {
		let mut png = Vec::new();
		PngEncoder::new(&mut png)
			.write_image(
				&RgbImage::from_pixel(side, side, Rgb([20, 160, 90])).into_raw(),
				side,
				side,
				ExtendedColorType::Rgb8,
			)
			.unwrap();
		png
	};
	let frames = [(32u32, frame(32)), (16, frame(16))];
	let mut bytes = vec![0, 0, 1, 0, frames.len() as u8, 0];
	let mut offset = 6 + 16 * frames.len() as u32;
	for (side, png) in &frames {
		bytes.extend([*side as u8, *side as u8, 0, 0, 1, 0, 32, 0]);
		bytes.extend((png.len() as u32).to_le_bytes());
		bytes.extend(offset.to_le_bytes());
		offset += png.len() as u32;
	}
	for (_, png) in &frames {
		bytes.extend(png);
	}
	std::fs::write(path, bytes).unwrap();
}

fn size_of_png(path: &Path) -> (u32, u32) {
	image::image_dimensions(path).unwrap()
}

#[test]
fn preview_writes_the_desktop_each_wallpaper_and_each_icon() {
	let world = World::new();
	init(&world);
	let lake = world.root.join("lake.jpg");
	picture(&lake, 400, 300, [30, 90, 200]);
	let notepad = world.root.join("notepad.ico");
	ico(&notepad);
	world.ok(&[
		"--dir",
		"sunset",
		"add",
		"wallpaper",
		lake.to_str().unwrap(),
		"--name",
		"Lake",
		"--default",
	]);
	world.ok(&[
		"--dir",
		"sunset",
		"add",
		"shortcut",
		"Notepad",
		"C:\\NOTEPAD.EXE",
		"--icon",
		notepad.to_str().unwrap(),
	]);
	let data = world.ok(&["--dir", "sunset", "preview"]);
	let out = world.root.join("sunset/out-preview");
	assert_eq!(data["out"], out.to_str().unwrap());
	let files = data["files"].as_array().unwrap();
	let paths: Vec<&str> = files
		.iter()
		.map(|file| file["path"].as_str().unwrap())
		.collect();
	assert_eq!(
		paths,
		[
			"desktop@1x.png",
			"desktop@2x.png",
			"wallpaper-Lake.png",
			"icon-Notepad-32.png",
			"icon-Notepad-16.png"
		]
	);
	assert_eq!(files[0]["kind"], "desktop");
	assert_eq!(
		(files[0]["width"].clone(), files[0]["height"].clone()),
		(1024.into(), 768.into())
	);
	assert_eq!(files[1]["width"], 2048);
	assert_eq!(files[3]["size"], 32);
	assert_eq!(files[3]["name"], "Notepad");
	for path in &paths {
		assert!(out.join(path).is_file(), "{path}");
	}
	assert_eq!(size_of_png(&out.join("desktop@2x.png")), (2048, 1536));
	assert_eq!(size_of_png(&out.join("wallpaper-Lake.png")), (1024, 768));
	assert_eq!(size_of_png(&out.join("icon-Notepad-16.png")), (16, 16));
	// Nothing outside out-preview/ changed, and `out/` is not made.
	assert!(!world.root.join("sunset/out").exists());
	// The same folder gives the same bytes.
	let again = world.ok(&["--dir", "sunset", "preview"]);
	assert_eq!(again["files"], data["files"]);
}

#[test]
fn the_sha256_in_the_result_is_the_file_s() {
	let world = World::new();
	init(&world);
	let out = world.root.join("pics");
	let data = world.ok(&["--dir", "sunset", "preview", "--out", out.to_str().unwrap()]);
	assert_eq!(data["out"], out.to_str().unwrap());
	let first = &data["files"][0];
	let bytes = std::fs::read(out.join(first["path"].as_str().unwrap())).unwrap();
	use sha2::{Digest, Sha256};
	assert_eq!(first["sha256"], hex::encode(Sha256::digest(bytes)));
	// A plain folder: just the two desktops.
	assert_eq!(data["files"].as_array().unwrap().len(), 2);
	// The folder is marked, so the same command may write there again; another folder with files is refused.
	assert!(out.join(".remix/owned").is_file());
	assert_eq!(
		world.ok(&["--dir", "sunset", "preview", "--out", out.to_str().unwrap()])["files"],
		data["files"]
	);
	let busy = world.root.join("busy");
	std::fs::create_dir(&busy).unwrap();
	std::fs::write(busy.join("notes.txt"), "keep").unwrap();
	world.fails(
		&[
			"--dir",
			"sunset",
			"preview",
			"--out",
			busy.to_str().unwrap(),
		],
		"folder.unsafe",
	);
	assert!(!busy.join("desktop@1x.png").exists());
}

#[test]
fn preview_refuses_a_folder_that_is_not_a_remix_and_a_protected_target() {
	let world = World::new();
	world.fails(&["--dir", "nowhere", "preview"], "folder.not-remix");
	init(&world);
	let home = world.root.join("home");
	world.fails(
		&[
			"--dir",
			"sunset",
			"preview",
			"--out",
			home.to_str().unwrap(),
		],
		"folder.unsafe",
	);
}

#[test]
fn add_wallpaper_converts_png_jpeg_and_bmp_to_a_24_bit_bmp() {
	let world = World::new();
	init(&world);
	for (name, file) in [("A", "a.png"), ("B", "b.jpg"), ("C", "c.bmp")] {
		let path = world.root.join(file);
		picture(&path, 64, 48, [10, 200, 10]);
		world.ok(&[
			"--dir",
			"sunset",
			"add",
			"wallpaper",
			path.to_str().unwrap(),
			"--name",
			name,
		]);
		let stem = file.split('.').next().unwrap();
		let bmp = std::fs::read(world.root.join(format!("sunset/wallpapers/{stem}.bmp"))).unwrap();
		assert_eq!(&bmp[..2], b"BM");
		assert_eq!(u32::from_le_bytes(bmp[18..22].try_into().unwrap()), 1024);
		assert_eq!(u32::from_le_bytes(bmp[22..26].try_into().unwrap()), 768);
		assert_eq!(u16::from_le_bytes(bmp[28..30].try_into().unwrap()), 24);
	}
	assert!(world.root.join("sunset/wallpapers/a.png").is_file());
	assert!(world.root.join("sunset/wallpapers/b.jpg").is_file());
}

#[test]
fn fit_bars_in_the_stored_bmp_match_the_preview_scheme() {
	let world = World::new();
	init(&world);
	// `wallpapers.fit` is the engine's key; the model's embedded schema still calls it
	// `settings.wallpaper_style`.
	let fit = world.run(&["--dir", "sunset", "set", "wallpapers.fit", "fit"]);
	if !fit.status.success() {
		world.ok(&["--dir", "sunset", "set", "settings.wallpaper_style", "fit"]);
	}
	let wide = world.root.join("wide.png");
	picture(&wide, 200, 50, [255, 255, 255]);
	world.ok(&[
		"--dir",
		"sunset",
		"add",
		"wallpaper",
		wide.to_str().unwrap(),
		"--name",
		"Wide",
	]);
	let bmp = std::fs::read(world.root.join("sunset/wallpapers/wide.bmp")).unwrap();
	let desktop = remix_preview::scheme_colours("graphite").unwrap().desktop;
	let offset = u32::from_le_bytes(bmp[10..14].try_into().unwrap()) as usize;
	assert_eq!([bmp[offset + 2], bmp[offset + 1], bmp[offset]], desktop);
}

#[test]
fn add_wallpaper_refuses_what_is_not_a_picture() {
	let world = World::new();
	init(&world);
	let text = world.root.join("t.jpg");
	std::fs::write(&text, "not a picture").unwrap();
	let before = common::tree(&world.root.join("sunset"));
	let error: Value = world.fails(
		&[
			"--dir",
			"sunset",
			"add",
			"wallpaper",
			text.to_str().unwrap(),
			"--name",
			"T",
		],
		"image.unreadable",
	);
	assert!(error["message"].as_str().unwrap().contains("t.jpg"));
	assert_eq!(common::tree(&world.root.join("sunset")), before);
}
