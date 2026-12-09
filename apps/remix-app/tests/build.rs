// S8, Check and build, and D2, D4 and D5: goldens, a recorded build replayed, the log view's budget and Cancel.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The build screens drawn headless from recorded event streams, and the real child-process paths (spawn, read, cancel)
//! run against `tests/fake-remix.py`. The goldens never depend on the clock: every batch carries its own time.

mod buildkit;
mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use buildkit::{alive, check_report, serial, stream, use_fake, wait_for, write_out};
use common::{app, assert_shown, fixture_named, make_remix, shown_tall};
use lintel_tokens::ThemeId;
use remix_app::app::{Msg, RemixBuilder, Screen};
use remix_app::dialogs::cancel::CancelBuild;
use remix_app::dialogs::consent::{self, Consent};
use remix_app::dialogs::error::{self, ErrorDialog};
use remix_app::run::{BuildRun, RunKind};
use remix_events::{Event, Level, Outcome, Source};

const HEIGHT: f64 = 1000.0;

fn build_app(name: &str) -> (common::Fixture, RemixBuilder) {
	let fixture = fixture_named(name);
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	let app = app(Some(&folder), Screen::Build);
	(fixture, app)
}

#[test]
fn before_building_lists_each_item_as_a_mark_and_a_word() {
	let (_fixture, base) = build_app("before_building_lists_each_item_as_a_mark_and_a_word");
	let mut ui = shown_tall(
		base.with_check(check_report("check-download.json")),
		ThemeId::Afterglow,
		"en-CA",
		HEIGHT,
	);
	let text = ui.a11y_text();
	assert!(text.contains("Ready"), "{text}");
	assert!(text.contains("Download"), "{text}");
	assert_shown(&mut ui, "build/before", &[1.0, 2.0]);
	let (_fixture, base) = build_app("before_building_lists_each_item_as_a_mark_and_a_word_light");
	let mut light = shown_tall(
		base.with_check(check_report("check-ok.json")),
		ThemeId::AfterglowLight,
		"en-CA",
		HEIGHT,
	);
	assert_shown(&mut light, "build/before-light", &[1.0]);
}

fn replay_until(events: &[Event], stop: impl Fn(&Event) -> bool) -> Vec<Event> {
	let end = events.iter().position(stop).map_or(events.len(), |i| i + 1);
	events[..end].to_vec()
}

fn mid_build(name: &str, theme: ThemeId) -> lintel_test::Harness<RemixBuilder> {
	let (_fixture, base) = build_app(name);
	let run = BuildRun::new(1, RunKind::Build { test_boot: true });
	let mut ui = shown_tall(base.with_run(run), theme, "en-CA", HEIGHT);
	let events = replay_until(
		&stream("build-ok.jsonl"),
		|event| matches!(event, Event::Log { text, .. } if text == "Setup is copying files"),
	);
	ui.dispatch(Msg::RunBatch(1, events, Duration::from_secs(401)));
	ui.dispatch(Msg::RunTick(1, Duration::from_secs(401)));
	let picture = remix_app::preview::picture_of(&common_png()).expect("a picture");
	ui.dispatch(Msg::Shot(1, Some(picture)));
	ui
}

fn common_png() -> std::path::PathBuf {
	let path = std::path::Path::new("/tmp/remix-app-tests/shot-install.png");
	std::fs::create_dir_all(path.parent().unwrap()).unwrap();
	std::fs::write(path, buildkit::png([20, 40, 90], [90, 140, 200])).unwrap();
	path.to_path_buf()
}

#[test]
fn a_replayed_build_shows_its_stages_log_and_picture() {
	let mut ui = mid_build(
		"a_replayed_build_shows_its_stages_log_and_picture",
		ThemeId::Afterglow,
	);
	let run = ui.app().run().expect("a run");
	assert_eq!(run.stages.len(), 10);
	assert_eq!(run.stages.last().unwrap().id, "boot_install");
	assert_eq!(run.warnings, 1);
	let names = ui.a11y_text();
	assert!(names.contains("Test boot: install"), "{names}");
	assert!(names.contains("Check the base disc"), "{names}");
	assert_shown(&mut ui, "build/during", &[1.0, 2.0]);
	let mut light = mid_build(
		"a_replayed_build_shows_its_stages_log_and_picture_light",
		ThemeId::AfterglowLight,
	);
	assert_shown(&mut light, "build/during-light", &[1.0]);
}

