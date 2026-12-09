// S4, Apps and files: files by destination, shortcuts, programs started at logon and components.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! S4 (`docs/app-screens.md`), four tabs over four of the recipe's arrays of tables. Adding goes through D1 (files and
//! components) and D3 (shortcuts); programs started at logon are two fields on the tab. Every row can be removed, which is
//! `remix remove`, and every edit can be undone.

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Space, column, row, wrap_grid};
use lintel_core::reference::{Label, LabelTone};
use lintel_i18n::UiText;
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::checkbox::Checkbox;
use lintel_widgets::tabs::{TabItem, tabs};
use lintel_widgets::text_field::TextField;
use remix_model::ItemKind;

use crate::app::{Msg, RemixBuilder, STARTUP_COMMAND, STARTUP_NAME};
use crate::i18n::{msg, t, ui};
use crate::session::Session;
use crate::ui::{flexible, note, section, sized, title};
use crate::widgets::table::{Col, table, text};

/// The stock desktop links a remix may take off, as the recipe names them.
const STOCK_LINKS: [(&str, crate::i18n::Key); 3] = [
	("Afterglow Read Me", msg::APPS_STOCK_README),
	("Command Prompt", msg::APPS_STOCK_CMD),
	("Install ReactOS", msg::APPS_STOCK_INSTALL),
];

/// The narrowest a column of stock links is before they wrap.
const STOCK_COLUMN: f32 = 170.0;

fn size_text(bytes: u64) -> String {
	if bytes >= 1024 * 1024 {
		format!("{:.1} MB", bytes as f64 / 1_048_576.0)
	} else {
		format!("{} KB", bytes.div_ceil(1024).max(1))
	}
}

fn remove(kind: ItemKind, name: &str) -> Element<Msg> {
	Button::new(ui(msg::COMMON_REMOVE))
		.on_press(Msg::RemoveItem(kind, name.to_string()))
		.into()
}

impl RemixBuilder {
	fn files_tab(&self, session: &Session) -> Vec<Element<Msg>> {
		let entries = session.entries("files");
		let rows = entries
			.iter()
			.map(|entry| {
				let raw = entry
					.get("destination")
					.map(String::as_str)
					.unwrap_or_default();
				let destination =
					remix_model::destination::stored(raw).unwrap_or_else(|_| raw.to_string());
				let source = entry.get("source").cloned().unwrap_or_default();
				let bytes = std::fs::metadata(session.root().join(&source))
					.map(|meta| meta.len())
					.unwrap_or(0);
				vec![
					text(destination.clone()),
					text(source),
					text(entry.get("component").cloned().unwrap_or_default()),
					text(size_text(bytes)),
					remove(ItemKind::File, &destination),
				]
			})
			.collect();
		let mut parts: Vec<Element<Msg>> = vec![
			row([
				Button::new(ui(msg::APPS_ADD_FILES))
					.variant(ButtonVariant::Primary)
					.on_press(Msg::OpenAddFiles)
					.into(),
				Button::new(ui(msg::APPS_ADD_FOLDER))
					.on_press(Msg::AddFolder)
					.into(),
			])
			.gap(Space::S2),
		];
		if entries.is_empty() {
			parts.push(note(ui(msg::APPS_FILES_NONE)));
		} else {
			parts.push(table(
				ui(msg::APPS_FILES_TABLE),
				&[
					Col::flexible(ui(msg::APPS_COL_DESTINATION)),
					Col::fixed(ui(msg::APPS_COL_FROM), 200.0),
					Col::fixed(ui(msg::APPS_COL_COMPONENT), 130.0),
					Col::fixed(ui(msg::APPS_COL_SIZE), 70.0),
					Col::action(ui(msg::APPS_COL_ACTION), 90.0),
				],
				rows,
			));
		}
		parts
	}

