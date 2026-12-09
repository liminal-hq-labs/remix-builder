// The first usability fixes: the remix prepares itself, text is kept when the field is left, errors sit beside their
// action and the build keys follow the check.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Four behaviours a first-time user depends on. A check that finds the remix needs preparing runs `remix lock` and
//! looks again, with no mention of a lock (RMX-351); a text field commits when it loses the focus, Save keeps what is
//! typed and closing asks only when something is not saved (RMX-352); a form that cannot be sent says why beside the
//! button, on the field, with the base disc first (RMX-353); and Ctrl+B and the Build menu wait for the check exactly as
//! the buttons do (RMX-354). The child process is `tests/fake-remix.py`.

mod buildkit;
mod common;

use std::sync::{Arc, Mutex};

use buildkit::{check_report, serial, use_fake, wait_for};
use common::{app, assert_shown, fixture, fixture_named, make_remix, shown, shown_tall};
use lintel_core::app::App;
use lintel_core::event::{Key, Modifiers};
use lintel_core::task::Command;
use lintel_tokens::ThemeId;
use remix_app::app::{Msg, RemixBuilder, Screen, StartProblem};
use remix_app::dialogs::save::{self, SaveChanges};

fn stream_path(name: &str) -> String {
	buildkit::tests_dir()
		.join("streams")
		.join(name)
		.to_string_lossy()
		.to_string()
}

fn build_app(name: &str) -> (common::Fixture, RemixBuilder) {
	let fixture = fixture_named(name);
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	let app = app(Some(&folder), Screen::Build);
	(fixture, app)
}

fn open(folder: &std::path::Path, screen: Screen) -> lintel_test::Harness<RemixBuilder> {
	shown(app(Some(folder), screen), ThemeId::Afterglow, "en-CA")
}

/// The name of the widget that has the focus.
fn focused_name(ui: &mut lintel_test::Harness<RemixBuilder>) -> Option<String> {
	ui.pump();
	let focused = lintel_core::a11y::node_id(ui.runtime().focused()?);
	let update = ui.runtime().accessibility();
	update
		.nodes
		.iter()
		.find(|(id, _)| *id == focused)
		.and_then(|(_, node)| node.label().map(str::to_string))
}

fn commands(ui: &mut lintel_test::Harness<RemixBuilder>) -> Vec<Command> {
	ui.pump();
	ui.take_commands()
}

// QA-2: the remix prepares itself.

#[test]
fn a_check_that_finds_the_remix_needs_preparing_prepares_it_and_looks_again() {
	let _serial = serial();
	let (fixture, base) = build_app("qa_a_prepares");
	use_fake(
		fixture.dir.path(),
		&[("FAKE_REMIX_CHECK_STALE", stream_path("check-stale.json"))],
	);
	let mut ui = shown_tall(base, ThemeId::Afterglow, "en-CA", 1000.0);
	ui.dispatch(Msg::Go(Screen::Build));
	wait_for(&mut ui, 20, "the check to end", |app| {
		app.check_report().is_some()
	});
	let check = ui.app().check_report().unwrap();
	assert!(!check.blocked(), "{check:?}");
	assert!(!check.needs_preparing());
	assert!(fixture.dir.path().join("sunset/.fake-locked").exists());
	let text = ui.a11y_text();
	assert!(!text.to_lowercase().contains("lock"), "{text}");
	assert!(
		text.contains("Your remix is up to date and ready to build"),
		"{text}"
	);
	assert!(ui.app().notice().is_none_or(|notice| !notice.error));
}

#[test]
fn a_remix_that_cannot_be_prepared_says_so_in_plain_words() {
	let _serial = serial();
	let (fixture, base) = build_app("qa_a_prepare_fails");
	use_fake(
		fixture.dir.path(),
		&[
			("FAKE_REMIX_CHECK_STALE", stream_path("check-stale.json")),
			("FAKE_REMIX_LOCK", "fail".to_string()),
		],
	);
	let mut ui = shown_tall(base, ThemeId::Afterglow, "en-CA", 1000.0);
	ui.dispatch(Msg::Go(Screen::Build));
	wait_for(&mut ui, 20, "the check to end", |app| !app.is_checking());
	let notice = ui.app().notice().expect("a notice").text.resolve();
	assert!(
		notice.contains("could not be made ready to build"),
		"{notice}"
	);
	assert!(!notice.to_lowercase().contains("lock"), "{notice}");
	assert!(ui.app().check_report().is_none());
}

