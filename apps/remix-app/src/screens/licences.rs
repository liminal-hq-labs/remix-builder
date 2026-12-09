// S7, Licences and sources: components, your files, the sources to package, and the checks and warnings.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! S7 (`docs/app-screens.md`). The data is read in-process (`licdata`) and kept until the screen is left or an edit
//! changes it; "Check again" reads it again. The only things that leave the process are `remix licences fetch --yes`
//! (after D6) and the package folder's opening. Declaring and packaging a source are `remix-model` transactions,
//! journalled as the commands a person would type. Everything about the person's files is a warning that can be read
//! and ignored (`docs/licences.md`).

use lintel_core::element::Element;
use lintel_core::layout::{Align, Space, column, row};
use lintel_core::reference::{Label, LabelTone};
use lintel_i18n::UiText;
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::checkbox::Checkbox;
use lintel_widgets::progress::ProgressBar;
use lintel_widgets::tabs::{TabItem, tabs};

use crate::app::{Msg, RemixBuilder};
use crate::i18n::{msg, t, ui};
use crate::licdata::{CheckState, LicData, SourceState};
use crate::report::size_text;
use crate::ui::{note, para, section, title};
use crate::widgets::table::{Col, table, text};

impl RemixBuilder {
	pub(crate) fn licences_view(&self) -> Element<Msg> {
		if self.session.is_none() {
			return self.no_remix(ui(msg::LICENCES_HEADING));
		}
		let empty = LicData::default();
		let data = self.lic.as_ref().unwrap_or(&empty);
		let package = self
			.session
			.as_ref()
			.map(|session| session.root().join("out").join("licences"));
		let has_package = package.as_ref().is_some_and(|path| path.is_dir());
		let head = row([
			title(ui(msg::LICENCES_HEADING))
				.grow(1.0)
				.min_width(lintel_core::layout::Dim::Px(0.0)),
			Button::new(ui(msg::LICENCES_CHECK_AGAIN))
				.on_press(Msg::LicRefresh)
				.into(),
			Element::from(Button::new(ui(msg::LICENCES_OPEN_PACKAGE)).on_press(Msg::OpenPackage))
				.disabled(!has_package),
		])
		.gap(Space::S2)
		.align(Align::Center);
		let checks_label = if data.warnings.is_empty() {
			ui(msg::LICENCES_TAB_CHECKS)
		} else {
			t(msg::LICENCES_TAB_CHECKS_COUNT)
				.arg("count", data.warnings.len())
				.ui()
		};
		let strip = tabs(
			ui(msg::LICENCES_TABS),
			[
				TabItem::new(ui(msg::LICENCES_TAB_COMPONENTS)),
				TabItem::new(ui(msg::LICENCES_TAB_FILES)),
				TabItem::new(ui(msg::LICENCES_TAB_SOURCES)),
				TabItem::new(checks_label),
			],
			self.lic_tab,
			Msg::LicTab,
		);
		let body = match self.lic_tab {
			0 => self.components_panel(data),
			1 => self.files_panel(data),
			2 => self.sources_panel(data),
			_ => self.checks_panel(data),
		};
		self.page(vec![
			head,
			note(t(msg::LICENCES_NOT_ADVICE).ui()),
			strip,
			column(body).gap(Space::S3),
		])
	}

	fn components_panel(&self, data: &LicData) -> Vec<Element<Msg>> {
		let mut parts: Vec<Element<Msg>> = Vec::new();
		if !data.kit {
			parts.push(note(ui(msg::LICENCES_NO_KIT)));
		}
		let rows = data
			.components
			.iter()
			.map(|component| {
				let from = if component.yours {
					ui(msg::LICENCES_FROM_YOU).resolve()
				} else {
					component.from.clone()
				};
				let mut source = if component.source.is_empty() {
					"—".to_string()
				} else {
					component.source.clone()
				};
				if component.packaged {
					source.push_str(" ✓P");
				}
				vec![
					text(component.name.clone()),
					text(component.licence.clone()),
					text(from),
					text(source),
				]
			})
			.collect::<Vec<_>>();
		if rows.is_empty() {
			parts.push(note(ui(msg::LICENCES_COMPONENTS_NONE)));
		} else {
			parts.push(table(
				ui(msg::LICENCES_TABLE_COMPONENTS),
				&[
					Col::flexible(ui(msg::LICENCES_COL_COMPONENT)),
					Col::fixed(ui(msg::LICENCES_COL_LICENCE), 220.0),
					Col::fixed(ui(msg::LICENCES_COL_FROM), 110.0),
					Col::fixed(ui(msg::LICENCES_COL_SOURCE), 170.0),
				],
				rows,
			));
			parts.push(note(ui(msg::LICENCES_PACKAGED_MARK)));
		}
		parts
	}

