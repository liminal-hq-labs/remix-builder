// Parsing a command-line value into a TOML value by the schema's type for the key.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Value checks by type: `string` (`max`, `pattern`), `enum`, `int` (`min`, `max`), `bool`,
//! `list`, `path` and `sha256`. The schema holds the rules; this reads them.

use std::path::{Component, Path};

use regex_lite::Regex;
use toml_edit::{Array, Value};

use crate::schema::KeySpec;

/// Parses `text` as the value of `spec`. `exists` says whether a folder-relative path is there.
pub fn parse(spec: &KeySpec, text: &str, exists: &dyn Fn(&str) -> bool) -> Result<Value, String> {
	let ty = spec.ty.as_deref().unwrap_or("string");
	if ty == "list" {
		return parse_list(spec, text, exists);
	}
	scalar(spec, ty, text, exists)
}

fn scalar(
	spec: &KeySpec,
	ty: &str,
	text: &str,
	exists: &dyn Fn(&str) -> bool,
) -> Result<Value, String> {
	match ty {
		"string" => {
			if let Some(max) = spec.max
				&& text.chars().count() as i64 > max
			{
				return Err(format!("it is longer than {max} characters"));
			}
			if let Some(pattern) = &spec.pattern {
				let regex = Regex::new(&format!(r"\A(?:{pattern})\z"))
					.map_err(|error| format!("the schema's pattern is not valid: {error}"))?;
				if !regex.is_match(text) {
					return Err(format!("it does not match the pattern {pattern}"));
				}
			}
			Ok(Value::from(text))
		}
		"enum" => {
			if spec.choices.iter().any(|choice| choice == text) {
				Ok(Value::from(text))
			} else {
				Err(format!("it must be one of {}", spec.choices.join(", ")))
			}
		}
		"int" => {
			let number: i64 = text
				.trim()
				.parse()
				.map_err(|_| "it must be a whole number in decimal".to_string())?;
			if let Some(min) = spec.min
				&& number < min
			{
				return Err(format!("it must be at least {min}"));
			}
			if let Some(max) = spec.max
				&& number > max
			{
				return Err(format!("it must be at most {max}"));
			}
			Ok(Value::from(number))
		}
		"bool" => match text {
			"true" => Ok(Value::from(true)),
			"false" => Ok(Value::from(false)),
			_ => Err("it must be true or false".to_string()),
		},
		"path" => {
			let relative = Path::new(text);
			if text.is_empty()
				|| relative.is_absolute()
				|| relative
					.components()
					.any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
			{
				return Err("it must be a path inside the remix folder".to_string());
			}
			if !exists(text) {
				return Err(format!("{text} is not in the remix folder"));
			}
			Ok(Value::from(text))
		}
		"sha256" => {
			if text.len() == 64 && text.chars().all(|c| c.is_ascii_hexdigit()) {
				Ok(Value::from(text.to_ascii_lowercase()))
			} else {
				Err("it must be 64 hexadecimal digits".to_string())
			}
		}
		other => Err(format!(
			"the schema names a type this version does not know ({other})"
		)),
	}
}

fn parse_list(spec: &KeySpec, text: &str, exists: &dyn Fn(&str) -> bool) -> Result<Value, String> {
	let element = spec.element_type();
	let element_spec = KeySpec {
		ty: Some(element.clone()),
		..KeySpec::default()
	};
	let trimmed = text.trim();
	let items: Vec<String> = if trimmed.starts_with('[') {
		let parsed: Value = trimmed.parse().map_err(|_| {
			"it must be a TOML array such as '[\"a\",\"b\"]' or a comma-separated list".to_string()
		})?;
		let Value::Array(array) = parsed else {
			return Err("it must be a list".to_string());
		};
		array
			.iter()
			.map(|value| match value {
				Value::String(s) => s.value().clone(),
				other => other.to_string().trim().to_string(),
			})
			.collect()
	} else {
		trimmed
			.split(',')
			.map(|part| part.trim().to_string())
			.filter(|part| !part.is_empty())
			.collect()
	};
	let mut array = Array::new();
	for item in items {
		array.push(scalar(&element_spec, &element, &item, exists)?);
	}
	Ok(Value::Array(array))
}

/// A value as the text the command line and the journal show.
pub fn display(value: &Value) -> String {
	match value {
		Value::String(text) => text.value().clone(),
		other => other.to_string().trim().to_string(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::schema::Schema;

	fn run(key: &str, text: &str) -> Result<String, String> {
		let schema = Schema::embedded();
		let spec = schema.key(key).unwrap();
		parse(spec, text, &|path| path == "logo.bmp").map(|value| display(&value))
	}

	#[test]
	fn enums_must_be_listed() {
		assert_eq!(run("appearance.scheme", "ember").unwrap(), "ember");
		assert_eq!(
			run("appearance.scheme", "indigo-light").unwrap(),
			"indigo-light"
		);
		assert!(
			run("appearance.scheme", "pink")
				.unwrap_err()
				.contains("one of")
		);
	}

	#[test]
	fn ints_are_decimal_and_bounded() {
		assert_eq!(run("settings.icon_size", "32").unwrap(), "32");
		assert!(run("settings.icon_size", "15").is_err());
		assert!(run("settings.icon_size", "49").is_err());
		assert!(run("settings.icon_size", "0x20").is_err());
		assert!(run("settings.icon_size", "big").is_err());
	}

	#[test]
	fn bools_are_exact() {
		assert_eq!(run("settings.hide_desktop_icons", "true").unwrap(), "true");
		assert!(run("settings.hide_desktop_icons", "yes").is_err());
	}

	#[test]
	fn strings_fit_their_length_and_pattern() {
		assert!(run("remix.title", &"x".repeat(64)).is_ok());
		assert!(run("remix.title", &"x".repeat(65)).is_err());
		assert!(run("iso.volume", "My_Disc 2").is_ok());
		assert!(
			run("iso.volume", "no-hyphens")
				.unwrap_err()
				.contains("pattern")
		);
		assert!(run("remix.version", "1.2.3").is_ok());
	}

	#[test]
	fn lists_take_a_toml_array_or_commas() {
		assert_eq!(
			run("sources.include", r#"["a","b"]"#).unwrap(),
			r#"["a", "b"]"#
		);
		assert_eq!(
			run("sources.include", "a, b ,c").unwrap(),
			r#"["a", "b", "c"]"#
		);
		assert_eq!(run("sources.include", "").unwrap(), "[]");
		assert!(run("sources.include", "[1,").is_err());
	}

	#[test]
	fn paths_stay_inside_and_exist() {
		assert_eq!(run("iso.logo", "logo.bmp").unwrap(), "logo.bmp");
		assert!(run("iso.logo", "missing.bmp").is_err());
		assert!(run("iso.logo", "../logo.bmp").is_err());
		assert!(run("iso.logo", "/etc/passwd").is_err());
	}

	#[test]
	fn sha256_is_sixty_four_hex_digits() {
		let good = "AB".repeat(32);
		assert_eq!(run("iso.checksum", &good).unwrap(), good.to_lowercase());
		assert!(run("iso.checksum", "abc").is_err());
	}
}
