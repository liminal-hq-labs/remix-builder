// The frame every screen shares: title bar, menus, the 220 px sidebar, the notice bar and the 28 px status bar.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The window's frame (`docs/app-screens.md`, "The frame"): Lintel's title bar with the app menu button, the menu
//! bar from the same model, the sidebar with the nine screens, the notice bar, the content in a scroll view and the
//! status bar. Its keys are the map in [`crate::keys`]; `F10` or a lone
//! `Alt` opens the menu bar.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Padding, Space, column, row};
use lintel_core::reference::{Label, LabelTone};
use lintel_core::region::{Landmark, Region};
use lintel_i18n::UiText;
use lintel_widgets::app_menu::AppButtonMark;
use lintel_widgets::button::Button;
use lintel_widgets::menu_model::{
	AppMark, Menu, MenuEntry, MenuHeader, MenuItem, MenuModel, Menus, MnemonicMode,
};
use lintel_widgets::ribbon::RibbonIcon;
use lintel_widgets::scroll::scroll_view;
use lintel_widgets::sidebar::{SidebarItem, sidebar};
use lintel_widgets::status_bar::StatusBar;
use lintel_widgets::title_bar::{TitleAlign, TitleBar};

use crate::app::{Msg, Notice, RemixBuilder, Screen};
use crate::art::logo::Logo;
use crate::dialogs::STYLE;
use crate::i18n::{msg, s, t, ui};
use crate::keys::{self, Action};
use crate::ui::CONTENT_WIDTH;

/// The logo in the sidebar's header.
const LOGO_SIDE: f32 = 32.0;

/// The sidebar's width.
pub const SIDEBAR_WIDTH: f32 = 220.0;
/// The title bar's height.
pub const TITLE_HEIGHT: f32 = 40.0;
/// The status bar's height.
pub const STATUS_HEIGHT: f32 = 28.0;
/// The window's width before the shell reports one.
pub const DEFAULT_WIDTH: f32 = 1180.0;
/// What the content column keeps for its padding and the scroll view's gutter.
const CONTENT_INSET: f32 = 56.0;

impl RemixBuilder {
	/// How many warnings or problems the sidebar badges a screen with. WP-RMX-11 fills these in from the checks.
	fn badge(&self, _screen: Screen) -> Option<UiText> {
		None
	}

