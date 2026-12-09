// The screens and dialogs the locale, large-text and accessibility tests draw, each in the state most likely to misbehave.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

#![allow(dead_code)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::buildkit::{self, check_report, stream, write_kit, write_out};
use crate::common::{
	self, Fixture, app, assert_shown, fixture_named, make_remix, overflow, shown_sized,
};
use lintel_core::app::App;
use lintel_core::appearance::Appearance;
use lintel_core::event::Event;
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use remix_app::app::{Msg, RemixBuilder, Screen};
use remix_app::config::Settings;
use remix_app::run::{BuildRun, RunKind};
use remix_app::session::Session;
use remix_events::Event as RunEvent;

pub const HEIGHT: f64 = 1000.0;

/// The screens, each in the state it is most likely to overflow in.
pub const SCREENS: [&str; 21] = [
	"s1-start",
	"s1-start-open",
	"s2-appearance",
	"s3-wallpapers",
	"s4-apps",
	"s4-shortcuts",
	"s4-startup",
	"s4-components",
	"s5-trim",
	"s6-branding",
	"s7-components",
	"s7-files",
	"s7-sources",
	"s7-checks",
	"s8-before",
	"s8-during",
	"s8-failed",
	"s9-result",
	"s9-changes",
	"s9-none",
	"no-remix",
];

/// The dialogs and windows.
pub const DIALOGS: [&str; 13] = [
	"d1-add-files",
	"d1-new-component",
	"d2-download",
	"d3-add-shortcut",
	"d4-cancel",
	"d5-error",
	"d5-error-details",
	"d6-fetch",
	"preferences",
	"shortcuts",
	"about",
	"commands",
	"d3-add-shortcut-filled",
];

pub fn set_text_scale<A: App>(ui: &mut Harness<A>, scale: f32) {
	if (scale - 1.0).abs() > f32::EPSILON {
		ui.event(Event::Appearance(Appearance {
			text_scale: scale,
			..Appearance::default()
		}));
		ui.pump();
	}
}

/// A remix with a pattern's files and a wallpaper of the person's own, for S2 to S6.
fn screens_fixture(name: &str) -> (Fixture, std::path::PathBuf) {
	let fixture = fixture_named(name);
	let folder = make_remix(&fixture, "quill-style", "Sunset");
	let mut session = Session::open(&folder).unwrap();
	let picture = fixture.dir.path().join("Lake.bmp");
	std::fs::write(&picture, common::bmp(64, 48, [30, 110, 170])).unwrap();
	session
		.add_wallpaper(
			&picture,
			&common::bmp(64, 48, [30, 110, 170]),
			"Lake",
			None,
			true,
		)
		.unwrap();
	session.set("remix.author", "Scott Morris").unwrap();
	(fixture, folder)
}

/// A remix with a component, two files and a kit in its work folder, for S7.
fn licences_app(name: &str, tab: usize, width: f64) -> (Fixture, Harness<RemixBuilder>) {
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
	let mut ui = shown_sized(
		app,
		ThemeId::Afterglow,
		remix_app::i18n::locale(),
		width,
		HEIGHT,
	);
	ui.dispatch(Msg::LicTab(tab));
	(fixture, ui)
}

fn common_png() -> std::path::PathBuf {
	let path = std::path::Path::new("/tmp/remix-app-tests/shot-install.png");
	std::fs::create_dir_all(path.parent().unwrap()).unwrap();
	std::fs::write(path, buildkit::png([20, 40, 90], [90, 140, 200])).unwrap();
	path.to_path_buf()
}

