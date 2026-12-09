// D7, Save changes: asks what to do with unsaved work when the window is closed.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! D7 (`docs/app-screens.md`). It is asked only when the window is closed (or Quit chosen) with something typed that is
//! not yet in the remix. Three answers: Save, Don't save and Cancel; the default is Cancel, and so is Escape or the
//! title bar's Close, so nothing is lost or thrown away by a stray key.

use std::sync::Arc;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Space, column};
use lintel_core::task::{Command, Task};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::UiText;
use lintel_widgets::button::ButtonVariant;
use lintel_widgets::dialog::{ACTION, CANCEL, Dialog, DialogAnswer, DialogButton, DialogSpec};

use super::STYLE;
use crate::i18n::{msg, ui};
use crate::ui::note_in;

/// The window's size.
pub const SIZE: (f64, f64) = (520.0, 230.0);

/// The id of the Don't save button.
const DISCARD: u32 = 4;

/// What the person chose.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Answer {
	/// Keep what was typed, then close.
	Save,
	/// Throw away what was typed, then close.
	Discard,
	/// Do not close.
	Cancel,
}

impl Answer {
	/// The answer a button or a key gives.
	pub fn of(answer: DialogAnswer) -> Answer {
		match answer {
			DialogAnswer::Button(ACTION) => Answer::Save,
			DialogAnswer::Button(DISCARD) => Answer::Discard,
			_ => Answer::Cancel,
		}
	}
}

/// D7's messages.
#[derive(Clone, Debug)]
pub enum DialogMsg {
	/// A button or a key answered.
	Answer(DialogAnswer),
}

/// The dialog.
pub struct SaveChanges {
	sink: Arc<dyn Fn(Answer) + Send + Sync>,
}

impl SaveChanges {
	/// A dialog answering through `sink`.
	pub fn new(sink: Arc<dyn Fn(Answer) + Send + Sync>) -> SaveChanges {
		SaveChanges { sink }
	}
}

impl App for SaveChanges {
	type Msg = DialogMsg;

	fn update(&mut self, message: DialogMsg) -> Task<DialogMsg> {
		let DialogMsg::Answer(answer) = message;
		(self.sink)(Answer::of(answer));
		Task::command(Command::Window(WindowAction::Close))
	}

	fn view(&self) -> Element<DialogMsg> {
		let spec = DialogSpec::custom(ui(msg::SAVE_TITLE))
			.size(SIZE)
			.button(DialogButton::new(CANCEL, ui(msg::SAVE_CANCEL)))
			.button(DialogButton::new(DISCARD, ui(msg::SAVE_DISCARD)))
			.button(DialogButton::new(ACTION, ui(msg::SAVE_SAVE)).variant(ButtonVariant::Primary))
			.default_button(CANCEL);
		Dialog::new(spec, DialogMsg::Answer)
			.controls_style(STYLE)
			.content(column([note_in(ui(msg::SAVE_BODY), SIZE.0 as f32 - 60.0)]).gap(Space::S3))
			.into()
	}

	fn title(&self) -> UiText {
		ui(msg::SAVE_TITLE)
	}
}
