// Preferences: work folder, downloads, memory limit, theme, motion and the build engine.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Preferences (`docs/app-screens.md`). It edits a copy of the [`Settings`] and answers with it on OK.

use std::path::PathBuf;
use std::sync::Arc;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Space, column};
use lintel_core::reference::{Label, LabelTone};
use lintel_core::task::{Command, Task};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::UiText;
use lintel_shell::dialog_window::pick_in_background;
use lintel_widgets::button::ButtonVariant;
use lintel_widgets::checkbox::Checkbox;
use lintel_widgets::dialog::{ACTION, CANCEL, Dialog, DialogAnswer, DialogButton, DialogSpec};
use lintel_widgets::dropdown::{Dropdown, DropdownOption};
use lintel_widgets::file_picker::FilePicker;
use lintel_widgets::radio::{RadioGroup, RadioOption};

use super::STYLE;
use crate::config::{Settings, ThemeChoice};
use crate::i18n::{msg, t, ui};
use crate::ui::{FIELD_WIDTH, field_row, note_in, sized};

/// The window's size.
pub const SIZE: (f64, f64) = (620.0, 520.0);

/// The memory limits offered, in GiB.
pub const MEMORY: [u32; 4] = [4, 8, 16, 32];

/// Preferences' messages.
#[derive(Clone, Debug)]
pub enum DialogMsg {
	/// The work folder text changed.
	Work(String),
	/// Open the folder chooser.
	Browse,
	/// The chooser answered.
	Browsed(Option<PathBuf>),
	/// The offline box changed.
	Offline(bool),
	/// The memory drop-down opened or closed.
	MemoryOpen(bool),
	/// A memory limit was picked (0 is no limit).
	Memory(usize),
	/// A theme was chosen.
	Theme(usize),
	/// The reduce-motion box changed.
	Motion(bool),
	/// A button or a key answered.
	Answer(DialogAnswer),
}

/// The dialog.
pub struct Preferences {
	settings: Settings,
	memory_open: bool,
	desktop_scheme_known: bool,
	sink: Arc<dyn Fn(Option<Settings>) + Send + Sync>,
}

impl Preferences {
	/// A dialog editing `settings`, answering through `sink`.
	pub fn new(
		settings: Settings,
		sink: Arc<dyn Fn(Option<Settings>) + Send + Sync>,
	) -> Preferences {
		Preferences {
			settings,
			memory_open: false,
			desktop_scheme_known: true,
			sink,
		}
	}

	/// Says whether the desktop reports a light or dark setting. When it does not, "Follow the system" shows a note that
	/// it uses dark.
	pub fn desktop_scheme_known(mut self, known: bool) -> Preferences {
		self.desktop_scheme_known = known;
		self
	}
}

impl App for Preferences {
	type Msg = DialogMsg;

	fn update(&mut self, message: DialogMsg) -> Task<DialogMsg> {
		match message {
			DialogMsg::Work(text) => {
				self.settings.work_folder = Some(text).filter(|text| !text.is_empty())
			}
			DialogMsg::Browse => {
				return Task::spawn(|proxy| {
					pick_in_background(
						crate::choosers::folder(crate::i18n::s(msg::PREFS_WORK_FOLDER)),
						move |path| {
							proxy.send(DialogMsg::Browsed(path));
						},
					);
				});
			}
			DialogMsg::Browsed(path) => {
				if let Some(path) = path {
					self.settings.work_folder = Some(path.to_string_lossy().to_string());
				}
			}
			DialogMsg::Offline(on) => self.settings.offline = on,
			DialogMsg::MemoryOpen(open) => self.memory_open = open,
			DialogMsg::Memory(index) => {
				self.settings.memory_gib = index.checked_sub(1).map(|at| MEMORY[at]);
				self.memory_open = false;
			}
			DialogMsg::Theme(index) => {
				self.settings.theme =
					[ThemeChoice::System, ThemeChoice::Dark, ThemeChoice::Light][index.min(2)];
			}
			DialogMsg::Motion(on) => self.settings.reduced_motion = on,
			DialogMsg::Answer(answer) => {
				(self.sink)(answer.confirmed().then(|| self.settings.clone()));
				return Task::command(Command::Window(WindowAction::Close));
			}
		}
		Task::none()
	}

