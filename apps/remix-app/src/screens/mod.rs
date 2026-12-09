// The screens, one row each, and the controls they share.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The screens. S1 to S6 are built here; S7 to S9 are placeholders that WP-RMX-11 replaces (`licences.rs`,
//! `build.rs`, `result.rs`). A control that edits the recipe is built from the schema: a key the schema lacks, or whose
//! `needs` the kit's features lack, is shown disabled with the reason, and a key whose `needs` cannot be checked (no kit
//! is cached) is marked "checked when you build" (RMX-66).

mod appearance;
mod apps;
mod branding;
mod build;
mod licences;
mod result;
mod start;
mod trim;
mod wallpapers;

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Padding, Space, column};
use lintel_i18n::UiText;
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::checkbox::Checkbox;
use lintel_widgets::dropdown::{Dropdown, DropdownOption};
use lintel_widgets::text_field::TextField;

use crate::app::{Msg, RemixBuilder, Screen};
use crate::i18n::{Key, msg, t, ui};
use crate::session::Avail;
use crate::ui::{FIELD_WIDTH, field_row, note, para, section, sized, title};

impl RemixBuilder {
	/// The current screen's content.
	pub(crate) fn screen_view(&self) -> Element<Msg> {
		match self.screen {
			Screen::Start => self.start_view(),
			Screen::Appearance => self.appearance_view(),
			Screen::Wallpapers => self.wallpapers_view(),
			Screen::Apps => self.apps_view(),
			Screen::Trim => self.trim_view(),
			Screen::Branding => self.branding_view(),
			Screen::Licences => self.licences_view(),
			Screen::Build => self.build_view(),
			Screen::Result => self.result_view(),
		}
	}

	/// A screen's content: padded and stacked.
	pub(crate) fn page(&self, body: Vec<Element<Msg>>) -> Element<Msg> {
		column(body)
			.gap(Space::S4)
			.padding(Padding::all(Space::S5))
			.align(Align::Stretch)
			.min_width(Dim::Px(0.0))
			.max_width(Dim::Px(crate::ui::CONTENT_WIDTH))
	}

	/// What a screen shows when no remix is open.
	pub(crate) fn no_remix(&self, heading: UiText) -> Element<Msg> {
		self.page(vec![
			title(heading),
			section(ui(msg::COMMON_NO_REMIX_TITLE)),
			para(ui(msg::COMMON_NO_REMIX_BODY)),
			Element::from(
				Button::new(ui(msg::COMMON_GO_START))
					.variant(ButtonVariant::Primary)
					.on_press(Msg::Go(Screen::Start)),
			)
			.align_self(Align::Start),
		])
	}

	/// Why a key cannot be set or cannot be checked yet, in words.
	pub(crate) fn avail_note(&self, key: &str) -> Option<UiText> {
		let session = self.session.as_ref()?;
		match session.avail(key) {
			Avail::Ready => None,
			Avail::Missing => Some(ui(msg::COMMON_NOT_IN_SCHEMA)),
			Avail::Needs(feature) => {
				Some(t(msg::COMMON_NEEDS_FEATURE).arg("feature", feature).ui())
			}
			Avail::Unchecked => Some(ui(msg::COMMON_NEEDS_KIT)),
		}
	}

	/// Whether a key's control is switched off: absent from the schema, or the kit lacks what it needs.
	pub(crate) fn key_disabled(&self, key: &str) -> bool {
		self.session
			.as_ref()
			.is_none_or(|session| matches!(session.avail(key), Avail::Missing | Avail::Needs(_)))
	}

	/// A labelled single-line text field editing `key`: Enter commits it, and so does leaving the field (Tab or a click
	/// elsewhere) or the screen.
	pub(crate) fn text_field(
		&self,
		key: &'static str,
		label: Key,
		hint: Option<UiText>,
	) -> Element<Msg> {
		let Some(session) = self.session.as_ref() else {
			return note(ui(label));
		};
		let value = self
			.drafts
			.get(key)
			.cloned()
			.unwrap_or_else(|| self.committed_text(session, key));
		let field = TextField::new(ui(label), value)
			.on_change(move |text| Msg::Draft(key, text))
			.on_submit(Msg::Commit(key))
			.on_blur(Msg::Commit(key));
		let row = field_row(
			ui(label),
			sized(
				Element::from(field).disabled(self.key_disabled(key)),
				FIELD_WIDTH,
			),
		);
		match hint.or_else(|| self.avail_note(key)) {
			Some(hint) => column([row, note(hint)]).gap(Space::S1),
			None => row,
		}
	}

	/// A check box that sets a `bool` key.
	pub(crate) fn flag(&self, key: &'static str, label: Key) -> Element<Msg> {
		let on = self
			.session
			.as_ref()
			.is_some_and(|session| session.flag(key));
		let mut parts: Vec<Element<Msg>> = vec![
			Element::from(
				Checkbox::new(ui(label), on).on_change(move |on| Msg::Set(key, on.to_string())),
			)
			.disabled(self.key_disabled(key))
			.min_width(Dim::Px(0.0)),
		];
		if let Some(reason) = self.avail_note(key) {
			parts.push(note(reason));
		}
		column(parts).gap(Space::S1)
	}

	/// A drop-down of `options` (text, value) that sets `key`; `selected` is the index showing.
	pub(crate) fn choice(
		&self,
		id: &'static str,
		key: &'static str,
		label: Key,
		options: Vec<(UiText, String)>,
		selected: Option<usize>,
		width: f32,
	) -> Element<Msg> {
		let values: Vec<String> = options.iter().map(|(_, value)| value.clone()).collect();
		let dropdown = Dropdown::new(
			ui(label),
			options
				.into_iter()
				.map(|(text, _)| DropdownOption::new(text)),
		)
		.selected(selected)
		.open(self.open_dropdown == Some(id))
		.on_open_change(move |open| Msg::DropdownOpen(id, open))
		.on_select(move |index| Msg::Set(key, values.get(index).cloned().unwrap_or_default()));
		let control = sized(
			Element::from(dropdown).disabled(self.key_disabled(key)),
			width,
		);
		match self.avail_note(key) {
			Some(reason) => column([control, note(reason)]).gap(Space::S1),
			None => control,
		}
	}
}
