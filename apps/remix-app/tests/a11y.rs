// Accessibility: a name on every interactive node, the build's live regions, focus and the strings under the catalogue rule.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! What `docs/app-screens.md` "Accessibility and keyboard" asks of every screen and dialog that a golden does not show:
//! no interactive node without a name, polite progress at most every ten seconds, one assertive error per run, and no
//! user-visible string outside the catalogue. The tree dumps themselves are the goldens of the screen tests and of
//! `locales.rs`.

mod buildkit;
mod cases;
mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use buildkit::stream;
use cases::{DIALOGS, SCREENS, dialog_probe, screen};
use common::{app, fixture_named, locale_turn, make_remix, shown_tall};
use lintel_tokens::ThemeId;
use remix_app::app::{Msg, Screen};
use remix_app::run::{BuildRun, RunKind};
use remix_events::Event;

#[test]
fn every_interactive_node_of_every_screen_and_dialog_has_a_name() {
	let _turn = locale_turn();
	remix_app::i18n::set_locale("en-CA");
	let mut missing = Vec::new();
	for case in SCREENS {
		let mut ui = screen(case, "en-CA", 1180.0);
		remix_app::i18n::set_locale("en-CA");
		for node in common::unnamed_interactive(&mut ui) {
			missing.push(format!("{case}: {node}"));
		}
	}
	for case in DIALOGS {
		let mut ui = dialog_probe(case, "en-CA", 1.0);
		for node in ui.unnamed() {
			missing.push(format!("{case}: {node}"));
		}
	}
	assert!(missing.is_empty(), "unnamed nodes:\n{}", missing.join("\n"));
}

fn stage(id: &str, n: u32, of: u32, title: &str) -> Event {
	Event::Stage {
		id: id.into(),
		n,
		of,
		title: title.into(),
	}
}

#[test]
fn progress_is_announced_politely_at_most_every_ten_seconds() {
	let _turn = locale_turn();
	remix_app::i18n::set_locale("en-CA");
	let mut run = BuildRun::new(1, RunKind::Build { test_boot: false });
	let first = run.apply(
		vec![
			stage("preflight", 1, 9, "Check"),
			Event::Log {
				level: remix_events::Level::Info,
				text: "ok".into(),
				source: remix_events::Source::Remix,
			},
		],
		Duration::from_secs(1),
	);
	assert_eq!(
		first.announce.as_deref(),
		Some("Stage 1 of 9, Check the remix and this computer")
	);
	// Two more stages inside the ten seconds say nothing.
	let quiet = run.apply(vec![stage("folder", 2, 9, "Read")], Duration::from_secs(5));
	assert_eq!(quiet.announce, None);
	let still = run.apply(vec![stage("base", 3, 9, "Base")], Duration::from_secs(10));
	assert_eq!(still.announce, None);
	// At eleven seconds the newest stage is spoken, with the catalogue's words for it.
	let due = run.apply(
		vec![stage("cabinet", 5, 9, "Cabinet")],
		Duration::from_secs(11),
	);
	assert_eq!(
		due.announce.as_deref(),
		Some("Stage 5 of 9, Pack the installer files")
	);
	// A stage the catalogue does not know is spoken in the engine's words.
	let later = run.apply(
		vec![stage("novel", 6, 9, "A new stage")],
		Duration::from_secs(22),
	);
	assert_eq!(later.announce.as_deref(), Some("Stage 6 of 9, A new stage"));
	// With no total yet it is "Stage 4, …".
	let mut open = BuildRun::new(2, RunKind::Build { test_boot: false });
	let first = open.apply(vec![stage("iso", 4, 0, "Write")], Duration::from_secs(1));
	assert_eq!(
		first.announce.as_deref(),
		Some("Stage 4, Write the disc and check it")
	);
}

