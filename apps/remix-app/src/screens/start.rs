// S1, Start: pattern cards, a new remix's name and folder, open a folder, recent remixes and the base disc.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! S1 (`docs/app-screens.md`). The cards come from `remix-model`'s patterns; a pattern whose needs the base cannot meet
//! (`minimal` needs a trimmed disc) is shown off with the reason. Making a remix needs a base disc file, which is chosen
//! here and kept in Preferences' settings; downloading one is asked for on the build screen (WP-RMX-11).

use std::path::Path;

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Space, column, row};
use lintel_core::reference::{Label, LabelTone};
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::card::card;
use lintel_widgets::file_picker::FilePicker;
use lintel_widgets::heading::Heading;
use lintel_widgets::separator::Separator;
use lintel_widgets::text_field::TextField;
use remix_model::Pattern;
use remix_preview::scheme_colours;

use crate::app::{Msg, RemixBuilder};
use crate::i18n::{Key, msg, t, ui};
use crate::ui::{FIELD_WIDTH, field_row, note, para, section, sized, title};
use crate::widgets::image::{ImageView, Picture};

/// A card's width.
const CARD_WIDTH: f32 = 205.0;

fn pattern_words(id: &str) -> Option<(Key, Key)> {
	Some(match id {
		"afterglow" => (msg::PATTERN_AFTERGLOW_TITLE, msg::PATTERN_AFTERGLOW_SUMMARY),
		"dark" => (msg::PATTERN_DARK_TITLE, msg::PATTERN_DARK_SUMMARY),
		"retro" => (msg::PATTERN_RETRO_TITLE, msg::PATTERN_RETRO_SUMMARY),
		"kiosk" => (msg::PATTERN_KIOSK_TITLE, msg::PATTERN_KIOSK_SUMMARY),
		"quill-style" => (
			msg::PATTERN_QUILL_STYLE_TITLE,
			msg::PATTERN_QUILL_STYLE_SUMMARY,
		),
		"minimal" => (msg::PATTERN_MINIMAL_TITLE, msg::PATTERN_MINIMAL_SUMMARY),
		"quill-tryme" => (
			msg::PATTERN_QUILL_TRYME_TITLE,
			msg::PATTERN_QUILL_TRYME_SUMMARY,
		),
		_ => return None,
	})
}

/// The scheme a pattern sets, or the base's default.
fn pattern_scheme(pattern: &Pattern) -> String {
	pattern
		.recipe
		.get("appearance")
		.and_then(|table| table.get("scheme"))
		.and_then(|item| item.as_str())
		.unwrap_or("dusk")
		.to_string()
}

/// A small drawing of a desktop in the pattern's colours: the desktop, a window with its title bar and the taskbar.
pub fn thumbnail(scheme: &str) -> Picture {
	let colours = scheme_colours(scheme).or_else(|| scheme_colours("dusk"));
	let Some(colours) = colours else {
		return Picture::solid(64, 48, [40, 40, 48]);
	};
	let (width, height) = (64_u32, 48_u32);
	let mut rgba = Vec::with_capacity((width * height * 4) as usize);
	for y in 0..height {
		for x in 0..width {
			let colour = if y >= height - 6 {
				if x < 12 {
					colours.start
				} else {
					colours.taskbar
				}
			} else if (14..46).contains(&x) && (8..34).contains(&y) {
				if y < 14 {
					colours.active_title
				} else {
					colours.window
				}
			} else {
				colours.desktop
			};
			rgba.extend_from_slice(&[colour[0], colour[1], colour[2], 255]);
		}
	}
	Picture::new(width, height, rgba).unwrap_or_else(|| Picture::solid(1, 1, [0, 0, 0]))
}

impl RemixBuilder {
	fn pattern_card(&self, index: usize, pattern: &Pattern) -> Element<Msg> {
		let (name, summary) = match pattern_words(&pattern.id) {
			Some((title, summary)) => (crate::i18n::s(title), crate::i18n::s(summary)),
			None => (pattern.title.clone(), pattern.summary.clone()),
		};
		let unavailable = pattern.unmet_need(None).is_some();
		let selected = index == self.pattern;
		let label = if selected {
			t(msg::PATTERN_SELECTED).arg("name", &name).resolve()
		} else {
			t(msg::PATTERN_USE).arg("name", &name).resolve()
		};
		let alt = t(msg::START_PATTERN_ALT).arg("name", &name).ui();
		let mut body: Vec<Element<Msg>> = vec![
			ImageView::new(thumbnail(&pattern_scheme(pattern)), alt)
				.width(CARD_WIDTH - 40.0)
				.into(),
			Heading::card_title(lintel_i18n::UiText::data(name.clone())).into(),
			Element::from(
				Label::new(lintel_i18n::UiText::data(summary))
					.style("ui-sm")
					.tone(LabelTone::Muted),
			)
			.width(Dim::Px(CARD_WIDTH - 40.0)),
		];
		if unavailable {
			body.push(
				Element::from(Label::new(ui(msg::PATTERN_UNAVAILABLE)).style("ui-sm"))
					.width(Dim::Px(CARD_WIDTH - 40.0)),
			);
		}
		body.push(
			Element::from(
				Button::new(lintel_i18n::UiText::data(label))
					.variant(if selected {
						ButtonVariant::Primary
					} else {
						ButtonVariant::Secondary
					})
					.on_press(Msg::PickPattern(index)),
			)
			.disabled(unavailable),
		);
		card(body)
			.width(Dim::Px(CARD_WIDTH))
			.key(("pattern", index))
	}

