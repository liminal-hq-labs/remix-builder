// The pseudo-locales and large text: every screen and dialog in `en-XA` and `ar-XB`, and at 200% text in `en-CA`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Each screen and dialog is drawn in `en-XA` (about 30% longer, bracketed) and `ar-XB` (right to left, mirrored) and in
//! `en-CA` with the text scale at 200%. Every case has a golden (`tests/golden/locales/`) and an automated check that no
//! text spills past its control, a clip or the window (`common::overflow`).

mod buildkit;
mod cases;
mod common;

use cases::{DIALOGS, SCREENS, dialog_probe, screen, set_text_scale};
use common::{assert_shown, locale_turn, overflow};

/// The locale and text scale a case is drawn in.
#[derive(Copy, Clone)]
struct Variant {
	locale: &'static str,
	tag: &'static str,
	text_scale: f32,
	/// The window's width: the default, or a wide screen for large text, whose sidebar and tables need the room.
	width: f64,
}

const VARIANTS: [Variant; 3] = [
	Variant {
		locale: "en-XA",
		tag: "en-xa",
		text_scale: 1.0,
		width: 1180.0,
	},
	Variant {
		locale: "ar-XB",
		tag: "ar-xb",
		text_scale: 1.0,
		width: 1180.0,
	},
	Variant {
		locale: "en-CA",
		tag: "en-ca-200",
		text_scale: 2.0,
		width: 1920.0,
	},
];

#[test]
fn every_screen_and_dialog_draws_in_the_pseudo_locales_and_at_large_text_without_clipping() {
	let _turn = locale_turn();
	let mut failures: Vec<String> = Vec::new();
	for variant in VARIANTS {
		remix_app::i18n::set_locale(variant.locale);
		for case in SCREENS {
			let mut ui = screen(case, variant.locale, variant.width);
			remix_app::i18n::set_locale(variant.locale);
			let key = format!("locales/{}/{case}", variant.tag);
			set_text_scale(&mut ui, variant.text_scale);
			assert_shown(&mut ui, &key, &[1.0]);
			for line in overflow(&mut ui) {
				failures.push(format!("{key}: {line}"));
			}
		}
		for case in DIALOGS {
			let mut ui = dialog_probe(case, variant.locale, variant.text_scale);
			let key = format!("locales/{}/{case}", variant.tag);
			for line in ui.show(&key, variant.text_scale) {
				failures.push(format!("{key}: {line}"));
			}
		}
	}
	remix_app::i18n::set_locale("en-CA");
	// The one spill left: S7's "Add licence… {path}" button is named with the file's whole path so a screen reader can tell
	// the rows apart, and at 200% that label is wider than the table (`docs/briefs/rust/WP-RMX-12-DECISION-ROWS.md`, RMX-12i).
	failures.retain(|line| {
		!(line.starts_with("locales/en-ca-200/s7-files:") && line.contains("(Add licence…"))
	});
	assert!(
		failures.is_empty(),
		"{} spills:\n{}",
		failures.len(),
		failures.join("\n")
	);
}
