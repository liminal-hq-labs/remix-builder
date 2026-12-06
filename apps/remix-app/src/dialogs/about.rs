// The About window: the logo, the name, what the app is and its version.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The About window. Lintel's message dialog has no place for a picture, so this is the app's own small dialog: a
//! custom frame with the logo over the name, the message and the version line, and an OK button. The logo is
//! decoration (no node in the accessibility tree); the dialog's name and the labels say everything it shows.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Space, column};
use lintel_core::reference::{Label, LabelTone};
use lintel_core::task::{Command, Task};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::UiText;
use lintel_widgets::button::ButtonVariant;
use lintel_widgets::dialog::AnswerSink;
use lintel_widgets::dialog::{Dialog, DialogAnswer, DialogButton, DialogSpec, OK};

use super::STYLE;
use crate::art::logo::Logo;
use crate::i18n::{msg, t, ui};

/// The window's size before it is widened for a long line.
pub const SIZE: (f64, f64) = (480.0, 380.0);

/// The logo's side.
const LOGO_SIDE: f32 = 112.0;

/// The frame: its title and OK button; the picture and the words are the window's content.
pub fn spec() -> DialogSpec {
	DialogSpec::custom(ui(msg::MENU_ABOUT))
		.size(SIZE)
		.button(DialogButton::new(OK, ui(msg::COMMON_OK)).variant(ButtonVariant::Primary))
		.default_button(OK)
}

/// The version line.
pub fn detail() -> UiText {
	t(msg::ABOUT_DETAIL)
		.arg("version", env!("CARGO_PKG_VERSION"))
		.ui()
}

/// The About window as an app.
pub struct AboutWindow {
	spec: DialogSpec,
	sink: AnswerSink,
}

impl AboutWindow {
	/// An About window drawn in `spec` (the frame, possibly widened), telling `sink` how it was answered.
	pub fn new(spec: DialogSpec, sink: AnswerSink) -> AboutWindow {
		AboutWindow { spec, sink }
	}
}

impl App for AboutWindow {
	type Msg = DialogAnswer;

	fn update(&mut self, answer: DialogAnswer) -> Task<DialogAnswer> {
		(self.sink)(answer);
		Task::command(Command::Window(WindowAction::Close))
	}

	fn view(&self) -> Element<DialogAnswer> {
		let width = self.spec.window_size().0 as f32 - 64.0;
		let words = column([
			Element::from(Label::new(ui(msg::APP_TITLE)).style("app-subheading"))
				.width(Dim::Px(width)),
			Element::from(Label::new(ui(msg::ABOUT_MESSAGE))).width(Dim::Px(width)),
			Element::from(Label::new(detail()).tone(LabelTone::Muted)).width(Dim::Px(width)),
		])
		.gap(Space::S2)
		.align(Align::Start);
		Dialog::new(self.spec.clone(), |answer| answer)
			.controls_style(STYLE)
			.content(
				column([Logo::new(LOGO_SIDE).into(), words])
					.gap(Space::S4)
					.align(Align::Start),
			)
			.into()
	}

	fn title(&self) -> UiText {
		ui(msg::MENU_ABOUT)
	}
}
