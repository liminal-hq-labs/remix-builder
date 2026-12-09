// The keyboard: every key in the map reaches its target, every control is reachable by Tab, and every dialog closes on Esc.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The keyboard walk (`docs/app-screens.md`, "Accessibility and keyboard"). The tab order of each screen is a committed
//! list (`tests/golden/keyboard/`); the map in `keys.rs` is pressed row by row against a spy that records the message
//! each key sends.

mod common;

use std::sync::{Arc, Mutex};

use accesskit::Role;
use common::{
	Spy, app, fixture_named, goldens, locale_turn, make_remix, shown, shown_tall, tab_stops,
};
use lintel_core::event::{Key, Modifiers};
use lintel_tokens::ThemeId;
use remix_app::app::{Msg, Screen};
use remix_app::keys::{self, Action, How};
use remix_app::run::{BuildRun, RunKind};

/// The key and modifiers that press `shortcut`.
fn chord(shortcut: lintel_widgets::shortcuts::Shortcut) -> (Key, Modifiers) {
	use lintel_widgets::shortcuts::{NamedKey, ShortcutKey};
	let modifiers = Modifiers {
		ctrl: shortcut.ctrl,
		shift: shortcut.shift,
		alt: shortcut.alt,
		logo: false,
	};
	let key = match shortcut.key {
		ShortcutKey::Char(character) => {
			let text = if shortcut.shift {
				character.to_uppercase().to_string()
			} else {
				character.to_string()
			};
			Key::Character(text)
		}
		ShortcutKey::Function(number) => Key::Function(number),
		ShortcutKey::Named(NamedKey::Escape) => Key::Escape,
		ShortcutKey::Named(other) => panic!("no test key for {other:?}"),
	};
	(key, modifiers)
}

#[test]
fn the_map_has_one_row_per_key_and_no_key_twice() {
	let table = keys::table();
	let mut seen = Vec::new();
	for row in &table {
		if let Some(shortcut) = row.shortcut {
			assert!(
				!seen.contains(&shortcut),
				"{shortcut:?} is in the map twice"
			);
			seen.push(shortcut);
		}
		match row.how {
			How::Menu | How::Window => assert!(
				keys::message(row.action).is_some(),
				"{:?} is the app's to handle but sends no message",
				row.action
			),
			How::Toolkit => {
				assert!(keys::message(row.action).is_none(), "{:?}", row.action);
			}
		}
	}
	for number in 1..=9 {
		let screen = Screen::from_number(number).unwrap();
		assert!(
			table.iter().any(|row| row.action == Action::Go(screen)),
			"Ctrl+{number} is not in the map"
		);
	}
	// What the brief names, and nothing it does not.
	for action in [
		Action::Build,
		Action::BuildAndBoot,
		Action::Cancel,
		Action::Log,
		Action::Find,
		Action::Open,
		Action::New,
		Action::Undo,
		Action::Redo,
		Action::Menu,
		Action::LoneAlt,
		Action::CloseDialog,
		Action::NextRegion,
		Action::PreviousRegion,
	] {
		assert!(table.iter().any(|row| row.action == action), "{action:?}");
	}
}

#[test]
fn every_key_in_the_map_reaches_its_target() {
	let _turn = locale_turn();
	let fixture = fixture_named("every_key_in_the_map_reaches_its_target");
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	// Cancel is only on while a build runs, and Build only while one does not: two windows. An edit is made first, so
	// Undo is on.
	let window = |running: bool| {
		let mut base = app(Some(&folder), Screen::Appearance);
		if running {
			base = base.with_run(BuildRun::new(1, RunKind::Build { test_boot: false }));
		}
		let spy = Spy::new(base);
		let heard = Arc::clone(&spy.heard);
		let mut ui = shown(spy, ThemeId::Afterglow, "en-CA");
		ui.dispatch(Msg::Set("appearance.scheme", "ember".into()));
		(ui, heard)
	};
	let (mut idle, idle_heard) = window(false);
	let (mut running, running_heard) = window(true);
	for row in keys::table() {
		let Some(shortcut) = row.shortcut else {
			continue;
		};
		let (ui, heard) = if row.action == Action::Cancel {
			(&mut running, &running_heard)
		} else {
			(&mut idle, &idle_heard)
		};
		if row.action == Action::Save {
			// Save is on only while something typed is not saved.
			ui.dispatch(Msg::Draft("remix.author", "Sam".into()));
		}
		let (key, modifiers) = chord(shortcut);
		let before = heard.lock().unwrap().len();
		ui.press_with(key, modifiers);
		let after: Vec<String> = heard.lock().unwrap()[before..].to_vec();
		match row.how {
			How::Menu | How::Window => {
				let wanted = format!("{:?}", keys::message(row.action).unwrap());
				assert!(
					after.contains(&wanted),
					"{} should send {wanted}, and the app heard {after:?}",
					keys::label(&row)
				);
			}
			How::Toolkit => {}
		}
	}
}

