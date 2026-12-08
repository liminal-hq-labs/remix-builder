// The drop-downs on Appearance and Wallpapers float over the page instead of pushing it down.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Opening Appearance's "Desktop icons" and Wallpapers' "Fit" drop-downs puts the list over the screen:
//! nothing else on it moves, and the list is drawn over the controls below the field. Goldens are in
//! `tests/golden/appearance/` and `tests/golden/wallpapers/`.

mod common;

use std::path::PathBuf;

use common::{Fixture, app, assert_shown, bmp, fixture_named, make_remix, shown_tall};
use lintel_core::geometry::Rect;
use lintel_core::id::WidgetId;
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use remix_app::app::{Msg, RemixBuilder, Screen};
use remix_app::session::Session;

/// A remix with a wallpaper of the person's own, so Wallpapers has its Fit drop-down.
fn showcase(fixture: &Fixture) -> PathBuf {
	let folder = make_remix(fixture, "quill-style", "Sunset");
	let mut session = Session::open(&folder).unwrap();
	let picture = fixture.dir.path().join("Lake.bmp");
	std::fs::write(&picture, bmp(64, 48, [30, 110, 170])).unwrap();
	session
		.add_wallpaper(&picture, &bmp(64, 48, [30, 110, 170]), "Lake", None, true)
		.unwrap();
	folder
}

/// The box of every widget on the screen, by id.
fn boxes(ui: &mut Harness<RemixBuilder>) -> Vec<(WidgetId, Rect)> {
	let ids = ui.runtime().ids();
	ids.into_iter()
		.filter_map(|id| ui.runtime().rect_of(id).map(|rect| (id, rect)))
		.collect()
}

fn opens_over_the_page(name: &str, screen: Screen, id: &'static str) {
	let fixture = fixture_named(&format!("dropdown_overlay_{name}"));
	let folder = showcase(&fixture);
	let mut ui = shown_tall(
		app(Some(&folder), screen),
		ThemeId::Afterglow,
		"en-CA",
		900.0,
	);
	let before = boxes(&mut ui);
	ui.dispatch(Msg::DropdownOpen(id, true));
	let list_id = *ui.runtime().overlays().first().expect("the list is open");
	let list = ui.runtime().rect_of(list_id).expect("the list has a box");
	let after = boxes(&mut ui);
	// Everything that was on the screen is where it was.
	for (id, rect) in &before {
		let now = after.iter().find(|(other, _)| other == id).map(|(_, r)| *r);
		assert_eq!(now, Some(*rect), "a widget moved when the list opened");
	}
	// The field is the control just above the list; the list is drawn over what lies below it.
	let field = before
		.iter()
		.map(|(_, rect)| *rect)
		.filter(|rect| rect.y1 <= list.y0 + 0.5 && rect.x0 <= list.x0 + 0.5 && rect.x1 >= list.x0)
		.max_by(|a, b| a.y1.total_cmp(&b.y1))
		.expect("the field");
	let covered = before
		.iter()
		.filter(|(_, rect)| rect.y0 >= field.y1 && rect.intersect(list).area() > 0.0)
		.count();
	assert!(
		covered > 0,
		"the list is drawn over something below the field"
	);
	assert_shown(&mut ui, &format!("{name}/dropdown-open"), &[1.0]);
}

#[test]
fn the_desktop_icons_list_floats_over_appearance() {
	opens_over_the_page("appearance", Screen::Appearance, "icon_size");
}

#[test]
fn the_fit_list_floats_over_wallpapers() {
	opens_over_the_page("wallpapers", Screen::Wallpapers, "fit");
}
