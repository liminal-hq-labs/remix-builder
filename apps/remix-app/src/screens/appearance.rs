// S2, Appearance: colour scheme, desktop icons and the labelled desktop preview.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! S2 (`docs/app-screens.md`). The schemes are the schema's choices (the fork has ten), not a list in the app. Keys are
//! looked up by their schema names (`desktop.*`, `mouse.linear`) through [`Session::first_key`]. The
//! preview is `remix-preview`'s mock, drawn off the UI thread and always labelled "Preview, not a screenshot".

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Padding, Space, column, row, wrap_grid};
use lintel_core::reference::{Label, LabelTone};
use lintel_i18n::UiText;
use lintel_widgets::heading::Heading;
use lintel_widgets::radio::{RadioGroup, RadioOption};

use crate::app::{Msg, RemixBuilder};
use crate::i18n::{Key, msg, t, ui};
use crate::ui::{field_row, note, section, title};
use crate::widgets::image::ImageView;

/// The width the preview is drawn at.
const PREVIEW_WIDTH: f32 = 420.0;

/// The narrowest a column of the page is before the preview goes under the settings.
const SIDE_MIN_WIDTH: f32 = 430.0;

/// The words for a scheme id.
pub fn scheme_name(id: &str) -> UiText {
	let key: Option<Key> = match id {
		"dusk" => Some(msg::SCHEME_DUSK),
		"dusk-light" => Some(msg::SCHEME_DUSK_LIGHT),
		"ember" => Some(msg::SCHEME_EMBER),
		"ember-light" => Some(msg::SCHEME_EMBER_LIGHT),
		"aurora" => Some(msg::SCHEME_AURORA),
		"aurora-light" => Some(msg::SCHEME_AURORA_LIGHT),
		"graphite" => Some(msg::SCHEME_GRAPHITE),
		"graphite-light" => Some(msg::SCHEME_GRAPHITE_LIGHT),
		"indigo" => Some(msg::SCHEME_INDIGO),
		"indigo-light" => Some(msg::SCHEME_INDIGO_LIGHT),
		_ => None,
	};
	key.map_or_else(|| UiText::data(id), ui)
}

impl RemixBuilder {
	fn scheme_groups(&self) -> Element<Msg> {
		let Some(session) = self.session.as_ref() else {
			return column(Vec::<Element<Msg>>::new());
		};
		let current = session.string("appearance.scheme");
		let choices = session.choices("appearance.scheme");
		let (light, dark): (Vec<String>, Vec<String>) =
			choices.into_iter().partition(|id| id.ends_with("-light"));
		let group = |label: Key, ids: Vec<String>| -> Element<Msg> {
			let selected = ids.iter().position(|id| *id == current);
			let options = ids.iter().map(|id| RadioOption::new(scheme_name(id)));
			let picks = ids.clone();
			let radios = RadioGroup::new(ui(label), options)
				.selected(selected)
				.on_select(move |index| Msg::Set("appearance.scheme", picks[index].clone()));
			Element::from(radios).disabled(self.key_disabled("appearance.scheme"))
		};
		let mut parts = vec![
			row([
				group(msg::APPEARANCE_SCHEME, dark),
				group(msg::APPEARANCE_SCHEME_LIGHT, light),
			])
			.gap(Space::S6),
		];
		if let Some(reason) = self.avail_note("appearance.scheme") {
			parts.push(note(reason));
		}
		parts.push(note(ui(msg::APPEARANCE_DUSK_NOTE)));
		column(parts).gap(Space::S2)
	}

	pub(crate) fn preview_panel(&self) -> Element<Msg> {
		let session = self.session.as_ref();
		let scheme = session
			.map(|session| session.string("appearance.scheme"))
			.unwrap_or_default();
		let default = session
			.map(|session| session.string("wallpapers.default"))
			.unwrap_or_default();
		let body: Element<Msg> = match (&self.preview.picture, &self.preview.error) {
			(Some(picture), _) => {
				let alt = if default.is_empty() {
					t(msg::PREVIEW_ALT_PLAIN)
						.arg("scheme", scheme_name(&scheme).resolve())
						.ui()
				} else {
					t(msg::PREVIEW_ALT)
						.arg("scheme", scheme_name(&scheme).resolve())
						.arg("wallpaper", &default)
						.ui()
				};
				ImageView::new(picture.clone(), alt)
					.width(PREVIEW_WIDTH)
					.into()
			}
			(None, Some(reason)) => note(t(msg::PREVIEW_FAILED).arg("reason", reason).ui()),
			(None, None) => note(ui(msg::PREVIEW_DRAWING)),
		};
		column([
			Element::from(
				Label::new(ui(msg::PREVIEW_LABEL))
					.style("ui-sm")
					.tone(LabelTone::Muted),
			),
			body,
		])
		.gap(Space::S2)
		.align(Align::Start)
	}

