// The second usability fixes: the theme applies at once, dialogs keep their buttons on screen, the shortcut form says
// what it needs and the preview hides the stock icons.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Five behaviours a first-time user depends on. Preferences' theme applies to the open window, and "Follow the system"
//! follows the desktop's scheme where the desktop reports one (RMX-357); a dialog whose form is taller than its window
//! scrolls the form and keeps its buttons in view, also at 200% text (RMX-358); the shortcut form names the empty field
//! beside it and shows an example path (RMX-359); the light theme's navigation and buttons meet WCAG AA text contrast in
//! every theme and state (RMX-360); and the Appearance preview hides the stock icons when the recipe does (RMX-361).

mod common;

use std::sync::{Arc, Mutex};

use common::{assert_shown, fixture, make_remix, shown};
use lintel_core::app::App;
use lintel_core::appearance::Appearance;
use lintel_core::event::Event;
use lintel_core::task::ThemeRequest;
use lintel_test::Harness;
use lintel_tokens::{Scheme, Theme, ThemeId, contrast};
use remix_app::app::{Msg, RemixBuilder, Screen, resolved_theme, theme_request};
use remix_app::config::{Settings, ThemeChoice};
use remix_app::dialogs::add_files::{self, AddFiles};
use remix_app::dialogs::add_shortcut::{self, AddShortcut};
use remix_app::dialogs::preferences::{self, Preferences};
use remix_app::i18n;
use remix_app::session::Session;

fn appearance(scheme: Option<Scheme>, text_scale: f32) -> Event {
	Event::Appearance(Appearance {
		scheme,
		text_scale,
		..Appearance::default()
	})
}

fn settings(theme: ThemeChoice) -> Settings {
	Settings {
		theme,
		..Settings::default()
	}
}

fn window<A: App>(app: A, size: (f64, f64), theme: ThemeId) -> Harness<A> {
	let ui = Harness::builder()
		.size(size.0, size.1)
		.theme(theme)
		.locale("en-CA")
		.build(app);
	i18n::set_locale("en-CA");
	ui
}

// QA-8: the theme applies at once.

#[test]
fn a_choice_names_the_theme_the_desktop_scheme_decides_for_the_system() {
	use ThemeChoice::{Dark, Light, System};
	assert_eq!(
		resolved_theme(System, Some(Scheme::Light)),
		ThemeId::AfterglowLight
	);
	assert_eq!(
		resolved_theme(System, Some(Scheme::Dark)),
		ThemeId::Afterglow
	);
	assert_eq!(resolved_theme(System, None), ThemeId::Afterglow);
	assert_eq!(
		resolved_theme(Dark, Some(Scheme::Light)),
		ThemeId::Afterglow
	);
	assert_eq!(
		resolved_theme(Light, Some(Scheme::Dark)),
		ThemeId::AfterglowLight
	);
	assert_eq!(theme_request(System), ThemeRequest::System);
	assert_eq!(theme_request(Dark), ThemeRequest::Fixed(ThemeId::Afterglow));
	assert_eq!(
		theme_request(Light),
		ThemeRequest::Fixed(ThemeId::AfterglowLight)
	);
}

#[test]
fn light_in_preferences_turns_the_open_window_light_and_dark_turns_it_back() {
	let _turn = common::locale_turn();
	let mut ui = shown(
		RemixBuilder::new(Settings::default(), false),
		ThemeId::Afterglow,
		"en-CA",
	);
	let dark = ui.runtime().theme().ground();
	ui.dispatch(Msg::PreferencesAnswered(Some(settings(ThemeChoice::Light))));
	ui.pump();
	let light = ui.runtime().theme().ground();
	assert_ne!(light, dark, "the main window changed at once");
	assert_eq!(ui.app().theme(), ThemeId::AfterglowLight);
	ui.dispatch(Msg::PreferencesAnswered(Some(settings(ThemeChoice::Dark))));
	ui.pump();
	assert_eq!(ui.runtime().theme().ground(), dark);
	assert_eq!(ui.app().theme(), ThemeId::Afterglow);
}

#[test]
fn follow_the_system_follows_the_desktop_and_dark_ignores_it() {
	let _turn = common::locale_turn();
	let mut follow = shown(
		RemixBuilder::new(settings(ThemeChoice::System), false),
		ThemeId::Afterglow,
		"en-CA",
	);
	let dark = follow.runtime().theme().ground();
	follow.event(appearance(Some(Scheme::Light), 1.0));
	follow.pump();
	assert_ne!(
		follow.runtime().theme().ground(),
		dark,
		"the desktop is light"
	);
	assert_eq!(follow.app().theme(), ThemeId::AfterglowLight);
	follow.event(appearance(Some(Scheme::Dark), 1.0));
	follow.pump();
	assert_eq!(
		follow.runtime().theme().ground(),
		dark,
		"and now dark again"
	);

	let mut chosen = shown(
		RemixBuilder::new(settings(ThemeChoice::Dark), false),
		ThemeId::Afterglow,
		"en-CA",
	);
	chosen.event(appearance(Some(Scheme::Light), 1.0));
	chosen.pump();
	assert_eq!(
		chosen.runtime().theme().ground(),
		dark,
		"a chosen dark theme stays dark on a light desktop"
	);
	assert_eq!(chosen.app().theme(), ThemeId::Afterglow);
}

