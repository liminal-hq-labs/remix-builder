// S9, Result: goldens of the finished build read back from `out/`, the changes tree, copy and the stale note.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! S9 drawn from an `out/` folder written the way a build leaves it.

mod buildkit;
mod common;

use buildkit::write_out;
use common::{app, assert_shown, fixture_named, make_remix, shown_tall};
use lintel_core::task::Command;
use lintel_tokens::ThemeId;
use remix_app::app::{Msg, Screen};

const HEIGHT: f64 = 1000.0;

#[test]
fn a_finished_build_is_read_back_from_out() {
	let fixture = fixture_named("a_finished_build_is_read_back_from_out");
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	write_out(&folder, "verified");
	let app = app(Some(&folder), Screen::Result).refreshed();
	let receipt = app.receipt().unwrap();
	assert_eq!(receipt.disc().unwrap().size, 487_000_000);
	assert!(
		receipt
			.disc()
			.unwrap()
			.sha256
			.as_deref()
			.unwrap()
			.starts_with("1f0cab")
	);
	assert_eq!(receipt.changes.added.len(), 2);
	assert_eq!(receipt.changes.changed, ["i386/txtsetup.sif"]);
	assert_eq!(receipt.components, 3);
	assert_eq!(receipt.screenshots().len(), 2);
	let mut ui = shown_tall(app, ThemeId::Afterglow, "en-CA", HEIGHT);
	let text = ui.a11y_text();
	assert!(text.contains("Test boot passed"), "{text}");
	assert!(
		text.contains("2 files added, 1 changed and 0 removed compared with the base disc"),
		"{text}"
	);
	assert!(text.contains("487 MB"), "{text}");
	assert_shown(&mut ui, "result/dark", &[1.0, 2.0]);
	ui.dispatch(Msg::ShowChanges(true));
	assert_shown(&mut ui, "result/changes", &[1.0]);
	ui.click_named("Copy checksum");
	let commands = ui.take_commands();
	assert!(
		commands.iter().any(
			|c| matches!(c, Command::SetClipboard(text) if text.starts_with("1f0cab") && text.len() == 64)
		),
		"{commands:?}"
	);

	let fixture = fixture_named("a_finished_build_is_read_back_from_out_light");
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	write_out(&folder, "verified");
	let mut light = shown_tall(app_for(&folder), ThemeId::AfterglowLight, "en-CA", HEIGHT);
	assert_shown(&mut light, "result/light", &[1.0]);
}

fn app_for(folder: &std::path::Path) -> remix_app::app::RemixBuilder {
	app(Some(folder), Screen::Result).refreshed()
}

#[test]
fn an_edit_after_the_build_marks_the_result_stale() {
	let fixture = fixture_named("an_edit_after_the_build_marks_the_result_stale");
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	write_out(&folder, "verified");
	let mut ui = shown_tall(app_for(&folder), ThemeId::Afterglow, "en-CA", HEIGHT);
	assert!(!ui.app().result_is_stale());
	ui.dispatch(Msg::Set("appearance.scheme", "ember".into()));
	assert!(ui.app().result_is_stale());
	let text = ui.a11y_text();
	assert!(
		text.contains("The remix changed after this build."),
		"{text}"
	);
	assert_shown(&mut ui, "result/stale", &[1.0]);
}

#[test]
fn with_no_build_the_screen_says_so() {
	let fixture = fixture_named("with_no_build_the_screen_says_so");
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	let mut ui = shown_tall(app_for(&folder), ThemeId::Afterglow, "en-CA", HEIGHT);
	assert!(ui.a11y_text().contains("Nothing has been built yet."));
	assert_shown(&mut ui, "result/none", &[1.0]);
}