	fn menu_model(&self) -> MenuModel<Msg> {
		let has = self.session.is_some();
		let undo = match self
			.session
			.as_ref()
			.and_then(|session| session.undo_label())
		{
			Some(label) => t(msg::MENU_UNDO).arg("action", label).ui(),
			None => ui(msg::MENU_UNDO_NONE),
		};
		let redo = match self
			.session
			.as_ref()
			.and_then(|session| session.redo_label())
		{
			Some(label) => t(msg::MENU_REDO).arg("action", label).ui(),
			None => ui(msg::MENU_REDO_NONE),
		};
		let can_undo = self
			.session
			.as_ref()
			.is_some_and(|session| session.undo_depth() > 0);
		let can_redo = self
			.session
			.as_ref()
			.is_some_and(|session| session.redo_label().is_some());
		let recent: Vec<MenuEntry<Msg>> = if self.settings.recent.is_empty() {
			vec![
				MenuItem::new(ui(msg::MENU_RECENT_NONE), Msg::Noop)
					.enabled(false)
					.into(),
			]
		} else {
			self.settings
				.recent
				.iter()
				.enumerate()
				.map(|(index, recent)| {
					MenuItem::new(
						UiText::data(format!("{} — {}", recent.name, recent.path)),
						Msg::OpenRecent(index),
					)
					.into()
				})
				.collect()
		};
		let file = Menu::new(
			ui(msg::MENU_FILE),
			[
				MenuItem::new(ui(msg::MENU_NEW), Msg::Go(Screen::Start))
					.icon(RibbonIcon::Page)
					.shortcut(keys::shortcut(Action::New))
					.into(),
				MenuItem::new(ui(msg::MENU_OPEN), Msg::OpenFolder)
					.icon(RibbonIcon::Open)
					.shortcut(keys::shortcut(Action::Open))
					.into(),
				Menu::new(ui(msg::MENU_OPEN_RECENT), recent)
					.icon(RibbonIcon::Recent)
					.into(),
				MenuEntry::Separator,
				MenuItem::new(ui(msg::MENU_SAVE), Msg::Save)
					.icon(RibbonIcon::Save)
					.shortcut(keys::shortcut(Action::Save))
					.enabled(self.has_unsaved())
					.into(),
				MenuEntry::Separator,
				MenuItem::new(ui(msg::MENU_SHOW_COMMANDS), Msg::ShowCommands)
					.icon(RibbonIcon::Commands)
					.enabled(has)
					.into(),
				MenuEntry::Separator,
				MenuItem::new(ui(msg::MENU_PREFERENCES), Msg::OpenPreferences)
					.icon(RibbonIcon::Preferences)
					.into(),
				MenuItem::new(ui(msg::MENU_QUIT), Msg::Quit)
					.icon(RibbonIcon::Quit)
					.shortcut(keys::shortcut(Action::Quit))
					.into(),
			],
		);
		let edit = Menu::new(
			ui(msg::MENU_EDIT),
			[
				MenuItem::new(undo, Msg::Undo)
					.icon(RibbonIcon::Undo)
					.shortcut(keys::shortcut(Action::Undo))
					.enabled(can_undo)
					.into(),
				MenuItem::new(redo, Msg::Redo)
					.icon(RibbonIcon::Redo)
					.shortcut(keys::shortcut(Action::Redo))
					.enabled(can_redo)
					.into(),
			],
		);
		let view = Menu::new(
			ui(msg::MENU_VIEW),
			[MenuItem::check(
				ui(msg::MENU_MENU_BAR),
				self.menu_bar,
				Msg::MenuBar(!self.menu_bar),
			)
			.icon(RibbonIcon::MenuBar)
			.into()],
		);
		let open = self.session.is_some();
		let running = self.run.as_ref().is_some_and(|run| run.running());
		let build = Menu::new(
			ui(msg::MENU_BUILD),
			[
				MenuItem::new(ui(msg::MENU_CHECK), Msg::Go(Screen::Build))
					.icon(RibbonIcon::Check)
					.enabled(open && !running)
					.into(),
				MenuItem::new(ui(msg::MENU_BUILD_ONLY), Msg::StartBuild(false))
					.icon(RibbonIcon::Build)
					.shortcut(keys::shortcut(Action::Build))
					.enabled(open && !running)
					.into(),
				MenuItem::new(ui(msg::MENU_BUILD_AND_BOOT), Msg::StartBuild(true))
					.icon(RibbonIcon::Play)
					.shortcut(keys::shortcut(Action::BuildAndBoot))
					.enabled(open && !running)
					.into(),
				MenuItem::new(ui(msg::MENU_CANCEL_BUILD), Msg::AskCancel)
					.icon(RibbonIcon::Stop)
					.shortcut(keys::shortcut(Action::Cancel))
					.enabled(running)
					.into(),
			],
		);
		let help = Menu::new(
			ui(msg::MENU_HELP),
			[
				MenuItem::new(ui(msg::MENU_SHORTCUTS), Msg::ShowShortcuts)
					.icon(RibbonIcon::Keyboard)
					.into(),
				MenuItem::new(ui(msg::MENU_ABOUT), Msg::ShowAbout)
					.icon(RibbonIcon::About)
					.into(),
			],
		);
		MenuModel::new([file, edit, view, build, help])
	}

