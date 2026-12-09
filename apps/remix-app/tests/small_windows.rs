// Small windows: every screen at 900 by 600 and at the window's smallest size reflows, and nothing is cut off.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The content column follows the window (QA-11): pattern cards and the two-column pages wrap, tables stack a row's cells when
//! they do not fit, and a form row puts its label above its control. Every screen, each tab of Apps and files and of Licences
//! and sources, is drawn at 900 by 600 and at the smallest size in the headless harness, and no control, label or run of text
//! reaches past the window's edge. Goldens are in `tests/golden/small/`.

mod common;

use std::path::PathBuf;

use common::{
	Fixture, app, assert_shown, bmp, fixture_named, labels_saying, locale_turn, make_remix,
	overflow, shown_sized,
};
use lintel_core::app::App;
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use remix_app::app::{Msg, RemixBuilder, Screen};
use remix_app::session::Session;

/// The window's smallest logical size (`MIN_SIZE` in `main.rs`).
const SMALL: (f64, f64) = (720.0, 520.0);

/// The size of the small window the goldens are drawn at.
const NARROW: (f64, f64) = (900.0, 600.0);

/// A remix with a wallpaper, a shortcut, a program at logon and a file of its own: every table has a row.
fn furnished(fixture: &Fixture) -> PathBuf {
	let folder = make_remix(fixture, "afterglow", "Sunset");
	let mut session = Session::open(&folder).unwrap();
	let picture = fixture.dir.path().join("Lake.bmp");
	std::fs::write(&picture, bmp(64, 48, [30, 110, 170])).unwrap();
	session
		.add_wallpaper(&picture, &bmp(64, 48, [30, 110, 170]), "Lake", None, true)
		.unwrap();
	session.set("remix.author", "Scott Morris").unwrap();
	session
		.add_shortcut(remix_model::ShortcutSpec {
			name: "Notepad".into(),
			target: "C:\\ReactOS\\system32\\notepad.exe".into(),
			..remix_model::ShortcutSpec::default()
		})
		.unwrap();
	session
		.add_startup("Sunset tool", "C:\\Sunset\\tool.exe")
		.unwrap();
	let notes = fixture.dir.path().join("README.TXT");
	std::fs::write(&notes, b"read me").unwrap();
	session.add_file(&notes, "Sunset/README.TXT", None).unwrap();
	folder
}

fn at<A: App>(app: A, size: (f64, f64)) -> Harness<A> {
	shown_sized(app, ThemeId::Afterglow, "en-CA", size.0, size.1)
}

/// Every control, label and heading the tree holds that reaches past the window's right or left edge.
fn reaching<A: App>(ui: &mut Harness<A>) -> Vec<String> {
	let width = ui.size().width;
	ui.runtime()
		.accessibility()
		.nodes
		.iter()
		.filter_map(|(_, node)| {
			let bounds = node.bounds()?;
			(bounds.x0 < -0.5 || bounds.x1 > width + 0.5).then(|| {
				format!(
					"{:?} {:?} {:.0}..{:.0}",
					node.role(),
					node.label().unwrap_or_default(),
					bounds.x0,
					bounds.x1
				)
			})
		})
		.collect()
}

