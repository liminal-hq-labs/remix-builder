// The keyboard map: one table the menus, the window's shortcuts and the shortcuts window all read.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The keyboard map (`docs/app-screens.md`, "Keyboard shortcuts"). Every key the app answers is one row of [`table`]:
//! the action, the key, what it does and who handles it. The menu items take their key from here ([`shortcut`]), the
//! window binds the rows that belong to no menu ([`window_shortcuts`]), and the shortcuts window lists the rows
//! ([`help`]), so the key that runs a command, the text beside it in a menu and the help cannot drift apart. A test
//! presses each key and checks it reaches its target.

use lintel_i18n::UiText;
use lintel_widgets::shortcuts::{NamedKey, Shortcut, Shortcuts};

use crate::app::{Msg, Screen};
use crate::i18n::{Key, msg, t};

/// What a key does.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Action {
	/// Go to this screen (`Ctrl+1` to `Ctrl+9`).
	Go(Screen),
	/// Make a new remix.
	New,
	/// Open a remix folder.
	Open,
	/// Quit.
	Quit,
	/// Undo an edit.
	Undo,
	/// Redo an edit.
	Redo,
	/// Check and build.
	Build,
	/// Build and test-boot.
	BuildAndBoot,
	/// Cancel the build, asking first.
	Cancel,
	/// Go to the log.
	Log,
	/// Filter the log.
	Find,
	/// The next region.
	NextRegion,
	/// The previous region.
	PreviousRegion,
	/// Open the menu bar (`F10`).
	Menu,
	/// Open the menu bar (`Alt` pressed and released on its own).
	LoneAlt,
	/// Close a dialog.
	CloseDialog,
}

/// Who handles a key.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum How {
	/// A menu item shows it and runs it.
	Menu,
	/// The window binds it; no menu item shows it.
	Window,
	/// The toolkit handles it: the menu host, or a dialog.
	Toolkit,
	/// Not built: it needs a toolkit feature that is not there yet (`docs/briefs/rust/WP-RMX-12-DECISION-ROWS.md`).
	Pending,
}

/// One row of the map.
#[derive(Copy, Clone, Debug)]
pub struct Entry {
	/// What the key does.
	pub action: Action,
	/// The key; `None` for a lone `Alt`, which is not a chord.
	pub shortcut: Option<Shortcut>,
	/// The description's catalogue key.
	pub does: Key,
	/// Who handles it.
	pub how: How,
}

fn entry(action: Action, shortcut: Option<Shortcut>, does: Key, how: How) -> Entry {
	Entry {
		action,
		shortcut,
		does,
		how,
	}
}

/// Every key, in the order the shortcuts window lists them.
pub fn table() -> Vec<Entry> {
	let mut rows: Vec<Entry> = Screen::ALL
		.iter()
		.map(|screen| {
			let digit = char::from_digit(screen.index() as u32 + 1, 10).unwrap_or('1');
			entry(
				Action::Go(*screen),
				Some(Shortcut::ctrl(digit)),
				msg::KEYS_GOTO,
				How::Window,
			)
		})
		.collect();
	rows.extend([
		entry(
			Action::Build,
			Some(Shortcut::ctrl('b')),
			msg::KEYS_BUILD,
			How::Menu,
		),
		entry(
			Action::BuildAndBoot,
			Some(Shortcut::ctrl('b').with_shift()),
			msg::KEYS_BUILD_BOOT,
			How::Menu,
		),
		entry(
			Action::Cancel,
			Some(Shortcut::ctrl('.')),
			msg::KEYS_CANCEL,
			How::Menu,
		),
		entry(
			Action::Log,
			Some(Shortcut::ctrl('l')),
			msg::KEYS_LOG,
			How::Window,
		),
		entry(
			Action::Find,
			Some(Shortcut::ctrl('f')),
			msg::KEYS_FIND,
			How::Window,
		),
		entry(
			Action::Open,
			Some(Shortcut::ctrl('o')),
			msg::KEYS_OPEN,
			How::Menu,
		),
		entry(
			Action::New,
			Some(Shortcut::ctrl('n')),
			msg::KEYS_NEW,
			How::Menu,
		),
		entry(
			Action::Undo,
			Some(Shortcut::ctrl('z')),
			msg::KEYS_UNDO,
			How::Menu,
		),
		entry(
			Action::Redo,
			Some(Shortcut::ctrl('z').with_shift()),
			msg::KEYS_REDO,
			How::Menu,
		),
		entry(
			Action::Quit,
			Some(Shortcut::ctrl('q')),
			msg::KEYS_QUIT,
			How::Menu,
		),
		entry(
			Action::NextRegion,
			Some(Shortcut::function(6)),
			msg::KEYS_NEXT_REGION,
			How::Pending,
		),
		entry(
			Action::PreviousRegion,
			Some(Shortcut::function(6).with_shift()),
			msg::KEYS_PREV_REGION,
			How::Pending,
		),
		entry(
			Action::Menu,
			Some(Shortcut::function(10)),
			msg::KEYS_MENU,
			How::Toolkit,
		),
		entry(Action::LoneAlt, None, msg::KEYS_MENU, How::Toolkit),
		entry(
			Action::CloseDialog,
			Some(Shortcut::named(NamedKey::Escape)),
			msg::KEYS_CLOSE_DIALOG,
			How::Toolkit,
		),
	]);
	rows
}