#[test]
fn f10_and_a_lone_alt_open_the_menu_bar() {
	let _turn = locale_turn();
	let fixture = fixture_named("f10_and_a_lone_alt_open_the_menu_bar");
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	for key in [Key::Function(10), Key::Alt] {
		let mut ui = shown(
			app(Some(&folder), Screen::Appearance),
			ThemeId::Afterglow,
			"en-CA",
		);
		let before = ui.a11y_text();
		assert!(!before.contains("Keyboard shortcuts"), "{before}");
		ui.press(key.clone());
		let after = ui.a11y_text();
		assert!(
			after.contains("Keyboard shortcuts") && after.contains("Preferences"),
			"{key:?} opened no menu: {after}"
		);
	}
}

#[test]
fn the_menus_take_their_keys_from_the_map() {
	let _turn = locale_turn();
	// No key is written anywhere but `keys.rs`.
	let mut files = Vec::new();
	let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
	let mut stack = vec![src.clone()];
	while let Some(dir) = stack.pop() {
		for entry in std::fs::read_dir(dir).unwrap() {
			let path = entry.unwrap().path();
			if path.is_dir() {
				stack.push(path);
			} else if path.extension().is_some_and(|ext| ext == "rs") {
				files.push(path);
			}
		}
	}
	for file in files {
		if file == src.join("keys.rs") {
			continue;
		}
		let text = std::fs::read_to_string(&file).unwrap();
		for pattern in ["Shortcut::ctrl(", "Shortcut::function(", "Shortcut::named("] {
			assert!(
				!text.contains(pattern),
				"{} writes a key with {pattern}; the map is keys.rs",
				file.display()
			);
		}
	}
	// And the open Build menu, which shows its keys beside its commands, is a golden to look at.
	let fixture = fixture_named("the_menus_take_their_keys_from_the_map");
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	let mut ui = shown(
		app(Some(&folder), Screen::Appearance),
		ThemeId::Afterglow,
		"en-CA",
	);
	ui.dispatch(Msg::MenuBar(true));
	ui.click_named("Build");
	let text = ui.a11y_text();
	for item in ["Check", "Build and test-boot", "Cancel build"] {
		assert!(
			text.contains(&format!("MenuItem name=\"{item}\"")),
			"{text}"
		);
	}
	common::assert_shown(&mut ui, "keyboard/build-menu", &[1.0]);
}

/// The roles a Tab reaches one by one; a radio, a tab or an option is reached by the arrows once its group has the focus.
fn is_stop(role: Role) -> bool {
	matches!(
		role,
		Role::Button
			| Role::CheckBox
			| Role::Switch
			| Role::TextInput
			| Role::ComboBox
			| Role::Link
			| Role::Slider
			| Role::SpinButton
	)
}