	/// Whose desktop hides the standard icons: shown only while the box above is ticked, since the recipe refuses it otherwise.
	fn hide_for(&self, session: &crate::session::Session, key: &'static str) -> Element<Msg> {
		let choices = ["current_user", "all_users"];
		let current = session.string(key);
		let selected = choices.iter().position(|choice| *choice == current);
		let radios = RadioGroup::new(
			ui(msg::APPEARANCE_HIDE_FOR),
			[
				RadioOption::new(ui(msg::APPEARANCE_HIDE_FOR_USER)),
				RadioOption::new(ui(msg::APPEARANCE_HIDE_FOR_ALL)),
			],
		)
		.selected(selected)
		.on_select(move |index| Msg::Set(key, choices[index.min(1)].to_string()));
		column([
			Element::from(radios).disabled(self.key_disabled(key)),
			note(ui(msg::APPEARANCE_HIDE_FOR_DETAILS)),
		])
		.gap(Space::S1)
		.padding(Padding {
			start: Space::S6,
			end: Space::None,
			top: Space::None,
			bottom: Space::None,
		})
		.max_width(Dim::Px(420.0))
	}

	pub(crate) fn appearance_view(&self) -> Element<Msg> {
		let Some(session) = self.session.as_ref() else {
			return self.no_remix(ui(msg::APPEARANCE_HEADING));
		};
		let mut left: Vec<Element<Msg>> = vec![
			Heading::section(ui(msg::APPEARANCE_SCHEME)).into(),
			self.scheme_groups(),
			section(ui(msg::APPEARANCE_STYLE)),
			note(ui(msg::APPEARANCE_STYLE_FIXED)),
			field_row(
				ui(msg::APPEARANCE_DISPLAY),
				note(
					t(msg::APPEARANCE_DISPLAY_VALUE)
						.arg("width", 1024)
						.arg("height", 768)
						.ui(),
				),
			),
			note(ui(msg::APPEARANCE_DISPLAY_NOTE)),
		];
		if let Some(key) = session.first_key(&["desktop.icon_size"]) {
			let current = session.string(key);
			let mut sizes: Vec<String> = ["16", "24", "32", "40", "48"]
				.iter()
				.map(|size| size.to_string())
				.collect();
			if !sizes.contains(&current) {
				sizes.push(current.clone());
			}
			let selected = sizes.iter().position(|size| *size == current);
			let options = sizes
				.iter()
				.map(|size| {
					(
						t(msg::APPEARANCE_ICONS_VALUE).arg("size", size).ui(),
						size.clone(),
					)
				})
				.collect();
			left.push(field_row(
				ui(msg::APPEARANCE_ICONS),
				self.choice(
					"icon_size",
					key,
					msg::APPEARANCE_ICONS,
					options,
					selected,
					140.0,
				),
			));
		}
		if let Some(key) = session.first_key(&["desktop.hide_icons"]) {
			left.push(self.flag(key, msg::APPEARANCE_HIDE_ICONS));
			if session.flag(key)
				&& let Some(whose) = session.first_key(&["desktop.hide_icons_for"])
			{
				left.push(self.hide_for(session, whose));
			}
		}
		if session.has_key("mouse.linear") {
			left.push(self.flag("mouse.linear", msg::APPEARANCE_LINEAR_MOUSE));
		}
		left.push(field_row(
			ui(msg::APPEARANCE_POINTER),
			note(ui(msg::APPEARANCE_POINTER_DEFAULTS)),
		));
		self.page(vec![
			title(ui(msg::APPEARANCE_HEADING)),
			// Two columns while the page is wide enough for both, one under the other when it is not.
			wrap_grid(
				SIDE_MIN_WIDTH,
				[
					column(left).gap(Space::S3).align_self(Align::Start),
					self.preview_panel().align_self(Align::Start),
				],
			)
			.gap(Space::S6),
		])
	}
}
