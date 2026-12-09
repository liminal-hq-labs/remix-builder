// D1, Add files (and component): the files, where they go, and who made them (optional).
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! D1 (`docs/app-screens.md`). It collects a [`Request`]; the main window runs it as `remix add component` (when a new
//! component is declared) and one `remix add file` per file, so the journal reads as the commands a person would type.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Space, column};
use lintel_core::reference::{Label, LabelTone};
use lintel_core::task::{Command, Task};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::UiText;
use lintel_shell::dialog_window::pick_in_background;
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::dialog::{ACTION, CANCEL, Dialog, DialogAnswer, DialogButton, DialogSpec};
use lintel_widgets::dropdown::{Dropdown, DropdownOption};
use lintel_widgets::radio::{RadioGroup, RadioOption};
use lintel_widgets::text_field::TextField;

use super::STYLE;
use crate::choosers;
use crate::i18n::{msg, s, t, ui};
use crate::ui::{FIELD_WIDTH, field_row, note_in, sized};

/// The window's size.
pub const SIZE: (f64, f64) = (600.0, 640.0);

/// The licences the drop-down offers; any other text can be typed into the recipe from the command line.
pub const LICENCES: [&str; 7] = [
	"MIT",
	"Apache-2.0",
	"Apache-2.0 OR MIT",
	"GPL-2.0-or-later",
	"LGPL-2.1-or-later",
	"MPL-2.0",
	"CC-BY-4.0",
];

/// A component declared for the files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewComponent {
	/// Its id, made from the name.
	pub id: String,
	/// Its name.
	pub name: String,
	/// Its licence.
	pub licence: String,
	/// Its copyright line.
	pub copyright: String,
	/// A licence text to keep with it.
	pub licence_file: Option<PathBuf>,
	/// Where its source is: `included` or a URL.
	pub source: Option<String>,
}

/// Who made the files, if the person says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Declared {
	/// Not declared now.
	None,
	/// An existing component, by id.
	Existing(String),
	/// A new one.
	New(NewComponent),
}

/// What D1 collects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
	/// The files, on this computer.
	pub files: Vec<PathBuf>,
	/// The folder on drive C: they go in, such as `Sunset` (the model refuses a drive letter and the drive's root).
	pub folder: String,
	/// For a folder that was added whole: each file's path inside it, parallel to `files`. Empty for plain files.
	pub relative: Vec<String>,
	/// Who made them.
	pub declared: Declared,
}

impl Request {
	/// Each file and where it goes on the installed system.
	pub fn destinations(&self) -> Vec<(PathBuf, String)> {
		let folder = self.folder.trim_matches(['\\', '/', ' ']);
		self.files
			.iter()
			.enumerate()
			.map(|(index, source)| {
				let name = self.relative.get(index).cloned().unwrap_or_else(|| {
					source
						.file_name()
						.map(|name| name.to_string_lossy().to_string())
						.unwrap_or_default()
				});
				let destination = if folder.is_empty() {
					name
				} else {
					format!("{folder}\\{name}")
				};
				(source.clone(), destination)
			})
			.collect()
	}
}

/// Whether a file name looks like one of Microsoft's (a heuristic, only ever a warning).
pub fn looks_microsoft(path: &Path) -> bool {
	let name = path
		.file_name()
		.map(|name| name.to_string_lossy().to_lowercase())
		.unwrap_or_default();
	name.contains("microsoft") || name.starts_with("msvc") || name.starts_with("mfc")
}

/// An id for a component made from its name.
pub fn component_id(name: &str) -> String {
	let id: String = name
		.trim()
		.chars()
		.map(|c| {
			if c.is_ascii_alphanumeric() {
				c.to_ascii_lowercase()
			} else {
				'-'
			}
		})
		.collect();
	id.split('-')
		.filter(|part| !part.is_empty())
		.collect::<Vec<_>>()
		.join("-")
}

