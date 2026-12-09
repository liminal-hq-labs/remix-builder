// Editing through the screens: one transaction per control change, undo and redo, the keyboard, and folder parity.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! What the controls do. Every change goes through `remix-model` in-process with the argv the command line would
//! journal; the parity test replays the journal of a scripted session with the real `remix` binary into a fresh folder
//! and compares the two folders byte for byte (excluding `out/`). It needs the binary: build it with
//! `cargo build -p remix-cli` and point `REMIX_BIN` at it (default `<repo>/target/debug/remix`).

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use common::{app, bmp, fixture, make_remix, shown, tmp};
use lintel_core::event::{Key, Modifiers};
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use remix_app::app::{Msg, RemixBuilder, Screen};
use remix_app::config::Settings;
use remix_app::dialogs::{add_files, add_shortcut};
use remix_app::session::Session;

fn open(folder: &Path, screen: Screen) -> Harness<RemixBuilder> {
	shown(app(Some(folder), screen), ThemeId::Afterglow, "en-CA")
}

fn session(ui: &Harness<RemixBuilder>) -> &Session {
	ui.app().session().expect("a remix is open")
}

#[test]
fn choosing_a_scheme_is_one_set_command_and_undo_takes_it_back() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = open(&folder, Screen::Appearance);
	assert_eq!(session(&ui).string("appearance.scheme"), "dusk");
	ui.click_named("Ember");
	assert_eq!(session(&ui).string("appearance.scheme"), "ember");
	let commands = session(&ui).commands();
	assert_eq!(
		commands.last().unwrap(),
		"remix set appearance.scheme ember"
	);
	assert_eq!(
		session(&ui).undo_label(),
		Some("set appearance.scheme ember")
	);
	ui.dispatch(Msg::Undo);
	assert_eq!(session(&ui).string("appearance.scheme"), "dusk");
	assert!(
		!session(&ui)
			.commands()
			.iter()
			.any(|line| line.contains("ember"))
	);
	ui.dispatch(Msg::Redo);
	assert_eq!(session(&ui).string("appearance.scheme"), "ember");
}

#[test]
fn the_trim_screen_edits_the_profile_and_the_two_lists_one_command_each() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = open(&folder, Screen::Trim);
	let text = ui.a11y_text();
	assert!(text.contains("Full — every program"), "{text}");
	assert!(text.contains("Nothing is left off."), "{text}");
	assert!(text.contains("Full leaves nothing off"), "{text}");
	assert_eq!(session(&ui).string("trim.profile"), "full");

	ui.click_named(
		"Compact — no games, extra fonts, DirectX helpers, extra wallpapers or unused styles",
	);
	assert_eq!(session(&ui).string("trim.profile"), "compact");
	assert_eq!(
		session(&ui).commands().last().unwrap(),
		"remix set trim.profile compact"
	);
	// The summary line is the iso target's: the disc keeps its size, and Gecko stays on it.
	let text = ui.a11y_text();
	assert!(
		text.contains("Disc: same size · Installed system: about"),
		"{text}"
	);
	assert!(
		text.contains("Stays on this disc: Browser engine (Wine Gecko)"),
		"{text}"
	);

	ui.click_named("Character Map");
	assert_eq!(session(&ui).list("trim.remove"), ["charmap"]);
	assert_eq!(
		session(&ui).commands().last().unwrap(),
		"remix set trim.remove charmap"
	);
	ui.click_named("Games");
	assert_eq!(session(&ui).list("trim.keep"), ["games"]);
	assert_eq!(
		session(&ui).commands().last().unwrap(),
		"remix set trim.keep games"
	);
	// Clearing the last tick unsets the key, as `remix unset` does.
	ui.click_named("Character Map");
	assert_eq!(
		session(&ui).commands().last().unwrap(),
		"remix unset trim.remove"
	);
	assert!(!session(&ui).is_set("trim.remove"));

	// Back to Full: `keep` has nothing to keep any more, so it goes first; both are commands of their own.
	ui.click_named("Full — every program, game, screensaver and font");
	assert_eq!(session(&ui).string("trim.profile"), "full");
	assert!(!session(&ui).is_set("trim.keep"));
	let commands = session(&ui).commands();
	assert_eq!(commands[commands.len() - 2], "remix unset trim.keep");
	assert_eq!(commands[commands.len() - 1], "remix set trim.profile full");
}

