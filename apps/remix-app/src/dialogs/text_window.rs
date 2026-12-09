// A window with a message and a block of text that scrolls: the keyboard shortcuts and the commands.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A message over a block of lines, in a window that is sized to the lines and capped so it fits the main window's smallest
//! size. Lintel's message dialog draws its detail as one label, which a window too short for it cuts off along with the OK
//! button under it; here the lines are a scroll view, so the button is always on screen and a longer list scrolls.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::reference::{Label, LabelTone};
use lintel_core::task::{Command, Task};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::UiText;
use lintel_widgets::dialog::{AnswerSink, Dialog, DialogAnswer, DialogSpec};

use super::{STYLE, scrolling};

/// The tallest the window is, in logical pixels: it fits the main window at its smallest size.
pub const MAX_HEIGHT: f64 = 480.0;

/// What the window's frame takes besides the lines: its title bar, padding, message and button row.
const CHROME: f64 = 200.0;

/// The height of one line of text, with room for the line gap.
const LINE: f64 = 22.0;

/// The window's height for `lines` lines: they all show when they fit under [`MAX_HEIGHT`], else the lines scroll.
pub fn height_for(lines: usize) -> f64 {
	(CHROME + lines as f64 * LINE).clamp(260.0, MAX_HEIGHT)
}

/// The window as an app.
pub struct TextWindow {
	spec: DialogSpec,
	text: UiText,
	sink: AnswerSink,
}

impl TextWindow {
	/// A window drawn in `spec` (the frame, sized with [`height_for`]) holding `text`, telling `sink` how it was answered.
	pub fn new(spec: DialogSpec, text: UiText, sink: AnswerSink) -> TextWindow {
		TextWindow { spec, text, sink }
	}
}

impl App for TextWindow {
	type Msg = DialogAnswer;

	fn update(&mut self, answer: DialogAnswer) -> Task<DialogAnswer> {
		(self.sink)(answer);
		Task::command(Command::Window(WindowAction::Close))
	}

	fn view(&self) -> Element<DialogAnswer> {
		let lines = Label::new(self.text.clone()).tone(LabelTone::Muted);
		Dialog::new(self.spec.clone(), |answer| answer)
			.controls_style(STYLE)
			.content(scrolling(self.spec.title().clone(), lines.into()))
			.into()
	}

	fn title(&self) -> UiText {
		self.spec.title().clone()
	}
}
