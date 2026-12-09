// Plain words for what the model and `remix` say: a setting's name as the page shows it, and why a value was refused.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The model refuses a value with the setting's key (`iso.volume`) and a reason written for the command line
//! (`it does not match the pattern [A-Za-z0-9 _]+`). A page names the field by its label and says what is allowed, so
//! the error catalogue's entry is filled with those instead (`docs/app-glossary.md`).

use std::collections::BTreeMap;

use crate::i18n::{Key, msg, s, t};

/// The label a page shows for a recipe key, or a general word when no page shows it.
pub fn field_label(key: &str) -> String {
	let known: Option<Key> = match key {
		"remix.title" => Some(msg::FIELD_REMIX_TITLE),
		"remix.author" => Some(msg::FIELD_REMIX_AUTHOR),
		"remix.contact" => Some(msg::FIELD_REMIX_CONTACT),
		"remix.version" => Some(msg::FIELD_REMIX_VERSION),
		"remix.distribution" => Some(msg::FIELD_REMIX_DISTRIBUTION),
		"iso.volume" => Some(msg::FIELD_ISO_VOLUME),
		"boot.media_title" => Some(msg::FIELD_BOOT_MEDIA_TITLE),
		"install.computer_name" => Some(msg::FIELD_INSTALL_COMPUTER_NAME),
		"install.owner_name" => Some(msg::FIELD_INSTALL_OWNER_NAME),
		"install.time_zone" => Some(msg::FIELD_INSTALL_TIME_ZONE),
		"wallpapers.default" => Some(msg::FIELD_WALLPAPERS_DEFAULT),
		"wallpapers.fit" => Some(msg::FIELD_WALLPAPERS_FIT),
		"desktop.icon_size" => Some(msg::FIELD_DESKTOP_ICON_SIZE),
		"desktop.hide_icons" => Some(msg::FIELD_DESKTOP_HIDE_ICONS),
		"desktop.hide_icons_for" => Some(msg::FIELD_DESKTOP_HIDE_ICONS_FOR),
		"appearance.scheme" => Some(msg::FIELD_APPEARANCE_SCHEME),
		"files.destination" => Some(msg::FIELD_FILES_DESTINATION),
		_ => None,
	};
	s(known.unwrap_or(msg::FIELD_OTHER))
}

fn number_after(reason: &str, prefix: &str) -> Option<String> {
	let rest = reason.strip_prefix(prefix)?;
	let number: String = rest.chars().take_while(char::is_ascii_digit).collect();
	(!number.is_empty()).then_some(number)
}

/// Why `key` was refused, in plain words: what the model said, put as what is allowed. A reason that is not
/// recognised is kept as it is.
pub fn reason(key: &str, reason: &str) -> String {
	if let Some(max) = number_after(reason, "it is longer than ") {
		return t(msg::REASON_TOO_LONG).arg("max", max).resolve();
	}
	if reason.starts_with("it does not match the pattern") {
		let specific = match key {
			"iso.volume" => Some(msg::REASON_PATTERN_ISO_VOLUME),
			"install.computer_name" => Some(msg::REASON_PATTERN_INSTALL_COMPUTER_NAME),
			"wallpapers.default" | "desktop.remove_links" => Some(msg::REASON_PATTERN_NAME),
			_ => None,
		};
		return s(specific.unwrap_or(msg::REASON_PATTERN));
	}
	if reason.starts_with("it must be one of") {
		return s(msg::REASON_CHOICE);
	}
	if let Some(n) = number_after(reason, "it must be at least ") {
		return t(msg::REASON_AT_LEAST).arg("n", n).resolve();
	}
	if let Some(n) = number_after(reason, "it must be at most ") {
		return t(msg::REASON_AT_MOST).arg("n", n).resolve();
	}
	if reason == "it must be true or false" {
		return s(msg::REASON_ON_OFF);
	}
	if reason == "it must be a path inside the remix folder"
		|| reason.ends_with("is not in the remix folder")
	{
		return s(msg::REASON_INSIDE);
	}
	if reason.starts_with("it is a list of tables") {
		return s(msg::REASON_LIST);
	}
	if reason.starts_with("this base (") {
		return s(msg::REASON_BASE);
	}
	if reason.contains("feature, which the kit lacks") || reason.contains("feature it needs") {
		return s(msg::REASON_NEEDS_FEATURE);
	}
	reason.to_string()
}

/// The catalogue's placeholders for a refused setting, with the key and the reason in plain words.
pub fn plain_args(code: &str, mut args: BTreeMap<String, String>) -> BTreeMap<String, String> {
	if matches!(code, "key.invalid" | "key.unsupported" | "key.unknown") {
		let key = args.get("key").cloned().unwrap_or_default();
		if let Some(why) = args.get("reason").cloned() {
			args.insert("reason".to_string(), reason(&key, &why));
		}
		args.insert("key".to_string(), field_label(&key));
	}
	args
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_regular_expression_never_reaches_a_person() {
		let said = reason("iso.volume", "it does not match the pattern [A-Za-z0-9 _]+");
		assert!(!said.contains("[A-Za-z"), "{said}");
		assert!(said.contains("letters, digits"), "{said}");
		assert_eq!(field_label("iso.volume"), "Disc label");
		assert_eq!(
			reason("remix.title", "it is longer than 64 characters"),
			"it can be up to 64 characters long"
		);
	}
}
