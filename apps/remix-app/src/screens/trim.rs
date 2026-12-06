// S5, System trim: shown, and switched off with the reason until a trimmed disc exists.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! S5 (`docs/app-screens.md`). The published disc cannot be trimmed (RL-85.2), so the profile choices and Add list are
//! drawn but off, with the reason first. There is no recipe key for a trim yet, so nothing here edits the folder.

use lintel_core::element::Element;
use lintel_core::layout::Space;
use lintel_widgets::button::Button;
use lintel_widgets::radio::{RadioGroup, RadioOption};

use crate::app::{Msg, RemixBuilder};
use crate::i18n::{msg, ui};
use crate::ui::{note, para, section, title};

impl RemixBuilder {
	pub(crate) fn trim_view(&self) -> Element<Msg> {
		if self.session.is_none() {
			return self.no_remix(ui(msg::TRIM_HEADING));
		}
		let profile = RadioGroup::new(
			ui(msg::TRIM_PROFILE),
			[
				RadioOption::new(ui(msg::TRIM_FULL)),
				RadioOption::new(ui(msg::TRIM_COMPACT)).disabled(true),
			],
		)
		.selected(Some(0))
		.on_select(|_| Msg::Noop);
		self.page(vec![
			title(ui(msg::TRIM_HEADING)),
			para(ui(msg::TRIM_UNAVAILABLE)),
			section(ui(msg::TRIM_PROFILE)),
			profile.into(),
			note(ui(msg::TRIM_NOT_YET)),
			section(ui(msg::TRIM_EXTRA)),
			Element::from(Button::new(ui(msg::TRIM_ADD_LIST)).on_press(Msg::Noop)).disabled(true),
			note(ui(msg::TRIM_NONE)),
			note(ui(msg::TRIM_SUMMARY_UNKNOWN)),
		])
		.gap(Space::S3)
	}
}
