// The dialogs, driven headless: D1 add files, D2 download consent, D3 add shortcut and Preferences.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Each dialog is an app of its own that answers through a sink, so these tests run it in the harness at its window size:
//! goldens of its first state and a filled one, the answer a button or Esc sends, and a refusal it keeps open for.

mod common;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use common::{assert_shown, goldens};
use lintel_core::event::Key;
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use remix_app::config::{Settings, ThemeChoice};
use remix_app::dialogs::add_files::{self, AddFiles};
use remix_app::dialogs::add_shortcut::{self, AddShortcut};
use remix_app::dialogs::consent::{self, Consent};
use remix_app::dialogs::preferences::{self, Preferences};
use remix_app::i18n;

type Heard<T> = Arc<Mutex<Vec<T>>>;

fn sink<T: Send + 'static>() -> (Heard<T>, Arc<dyn Fn(T) + Send + Sync>) {
	let heard: Heard<T> = Arc::default();
	let record = Arc::clone(&heard);
	(
		heard,
		Arc::new(move |answer| record.lock().unwrap().push(answer)),
	)
}

fn window<A: lintel_core::app::App>(
	app: A,
	size: (f64, f64),
	theme: ThemeId,
	locale: &str,
) -> Harness<A> {
	let ui = Harness::builder()
		.size(size.0, size.1)
		.theme(theme)
		.locale(locale)
		.build(app);
	i18n::set_locale(locale);
	ui
}

#[test]
fn add_files_draws_and_answers_with_what_was_chosen() {
	let (heard, answer) = sink::<Option<add_files::Request>>();
	let dialog = AddFiles::new(
		vec![("sunset-tools".to_string(), "Sunset tools".to_string())],
		answer,
	)
	.with_files(vec![
		PathBuf::from("/tmp/README.TXT"),
		PathBuf::from("/tmp/TOOL.EXE"),
	]);
	let mut ui = window(dialog, add_files::SIZE, ThemeId::Afterglow, "en-CA");
	assert_shown(&mut ui, "dialogs/add-files", &[1.0, 2.0]);
	ui.click_named("Add new licence details");
	ui.click_named("Name");
	ui.type_text("Sunset tools");
	assert_shown(&mut ui, "dialogs/add-files-new", &[1.0]);
	ui.click_named("Add");
	let heard = heard.lock().unwrap();
	let request = heard[0].clone().expect("a request");
	assert_eq!(request.files.len(), 2);
	match request.declared {
		add_files::Declared::New(new) => {
			assert_eq!(new.id, "sunset-tools");
			assert_eq!(new.name, "Sunset tools");
		}
		other => panic!("{other:?}"),
	}
}

#[test]
fn add_files_cancel_and_escape_answer_nothing_and_a_microsoft_name_warns() {
	let (heard, answer) = sink::<Option<add_files::Request>>();
	let dialog = AddFiles::new(Vec::new(), answer)
		.with_files(vec![PathBuf::from("/tmp/Microsoft.VC90.dll")]);
	let mut ui = window(dialog, add_files::SIZE, ThemeId::Afterglow, "en-CA");
	assert!(ui.a11y_text().contains("looks like a Microsoft file"));
	ui.press(Key::Escape);
	assert_eq!(heard.lock().unwrap().as_slice(), [None]);
}

#[test]
fn the_destination_is_below_the_drive_and_keeps_a_folders_layout() {
	let request = add_files::Request {
		files: vec![
			PathBuf::from("/a/x/one.txt"),
			PathBuf::from("/a/x/sub/two.txt"),
		],
		folder: "\\Sunset\\".to_string(),
		relative: vec!["one.txt".to_string(), "sub\\two.txt".to_string()],
		declared: add_files::Declared::None,
	};
	let destinations: Vec<String> = request
		.destinations()
		.into_iter()
		.map(|(_, to)| to)
		.collect();
	assert_eq!(destinations, ["Sunset\\one.txt", "Sunset\\sub\\two.txt"]);
}

#[test]
fn the_folder_typed_in_the_dialog_is_what_the_request_carries() {
	let (heard, answer) = sink::<Option<add_files::Request>>();
	let dialog = AddFiles::new(Vec::new(), answer).with_files(vec![PathBuf::from("/tmp/TOOL.EXE")]);
	let mut ui = window(dialog, add_files::SIZE, ThemeId::Afterglow, "en-CA");
	ui.click_named("Install in");
	ui.type_text("Sunset");
	ui.click_named("Add");
	let request = heard.lock().unwrap()[0].clone().expect("a request");
	assert_eq!(request.folder, "Sunset");
	let destinations: Vec<String> = request
		.destinations()
		.into_iter()
		.map(|(_, to)| to)
		.collect();
	assert_eq!(destinations, ["Sunset\\TOOL.EXE"]);
}

