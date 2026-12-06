// D5, Error: an `error` event in plain words, with the engine's own text folded under "Details".
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! D5 (`docs/app-screens.md`, "Errors in plain language"). The title and what to do come from the error catalogue by
//! code (`remix_events::catalogue`), filled from the event's `args`; an unknown code shows `error.unknown` and the
//! engine's message. "Details" is folded and has a copy button.

use std::sync::Arc;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Dim, Space, column, row};
use lintel_core::reference::{Label, LabelTone};
use lintel_core::task::{Command, Task};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::UiText;
use lintel_widgets::button::Button;
use lintel_widgets::dialog::{ACTION, CANCEL, Dialog, DialogAnswer, DialogButton, DialogSpec};
use remix_events::ErrorEvent;

use super::STYLE;
use crate::i18n::{msg, ui};
use crate::report::error_words;
use crate::ui::note_in;

/// The window's size.
pub const SIZE: (f64, f64) = (560.0, 380.0);

/// What the person chose.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Answer {
	/// Close.
	Close,
	/// Close and open Preferences (for a code whose cure is a setting).
	Preferences,
}

/// Codes whose cure is in Preferences.
pub fn wants_preferences(code: &str) -> bool {
	matches!(code, "disk.space" | "memory.cap" | "base.missing")
}

/// D5's messages.
#[derive(Clone, Debug)]
pub enum DialogMsg {
	/// A button or a key answered.
	Answer(DialogAnswer),
	/// Show or fold the details.
	Details(bool),
	/// Copy the details.
	Copy,
}

/// The dialog.
pub struct ErrorDialog {
	title: String,
	what: String,
	known: bool,
	detail: String,
	preferences: bool,
	open: bool,
	sink: Arc<dyn Fn(Answer) + Send + Sync>,
}

impl ErrorDialog {
	/// A dialog for `error`, answering through `sink`.
	pub fn new(error: &ErrorEvent, sink: Arc<dyn Fn(Answer) + Send + Sync>) -> ErrorDialog {
		let (title, what, known) = error_words(error);
		let mut detail = format!("{}: {}", error.code, error.message);
		if let Some(text) = &error.detail {
			detail.push('\n');
			detail.push_str(text);
		}
		if let Some(subject) = &error.subject {
			detail.push_str(&format!("\n{subject}"));
		}
		ErrorDialog {
			title,
			what,
			known,
			detail,
			preferences: wants_preferences(&error.code),
			open: false,
			sink,
		}
	}

	/// Starts with the details showing, for a test.
	pub fn opened(mut self) -> ErrorDialog {
		self.open = true;
		self
	}
}

impl App for ErrorDialog {
	type Msg = DialogMsg;

	fn update(&mut self, message: DialogMsg) -> Task<DialogMsg> {
		match message {
			DialogMsg::Details(open) => {
				self.open = open;
				Task::none()
			}
			DialogMsg::Copy => Task::command(Command::SetClipboard(self.detail.clone())),
			DialogMsg::Answer(answer) => {
				(self.sink)(if self.preferences && answer.confirmed() {
					Answer::Preferences
				} else {
					Answer::Close
				});
				Task::command(Command::Window(WindowAction::Close))
			}
		}
	}

	fn view(&self) -> Element<DialogMsg> {
		let width = SIZE.0 as f32 - 60.0;
		let mut rows: Vec<Element<DialogMsg>> = vec![
			Element::from(
				Label::new(UiText::data(format!("✕ {}", self.title))).style("app-subheading"),
			)
			.width(Dim::Px(width)),
		];
		if !self.known {
			rows.push(note_in(ui(msg::ERROR_UNKNOWN), width));
		}
		rows.push(Element::from(Label::new(UiText::data(self.what.clone()))).width(Dim::Px(width)));
		rows.push(
			row([
				Element::from(
					Button::new(if self.open {
						ui(msg::ERROR_HIDE_DETAILS)
					} else {
						ui(msg::ERROR_DETAILS)
					})
					.on_press(DialogMsg::Details(!self.open)),
				),
				Button::new(ui(msg::ERROR_COPY))
					.on_press(DialogMsg::Copy)
					.into(),
			])
			.gap(Space::S2),
		);
		if self.open {
			rows.push(
				Element::from(
					Label::new(UiText::data(self.detail.clone()))
						.style("ui-sm")
						.tone(LabelTone::Muted),
				)
				.width(Dim::Px(width)),
			);
		}
		let mut spec = DialogSpec::custom(ui(msg::ERROR_TITLE)).size(SIZE);
		if self.preferences {
			spec = spec.button(DialogButton::new(ACTION, ui(msg::ERROR_OPEN_PREFERENCES)));
		}
		spec = spec
			.button(DialogButton::new(CANCEL, ui(msg::ERROR_CLOSE)))
			.default_button(CANCEL);
		Dialog::new(spec, DialogMsg::Answer)
			.controls_style(STYLE)
			.content(column(rows).gap(Space::S3))
			.into()
	}

	fn title(&self) -> UiText {
		ui(msg::ERROR_TITLE)
	}
}
