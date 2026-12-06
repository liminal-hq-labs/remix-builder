// S3, Wallpapers and icons: the disc's wallpapers, the user's own, the default and its fit, and shortcut icons.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! S3 (`docs/app-screens.md`). A wallpaper added here is `remix add wallpaper`: the picture is kept as given and its
//! 24-bit BMP written beside it (RMX-72). The disc's own wallpapers are listed by the kit and cannot be shown without
//! one, so the screen says so; the recipe's `wallpapers.default` names any of them. The "replace ReactOS's wallpapers"
//! and "live environment" switches of the wireframe are keys the recipe no longer has (`docs/recipe-keys.md`, "Gone").

use lintel_core::element::Element;
use lintel_core::layout::{Align, Space, row};
use lintel_widgets::button::Button;
use remix_model::ItemKind;

use crate::app::{Msg, RemixBuilder};
use crate::i18n::{Key, msg, t, ui};
use crate::preview::bmp_picture;
use crate::ui::{field_row, note, section, title};
use crate::widgets::image::ImageView;
use crate::widgets::table::{Col, table, text};

fn size_text(bytes: u64) -> String {
	if bytes >= 1024 * 1024 {
		format!("{:.1} MB", bytes as f64 / 1_048_576.0)
	} else {
		format!("{} KB", bytes.div_ceil(1024).max(1))
	}
}

impl RemixBuilder {
	pub(crate) fn wallpapers_view(&self) -> Element<Msg> {
		let Some(session) = self.session.as_ref() else {
			return self.no_remix(ui(msg::WALLPAPERS_HEADING));
		};
		let extras = session.entries("wallpapers.extra");
		let rows: Vec<Vec<Element<Msg>>> = extras
			.iter()
			.map(|entry| {
				let name = entry.get("name").cloned().unwrap_or_default();
				let source = entry.get("source").cloned().unwrap_or_default();
				let original = entry
					.get("original")
					.cloned()
					.unwrap_or_else(|| source.clone());
				let path = session.root().join(&source);
				let bytes = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
				let thumb: Element<Msg> = match std::fs::read(&path)
					.ok()
					.and_then(|bytes| bmp_picture(&bytes))
				{
					Some(picture) => ImageView::new(
						picture,
						t(msg::WALLPAPERS_THUMB_ALT).arg("name", &name).ui(),
					)
					.width(72.0)
					.into(),
					None => text(String::new()),
				};
				let target = format!("{name}.bmp");
				let words = match entry.get("component") {
					Some(component) => t(msg::WALLPAPERS_ITEM)
						.arg("source", original.rsplit('/').next().unwrap_or(&original))
						.arg("target", &target)
						.arg("size", size_text(bytes))
						.arg("component", component)
						.resolve(),
					None => t(msg::WALLPAPERS_ITEM_PLAIN)
						.arg("source", original.rsplit('/').next().unwrap_or(&original))
						.arg("target", &target)
						.arg("size", size_text(bytes))
						.resolve(),
				};
				vec![
					thumb,
					text(format!("{name} — {words}")),
					Button::new(ui(msg::WALLPAPERS_REMOVE))
						.on_press(Msg::RemoveItem(ItemKind::Wallpaper, name.clone()))
						.into(),
				]
			})
			.collect();
		let default = session.string("wallpapers.default");
		let mut names: Vec<(lintel_i18n::UiText, String)> =
			vec![(ui(msg::WALLPAPERS_DEFAULT_THEME), String::new())];
		names.extend(
			extras
				.iter()
				.filter_map(|entry| entry.get("name"))
				.map(|name| (lintel_i18n::UiText::data(name.clone()), name.clone())),
		);
		if !default.is_empty() && !names.iter().any(|(_, value)| *value == default) {
			names.push((lintel_i18n::UiText::data(default.clone()), default.clone()));
		}
		let selected = names.iter().position(|(_, value)| *value == default);
		let fit_key = session.first_key(&["wallpapers.fit", "settings.wallpaper_style"]);
		let fit_options =
			|session: &crate::session::Session, key: &str| -> Vec<(lintel_i18n::UiText, String)> {
				session
					.choices(key)
					.into_iter()
					.map(|choice| {
						let word: Key = match choice.as_str() {
							"fit" => msg::FIT_FIT,
							"stretch" => msg::FIT_STRETCH,
							"centre" => msg::FIT_CENTRE,
							"tile" => msg::FIT_TILE,
							_ => msg::FIT_FILL,
						};
						(ui(word), choice)
					})
					.collect()
			};
		let mut body: Vec<Element<Msg>> = vec![
			title(ui(msg::WALLPAPERS_HEADING)),
			section(ui(msg::WALLPAPERS_AFTERGLOW)),
			note(ui(msg::WALLPAPERS_AFTERGLOW_NOTE)),
			row([
				section(ui(msg::WALLPAPERS_YOURS)),
				Button::new(ui(msg::WALLPAPERS_ADD))
					.on_press(Msg::AddWallpaper)
					.into(),
			])
			.gap(Space::S4)
			.align(Align::Center),
		];
		if rows.is_empty() {
			body.push(note(ui(msg::WALLPAPERS_NONE)));
		} else {
			body.push(table(
				ui(msg::WALLPAPERS_YOURS),
				&[
					Col::fixed(ui(msg::WALLPAPERS_THUMB_ALT).clone(), 90.0),
					Col::flexible(ui(msg::WALLPAPERS_NAME)),
					Col::fixed(ui(msg::APPS_COL_ACTION), 100.0),
				],
				rows,
			));
		}
		body.push(field_row(
			ui(msg::WALLPAPERS_DEFAULT),
			self.choice(
				"default_wallpaper",
				"wallpapers.default",
				msg::WALLPAPERS_DEFAULT,
				names,
				selected,
				280.0,
			),
		));
		if let Some(key) = fit_key {
			let current = session.string(key);
			let options = fit_options(session, key);
			let selected = options.iter().position(|(_, value)| *value == current);
			body.push(field_row(
				ui(msg::WALLPAPERS_FIT),
				self.choice("fit", key, msg::WALLPAPERS_FIT, options, selected, 200.0),
			));
		}
		body.push(self.preview_panel());
		body.push(section(ui(msg::WALLPAPERS_ICONS)));
		let icons: Vec<String> = session
			.entries("shortcuts")
			.into_iter()
			.filter_map(|entry| {
				let name = entry.get("name")?.clone();
				let icon = entry
					.get("icon")
					.map(|icon| icon.rsplit('/').next().unwrap_or(icon).to_string());
				Some(format!(
					"{name} — {}",
					icon.unwrap_or_else(|| crate::i18n::s(msg::WALLPAPERS_ICON_STOCK))
				))
			})
			.collect();
		if icons.is_empty() {
			body.push(note(ui(msg::WALLPAPERS_ICONS_NONE)));
		}
		for line in icons {
			body.push(text(line));
		}
		self.page(body)
	}
}