	fn view(&self) -> Element<DialogMsg> {
		let work = self.settings.work_folder.clone().unwrap_or_default();
		let mut memory = vec![DropdownOption::new(ui(msg::PREFS_MEMORY_NONE))];
		memory.extend(
			MEMORY
				.iter()
				.map(|gib| DropdownOption::new(t(msg::PREFS_MEMORY_VALUE).arg("gib", gib).ui())),
		);
		let selected = self
			.settings
			.memory_gib
			.and_then(|gib| MEMORY.iter().position(|have| *have == gib))
			.map_or(0, |at| at + 1);
		let theme = match self.settings.theme {
			ThemeChoice::System => 0,
			ThemeChoice::Dark => 1,
			ThemeChoice::Light => 2,
		};
		let engine = if cfg!(target_os = "linux") {
			ui(msg::PREFS_ENGINE_LINUX)
		} else {
			ui(msg::PREFS_ENGINE_UNAVAILABLE)
		};
		let caption = |text: UiText| -> Element<DialogMsg> {
			Label::new(text).tone(LabelTone::Secondary).into()
		};
		let mut rows: Vec<Element<DialogMsg>> = vec![
			caption(ui(msg::PREFS_WORK_FOLDER)),
			sized(
				FilePicker::new(ui(msg::PREFS_WORK_FOLDER), work)
					.on_change(DialogMsg::Work)
					.on_browse(DialogMsg::Browse),
				FIELD_WIDTH + 140.0,
			),
			note_in(ui(msg::PREFS_WORK_FOLDER_NOTE), SIZE.0 as f32 - 60.0),
			Checkbox::new(ui(msg::PREFS_OFFLINE), self.settings.offline)
				.on_change(DialogMsg::Offline)
				.into(),
			field_row(
				ui(msg::PREFS_MEMORY),
				sized(
					Dropdown::new(ui(msg::PREFS_MEMORY), memory)
						.selected(Some(selected))
						.open(self.memory_open)
						.on_open_change(DialogMsg::MemoryOpen)
						.on_select(DialogMsg::Memory),
					200.0,
				),
			),
			caption(ui(msg::PREFS_THEME)),
			RadioGroup::new(
				ui(msg::PREFS_THEME),
				[
					RadioOption::new(ui(msg::PREFS_THEME_SYSTEM)),
					RadioOption::new(ui(msg::PREFS_THEME_DARK)),
					RadioOption::new(ui(msg::PREFS_THEME_LIGHT)),
				],
			)
			.selected(Some(theme))
			.on_select(DialogMsg::Theme)
			.into(),
			Checkbox::new(ui(msg::PREFS_REDUCED_MOTION), self.settings.reduced_motion)
				.on_change(DialogMsg::Motion)
				.into(),
			field_row(
				ui(msg::PREFS_ENGINE),
				note_in(engine, SIZE.0 as f32 - 240.0),
			),
		];
		if self.settings.theme == ThemeChoice::System && !self.desktop_scheme_known {
			// Right under the theme choices.
			rows.insert(
				7,
				note_in(ui(msg::PREFS_THEME_SYSTEM_UNKNOWN), SIZE.0 as f32 - 60.0),
			);
		}
		let spec = DialogSpec::custom(ui(msg::PREFS_TITLE))
			.size(SIZE)
			.button(DialogButton::new(CANCEL, ui(msg::COMMON_CANCEL)))
			.button(DialogButton::new(ACTION, ui(msg::COMMON_OK)).variant(ButtonVariant::Primary))
			.default_button(ACTION);
		Dialog::new(spec, DialogMsg::Answer)
			.controls_style(STYLE)
			.content(super::scrolling(
				ui(msg::PREFS_TITLE),
				column(rows).gap(Space::S3),
			))
			.into()
	}

	fn title(&self) -> UiText {
		ui(msg::PREFS_TITLE)
	}
}
