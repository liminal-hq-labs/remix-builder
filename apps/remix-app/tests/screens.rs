// The frame and the screens: goldens at 100% and 200%, dark and light, and the accessibility trees.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The frame and the screens drawn headless, with goldens and accessibility trees (`tests/golden/`).

mod common;

use common::{app, assert_shown, fixture, make_remix, shown, shown_tall};
use lintel_tokens::ThemeId;
use remix_app::app::Screen;

#[test]
fn the_frame_and_start_draw_with_no_remix_open() {
	let mut ui = shown_tall(
		app(None, Screen::Start),
		ThemeId::Afterglow,
		"en-CA",
		1000.0,
	);
	assert_shown(&mut ui, "start/dark", &[1.0, 2.0]);
	let mut light = shown_tall(
		app(None, Screen::Start),
		ThemeId::AfterglowLight,
		"en-CA",
		1000.0,
	);
	assert_shown(&mut light, "start/light", &[1.0]);
}

#[test]
fn the_edit_screens_draw_with_a_remix_open() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	for (screen, name) in [
		(Screen::Appearance, "appearance"),
		(Screen::Wallpapers, "wallpapers"),
		(Screen::Apps, "apps"),
		(Screen::Trim, "trim"),
		(Screen::Branding, "branding"),
		(Screen::Licences, "licences"),
	] {
		let mut ui = shown(app(Some(&folder), screen), ThemeId::Afterglow, "en-CA");
		assert_shown(&mut ui, &format!("{name}/dark"), &[1.0]);
	}
}