#[test]
fn an_add_on_stays_on_the_iso_target_and_a_v86_remix_can_leave_it_off() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = open(&folder, Screen::Trim);
	let text = ui.a11y_text();
	let gecko = text
		.lines()
		.find(|line| line.contains("CheckBox name=\"Browser engine (Wine Gecko)\""))
		.expect("Gecko is listed");
	assert!(gecko.contains("disabled"), "{gecko}");
	assert!(text.contains("Stays on this disc"), "{text}");
	ui.dispatch(Msg::Set("remix.target", "v86".to_string()));
	let text = ui.a11y_text();
	let gecko = text
		.lines()
		.find(|line| line.contains("CheckBox name=\"Browser engine (Wine Gecko)\""))
		.expect("Gecko is listed");
	assert!(!gecko.contains("disabled"), "{gecko}");
	// The row is below the window's fold, so the message its check box sends is dispatched.
	ui.dispatch(Msg::TrimGroup(
		remix_app::TrimList::Remove,
		"gecko".to_string(),
		true,
	));
	assert_eq!(session(&ui).list("trim.remove"), ["gecko"]);
	let text = ui.a11y_text();
	assert!(text.contains("Web image: about"), "{text}");
}

#[test]
fn the_preview_redraws_with_the_scheme_and_is_labelled() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = open(&folder, Screen::Appearance);
	let before = ui.app().preview().picture.clone().expect("a preview");
	ui.click_named("Ember light");
	ui.pump();
	let after = ui.app().preview().picture.clone().expect("a preview");
	assert_ne!(before, after);
	assert!(
		ui.names()
			.iter()
			.any(|name| name == "A picture of how it will look, not a screenshot")
			|| ui
				.a11y_text()
				.contains("A picture of how it will look, not a screenshot")
	);
}

#[test]
fn a_text_field_commits_on_enter_and_a_refusal_is_in_plain_words() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = open(&folder, Screen::Branding);
	ui.click_named("Author");
	ui.type_text("Ada");
	assert!(ui.app().has_unsaved());
	ui.press(Key::Enter);
	assert_eq!(session(&ui).string("remix.author"), "Ada");
	assert!(!ui.app().has_unsaved());
	// A label with a letter the disc cannot hold is refused with the error catalogue's words.
	ui.dispatch(Msg::Draft("iso.volume", "no/slashes allowed".to_string()));
	ui.dispatch(Msg::Commit("iso.volume"));
	let notice = ui.app().notice().expect("a refusal");
	assert!(notice.error);
	assert!(!notice.text.resolve().is_empty());
	assert_ne!(session(&ui).string("iso.volume"), "no/slashes allowed");
}

#[test]
fn leaving_a_screen_commits_its_drafts() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = open(&folder, Screen::Branding);
	ui.dispatch(Msg::Draft("remix.version", "2.0".to_string()));
	ui.dispatch(Msg::Go(Screen::Start));
	assert_eq!(session(&ui).string("remix.version"), "2.0");
}

#[test]
fn the_keyboard_goes_to_screens_and_undoes() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = open(&folder, Screen::Start);
	ui.press_with(Key::Character("2".to_string()), Modifiers::CTRL);
	assert_eq!(ui.app().screen(), Screen::Appearance);
	ui.press_with(Key::Character("6".to_string()), Modifiers::CTRL);
	assert_eq!(ui.app().screen(), Screen::Branding);
	ui.click_named("Author");
	ui.type_text("Ada");
	ui.press(Key::Enter);
	assert_eq!(session(&ui).string("remix.author"), "Ada");
	ui.press_with(Key::Character("z".to_string()), Modifiers::CTRL);
	assert_eq!(session(&ui).string("remix.author"), "");
}

#[test]
fn keys_the_schema_or_the_kit_cannot_apply_are_shown_off_with_the_reason() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	// The engine's own schema: the scheme key needs `themes-10` and no kit is cached, so the screen says it is checked at
	// build, and it has the `desktop.*` keys the embedded fixture lacks.
	let schema =
		remix_model::Schema::from_json(include_str!("../../../engine/schema/recipe-schema.json"))
			.unwrap();
	let opened = Session::open_with(&folder, std::sync::Arc::new(schema)).unwrap();
	let app = RemixBuilder::new(Settings::default(), false)
		.with_inline_preview()
		.with_session(opened)
		.on_screen(Screen::Appearance);
	let mut ui = shown(app, ThemeId::Afterglow, "en-CA");
	let text = ui.a11y_text();
	assert!(text.contains("Checked when you build"), "{text}");
	assert!(text.contains("Hide the standard desktop icons"), "{text}");
	assert_eq!(
		session(&ui).avail("typography.contrast"),
		remix_app::session::Avail::Unchecked
	);
	assert_eq!(
		session(&ui).avail("no.such.key"),
		remix_app::session::Avail::Missing
	);
}