/// The key that runs `action`. Every action is in the table.
pub fn shortcut(action: Action) -> Shortcut {
	table()
		.into_iter()
		.find(|row| row.action == action)
		.and_then(|row| row.shortcut)
		.unwrap_or_else(|| panic!("{action:?} has no key in the table"))
}

/// The message `action` sends, if the app handles it itself.
pub fn message(action: Action) -> Option<Msg> {
	Some(match action {
		Action::Go(screen) => Msg::Go(screen),
		Action::New => Msg::Go(Screen::Start),
		Action::Open => Msg::OpenFolder,
		Action::Quit => Msg::Quit,
		Action::Undo => Msg::Undo,
		Action::Redo => Msg::Redo,
		Action::Build => Msg::StartBuild(false),
		Action::BuildAndBoot => Msg::StartBuild(true),
		Action::Cancel => Msg::AskCancel,
		Action::Log => Msg::Go(Screen::Build),
		Action::Find => Msg::FindInList,
		Action::NextRegion
		| Action::PreviousRegion
		| Action::Menu
		| Action::LoneAlt
		| Action::CloseDialog => return None,
	})
}

/// The keys the window binds itself, the ones no menu item shows.
pub fn window_shortcuts() -> Shortcuts<Msg> {
	let mut table_of = Shortcuts::new();
	for row in table() {
		if row.how == How::Window
			&& let (Some(key), Some(message)) = (row.shortcut, message(row.action))
		{
			table_of = table_of.bind(key, message);
		}
	}
	table_of
}

/// The text of a key, as a menu shows it.
pub fn label(entry: &Entry) -> String {
	match entry.shortcut {
		Some(key) => key.label(),
		None => t(msg::KEYS_ALT).resolve(),
	}
}

/// The shortcuts window's lines: each key and what it does, with `Ctrl+1` to `Ctrl+9` as one line and the keys that
/// are not built left out.
pub fn help() -> Vec<String> {
	let rows = table();
	let mut lines = Vec::new();
	let mut shown_range = false;
	for row in &rows {
		if row.how == How::Pending {
			continue;
		}
		let keys = match row.action {
			Action::Go(_) => {
				if shown_range {
					continue;
				}
				shown_range = true;
				let first = rows.iter().find_map(|r| match r.action {
					Action::Go(Screen::Start) => r.shortcut,
					_ => None,
				});
				let last = rows.iter().find_map(|r| match r.action {
					Action::Go(Screen::Result) => r.shortcut,
					_ => None,
				});
				match (first, last) {
					(Some(first), Some(last)) => t(msg::KEYS_RANGE)
						.arg("first", first.label())
						.arg("last", last.label())
						.resolve(),
					_ => label(row),
				}
			}
			_ => label(row),
		};
		lines.push(
			t(msg::KEYS_ROW)
				.arg("keys", keys)
				.arg("does", crate::i18n::s(row.does))
				.resolve(),
		);
	}
	lines
}

/// The help as one text for a dialog's detail.
pub fn help_text() -> UiText {
	UiText::data(help().join("\n"))
}
