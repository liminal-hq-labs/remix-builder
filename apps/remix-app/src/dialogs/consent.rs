// D2, Download consent: what a build would download, with sizes, before anything is.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! D2 (`docs/app-screens.md`). It is drawn here and answers yes or no; WP-RMX-11 gives it its list and wires the
//! download. Nothing in the app connects anywhere without this answer (RMX-23).

use std::sync::Arc;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Dim, Space, column};
use lintel_core::reference::Label;
use lintel_core::task::{Command, Task};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::UiText;
use lintel_widgets::button::ButtonVariant;
use lintel_widgets::dialog::{ACTION, CANCEL, Dialog, DialogAnswer, DialogButton, DialogSpec};

use super::STYLE;
use crate::i18n::{msg, t, ui};
use crate::ui::note_in;

/// The window's size.
pub const SIZE: (f64, f64) = (560.0, 380.0);

/// One download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
	/// What it is, such as "Base disc: Afterglow for ReactOS v0.2.0".
	pub what: String,
	/// Its size, such as "455 MB".
	pub size: String,
	/// Where it comes from, such as "github.com".
	pub host: String,
}

/// D2's messages.
#[derive(Clone, Debug)]
pub enum DialogMsg {
	/// A button or a key answered.
	Answer(DialogAnswer),
}

/// The dialog.
pub struct Consent {
	items: Vec<Item>,
	saved_in: String,
	sink: Arc<dyn Fn(bool) + Send + Sync>,
}

impl Consent {
	/// A dialog listing `items`, saved in `saved_in`, answering through `sink`.
	pub fn new(
		items: Vec<Item>,
		saved_in: String,
		sink: Arc<dyn Fn(bool) + Send + Sync>,
	) -> Consent {
		Consent {
			items,
			saved_in,
			sink,
		}
	}
}

impl App for Consent {
	type Msg = DialogMsg;

	fn update(&mut self, message: DialogMsg) -> Task<DialogMsg> {
		let DialogMsg::Answer(answer) = message;
		(self.sink)(answer.confirmed());
		Task::command(Command::Window(WindowAction::Close))
	}

	fn view(&self) -> Element<DialogMsg> {
		let mut rows: Vec<Element<DialogMsg>> =
			vec![note_in(ui(msg::DOWNLOAD_LEDE), SIZE.0 as f32 - 60.0)];
		for item in &self.items {
			rows.push(
				Element::from(Label::new(
					t(msg::DOWNLOAD_ITEM)
						.arg("what", &item.what)
						.arg("size", &item.size)
						.arg("host", &item.host)
						.ui(),
				))
				.width(Dim::Px(SIZE.0 as f32 - 60.0)),
			);
		}
		rows.push(note_in(ui(msg::DOWNLOAD_CHECKED), SIZE.0 as f32 - 60.0));
		rows.push(note_in(
			t(msg::DOWNLOAD_SAVED_IN).arg("path", &self.saved_in).ui(),
			SIZE.0 as f32 - 60.0,
		));
		let spec = DialogSpec::custom(ui(msg::DOWNLOAD_TITLE))
			.size(SIZE)
			.button(DialogButton::new(CANCEL, ui(msg::COMMON_CANCEL)))
			.button(DialogButton::new(ACTION, ui(msg::DOWNLOAD_GO)).variant(ButtonVariant::Primary))
			.default_button(CANCEL);
		Dialog::new(spec, DialogMsg::Answer)
			.controls_style(STYLE)
			.content(column(rows).gap(Space::S3))
			.into()
	}

	fn title(&self) -> UiText {
		ui(msg::DOWNLOAD_TITLE)
	}
}