#[test]
fn the_log_filter_keeps_only_warnings_and_errors() {
	let mut ui = mid_build(
		"the_log_filter_keeps_only_warnings_and_errors",
		ThemeId::Afterglow,
	);
	ui.dispatch(Msg::LogFilter(1));
	let run = ui.app().run().unwrap();
	assert_eq!(run.shown.len(), 1);
	assert!(run.shown.line(0).unwrap().1.contains("WARN-UNDECLARED"));
	ui.dispatch(Msg::LogFilter(2));
	assert_eq!(ui.app().run().unwrap().shown.len(), 0);
	ui.dispatch(Msg::LogFilter(0));
	assert!(ui.app().run().unwrap().shown.len() > 30);
}

#[test]
fn a_failed_build_shows_the_error_in_words() {
	let (_fixture, base) = build_app("a_failed_build_shows_the_error_in_words");
	let run = BuildRun::new(1, RunKind::Build { test_boot: false });
	let mut ui = shown_tall(base.with_run(run), ThemeId::Afterglow, "en-CA", HEIGHT);
	ui.dispatch(Msg::RunBatch(
		1,
		stream("build-error.jsonl"),
		Duration::from_secs(3),
	));
	ui.dispatch(Msg::RunEnded(1, Some(1), Duration::from_secs(3)));
	let run = ui.app().run().unwrap();
	assert_eq!(run.outcome.as_ref().map(|(o, _)| *o), Some(Outcome::Failed));
	assert_eq!(run.error.as_ref().unwrap().code, "disk.space");
	let error = run.error.clone().unwrap();
	assert_shown(&mut ui, "build/failed", &[1.0]);

	// D5: the catalogue's title and what to do, filled from the event's arguments; Details folded, then open.
	let (heard, sink) = make_sink::<error::Answer>();
	let dialog = ErrorDialog::new(&error, sink);
	let mut window = window(dialog, error::SIZE, ThemeId::Afterglow);
	let text = window.a11y_text();
	assert!(text.contains("Not enough disk space"), "{text}");
	assert!(
		text.contains("The build needs 18 GB of free space on /home, but only 9 GB is free."),
		"{text}"
	);
	assert_shown(&mut window, "dialogs/error", &[1.0, 2.0]);
	window.click_named("Show details");
	assert_shown(&mut window, "dialogs/error-details", &[1.0]);
	window.click_named("Open Preferences");
	assert_eq!(
		heard.lock().unwrap().as_slice(),
		[error::Answer::Preferences]
	);

	// An unknown code shows `error.unknown` and the engine's message.
	let mut unknown = error.clone();
	unknown.code = "something.new".into();
	unknown.message = "the engine said this".into();
	let (_, sink) = make_sink::<error::Answer>();
	let mut window = window_of(
		ErrorDialog::new(&unknown, sink),
		error::SIZE,
		ThemeId::AfterglowLight,
	);
	let text = window.a11y_text();
	assert!(
		text.contains("Something went wrong that Remix Builder cannot explain yet."),
		"{text}"
	);
	assert!(text.contains("the engine said this"), "{text}");
	assert_shown(&mut window, "dialogs/error-unknown", &[1.0]);
}

type Heard<T> = Arc<Mutex<Vec<T>>>;
type Sink<T> = Arc<dyn Fn(T) + Send + Sync>;

fn make_sink<T: Send + 'static>() -> (Heard<T>, Sink<T>) {
	let heard: Arc<Mutex<Vec<T>>> = Arc::default();
	let record = Arc::clone(&heard);
	(
		heard,
		Arc::new(move |answer| record.lock().unwrap().push(answer)),
	)
}

fn window_of<A: lintel_core::app::App>(
	app: A,
	size: (f64, f64),
	theme: ThemeId,
) -> lintel_test::Harness<A> {
	let ui = lintel_test::Harness::builder()
		.size(size.0, size.1)
		.theme(theme)
		.locale("en-CA")
		.build(app);
	remix_app::i18n::set_locale("en-CA");
	ui
}

