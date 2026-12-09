// S9, Result: what the last build wrote, read from out/receipt.json and out/SHA256SUMS.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! S9 (`docs/app-screens.md`). Everything shown is read back from `out/`: the disc, its size and SHA-256, the licence
//! package, the changes against the base (the payload manifest the receipt names) and the test-boot pictures. The
//! result is marked stale when the folder was edited after the build.

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Space, column, row};
use lintel_core::reference::{Label, LabelTone};
use lintel_i18n::UiText;
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::list::{List, ListItem};

use super::licences::status_row;
use crate::app::{Msg, RemixBuilder, Screen};
use crate::i18n::{msg, t, ui};
use crate::report::{Changes, Receipt, size_text};
use crate::ui::{note, para, section, title};
use crate::widgets::image::ImageView;

impl RemixBuilder {
	pub(crate) fn result_view(&self) -> Element<Msg> {
		let Some(session) = self.session.as_ref() else {
			return self.no_remix(ui(msg::RESULT_HEADING_NONE));
		};
		let Some(receipt) = self.receipt.as_ref() else {
			return self.page(vec![
				title(ui(msg::RESULT_HEADING_NONE)),
				para(ui(msg::RESULT_NONE)),
				Element::from(
					Button::new(ui(msg::COMMON_GO_BUILD))
						.variant(ButtonVariant::Primary)
						.on_press(Msg::Go(Screen::Build)),
				)
				.align_self(Align::Start),
			]);
		};
		let name = if receipt.title.is_empty() {
			session.title()
		} else {
			receipt.title.clone()
		};
		let failed = receipt.outcome == "failed";
		let boot = if receipt.boot_passed() {
			("✓", ui(msg::RESULT_BOOT_PASSED))
		} else if failed {
			("×", ui(msg::RESULT_BOOT_FAILED))
		} else {
			("–", ui(msg::RESULT_BOOT_SKIPPED))
		};
		let head = row([
			title(t(msg::RESULT_HEADING).arg("remix", &name).ui()).grow(1.0),
			Label::new(UiText::data(format!("{} {}", boot.0, boot.1.resolve()))).into(),
		])
		.align(Align::Center);
		let mut parts: Vec<Element<Msg>> = vec![head];
		if self.stale_result() {
			parts.push(status_row(
				"!",
				ui(msg::BUILD_STALE_WORD),
				ui(msg::RESULT_STALE),
			));
		}
		if !self.shots.is_empty() {
			let mut pictures: Vec<Element<Msg>> = self
				.shots
				.iter()
				.enumerate()
				.map(|(index, picture)| {
					ImageView::new(
						picture.clone(),
						t(msg::RESULT_PICTURE_ALT).arg("n", index + 1).ui(),
					)
					.width(250.0)
					.into()
				})
				.collect();
			pictures.push(
				Button::new(ui(msg::RESULT_OPEN_PICTURES))
					.on_press(Msg::OpenPictures)
					.into(),
			);
			parts.push(row(pictures).gap(Space::S3).align(Align::Center));
		}
		parts.push(self.disc_row(receipt));
		parts.push(value_row(
			msg::RESULT_LICENCES,
			t(msg::RESULT_LICENCES_VALUE)
				.arg("path", "out/licences/")
				.arg("count", receipt.components)
				.arg("warnings", receipt.warnings)
				.arg("sources", receipt.sources_packaged)
				.ui(),
			Some(
				Button::new(ui(msg::RESULT_OPEN))
					.on_press(Msg::OpenPackage)
					.into(),
			),
		));
		let changes = &receipt.changes;
		parts.push(value_row(
			msg::RESULT_CHANGES,
			t(msg::RESULT_CHANGES_VALUE)
				.arg("added", changes.added.len())
				.arg("changed", changes.changed.len())
				.arg("removed", changes.removed.len())
				.ui(),
			Some(
				Button::new(if self.show_changes {
					ui(msg::RESULT_HIDE_CHANGES)
				} else {
					ui(msg::RESULT_SHOW_CHANGES)
				})
				.on_press(Msg::ShowChanges(!self.show_changes))
				.into(),
			),
		));
		if self.show_changes {
			parts.push(changes_tree(changes));
		}
		parts.push(value_row(
			msg::RESULT_RECEIPT,
			UiText::data("out/receipt.json"),
			None,
		));
		parts.push(
			row([
				Button::new(ui(msg::RESULT_OPEN_FOLDER))
					.on_press(Msg::OpenOut)
					.into(),
				Button::new(ui(msg::RESULT_SHOW_COMMANDS))
					.on_press(Msg::ShowCommands)
					.into(),
				Button::new(ui(msg::RESULT_BUILD_AGAIN))
					.variant(ButtonVariant::Primary)
					.on_press(Msg::BuildAgain)
					.into(),
			])
			.gap(Space::S2),
		);
		parts.push(para(ui(msg::RESULT_SHARE_NOTE)));
		parts.push(note(ui(msg::RESULT_QEMU_ONLY)));
		self.page(parts)
	}

	fn disc_row(&self, receipt: &Receipt) -> Element<Msg> {
		let Some(disc) = receipt.disc() else {
			return value_row(msg::RESULT_DISC, ui(msg::RESULT_NO_DISC), None);
		};
		let sha = disc.sha256.clone().unwrap_or_default();
		let short = if sha.len() > 10 {
			format!("{}…{}", &sha[..4], &sha[sha.len() - 4..])
		} else {
			sha.clone()
		};
		value_row(
			msg::RESULT_DISC,
			t(msg::RESULT_DISC_VALUE)
				.arg("path", format!("out/{}", disc.path))
				.arg("size", size_text(disc.size))
				.arg("sha", short)
				.ui(),
			Some(
				Button::new(ui(msg::RESULT_COPY_SHA))
					.on_press(Msg::CopyText(sha))
					.into(),
			),
		)
	}

	/// Whether the folder changed after the build the result shows.
	pub(crate) fn stale_result(&self) -> bool {
		self.result_stale
	}
}

fn value_row(label: crate::i18n::Key, value: UiText, action: Option<Element<Msg>>) -> Element<Msg> {
	let mut cells: Vec<Element<Msg>> = vec![
		Element::from(Label::new(ui(label)).tone(LabelTone::Secondary))
			.width(Dim::Px(100.0))
			.shrink(0.0),
		crate::ui::flexible(Label::new(value), 560.0).min_width(Dim::Px(0.0)),
	];
	if let Some(action) = action {
		cells.push(action);
	}
	row(cells).gap(Space::S3).align(Align::Center)
}

/// The changes as a tree: one branch for each of added, changed and removed, then the paths (at most 300 each).
fn changes_tree(changes: &Changes) -> Element<Msg> {
	let mut items: Vec<ListItem> = Vec::new();
	let mut id = 1_u64;
	for (key, paths) in [
		(msg::RESULT_ADDED, &changes.added),
		(msg::RESULT_CHANGED, &changes.changed),
		(msg::RESULT_REMOVED, &changes.removed),
	] {
		items.push(ListItem::new(id, t(key).arg("count", paths.len()).ui()).expandable(true));
		id += 1;
		for path in paths.iter().take(300) {
			items.push(ListItem::new(id, UiText::data(path.clone())).level(1));
			id += 1;
		}
	}
	let _ = section::<Msg>;
	column([Element::from(
		List::tree(ui(msg::RESULT_CHANGES_TREE), items).visible_rows(12),
	)])
}