	fn shortcuts_tab(&self, session: &Session) -> Vec<Element<Msg>> {
		let entries = session.entries("shortcuts");
		let rows = entries
			.iter()
			.map(|entry| {
				let name = entry.get("name").cloned().unwrap_or_default();
				let place = match entry.get("place").map(String::as_str) {
					Some("programs") => ui(msg::APPS_ON_PROGRAMS).resolve(),
					_ => ui(msg::APPS_ON_DESKTOP).resolve(),
				};
				vec![
					text(name.clone()),
					text(entry.get("target").cloned().unwrap_or_default()),
					text(place),
					remove(ItemKind::Shortcut, &name),
				]
			})
			.collect();
		let removed = session.list("desktop.remove_links");
		let mut parts: Vec<Element<Msg>> = vec![
			Element::from(
				Button::new(ui(msg::APPS_ADD_SHORTCUT))
					.variant(ButtonVariant::Primary)
					.on_press(Msg::OpenAddShortcut),
			)
			.align_self(Align::Start),
		];
		if entries.is_empty() {
			parts.push(note(ui(msg::APPS_SHORTCUTS_NONE)));
		} else {
			parts.push(table(
				ui(msg::APPS_SHORTCUTS_TABLE),
				&[
					Col::fixed(ui(msg::APPS_COL_NAME), 180.0),
					Col::flexible(ui(msg::APPS_COL_RUNS)),
					Col::fixed(ui(msg::APPS_COL_ON), 100.0),
					Col::action(ui(msg::APPS_COL_ACTION), 90.0),
				],
				rows,
			));
		}
		if session.has_key("desktop.remove_links") {
			let mut checks: Vec<Element<Msg>> = Vec::new();
			for (link, label) in STOCK_LINKS {
				checks.push(
					Element::from(
						Checkbox::new(ui(label), removed.iter().any(|name| name == link))
							.on_change(move |on| Msg::StockLink(link, on)),
					)
					.disabled(self.key_disabled("desktop.remove_links")),
				);
			}
			// Three in a row while there is room, then wrapping.
			parts.push(
				column([
					note(ui(msg::APPS_REMOVE_STOCK)),
					wrap_grid(STOCK_COLUMN, checks).gap(Space::S3),
				])
				.gap(Space::S2),
			);
		}
		parts
	}

	fn startup_tab(&self, session: &Session) -> Vec<Element<Msg>> {
		let entries = session.entries("startup");
		let rows = entries
			.iter()
			.map(|entry| {
				let name = entry.get("name").cloned().unwrap_or_default();
				vec![
					text(name.clone()),
					text(entry.get("command").cloned().unwrap_or_default()),
					remove(ItemKind::Startup, &name),
				]
			})
			.collect();
		let draft = |key: &'static str| self.drafts.get(key).cloned().unwrap_or_default();
		// Each field has its label above it, so what to type is on screen whatever the field holds.
		let labelled = |label: UiText, field: Element<Msg>, width: f32| {
			let stack = column([
				Element::from(Label::new(label).tone(LabelTone::Secondary)),
				field,
			])
			.gap(Space::S1);
			if crate::ui::narrow() {
				flexible(stack, width)
			} else {
				sized(stack, width)
			}
		};
		// Side by side while there is room; in a narrow window each field has a line of its own.
		let line = |fields: Vec<Element<Msg>>| {
			if crate::ui::narrow() {
				column(fields).gap(Space::S3).align(Align::Stretch)
			} else {
				row(fields).gap(Space::S2).align(Align::End)
			}
		};
		let mut parts: Vec<Element<Msg>> = vec![line(vec![
			labelled(
				ui(msg::APPS_PROGRAM_NAME),
				TextField::new(ui(msg::APPS_PROGRAM_NAME), draft(STARTUP_NAME))
					.placeholder(ui(msg::APPS_PROGRAM_NAME_HINT))
					.on_change(|text| Msg::Draft(STARTUP_NAME, text))
					.on_submit(Msg::AddStartup)
					.into(),
				200.0,
			),
			labelled(
				ui(msg::APPS_PROGRAM_COMMAND),
				TextField::new(ui(msg::APPS_PROGRAM_COMMAND), draft(STARTUP_COMMAND))
					.placeholder(ui(msg::APPS_PROGRAM_COMMAND_HINT))
					.on_change(|text| Msg::Draft(STARTUP_COMMAND, text))
					.on_submit(Msg::AddStartup)
					.into(),
				320.0,
			),
			Element::from(
				Button::new(ui(msg::APPS_ADD_PROGRAM))
					.variant(ButtonVariant::Primary)
					.on_press(Msg::AddStartup),
			)
			.align_self(if crate::ui::narrow() {
				Align::Start
			} else {
				Align::End
			}),
		])];
		if entries.is_empty() {
			parts.push(note(ui(msg::APPS_STARTUP_NONE)));
		} else {
			parts.push(table(
				ui(msg::APPS_STARTUP_TABLE),
				&[
					Col::fixed(ui(msg::APPS_PROGRAM_NAME), 200.0),
					Col::flexible(ui(msg::APPS_PROGRAM_COMMAND)),
					Col::action(ui(msg::APPS_COL_ACTION), 90.0),
				],
				rows,
			));
		}
		let reg = session.list("registry.files");
		if !reg.is_empty() {
			parts.push(note(
				t(msg::APPS_OWN_REG_WARNING)
					.arg("files", reg.join(", "))
					.ui(),
			));
		}
		parts
	}

