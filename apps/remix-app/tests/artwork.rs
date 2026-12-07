// The artwork: the pattern cards' real desktops, the logo's place in the tree and the first-paint budget.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! What the pictures are, not how they look (the goldens show that): a card's picture is the real mock for its
//! pattern's scheme, a pattern the mock cannot draw gets the neutral placeholder, the logo is decoration, and the
//! Start screen paints within its budget. `start_first_paint_budget` prints its numbers with `--nocapture`; it fails
//! only in an optimised build (`cargo test --release`), because a debug build is not what the budget is for.

mod common;

use std::time::Instant;

use common::{app, shown_tall};
use lintel_tokens::ThemeId;
use remix_app::app::Screen;
use remix_app::art::previews::{
	CARD_PICTURE, CARD_SHOWN, forget, pattern_picture, pattern_pictures, placeholder,
};
use remix_model::Pattern;
use remix_preview::scheme_colours;

fn pixel(picture: &remix_app::widgets::image::Picture, x: u32, y: u32) -> [u8; 3] {
	let at = ((y * picture.width + x) * 4) as usize;
	let rgba = picture.rgba();
	[rgba[at], rgba[at + 1], rgba[at + 2]]
}

#[test]
fn every_pattern_gets_its_own_schemes_desktop() {
	let patterns = remix_model::patterns::all();
	let pictures = pattern_pictures(&patterns);
	assert_eq!(pictures.len(), patterns.len(), "a picture for each card");
	for (id, picture) in &pictures {
		assert_eq!((picture.width, picture.height), CARD_PICTURE, "{id}");
	}
	let by = |id: &str| {
		&pictures
			.iter()
			.find(|(name, _)| name == id)
			.unwrap_or_else(|| panic!("{id}"))
			.1
	};
	// The mock's desktop colour shows in the card's top right, away from the icons, the window and the taskbar.
	let desktop = |scheme: &str| scheme_colours(scheme).expect("a scheme").desktop;
	assert_eq!(pixel(by("dark"), 300, 40), desktop("graphite"));
	assert_eq!(pixel(by("afterglow"), 300, 40), desktop("dusk"));
	assert_eq!(pixel(by("retro"), 300, 120), desktop("dusk-light"));
	assert_ne!(by("dark"), by("afterglow"));
	assert_ne!(by("retro"), by("afterglow"));
}

#[test]
fn a_pattern_the_mock_cannot_draw_gets_no_picture_and_the_card_a_neutral_one() {
	let odd = Pattern::parse(
		"[pattern]\nid = \"odd\"\ntitle = \"Odd\"\nsummary = \"s\"\nneeds = []\n[appearance]\nscheme = \"no-such-scheme\"\n",
	)
	.expect("a pattern");
	assert!(pattern_picture(&odd).is_none());
	let neutral = placeholder();
	assert_eq!((neutral.width, neutral.height), CARD_SHOWN);
	let straight = neutral.rgba();
	let (pixels, rest) = straight.as_chunks::<4>();
	assert!(rest.is_empty());
	assert!(pixels.iter().all(|px| *px == [58, 58, 66, 255]));
}

#[test]
fn the_logo_is_decoration_and_the_start_screen_names_nothing_for_it() {
	let mut ui = shown_tall(
		app(None, Screen::Start),
		ThemeId::Afterglow,
		"en-CA",
		1000.0,
	);
	ui.pump();
	let dump = lintel_core::a11y::dump(&ui.runtime().accessibility());
	assert!(!dump.contains("Logo"), "{dump}");
	assert!(!dump.to_lowercase().contains("logo"), "{dump}");
}

#[test]
fn start_first_paint_budget() {
	forget();
	let started = Instant::now();
	let patterns = remix_model::patterns::all();
	let pictures = pattern_pictures(&patterns);
	let drawn = started.elapsed();
	let again = Instant::now();
	let _ = pattern_pictures(&patterns);
	let kept = again.elapsed();

	// The first paint as the window gets it: the cards with their placeholders (the pictures arrive as a message).
	let started = Instant::now();
	let mut ui = shown_tall(
		remix_app::RemixBuilder::new(remix_app::config::Settings::default(), false)
			.on_screen(Screen::Start),
		ThemeId::Afterglow,
		"en-CA",
		1000.0,
	);
	let _ = ui.frame(1.0);
	let placeholders = started.elapsed();

	// The same screen with the seven pictures in place, the first time and the second.
	let started = Instant::now();
	let mut ui = shown_tall(
		app(None, Screen::Start),
		ThemeId::Afterglow,
		"en-CA",
		1000.0,
	);
	let _ = ui.frame(1.0);
	let with_pictures = started.elapsed();
	let again = Instant::now();
	let _ = ui.frame(1.0);
	let second = again.elapsed();

	// The kept pictures share their pixels by scheme and fit; count each set of pixels once.
	let mut seen: Vec<*const u8> = Vec::new();
	let mut bytes = 0;
	for (_, picture) in &pictures {
		let at = picture.image().pixels.as_ptr();
		if !seen.contains(&at) {
			seen.push(at);
			bytes += picture.bytes();
		}
	}
	// The labelled preview on S2: the full 1024 by 768 mock at 420 wide, averaged down by Lintel on the first frame.
	let folder_fixture = common::fixture_named("start_first_paint_budget");
	let folder = common::make_remix(&folder_fixture, "quill-style", "Sunset");
	let mut ui = shown_tall(
		app(Some(&folder), Screen::Appearance),
		ThemeId::Afterglow,
		"en-CA",
		1000.0,
	);
	let started = Instant::now();
	let _ = ui.frame(1.0);
	let appearance = started.elapsed();
	let again = Instant::now();
	let _ = ui.frame(1.0);
	let appearance_again = again.elapsed();
	let full = remix_app::preview::draw(&remix_preview::DesktopSpec::default()).expect("a preview");
	println!(
		"start: pictures drawn cold {drawn:?} ({} cards, {} kept), kept {kept:?}; first paint with placeholders {placeholders:?}; \
		 first paint with the pictures {with_pictures:?}, repaint {second:?}; kept picture bytes {bytes} in {} sets; \
		 appearance first paint {appearance:?}, repaint {appearance_again:?}; one full preview is {} bytes",
		patterns.len(),
		pictures.len(),
		seen.len(),
		full.bytes(),
	);
	if !cfg!(debug_assertions) {
		assert!(
			placeholders.as_millis() < 150,
			"first paint {placeholders:?}"
		);
		assert!(
			with_pictures.as_millis() < 150,
			"with pictures {with_pictures:?}"
		);
	}
}
