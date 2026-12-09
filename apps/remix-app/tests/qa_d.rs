// The layout and minor fixes of the fourth QA batch: scroll position, the check button, the Declare buttons, the folder field, an empty title.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! QA-15 (a page opens at its top), QA-16 (the shortcuts window's lines scroll above its OK button), QA-18 (the error mark is a
//! plain ×), QA-21 (the Add licence buttons are short and named for their file), QA-23 (the labels on Start at logon),
//! QA-25 (the folder field's label, placeholder and default), QA-27 (an empty title is refused) and QA-28 (no Check button while
//! a check runs). The wide-window drawings are the other goldens; the small ones are `small_windows.rs`.

mod common;

use common::{
	app, assert_shown, fixture_named, labels_saying, locale_turn, make_remix, shown, shown_sized,
};
use lintel_core::app::App;
use lintel_core::event::{Key, Modifiers};
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use remix_app::app::{Msg, RemixBuilder, Screen};
use remix_app::session::Session;

fn names<A: App>(ui: &mut Harness<A>) -> Vec<String> {
	ui.names()
}

#[test]
fn no_check_button_shows_while_a_check_runs() {
	let _turn = locale_turn();
	let fixture = fixture_named("no_check_button_shows_while_a_check_runs");
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut running = shown(
		app(Some(&folder), Screen::Build).with_check_running(),
		ThemeId::Afterglow,
		"en-CA",
	);
	assert_eq!(
		labels_saying(&mut running, "Checking this computer and the remix…"),
		1,
		"it says it is checking"
	);
	let found = names(&mut running);
	assert!(
		!found.iter().any(|name| name == "Check"),
		"and offers nothing to press: {found:?}"
	);
	assert_shown(&mut running, "build/checking", &[1.0]);
	let mut idle = shown(
		app(Some(&folder), Screen::Build),
		ThemeId::Afterglow,
		"en-CA",
	);
	let found = names(&mut idle);
	assert!(
		found.iter().any(|name| name == "Check"),
		"with nothing checked the button is there: {found:?}"
	);
}

#[test]
fn a_page_opens_at_its_top_after_another_was_scrolled() {
	let _turn = locale_turn();
	let fixture = fixture_named("a_page_opens_at_its_top_after_another_was_scrolled");
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = shown_sized(
		app(Some(&folder), Screen::Trim),
		ThemeId::Afterglow,
		"en-CA",
		900.0,
		600.0,
	);
	ui.wheel(500.0, 300.0, 0.0, 900.0);
	ui.press(Key::End);
	let scrolled = ui.rect_named("What to install");
	assert!(scrolled.y0 < 0.0, "the trim page scrolled: {scrolled:?}");
	ui.dispatch(Msg::Go(Screen::Branding));
	let heading = ui.rect_named("Boot and branding");
	assert!(
		heading.y0 >= 40.0,
		"the next page's heading is on screen: {heading:?}"
	);
	ui.dispatch(Msg::Go(Screen::Trim));
	let back = ui.rect_named("System trim");
	assert!(
		back.y0 >= 40.0,
		"and so is the one that was scrolled: {back:?}"
	);
}

#[test]
fn the_error_mark_is_a_plain_times_sign() {
	let _turn = locale_turn();
	let fixture = fixture_named("the_error_mark_is_a_plain_times_sign");
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = shown(
		app(Some(&folder), Screen::Branding),
		ThemeId::Afterglow,
		"en-CA",
	);
	ui.click_named("Remix title");
	ui.press_with(Key::Character("a".to_string()), Modifiers::CTRL);
	ui.press(Key::Backspace);
	ui.tab();
	let text = ui.a11y_text();
	assert!(
		text.contains("Your remix needs a title"),
		"an empty title is refused in words: {text}"
	);
	assert!(text.contains('×') && !text.contains('✕'), "{text}");
	let session = ui.app().session().expect("a remix");
	assert_eq!(session.title(), "Sunset", "the title it had is kept");
	assert_shown(&mut ui, "branding/empty-title", &[1.0]);
}