#[test]
fn choosing_the_system_in_preferences_follows_the_desktop_scheme_already_reported() {
	let _turn = common::locale_turn();
	let mut ui = shown(
		RemixBuilder::new(settings(ThemeChoice::Dark), false),
		ThemeId::Afterglow,
		"en-CA",
	);
	let dark = ui.runtime().theme().ground();
	ui.event(appearance(Some(Scheme::Light), 1.0));
	ui.pump();
	assert_eq!(
		ui.runtime().theme().ground(),
		dark,
		"Dark ignores the desktop"
	);
	ui.dispatch(Msg::PreferencesAnswered(Some(settings(
		ThemeChoice::System,
	))));
	ui.pump();
	assert_ne!(ui.runtime().theme().ground(), dark, "the desktop is light");
	assert_eq!(ui.app().theme(), ThemeId::AfterglowLight);
}

#[test]
fn follow_the_system_says_so_when_the_desktop_does_not_report_a_scheme() {
	let _turn = common::locale_turn();
	let build = |known: bool| {
		let (_, answer): (Arc<Mutex<Vec<Option<Settings>>>>, _) = {
			let heard: Arc<Mutex<Vec<Option<Settings>>>> = Arc::default();
			let record = Arc::clone(&heard);
			(
				heard,
				Arc::new(move |answer| record.lock().unwrap().push(answer))
					as Arc<dyn Fn(Option<Settings>) + Send + Sync>,
			)
		};
		let dialog =
			Preferences::new(settings(ThemeChoice::System), answer).desktop_scheme_known(known);
		let mut ui = window(dialog, preferences::SIZE, ThemeId::Afterglow);
		ui.a11y_text()
	};
	let unknown = build(false);
	assert!(
		unknown.contains("Your desktop does not say whether it is light or dark"),
		"{unknown}"
	);
	let known = build(true);
	assert!(!known.contains("does not say whether"), "{known}");
}

// QA-9: the buttons stay in view.

fn in_window<A: App>(ui: &mut Harness<A>, name: &str) {
	let size = ui.size();
	let rect = ui.rect_named(name);
	assert!(
		rect.y0 >= 0.0 && rect.y1 <= size.height && rect.x1 <= size.width,
		"{name} is at {rect:?} in a {size:?} window"
	);
}

fn add_files_dialog() -> AddFiles {
	let answer: Arc<dyn Fn(Option<add_files::Request>) + Send + Sync> = Arc::new(|_| {});
	AddFiles::new(Vec::new(), answer).with_files(vec!["/tmp/TOOL.EXE".into()])
}

#[test]
fn add_files_keeps_add_and_cancel_in_view_with_a_source_address() {
	let _turn = common::locale_turn();
	let mut ui = window(add_files_dialog(), add_files::SIZE, ThemeId::Afterglow);
	ui.click_named("Add new licence details");
	ui.click_named("It is online");
	assert!(ui.a11y_text().contains("Web address"));
	in_window(&mut ui, "Add");
	in_window(&mut ui, "Cancel");
	assert_shown(&mut ui, "dialogs/add-files-source", &[1.0]);
}

#[test]
fn add_files_keeps_its_buttons_in_view_at_200_percent_text_and_the_form_scrolls() {
	let _turn = common::locale_turn();
	let size = (add_files::SIZE.0 * 2.0, add_files::SIZE.1 * 2.0);
	let mut ui = window(add_files_dialog(), size, ThemeId::Afterglow);
	ui.event(appearance(None, 2.0));
	ui.click_named("Add new licence details");
	ui.click_named("It is online");
	in_window(&mut ui, "Add");
	in_window(&mut ui, "Cancel");
	// A window that is much too short for the form still shows the buttons; the form scrolls under them.
	let mut short = window(
		add_files_dialog(),
		(add_files::SIZE.0, 380.0),
		ThemeId::Afterglow,
	);
	short.click_named("Add new licence details");
	short.click_named("It is online");
	in_window(&mut short, "Add");
	in_window(&mut short, "Cancel");
}

#[test]
fn preferences_and_add_shortcut_keep_their_buttons_in_a_short_window() {
	let _turn = common::locale_turn();
	let answer: Arc<dyn Fn(Option<Settings>) + Send + Sync> = Arc::new(|_| {});
	let mut prefs = window(
		Preferences::new(Settings::default(), answer),
		(preferences::SIZE.0, 300.0),
		ThemeId::Afterglow,
	);
	in_window(&mut prefs, "OK");
	let answer: Arc<dyn Fn(Option<add_shortcut::Request>) + Send + Sync> = Arc::new(|_| {});
	let mut shortcut = window(
		AddShortcut::new(answer),
		(add_shortcut::SIZE.0, 300.0),
		ThemeId::Afterglow,
	);
	in_window(&mut shortcut, "Add");
}

