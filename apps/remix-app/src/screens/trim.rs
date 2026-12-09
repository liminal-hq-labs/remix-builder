// S5, System trim: the profile, the groups to leave off or keep, and what the choice is worth.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! S5 (`docs/app-screens.md`, `docs/trim.md`). The profiles and groups come from the schema's top-level `trim` object, not a
//! list in the app; a group's title and summary are the engine's words (English, shown as data). Every control is one
//! `remix-model` transaction with the command line's argv (`remix set trim.profile compact`, `remix set trim.remove a,b`).
//! A group the kit cannot leave off, and an add-on on a disc for the `iso` target, is shown off with the reason.

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Space, column, wrap_grid};
use lintel_i18n::UiText;
use lintel_widgets::checkbox::Checkbox;
use lintel_widgets::radio::{RadioGroup, RadioOption};
use remix_model::schema::{TrimData, TrimGroup};

use crate::app::{Msg, RemixBuilder, TrimList};
use crate::i18n::{msg, t, ui};
use crate::report::size_text;
use crate::session::Session;
use crate::ui::{note, note_in, para, section, title};

/// The width of one of the two checklists, and of the notes under their rows.
const LIST_WIDTH: f32 = 430.0;

/// The words for a profile id: the catalogue's, else the schema's own title.
fn profile_name(id: &str, fallback: &str) -> UiText {
	match id {
		"full" => ui(msg::TRIM_FULL),
		"compact" => ui(msg::TRIM_COMPACT),
		_ => UiText::data(fallback),
	}
}

impl RemixBuilder {
	/// One checklist row: the group's name, what it is and is worth, and why it is off when it is.
	fn trim_row(
		&self,
		session: &Session,
		list: TrimList,
		group: &TrimGroup,
		ticked: bool,
	) -> Element<Msg> {
		let choice = session.trim_choice();
		let features = session.features();
		let lacking = TrimData::missing_need(group, features);
		let stays = TrimData::addon_stays(group, &choice.target, features);
		let mut reason: Option<UiText> = None;
		let mut off = self.key_disabled(list.key());
		let mut shown = ticked;
		match (list, lacking, stays) {
			(TrimList::Remove, Some(feature), _) => {
				reason = Some(t(msg::TRIM_KIT_LACKS).arg("feature", feature).ui());
				off = true;
			}
			(TrimList::Keep, Some(feature), _) => {
				reason = Some(t(msg::TRIM_KIT_SKIPS).arg("feature", feature).ui());
				off = true;
				shown = true;
			}
			(TrimList::Remove, None, true) => {
				reason = Some(ui(msg::TRIM_ADDON_STAYS));
				// Already in the recipe, it can still be cleared.
				off = off || !ticked;
			}
			(TrimList::Keep, None, true) => {
				reason = Some(ui(msg::TRIM_ADDON_STAYS));
				off = true;
				shown = true;
			}
			_ => {}
		}
		let id = group.id.clone();
		let check = Checkbox::new(UiText::data(&group.title), shown)
			.on_change(move |on| Msg::TrimGroup(list, id.clone(), on));
		let mut parts: Vec<Element<Msg>> =
			vec![Element::from(check).disabled(off).min_width(Dim::Px(0.0))];
		parts.push(note_in(
			t(msg::TRIM_GROUP_NOTE)
				.arg("summary", &group.summary)
				.arg("size", size_text(group.installed_bytes))
				.ui(),
			LIST_WIDTH - 20.0,
		));
		if let Some(reason) = reason {
			parts.push(note_in(reason, LIST_WIDTH - 20.0));
		}
		column(parts).gap(Space::S1)
	}

