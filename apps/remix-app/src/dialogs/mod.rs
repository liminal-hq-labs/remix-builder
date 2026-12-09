// The dialogs, as modal child windows: D1 to D3, Preferences and the small message windows.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The dialogs (`docs/app-screens.md`, "Dialogs"). Each is an ordinary Lintel [`App`](lintel_core::app::App) that
//! answers through an [`AnswerSlot`], opened by the main window with [`open_child`] in a modal child window
//! (`lintel_shell::dialog_window`), so the tests drive each one headless without a window.

pub mod about;
pub mod add_files;
pub mod add_shortcut;
pub mod cancel;
pub mod consent;
pub mod error;
pub mod fetch;
pub mod preferences;
pub mod save;
pub mod text_window;

use std::sync::Arc;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::task::Task;
use lintel_shell::dialog_window::{AnswerSlot, DialogWindow, open};
use lintel_tokens::Theme;
use lintel_widgets::dialog::{DialogAnswer, DialogSpec};
use lintel_widgets::window_buttons::ControlsStyle;

use crate::app::{Msg, RemixBuilder};
use crate::i18n::{msg, s, ui};
use crate::text::ShellText;

/// The controls style the dialogs draw their title bar in.
pub const STYLE: ControlsStyle = if cfg!(windows) {
	ControlsStyle::Win11
} else {
	ControlsStyle::Gnome
};

/// A dialog's window size at the text scale the main window is at: as much larger as the text is, up to double, because
/// the dialogs lay out at one size and a fixed window would cut off the text and the buttons under it.
pub fn scaled(size: (f64, f64), app: &RemixBuilder) -> (f64, f64) {
	let scale = f64::from(app.appearance.clamped_text_scale().clamp(1.0, 2.0));
	(size.0 * scale, size.1 * scale)
}

/// A dialog's form in a view that scrolls when the window is too short for it (a longer form, larger text), so the
/// buttons under it are always on screen.
pub fn scrolling<Msg: 'static>(label: lintel_i18n::UiText, form: Element<Msg>) -> Element<Msg> {
	lintel_widgets::scroll::scroll_view(label, form).shrink(1.0)
}

/// Opens `make`'s app in a modal child window of `size` over the main window. Its answer, or `dismissed` when the
/// window closes without one, comes back as `to_message(answer)`. With no shell (a test) nothing opens.
pub fn open_child<T, A>(
	app: &RemixBuilder,
	size: (f64, f64),
	focus: Option<String>,
	dismissed: T,
	to_message: fn(T) -> Msg,
	make: impl FnOnce(AnswerSlot<T>) -> A + Send + 'static,
) -> Task<Msg>
where
	T: Send + 'static,
	A: App,
{
	let Some(shell) = app.shell.get().cloned() else {
		return Task::none();
	};
	let size = scaled(size, app);
	let theme = Theme::load(app.theme).expect("a shipped theme loads");
	Task::spawn(move |proxy| {
		let slot = AnswerSlot::new(move |answer| {
			proxy.send(to_message(answer));
		});
		let window = DialogWindow::new(size).focus_on(focus);
		open(
			&shell,
			window,
			theme,
			ShellText::new,
			slot.clone(),
			dismissed,
			make,
		);
	})
}

/// Opens D1.
pub fn open_add_files(app: &RemixBuilder, components: Vec<(String, String)>) -> Task<Msg> {
	open_child(
		app,
		add_files::SIZE,
		Some(s(msg::COMMON_ADD)),
		None,
		Msg::FilesAnswered,
		move |slot| {
			add_files::AddFiles::new(
				components,
				Arc::new(move |answer| {
					slot.send(answer);
				}),
			)
		},
	)
}

/// Opens D3.
pub fn open_add_shortcut(app: &RemixBuilder) -> Task<Msg> {
	open_child(
		app,
		add_shortcut::SIZE,
		Some(s(msg::COMMON_ADD)),
		None,
		Msg::ShortcutAnswered,
		move |slot| {
			add_shortcut::AddShortcut::new(Arc::new(move |answer| {
				slot.send(answer);
			}))
		},
	)
}

/// Opens Preferences.
pub fn open_preferences(app: &RemixBuilder) -> Task<Msg> {
	let settings = app.settings.clone();
	let known = app.appearance.scheme.is_some();
	open_child(
		app,
		preferences::SIZE,
		None,
		None,
		Msg::PreferencesAnswered,
		move |slot| {
			preferences::Preferences::new(
				settings,
				Arc::new(move |answer| {
					slot.send(answer);
				}),
			)
			.desktop_scheme_known(known)
		},
	)
}

/// `spec` made wide enough for its longest line. Lintel's message dialog does not wrap its message, so a longer
/// translation would run past the window; this allows nine logical pixels a character, which holds the pseudo-locales.
fn widened(spec: DialogSpec, lines: &[String]) -> DialogSpec {
	let (width, height) = spec.window_size();
	let longest = lines
		.iter()
		.map(|line| line.chars().count())
		.max()
		.unwrap_or(0);
	let wanted = longest as f64 * 9.0 + 48.0;
	if wanted > width {
		spec.size((wanted, height))
	} else {
		spec
	}
}