/// What the dialog's controls say happened.
#[derive(Clone, Debug)]
pub enum Edit {
	/// The Files field's Change button.
	ChooseFiles,
	/// Files were chosen.
	Files(Vec<PathBuf>),
	/// The folder text.
	Folder(String),
	/// The declaration radios: 0 none, 1 existing, 2 new.
	Mode(usize),
	/// The existing-component drop-down opened or closed.
	PickOpen(bool),
	/// An existing component was picked.
	Pick(usize),
	/// The new component's name.
	Name(String),
	/// The licence drop-down opened or closed.
	LicenceOpen(bool),
	/// A licence was picked.
	Licence(usize),
	/// The copyright line.
	Copyright(String),
	/// Choose a licence text file.
	ChooseText,
	/// A licence text was chosen.
	Text(Option<PathBuf>),
	/// Where the source is: 0 none, 1 included, 2 at a URL.
	SourceMode(usize),
	/// The source URL.
	Url(String),
}

/// D1's messages.
#[derive(Clone, Debug)]
pub enum DialogMsg {
	/// A control changed.
	Edit(Edit),
	/// A button or a key answered.
	Answer(DialogAnswer),
}

/// The dialog.
pub struct AddFiles {
	components: Vec<(String, String)>,
	sink: Arc<dyn Fn(Option<Request>) + Send + Sync>,
	files: Vec<PathBuf>,
	folder: String,
	mode: usize,
	pick: Option<usize>,
	pick_open: bool,
	name: String,
	licence: Option<usize>,
	licence_open: bool,
	copyright: String,
	text: Option<PathBuf>,
	source_mode: usize,
	url: String,
	/// Add was pressed with nothing to add.
	missing_files: bool,
}

impl AddFiles {
	/// A dialog offering these components (id and name) and answering through `sink`.
	pub fn new(
		components: Vec<(String, String)>,
		sink: Arc<dyn Fn(Option<Request>) + Send + Sync>,
	) -> AddFiles {
		AddFiles {
			components,
			sink,
			files: Vec::new(),
			folder: String::new(),
			mode: 0,
			pick: None,
			pick_open: false,
			name: String::new(),
			licence: None,
			licence_open: false,
			copyright: String::new(),
			text: None,
			source_mode: 0,
			url: String::new(),
			missing_files: false,
		}
	}

	/// Starts with files already chosen.
	pub fn with_files(mut self, files: Vec<PathBuf>) -> AddFiles {
		self.files = files;
		self
	}

	fn request(&self) -> Option<Request> {
		if self.files.is_empty() && !(self.mode == 2 && !self.name.trim().is_empty()) {
			return None;
		}
		let declared = match self.mode {
			1 => self
				.pick
				.and_then(|index| self.components.get(index))
				.map(|(id, _)| Declared::Existing(id.clone())),
			2 if !self.name.trim().is_empty() => Some(Declared::New(NewComponent {
				id: component_id(&self.name),
				name: self.name.trim().to_string(),
				licence: self
					.licence
					.map(|index| LICENCES[index].to_string())
					.unwrap_or_default(),
				copyright: self.copyright.trim().to_string(),
				licence_file: self.text.clone(),
				source: match self.source_mode {
					1 => Some("included".to_string()),
					2 if !self.url.trim().is_empty() => Some(self.url.trim().to_string()),
					_ => None,
				},
			})),
			_ => Some(Declared::None),
		}
		.unwrap_or(Declared::None);
		Some(Request {
			files: self.files.clone(),
			folder: self.folder.clone(),
			relative: Vec::new(),
			declared,
		})
	}

	fn spec(&self) -> DialogSpec {
		DialogSpec::custom(ui(msg::ADD_FILES_TITLE))
			.size(SIZE)
			.button(DialogButton::new(CANCEL, ui(msg::COMMON_CANCEL)))
			.button(DialogButton::new(ACTION, ui(msg::COMMON_ADD)).variant(ButtonVariant::Primary))
			.default_button(ACTION)
	}