	fn components_tab(&self, session: &Session) -> Vec<Element<Msg>> {
		let files = session.entries("files");
		let wallpapers = session.entries("wallpapers.extra");
		let entries = session.entries("components");
		let rows = entries
			.iter()
			.map(|entry| {
				let id = entry.get("id").cloned().unwrap_or_default();
				let count = files
					.iter()
					.chain(wallpapers.iter())
					.filter(|file| file.get("component") == Some(&id))
					.count();
				let source = match entry.get("source").map(String::as_str) {
					Some("included") => ui(msg::APPS_SOURCE_INCLUDED).resolve(),
					Some(other) => other.to_string(),
					None => "—".to_string(),
				};
				vec![
					text(entry.get("name").cloned().unwrap_or_else(|| id.clone())),
					text(
						entry
							.get("licence")
							.cloned()
							.unwrap_or_else(|| "—".to_string()),
					),
					text(
						entry
							.get("copyright")
							.cloned()
							.unwrap_or_else(|| "—".to_string()),
					),
					text(source),
					text(count.to_string()),
					remove(ItemKind::Component, &id),
				]
			})
			.collect();
		let mut parts: Vec<Element<Msg>> = vec![
			Element::from(Button::new(ui(msg::APPS_ADD_COMPONENT)).on_press(Msg::OpenAddFiles))
				.align_self(Align::Start),
		];
		if entries.is_empty() {
			parts.push(note(ui(msg::APPS_COMPONENTS_NONE)));
		} else {
			parts.push(table(
				ui(msg::APPS_COMPONENTS_TABLE),
				&[
					Col::flexible(ui(msg::APPS_COL_NAME)),
					Col::fixed(ui(msg::APPS_COL_LICENCE), 150.0),
					Col::fixed(ui(msg::APPS_COL_COPYRIGHT), 150.0),
					Col::fixed(ui(msg::APPS_COL_SOURCE), 90.0),
					Col::fixed(ui(msg::APPS_COL_FILES), 50.0),
					Col::action(ui(msg::APPS_COL_ACTION), 90.0),
				],
				rows,
			));
		}
		parts
	}

	pub(crate) fn apps_view(&self) -> Element<Msg> {
		let Some(session) = self.session.as_ref() else {
			return self.no_remix(ui(msg::APPS_HEADING));
		};
		let strip = tabs(
			ui(msg::APPS_TABS),
			[
				TabItem::new(ui(msg::APPS_TAB_FILES)),
				TabItem::new(ui(msg::APPS_TAB_SHORTCUTS)),
				TabItem::new(ui(msg::APPS_TAB_STARTUP)),
				TabItem::new(ui(msg::APPS_TAB_COMPONENTS)),
			],
			self.apps_tab,
			Msg::AppsTab,
		);
		let content = match self.apps_tab {
			0 => self.files_tab(session),
			1 => self.shortcuts_tab(session),
			2 => self.startup_tab(session),
			_ => self.components_tab(session),
		};
		let _: Option<UiText> = None;
		let _ = (section::<Msg>, Dim::Auto);
		self.page(vec![
			title(ui(msg::APPS_HEADING)),
			strip,
			column(content).gap(Space::S3),
		])
	}
}