	fn files_panel(&self, data: &LicData) -> Vec<Element<Msg>> {
		let mut parts: Vec<Element<Msg>> = Vec::new();
		let rows = data
			.files
			.iter()
			.map(|file| {
				let action: Element<Msg> = if file.component.is_none() {
					Element::from(
						Button::new(ui(msg::LICENCES_DECLARE))
							.accessible_name(
								t(msg::LICENCES_DECLARE_FOR).arg("file", &file.dest).ui(),
							)
							.on_press(Msg::Declare(file.key.clone())),
					)
				} else {
					text("")
				};
				vec![
					text(file.dest.clone()),
					text(file.component.clone().unwrap_or_else(|| "—".to_string())),
					text(
						file.licence
							.clone()
							.unwrap_or_else(|| ui(msg::LICENCES_NOT_DECLARED).resolve()),
					),
					text(file.note.clone().unwrap_or_else(|| "—".to_string())),
					action,
				]
			})
			.collect::<Vec<_>>();
		if rows.is_empty() {
			parts.push(note(ui(msg::LICENCES_FILES_NONE)));
		} else {
			parts.push(table(
				ui(msg::LICENCES_TABLE_FILES),
				&[
					Col::flexible(ui(msg::LICENCES_COL_FILE)),
					Col::fixed(ui(msg::LICENCES_COL_COMPONENT), 150.0),
					Col::fixed(ui(msg::LICENCES_COL_LICENCE), 130.0),
					Col::fixed(ui(msg::LICENCES_COL_SOURCE_NOTE), 130.0),
					Col::action(ui(msg::LICENCES_COL_ACTION), 130.0),
				],
				rows,
			));
		}
		parts.push(note(ui(msg::LICENCES_DECLARE_OPTIONAL)));
		parts
	}

	fn sources_panel(&self, data: &LicData) -> Vec<Element<Msg>> {
		let mut parts: Vec<Element<Msg>> = vec![para(ui(msg::SOURCES_LEDE))];
		if !data.kit {
			parts.push(note(ui(msg::LICENCES_NO_KIT)));
			return parts;
		}
		let fetching = self.fetch.as_ref().is_some_and(|run| run.running());
		for source in &data.sources {
			let size = source
				.size
				.map(size_text)
				.unwrap_or_else(|| ui(msg::SOURCES_SIZE_UNKNOWN).resolve());
			let state = match source.state {
				SourceState::Fetched => ui(msg::SOURCES_FETCHED),
				SourceState::Partial => ui(msg::SOURCES_PARTIAL),
				SourceState::Missing => ui(msg::SOURCES_NOT_FETCHED),
				SourceState::Unavailable => ui(msg::SOURCES_UNAVAILABLE),
				SourceState::MadeAtBuild => ui(msg::SOURCES_MADE_AT_BUILD),
			};
			let label = t(msg::SOURCES_ITEM)
				.arg("name", &source.name)
				.arg("size", size)
				.arg("state", state.resolve())
				.ui();
			let id = source.id.clone();
			let tick = Checkbox::new(label, source.included)
				.on_change(move |on| Msg::PackageSource(id.clone(), on));
			parts.push(
				Element::from(tick).disabled(source.state == SourceState::Unavailable || fetching),
			);
		}
		let chosen = data.sources.iter().filter(|source| source.included).count();
		parts.push(para(
			t(msg::SOURCES_TOTAL)
				.arg("count", chosen)
				.arg("size", size_text(data.total))
				.arg("fetch", size_text(data.to_fetch))
				.ui(),
		));
		if data.unknown_sizes > 0 {
			parts.push(note(
				t(msg::SOURCES_UNKNOWN_SIZES)
					.arg("count", data.unknown_sizes)
					.ui(),
			));
		}
		if let Some(run) = &self.fetch {
			parts.push(self.fetch_progress(run));
		}
		let needs_fetch = data.to_fetch > 0
			|| data.sources.iter().any(|source| {
				source.included
					&& matches!(source.state, SourceState::Missing | SourceState::Partial)
			});
		parts.push(
			row([
				Button::new(ui(msg::SOURCES_INCLUDE_ALL))
					.on_press(Msg::IncludeAll)
					.into(),
				Element::from(
					Button::new(ui(msg::SOURCES_FETCH))
						.variant(ButtonVariant::Primary)
						.on_press(Msg::AskFetch),
				)
				.disabled(!needs_fetch || fetching),
				if fetching {
					Button::new(ui(msg::SOURCES_CANCEL_FETCH))
						.on_press(Msg::CancelFetch)
						.into()
				} else {
					column(Vec::<Element<Msg>>::new())
				},
			])
			.gap(Space::S2),
		);
		parts.push(note(ui(msg::SOURCES_WHERE)));
		parts
	}