#[test]
fn files_shortcuts_programs_and_components_are_added_and_removed() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let mut ui = open(&folder, Screen::Apps);
	let tool = fixture.dir.path().join("TOOL.EXE");
	std::fs::write(&tool, b"MZ not really").unwrap();
	ui.dispatch(Msg::FilesAnswered(Some(add_files::Request {
		files: vec![tool.clone()],
		folder: "Sunset".to_string(),
		relative: Vec::new(),
		declared: add_files::Declared::New(add_files::NewComponent {
			id: "sunset-tools".to_string(),
			name: "Sunset tools".to_string(),
			licence: "MIT".to_string(),
			copyright: "2026 Scott Morris".to_string(),
			licence_file: None,
			source: Some("included".to_string()),
		}),
	})));
	let commands = session(&ui).commands();
	assert!(
		ui.app().notice().is_none_or(|notice| !notice.error),
		"{:?}",
		ui.app().notice()
	);
	assert!(
		commands
			.iter()
			.any(|line| line.starts_with("remix add component sunset-tools")),
		"{commands:?}"
	);
	assert!(
		commands.iter().any(|line| line.contains("add file")
			&& line.ends_with("TOOL.EXE' --component sunset-tools")),
		"{commands:?}"
	);
	assert_eq!(session(&ui).entries("files").len(), 1);
	// The recipe holds the engine's form; the screen shows the folder the person typed.
	assert_eq!(
		session(&ui).entries("files")[0]["destination"],
		"C:\\Sunset\\TOOL.EXE"
	);
	assert!(
		ui.app().notice().is_none_or(|notice| !notice.error),
		"{:?}",
		ui.app().notice()
	);
	ui.dispatch(Msg::ShortcutAnswered(Some(add_shortcut::Request {
		name: "Tool".to_string(),
		target: "C:\\Sunset\\TOOL.EXE".to_string(),
		arguments: Some("/tray".to_string()),
		start_in: None,
		icon: None,
	})));
	ui.dispatch(Msg::Draft("startup.name", "Sunset tool".to_string()));
	ui.dispatch(Msg::Draft(
		"startup.command",
		"C:\\Sunset\\TOOL.EXE /tray".to_string(),
	));
	ui.dispatch(Msg::AddStartup);
	assert_eq!(session(&ui).entries("shortcuts").len(), 1);
	assert_eq!(session(&ui).entries("startup").len(), 1);
	ui.dispatch(Msg::AppsTab(2));
	ui.click_named("Remove");
	assert_eq!(session(&ui).entries("startup").len(), 0);
	// Files cannot go at the root of drive C:.
	ui.dispatch(Msg::FilesAnswered(Some(add_files::Request {
		files: vec![tool],
		folder: String::new(),
		relative: Vec::new(),
		declared: add_files::Declared::None,
	})));
	assert!(ui.app().notice().is_some_and(|notice| notice.error));
	// Another drive and a way out of the system drive are refused, and nothing is added.
	for folder in ["D:\\Sunset", "..\\up", "Sunset\\..\\..", "CON"] {
		let tool = fixture.dir.path().join("TOOL.EXE");
		ui.dispatch(Msg::FilesAnswered(Some(add_files::Request {
			files: vec![tool],
			folder: folder.to_string(),
			relative: Vec::new(),
			declared: add_files::Declared::None,
		})));
		assert!(
			ui.app().notice().is_some_and(|notice| notice.error),
			"{folder}"
		);
	}
	assert_eq!(session(&ui).entries("files").len(), 1);
}

/// The folder's files by path, without `out/`, and their bytes.
fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
	fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
		for entry in std::fs::read_dir(dir).unwrap() {
			let path = entry.unwrap().path();
			let relative = path
				.strip_prefix(root)
				.unwrap()
				.to_string_lossy()
				.to_string();
			if relative == "out" {
				continue;
			}
			if path.is_dir() {
				walk(root, &path, out);
			} else {
				out.insert(relative, std::fs::read(&path).unwrap());
			}
		}
	}
	let mut out = BTreeMap::new();
	walk(root, root, &mut out);
	out
}