	fn app_entries(&self) -> Vec<MenuEntry<Msg>> {
		vec![
			MenuEntry::Header(MenuHeader::new(
				AppMark::Icon(include_str!("../assets/mark.svg")),
				ui(msg::APP_TITLE),
			)),
			MenuItem::check(
				ui(msg::MENU_MENU_BAR),
				self.menu_bar,
				Msg::MenuBar(!self.menu_bar),
			)
			.icon(RibbonIcon::MenuBar)
			.into(),
			MenuEntry::Separator,
			MenuItem::new(ui(msg::MENU_PREFERENCES), Msg::OpenPreferences)
				.icon(RibbonIcon::Preferences)
				.into(),
			MenuItem::new(ui(msg::MENU_SHORTCUTS), Msg::ShowShortcuts)
				.icon(RibbonIcon::Keyboard)
				.into(),
			MenuItem::new(ui(msg::MENU_ABOUT), Msg::ShowAbout)
				.icon(RibbonIcon::About)
				.into(),
			MenuEntry::Separator,
			MenuItem::new(ui(msg::MENU_QUIT), Msg::Quit)
				.icon(RibbonIcon::Quit)
				.into(),
		]
	}

	/// The app menu button: the app's icon and name, as GNOME and Windows apps show their menu. Its accessible name stays
	/// "Menu"; the window title keeps the open folder's name.
	fn app_button(&self, menus: &Menus<Msg>) -> Element<Msg> {
		match crate::art::logo::title_icon() {
			Some(icon) => menus.app_button_branded(
				ui(msg::MENU_APP),
				AppButtonMark::Picture(icon),
				ui(msg::APP_TITLE),
			),
			None => menus.app_button(ui(msg::MENU_APP)),
		}
	}

	fn base_line(&self) -> String {
		let base = match &self.session {
			Some(session) => {
				let sha = session.folder().base().iso_sha256;
				let short: String = sha.chars().take(8).collect();
				t(msg::STATUS_BASE)
					.arg("title", s(msg::START_BASE_TITLE))
					.arg("sha", format!("{short}…"))
					.resolve()
			}
			None => s(msg::STATUS_BASE_NONE),
		};
		let saved = if self.has_unsaved() {
			s(msg::STATUS_UNSAVED)
		} else if self.session.is_some() {
			s(msg::STATUS_SAVED)
		} else {
			s(msg::STATUS_NO_REMIX)
		};
		let last = match self.receipt.as_ref() {
			Some(receipt) => t(msg::RESULT_STATUS_LAST)
				.arg("outcome", &receipt.outcome)
				.resolve(),
			None => s(msg::STATUS_LAST_BUILD_NONE),
		};
		[base, saved, last].join(" · ")
	}

	/// The sidebar's width: wider as the text scale grows, because a row of the sidebar is one line of a fixed height.
	fn sidebar_width(&self) -> f32 {
		SIDEBAR_WIDTH * (1.0 + (self.appearance.clamped_text_scale().min(2.0) - 1.0) * 0.8)
	}

	fn nav(&self) -> Element<Msg> {
		let width = self.sidebar_width();
		let items = Screen::ALL.iter().map(|screen| {
			let name = format!("{} {}", screen.index() + 1, s(screen.name()));
			let label = match self.badge(*screen) {
				Some(badge) => format!("{name} · {badge}", badge = badge.resolve()),
				None => name,
			};
			SidebarItem::new(UiText::data(label))
		});
		let nav = sidebar(ui(msg::NAV_LABEL), items, self.screen.index(), |index| {
			Msg::Go(Screen::ALL[index])
		})
		.grow(1.0);
		let (name, path) = match &self.session {
			Some(session) => (
				session.title(),
				session.root().to_string_lossy().to_string(),
			),
			None => (s(msg::APP_TITLE), s(msg::STATUS_NO_REMIX)),
		};
		column([
			column([
				row([
					Logo::new(LOGO_SIDE).into(),
					Element::from(Label::new(UiText::data(name)).style("app-subheading"))
						.width(Dim::Px(width - 24.0 - LOGO_SIDE - 12.0)),
				])
				.gap(Space::S3)
				.align(Align::Center),
				Element::from(
					Label::new(UiText::data(path))
						.style("ui-sm")
						.tone(LabelTone::Muted),
				)
				.width(Dim::Px(width - 24.0)),
			])
			.padding(Padding::symmetric(Space::S3, Space::S3))
			.gap(Space::S2),
			nav,
		])
		.width(Dim::Px(width))
		.shrink(0.0)
		.align(Align::Stretch)
		.region(Region::new("sidebar", ui(msg::REGION_SIDEBAR)).landmark(Landmark::Navigation))
	}

