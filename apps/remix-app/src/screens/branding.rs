// S6, Boot and branding: the remix's identity, the disc label, the boot menu names and the test-boot answers.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! S6 (`docs/app-screens.md`). Every field is a recipe key from the schema; a field commits on Enter or when the person
//! leaves the screen, and the model's refusal (a name too long, a label with a bad letter) is shown beside it in the
//! error catalogue's words. Regional formats have no recipe key (`docs/recipe-keys.md`, "Gone"), so the wireframe's
//! choice is a note.

use lintel_core::element::Element;
use lintel_core::layout::Space;
use lintel_core::reference::{Label, LabelTone};
use lintel_widgets::radio::{RadioGroup, RadioOption};

use crate::app::{Msg, RemixBuilder, boot_inner};
use crate::i18n::{msg, t, ui};
use crate::ui::{field_row, note, section, title};

impl RemixBuilder {
	pub(crate) fn branding_view(&self) -> Element<Msg> {
		let Some(session) = self.session.as_ref() else {
			return self.no_remix(ui(msg::BRANDING_HEADING));
		};
		let distribution = session.string("remix.distribution");
		let choices = ["private", "public", "commercial"];
		let selected = choices.iter().position(|choice| *choice == distribution);
		let sharing = RadioGroup::new(
			ui(msg::BRANDING_SHARING),
			[
				RadioOption::new(ui(msg::BRANDING_PRIVATE)),
				RadioOption::new(ui(msg::BRANDING_PUBLIC)),
				RadioOption::new(ui(msg::BRANDING_COMMERCIAL)),
			],
		)
		.horizontal(!crate::ui::narrow())
		.selected(selected)
		.on_select(move |index| Msg::Set("remix.distribution", choices[index.min(2)].to_string()));
		let boot_key = session.first_key(&["boot.media_title"]);
		let inner = self
			.drafts
			.get("boot.media_title")
			.cloned()
			.unwrap_or_else(|| boot_inner(&session.string("boot.media_title")));
		let mut body: Vec<Element<Msg>> = vec![
			title(ui(msg::BRANDING_HEADING)),
			self.text_field("remix.title", msg::BRANDING_TITLE, None),
			self.text_field("remix.author", msg::BRANDING_AUTHOR, None),
			self.text_field(
				"remix.contact",
				msg::BRANDING_CONTACT,
				Some(ui(msg::BRANDING_CONTACT_HINT)),
			),
			self.text_field("remix.version", msg::BRANDING_VERSION, None),
			field_row(
				ui(msg::BRANDING_SHARING),
				Element::from(sharing).disabled(self.key_disabled("remix.distribution")),
			),
			note(ui(msg::BRANDING_SHARING_NOTE)),
			self.text_field(
				"iso.volume",
				msg::BRANDING_LABEL,
				Some(ui(msg::BRANDING_LABEL_HINT)),
			),
		];
		if boot_key.is_some() {
			body.push(self.text_field(
				"boot.media_title",
				msg::BRANDING_BOOT_NAME,
				Some(ui(msg::BRANDING_BOOT_RULES)),
			));
			if !inner.is_empty() {
				body.push(note(
					t(msg::BRANDING_BOOT_SHOWN)
						.arg("entry", format!("ReactOS ({inner})"))
						.ui(),
				));
			}
		} else {
			body.push(field_row(
				ui(msg::BRANDING_BOOT),
				note(ui(msg::COMMON_NOT_IN_SCHEMA)),
			));
		}
		body.push(field_row(
			ui(msg::BRANDING_REGIONAL),
			note(ui(msg::BRANDING_REGIONAL_NOTE)),
		));
		body.push(section(ui(msg::BRANDING_TEST_ONLY)));
		body.push(note(ui(msg::BRANDING_TEST_ONLY_NOTE)));
		body.push(self.text_field(
			"install.computer_name",
			msg::BRANDING_COMPUTER_NAME,
			Some(ui(msg::BRANDING_COMPUTER_NAME_HINT)),
		));
		body.push(self.text_field("install.owner_name", msg::BRANDING_OWNER, None));
		body.push(self.text_field(
			"install.time_zone",
			msg::BRANDING_TIME_ZONE,
			Some(ui(msg::BRANDING_TIME_ZONE_HINT)),
		));
		body.push(section(ui(msg::BRANDING_FIXED)));
		body.push(
			Element::from(
				Label::new(ui(msg::BRANDING_UNOFFICIAL_QUOTE)).tone(LabelTone::Secondary),
			)
			.max_width(lintel_core::layout::Dim::Px(crate::ui::TEXT_WIDTH)),
		);
		self.page(body).gap(Space::S3)
	}
}
