// S7, Licences and sources, and D6: goldens of each tab, the edits it makes and a fetch through the fake `remix`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! S7 reads the recipe, a kit and the cache in-process. The kit here is a small one written into the work folder; the
//! sources it lists have pins and sizes but nothing is ever downloaded: a fetch runs `licences fetch` of the fake.

mod buildkit;
mod common;

use std::sync::{Arc, Mutex};

use buildkit::{serial, use_fake, wait_for, write_kit};
use common::{Fixture, assert_shown, fixture_named, make_remix, shown_tall};
use lintel_tokens::ThemeId;
use remix_app::app::{Msg, RemixBuilder, Screen};
use remix_app::config::Settings;
use remix_app::dialogs::add_files::{Declared, NewComponent, Request};
use remix_app::dialogs::consent::Item;
use remix_app::dialogs::fetch::{self, FetchSources};
use remix_app::licdata::SourceState;
use remix_app::run::{BuildRun, RunKind};
use remix_app::session::Session;
use remix_events::Event;

const HEIGHT: f64 = 900.0;

/// A remix with a component, two files (one declared) and a kit in its work folder.
fn showcase(name: &str) -> (Fixture, RemixBuilder) {
	let fixture = fixture_named(name);
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	let mut session = Session::open(&folder).unwrap();
	let work = fixture.dir.path().join("work");
	write_kit(&work, &session.folder().base().iso_sha256);
	std::fs::write(fixture.dir.path().join("TOOL.EXE"), b"MZ").unwrap();
	std::fs::write(fixture.dir.path().join("README.TXT"), b"read me").unwrap();
	session
		.add_component(remix_model::ComponentSpec {
			id: "sunset-tools".into(),
			name: Some("Sunset tools".into()),
			licence: Some("MIT".into()),
			source: Some("included".into()),
			..remix_model::ComponentSpec::default()
		})
		.unwrap();
	session
		.add_file(
			&fixture.dir.path().join("TOOL.EXE"),
			"Sunset/TOOL.EXE",
			Some("sunset-tools"),
		)
		.unwrap();
	session
		.add_file(
			&fixture.dir.path().join("README.TXT"),
			"Sunset/README.TXT",
			None,
		)
		.unwrap();
	let settings = Settings {
		work_folder: Some(work.to_string_lossy().to_string()),
		..Settings::default()
	};
	let app = RemixBuilder::new(settings, false)
		.with_inline_preview()
		.with_folder(&folder)
		.on_screen(Screen::Licences)
		.refreshed();
	(fixture, app)
}

#[test]
fn each_tab_draws_dark_and_light() {
	for (tab, name) in [
		(0, "components"),
		(1, "files"),
		(2, "sources"),
		(3, "checks"),
	] {
		let (_fixture, app) = showcase(&format!("each_tab_draws_{name}"));
		let mut ui = shown_tall(app, ThemeId::Afterglow, "en-CA", HEIGHT);
		ui.dispatch(Msg::LicTab(tab));
		assert_shown(&mut ui, &format!("licences/{name}"), &[1.0, 2.0]);
		let (_fixture, app) = showcase(&format!("each_tab_draws_{name}_light"));
		let mut light = shown_tall(app, ThemeId::AfterglowLight, "en-CA", HEIGHT);
		light.dispatch(Msg::LicTab(tab));
		assert_shown(&mut light, &format!("licences/{name}-light"), &[1.0]);
	}
}

#[test]
fn the_tabs_show_what_the_recipe_and_the_kit_hold() {
	let (_fixture, app) = showcase("the_tabs_show_what_the_recipe_and_the_kit_hold");
	let data = app.licences().unwrap();
	assert!(data.kit);
	let ids: Vec<&str> = data.components.iter().map(|c| c.id.as_str()).collect();
	assert_eq!(
		ids,
		[
			"reactos",
			"wine",
			"afterglow-themes",
			"quill",
			"sunset-tools"
		]
	);
	assert!(data.files.len() >= 2);
	assert!(
		data.files
			.iter()
			.any(|f| f.dest == "C:\\Sunset\\README.TXT" && f.component.is_none())
	);
	assert_eq!(
		data.sources.len(),
		4,
		"the kit's three and the remix folder"
	);
	assert!(
		data.sources
			.iter()
			.any(|s| s.id == "mingw" && s.state == SourceState::Unavailable)
	);
	assert!(
		data.warnings
			.iter()
			.any(|w| w.code == "WARN-UNDECLARED" && w.subject.contains("README.TXT")),
		"{:?}",
		data.warnings
	);
	let mut ui = shown_tall(app, ThemeId::Afterglow, "en-CA", HEIGHT);
	let text = ui.a11y_text();
	assert!(text.contains("It is not legal advice."), "{text}");
}

