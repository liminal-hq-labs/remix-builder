// No internal word in a primary string: the catalogues are checked against the glossary's banned words.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `docs/app-glossary.md` lists the words a person who has never used the tool does not know (kit, recipe, lock, …) and
//! where each may still appear. This test reads that table and fails when a banned word is in a message of the app's
//! catalogue or in the error catalogue's titles and advice, unless the glossary allows it there. A message whose key
//! ends in `.details` or `_details` is a details line (a tooltip or a second line) and is not primary text.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// A banned word and the catalogue ids it is allowed in.
struct Ban {
	word: String,
	allowed: Vec<String>,
}

fn root() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The words in backticks in a cell.
fn ticked(cell: &str) -> Vec<String> {
	cell.split('`')
		.enumerate()
		.filter(|(index, _)| index % 2 == 1)
		.map(|(_, text)| text.to_string())
		.collect()
}

fn bans() -> Vec<Ban> {
	let text = fs::read_to_string(root().join("docs/app-glossary.md")).unwrap();
	let mut out = Vec::new();
	let mut in_banned = false;
	for line in text.lines() {
		if line.starts_with("## ") {
			in_banned = line.contains("Banned words");
			continue;
		}
		if !in_banned || !line.starts_with('|') {
			continue;
		}
		let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
		if cells.len() != 3 {
			continue;
		}
		if let [word] = ticked(cells[0]).as_slice() {
			out.push(Ban {
				word: word.to_lowercase(),
				allowed: ticked(cells[2]),
			});
		}
	}
	out
}

/// The text with its `{placeholders}` taken out: their names are code, not words a person reads.
fn without_placeholders(text: &str) -> String {
	let mut out = String::new();
	let mut depth = 0;
	for c in text.chars() {
		match c {
			'{' => depth += 1,
			'}' if depth > 0 => depth -= 1,
			_ if depth == 0 => out.push(c),
			_ => {}
		}
	}
	out
}

/// Whether `word` is in `text` as a whole word, or its plural or a form of it (`declared`, `components`).
fn contains_word(text: &str, word: &str) -> bool {
	let lower = text.to_lowercase();
	let mut from = 0;
	while let Some(at) = lower[from..].find(word) {
		let start = from + at;
		let end = start + word.len();
		let before = lower[..start].chars().next_back();
		let after = &lower[end..];
		let word_char = |c: char| c.is_alphanumeric() || c == '_';
		let suffix: String = after.chars().take_while(|c| c.is_alphabetic()).collect();
		let forms = ["", "s", "d", "ed", "ing", "ation"];
		if !before.is_some_and(word_char) && forms.contains(&suffix.as_str()) {
			return true;
		}
		from = end;
	}
	false
}

/// Every message of the app's catalogue: its key and its text.
fn messages() -> BTreeMap<String, String> {
	let mut out = BTreeMap::new();
	let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("messages/en-CA");
	for entry in fs::read_dir(dir).unwrap() {
		let path = entry.unwrap().path();
		let doc: toml_edit::DocumentMut = fs::read_to_string(&path).unwrap().parse().unwrap();
		for (key, item) in doc.iter() {
			if let Some(text) = item.as_str() {
				out.insert(key.to_string(), text.to_string());
			}
		}
	}
	out
}

/// Every title and piece of advice in the error catalogue, under `error:CODE`.
fn errors() -> BTreeMap<String, String> {
	let mut out = BTreeMap::new();
	for entry in remix_events::catalogue::all() {
		out.insert(
			format!("error:{}", entry.code),
			format!("{} {}", entry.title, entry.what_to_do),
		);
	}
	out
}

#[test]
fn no_message_uses_a_word_the_glossary_bans() {
	let bans = bans();
	assert!(
		bans.len() >= 10,
		"the glossary's banned-words table was not read ({} rows)",
		bans.len()
	);
	let mut found = Vec::new();
	for (id, text) in messages().into_iter().chain(errors()) {
		let text = without_placeholders(&text);
		if id.ends_with(".details") || id.ends_with("_details") {
			continue;
		}
		for ban in &bans {
			if contains_word(&text, &ban.word) && !ban.allowed.contains(&id) {
				found.push(format!("{id}: \"{}\" in {text:?}", ban.word));
			}
		}
	}
	assert!(
		found.is_empty(),
		"banned words in primary text (say it in the glossary's plain words, or list the id in docs/app-glossary.md):\n{}",
		found.join("\n")
	);
}

#[test]
fn every_allowance_in_the_glossary_names_a_real_message() {
	let known: Vec<String> = messages().into_keys().chain(errors().into_keys()).collect();
	for ban in bans() {
		for id in &ban.allowed {
			assert!(
				known.contains(id),
				"the glossary allows \"{}\" in {id}, which is not a message or an error code",
				ban.word
			);
		}
	}
}

#[test]
fn the_words_are_found_as_whole_words() {
	assert!(contains_word("Choose a recipe", "recipe"));
	assert!(contains_word("Components", "component"));
	assert!(contains_word("Declared by you", "declare"));
	assert_eq!(without_placeholders("Your {key} is {n}"), "Your  is ");
	assert!(!contains_word("Keyboard shortcuts", "key"));
	assert!(!contains_word("lockdown", "lock"));
	assert!(contains_word("The lock is missing", "lock"));
}