	fn fetch_progress(&self, run: &crate::run::BuildRun) -> Element<Msg> {
		let name = run
			.stages
			.last()
			.map(|stage| stage.title.clone())
			.unwrap_or_else(|| ui(msg::FETCH_STARTING).resolve());
		match run.progress {
			Some((done, total, _)) if total > 0 => ProgressBar::determinate(
				t(msg::FETCH_PROGRESS)
					.arg("name", &name)
					.arg("done", size_text(done))
					.arg("size", size_text(total))
					.ui(),
				done as f32 / total as f32,
			)
			.into(),
			_ => ProgressBar::indeterminate(UiText::data(name)).into(),
		}
	}

	fn checks_panel(&self, data: &LicData) -> Vec<Element<Msg>> {
		let mut parts: Vec<Element<Msg>> = vec![section(ui(msg::WARNINGS_HEADING))];
		if data.warnings.is_empty() {
			parts.push(note(ui(msg::WARNINGS_NONE)));
		}
		for warning in &data.warnings {
			parts.push(status_row(
				"⚠",
				ui(msg::WARNINGS_WORD),
				UiText::data(warning_words(warning)),
			));
		}
		parts.push(section(ui(msg::CHECKS_HEADING)));
		parts.push(note(ui(msg::CHECKS_NOTE)));
		for (check, state) in &data.checks {
			let word = match state {
				CheckState::Passed => ("✓", ui(msg::CHECK_PASSED)),
				CheckState::Failed => ("×", ui(msg::CHECK_FAILED)),
				CheckState::NotRun => ("○", ui(msg::CHECK_NOT_RUN)),
			};
			parts.push(status_row(word.0, word.1, check_text(*check)));
		}
		parts
	}
}

/// A warning in plain words, naming what it is about the way the other tables do. A code this does not know keeps the
/// tool's own sentence.
fn warning_words(warning: &crate::licdata::WarningRow) -> String {
	let key = match warning.code.as_str() {
		"WARN-UNDECLARED" => msg::WARN_UNDECLARED,
		"WARN-NO-SOURCE" => msg::WARN_NO_SOURCE,
		"WARN-NONCOMMERCIAL" => msg::WARN_NONCOMMERCIAL,
		"WARN-LICENCE-UNKNOWN" => msg::WARN_LICENCE_UNKNOWN,
		"WARN-CONTACT" => return crate::i18n::s(msg::WARN_CONTACT),
		"WARN-MICROSOFT" => msg::WARN_MICROSOFT,
		_ => {
			return t(msg::WARN_OTHER)
				.arg("name", &warning.name)
				.arg("text", &warning.text)
				.resolve();
		}
	};
	t(key)
		.arg("name", &warning.name)
		.arg("licence", &warning.licence)
		.resolve()
}

fn check_text(check: remix_licence::Check) -> UiText {
	use remix_licence::Check;
	ui(match check {
		Check::Text => msg::CHECK_TEXT,
		Check::Unknown => msg::CHECK_UNKNOWN,
		Check::Credit => msg::CHECK_CREDIT,
		Check::Source => msg::CHECK_SOURCE,
		Check::Packaged => msg::CHECK_PACKAGED,
		Check::Match => msg::CHECK_MATCH,
		Check::Unofficial => msg::CHECK_UNOFFICIAL,
	})
}

/// A status row: a mark, a word (never colour alone) and the text.
pub(crate) fn status_row(mark: &'static str, word: UiText, text: UiText) -> Element<Msg> {
	row([
		Element::from(Label::new(UiText::data(mark)))
			.width(lintel_core::layout::Dim::Px(20.0))
			.shrink(0.0),
		Element::from(Label::new(word).tone(LabelTone::Secondary))
			.width(lintel_core::layout::Dim::Px(crate::widgets::table::scaled(
				90.0,
			)))
			.shrink(0.0),
		crate::ui::flexible(Label::new(text), 640.0).min_width(lintel_core::layout::Dim::Px(0.0)),
	])
	.gap(Space::S2)
	.align(Align::Start)
}
