// D3, Add shortcut: name, what it runs, arguments, start folder and icon.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! D3 (`docs/app-screens.md`). The recipe's shortcut holds a name, a target, arguments, a start folder and an icon
//! file; the wireframe's Description and Window fields have nowhere to go yet (`remix-model`'s `ShortcutSpec`), so they
//! are not drawn.

use std::path::PathBuf;
use std::sync::Arc;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Space, column, row};
use lintel_core::reference::{Label, LabelTone};
use lintel_core::task::{Command, Task};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::UiText;
use lintel_shell::dialog_window::pick_in_background;
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::dialog::{ACTION, CANCEL, Dialog, DialogAnswer, DialogButton, DialogSpec};
use lintel_widgets::text_field::TextField;

use super::STYLE;
use crate::choosers;
use crate::i18n::{msg, s, ui};
use crate::ui::{FIELD_WIDTH, field_row, note_in, sized};

/// The window's size.
pub const SIZE: (f64, f64) = (560.0, 540.0);

/// What D3 collects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
	/// The shortcut's name.
	pub name: String,
	/// What it runs, a path on the installed system.
	pub target: String,
	/// Arguments.
	pub arguments: Option<String>,
	/// The folder it starts in.
	pub start_in: Option<String>,
	/// An `.ico` file to copy into the folder.
	pub icon: Option<PathBuf>,
}

/// A field of the dialog.
#[derive(Clone, Copy, Debug)]
pub enum Field {
	/// The name.
	Name,
	/// What it runs.
	Runs,
	/// The arguments.
	Arguments,
	/// The start folder.
	StartIn,
}

/// D3's messages.
#[derive(Clone, Debug)]
pub enum DialogMsg {
	/// A field changed.
	Field(Field, String),
	/// Choose an icon file.
	ChooseIcon,
	/// An icon file was chosen.
	Icon(Option<PathBuf>),
	/// A button or a key answered.
	Answer(DialogAnswer),
}

/// The dialog.
pub struct AddShortcut {
	sink: Arc<dyn Fn(Option<Request>) + Send + Sync>,
	name: String,
	runs: String,
	arguments: String,
	start_in: String,
	icon: Option<PathBuf>,
	/// What the last Add found missing, beside its field.
	missing: Missing,
}

/// Which required fields the last Add found empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Missing {
	/// The name is empty.
	pub name: bool,
	/// What it runs is empty.
	pub runs: bool,
}

/// A message about a field, in the error colour right under it; the field's own outline is red too.
fn problem(key: crate::i18n::Key, width: f32) -> Element<DialogMsg> {
	Element::from(Label::new(ui(key)).style("ui-sm").tone(LabelTone::Error)).width(Dim::Px(width))
}

impl AddShortcut {
	/// A dialog answering through `sink`.
	pub fn new(sink: Arc<dyn Fn(Option<Request>) + Send + Sync>) -> AddShortcut {
		AddShortcut {
			sink,
			name: String::new(),
			runs: String::new(),
			arguments: String::new(),
			start_in: String::new(),
			icon: None,
			missing: Missing::default(),
		}
	}

	/// The required fields that are empty.
	pub fn missing(&self) -> Missing {
		Missing {
			name: self.name.trim().is_empty(),
			runs: self.runs.trim().is_empty(),
		}
	}

	fn request(&self) -> Result<Request, Missing> {
		let missing = self.missing();
		if missing != Missing::default() {
			return Err(missing);
		}
		let some = |text: &str| Some(text.trim().to_string()).filter(|text| !text.is_empty());
		Ok(Request {
			name: self.name.trim().to_string(),
			target: self.runs.trim().to_string(),
			arguments: some(&self.arguments),
			start_in: some(&self.start_in),
			icon: self.icon.clone(),
		})
	}
}

impl App for AddShortcut {
	type Msg = DialogMsg;