fn window<A: lintel_core::app::App>(
	app: A,
	size: (f64, f64),
	theme: ThemeId,
) -> lintel_test::Harness<A> {
	window_of(app, size, theme)
}

#[test]
fn the_download_and_cancel_dialogs_answer() {
	let (heard, sink_yes) = make_sink::<bool>();
	let items = vec![
		consent::Item {
			what: "Base disc: Afterglow for ReactOS v0.2.0".into(),
			size: "455 MB".into(),
			host: "github.com".into(),
		},
		consent::Item {
			what: "Base kit: remix kit v0.2.0".into(),
			size: "4 MB".into(),
			host: "github.com".into(),
		},
	];
	let mut ui = window(
		Consent::new(items, "/home/scott/.cache/remix-builder".into(), sink_yes),
		consent::SIZE,
		ThemeId::Afterglow,
	);
	assert_shown(&mut ui, "dialogs/consent-items", &[1.0]);
	ui.click_named("Download and build");
	assert_eq!(heard.lock().unwrap().as_slice(), [true]);

	let (heard, sink_cancel) = make_sink::<bool>();
	let mut ui = window(
		CancelBuild::new(sink_cancel),
		remix_app::dialogs::cancel::SIZE,
		ThemeId::Afterglow,
	);
	assert_shown(&mut ui, "dialogs/cancel", &[1.0, 2.0]);
	ui.click_named("Keep building");
	assert_eq!(heard.lock().unwrap().as_slice(), [false]);
	let (heard, sink_cancel) = make_sink::<bool>();
	let mut light = window(
		CancelBuild::new(sink_cancel),
		remix_app::dialogs::cancel::SIZE,
		ThemeId::AfterglowLight,
	);
	assert_shown(&mut light, "dialogs/cancel-light", &[1.0]);
	light.click_named("Cancel the build");
	assert_eq!(heard.lock().unwrap().as_slice(), [true]);
}

#[test]
fn a_build_that_needs_a_download_asks_first() {
	let _serial = serial();
	let (fixture, base) = build_app("a_build_that_needs_a_download_asks_first");
	use_fake(
		fixture.dir.path(),
		&[("FAKE_REMIX_STREAM", stream_path("build-error.jsonl"))],
	);
	let mut ui = shown_tall(
		base.with_check(check_report("check-download.json")),
		ThemeId::Afterglow,
		"en-CA",
		HEIGHT,
	);
	ui.dispatch(Msg::StartBuild(false));
	assert!(
		ui.app().run().is_none(),
		"nothing starts before the dialog answers"
	);
	ui.dispatch(Msg::DownloadAnswered(false));
	ui.pump();
	assert!(ui.app().run().is_none());
}

fn stream_path(name: &str) -> String {
	buildkit::tests_dir()
		.join("streams")
		.join(name)
		.to_string_lossy()
		.to_string()
}

#[test]
fn the_log_keeps_200000_lines_follows_the_tail_and_scrolls_inside_a_frame() {
	let (_fixture, base) = build_app("the_log_keeps_200000_lines");
	let run = BuildRun::new(1, RunKind::Build { test_boot: false });
	let mut ui = shown_tall(base.with_run(run), ThemeId::Afterglow, "en-CA", HEIGHT);
	let lines: Vec<Event> = (1..=200_000)
		.map(|n| Event::Log {
			level: Level::Info,
			text: format!("cabinet: file {n} of 200000"),
			source: Source::Engine,
		})
		.collect();
	let started = Instant::now();
	ui.dispatch(Msg::RunBatch(1, lines, Duration::from_secs(9)));
	let ingest = started.elapsed();
	let run = ui.app().run().unwrap();
	assert_eq!(run.all.len(), 200_000);
	assert!(
		run.all
			.line(199_999)
			.unwrap()
			.1
			.ends_with("file 200000 of 200000")
	);
	// The newest line is the one in view while the view follows the tail.
	let text = ui.a11y_text();
	assert!(
		text.contains("file 200000 of 200000"),
		"the tail is in view"
	);
	assert!(!text.contains("file 1 of 200000"));

	// Scroll up through the log and time what a frame costs: layout, paint and the accessibility tree, as the shell
	// does for every wheel notch.
	let at = ui.rect_named("Open log file");
	let (x, y) = (at.x0 - 300.0, at.y1 + 120.0);
	let mut times = Vec::new();
	for _ in 0..60 {
		let begun = Instant::now();
		ui.wheel(x, y, 0.0, -120.0);
		let _ = ui.display_list();
		times.push(begun.elapsed());
	}
	times.sort();
	let median = times[times.len() / 2];
	let worst = *times.last().unwrap();
	eprintln!(
		"log view, 200,000 lines: ingest {ingest:?}; frame while scrolling median {median:?}, worst {worst:?}"
	);
	assert!(
		median < Duration::from_millis(16),
		"median frame {median:?}"
	);
	let scrolled = ui.a11y_text();
	assert!(
		!scrolled.contains("file 200000 of 200000"),
		"scrolling up left the tail"
	);
}