/// The screen called `case`, in the locale already set.
pub fn screen(case: &str, locale: &str, width: f64) -> Harness<RemixBuilder> {
	let tall = |app: RemixBuilder| shown_sized(app, ThemeId::Afterglow, locale, width, HEIGHT);
	let id = case.replace('-', "_");
	match case {
		"s1-start" | "no-remix" => {
			let screen = if case == "no-remix" {
				Screen::Appearance
			} else {
				Screen::Start
			};
			tall(app(None, screen))
		}
		"s1-start-open" => {
			let (_fixture, folder) = screens_fixture(&format!("locales_{id}"));
			tall(app(Some(&folder), Screen::Start).refreshed())
		}
		"s2-appearance" | "s3-wallpapers" | "s4-apps" | "s4-shortcuts" | "s4-startup"
		| "s4-components" | "s5-trim" | "s6-branding" => {
			let (_fixture, folder) = screens_fixture(&format!("locales_{id}"));
			let which = match case {
				"s2-appearance" => Screen::Appearance,
				"s3-wallpapers" => Screen::Wallpapers,
				"s5-trim" => Screen::Trim,
				"s6-branding" => Screen::Branding,
				_ => Screen::Apps,
			};
			let mut ui = tall(app(Some(&folder), which));
			match case {
				"s4-shortcuts" => {
					ui.dispatch(Msg::AppsTab(1));
				}
				"s4-startup" => {
					ui.dispatch(Msg::AppsTab(2));
				}
				"s4-components" => {
					ui.dispatch(Msg::AppsTab(3));
				}
				_ => {}
			}
			ui
		}
		"s7-components" | "s7-files" | "s7-sources" | "s7-checks" => {
			let tab = match case {
				"s7-components" => 0,
				"s7-files" => 1,
				"s7-sources" => 2,
				_ => 3,
			};
			let (_fixture, ui) = licences_app(&format!("locales_{id}"), tab, width);
			ui
		}
		"s8-before" => {
			let fixture = fixture_named(&format!("locales_{id}"));
			let folder = make_remix(&fixture, "quill-style", "Sunset");
			tall(app(Some(&folder), Screen::Build).with_check(check_report("check-download.json")))
		}
		"s8-during" => {
			let fixture = fixture_named(&format!("locales_{id}"));
			let folder = make_remix(&fixture, "quill-style", "Sunset");
			let run = BuildRun::new(1, RunKind::Build { test_boot: true });
			let mut ui = tall(app(Some(&folder), Screen::Build).with_run(run));
			let all = stream("build-ok.jsonl");
			let end = all
				.iter()
				.position(
					|event| matches!(event, RunEvent::Log { text, .. } if text == "Setup is copying files"),
				)
				.map_or(all.len(), |i| i + 1);
			ui.dispatch(Msg::RunBatch(
				1,
				all[..end].to_vec(),
				Duration::from_secs(401),
			));
			ui.dispatch(Msg::RunTick(1, Duration::from_secs(401)));
			let picture = remix_app::preview::picture_of(&common_png()).expect("a picture");
			ui.dispatch(Msg::Shot(1, Some(picture)));
			ui
		}
		"s8-failed" => {
			let fixture = fixture_named(&format!("locales_{id}"));
			let folder = make_remix(&fixture, "quill-style", "Sunset");
			let run = BuildRun::new(1, RunKind::Build { test_boot: false });
			let mut ui = tall(app(Some(&folder), Screen::Build).with_run(run));
			ui.dispatch(Msg::RunBatch(
				1,
				stream("build-error.jsonl"),
				Duration::from_secs(3),
			));
			ui.dispatch(Msg::RunEnded(1, Some(1), Duration::from_secs(3)));
			ui
		}
		"s9-result" | "s9-changes" | "s9-none" => {
			let fixture = fixture_named(&format!("locales_{id}"));
			let folder = make_remix(&fixture, "quill-style", "Sunset");
			if case != "s9-none" {
				write_out(&folder, "verified");
			}
			let mut ui = tall(app(Some(&folder), Screen::Result).refreshed());
			if case == "s9-changes" {
				ui.dispatch(Msg::ShowChanges(true));
			}
			ui
		}
		other => panic!("no screen called {other}"),
	}
}

type Heard<T> = Arc<Mutex<Vec<T>>>;

fn sink<T: Send + 'static>() -> (Heard<T>, Arc<dyn Fn(T) + Send + Sync>) {
	let heard: Heard<T> = Arc::default();
	let record = Arc::clone(&heard);
	(
		heard,
		Arc::new(move |answer| record.lock().unwrap().push(answer)),
	)
}

/// A dialog's window, at the size the main window would open it for text at `scale`.
fn window<A: App>(app: A, size: (f64, f64), locale: &str, scale: f32) -> Harness<A> {
	let grow = f64::from(scale.clamp(1.0, 2.0));
	let ui = Harness::builder()
		.size(size.0 * grow, size.1 * grow)
		.theme(ThemeId::Afterglow)
		.locale(locale)
		.build(app);
	remix_app::i18n::set_locale(locale);
	ui
}

/// What the checks need of a window, without its app's type.
pub trait Probe {
	/// Draws the window at this text scale against its goldens and returns what spills.
	fn show(&mut self, key: &str, scale: f32) -> Vec<String>;
	/// The interactive nodes that have no name.
	fn unnamed(&mut self) -> Vec<String>;
}

impl<A: App> Probe for Harness<A> {
	fn show(&mut self, key: &str, scale: f32) -> Vec<String> {
		set_text_scale(self, scale);
		assert_shown(self, key, &[1.0]);
		overflow(self)
	}

	fn unnamed(&mut self) -> Vec<String> {
		crate::common::unnamed_interactive(self)
	}
}