#[test]
fn packaging_a_source_and_declaring_a_file_are_journalled_as_commands() {
	let (_fixture, app) = showcase("packaging_a_source_and_declaring_a_file");
	let mut ui = shown_tall(app, ThemeId::Afterglow, "en-CA", HEIGHT);
	ui.dispatch(Msg::LicTab(2));
	ui.dispatch(Msg::PackageSource("gecko".into(), true));
	ui.dispatch(Msg::PackageSource("reactos".into(), true));
	let session = ui.app().session().unwrap();
	assert_eq!(
		session.list("sources.include"),
		["reactos", "gecko"],
		"the catalogue's order"
	);
	let commands = session.commands();
	assert!(
		commands.contains(&"remix licences include gecko".to_string()),
		"{commands:?}"
	);
	assert!(
		ui.app()
			.licences()
			.unwrap()
			.sources
			.iter()
			.filter(|s| s.included)
			.count() == 2
	);
	ui.dispatch(Msg::PackageSource("gecko".into(), false));
	assert_eq!(
		ui.app().session().unwrap().list("sources.include"),
		["reactos"]
	);
	assert!(
		ui.app()
			.session()
			.unwrap()
			.commands()
			.iter()
			.any(|c| c == "remix licences exclude gecko")
	);

	ui.dispatch(Msg::Declare("Sunset/README.TXT".into()));
	ui.dispatch(Msg::FilesAnswered(Some(Request {
		files: Vec::new(),
		folder: String::new(),
		relative: Vec::new(),
		declared: Declared::New(NewComponent {
			id: "notes".into(),
			name: "Notes".into(),
			licence: "CC-BY-4.0".into(),
			copyright: "2026 Scott".into(),
			licence_file: None,
			source: None,
		}),
	})));
	let commands = ui.app().session().unwrap().commands();
	assert!(
		commands
			.iter()
			.any(|c| c.starts_with("remix add component notes ")),
		"{commands:?}"
	);
	assert!(
		commands
			.contains(&"remix licences declare Sunset/README.TXT --component notes".to_string()),
		"{commands:?}"
	);
	let data = ui.app().licences().unwrap();
	assert!(data.files.iter().all(|f| f.component.is_some()));
	assert!(data.warnings.iter().all(|w| w.code != "WARN-UNDECLARED"));
}

#[test]
fn the_fetch_dialog_lists_each_file_and_answers() {
	let heard: Arc<Mutex<Vec<bool>>> = Arc::default();
	let record = Arc::clone(&heard);
	let dialog = FetchSources::new(
		vec![
			Item {
				what: "ReactOS 0.4.16 (commit 822e8647)".into(),
				size: "455 MB".into(),
				host: "github.com".into(),
			},
			Item {
				what: "Wine Gecko 2.40".into(),
				size: "48 MB".into(),
				host: "dl.winehq.org".into(),
			},
		],
		"503 MB".into(),
		"/home/scott/.cache/remix-builder/sources".into(),
		Arc::new(move |answer| record.lock().unwrap().push(answer)),
	);
	let mut ui = lintel_test::Harness::builder()
		.size(fetch::SIZE.0, fetch::SIZE.1)
		.theme(ThemeId::Afterglow)
		.locale("en-CA")
		.build(dialog);
	remix_app::i18n::set_locale("en-CA");
	assert_shown(&mut ui, "dialogs/fetch", &[1.0, 2.0]);
	ui.click_named("Download");
	assert_eq!(heard.lock().unwrap().as_slice(), [true]);
}

#[test]
fn fetching_runs_licences_fetch_with_the_chosen_ids_and_shows_progress() {
	let _serial = serial();
	let (fixture, app) = showcase("fetching_runs_licences_fetch");
	let log = fixture.dir.path().join("fake.log");
	use_fake(
		fixture.dir.path(),
		&[("FAKE_REMIX_LOG", log.to_string_lossy().to_string())],
	);
	let mut ui = shown_tall(app, ThemeId::Afterglow, "en-CA", HEIGHT);
	ui.dispatch(Msg::LicTab(2));
	ui.dispatch(Msg::PackageSource("reactos".into(), true));
	ui.dispatch(Msg::PackageSource("gecko".into(), true));
	ui.dispatch(Msg::FetchAnswered(true));
	wait_for(&mut ui, 15, "the fetch to end", |app| {
		app.fetch_run().is_some_and(|run| !run.running())
	});
	let run = ui.app().fetch_run().unwrap();
	assert_eq!(run.stages.len(), 2);
	let fake = std::fs::read_to_string(&log).unwrap();
	assert!(
		fake.contains("licences fetch --yes reactos gecko"),
		"{fake}"
	);
	assert!(!fake.contains("build"), "{fake}");
}

#[test]
fn a_fetch_in_progress_has_a_determinate_bar() {
	let (_fixture, app) = showcase("a_fetch_in_progress_has_a_determinate_bar");
	let mut fetch = BuildRun::new(1, RunKind::Fetch);
	let events: Vec<Event> = buildkit::stream("fetch-ok.jsonl")
		.into_iter()
		.take(3)
		.collect();
	let _ = fetch.apply(events, std::time::Duration::from_secs(4));
	let mut ui = shown_tall(app.with_fetch(fetch), ThemeId::Afterglow, "en-CA", HEIGHT);
	ui.dispatch(Msg::LicTab(2));
	let text = ui.a11y_text();
	assert!(text.contains("Download ReactOS 0.4.16 source"), "{text}");
	assert_shown(&mut ui, "licences/fetching", &[1.0]);
}