	fn form(&self) -> Element<DialogMsg> {
		let edit = |f: fn(String) -> Edit| move |text: String| DialogMsg::Edit(f(text));
		let files_text = match self.files.len() {
			0 => s(msg::ADD_FILES_NONE),
			_ => self
				.files
				.iter()
				.filter_map(|file| {
					file.file_name()
						.map(|name| name.to_string_lossy().to_string())
				})
				.collect::<Vec<_>>()
				.join(", "),
		};
		let mut rows: Vec<Element<DialogMsg>> = vec![
			field_row(
				ui(msg::ADD_FILES_FILES),
				lintel_core::layout::row([
					Element::from(Label::new(UiText::data(files_text)))
						.width(lintel_core::layout::Dim::Px(250.0)),
					Button::new(ui(if self.files.is_empty() {
						msg::ADD_FILES_CHANGE
					} else {
						msg::ADD_FILES_CHANGE_FILES
					}))
					.on_press(DialogMsg::Edit(Edit::ChooseFiles))
					.into(),
				])
				.gap(Space::S2)
				.align(lintel_core::layout::Align::Center),
			),
			field_row(
				ui(msg::ADD_FILES_PUT_IN),
				sized(
					TextField::new(ui(msg::ADD_FILES_PUT_IN_FOLDER), self.folder.clone())
						.on_change(edit(Edit::Folder)),
					FIELD_WIDTH,
				),
			),
			note_in(ui(msg::ADD_FILES_PUT_IN_HINT), SIZE.0 as f32 - 60.0),
		];
		if self.missing_files {
			rows.insert(
				1,
				Element::from(
					Label::new(ui(msg::ADD_FILES_ERROR_FILES))
						.style("ui-sm")
						.tone(LabelTone::Error),
				)
				.width(lintel_core::layout::Dim::Px(SIZE.0 as f32 - 60.0)),
			);
		}
		if let Some(file) = self.files.iter().find(|file| looks_microsoft(file)) {
			let name = file
				.file_name()
				.map(|n| n.to_string_lossy().to_string())
				.unwrap_or_default();
			rows.push(note_in(
				t(msg::ADD_FILES_MICROSOFT).arg("file", name).ui(),
				SIZE.0 as f32 - 60.0,
			));
		}
		rows.push(Element::from(
			Label::new(ui(msg::ADD_FILES_WHO)).tone(LabelTone::Secondary),
		));
		rows.push(
			RadioGroup::new(
				ui(msg::ADD_FILES_WHO),
				[
					RadioOption::new(ui(msg::ADD_FILES_SKIP)),
					RadioOption::new(ui(if self.components.is_empty() {
						msg::ADD_FILES_EXISTING_NONE
					} else {
						msg::ADD_FILES_EXISTING
					}))
					.disabled(self.components.is_empty()),
					RadioOption::new(ui(msg::ADD_FILES_NEW)),
				],
			)
			.selected(Some(self.mode))
			.on_select(|index| DialogMsg::Edit(Edit::Mode(index)))
			.into(),
		);
		if self.mode == 1 {
			rows.push(sized(
				Dropdown::new(
					ui(msg::ADD_FILES_EXISTING_PICK),
					self.components
						.iter()
						.map(|(_, name)| DropdownOption::new(UiText::data(name.clone()))),
				)
				.selected(self.pick)
				.open(self.pick_open)
				.on_open_change(|open| DialogMsg::Edit(Edit::PickOpen(open)))
				.on_select(|index| DialogMsg::Edit(Edit::Pick(index))),
				FIELD_WIDTH,
			));
		}
		if self.mode == 2 {
			rows.push(field_row(
				ui(msg::COMPONENT_NAME),
				sized(
					TextField::new(ui(msg::COMPONENT_NAME), self.name.clone())
						.on_change(edit(Edit::Name)),
					FIELD_WIDTH,
				),
			));
			rows.push(field_row(
				ui(msg::COMPONENT_LICENCE),
				sized(
					Dropdown::new(
						ui(msg::COMPONENT_LICENCE),
						LICENCES
							.iter()
							.map(|id| DropdownOption::new(UiText::data(*id))),
					)
					.placeholder(ui(msg::COMPONENT_CHOOSE_LICENCE))
					.selected(self.licence)
					.open(self.licence_open)
					.on_open_change(|open| DialogMsg::Edit(Edit::LicenceOpen(open)))
					.on_select(|index| DialogMsg::Edit(Edit::Licence(index))),
					FIELD_WIDTH,
				),
			));
			rows.push(field_row(
				ui(msg::COMPONENT_COPYRIGHT),
				sized(
					TextField::new(ui(msg::COMPONENT_COPYRIGHT), self.copyright.clone())
						.on_change(edit(Edit::Copyright)),
					FIELD_WIDTH,
				),
			));
			let text_label = self
				.text
				.as_ref()
				.and_then(|path| path.file_name())
				.map(|name| UiText::data(name.to_string_lossy().to_string()))
				.unwrap_or_else(|| ui(msg::COMPONENT_STANDARD_TEXT));
			rows.push(field_row(
				ui(msg::COMPONENT_TEXT),
				lintel_core::layout::row([
					Element::from(Label::new(text_label))
						.width(lintel_core::layout::Dim::Px(180.0)),
					Button::new(ui(msg::COMPONENT_ADD_TEXT))
						.on_press(DialogMsg::Edit(Edit::ChooseText))
						.into(),
				])
				.gap(Space::S2)
				.align(lintel_core::layout::Align::Center),
			));
			rows.push(field_row(
				ui(msg::COMPONENT_SOURCE),
				RadioGroup::new(
					ui(msg::COMPONENT_SOURCE),
					[
						RadioOption::new(ui(msg::ADD_FILES_SKIP)),
						RadioOption::new(ui(msg::COMPONENT_SOURCE_INCLUDED)),
						RadioOption::new(ui(msg::COMPONENT_SOURCE_AT)),
					],
				)
				.selected(Some(self.source_mode))
				.on_select(|index| DialogMsg::Edit(Edit::SourceMode(index)))
				.into(),
			));
			if self.source_mode == 2 {
				rows.push(field_row(
					ui(msg::COMPONENT_SOURCE_URL),
					sized(
						TextField::new(ui(msg::COMPONENT_SOURCE_URL), self.url.clone())
							.on_change(edit(Edit::Url)),
						FIELD_WIDTH,
					),
				));
			}
		}
		rows.push(note_in(ui(msg::ADD_FILES_LATER), SIZE.0 as f32 - 60.0));
		column(rows).gap(Space::S3)
	}
}