#[test]
fn the_download_dialog_lists_sizes_and_defaults_to_cancel() {
	let (heard, answer) = sink::<bool>();
	let dialog = Consent::new(
		vec![
			consent::Item {
				what: "Base disc: Afterglow for ReactOS v0.2.0".to_string(),
				size: "455 MB".to_string(),
				host: "github.com".to_string(),
			},
			consent::Item {
				what: "Base kit: remix kit v0.2.0".to_string(),
				size: "4 MB".to_string(),
				host: "github.com".to_string(),
			},
		],
		"~/.cache/remix-builder".to_string(),
		answer,
	);
	let mut ui = window(dialog, consent::SIZE, ThemeId::Afterglow, "en-CA");
	assert_shown(&mut ui, "dialogs/consent", &[1.0, 2.0]);
	// Enter takes the default, which is Cancel: nothing is downloaded by a reflex.
	ui.press(Key::Enter);
	assert_eq!(heard.lock().unwrap().as_slice(), [false]);
}

#[test]
fn the_download_dialog_yes_is_a_click() {
	let (heard, answer) = sink::<bool>();
	let mut ui = window(
		Consent::new(Vec::new(), "/work".to_string(), answer),
		consent::SIZE,
		ThemeId::Afterglow,
		"en-CA",
	);
	ui.click_named("Download and build");
	assert_eq!(heard.lock().unwrap().as_slice(), [true]);
}

#[test]
fn add_shortcut_refuses_an_empty_name_then_answers() {
	let (heard, answer) = sink::<Option<add_shortcut::Request>>();
	let mut ui = window(
		AddShortcut::new(answer),
		add_shortcut::SIZE,
		ThemeId::Afterglow,
		"en-CA",
	);
	assert_shown(&mut ui, "dialogs/add-shortcut", &[1.0, 2.0]);
	ui.click_named("Add");
	assert!(heard.lock().unwrap().is_empty());
	assert!(ui.a11y_text().contains("Type a name for the shortcut."));
	ui.click_named("Name");
	ui.type_text("Notepad");
	ui.click_named("Program");
	ui.type_text("C:\\ReactOS\\notepad.exe");
	assert_shown(&mut ui, "dialogs/add-shortcut-filled", &[1.0]);
	ui.click_named("Add");
	let heard = heard.lock().unwrap();
	let request = heard[0].clone().expect("a shortcut");
	assert_eq!(request.name, "Notepad");
	assert_eq!(request.target, "C:\\ReactOS\\notepad.exe");
	assert_eq!(request.arguments, None);
}

#[test]
fn preferences_edit_a_copy_and_answer_on_ok() {
	let (heard, answer) = sink::<Option<Settings>>();
	let mut ui = window(
		Preferences::new(Settings::default(), answer),
		preferences::SIZE,
		ThemeId::Afterglow,
		"en-CA",
	);
	assert_shown(&mut ui, "dialogs/preferences", &[1.0, 2.0]);
	ui.click_named("Light");
	ui.click_named("Reduce motion");
	ui.click_named("Never download; use only files already on this computer");
	ui.click_named("OK");
	let heard = heard.lock().unwrap();
	let settings = heard[0].clone().expect("settings");
	assert_eq!(settings.theme, ThemeChoice::Light);
	assert!(settings.reduced_motion);
	assert!(settings.offline);
}

#[test]
fn the_dialogs_draw_in_light() {
	// The pseudo-locales and large text are `locales.rs`.
	let (theme, locale) = (ThemeId::AfterglowLight, "en-CA");
	let (_, answer) = sink::<Option<add_shortcut::Request>>();
	let mut ui = window(AddShortcut::new(answer), add_shortcut::SIZE, theme, locale);
	assert_shown(&mut ui, "dialogs/add-shortcut-light", &[1.0]);
	let (_, answer) = sink::<Option<Settings>>();
	let mut ui = window(
		Preferences::new(Settings::default(), answer),
		preferences::SIZE,
		theme,
		locale,
	);
	assert_shown(&mut ui, "dialogs/preferences-light", &[1.0]);
	i18n::set_locale("en-CA");
	let _ = goldens;
}

#[test]
fn about_draws_the_logo_dark_and_light_and_closes() {
	for (theme, name) in [
		(ThemeId::Afterglow, "dialogs/about"),
		(ThemeId::AfterglowLight, "dialogs/about-light"),
	] {
		let (heard, answer) = sink::<lintel_widgets::dialog::DialogAnswer>();
		let spec = remix_app::dialogs::about_spec();
		let size = spec.window_size();
		let mut ui = window(
			remix_app::dialogs::about::AboutWindow::new(spec, answer),
			size,
			theme,
			"en-CA",
		);
		assert_shown(
			&mut ui,
			name,
			if name == "dialogs/about" {
				&[1.0, 2.0]
			} else {
				&[1.0]
			},
		);
		ui.press(Key::Escape);
		assert_eq!(heard.lock().unwrap().len(), 1, "{name}");
	}
}