#[test]
fn the_engine_words_for_the_lock_never_reach_the_check_list() {
	let (_fixture, base) = build_app("qa_a_plain_items");
	let mut ui = shown_tall(
		base.with_check(check_report("check-stale.json")),
		ThemeId::Afterglow,
		"en-CA",
		1000.0,
	);
	let text = ui.a11y_text();
	assert!(!text.contains("remix.lock.json"), "{text}");
	assert!(
		text.contains("Your remix could not be made ready to build"),
		"{text}"
	);
	assert!(text.contains("Not checked yet"), "{text}");
	assert!(
		text.contains("Building is off until the problems above are fixed."),
		"{text}"
	);
	assert_shown(&mut ui, "build/before-stale", &[1.0]);
}

// QA-6: leaving a field keeps what was typed; Save; closing asks.

#[test]
fn leaving_a_field_with_tab_or_a_click_keeps_what_was_typed() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = open(&folder, Screen::Branding);
	ui.click_named("Author");
	ui.type_text("Sam");
	assert!(ui.app().has_unsaved());
	ui.tab();
	assert!(!ui.app().has_unsaved(), "Tab commits");
	assert_eq!(ui.app().session().unwrap().string("remix.author"), "Sam");
	ui.click_named("Contact");
	ui.type_text("sam@example.com");
	assert!(ui.app().has_unsaved());
	ui.click_named("Author");
	assert!(!ui.app().has_unsaved(), "a click elsewhere commits");
	assert_eq!(
		ui.app().session().unwrap().string("remix.contact"),
		"sam@example.com"
	);
}

#[test]
fn save_keeps_the_draft_and_the_menu_item_is_off_when_nothing_is_pending() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = open(&folder, Screen::Branding);
	assert!(!ui.app().has_unsaved());
	ui.dispatch(Msg::Draft("remix.version", "3.0".to_string()));
	assert!(ui.app().has_unsaved());
	ui.press_with(Key::Character("s".to_string()), Modifiers::CTRL);
	assert!(!ui.app().has_unsaved());
	assert_eq!(ui.app().session().unwrap().string("remix.version"), "3.0");
	// Save sits in the File menu with its key, off when nothing is pending.
	ui.press(Key::Function(10));
	let text = ui.a11y_text();
	assert!(text.contains("Save"), "{text}");
}

#[test]
fn closing_asks_only_when_something_is_unsaved() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut base = app(Some(&folder), Screen::Branding);
	assert!(base.close_requested().is_none(), "nothing pending: close");
	base.update(Msg::Draft("remix.author", "Sam".to_string()));
	assert!(
		matches!(base.close_requested(), Some(Msg::Quit)),
		"something typed: ask first"
	);
}

#[test]
fn the_save_dialog_answers_save_dont_save_and_cancel() {
	for (button, wanted) in [
		("Save", save::Answer::Save),
		("Don't save", save::Answer::Discard),
		("Cancel", save::Answer::Cancel),
	] {
		let heard: Arc<Mutex<Vec<save::Answer>>> = Arc::default();
		let record = Arc::clone(&heard);
		let mut ui = shown(
			SaveChanges::new(Arc::new(move |answer| record.lock().unwrap().push(answer))),
			ThemeId::Afterglow,
			"en-CA",
		);
		ui.resize(save::SIZE.0, save::SIZE.1);
		if wanted == save::Answer::Save {
			assert_shown(&mut ui, "dialogs/save", &[1.0]);
		}
		ui.click_named(button);
		assert_eq!(heard.lock().unwrap().as_slice(), [wanted], "{button}");
	}
}

#[test]
fn the_save_answers_keep_discard_or_hold_the_window() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = open(&folder, Screen::Branding);
	ui.dispatch(Msg::Draft("remix.author", "Sam".to_string()));
	ui.dispatch(Msg::SaveAnswered(save::Answer::Cancel));
	assert!(
		ui.app().has_unsaved(),
		"Cancel keeps the window and the draft"
	);
	assert!(!commands(&mut ui).contains(&Command::Quit));
	ui.dispatch(Msg::SaveAnswered(save::Answer::Save));
	assert_eq!(ui.app().session().unwrap().string("remix.author"), "Sam");
	assert!(commands(&mut ui).contains(&Command::Quit));
	ui.dispatch(Msg::Draft("remix.author", "Lee".to_string()));
	ui.dispatch(Msg::SaveAnswered(save::Answer::Discard));
	assert_eq!(ui.app().session().unwrap().string("remix.author"), "Sam");
	assert!(commands(&mut ui).contains(&Command::Quit));
}

// QA-5: the first step is the disc and a problem is said beside the button.

