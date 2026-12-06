// D4, Cancel build: asks before the child is signalled.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! D4 (`docs/app-screens.md`). It answers yes or no and the default is "Keep building". Only the main window signals
//! anything, and only the PID it holds.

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

/// D4's messages.
#[derive(Clone, Debug)]
pub enum DialogMsg {
	/// A button or a key answered.
	Answer(DialogAnswer),
}

/// The dialog.
pub struct CancelBuild {
	sink: Arc<dyn Fn(bool) + Send + Sync>,
}

impl CancelBuild {
	/// A dialog answering through `sink`: true to cancel the build.
	pub fn new(sink: Arc<dyn Fn(bool) + Send + Sync>) -> CancelBuild {
		CancelBuild { sink }
	}
}

impl App for CancelBuild {
	type Msg = DialogMsg;

	fn update(&mut self, message: DialogMsg) -> Task<DialogMsg> {
		let DialogMsg::Answer(answer) = message;
		(self.sink)(answer.confirmed());
		Task::command(Command::Window(WindowAction::Close))
	}

	fn view(&self) -> Element<DialogMsg> {
		let spec = DialogSpec::custom(ui(msg::CANCEL_TITLE))
			.size(SIZE)
			.button(DialogButton::new(CANCEL, ui(msg::CANCEL_KEEP)))
			.button(
				DialogButton::new(ACTION, ui(msg::CANCEL_CONFIRM)).variant(ButtonVariant::Danger),
			)
			.default_button(CANCEL);
		Dialog::new(spec, DialogMsg::Answer)
			.controls_style(STYLE)
			.content(column([note_in(ui(msg::CANCEL_BODY), SIZE.0 as f32 - 60.0)]).gap(Space::S3))
			.into()
	}

	fn title(&self) -> UiText {
		ui(msg::CANCEL_TITLE)
	}
}