#[test]
fn every_screen_is_reached_by_tab_in_a_committed_order() {
	let _turn = locale_turn();
	let fixture = fixture_named("every_screen_is_reached_by_tab_in_a_committed_order");
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	let mut text = String::new();
	for screen in Screen::ALL {
		let mut ui = shown_tall(
			app(Some(&folder), screen).refreshed(),
			ThemeId::Afterglow,
			"en-CA",
			1000.0,
		);
		let stops = tab_stops(&mut ui);
		assert!(!stops.is_empty(), "{screen:?} has no Tab stop");
		// The title bar, then the sidebar, then the content's own controls, as they are laid out. The content's scroll
		// view is a stop only when it holds nothing to focus, so no frame is drawn around the whole content area.
		let sidebar = stops.iter().position(|stop| stop == "List: Screens");
		assert!(
			sidebar.is_some_and(|at| at + 1 < stops.len()),
			"{screen:?}: the sidebar is not before the content in {stops:?}"
		);
		assert!(
			!stops.iter().any(|stop| stop.starts_with("ScrollView")),
			"{screen:?}: the scroll view is a stop although the content has controls: {stops:?}"
		);
		// Every button, box and field in the tree is a stop of its own.
		let update = ui.runtime().accessibility();
		for (_, node) in &update.nodes {
			if is_stop(node.role()) && !node.is_disabled() {
				let name = node.label().unwrap_or("(no name)");
				let wanted = format!("{:?}: {name}", node.role());
				assert!(
					stops.contains(&wanted),
					"{screen:?}: {wanted} is not reached by Tab; the stops are {stops:?}"
				);
			}
		}
		text.push_str(&format!("{screen:?}\n"));
		for stop in &stops {
			text.push_str(&format!("\t{stop}\n"));
		}
	}
	goldens().assert_text("keyboard/tab-order", &text);
}

#[test]
fn ctrl_f_opens_the_logs_filter_and_nothing_else_has_one() {
	let _turn = locale_turn();
	let fixture = fixture_named("ctrl_f_opens_the_logs_filter_and_nothing_else_has_one");
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	let run = BuildRun::new(1, RunKind::Build { test_boot: false });
	let mut ui = shown_tall(
		app(Some(&folder), Screen::Build).with_run(run),
		ThemeId::Afterglow,
		"en-CA",
		1000.0,
	);
	assert!(!ui.app().filter_open());
	let (key, modifiers) = chord(keys::shortcut(Action::Find));
	ui.press_with(key.clone(), modifiers);
	assert!(ui.app().filter_open());
	// Elsewhere there is no list with a filter, so the key does nothing.
	let mut elsewhere = shown(
		app(Some(&folder), Screen::Apps),
		ThemeId::Afterglow,
		"en-CA",
	);
	elsewhere.press_with(key, modifiers);
	assert!(!elsewhere.app().filter_open());
}

#[test]
fn ctrl_l_goes_to_the_log_screen_and_ctrl_digits_go_to_their_screens() {
	let _turn = locale_turn();
	let fixture =
		fixture_named("ctrl_l_goes_to_the_log_screen_and_ctrl_digits_go_to_their_screens");
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	let mut ui = shown(
		app(Some(&folder), Screen::Start),
		ThemeId::Afterglow,
		"en-CA",
	);
	for (number, screen) in Screen::ALL.iter().enumerate() {
		let (key, modifiers) = chord(keys::shortcut(Action::Go(*screen)));
		assert_eq!(key, Key::Character((number + 1).to_string()));
		ui.press_with(key, modifiers);
		assert_eq!(ui.app().screen(), *screen);
	}
	ui.dispatch(Msg::Go(Screen::Start));
	let (key, modifiers) = chord(keys::shortcut(Action::Log));
	ui.press_with(key, modifiers);
	assert_eq!(ui.app().screen(), Screen::Build);
}

#[test]
fn undo_and_redo_keys_take_back_and_put_back_an_edit() {
	let _turn = locale_turn();
	let fixture = fixture_named("undo_and_redo_keys_take_back_and_put_back_an_edit");
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	let mut ui = shown(
		app(Some(&folder), Screen::Appearance),
		ThemeId::Afterglow,
		"en-CA",
	);
	let scheme = |ui: &lintel_test::Harness<remix_app::RemixBuilder>| {
		ui.app().session().unwrap().string("appearance.scheme")
	};
	let before = scheme(&ui);
	ui.dispatch(Msg::Set("appearance.scheme", "ember".into()));
	assert_eq!(scheme(&ui), "ember");
	let (key, modifiers) = chord(keys::shortcut(Action::Undo));
	ui.press_with(key, modifiers);
	assert_eq!(scheme(&ui), before);
	let (key, modifiers) = chord(keys::shortcut(Action::Redo));
	ui.press_with(key, modifiers);
	assert_eq!(scheme(&ui), "ember");
}