/// A process the test owns, in its own group, that Cancel must never touch.
fn bystander() -> std::process::Child {
	use std::os::unix::process::CommandExt;
	std::process::Command::new("sleep")
		.arg("120")
		.process_group(0)
		.spawn()
		.unwrap()
}

#[test]
fn cancel_sends_sigterm_to_the_child_only() {
	let _serial = serial();
	let (fixture, base) = build_app("cancel_sends_sigterm_to_the_child_only");
	let log = fixture.dir.path().join("fake.log");
	use_fake(
		fixture.dir.path(),
		&[
			("FAKE_REMIX_MODE", "cancel".into()),
			("FAKE_REMIX_LOG", log.to_string_lossy().to_string()),
		],
	);
	remix_app::child::override_grace(Some(Duration::from_secs(20)));
	let mut other = bystander();
	let mut ui = shown_tall(
		base.with_check(check_report("check-ok.json")),
		ThemeId::Afterglow,
		"en-CA",
		HEIGHT,
	);
	ui.dispatch(Msg::StartBuild(true));
	wait_for(&mut ui, 15, "half the stream", |app| {
		app.run()
			.is_some_and(|run| run.handle.is_some() && run.stages.len() >= 3)
	});
	let pid = ui.app().run().unwrap().handle.as_ref().unwrap().pid();
	ui.dispatch(Msg::CancelAnswered(true));
	wait_for(&mut ui, 15, "the run to end", |app| {
		app.run().is_some_and(|run| !run.running())
	});
	let run = ui.app().run().unwrap();
	assert_eq!(
		run.outcome.as_ref().map(|(outcome, _)| *outcome),
		Some(Outcome::Cancelled)
	);
	assert!(
		!run.forced,
		"the child ended on SIGTERM, so nothing was forced"
	);
	let fake = std::fs::read_to_string(&log).unwrap();
	assert!(fake.contains(&format!("pid {pid} ")), "{fake}");
	assert!(fake.contains("sigterm"), "{fake}");
	assert!(alive(other.id()), "an unrelated child survives");
	assert_shown(&mut ui, "build/cancelled", &[1.0]);
	let _ = other.kill();
	let _ = other.wait();
	remix_app::child::override_grace(None);
}