// QA-10: the shortcut form.

#[test]
fn the_shortcut_form_names_each_empty_field_beside_it_and_gives_an_example() {
	let _turn = common::locale_turn();
	let heard: Arc<Mutex<Vec<Option<add_shortcut::Request>>>> = Arc::default();
	let record = Arc::clone(&heard);
	let mut ui = window(
		AddShortcut::new(Arc::new(move |answer| record.lock().unwrap().push(answer))),
		add_shortcut::SIZE,
		ThemeId::Afterglow,
	);
	let text = ui.a11y_text();
	assert!(
		text.contains(r"C:\\ReactOS\\system32\\notepad.exe"),
		"{text}"
	);
	assert!(!text.contains("Browse"), "{text}");
	ui.click_named("Add");
	let text = ui.a11y_text();
	assert!(text.contains("Type a name for the shortcut."), "{text}");
	assert!(
		text.contains("Type the path of the program the shortcut starts."),
		"both empty fields are named at once: {text}"
	);
	assert!(heard.lock().unwrap().is_empty());
	assert_shown(&mut ui, "dialogs/add-shortcut-missing", &[1.0]);
	ui.click_named("Name");
	ui.type_text("Notepad");
	let text = ui.a11y_text();
	assert!(!text.contains("Type a name for the shortcut."), "{text}");
	assert!(text.contains("Type the path of the program"), "{text}");
}

// QA-12: contrast.

#[test]
fn the_navigation_text_reads_in_every_theme_on_the_rail_the_hover_and_the_chosen_row() {
	for id in ThemeId::ALL {
		let theme = Theme::load(id).expect("a shipped theme");
		let rail = theme.flatten(theme.chrome.bg_settings_nav);
		let text = theme.flatten(theme.nav_text());
		assert!(contrast(text, rail) >= 4.5, "{} on the rail", id.as_str());
		let hover = theme.surface.hover.over(rail);
		assert!(contrast(text, hover) >= 4.5, "{} hovered", id.as_str());
		let chosen = theme.chrome.accent_soft.over(rail);
		assert!(
			contrast(theme.flatten(theme.text.bright), chosen) >= 4.5,
			"{} chosen",
			id.as_str()
		);
	}
}

#[test]
fn the_light_theme_overrides_the_dark_navigation_colour() {
	let theme = Theme::load(ThemeId::AfterglowLight).expect("light");
	assert_ne!(theme.nav_text(), theme.text.nav);
	let dark = Theme::load(ThemeId::Afterglow).expect("dark");
	assert_eq!(dark.nav_text(), dark.text.nav);
}

// QA-13: the preview hides the stock icons.

#[test]
fn ticking_hide_the_stock_icons_redraws_the_preview_without_them() {
	let _turn = common::locale_turn();
	let fixture = fixture();
	let folder = make_remix(&fixture, "afterglow", "Sunset");
	let schema =
		remix_model::Schema::from_json(include_str!("../../../engine/schema/recipe-schema.json"))
			.unwrap();
	let opened = Session::open_with(&folder, Arc::new(schema)).unwrap();
	let app = RemixBuilder::new(Settings::default(), false)
		.with_inline_preview()
		.with_session(opened)
		.on_screen(Screen::Appearance);
	let mut ui = shown(app, ThemeId::Afterglow, "en-CA");
	let before = ui.app().preview().picture.clone().expect("a preview");
	let scheme = ui.app().session().unwrap().string("appearance.scheme");
	let plain = |hide: bool| {
		remix_app::preview::draw(&remix_preview::DesktopSpec {
			scheme: scheme.clone(),
			hide_stock_icons: hide,
			..remix_preview::DesktopSpec::default()
		})
		.unwrap()
	};
	assert_eq!(before, plain(false), "the stock icons show to begin with");
	ui.click_named("Hide the standard desktop icons");
	ui.pump();
	assert!(ui.app().session().unwrap().flag("desktop.hide_icons"));
	let after = ui.app().preview().picture.clone().expect("a preview");
	assert_ne!(before, after, "the preview was drawn again");
	assert_eq!(after, plain(true), "an empty desktop, not the stand-ins");
	ui.click_named("Hide the standard desktop icons");
	ui.pump();
	assert_eq!(ui.app().preview().picture.clone().unwrap(), before);
}

#[test]
fn the_preview_spec_follows_the_recipe() {
	let fixture = fixture();
	let folder = make_remix(&fixture, "dark", "Sunset");
	let schema =
		remix_model::Schema::from_json(include_str!("../../../engine/schema/recipe-schema.json"))
			.unwrap();
	let session = Session::open_with(&folder, Arc::new(schema)).unwrap();
	assert!(
		session.flag("desktop.hide_icons"),
		"the dark pattern hides them"
	);
	assert!(remix_app::preview::spec_for(&session).hide_stock_icons);
}