/// The dialog called `case` as a [`Probe`].
pub fn dialog_probe(case: &str, locale: &str, scale: f32) -> Box<dyn Probe> {
	use remix_app::dialogs::add_files::{self, AddFiles};
	use remix_app::dialogs::add_shortcut::{self, AddShortcut};
	use remix_app::dialogs::cancel::{self, CancelBuild};
	use remix_app::dialogs::consent::{self, Consent};
	use remix_app::dialogs::error::{self, ErrorDialog};
	use remix_app::dialogs::fetch::{self, FetchSources};
	use remix_app::dialogs::preferences::{self, Preferences};
	let items = || {
		vec![
			consent::Item {
				what: "Base disc: Afterglow for ReactOS v0.2.0".into(),
				size: "455 MB".into(),
				host: "github.com".into(),
			},
			consent::Item {
				what: "Wine Gecko 2.40".into(),
				size: "48 MB".into(),
				host: "dl.winehq.org".into(),
			},
		]
	};
	let error_event = || -> remix_events::ErrorEvent {
		serde_json::from_value(serde_json::json!({
			"code": "disk.space", "message": "no room", "detail": "df said 9 GB",
			"args": {"need": "18 GB", "path": "/home", "have": "9 GB"}
		}))
		.unwrap()
	};
	match case {
		"d1-add-files" | "d1-new-component" => {
			let (_, answer) = sink::<Option<add_files::Request>>();
			let dialog = AddFiles::new(
				vec![("sunset-tools".to_string(), "Sunset tools".to_string())],
				answer,
			)
			.with_files(vec![
				std::path::PathBuf::from("/tmp/README.TXT"),
				std::path::PathBuf::from("/tmp/Microsoft.VC90.dll"),
			]);
			let mut ui = window(dialog, add_files::SIZE, locale, scale);
			if case == "d1-new-component" {
				ui.click_named(&remix_app::i18n::s(remix_app::i18n::msg::ADD_FILES_NEW));
			}
			Box::new(ui)
		}
		"d2-download" => {
			let (_, answer) = sink::<bool>();
			let dialog = Consent::new(items(), "/home/scott/.cache/remix-builder".into(), answer);
			Box::new(window(dialog, consent::SIZE, locale, scale))
		}
		"d3-add-shortcut" | "d3-add-shortcut-filled" => {
			let (_, answer) = sink::<Option<add_shortcut::Request>>();
			let mut ui = window(AddShortcut::new(answer), add_shortcut::SIZE, locale, scale);
			if case == "d3-add-shortcut-filled" {
				ui.click_named(&remix_app::i18n::s(remix_app::i18n::msg::SHORTCUT_NAME));
				ui.type_text("Sunset tools");
			}
			Box::new(ui)
		}
		"d4-cancel" => {
			let (_, answer) = sink::<bool>();
			Box::new(window(
				CancelBuild::new(answer),
				cancel::SIZE,
				locale,
				scale,
			))
		}
		"d5-error" | "d5-error-details" => {
			let (_, answer) = sink::<error::Answer>();
			let mut ui = window(
				ErrorDialog::new(&error_event(), answer),
				error::SIZE,
				locale,
				scale,
			);
			if case == "d5-error-details" {
				ui.click_named(&remix_app::i18n::s(remix_app::i18n::msg::ERROR_DETAILS));
			}
			Box::new(ui)
		}
		"d6-fetch" => {
			let (_, answer) = sink::<bool>();
			let dialog = FetchSources::new(
				items(),
				"503 MB".into(),
				"/home/scott/.cache/remix-builder/sources".into(),
				answer,
			);
			Box::new(window(dialog, fetch::SIZE, locale, scale))
		}
		"preferences" => {
			let (_, answer) = sink::<Option<Settings>>();
			Box::new(window(
				Preferences::new(Settings::default(), answer),
				preferences::SIZE,
				locale,
				scale,
			))
		}
		"shortcuts" | "commands" => {
			let commands = [
				"remix set appearance.scheme ember".to_string(),
				"remix add wallpaper Lake.bmp --default".to_string(),
			];
			let (spec, text) = if case == "shortcuts" {
				(
					remix_app::dialogs::shortcuts_spec(),
					remix_app::keys::help_text(),
				)
			} else {
				(
					remix_app::dialogs::commands_spec(&commands),
					remix_app::dialogs::commands_text(&commands),
				)
			};
			let size = spec.window_size();
			let (_, answer) = sink::<lintel_widgets::dialog::DialogAnswer>();
			Box::new(window(
				remix_app::dialogs::text_window::TextWindow::new(spec, text, answer),
				size,
				locale,
				scale,
			))
		}
		"about" => {
			let spec = remix_app::dialogs::about_spec();
			let size = spec.window_size();
			let (_, answer) = sink::<lintel_widgets::dialog::DialogAnswer>();
			Box::new(window(
				lintel_widgets::dialog::MessageDialog::new(spec, remix_app::dialogs::STYLE, answer),
				size,
				locale,
				scale,
			))
		}
		other => panic!("no dialog called {other}"),
	}
}