	fn base_value(&self) -> lintel_i18n::UiText {
		match self.settings.base_disc.as_deref() {
			Some(path) => {
				let file = Path::new(path)
					.file_name()
					.map(|name| name.to_string_lossy().to_string())
					.unwrap_or_default();
				let state = if Path::new(path).is_file() {
					crate::i18n::s(msg::START_BASE_READY)
				} else {
					crate::i18n::s(msg::START_BASE_NOT_DOWNLOADED)
				};
				t(msg::START_BASE_VALUE)
					.arg("title", crate::i18n::s(msg::START_BASE_TITLE))
					.arg("sha", file)
					.arg("state", state)
					.ui()
			}
			None => t(msg::START_BASE_VALUE)
				.arg("title", crate::i18n::s(msg::START_BASE_TITLE))
				.arg("sha", crate::i18n::s(msg::START_BASE_UNKNOWN))
				.arg("state", crate::i18n::s(msg::START_BASE_NOT_DOWNLOADED))
				.ui(),
		}
	}

	pub(crate) fn start_view(&self) -> Element<Msg> {
		let cards: Vec<Element<Msg>> = self
			.patterns
			.iter()
			.enumerate()
			.map(|(index, pattern)| self.pattern_card(index, pattern))
			.collect();
		let mut lines: Vec<Element<Msg>> = Vec::new();
		let mut cards = cards.into_iter().peekable();
		while cards.peek().is_some() {
			lines.push(
				row(cards.by_ref().take(4))
					.gap(Space::S3)
					.align(Align::Start),
			);
		}
		let mut body: Vec<Element<Msg>> = vec![
			title(ui(msg::START_HEADING)),
			para(ui(msg::START_LEDE)),
			section(ui(msg::START_PATTERNS)),
		];
		body.push(column(lines).gap(Space::S3));
		body.push(field_row(
			ui(msg::START_NAME),
			sized(
				TextField::new(ui(msg::START_NAME), self.new_name.clone())
					.on_change(Msg::NewName)
					.on_submit(Msg::Create),
				FIELD_WIDTH,
			),
		));
		body.push(sized(
			FilePicker::new(ui(msg::START_FOLDER), self.new_folder.clone())
				.on_change(Msg::NewFolder)
				.on_browse(Msg::ChooseNewFolder),
			FIELD_WIDTH + 160.0,
		));
		body.push(
			Element::from(
				Button::new(ui(msg::START_CREATE))
					.variant(ButtonVariant::Primary)
					.on_press(Msg::Create),
			)
			.disabled(self.creating)
			.align_self(Align::Start),
		);
		body.push(Separator::horizontal().into());
		body.push(section(ui(msg::START_OPEN_HEADING)));
		body.push(
			Element::from(Button::new(ui(msg::START_OPEN)).on_press(Msg::OpenFolder))
				.align_self(Align::Start),
		);
		body.push(Element::from(
			Label::new(ui(msg::START_RECENT)).tone(LabelTone::Secondary),
		));
		if self.settings.recent.is_empty() {
			body.push(note(ui(msg::START_RECENT_NONE)));
		}
		for (index, recent) in self.settings.recent.iter().enumerate() {
			body.push(
				Element::from(
					Button::new(
						t(msg::START_RECENT_ITEM)
							.arg("name", &recent.name)
							.arg("path", &recent.path)
							.ui(),
					)
					.on_press(Msg::OpenRecent(index)),
				)
				.align_self(Align::Start)
				.key(("recent", index)),
			);
		}
		body.push(Separator::horizontal().into());
		body.push(
			row([
				Element::from(Label::new(ui(msg::START_BASE)).tone(LabelTone::Secondary))
					.width(Dim::Px(crate::ui::LABEL_WIDTH)),
				Element::from(Label::new(self.base_value())).width(Dim::Px(430.0)),
				Button::new(ui(msg::START_BASE_CHANGE))
					.on_press(Msg::ChooseBase)
					.into(),
			])
			.gap(Space::S3)
			.align(Align::Center),
		);
		self.page(body)
	}
}
