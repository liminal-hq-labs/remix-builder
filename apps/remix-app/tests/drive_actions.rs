// The app's drive actions, in the headless harness: the same JSON an agent sends through `lintel-mcp`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Only built with the `drive` feature. A command action is one of the app's own messages, so the model's rules hold: a scheme
//! is a journalled, undoable `remix set`, a folder outside the allowed roots is refused, and a bad parameter never reaches the
//! app. The Start page's cards are checked with a drive query, as an agent checks them.

#![cfg(feature = "drive")]

mod common;

use common::{app, fixture, make_remix, shown_sized};
use lintel_drive::ErrorCode;
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use remix_app::app::{Msg, RemixBuilder, Screen};
use serde_json::{Value, json};

fn shown_with_actions(folder: Option<&std::path::Path>, screen: Screen) -> Harness<RemixBuilder> {
	shown_sized(
		app(folder, screen),
		ThemeId::Afterglow,
		"en-CA",
		1180.0,
		760.0,
	)
	.with_actions(remix_app::drive::actions())
}

fn call(ui: &mut Harness<RemixBuilder>, name: &str, params: Value) -> Value {
	ui.drive(json!({"method": "call", "params": {"name": name, "params": params}}))
		.unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn refused(ui: &mut Harness<RemixBuilder>, name: &str, params: Value) -> lintel_drive::DriveError {
	ui.drive(json!({"method": "call", "params": {"name": name, "params": params}}))
		.expect_err("refused")
}

#[test]
fn the_actions_are_listed_with_their_kinds_and_schemas() {
	let mut ui = shown_with_actions(None, Screen::Start);
	let list = ui
		.drive(json!({"method": "actions", "params": {}}))
		.expect("a list");
	let names: Vec<(&str, &str)> = list
		.as_array()
		.expect("an array")
		.iter()
		.map(|a| (a["name"].as_str().unwrap(), a["kind"].as_str().unwrap()))
		.collect();
	assert_eq!(
		names,
		[
			("model.summary", "query"),
			("build.state", "query"),
			("screen.go", "command"),
			("scheme.set", "command"),
			("folder.open", "command"),
		]
	);
}

#[test]
fn screen_go_moves_through_update_and_a_bad_screen_is_refused() {
	let mut ui = shown_with_actions(None, Screen::Start);
	let reply = call(&mut ui, "screen.go", json!({"screen": "licences"}));
	assert_eq!(reply["ok"], true);
	assert_eq!(ui.app().screen(), Screen::Licences);
	let summary = call(&mut ui, "model.summary", json!({}));
	assert_eq!(summary["screen"], "licences");
	assert_eq!(summary["folder"], Value::Null);
	let error = refused(&mut ui, "screen.go", json!({"screen": "nowhere"}));
	assert_eq!(error.code, ErrorCode::BadRequest);
	assert!(error.message.contains("$.screen"), "{}", error.message);
	assert_eq!(ui.app().screen(), Screen::Licences, "nothing changed");
}

#[test]
fn scheme_set_is_a_journalled_edit_through_the_model_and_undo_takes_it_back() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = shown_with_actions(Some(&folder), Screen::Appearance);
	assert_eq!(call(&mut ui, "model.summary", json!({}))["scheme"], "dusk");
	call(&mut ui, "scheme.set", json!({"scheme": "ember"}));
	let summary = call(&mut ui, "model.summary", json!({}));
	assert_eq!(summary["scheme"], "ember");
	assert_eq!(summary["undo_depth"], 1);
	let session = ui.app().session().expect("a remix");
	assert_eq!(
		session.commands().last().unwrap(),
		"remix set appearance.scheme ember",
		"the edit is journalled as the CLI command it is"
	);
	let error = refused(&mut ui, "scheme.set", json!({"scheme": "neon"}));
	assert!(error.message.contains("is not one of"), "{}", error.message);
	ui.dispatch(Msg::Undo);
	assert_eq!(call(&mut ui, "model.summary", json!({}))["scheme"], "dusk");
}

#[test]
fn folder_open_reads_a_remix_under_the_allowed_roots_and_refuses_the_rest() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "quill-style", "Quill demo");
	let mut ui = shown_with_actions(None, Screen::Start);
	for outside in ["/usr", "/etc", "relative/path", "/nonexistent-remix-folder"] {
		let error = refused(&mut ui, "folder.open", json!({"path": outside}));
		assert_eq!(error.code, ErrorCode::BadRequest, "{outside}");
	}
	assert!(ui.app().session().is_none());
	call(
		&mut ui,
		"folder.open",
		json!({"path": folder.display().to_string()}),
	);
	let summary = call(&mut ui, "model.summary", json!({}));
	assert_eq!(summary["title"], "Quill demo");
	assert_eq!(summary["wallpapers"], 1);
	assert_eq!(summary["apps"]["shortcuts"], 2);
	assert!(summary["trim"]["remove"].is_number());
}

#[test]
fn build_state_is_idle_and_no_action_starts_a_build() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = shown_with_actions(Some(&folder), Screen::Build);
	let state = call(&mut ui, "build.state", json!({}));
	assert_eq!(state["build"], Value::Null);
	assert_eq!(state["fetch"], Value::Null);
	assert_eq!(state["checking"], false);
	assert!(
		refused(&mut ui, "build.start", json!({})).code == ErrorCode::NotFound,
		"there is no action that starts a build"
	);
}

#[test]
fn the_start_pages_cards_are_equal_in_height_and_do_not_overlap() {
	let mut ui = shown_with_actions(None, Screen::Start);
	let cards = json!({"select": {"role": "Group", "within": {"role": "ScrollView"}, "state": {"visible": true}},
		"sort": "reading",
		"expect": [{"count": {"min": 4}}, {"equal": "height"}, {"equal": "width"}, {"aligned": "top", "per_row": true},
			{"no_overlap": true}]});
	let result = ui
		.drive(json!({"method": "query", "params": {"query": cards}}))
		.expect("a query");
	assert_eq!(result["ok"], true, "{result}");
}