#[test]
fn the_first_error_is_announced_assertively_once() {
	let _turn = locale_turn();
	remix_app::i18n::set_locale("en-CA");
	let mut run = BuildRun::new(1, RunKind::Build { test_boot: false });
	let events = stream("build-error.jsonl");
	let first = run.apply(events.clone(), Duration::from_secs(3));
	let alert = first.alert.expect("the error is announced");
	assert!(alert.starts_with("Not enough disk space. "), "{alert}");
	// A second error in the same run is in the log, not spoken again.
	let second = run.apply(
		events
			.into_iter()
			.filter(|event| matches!(event, Event::Error(_)))
			.collect(),
		Duration::from_secs(4),
	);
	assert_eq!(second.alert, None);
}

#[test]
fn the_live_regions_carry_the_words_to_the_tree() {
	let _turn = locale_turn();
	let fixture = fixture_named("the_live_regions_carry_the_words_to_the_tree");
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	let run = BuildRun::new(1, RunKind::Build { test_boot: false });
	let mut ui = shown_tall(
		app(Some(&folder), Screen::Build).with_run(run),
		ThemeId::Afterglow,
		"en-CA",
		1000.0,
	);
	let events = stream("build-error.jsonl");
	ui.dispatch(Msg::RunBatch(1, events, Duration::from_secs(3)));
	let text = ui.a11y_text();
	assert!(
		text.contains("Stage 2 of 9, Check the remix folder"),
		"{text}"
	);
	assert!(text.contains("Not enough disk space"), "{text}");
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
	for entry in std::fs::read_dir(dir).unwrap() {
		let path = entry.unwrap().path();
		if path.is_dir() {
			rust_files(&path, out);
		} else if path.extension().is_some_and(|ext| ext == "rs") {
			out.push(path);
		}
	}
}

/// The calls whose first argument is text a person reads, and the widget constructors that take a catalogue key
/// through `ui()`, `t()` or `s()` instead. A string literal in one of these is a string outside the catalogue.
const TEXT_CALLS: [&str; 22] = [
	"Label::new(",
	"Button::new(",
	"Checkbox::new(",
	"Radio::new(",
	"RadioGroup::new(",
	"Switch::new(",
	"TextField::new(",
	"Dropdown::new(",
	"DropdownOption::new(",
	"SidebarItem::new(",
	"MenuItem::new(",
	"MenuItem::check(",
	"Menu::new(",
	"section(",
	"note(",
	"para(",
	"heading(",
	"scroll_view(",
	"Tab::new(",
	"ImageView::new(",
	"DialogSpec::info(",
	"UiText::literal(",
];

/// What may stay a literal: a mark drawn beside a word, never the word.
const MARKS: [&str; 12] = ["✓", "✕", "!", "●", "○", "…", "·", "—", "▸", "☰", "▾", "×"];

#[test]
fn no_user_visible_string_is_outside_the_catalogue() {
	let mut files = Vec::new();
	rust_files(
		&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
		&mut files,
	);
	let mut found = Vec::new();
	for file in files {
		let text = std::fs::read_to_string(&file).unwrap();
		for (index, line) in text.lines().enumerate() {
			let trimmed = line.trim_start();
			if trimmed.starts_with("//") {
				continue;
			}
			for call in TEXT_CALLS {
				let mut rest = line;
				while let Some(at) = rest.find(call) {
					let before = rest[..at].chars().next_back();
					let after = &rest[at + call.len()..];
					rest = after;
					// `avail_note(` is not `note(`.
					if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
						continue;
					}
					let Some(literal) = after.trim_start().strip_prefix('"') else {
						continue;
					};
					let literal = literal.split('"').next().unwrap_or("");
					if literal.is_empty() || MARKS.contains(&literal) {
						continue;
					}
					found.push(format!(
						"{}:{}: {call}\"{literal}\"",
						file.strip_prefix(env!("CARGO_MANIFEST_DIR"))
							.unwrap()
							.display(),
						index + 1
					));
				}
			}
		}
	}
	assert!(
		found.is_empty(),
		"string literals passed to text widgets:\n{}",
		found.join("\n")
	);
}