#[test]
fn quit_is_a_command_to_the_shell() {
	let _turn = locale_turn();
	let fixture = fixture_named("quit_is_a_command_to_the_shell");
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	let mut ui = shown(
		app(Some(&folder), Screen::Appearance),
		ThemeId::Afterglow,
		"en-CA",
	);
	let (key, modifiers) = chord(keys::shortcut(Action::Quit));
	ui.press_with(key, modifiers);
	assert!(
		ui.take_commands()
			.iter()
			.any(|command| matches!(command, lintel_core::task::Command::Quit))
	);
}

/// What a dialog answered when Esc closed it: nothing, a no, or a plain close.
type Heard<T> = Arc<Mutex<Vec<T>>>;

fn sink<T: Send + 'static>() -> (Heard<T>, Arc<dyn Fn(T) + Send + Sync>) {
	let heard: Heard<T> = Arc::default();
	let record = Arc::clone(&heard);
	(
		heard,
		Arc::new(move |answer| record.lock().unwrap().push(answer)),
	)
}

fn window<A: lintel_core::app::App>(app: A, size: (f64, f64)) -> lintel_test::Harness<A> {
	let ui = lintel_test::Harness::builder()
		.size(size.0, size.1)
		.theme(ThemeId::Afterglow)
		.locale("en-CA")
		.build(app);
	remix_app::i18n::set_locale("en-CA");
	ui
}

#[test]
fn esc_closes_every_dialog_without_saying_yes() {
	use remix_app::dialogs::add_files::{self, AddFiles};
	use remix_app::dialogs::add_shortcut::{self, AddShortcut};
	use remix_app::dialogs::cancel::{self, CancelBuild};
	use remix_app::dialogs::consent::{self, Consent};
	use remix_app::dialogs::error::{self, ErrorDialog};
	use remix_app::dialogs::fetch::{self, FetchSources};
	use remix_app::dialogs::preferences::{self, Preferences};
	let _turn = locale_turn();
	let item = || {
		vec![consent::Item {
			what: "Base disc".into(),
			size: "455 MB".into(),
			host: "github.com".into(),
		}]
	};

	let (heard, answer) = sink::<Option<add_files::Request>>();
	let mut ui = window(AddFiles::new(Vec::new(), answer), add_files::SIZE);
	ui.press(Key::Escape);
	assert_eq!(heard.lock().unwrap().as_slice(), [None], "D1");

	let (heard, answer) = sink::<bool>();
	let mut ui = window(Consent::new(item(), "/work".into(), answer), consent::SIZE);
	ui.press(Key::Escape);
	assert_eq!(heard.lock().unwrap().as_slice(), [false], "D2");

	let (heard, answer) = sink::<Option<add_shortcut::Request>>();
	let mut ui = window(AddShortcut::new(answer), add_shortcut::SIZE);
	ui.press(Key::Escape);
	assert_eq!(heard.lock().unwrap().as_slice(), [None], "D3");

	let (heard, answer) = sink::<bool>();
	let mut ui = window(CancelBuild::new(answer), cancel::SIZE);
	ui.press(Key::Escape);
	assert_eq!(heard.lock().unwrap().as_slice(), [false], "D4");

	let error_event: remix_events::ErrorEvent = serde_json::from_value(serde_json::json!({
		"code": "disk.space", "message": "no room", "args": {"need": "18 GB", "path": "/home", "have": "9 GB"}
	}))
	.unwrap();
	let (heard, answer) = sink::<error::Answer>();
	let mut ui = window(ErrorDialog::new(&error_event, answer), error::SIZE);
	ui.press(Key::Escape);
	assert_eq!(
		heard.lock().unwrap().as_slice(),
		[error::Answer::Close],
		"D5"
	);

	let (heard, answer) = sink::<bool>();
	let mut ui = window(
		FetchSources::new(item(), "503 MB".into(), "/work/sources".into(), answer),
		fetch::SIZE,
	);
	ui.press(Key::Escape);
	assert_eq!(heard.lock().unwrap().as_slice(), [false], "D6");

	let (heard, answer) = sink::<Option<remix_app::config::Settings>>();
	let mut ui = window(
		Preferences::new(remix_app::config::Settings::default(), answer),
		preferences::SIZE,
	);
	ui.press(Key::Escape);
	assert_eq!(heard.lock().unwrap().as_slice(), [None], "Preferences");

	let (heard, answer) = sink::<lintel_widgets::dialog::DialogAnswer>();
	let about = remix_app::dialogs::about_spec();
	let size = about.window_size();
	let mut ui = window(
		remix_app::dialogs::about::AboutWindow::new(about, answer),
		size,
	);
	ui.press(Key::Escape);
	assert_eq!(heard.lock().unwrap().len(), 1, "About");

	for (name, spec, text) in [
		(
			"shortcuts",
			remix_app::dialogs::shortcuts_spec(),
			remix_app::keys::help_text(),
		),
		(
			"commands",
			remix_app::dialogs::commands_spec(&[]),
			remix_app::dialogs::commands_text(&[]),
		),
	] {
		let (heard, answer) = sink::<lintel_widgets::dialog::DialogAnswer>();
		let size = spec.window_size();
		let mut ui = window(
			remix_app::dialogs::text_window::TextWindow::new(spec, text, answer),
			size,
		);
		ui.press(Key::Escape);
		assert_eq!(heard.lock().unwrap().len(), 1, "{name}");
	}
}

