// The menus with their icons: every menu of the bar and the app menu, light and dark, at 200% text and mirrored.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Every item of the menu bar and the app menu carries an icon (RMX-350). The open menus are goldens in
//! `tests/golden/menu-icons/`; the accessible names are checked to be the labels alone.

mod common;

use common::{app, assert_shown, fixture_named, locale_turn, make_remix, shown, shown_sized};
use lintel_core::appearance::Appearance;
use lintel_core::event::Event;
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use remix_app::app::{Msg, RemixBuilder, Screen};

fn open_app(name: &str) -> RemixBuilder {
	let fixture = fixture_named(name);
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	app(Some(&folder), Screen::Appearance)
}

fn with_bar(ui: &mut Harness<RemixBuilder>) {
	ui.dispatch(Msg::MenuBar(true));
}

fn large_text(ui: &mut Harness<RemixBuilder>) {
	ui.event(Event::Appearance(Appearance {
		text_scale: 2.0,
		..Appearance::default()
	}));
	ui.pump();
}

#[test]
fn every_menu_of_the_bar_shows_its_icons() {
	let _turn = locale_turn();
	for menu in ["File", "Edit", "View", "Build", "Help"] {
		let mut ui = shown(
			open_app(&format!("menu_icons_bar_{menu}")),
			ThemeId::AfterglowLight,
			"en-CA",
		);
		with_bar(&mut ui);
		ui.click_named(menu);
		assert_shown(
			&mut ui,
			&format!("menu-icons/{}-light", menu.to_lowercase()),
			&[1.0, 2.0],
		);
	}
}

#[test]
fn the_open_recent_submenu_has_its_own_icon_and_the_file_menu_keeps_its_labels_in_line() {
	let _turn = locale_turn();
	let mut ui = shown(
		open_app("menu_icons_recent"),
		ThemeId::AfterglowDark,
		"en-CA",
	);
	with_bar(&mut ui);
	ui.click_named("File");
	ui.hover_named("Open recent");
	assert_shown(&mut ui, "menu-icons/file-dark", &[1.0, 2.0]);
}

#[test]
fn the_app_menu_shows_its_icons_in_light_and_dark() {
	let _turn = locale_turn();
	for (suffix, theme) in [
		("light", ThemeId::AfterglowLight),
		("dark", ThemeId::AfterglowDark),
	] {
		let mut ui = shown(open_app("menu_icons_app"), theme, "en-CA");
		ui.click_named("Menu");
		assert_shown(&mut ui, &format!("menu-icons/app-{suffix}"), &[1.0, 2.0]);
	}
}

#[test]
fn the_app_menu_at_200_percent_text() {
	let _turn = locale_turn();
	// The app's own choice matches the theme the window is drawn in, because the first appearance report asks the window
	// for the app's choice.
	let mut ui = shown_sized(
		open_app("menu_icons_large").with_theme_choice(remix_app::config::ThemeChoice::Light),
		ThemeId::AfterglowLight,
		"en-CA",
		1920.0,
		1000.0,
	);
	large_text(&mut ui);
	ui.click_named("Menu");
	assert_shown(&mut ui, "menu-icons/app-large-text", &[1.0]);
}

#[test]
fn the_app_menu_mirrors_in_a_right_to_left_locale() {
	let _turn = locale_turn();
	let mut ui = shown(open_app("menu_icons_ar"), ThemeId::Afterglow, "ar-XB");
	// The pseudo-locale wraps each name in right-to-left embedding marks.
	ui.click_named("\u{202b}Menu\u{202c}");
	assert_shown(&mut ui, "menu-icons/app-ar", &[1.0]);
}

#[test]
fn the_icons_leave_the_accessible_names_alone() {
	let _turn = locale_turn();
	let mut ui = shown(open_app("menu_icons_names"), ThemeId::Afterglow, "en-CA");
	ui.click_named("Menu");
	let text = ui.a11y_text();
	for name in [
		"Preferences…",
		"Keyboard shortcuts",
		"About Remix Builder",
		"Quit",
		"Show menu bar",
	] {
		assert!(
			text.lines()
				.any(|line| line.contains(&format!("name=\"{name}\"")) && line.contains("MenuItem")),
			"{name}: {text}"
		);
	}
}