impl App for AddFiles {
	type Msg = DialogMsg;

	fn update(&mut self, message: DialogMsg) -> Task<DialogMsg> {
		match message {
			DialogMsg::Answer(answer) => {
				let request = if answer.confirmed() {
					self.request()
				} else {
					None
				};
				if answer.confirmed() && request.is_none() {
					self.missing_files = true;
					return Task::none();
				}
				(self.sink)(request);
				return Task::command(Command::Window(WindowAction::Close));
			}
			DialogMsg::Edit(edit) => match edit {
				Edit::ChooseFiles => {
					return Task::spawn(|proxy| {
						pick_in_background(
							choosers::any_file(s(msg::ADD_FILES_CHOOSE_TITLE)),
							move |path| {
								proxy
									.send(DialogMsg::Edit(Edit::Files(path.into_iter().collect())));
							},
						);
					});
				}
				Edit::Files(files) => {
					if !files.is_empty() {
						self.files = files;
						self.missing_files = false;
					}
				}
				Edit::Folder(text) => self.folder = text,
				Edit::Mode(mode) => self.mode = mode,
				Edit::PickOpen(open) => self.pick_open = open,
				Edit::Pick(index) => {
					self.pick = Some(index);
					self.pick_open = false;
				}
				Edit::Name(text) => self.name = text,
				Edit::LicenceOpen(open) => self.licence_open = open,
				Edit::Licence(index) => {
					self.licence = Some(index);
					self.licence_open = false;
				}
				Edit::Copyright(text) => self.copyright = text,
				Edit::ChooseText => {
					return Task::spawn(|proxy| {
						pick_in_background(
							choosers::licence_text(s(msg::COMPONENT_TEXT)),
							move |path| {
								proxy.send(DialogMsg::Edit(Edit::Text(path)));
							},
						);
					});
				}
				Edit::Text(path) => self.text = path.or(self.text.take()),
				Edit::SourceMode(mode) => self.source_mode = mode,
				Edit::Url(text) => self.url = text,
			},
		}
		Task::none()
	}

	fn view(&self) -> Element<DialogMsg> {
		Dialog::new(self.spec(), DialogMsg::Answer)
			.controls_style(STYLE)
			.content(super::scrolling(ui(msg::ADD_FILES_TITLE), self.form()))
			.into()
	}

	fn title(&self) -> UiText {
		ui(msg::ADD_FILES_TITLE)
	}
}
