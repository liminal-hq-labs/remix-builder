// S1, Start: pattern cards, a new remix's name and folder, open a folder, recent remixes and the base disc.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! S1 (`docs/app-screens.md`). The cards come from `remix-model`'s patterns; a pattern whose needs the base cannot meet
//! (none today: `minimal`'s trim is the engine's, WP-RMX-14) is shown off with the reason. Making a remix needs a base disc file, which is chosen
//! here and kept in Preferences' settings; downloading one is asked for on the build screen (WP-RMX-11).

use std::path::Path;

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Space, column, row, wrap_grid};
use lintel_core::reference::{Label, LabelTone};
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::card::card_footer;
use lintel_widgets::file_picker::FilePicker;
use lintel_widgets::heading::Heading;
use lintel_widgets::separator::Separator;
use lintel_widgets::text_field::TextField;
use remix_model::Pattern;

use crate::app::{Msg, RemixBuilder};
use crate::art::logo::Logo;
use crate::art::previews::placeholder;
use crate::i18n::{Key, msg, t, ui};
use crate::ui::{FIELD_WIDTH, field_row, note, para, section, sized, title};
use crate::widgets::image::ImageView;

/// The narrowest a card is: the grid fits as many columns of at least this width as it has room for and shares the rest.
const CARD_WIDTH: f32 = 205.0;

/// The picture's width in a card (the card's width less its padding).
const PICTURE_WIDTH: f32 = CARD_WIDTH - 40.0;

/// The logo beside the heading.
const LOGO_SIDE: f32 = 64.0;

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
			Element::from(
				ImageView::new(
					self.pattern_art
						.get(&pattern.id)
						.cloned()
						.unwrap_or_else(placeholder),
					alt,
				)
				.width(PICTURE_WIDTH),
			)
			.align_self(Align::Start),
			Heading::card_title(lintel_i18n::UiText::data(name.clone())).into(),
			Label::new(lintel_i18n::UiText::data(summary))
				.style("ui-sm")
				.tone(LabelTone::Muted)
				.into(),
		];
		if unavailable {
			body.push(
				Label::new(ui(msg::PATTERN_UNAVAILABLE))
					.style("ui-sm")
					.into(),
			);
		}
		// The button is the card's footer, so the buttons of a row line up whatever the text above them.
		let action = Element::from(
			Button::new(lintel_i18n::UiText::data(label))
				.variant(if selected {
					ButtonVariant::Primary
				} else {
					ButtonVariant::Secondary
				})
				.on_press(Msg::PickPattern(index)),
		)
		.disabled(unavailable);
		card_footer(body, action).key(("pattern", index))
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
		let mut body: Vec<Element<Msg>> = vec![
			row([
				Logo::new(LOGO_SIDE).into(),
				column([title(ui(msg::START_HEADING)), para(ui(msg::START_LEDE))]).gap(Space::S1),
			])
			.gap(Space::S4)
			.align(Align::Center),
			section(ui(msg::START_PATTERNS)),
		];
		// As many columns as fit, each row as tall as its tallest card.
		body.push(wrap_grid(CARD_WIDTH, cards).gap(Space::S3));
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