#[test]
fn the_add_licence_buttons_are_short_and_named_for_their_file() {
	let _turn = locale_turn();
	let fixture = fixture_named("the_add_licence_buttons_are_short_and_named_for_their_file");
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut session = Session::open(&folder).unwrap();
	let notes = fixture.dir.path().join("README.TXT");
	std::fs::write(&notes, b"read me").unwrap();
	session.add_file(&notes, "Sunset/README.TXT", None).unwrap();
	let app: RemixBuilder = app(Some(&folder), Screen::Licences).refreshed();
	let mut ui = shown(app, ThemeId::Afterglow, "en-CA");
	ui.dispatch(Msg::LicTab(1));
	let found = names(&mut ui);
	let button = found
		.iter()
		.find(|name| name.starts_with("Add licence…"))
		.unwrap_or_else(|| panic!("no Add licence button in {found:?}"))
		.clone();
	assert!(
		button.contains("README.TXT"),
		"it is named for its file: {button}"
	);
	let rect = ui.rect_named(&button);
	assert!(rect.height() <= 40.0, "one line tall: {rect:?}");
	assert!(rect.width() <= 140.0, "no wider than its words: {rect:?}");
}

#[test]
fn start_at_logon_has_its_labels_and_start_has_a_folder_label_and_a_default_under_documents() {
	let _turn = locale_turn();
	let fixture = fixture_named("start_at_logon_has_its_labels_and_start_has_a_folder_label");
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut logon = shown(
		app(Some(&folder), Screen::Apps),
		ThemeId::Afterglow,
		"en-CA",
	);
	logon.dispatch(Msg::AppsTab(2));
	for word in ["Name", "Command"] {
		let labels = labels_saying(&mut logon, word);
		assert_eq!(labels, 1, "one visible {word} label above its field");
	}
	assert!(
		names(&mut logon).iter().any(|name| name == "Add program"),
		"the button has no ellipsis"
	);
	assert_shown(&mut logon, "apps/start-at-logon-labelled", &[1.0]);

	let mut start = shown(app(None, Screen::Start), ThemeId::Afterglow, "en-CA");
	assert_eq!(
		labels_saying(&mut start, "Folder"),
		1,
		"a visible Folder label"
	);
	start.dispatch(Msg::NewName("Sam's Retro Desk".to_string()));
	let tree = start.a11y_text();
	assert!(
		tree.contains("/Remix Builder/sam-s-retro-desk") && !tree.contains("/Remixes/"),
		"the default folder is in a Remix Builder folder of the documents folder: {tree}"
	);
}

#[test]
fn the_keyboard_shortcuts_window_keeps_its_ok_button_and_its_lines_scroll() {
	use remix_app::dialogs::text_window::TextWindow;
	let _turn = locale_turn();
	let spec = remix_app::dialogs::shortcuts_spec();
	let size = spec.window_size();
	let (_, answer) = sink();
	let mut ui = Harness::builder()
		.size(size.0, size.1)
		.theme(ThemeId::Afterglow)
		.locale("en-CA")
		.build(TextWindow::new(spec, remix_app::keys::help_text(), answer));
	let ok = ui.rect_named("OK");
	assert!(
		ok.y1 <= size.1,
		"OK is inside the window: {ok:?} in {size:?}"
	);
	assert!(
		ui.a11y_text().contains("ScrollView"),
		"the lines are a scroll view"
	);
	assert_shown(&mut ui, "dialogs/shortcuts-scrolling", &[1.0]);
}

fn sink() -> (
	std::sync::Arc<std::sync::Mutex<Vec<lintel_widgets::dialog::DialogAnswer>>>,
	lintel_widgets::dialog::AnswerSink,
) {
	let heard: std::sync::Arc<std::sync::Mutex<Vec<lintel_widgets::dialog::DialogAnswer>>> =
		std::sync::Arc::default();
	let copy = heard.clone();
	(
		heard,
		std::sync::Arc::new(move |answer| copy.lock().unwrap().push(answer)),
	)
}