#[test]
fn a_child_that_will_not_stop_has_its_group_killed_after_the_grace_period() {
	let _serial = serial();
	let (fixture, base) = build_app("a_child_that_will_not_stop");
	let log = fixture.dir.path().join("fake.log");
	use_fake(
		fixture.dir.path(),
		&[
			("FAKE_REMIX_MODE", "hang".into()),
			("FAKE_REMIX_LOG", log.to_string_lossy().to_string()),
		],
	);
	remix_app::child::override_grace(Some(Duration::from_millis(600)));
	let mut other = bystander();
	let mut ui = shown_tall(
		base.with_check(check_report("check-ok.json")),
		ThemeId::Afterglow,
		"en-CA",
		HEIGHT,
	);
	ui.dispatch(Msg::StartBuild(true));
	wait_for(&mut ui, 15, "half the stream", |app| {
		app.run()
			.is_some_and(|run| run.handle.is_some() && run.stages.len() >= 3)
	});
	// The grandchild is started a moment after the half-way line; wait for it to be in the fake's log.
	let started = Instant::now();
	let grandchild = loop {
		let text = std::fs::read_to_string(&log).unwrap_or_default();
		if let Some(pid) = text
			.lines()
			.find_map(|line| line.strip_prefix("grandchild "))
		{
			break pid.trim().parse::<u32>().unwrap();
		}
		assert!(started.elapsed() < Duration::from_secs(10), "no grandchild");
		std::thread::sleep(Duration::from_millis(20));
	};
	assert!(alive(grandchild));
	ui.dispatch(Msg::CancelAnswered(true));
	wait_for(&mut ui, 15, "the group to be ended", |app| {
		app.run().is_some_and(|run| !run.running())
	});
	let run = ui.app().run().unwrap();
	assert!(run.forced, "the app says it ended the build");
	assert_eq!(
		run.outcome.as_ref().map(|(outcome, _)| *outcome),
		Some(Outcome::Cancelled)
	);
	let fake = std::fs::read_to_string(&log).unwrap();
	assert!(
		fake.contains("sigterm"),
		"the child got SIGTERM first: {fake}"
	);
	let waited = Instant::now();
	while alive(grandchild) {
		assert!(
			waited.elapsed() < Duration::from_secs(5),
			"the child's group was not ended"
		);
		std::thread::sleep(Duration::from_millis(20));
	}
	assert!(alive(other.id()), "an unrelated child survives");
	let notice = ui.app().notice().expect("a notice").text.resolve();
	assert!(
		notice.contains("did not stop within 30 seconds"),
		"{notice}"
	);
	let _ = other.kill();
	let _ = other.wait();
	remix_app::child::override_grace(None);
}

#[test]
fn a_whole_build_through_the_fake_ends_on_the_result_screen() {
	let _serial = serial();
	let (fixture, base) = build_app("a_whole_build_through_the_fake");
	let folder = fixture.dir.path().join("sunset");
	let template = fixture.dir.path().join("template-out");
	write_out(&template, "verified");
	use_fake(
		fixture.dir.path(),
		&[(
			"FAKE_REMIX_OUT",
			template.join("out").to_string_lossy().to_string(),
		)],
	);
	let mut ui = shown_tall(
		base.with_check(check_report("check-ok.json")),
		ThemeId::Afterglow,
		"en-CA",
		HEIGHT,
	);
	let started = Instant::now();
	ui.dispatch(Msg::StartBuild(true));
	wait_for(&mut ui, 20, "the build to end", |app| {
		app.run().is_some_and(|run| !run.running())
	});
	let run = ui.app().run().unwrap();
	assert_eq!(
		run.outcome.as_ref().map(|(outcome, _)| *outcome),
		Some(Outcome::Verified)
	);
	assert_eq!(run.stages.len(), 11);
	assert_eq!(ui.app().screen(), Screen::Result, "a good build ends on S9");
	assert_eq!(ui.app().receipt().unwrap().outcome, "verified");
	assert!(folder.join("out").join("receipt.json").exists());
	eprintln!(
		"whole replayed build through the app: {:?}",
		started.elapsed()
	);
}

#[test]
fn a_failed_build_through_the_fake_keeps_its_error() {
	let _serial = serial();
	let (fixture, base) = build_app("a_failed_build_through_the_fake");
	use_fake(
		fixture.dir.path(),
		&[("FAKE_REMIX_STREAM", stream_path("build-error.jsonl"))],
	);
	let mut ui = shown_tall(
		base.with_check(check_report("check-ok.json")),
		ThemeId::Afterglow,
		"en-CA",
		HEIGHT,
	);
	ui.dispatch(Msg::StartBuild(false));
	wait_for(&mut ui, 20, "the build to end", |app| {
		app.run().is_some_and(|run| !run.running())
	});
	let run = ui.app().run().unwrap();
	assert_eq!(
		run.outcome.as_ref().map(|(outcome, _)| *outcome),
		Some(Outcome::Failed)
	);
	assert_eq!(run.error.as_ref().unwrap().code, "disk.space");
	assert_eq!(ui.app().screen(), Screen::Build);
}
