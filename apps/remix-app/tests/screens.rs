// The frame and the screens: goldens at 100% and 200%, dark and light, the pseudo-locales and the accessibility trees.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The frame and the screens drawn headless, with goldens and accessibility trees (`tests/golden/`).

mod common;

use std::path::PathBuf;

use common::{Fixture, app, assert_shown, bmp, fixture_named, make_remix, shown, shown_tall};
use lintel_tokens::ThemeId;
use remix_app::app::Screen;
use remix_app::session::Session;

/// A remix with a pattern's files, a wallpaper of the person's own, a component, a shortcut and a program at logon.
fn showcase(fixture: &Fixture) -> PathBuf {
	let folder = make_remix(fixture, "quill-style", "Sunset");
	let mut session = Session::open(&folder).unwrap();
	let picture = fixture.dir.path().join("Lake.bmp");
	std::fs::write(&picture, bmp(64, 48, [30, 110, 170])).unwrap();
	session
		.add_wallpaper(&picture, &bmp(64, 48, [30, 110, 170]), "Lake", None, true)
		.unwrap();
	session.set("remix.author", "Scott Morris").unwrap();
	folder
}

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
	assert_shown(&mut light, "start/light", &[1.0, 2.0]);
}

#[test]
fn the_edit_screens_draw_dark_and_light_at_both_scales() {
	let fixture = fixture_named("the_edit_screens_draw_dark_and_light_at_both_scales");
	let folder = showcase(&fixture);
	for (screen, name) in [
		(Screen::Appearance, "appearance"),
		(Screen::Wallpapers, "wallpapers"),
		(Screen::Apps, "apps"),
		(Screen::Trim, "trim"),
		(Screen::Branding, "branding"),
	] {
		for (theme, tone) in [
			(ThemeId::Afterglow, "dark"),
			(ThemeId::AfterglowLight, "light"),
		] {
			let mut ui = shown_tall(app(Some(&folder), screen), theme, "en-CA", 900.0);
			assert_shown(&mut ui, &format!("{name}/{tone}"), &[1.0, 2.0]);
		}
	}
}

#[test]
fn the_apps_tabs_draw() {
	let fixture = fixture_named("the_apps_tabs_draw");
	let folder = showcase(&fixture);
	for (tab, name) in [(1, "shortcuts"), (2, "startup"), (3, "components")] {
		let mut ui = shown(
			app(Some(&folder), Screen::Apps),
			ThemeId::Afterglow,
			"en-CA",
		);
		ui.dispatch(remix_app::Msg::AppsTab(tab));
		assert_shown(&mut ui, &format!("apps/{name}"), &[1.0]);
	}
}

#[test]
fn the_placeholders_say_they_are_not_built_yet() {
	let fixture = fixture_named("the_placeholders_say_they_are_not_built_yet");
	let folder = showcase(&fixture);
	for (screen, name) in [
		(Screen::Licences, "licences"),
		(Screen::Build, "build"),
		(Screen::Result, "result"),
	] {
		let mut ui = shown(app(Some(&folder), screen), ThemeId::Afterglow, "en-CA");
		assert!(ui.a11y_text().contains("Built in WP-RMX-11"));
		assert_shown(&mut ui, &format!("{name}/dark"), &[1.0]);
	}
}

#[test]
fn a_screen_with_no_remix_open_says_so_and_offers_start() {
	for screen in [
		Screen::Appearance,
		Screen::Wallpapers,
		Screen::Apps,
		Screen::Trim,
		Screen::Branding,
	] {
		let mut ui = shown(app(None, screen), ThemeId::Afterglow, "en-CA");
		let text = ui.a11y_text();
		assert!(text.contains("No remix is open"), "{text}");
		assert!(text.contains("Go to Start"));
	}
}

#[test]
fn the_screens_draw_in_the_pseudo_locales() {
	let fixture = fixture_named("the_screens_draw_in_the_pseudo_locales");
	let folder = showcase(&fixture);
	for (locale, tag) in [("en-XA", "en-xa"), ("ar-XB", "ar-xb")] {
		for (screen, name) in [
			(Screen::Start, "start"),
			(Screen::Appearance, "appearance"),
			(Screen::Branding, "branding"),
			(Screen::Apps, "apps"),
		] {
			let mut ui = shown_tall(
				app(Some(&folder), screen),
				ThemeId::Afterglow,
				locale,
				900.0,
			);
			assert_shown(&mut ui, &format!("{name}/{tag}"), &[1.0]);
		}
	}
	remix_app::i18n::set_locale("en-CA");
}
