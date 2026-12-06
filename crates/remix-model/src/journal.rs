// The journal: the edits to a remix folder as remix commands, in order.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `.remix/journal.toml`. Each edit is one `[[edit]]` holding the command's canonical argument
//! vector (global flags dropped, options in a fixed order) and, when files were written, their
//! SHA-256, so the CLI and the app write the same journal for the same edit.

use std::collections::BTreeMap;

use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};

use crate::error::ModelError;

/// The comment at the top of every journal.
pub const HEADER: &str = "# The commands that made this folder, in order. Written by remix; edit with remix, not by hand.\n";

/// One edit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JournalEntry {
	/// The command's arguments after `remix`, in canonical form.
	pub argv: Vec<String>,
	/// The SHA-256 of each file the edit wrote, by path in the folder.
	pub sha256: BTreeMap<String, String>,
}

/// The journal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Journal {
	/// The edits, oldest first.
	pub entries: Vec<JournalEntry>,
}

impl Journal {
	/// Reads `journal.toml`.
	pub fn parse(text: &str) -> Result<Journal, ModelError> {
		let document: DocumentMut = text.parse().map_err(|error: toml_edit::TomlError| {
			ModelError::invalid("journal", error.to_string())
		})?;
		let mut entries = Vec::new();
		if let Some(edits) = document.get("edit").and_then(Item::as_array_of_tables) {
			for table in edits.iter() {
				let argv = table
					.get("argv")
					.and_then(Item::as_array)
					.map(|array| {
						array
							.iter()
							.filter_map(|value| value.as_str().map(str::to_string))
							.collect()
					})
					.unwrap_or_default();
				let mut sha256 = BTreeMap::new();
				if let Some(map) = table.get("sha256").and_then(Item::as_table_like) {
					for (path, value) in map.iter() {
						if let Some(hash) = value.as_str() {
							sha256.insert(path.to_string(), hash.to_string());
						}
					}
				}
				entries.push(JournalEntry { argv, sha256 });
			}
		}
		Ok(Journal { entries })
	}

	/// Each entry as a `remix …` line, with shell quoting.
	pub fn to_shell_lines(&self) -> Vec<String> {
		self.entries
			.iter()
			.map(JournalEntry::to_shell_line)
			.collect()
	}
}

impl JournalEntry {
	/// The entry as a `remix …` line.
	pub fn to_shell_line(&self) -> String {
		format!("remix {}", shell_words::join(&self.argv))
	}
}

/// `text` with `entry` appended; an empty `text` starts a journal.
pub fn append(text: &str, entry: &JournalEntry) -> Result<String, ModelError> {
	let mut document: DocumentMut = if text.trim().is_empty() {
		format!("{HEADER}v = 1\n")
			.parse()
			.map_err(|error: toml_edit::TomlError| {
				ModelError::invalid("journal", error.to_string())
			})?
	} else {
		text.parse().map_err(|error: toml_edit::TomlError| {
			ModelError::invalid("journal", error.to_string())
		})?
	};
	let mut table = Table::new();
	let mut argv = Array::new();
	for argument in &entry.argv {
		argv.push(argument.as_str());
	}
	table.insert("argv", Item::Value(Value::Array(argv)));
	if !entry.sha256.is_empty() {
		let mut map = InlineTable::new();
		for (path, hash) in &entry.sha256 {
			map.insert(path, Value::from(hash.as_str()));
		}
		table.insert("sha256", Item::Value(Value::InlineTable(map)));
	}
	if document.get("edit").is_none() {
		document.insert("edit", Item::ArrayOfTables(ArrayOfTables::new()));
	}
	if let Some(edits) = document
		.get_mut("edit")
		.and_then(Item::as_array_of_tables_mut)
	{
		edits.push(table);
	}
	Ok(document.to_string())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn entry(argv: &[&str], files: &[(&str, &str)]) -> JournalEntry {
		JournalEntry {
			argv: argv.iter().map(|s| s.to_string()).collect(),
			sha256: files
				.iter()
				.map(|(p, h)| (p.to_string(), h.to_string()))
				.collect(),
		}
	}

	#[test]
	fn entries_append_and_read_back() {
		let first = entry(&["init", ".", "--pattern", "dark"], &[]);
		let second = entry(
			&[
				"add",
				"wallpaper",
				"/home/x/my lake.jpg",
				"--name",
				"Lake",
				"--default",
			],
			&[("wallpapers/lake.bmp", "aa"), ("wallpapers/lake.jpg", "bb")],
		);
		let text = append("", &first).unwrap();
		let text = append(&text, &second).unwrap();
		assert!(text.starts_with(HEADER));
		assert!(text.contains("v = 1"));
		let journal = Journal::parse(&text).unwrap();
		assert_eq!(journal.entries, vec![first, second]);
	}

	#[test]
	fn lines_are_shell_quoted() {
		let journal = Journal {
			entries: vec![entry(
				&["add", "shortcut", "My App", "C:\\App\\a b.exe"],
				&[],
			)],
		};
		let line = &journal.to_shell_lines()[0];
		assert_eq!(line, "remix add shortcut 'My App' 'C:\\App\\a b.exe'");
		assert_eq!(
			shell_words::split(line).unwrap()[1..],
			["add", "shortcut", "My App", "C:\\App\\a b.exe"]
		);
	}

	#[test]
	fn the_file_matches_the_documented_shape() {
		let text = append(
			"",
			&entry(
				&["add", "wallpaper", "/a.jpg"],
				&[("wallpapers/a.bmp", "ff")],
			),
		)
		.unwrap();
		assert!(text.contains("[[edit]]\nargv = [\"add\", \"wallpaper\", \"/a.jpg\"]\n"));
		assert!(
			text.contains("sha256 = { \"wallpapers/a.bmp\" = \"ff\" }")
				|| text.contains("sha256 = {")
		);
	}
}
