// The frame every screen shares: title bar, menus, the 220 px sidebar, the notice bar and the 28 px status bar.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The window's frame (`docs/app-screens.md`, "The frame"): Lintel's title bar with the app menu button, the menu
//! bar from the same model, the sidebar with the nine screens, the notice bar, the content in a scroll view and the
//! status bar. Keyboard: `Ctrl+1` to `Ctrl+9` go to a screen, `Ctrl+Z` and `Ctrl+Shift+Z` undo and redo, `Ctrl+O` opens
//! a remix folder, `Ctrl+N` goes to Start, `Ctrl+Q` quits; `F10` or a lone `Alt` opens the menu bar.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Padding, Space, column, row};
use lintel_core::reference::{Label, LabelTone};
use lintel_i18n::UiText;
use lintel_widgets::button::Button;
use lintel_widgets::menu_model::{Menu, MenuEntry, MenuItem, MenuModel, Menus, MnemonicMode};
use lintel_widgets::scroll::scroll_view;
use lintel_widgets::shortcuts::{Shortcut, Shortcuts};
use lintel_widgets::sidebar::{SidebarItem, sidebar};
use lintel_widgets::status_bar::StatusBar;
use lintel_widgets::title_bar::{TitleAlign, TitleBar};

use crate::app::{Msg, Notice, RemixBuilder, Screen};
use crate::dialogs::STYLE;
use crate::i18n::{msg, s, t, ui};
use crate::ui::CONTENT_WIDTH;

/// The sidebar's width.
pub const SIDEBAR_WIDTH: f32 = 220.0;
/// The title bar's height.
pub const TITLE_HEIGHT: f32 = 40.0;
/// The status bar's height.
pub const STATUS_HEIGHT: f32 = 28.0;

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
					.shortcut(Shortcut::ctrl('n'))
					.into(),
				MenuItem::new(ui(msg::MENU_OPEN), Msg::OpenFolder)
					.shortcut(Shortcut::ctrl('o'))
					.into(),
				Menu::new(ui(msg::MENU_OPEN_RECENT), recent).into(),
				MenuEntry::Separator,
				MenuItem::new(ui(msg::MENU_SHOW_COMMANDS), Msg::ShowCommands)
					.enabled(has)
					.into(),
				MenuEntry::Separator,
				MenuItem::new(ui(msg::MENU_PREFERENCES), Msg::OpenPreferences).into(),
				MenuItem::new(ui(msg::MENU_QUIT), Msg::Quit)
					.shortcut(Shortcut::ctrl('q'))
					.into(),
			],
		);
		let edit = Menu::new(
			ui(msg::MENU_EDIT),
			[
				MenuItem::new(undo, Msg::Undo)
					.shortcut(Shortcut::ctrl('z'))
					.enabled(can_undo)
					.into(),
				MenuItem::new(redo, Msg::Redo)
					.shortcut(Shortcut::ctrl('z').with_shift())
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
			.into()],
		);
		let open = self.session.is_some();
		let running = self.run.as_ref().is_some_and(|run| run.running());
		let build = Menu::new(
			ui(msg::MENU_BUILD),
			[
				MenuItem::new(ui(msg::MENU_CHECK), Msg::Go(Screen::Build))
					.enabled(open && !running)
					.into(),
				MenuItem::new(ui(msg::MENU_BUILD_ONLY), Msg::StartBuild(false))
					.shortcut(Shortcut::ctrl('b'))
					.enabled(open && !running)
					.into(),
				MenuItem::new(ui(msg::MENU_BUILD_AND_BOOT), Msg::StartBuild(true))
					.shortcut(Shortcut::ctrl('b').with_shift())
					.enabled(open && !running)
					.into(),
				MenuItem::new(ui(msg::MENU_CANCEL_BUILD), Msg::AskCancel)
					.shortcut(Shortcut::ctrl('.'))
					.enabled(running)
					.into(),
			],
		);
		let help = Menu::new(
			ui(msg::MENU_HELP),
			[
				MenuItem::new(ui(msg::MENU_SHORTCUTS), Msg::ShowShortcuts).into(),
				MenuItem::new(ui(msg::MENU_ABOUT), Msg::ShowAbout).into(),
			],
		);
		MenuModel::new([file, edit, view, build, help])
	}

	fn app_entries(&self) -> Vec<MenuEntry<Msg>> {
		vec![
			MenuItem::check(
				ui(msg::MENU_MENU_BAR),
				self.menu_bar,
				Msg::MenuBar(!self.menu_bar),
			)
			.into(),
			MenuEntry::Separator,
			MenuItem::new(ui(msg::MENU_PREFERENCES), Msg::OpenPreferences).into(),
			MenuItem::new(ui(msg::MENU_SHORTCUTS), Msg::ShowShortcuts).into(),
			MenuItem::new(ui(msg::MENU_ABOUT), Msg::ShowAbout).into(),
			MenuEntry::Separator,
			MenuItem::new(ui(msg::MENU_QUIT), Msg::Quit).into(),
		]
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

	fn nav(&self) -> Element<Msg> {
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
				Element::from(Label::new(UiText::data(name)).style("app-subheading"))
					.width(Dim::Px(SIDEBAR_WIDTH - 24.0)),
				Element::from(
					Label::new(UiText::data(path))
						.style("ui-sm")
						.tone(LabelTone::Muted),
				)
				.width(Dim::Px(SIDEBAR_WIDTH - 24.0)),
			])
			.padding(Padding::symmetric(Space::S3, Space::S3))
			.gap(Space::S1),
			nav,
		])
		.width(Dim::Px(SIDEBAR_WIDTH))
		.shrink(0.0)
		.align(Align::Stretch)
	}

	fn notice_bar(&self) -> Option<Element<Msg>> {
		let Notice { text, error } = self.notice.as_ref()?;
		let text = text.resolve();
		let mark = if *error { "✕" } else { "✓" };
		let word = s(msg::APPS_DISMISS);
		Some(
			row([
				Label::new(UiText::data(mark)).into(),
				Element::from(Label::new(UiText::data(text))).width(Dim::Px(CONTENT_WIDTH - 220.0)),
				Button::new(UiText::data(word))
					.on_press(Msg::Dismiss)
					.into(),
			])
			.gap(Space::S3)
			.align(Align::Center)
			.padding(Padding::symmetric(Space::S5, Space::S2)),
		)
	}

	/// The window's content.
	pub(crate) fn window(&self) -> Element<Msg> {
		let mut menus = Menus::new(self.menu_model(), &self.menus, Msg::Menu)
			.bar_visible(self.menu_bar)
			.mnemonics(MnemonicMode::OnAlt)
			.app_entries(self.app_entries());
		let mut table = Shortcuts::new();
		for screen in Screen::ALL {
			let digit = char::from_digit(screen.index() as u32 + 1, 10).unwrap_or('1');
			table = table.bind(Shortcut::ctrl(digit), Msg::Go(screen));
		}
		menus = menus.with_shortcuts(table);
		let title = TitleBar::new()
			.title(self.title())
			.appearance(&self.appearance)
			.controls_style(STYLE)
			.title_align(TitleAlign::Center)
			.start(menus.app_button(ui(msg::MENU_APP)));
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
		let page = scroll_view(self.screen_title(), column(content).align(Align::Stretch))
			.grow(1.0)
			.min_width(Dim::Px(0.0));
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
			Element::from(status)
				.height(Dim::Px(STATUS_HEIGHT))
				.shrink(0.0),
		);
		menus.host(column(top).align(Align::Stretch))
	}

	fn screen_title(&self) -> UiText {
		ui(self.screen.name())
	}
}
