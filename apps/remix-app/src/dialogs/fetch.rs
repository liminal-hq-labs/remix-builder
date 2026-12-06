// D6, Fetch sources: every file to download, its size and host, before `remix licences fetch --yes` is started.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! D6 (`docs/app-screens.md`). It is the consent: each file and its size, the total, and where they are kept. The
//! app holds no HTTP code; a yes starts `remix --json licences fetch --yes ID…` and the progress shows on S7's
//! Sources tab. The free space afterwards is not shown because the app cannot ask the file system for it without
//! `unsafe` or a new dependency; `remix` refuses with `disk.space` before the first byte when it will not fit.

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
use super::consent::Item;
use crate::i18n::{msg, t, ui};
use crate::ui::note_in;

/// The window's size.
pub const SIZE: (f64, f64) = (560.0, 380.0);

/// D6's messages.
#[derive(Clone, Debug)]
pub enum DialogMsg {
	/// A button or a key answered.
	Answer(DialogAnswer),
}

/// The dialog.
pub struct FetchSources {
	items: Vec<Item>,
	total: String,
	saved_in: String,
	sink: Arc<dyn Fn(bool) + Send + Sync>,
}

impl FetchSources {
	/// A dialog listing `items` (`what`, `size`, `host`), `total` bytes in words, saved in `saved_in`.
	pub fn new(
		items: Vec<Item>,
		total: String,
		saved_in: String,
		sink: Arc<dyn Fn(bool) + Send + Sync>,
	) -> FetchSources {
		FetchSources {
			items,
			total,
			saved_in,
			sink,
		}
	}
}

impl App for FetchSources {
	type Msg = DialogMsg;

	fn update(&mut self, message: DialogMsg) -> Task<DialogMsg> {
		let DialogMsg::Answer(answer) = message;
		(self.sink)(answer.confirmed());
		Task::command(Command::Window(WindowAction::Close))
	}

	fn view(&self) -> Element<DialogMsg> {
		let width = SIZE.0 as f32 - 60.0;
		let mut rows: Vec<Element<DialogMsg>> = vec![note_in(ui(msg::FETCH_LEDE), width)];
		for item in &self.items {
			rows.push(
				Element::from(Label::new(
					t(msg::FETCH_ITEM)
						.arg("name", &item.what)
						.arg("size", &item.size)
						.arg("host", &item.host)
						.ui(),
				))
				.width(Dim::Px(width)),
			);
		}
		rows.push(
			Element::from(Label::new(
				t(msg::FETCH_TOTAL).arg("total", &self.total).ui(),
			))
			.width(Dim::Px(width)),
		);
		rows.push(note_in(
			t(msg::FETCH_CHECKED).arg("path", &self.saved_in).ui(),
			width,
		));
		let spec = DialogSpec::custom(ui(msg::FETCH_TITLE))
			.size(SIZE)
			.button(DialogButton::new(CANCEL, ui(msg::COMMON_CANCEL)))
			.button(DialogButton::new(ACTION, ui(msg::FETCH_GO)).variant(ButtonVariant::Primary))
			.default_button(CANCEL);
		Dialog::new(spec, DialogMsg::Answer)
			.controls_style(STYLE)
			.content(column(rows).gap(Space::S3))
			.into()
	}

	fn title(&self) -> UiText {
		ui(msg::FETCH_TITLE)
	}
}