	fn notice_bar(&self) -> Option<Element<Msg>> {
		let Notice { text, error } = self.notice.as_ref()?;
		let text = text.resolve();
		let mark = if *error { "×" } else { "✓" };
		let word = s(msg::APPS_DISMISS);
		Some(
			row([
				if *error {
					Label::new(UiText::data(mark)).tone(LabelTone::Error)
				} else {
					Label::new(UiText::data(mark))
				}
				.into(),
				Element::from(Label::new(UiText::data(text)))
					.max_width(Dim::Px(CONTENT_WIDTH - 220.0))
					.min_width(Dim::Px(0.0))
					.grow(1.0),
				Element::from(Button::new(UiText::data(word)).on_press(Msg::Dismiss)).shrink(0.0),
			])
			.gap(Space::S3)
			.align(Align::Center)
			.padding(Padding::symmetric(Space::S5, Space::S2)),
		)
	}

	/// The window's content.
	pub(crate) fn window(&self) -> Element<Msg> {
		crate::widgets::table::set_text_scale(self.appearance.clamped_text_scale());
		crate::ui::set_room((self.width - self.sidebar_width() - CONTENT_INSET).min(CONTENT_WIDTH));
		let mut menus = Menus::new(self.menu_model(), &self.menus, Msg::Menu)
			.bar_visible(self.menu_bar)
			.mnemonics(MnemonicMode::OnAlt)
			.app_entries(self.app_entries());
		menus = menus.with_shortcuts(keys::window_shortcuts());
		let title = TitleBar::new()
			.title(self.title())
			.appearance(&self.appearance)
			.controls_style(STYLE)
			.title_align(TitleAlign::Center)
			.start(self.app_button(&menus));
		let mut top: Vec<Element<Msg>> = vec![
			Element::from(title)
				.height(Dim::Px(TITLE_HEIGHT))
				.shrink(0.0),
		];
		if self.menu_bar {
			top.push(menus.bar());
		}
		let mut content: Vec<Element<Msg>> = Vec::new();
		if let Some(bar) = self.notice_bar() {
			content.push(bar);
		}
		content.push(self.screen_view());
		// The scroll view has a node of its own, so the landmark goes on a column around it.
		let page = column([
			// The view puts its child in a row that never shrinks it, so the child is held to the view's own width here:
			// the page reflows to the window instead of running past it.
			scroll_view(
				self.screen_title(),
				column(content)
					.align(Align::Stretch)
					.max_width(Dim::Percent(100.0))
					.min_width(Dim::Px(0.0)),
			)
			.key(("page", self.screen, self.page_visits))
			.grow(1.0)
			.min_width(Dim::Px(0.0)),
		])
		.grow(1.0)
		.align(Align::Stretch)
		.min_width(Dim::Px(0.0))
		.region(Region::new("content", ui(msg::REGION_CONTENT)).landmark(Landmark::Main));
		top.push(
			row([self.nav(), page])
				.grow(1.0)
				.align(Align::Stretch)
				.min_width(Dim::Px(0.0))
				.min_height(Dim::Px(0.0)),
		);
		let status = StatusBar::new().text(UiText::data(self.base_line())).end(
			Label::new(ui(msg::STATUS_BUILD_HINT))
				.style("ui-sm")
				.tone(LabelTone::Muted),
		);
		top.push(
			column([Element::from(status).height(Dim::Px(STATUS_HEIGHT))])
				.shrink(0.0)
				.align(Align::Stretch)
				.region(
					Region::new("status", ui(msg::REGION_STATUS)).landmark(Landmark::ContentInfo),
				),
		);
		menus.host(column(top).align(Align::Stretch))
	}

	fn screen_title(&self) -> UiText {
		ui(self.screen.name())
	}
}