/// The accessibility tree's focused line, trimmed: role, name and what follows.
fn focused_line<A: lintel_core::app::App>(ui: &mut lintel_test::Harness<A>) -> String {
	ui.a11y_text()
		.lines()
		.find(|line| line.contains(" focused"))
		.unwrap_or("")
		.trim()
		.to_string()
}

#[test]
fn f6_cycles_the_sidebar_and_the_content_and_the_regions_are_landmarks() {
	let _turn = locale_turn();
	let fixture =
		fixture_named("f6_cycles_the_sidebar_and_the_content_and_the_regions_are_landmarks");
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	let mut ui = shown(
		app(Some(&folder), Screen::Appearance),
		ThemeId::Afterglow,
		"en-CA",
	);
	// The tree names the three parts a screen reader can list and jump between.
	let tree = ui.a11y_text();
	for landmark in [
		"Navigation name=\"Sidebar\"",
		"Main name=\"Content\"",
		"ContentInfo name=\"Status bar\"",
	] {
		assert!(tree.contains(landmark), "{landmark} in:\n{tree}");
	}
	// The shortcuts window lists the keys: they are no longer left out.
	let help = keys::help().join("\n");
	assert!(help.contains("F6") && help.contains("Shift+F6"), "{help}");

	// F6 goes to the sidebar, then the content, and wraps. The status bar has nothing to focus, so it is skipped.
	let region_of = |line: &str| -> &'static str {
		if line.starts_with("List") || line.contains("Screens") {
			"sidebar"
		} else if line.is_empty() {
			"none"
		} else {
			"content"
		}
	};
	let (key, modifiers) = chord(keys::shortcut(Action::NextRegion));
	let mut forward = Vec::new();
	for _ in 0..5 {
		ui.press_with(key.clone(), modifiers);
		forward.push(region_of(&focused_line(&mut ui)));
	}
	assert_eq!(
		forward,
		["sidebar", "content", "sidebar", "content", "sidebar"]
	);
	let (key, modifiers) = chord(keys::shortcut(Action::PreviousRegion));
	let mut backward = Vec::new();
	for _ in 0..3 {
		ui.press_with(key.clone(), modifiers);
		backward.push(region_of(&focused_line(&mut ui)));
	}
	assert_eq!(backward, ["content", "sidebar", "content"]);
	// F6 lands on a control of the content, never on the content's scroll view, so no frame is drawn around the region.
	let landing = focused_line(&mut ui);
	assert!(
		!landing.starts_with("ScrollView") && !landing.is_empty(),
		"{landing}"
	);
}
