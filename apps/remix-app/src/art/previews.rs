// The pattern cards' pictures: the real desktop mock for each pattern, drawn once and kept.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A pattern's picture is `remix-preview`'s `render_desktop` at 1x for the scheme and fit the pattern sets, exactly
//! what `remix preview` draws for a remix made from it, kept at twice the card's size (a box average, so the mock's text
//! stays a smudge of the right colour, not speckle; Lintel averages the rest when it draws). The disc's own wallpapers are in a cabinet the kit lists by name but
//! does not hold, so a pattern that names one (Kiosk's `Graphite`) shows the scheme's plain desktop colour; the
//! picture says so only in its alt text, which is the pattern's name.
//!
//! The pictures are kept by scheme and fit, because most patterns share the Afterglow default: seven cards need three
//! renders. Drawing is the slow part (about 20 ms a picture in a release build), so the app asks for it off the UI
//! thread, and a card shows [`placeholder`] until its picture arrives or when the mock cannot be drawn.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use remix_model::Pattern;
use remix_preview::{DesktopSpec, render_desktop};

use crate::preview::fit_of;
use crate::widgets::image::Picture;

/// The size a card shows its picture at, in logical pixels: the card's width less its padding, in the mock's 4:3.
pub const CARD_SHOWN: (u32, u32) = (165, 124);

/// The size a card's picture is kept at: twice [`CARD_SHOWN`], so a 2x display is sharp and a 1x one is averaged down by
/// Lintel, while three kept pictures stay under a megabyte (the full 1024 by 768 mock is 3 MB each).
pub const CARD_PICTURE: (u32, u32) = (CARD_SHOWN.0 * 2, CARD_SHOWN.1 * 2);

/// The neutral picture a card shows while its own is drawn, and when it cannot be. Made once: the renderer keeps what it
/// prepares from a picture by the address of its pixels, so a new picture every view would be prepared again every frame.
pub fn placeholder() -> Picture {
	static NEUTRAL: OnceLock<Picture> = OnceLock::new();
	NEUTRAL
		.get_or_init(|| Picture::solid(CARD_SHOWN.0, CARD_SHOWN.1, [58, 58, 66]))
		.clone()
}

/// The scheme a pattern sets, or the base's default.
pub fn scheme_of(pattern: &Pattern) -> String {
	text_of(pattern, "appearance", "scheme").unwrap_or_else(|| "dusk".to_string())
}

fn text_of(pattern: &Pattern, table: &str, key: &str) -> Option<String> {
	pattern
		.recipe
		.get(table)
		.and_then(|table| table.get(key))
		.and_then(|item| item.as_str())
		.map(str::to_string)
}

/// What the mock shows for `pattern`: its scheme and its fit, on the plain desktop with the stand-in icons.
pub fn spec_for(pattern: &Pattern) -> DesktopSpec {
	DesktopSpec {
		scheme: scheme_of(pattern),
		fit: fit_of(&text_of(pattern, "wallpapers", "fit").unwrap_or_default()),
		hide_stock_icons: hides_icons(pattern),
		..DesktopSpec::default()
	}
}

/// Whether the pattern takes the standard desktop icons off, so its card shows the desktop without them.
fn hides_icons(pattern: &Pattern) -> bool {
	pattern
		.recipe
		.get("desktop")
		.and_then(|table| table.get("hide_icons"))
		.and_then(|item| item.as_bool())
		.unwrap_or(false)
}

fn kept() -> &'static Mutex<HashMap<String, Picture>> {
	static KEPT: OnceLock<Mutex<HashMap<String, Picture>>> = OnceLock::new();
	KEPT.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The card picture for `pattern`, drawn on the first ask and kept. `None` when the mock cannot be drawn (a scheme it
/// has no colours for).
pub fn pattern_picture(pattern: &Pattern) -> Option<Picture> {
	let spec = spec_for(pattern);
	let key = format!("{}/{:?}/{}", spec.scheme, spec.fit, spec.hide_stock_icons);
	if let Some(picture) = kept().lock().ok()?.get(&key) {
		return Some(picture.clone());
	}
	let image = render_desktop(&spec, 1).ok()?;
	let full = Picture::new(image.width(), image.height(), image.as_raw())?;
	let small = full.shrunk(CARD_PICTURE.0, CARD_PICTURE.1);
	kept().lock().ok()?.insert(key, small.clone());
	Some(small)
}

/// The pictures for `patterns`, by pattern id; a pattern whose mock cannot be drawn is left out.
pub fn pattern_pictures(patterns: &[Pattern]) -> Vec<(String, Picture)> {
	patterns
		.iter()
		.filter_map(|pattern| Some((pattern.id.clone(), pattern_picture(pattern)?)))
		.collect()
}

/// Forgets the kept pictures, for a test that times the first draw.
pub fn forget() {
	if let Ok(mut kept) = kept().lock() {
		kept.clear();
	}
}
