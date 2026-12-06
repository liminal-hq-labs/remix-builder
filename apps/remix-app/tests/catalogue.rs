// The message catalogue: every key used exists, none is unused, and the pseudo-locales generate.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Catalogue checks (`docs/briefs/rust/WP-RMX-10.md`, "Tests"). The constants in [`remix_app::i18n::msg`] are generated
//! from `messages/en-CA/*.toml`, so a key used in code that is not in the catalogue does not compile; these tests cover the
//! other direction (a string nobody uses), the placeholders, and `en-XA` and `ar-XB`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use std::sync::Mutex;

use remix_app::i18n::{self, msg};

/// The active locale is process-wide, so the tests that change it take turns.
static LOCALE: Mutex<()> = Mutex::new(());

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
	for entry in fs::read_dir(dir).unwrap() {
		let path = entry.unwrap().path();
		if path.is_dir() {
			sources(&path, out);
		} else if path.extension().is_some_and(|ext| ext == "rs") {
			out.push(path);
		}
	}
}

fn used_constants() -> BTreeSet<String> {
	let mut files = Vec::new();
	sources(
		&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
		&mut files,
	);
	let mut used = BTreeSet::new();
	for file in files {
		let text = fs::read_to_string(file).unwrap();
		let mut rest = text.as_str();
		while let Some(at) = rest.find("msg::") {
			let tail = &rest[at + 5..];
			let name: String = tail
				.chars()
				.take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_')
				.collect();
			if !name.is_empty() {
				used.insert(name);
			}
			rest = tail;
		}
	}
	used
}

#[test]
fn every_string_in_the_catalogue_is_used() {
	let used = used_constants();
	let unused: Vec<&str> = i18n::ALL
		.iter()
		.filter(|(name, _)| !used.contains(*name))
		.map(|(_, key)| *key)
		.collect();
	assert!(unused.is_empty(), "unused strings: {unused:?}");
}

#[test]
fn every_constant_used_in_code_is_in_the_catalogue() {
	let known: BTreeSet<&str> = i18n::ALL.iter().map(|(name, _)| *name).collect();
	let missing: Vec<String> = used_constants()
		.into_iter()
		.filter(|name| !known.contains(name.as_str()) && name != "KEY")
		.collect();
	assert!(
		missing.is_empty(),
		"keys used but not in the catalogue: {missing:?}"
	);
}

#[test]
fn the_pseudo_locales_generate_every_string() {
	let _turn = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
	assert_eq!(i18n::available_locales(), ["en-CA", "en-XA", "ar-XB"]);
	for tag in ["en-XA", "ar-XB"] {
		assert!(i18n::set_locale(tag));
		for (_, key) in i18n::ALL {
			let text = i18n::t(i18n::Key::new(key)).resolve();
			assert_ne!(text, *key, "{key} has no text in {tag}");
			if tag == "en-XA" {
				assert!(
					text.starts_with('[') && text.ends_with(']'),
					"{key}: {text}"
				);
			}
		}
	}
	i18n::set_locale("en-CA");
}

#[test]
fn tokens_are_filled_and_the_placeholder_files_are_empty() {
	let _turn = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
	i18n::set_locale("en-CA");
	let text = i18n::t(msg::APP_WINDOW_TITLE)
		.arg("remix", "Sunset")
		.resolve();
	assert_eq!(text, "Sunset — Remix Builder");
	for file in ["s7-licences", "s8-build", "s9-result", "d4-d6"] {
		let path =
			Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("messages/en-CA/{file}.toml"));
		let body = fs::read_to_string(path).unwrap();
		assert!(
			body.lines()
				.all(|line| line.trim().is_empty() || line.starts_with('#')),
			"{file} is WP-RMX-11's"
		);
	}
}