	fn update(&mut self, message: DialogMsg) -> Task<DialogMsg> {
		match message {
			DialogMsg::Field(field, text) => match field {
				Field::Name => {
					self.name = text;
					self.missing.name = false;
				}
				Field::Runs => {
					self.runs = text;
					self.missing.runs = false;
				}
				Field::Arguments => self.arguments = text,
				Field::StartIn => self.start_in = text,
			},
			DialogMsg::ChooseIcon => {
				return Task::spawn(|proxy| {
					pick_in_background(choosers::icon(s(msg::SHORTCUT_ICON_FILE)), move |path| {
						proxy.send(DialogMsg::Icon(path));
					});
				});
			}
			DialogMsg::Icon(path) => self.icon = path.or(self.icon.take()),
			DialogMsg::Answer(answer) => {
				if !answer.confirmed() {
					(self.sink)(None);
					return Task::command(Command::Window(WindowAction::Close));
				}
				match self.request() {
					Ok(request) => {
						(self.sink)(Some(request));
						return Task::command(Command::Window(WindowAction::Close));
					}
					Err(missing) => self.missing = missing,
				}
			}
		}
		Task::none()
	}

	fn view(&self) -> Element<DialogMsg> {
		let text = |label: crate::i18n::Key, value: &str, field: Field, invalid: bool| {
			field_row(
				ui(label),
				sized(
					TextField::new(ui(label), value.to_string())
						.invalid(invalid)
						.on_change(move |text| DialogMsg::Field(field, text)),
					FIELD_WIDTH,
				),
			)
		};
		let width = SIZE.0 as f32 - 60.0;
		let icon_label = self
			.icon
			.as_ref()
			.and_then(|path| path.file_name())
			.map(|name| UiText::data(name.to_string_lossy().to_string()))
			.unwrap_or_else(|| ui(msg::SHORTCUT_ICON_PROGRAM));
		let mut rows: Vec<Element<DialogMsg>> = Vec::new();
		rows.push(text(
			msg::SHORTCUT_NAME,
			&self.name,
			Field::Name,
			self.missing.name,
		));
		if self.missing.name {
			rows.push(problem(msg::SHORTCUT_ERROR_NAME, width));
		}
		rows.push(text(
			msg::SHORTCUT_RUNS,
			&self.runs,
			Field::Runs,
			self.missing.runs,
		));
		if self.missing.runs {
			rows.push(problem(msg::SHORTCUT_ERROR_RUNS, width));
		}
		rows.push(note_in(ui(msg::SHORTCUT_RUNS_NOTE), width));
		rows.extend([
			text(
				msg::SHORTCUT_ARGUMENTS,
				&self.arguments,
				Field::Arguments,
				false,
			),
			text(
				msg::SHORTCUT_START_IN,
				&self.start_in,
				Field::StartIn,
				false,
			),
			field_row(
				ui(msg::SHORTCUT_ICON),
				row([
					Element::from(Label::new(icon_label)).width(Dim::Px(200.0)),
					Button::new(ui(msg::SHORTCUT_ICON_CHOOSE))
						.on_press(DialogMsg::ChooseIcon)
						.into(),
				])
				.gap(Space::S2)
				.align(Align::Center),
			),
		]);
		let spec = DialogSpec::custom(ui(msg::SHORTCUT_TITLE))
			.size(SIZE)
			.button(DialogButton::new(CANCEL, ui(msg::COMMON_CANCEL)))
			.button(DialogButton::new(ACTION, ui(msg::COMMON_ADD)).variant(ButtonVariant::Primary))
			.default_button(ACTION);
		Dialog::new(spec, DialogMsg::Answer)
			.controls_style(STYLE)
			.content(super::scrolling(
				ui(msg::SHORTCUT_TITLE),
				column(rows).gap(Space::S3),
			))
			.into()
	}

	fn title(&self) -> UiText {
		ui(msg::SHORTCUT_TITLE)
	}
}
