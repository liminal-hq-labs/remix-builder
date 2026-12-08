// The system's file choosers, each limited to what the thing it picks accepts.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! One place that says what each file chooser offers, so a chooser never lists a file the app would refuse.
//!
//! - **Wallpaper.** The pictures `remix add wallpaper` converts: PNG, JPEG and BMP (`remix_preview::WALLPAPER_EXTENSIONS`,
//!   the converter's own list). Nothing else is offered, because the converter reads nothing else.
//! - **Shortcut icon.** `.ico`, the format `remix preview` reads the icon's frames from.
//! - **Base disc.** `.iso` first. The engine reads the disc by what is in it, not by its name, so "All files" is the
//!   second filter for a disc whose name has no `.iso`.
//! - **Licence text.** Text files first; `remix add component --licence-file` copies any file, so "All files" follows.
//! - **Added files, folders.** Any file, and a folder: no filter.
//!
//! The filters' names come from the catalogue; the extensions are matched in either case by the shell.

use std::path::PathBuf;

use lintel_shell::dialog_window::{FileDialogRequest, FileFilter, FileKind};

use crate::i18n::{msg, s};

/// The extensions a licence text usually has. `COPYING` and `LICENSE` have none, which "All files" covers.
pub const LICENCE_EXTENSIONS: [&str; 3] = ["txt", "md", "rst"];

fn filter(name: String, extensions: &[&str]) -> FileFilter {
	FileFilter {
		name,
		extensions: extensions.iter().map(|e| (*e).to_string()).collect(),
	}
}

fn all_files() -> FileFilter {
	filter(s(msg::CHOOSER_ALL), &["*"])
}

fn open(title: String, filters: Vec<FileFilter>, directory: Option<PathBuf>) -> FileDialogRequest {
	FileDialogRequest {
		kind: FileKind::OpenFile,
		title,
		directory,
		filters,
		..FileDialogRequest::default()
	}
}

/// A folder chooser.
pub fn folder(title: String) -> FileDialogRequest {
	FileDialogRequest {
		kind: FileKind::Folder,
		title,
		..FileDialogRequest::default()
	}
}

/// A wallpaper: a picture the converter reads.
pub fn wallpaper(title: String) -> FileDialogRequest {
	open(
		title,
		vec![filter(
			s(msg::CHOOSER_PICTURES),
			&remix_preview::WALLPAPER_EXTENSIONS,
		)],
		None,
	)
}

/// A shortcut's icon.
pub fn icon(title: String) -> FileDialogRequest {
	open(title, vec![filter(s(msg::CHOOSER_ICONS), &["ico"])], None)
}

/// The base disc.
pub fn disc(title: String) -> FileDialogRequest {
	open(
		title,
		vec![filter(s(msg::CHOOSER_DISCS), &["iso"]), all_files()],
		None,
	)
}

/// A component's licence text.
pub fn licence_text(title: String) -> FileDialogRequest {
	open(
		title,
		vec![
			filter(s(msg::CHOOSER_TEXT), &LICENCE_EXTENSIONS),
			all_files(),
		],
		None,
	)
}

/// A file to add to the remix: anything.
pub fn any_file(title: String) -> FileDialogRequest {
	open(title, Vec::new(), None)
}
