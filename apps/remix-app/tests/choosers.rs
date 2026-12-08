// The file choosers offer only what each thing they pick accepts.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Each chooser's request is checked without opening one: the kind, the filters and their extensions. The wallpaper
//! chooser's list is the converter's own (`remix_preview::WALLPAPER_EXTENSIONS`, tested there against real encodes), so
//! it cannot offer a picture the app then refuses.

use lintel_shell::dialog_window::FileKind;
use remix_app::choosers;

fn extensions(request: &lintel_shell::dialog_window::FileDialogRequest) -> Vec<Vec<&str>> {
	request
		.filters
		.iter()
		.map(|filter| filter.extensions.iter().map(String::as_str).collect())
		.collect()
}

#[test]
fn the_wallpaper_chooser_offers_pictures_only() {
	let request = choosers::wallpaper("Choose".into());
	assert_eq!(request.kind, FileKind::OpenFile);
	assert_eq!(request.filters.len(), 1, "no All files escape");
	assert_eq!(extensions(&request), [["png", "jpg", "jpeg", "bmp"]]);
	assert_eq!(
		extensions(&request)[0],
		remix_preview::WALLPAPER_EXTENSIONS.to_vec()
	);
}

#[test]
fn the_icon_chooser_offers_icons_only() {
	let request = choosers::icon("Icon".into());
	assert_eq!(extensions(&request), [["ico"]]);
}

#[test]
fn the_disc_chooser_offers_iso_then_any_file() {
	let request = choosers::disc("Disc".into());
	assert_eq!(extensions(&request), [vec!["iso"], vec!["*"]]);
}

#[test]
fn the_licence_chooser_offers_text_then_any_file() {
	let request = choosers::licence_text("Licence".into());
	assert_eq!(extensions(&request), [vec!["txt", "md", "rst"], vec!["*"]]);
}

#[test]
fn added_files_and_folders_are_unfiltered() {
	assert!(choosers::any_file("File".into()).filters.is_empty());
	let folder = choosers::folder("Folder".into());
	assert_eq!(folder.kind, FileKind::Folder);
	assert!(folder.filters.is_empty());
}

#[test]
fn every_filter_has_a_name() {
	for request in [
		choosers::wallpaper(String::new()),
		choosers::icon(String::new()),
		choosers::disc(String::new()),
		choosers::licence_text(String::new()),
	] {
		for filter in &request.filters {
			assert!(!filter.name.is_empty());
		}
	}
}