/// The lines the commands window lists: the journal as commands.
pub fn commands_text(commands: &[String]) -> lintel_i18n::UiText {
	lintel_i18n::UiText::data(if commands.is_empty() {
		s(msg::COMMANDS_NONE)
	} else {
		commands.join("\n")
	})
}

/// The commands window's frame, as tall as its lines up to [`text_window::MAX_HEIGHT`].
pub fn commands_spec(commands: &[String]) -> DialogSpec {
	widened(
		DialogSpec::info(ui(msg::COMMANDS_TITLE), ui(msg::COMMANDS_NOTE))
			.size((720.0, text_window::height_for(commands.len().max(1)))),
		&[s(msg::COMMANDS_NOTE)],
	)
}

/// The keyboard shortcuts window's frame, as tall as the keyboard map up to [`text_window::MAX_HEIGHT`].
pub fn shortcuts_spec() -> DialogSpec {
	DialogSpec::info(ui(msg::MENU_SHORTCUTS), ui(msg::COMMON_SHORTCUTS_NOTE))
		.size((560.0, text_window::height_for(crate::keys::help().len())))
}

/// What the About window's frame is: widened for the longest line it holds.
pub fn about_spec() -> DialogSpec {
	widened(
		about::spec(),
		&[s(msg::ABOUT_MESSAGE), about::detail().resolve()],
	)
}

/// A window of `spec` over `text`, whose lines scroll.
fn text_window(app: &RemixBuilder, spec: DialogSpec, text: lintel_i18n::UiText) -> Task<Msg> {
	let focus = spec.default_label();
	let size = spec.window_size();
	open_child(
		app,
		size,
		focus,
		DialogAnswer::Dismissed,
		|_| Msg::Noop,
		move |slot| {
			text_window::TextWindow::new(
				spec,
				text,
				Arc::new(move |answer| {
					slot.send(answer);
				}),
			)
		},
	)
}

/// Opens the window that lists the journal as commands.
pub fn open_commands(app: &RemixBuilder, commands: Vec<String>) -> Task<Msg> {
	text_window(app, commands_spec(&commands), commands_text(&commands))
}

/// Opens the keyboard shortcuts window.
pub fn open_shortcuts(app: &RemixBuilder) -> Task<Msg> {
	text_window(app, shortcuts_spec(), crate::keys::help_text())
}

/// Opens the About window.
pub fn open_about(app: &RemixBuilder) -> Task<Msg> {
	let spec = about_spec();
	let focus = spec.default_label();
	let size = spec.window_size();
	open_child(
		app,
		size,
		focus,
		DialogAnswer::Dismissed,
		|_| Msg::Noop,
		move |slot| {
			about::AboutWindow::new(
				spec,
				Arc::new(move |answer| {
					slot.send(answer);
				}),
			)
		},
	)
}

/// Opens D2, the download consent, listing `items`.
pub fn open_consent(app: &RemixBuilder, items: Vec<consent::Item>) -> Task<Msg> {
	let saved_in = app.work_folder().to_string_lossy().to_string();
	open_child(
		app,
		consent::SIZE,
		Some(s(msg::COMMON_CANCEL)),
		false,
		Msg::DownloadAnswered,
		move |slot| {
			consent::Consent::new(
				items,
				saved_in,
				Arc::new(move |answer| {
					slot.send(answer);
				}),
			)
		},
	)
}

/// Opens D4, asking whether to cancel the build.
pub fn open_cancel(app: &RemixBuilder) -> Task<Msg> {
	open_child(
		app,
		cancel::SIZE,
		Some(s(msg::CANCEL_KEEP)),
		false,
		Msg::CancelAnswered,
		move |slot| {
			cancel::CancelBuild::new(Arc::new(move |answer| {
				slot.send(answer);
			}))
		},
	)
}

/// Opens D7, asking what to do with unsaved changes.
pub fn open_save(app: &RemixBuilder) -> Task<Msg> {
	open_child(
		app,
		save::SIZE,
		Some(s(msg::SAVE_CANCEL)),
		save::Answer::Cancel,
		Msg::SaveAnswered,
		move |slot| {
			save::SaveChanges::new(Arc::new(move |answer| {
				slot.send(answer);
			}))
		},
	)
}

/// Opens D5 for an `error` event.
pub fn open_error(app: &RemixBuilder, error: remix_events::ErrorEvent) -> Task<Msg> {
	open_child(
		app,
		error::SIZE,
		Some(s(msg::ERROR_CLOSE)),
		error::Answer::Close,
		Msg::ErrorAnswered,
		move |slot| {
			error::ErrorDialog::new(
				&error,
				Arc::new(move |answer| {
					slot.send(answer);
				}),
			)
		},
	)
}

/// Opens D6, the consent to fetch sources.
pub fn open_fetch(app: &RemixBuilder, items: Vec<consent::Item>, total: String) -> Task<Msg> {
	let saved_in = app
		.work_folder()
		.join("sources")
		.to_string_lossy()
		.to_string();
	open_child(
		app,
		fetch::SIZE,
		Some(s(msg::COMMON_CANCEL)),
		false,
		Msg::FetchAnswered,
		move |slot| {
			fetch::FetchSources::new(
				items,
				total,
				saved_in,
				Arc::new(move |answer| {
					slot.send(answer);
				}),
			)
		},
	)
}
