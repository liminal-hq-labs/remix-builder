// The error catalogue: a title, a "what to do" and an exit code for every code remix can show.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `errors/catalogue.toml`, embedded at build time. The app maps a code to these words; an unknown
//! code shows the engine's own message.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

const SOURCE: &str = include_str!("../../../errors/catalogue.toml");

/// One code's words and exit code.
#[derive(Debug)]
pub struct Entry {
	/// The stable code.
	pub code: &'static str,
	/// A short title.
	pub title: String,
	/// What to do, with `{placeholders}`.
	pub what_to_do: String,
	/// The exit code `remix` ends with.
	pub exit: u8,
}

#[derive(Deserialize)]
struct File {
	error: Vec<Raw>,
}

#[derive(Deserialize)]
struct Raw {
	code: String,
	title: String,
	what_to_do: String,
	exit: u8,
}

fn entries() -> &'static Vec<Entry> {
	static ENTRIES: OnceLock<Vec<Entry>> = OnceLock::new();
	ENTRIES.get_or_init(|| {
		let file: File = toml::from_str(SOURCE).expect("errors/catalogue.toml is valid");
		file.error
			.into_iter()
			.map(|raw| Entry {
				code: Box::leak(raw.code.into_boxed_str()),
				title: raw.title,
				what_to_do: raw.what_to_do,
				exit: raw.exit,
			})
			.collect()
	})
}

/// Every entry, in the file's order.
pub fn all() -> &'static [Entry] {
	entries()
}

/// The entry for `code`.
pub fn lookup(code: &str) -> Option<&'static Entry> {
	entries().iter().find(|entry| entry.code == code)
}

/// Fills `{name}` placeholders from `args`; a name with no argument is left as it is.
pub fn render(template: &str, args: &BTreeMap<String, String>) -> String {
	let mut out = String::with_capacity(template.len());
	let mut rest = template;
	while let Some(start) = rest.find('{') {
		out.push_str(&rest[..start]);
		let after = &rest[start + 1..];
		match after.find('}') {
			Some(end) if !after[..end].contains('{') => {
				let name = &after[..end];
				match args.get(name) {
					Some(value) => out.push_str(value),
					None => {
						out.push('{');
						out.push_str(name);
						out.push('}');
					}
				}
				rest = &after[end + 1..];
			}
			_ => {
				out.push('{');
				rest = after;
			}
		}
	}
	out.push_str(rest);
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	const CODES: &[&str] = &[
		"usage",
		"not-built",
		"folder.unsafe",
		"folder.not-remix",
		"folder.not-empty",
		"pattern.unknown",
		"pattern.needs",
		"key.unknown",
		"key.invalid",
		"key.unsupported",
		"item.exists",
		"item.missing",
		"schema.drift",
		"lock.drift",
		"file.missing",
		"engine.missing",
		"engine.protocol",
		"engine.failed",
		"tool.missing",
		"tool.version",
		"kvm.absent",
		"disk.space",
		"memory.cap",
		"base.missing",
		"base.mismatch",
		"guard.mismatch",
		"base.kind",
		"kit.mismatch",
		"kit.missing",
		"image.failed",
		"licence.failed",
		"licence.package",
		"sources.unfetched",
		"download.refused",
		"download.mismatch",
		"download.failed",
		"image.unreadable",
		"build.locked",
		"build.none",
		"boot.timeout",
		"logon.failed",
		"trim.unknown",
		"trim.protected",
		"trim.needed",
		"trim.dangling",
	];

	#[test]
	fn every_code_in_the_brief_is_in_the_catalogue() {
		for code in CODES {
			assert!(lookup(code).is_some(), "{code}");
		}
		assert_eq!(all().len(), CODES.len());
	}

	#[test]
	fn exit_codes_follow_the_contract() {
		assert_eq!(lookup("usage").unwrap().exit, 2);
		assert_eq!(lookup("tool.missing").unwrap().exit, 3);
		assert_eq!(lookup("kvm.absent").unwrap().exit, 3);
		assert_eq!(lookup("disk.space").unwrap().exit, 3);
		assert_eq!(lookup("folder.unsafe").unwrap().exit, 1);
	}

	#[test]
	fn placeholders_are_filled_and_unknown_ones_kept() {
		let mut args = BTreeMap::new();
		args.insert("pid".to_string(), "42".to_string());
		assert_eq!(
			render("process {pid} of {other}.", &args),
			"process 42 of {other}."
		);
		assert_eq!(render("no braces {", &args), "no braces {");
	}

	#[test]
	fn no_entry_is_empty() {
		for entry in all() {
			assert!(
				!entry.title.is_empty() && !entry.what_to_do.is_empty(),
				"{}",
				entry.code
			);
		}
	}
}