fn remix_binary() -> PathBuf {
	std::env::var_os("REMIX_BIN")
		.map(PathBuf::from)
		.unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/remix"))
}

fn wait_for(ui: &mut Harness<RemixBuilder>, done: impl Fn(&RemixBuilder) -> bool) {
	let start = Instant::now();
	while !done(ui.app()) {
		assert!(
			start.elapsed() < Duration::from_secs(20),
			"the app did not finish in time"
		);
		std::thread::sleep(Duration::from_millis(20));
		ui.pump();
	}
}

#[test]
fn a_scripted_session_replays_with_the_command_line_into_the_same_folder() {
	let fixture = fixture();
	let target = fixture.dir.path().join("sunset");
	let settings = Settings {
		base_disc: Some(fixture.iso.to_string_lossy().to_string()),
		..Settings::default()
	};
	let app = RemixBuilder::new(settings, false).with_inline_preview();
	let mut ui = shown(app, ThemeId::Afterglow, "en-CA");

	// Pick the dark pattern, name it and make it (off the UI thread, as in the app).
	let dark = ui
		.app()
		.patterns()
		.iter()
		.position(|pattern| pattern.id == "dark")
		.unwrap();
	ui.click_named("Use Dark");
	assert_eq!(ui.app().pattern_index(), dark);
	ui.dispatch(Msg::NewName("Sunset".to_string()));
	ui.dispatch(Msg::NewFolder(target.to_string_lossy().to_string()));
	ui.dispatch(Msg::Create);
	wait_for(&mut ui, |app| app.session().is_some());

	// Change the scheme, add a wallpaper and a shortcut, set the title, then undo the title.
	ui.click_named("Ember");
	let picture = fixture.dir.path().join("Lake.bmp");
	std::fs::write(&picture, bmp(8, 6, [10, 80, 160])).unwrap();
	ui.dispatch(Msg::WallpaperChosen(Some(picture)));
	ui.dispatch(Msg::ShortcutAnswered(Some(add_shortcut::Request {
		name: "Sound test".to_string(),
		target: "C:\\ReactOS\\system32\\mplay32.exe".to_string(),
		arguments: None,
		start_in: None,
		icon: None,
	})));
	ui.dispatch(Msg::Go(Screen::Branding));
	ui.dispatch(Msg::Draft("remix.title", "Sunset rides".to_string()));
	ui.dispatch(Msg::Commit("remix.title"));
	assert_eq!(session(&ui).string("remix.title"), "Sunset rides");
	ui.dispatch(Msg::Undo);
	assert_eq!(session(&ui).string("remix.title"), "Sunset");

	// System trim: the profile, a group of each list, and Full again (which clears the keep list first).
	ui.dispatch(Msg::Go(Screen::Trim));
	ui.click_named(
		"Compact — no games, extra fonts, DirectX helpers, extra wallpapers or unused styles",
	);
	ui.click_named("Character Map");
	ui.click_named("Games");
	ui.click_named("Full — every program, game, screensaver and font");

	// Replay the journal with `remix` into a fresh folder.
	let journal = session(&ui).folder().journal().unwrap();
	assert_eq!(journal.entries.len(), 9, "{:?}", session(&ui).commands());
	let replay = fixture.dir.path().join("replay");
	let binary = remix_binary();
	assert!(
		binary.is_file(),
		"build the command line first: cargo build -p remix-cli, then set REMIX_BIN (looked for {})",
		binary.display()
	);
	for entry in &journal.entries {
		let mut command = Command::new(&binary);
		command
			.env("REMIX_WORK", fixture.dir.path().join("work"))
			.env_remove("REMIX_ENGINE");
		if entry.argv[0] == "init" {
			let mut argv = entry.argv.clone();
			argv[1] = replay.to_string_lossy().to_string();
			command.args(argv);
		} else {
			command.arg("--dir").arg(&replay).args(&entry.argv);
		}
		let output = command.output().unwrap();
		assert!(
			output.status.success(),
			"{:?}: {}{}",
			entry.argv,
			String::from_utf8_lossy(&output.stdout),
			String::from_utf8_lossy(&output.stderr)
		);
	}
	let (ours, theirs) = (tree(&target), tree(&replay));
	assert_eq!(
		ours.keys().collect::<Vec<_>>(),
		theirs.keys().collect::<Vec<_>>()
	);
	for (path, bytes) in &ours {
		assert!(
			bytes == &theirs[path],
			"{path} differs between the app's folder and the replayed one"
		);
	}
	let _ = tmp;
}