fn screens() -> [(Screen, &'static str); 9] {
	[
		(Screen::Start, "start"),
		(Screen::Appearance, "appearance"),
		(Screen::Wallpapers, "wallpapers"),
		(Screen::Apps, "apps"),
		(Screen::Trim, "trim"),
		(Screen::Branding, "branding"),
		(Screen::Licences, "licences"),
		(Screen::Build, "build"),
		(Screen::Result, "result"),
	]
}

#[test]
fn every_screen_fits_a_small_window_and_the_smallest() {
	let _turn = locale_turn();
	let fixture = fixture_named("sw_every");
	let folder = furnished(&fixture);
	for size in [NARROW, SMALL] {
		for (screen, name) in screens() {
			let mut ui = at(app(Some(&folder), screen).refreshed(), size);
			let found = reaching(&mut ui);
			assert!(
				found.is_empty(),
				"{name} at {size:?} reaches past the window: {found:?}"
			);
			let spilled = overflow(&mut ui);
			assert!(
				spilled.is_empty(),
				"{name} at {size:?} spills text: {spilled:?}"
			);
		}
	}
}

#[test]
fn each_tab_of_apps_and_licences_fits_the_smallest_window() {
	let _turn = locale_turn();
	let fixture = fixture_named("sw_tabs");
	let folder = furnished(&fixture);
	for (screen, tabs, message) in [
		(Screen::Apps, 4, Msg::AppsTab as fn(usize) -> Msg),
		(Screen::Licences, 4, Msg::LicTab as fn(usize) -> Msg),
	] {
		for tab in 0..tabs {
			for size in [NARROW, SMALL] {
				let mut ui = at(app(Some(&folder), screen).refreshed(), size);
				ui.dispatch(message(tab));
				let found = reaching(&mut ui);
				assert!(
					found.is_empty(),
					"{screen:?} tab {tab} at {size:?} reaches past the window: {found:?}"
				);
				let spilled = overflow(&mut ui);
				assert!(
					spilled.is_empty(),
					"{screen:?} tab {tab} at {size:?} spills text: {spilled:?}"
				);
			}
		}
	}
}

#[test]
fn the_small_window_draws_as_recorded() {
	let _turn = locale_turn();
	let fixture = fixture_named("sw_golden");
	let folder = furnished(&fixture);
	for (screen, name) in [
		(Screen::Start, "start"),
		(Screen::Appearance, "appearance"),
		(Screen::Wallpapers, "wallpapers"),
		(Screen::Trim, "trim"),
		(Screen::Branding, "branding"),
		(Screen::Build, "build"),
	] {
		let mut ui = at(app(Some(&folder), screen).refreshed(), NARROW);
		assert_shown(&mut ui, &format!("small/{name}"), &[1.0]);
	}
	let mut files = at(app(Some(&folder), Screen::Licences).refreshed(), NARROW);
	files.dispatch(Msg::LicTab(1));
	assert_shown(&mut files, "small/licences-your-files", &[1.0]);
	let mut smallest = at(app(Some(&folder), Screen::Appearance).refreshed(), SMALL);
	assert_shown(&mut smallest, "small/appearance-smallest", &[1.0]);
}

#[test]
fn the_pattern_cards_wrap_and_stay_level() {
	let _turn = locale_turn();
	let mut wide = at(app(None, Screen::Start), (1180.0, 760.0));
	let mut narrow = at(app(None, Screen::Start), NARROW);
	let mut smallest = at(app(None, Screen::Start), SMALL);
	let rows = |ui: &mut Harness<RemixBuilder>| -> usize {
		let mut tops: Vec<i64> = ui
			.runtime()
			.accessibility()
			.nodes
			.iter()
			.filter(|(_, node)| {
				node.role() == accesskit::Role::Button
					&& node.label().is_some_and(|label| {
						label.starts_with("Use ") || label.contains("selected")
					})
			})
			.filter_map(|(_, node)| node.bounds().map(|bounds| bounds.y0.round() as i64))
			.collect();
		tops.sort_unstable();
		tops.dedup();
		tops.len()
	};
	let (wide_rows, narrow_rows, smallest_rows) =
		(rows(&mut wide), rows(&mut narrow), rows(&mut smallest));
	assert!(
		wide_rows < narrow_rows,
		"the cards take more rows in a narrower window: {wide_rows} then {narrow_rows}"
	);
	assert!(
		narrow_rows <= smallest_rows,
		"and no fewer in the smallest: {narrow_rows} then {smallest_rows}"
	);
}

#[test]
fn a_table_that_does_not_fit_stacks_its_rows_and_keeps_its_buttons() {
	let _turn = locale_turn();
	let fixture = fixture_named("sw_table");
	let folder = furnished(&fixture);
	let mut wide = at(
		app(Some(&folder), Screen::Licences).refreshed(),
		(1180.0, 760.0),
	);
	let mut narrow = at(app(Some(&folder), Screen::Licences).refreshed(), SMALL);
	wide.dispatch(Msg::LicTab(1));
	narrow.dispatch(Msg::LicTab(1));
	let buttons = |ui: &mut Harness<RemixBuilder>| {
		ui.names()
			.iter()
			.filter(|name| name.starts_with("Add licence…"))
			.count()
	};
	assert_eq!(
		buttons(&mut wide),
		2,
		"a button for each file when the table fits"
	);
	assert_eq!(buttons(&mut narrow), 2, "and when its rows are stacked");
	let heading = "File on the installed system";
	assert_eq!(
		labels_saying(&mut wide, heading),
		1,
		"the heading row shows when the table fits"
	);
	assert_eq!(
		labels_saying(&mut narrow, heading),
		0,
		"a stacked table has no heading row"
	);
}

#[test]
fn a_form_row_puts_its_label_above_its_control_when_narrow() {
	let _turn = locale_turn();
	let fixture = fixture_named("sw_form");
	let folder = furnished(&fixture);
	let mut wide = at(
		app(Some(&folder), Screen::Branding).refreshed(),
		(1180.0, 760.0),
	);
	let mut narrow = at(app(Some(&folder), Screen::Branding).refreshed(), SMALL);
	let beside = wide.rect_named("Author");
	let under = narrow.rect_named("Author");
	let label_wide = label_of(&mut wide, "Author");
	let label_narrow = label_of(&mut narrow, "Author");
	assert!(
		(label_wide.y0 - beside.y0).abs() < 20.0,
		"beside its control when there is room"
	);
	assert!(
		label_narrow.y1 <= under.y0 + 1.0,
		"above its control when there is not: {label_narrow:?} {under:?}"
	);
}

/// The visible label with this text, as opposed to the control of the same name.
fn label_of<A: App>(ui: &mut Harness<A>, text: &str) -> lintel_core::geometry::Rect {
	ui.runtime()
		.accessibility()
		.nodes
		.iter()
		.find(|(_, node)| node.role() == accesskit::Role::Label && node.value() == Some(text))
		.and_then(|(_, node)| node.bounds())
		.map(|bounds| lintel_core::geometry::Rect::new(bounds.x0, bounds.y0, bounds.x1, bounds.y1))
		.unwrap_or_else(|| panic!("no label says {text:?}"))
}

#[test]
fn the_keyboard_shortcuts_window_fits_the_smallest_main_window_and_scrolls() {
	let spec = remix_app::dialogs::shortcuts_spec();
	let (_, height) = spec.window_size();
	assert!(height <= remix_app::dialogs::text_window::MAX_HEIGHT);
	assert!(
		height < 520.0,
		"it is no taller than the smallest main window"
	);
	// Four lines fit and are sized to; the real keyboard map is longer than the cap and scrolls.
	assert!(
		remix_app::dialogs::text_window::height_for(4)
			< remix_app::dialogs::text_window::MAX_HEIGHT
	);
}

/// A table of one long address in a window that cannot hold its columns.
struct LongAddress;

impl App for LongAddress {
	type Msg = Msg;

	fn update(&mut self, _message: Msg) -> lintel_core::task::Task<Msg> {
		lintel_core::task::Task::none()
	}

	fn view(&self) -> lintel_core::element::Element<Msg> {
		use lintel_core::layout::{Align, column};
		use remix_app::widgets::table::{Col, table, text};
		remix_app::ui::set_room(400.0);
		column([table(
			lintel_i18n::UiText::data("Software"),
			&[
				Col::flexible(lintel_i18n::UiText::data("Name")),
				Col::fixed(lintel_i18n::UiText::data("Licence"), 220.0),
				Col::fixed(lintel_i18n::UiText::data("Source code"), 300.0),
			],
			vec![vec![
				text("ReactOS 0.4.16"),
				text("GPL-2.0-or-later"),
				text(
					"https://github.com/reactos/reactos/tree/822e8647792a2c43f033e3e00ed273d59f163c7b",
				),
			]],
		)])
		.align(Align::Stretch)
	}

	fn title(&self) -> lintel_i18n::UiText {
		lintel_i18n::UiText::data("Table")
	}
}

#[test]
fn a_long_address_in_a_stacked_table_wraps_inside_the_window() {
	let _turn = locale_turn();
	let mut ui = shown_sized(LongAddress, ThemeId::Afterglow, "en-CA", 420.0, 400.0);
	let found = reaching(&mut ui);
	assert!(
		found.is_empty(),
		"the address reaches past the window: {found:?}"
	);
	let spilled = overflow(&mut ui);
	assert!(spilled.is_empty(), "the address spills: {spilled:?}");
}