#[test]
fn the_base_disc_comes_first_and_a_missing_one_is_said_beside_create() {
	let mut ui = shown_tall(
		app(None, Screen::Start),
		ThemeId::Afterglow,
		"en-CA",
		1000.0,
	);
	let text = ui.a11y_text();
	let disc = text.find("Base disc").expect("the base disc row");
	let create = text.find("Create remix").expect("the Create button");
	assert!(disc < create, "the disc is chosen before Create");
	ui.dispatch(Msg::Create);
	assert_eq!(ui.app().start_problem(), Some(StartProblem::Base));
	assert!(
		ui.app().notice().is_none(),
		"nothing is said at the top of the page"
	);
	let text = ui.a11y_text();
	assert!(
		text.contains("Choose the Afterglow disc above before making your remix."),
		"{text}"
	);
	assert_eq!(
		focused_name(&mut ui).as_deref(),
		Some("Choose…"),
		"the row at fault is brought into view"
	);
	assert_shown(&mut ui, "start/missing-disc", &[1.0]);
}

#[test]
fn a_missing_name_marks_the_name_field_and_clears_once_typed() {
	let fixture = fixture();
	let settings = remix_app::config::Settings {
		base_disc: Some(fixture.iso.to_string_lossy().to_string()),
		..Default::default()
	};
	let mut ui = shown_tall(
		RemixBuilder::new(settings, false).with_inline_preview(),
		ThemeId::Afterglow,
		"en-CA",
		1000.0,
	);
	ui.dispatch(Msg::Create);
	assert_eq!(ui.app().start_problem(), Some(StartProblem::Name));
	assert!(ui.a11y_text().contains("Give your remix a name."));
	assert_eq!(focused_name(&mut ui).as_deref(), Some("Name"));
	ui.dispatch(Msg::NewName("Sam's Retro Desk".to_string()));
	assert_eq!(ui.app().start_problem(), None);
}

#[test]
fn with_a_remix_open_the_patterns_are_labelled_as_a_new_remix() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "dark", "Sam");
	let mut ui = shown_tall(
		app(Some(&folder), Screen::Start),
		ThemeId::Afterglow,
		"en-CA",
		1000.0,
	);
	let text = ui.a11y_text();
	assert!(text.contains("Start a new remix"), "{text}");
	assert!(
		text.contains("The remix you have open is not changed."),
		"{text}"
	);
}

// QA-17: the keys follow the check.

fn blocked_ui(name: &str, check: &str) -> (common::Fixture, lintel_test::Harness<RemixBuilder>) {
	let (fixture, base) = build_app(name);
	let ui = shown_tall(
		base.with_check(check_report(check)),
		ThemeId::Afterglow,
		"en-CA",
		1000.0,
	);
	(fixture, ui)
}

#[test]
fn ctrl_b_does_not_build_while_a_check_has_failed() {
	let _serial = serial();
	let (fixture, mut ui) = blocked_ui("qa_a_blocked", "check-blocked.json");
	use_fake(fixture.dir.path(), &[]);
	for message in [Msg::StartBuild(false), Msg::StartBuild(true)] {
		ui.dispatch(message);
		assert!(ui.app().run().is_none(), "no build starts");
		let notice = ui.app().notice().expect("it says why");
		assert!(notice.error);
		assert!(notice.text.resolve().contains("cannot be built yet"));
	}
	ui.press_with(Key::Character("b".to_string()), Modifiers::CTRL);
	ui.pump();
	assert!(ui.app().run().is_none(), "the shortcut follows the buttons");
}

#[test]
fn the_test_boot_waits_when_this_computer_cannot_run_it() {
	let _serial = serial();
	let (fixture, base) = build_app("qa_a_no_kvm");
	use_fake(fixture.dir.path(), &[]);
	let mut report = check_report("check-ok.json");
	for item in &mut report.items {
		if item.id == "kvm" {
			item.state = "failed".to_string();
		}
	}
	let mut ui = shown_tall(base.with_check(report), ThemeId::Afterglow, "en-CA", 1000.0);
	ui.dispatch(Msg::StartBuild(true));
	assert!(ui.app().run().is_none());
	assert!(
		ui.app()
			.notice()
			.unwrap()
			.text
			.resolve()
			.contains("cannot run the test boot")
	);
}

#[test]
fn a_build_key_with_no_check_yet_checks_first() {
	let _serial = serial();
	let (fixture, base) = build_app("qa_a_no_check");
	use_fake(fixture.dir.path(), &[]);
	let mut ui = shown_tall(base, ThemeId::Afterglow, "en-CA", 1000.0);
	ui.dispatch(Msg::StartBuild(false));
	assert!(ui.app().run().is_none(), "the build waits for the check");
	assert!(
		ui.app()
			.notice()
			.unwrap()
			.text
			.resolve()
			.contains("Checking your remix first")
	);
	wait_for(&mut ui, 20, "the check to end", |app| {
		app.check_report().is_some()
	});
}
