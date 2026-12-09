// The plain-language pass: a refusal names the field and says what is allowed, the check list and warnings use the pages'
// words, Add files says what is missing, and Appearance asks whose desktop hides the standard icons.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `docs/app-glossary.md` and `tests/plain_words.rs` keep internal words out of the catalogue; these tests cover the
//! behaviour that goes with the wording: the model's refusals filled with the page's field name and a plain reason (QA-7),
//! the check list's items (QA-14), the warnings that name a file the way Your files does (QA-22), Add files' own error
//! (QA-24) and the "whose desktop" choice under Hide the standard desktop icons (RMX-364).

mod common;

use std::sync::Arc;

use common::{fixture, make_remix, shown};
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use remix_app::app::{Failure, RemixBuilder, Screen};
use remix_app::dialogs::add_files::{self, AddFiles};
use remix_app::session::Session;

/// The embedded schema with `desktop.hide_icons_for` added as the engine's schema carries it, so the control is tested
/// whether or not the schema in this checkout has the key yet.
fn schema_with_hide_for() -> Arc<remix_model::Schema> {
	let mut json: serde_json::Value =
		serde_json::from_str(include_str!("../../../engine/schema/recipe-schema.json")).unwrap();
	let keys = json["keys"].as_array_mut().unwrap();
	if !keys
		.iter()
		.any(|key| key["key"] == "desktop.hide_icons_for")
	{
		let at = keys
			.iter()
			.position(|key| key["key"] == "desktop.hide_icons")
			.expect("the schema has desktop.hide_icons");
		let mut spec = keys[at].clone();
		spec["key"] = "desktop.hide_icons_for".into();
		spec["type"] = "enum".into();
		spec["choices"] = serde_json::json!(["current_user", "all_users"]);
		spec["default"] = "current_user".into();
		keys.insert(at + 1, spec);
	}
	Arc::new(remix_model::Schema::from_json(&json.to_string()).unwrap())
}

fn open_appearance(pattern: &str) -> (common::Fixture, Harness<RemixBuilder>) {
	let fixture = fixture();
	let folder = make_remix(&fixture, pattern, "Sunset");
	let opened = Session::open_with(&folder, schema_with_hide_for()).unwrap();
	let app = RemixBuilder::new(remix_app::config::Settings::default(), false)
		.with_inline_preview()
		.with_session(opened)
		.on_screen(Screen::Appearance);
	let ui = shown(app, ThemeId::Afterglow, "en-CA");
	(fixture, ui)
}

#[test]
fn whose_desktop_shows_only_while_hide_the_standard_icons_is_ticked() {
	let (_fixture, mut ui) = open_appearance("afterglow");
	assert!(
		!ui.names()
			.iter()
			.any(|name| name == "The person who uses the system")
	);
	ui.click_named("Hide the standard desktop icons");
	let session = ui.app().session().unwrap();
	assert!(session.flag("desktop.hide_icons"));
	assert_eq!(session.string("desktop.hide_icons_for"), "current_user");
	assert!(
		ui.names()
			.iter()
			.any(|name| name == "The person who uses the system")
	);
	assert!(
		ui.names()
			.iter()
			.any(|name| name == "Everyone who uses the system")
	);

	ui.click_named("Everyone who uses the system");
	assert_eq!(
		ui.app().session().unwrap().string("desktop.hide_icons_for"),
		"all_users"
	);
	assert_eq!(
		ui.app().session().unwrap().commands().last().unwrap(),
		"remix set desktop.hide_icons_for all_users"
	);

	// The recipe refuses the choice without the box, so unticking takes it away too.
	ui.click_named("Hide the standard desktop icons");
	let session = ui.app().session().unwrap();
	assert!(!session.flag("desktop.hide_icons"));
	assert!(!session.is_set("desktop.hide_icons_for"));
	assert!(
		!ui.names()
			.iter()
			.any(|name| name == "Everyone who uses the system")
	);
}

#[test]
fn a_remix_that_hides_the_icons_already_shows_the_choice() {
	let (_fixture, mut ui) = open_appearance("dark");
	assert!(ui.app().session().unwrap().flag("desktop.hide_icons"));
	assert!(
		ui.names()
			.iter()
			.any(|name| name == "The person who uses the system")
	);
}

#[test]
fn a_refused_disc_label_names_the_field_and_says_what_is_allowed() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut session = Session::open(&folder).unwrap();
	let error = session.set("iso.volume", "Sam's Retro Desk!").unwrap_err();
	let said = Failure::of(&error).line();
	assert!(said.contains("Disc label"), "{said}");
	assert!(
		said.contains("letters, digits, spaces and underscores"),
		"{said}"
	);
	for internal in ["iso.volume", "[A-Za-z", "pattern"] {
		assert!(!said.contains(internal), "{internal} in {said}");
	}

	let long = "x".repeat(70);
	let error = session.set("remix.title", &long).unwrap_err();
	let said = Failure::of(&error).line();
	assert!(
		said.contains("Remix title") && said.contains("up to 64 characters"),
		"{said}"
	);
	assert!(!said.contains("remix.title"), "{said}");
}

#[test]
fn add_files_says_what_is_missing_when_nothing_is_chosen() {
	let answer: Arc<dyn Fn(Option<add_files::Request>) + Send + Sync> = Arc::new(|_| {});
	let mut ui = Harness::builder()
		.size(add_files::SIZE.0, add_files::SIZE.1)
		.theme(ThemeId::Afterglow)
		.locale("en-CA")
		.build(AddFiles::new(Vec::new(), answer));
	remix_app::i18n::set_locale("en-CA");
	assert!(ui.names().iter().any(|name| name == "Choose files…"));
	assert!(!ui.a11y_text().contains("Choose at least one file to add."));
	ui.click_named("Add");
	let text = ui.a11y_text();
	assert!(text.contains("Choose at least one file to add."), "{text}");
	assert!(
		text.contains("Use licence details I already added (none yet)"),
		"{text}"
	);
}

#[test]
fn a_warning_names_a_file_the_way_your_files_does() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut session = Session::open(&folder).unwrap();
	let source = fixture.dir.path().join("readme.txt");
	std::fs::write(&source, "hello").unwrap();
	session.add_file(&source, "Sam/readme.txt", None).unwrap();
	let data = remix_app::licdata::load(&session, fixture.dir.path());
	let warning = data
		.warnings
		.iter()
		.find(|warning| warning.code == "WARN-UNDECLARED")
		.expect("an undeclared file is a warning");
	assert_eq!(warning.name, "C:\\Sam\\readme.txt");
	assert_eq!(
		data.files[0].dest, warning.name,
		"the same name as Your files"
	);
}

#[test]
fn an_engine_refusal_without_arguments_never_shows_a_bare_placeholder() {
	let event: remix_events::ErrorEvent = serde_json::from_value(serde_json::json!({
		"code": "key.invalid",
		"message": "files[0].destination: must be a Windows path under C:\\"
	}))
	.unwrap();
	let (title, what, known) = remix_app::report::error_words(&event);
	assert!(known);
	assert_eq!(title, "That value is not allowed");
	assert!(
		!what.contains("{key}") && !what.contains("{reason}"),
		"{what}"
	);
	assert!(what.contains("Windows path"), "{what}");
}