	/// The one line that says what the choice is worth on this target.
	fn trim_summary(&self, session: &Session) -> Vec<Element<Msg>> {
		let choice = session.trim_choice();
		let data = session.trim_data();
		let selection = data.select(&choice, session.features());
		let mut lines: Vec<Element<Msg>> = Vec::new();
		if selection.removed.is_empty() {
			lines.push(note(ui(msg::TRIM_SUMMARY_NONE)));
		} else if choice.target == "v86" {
			lines.push(para(
				t(msg::TRIM_SUMMARY_V86)
					.arg("parts", size_text(selection.parts_bytes))
					.ui(),
			));
		} else {
			lines.push(para(
				t(msg::TRIM_SUMMARY_ISO)
					.arg("installed", size_text(selection.installed_bytes))
					.ui(),
			));
		}
		if !selection.kept_addons.is_empty() {
			let names: Vec<String> = selection
				.kept_addons
				.iter()
				.filter_map(|id| data.group(id))
				.map(|group| group.title.clone())
				.collect();
			lines.push(note(
				t(msg::TRIM_SUMMARY_STAYS)
					.arg("groups", names.join(", "))
					.ui(),
			));
		}
		lines
	}

	pub(crate) fn trim_view(&self) -> Element<Msg> {
		let Some(session) = self.session.as_ref() else {
			return self.no_remix(ui(msg::TRIM_HEADING));
		};
		let data = session.trim_data();
		let profile = session.string("trim.profile");
		let ids: Vec<&str> = data.profiles.iter().map(|p| p.id.as_str()).collect();
		let options = data
			.profiles
			.iter()
			.map(|p| RadioOption::new(profile_name(&p.id, &p.title)));
		let picks: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
		let radios = RadioGroup::new(ui(msg::TRIM_PROFILE), options)
			.selected(ids.iter().position(|id| *id == profile))
			.on_select(move |index| Msg::TrimProfile(picks[index].clone()));
		let mut parts: Vec<Element<Msg>> = vec![
			title(ui(msg::TRIM_HEADING)),
			para(ui(msg::TRIM_INTRO)),
			section(ui(msg::TRIM_PROFILE)),
			Element::from(radios)
				.disabled(self.key_disabled("trim.profile"))
				.min_width(Dim::Px(0.0)),
		];
		if let Some(reason) = self.avail_note("trim.profile") {
			parts.push(note(reason));
		}
		parts.extend(self.trim_summary(session));

		let taken: Vec<&str> = data
			.profile_groups(&profile)
			.iter()
			.map(|group| group.id.as_str())
			.collect();
		let removed = session.list("trim.remove");
		let kept = session.list("trim.keep");
		let mut left: Vec<Element<Msg>> = vec![
			section(ui(msg::TRIM_ALSO_REMOVE)),
			note_in(ui(msg::TRIM_ALSO_REMOVE_NOTE), LIST_WIDTH),
		];
		for group in data
			.groups
			.iter()
			.filter(|g| !taken.contains(&g.id.as_str()))
		{
			let ticked = removed.contains(&group.id);
			left.push(self.trim_row(session, TrimList::Remove, group, ticked));
		}
		let mut right: Vec<Element<Msg>> = vec![section(ui(msg::TRIM_KEEP))];
		if taken.is_empty() {
			right.push(note_in(ui(msg::TRIM_KEEP_NONE), LIST_WIDTH));
		} else {
			right.push(note_in(ui(msg::TRIM_KEEP_NOTE), LIST_WIDTH));
			for group in data.profile_groups(&profile) {
				let ticked = kept.contains(&group.id);
				right.push(self.trim_row(session, TrimList::Keep, group, ticked));
			}
		}
		let list = |body: Vec<Element<Msg>>| column(body).gap(Space::S3).align_self(Align::Start);
		// Side by side while the page is wide enough for both, one under the other when it is not.
		parts.push(wrap_grid(LIST_WIDTH, [list(left), list(right)]).gap(Space::S6));
		if session.features().is_none() && data.groups.iter().any(|group| !group.needs.is_empty()) {
			parts.push(note(ui(msg::TRIM_CHECKED_AT_BUILD)));
		}
		let files = session.list("trim.files");
		if !files.is_empty() {
			parts.push(para(t(msg::TRIM_FILES_SET).arg("count", files.len()).ui()));
			parts.push(note(ui(msg::TRIM_FILES_NOTE)));
		}
		self.page(parts).gap(Space::S3)
	}
}
