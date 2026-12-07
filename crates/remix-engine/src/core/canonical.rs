// Canonical JSON: UTF-8 text, keys sorted, two-space indent, one trailing newline. Every document the engine writes uses it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The JSON writer. It reproduces Python's `json.dumps` byte for byte: keys sorted by code point with
//! explicit sorting (never the order a `serde_json::Map` happens to keep), `": "` after a key, the
//! escapes Python writes, and in ASCII mode `\uXXXX` with surrogate pairs.

use std::fmt::Write as _;
use std::io;
use std::path::Path;

use serde_json::Value;

/// How a document is laid out.
struct Style {
	/// Spaces per level, or `None` for one line.
	indent: Option<usize>,
	ascii: bool,
	item_separator: &'static str,
	key_separator: &'static str,
}

/// The canonical text of `value`: two-space indent, sorted keys, one trailing newline. `ascii_only`
/// escapes every non-ASCII character, for the documents INTERFACES.md marks ASCII.
pub fn dumps(value: &Value, ascii_only: bool) -> String {
	let style = Style {
		indent: Some(2),
		ascii: ascii_only,
		item_separator: ",",
		key_separator: ": ",
	};
	let mut out = String::new();
	write_value(&mut out, value, &style, 0);
	out.push('\n');
	out
}

/// [`dumps`] as UTF-8 bytes.
pub fn dumps_bytes(value: &Value, ascii_only: bool) -> Vec<u8> {
	dumps(value, ascii_only).into_bytes()
}

/// Writes the canonical bytes of `value` to `path`.
pub fn write(path: &Path, value: &Value, ascii_only: bool) -> io::Result<()> {
	std::fs::write(path, dumps_bytes(value, ascii_only))
}

/// One line with keys sorted and the separators `,` and `:`, without a newline: an event line.
pub fn compact(value: &Value) -> String {
	let style = Style {
		indent: None,
		ascii: false,
		item_separator: ",",
		key_separator: ":",
	};
	let mut out = String::new();
	write_value(&mut out, value, &style, 0);
	out
}

/// An object in insertion order with a one-space indent and no trailing newline, the layout of
/// `parts/manifest.json` (Python's `json.dumps(indent=1)`). Objects nested in the values are sorted.
pub fn dumps_indent1(pairs: &[(&str, Value)]) -> String {
	let style = Style {
		indent: Some(1),
		ascii: false,
		item_separator: ",",
		key_separator: ": ",
	};
	let entries: Vec<(&str, &Value)> = pairs.iter().map(|(key, value)| (*key, value)).collect();
	let mut out = String::new();
	write_object(&mut out, entries, &style, 0, false);
	out
}

/// Whether a document holds a float, which the canonical form does not expect (durations are whole seconds).
pub fn contains_float(value: &Value) -> bool {
	match value {
		Value::Number(number) => number.is_f64(),
		Value::Array(items) => items.iter().any(contains_float),
		Value::Object(map) => map.values().any(contains_float),
		_ => false,
	}
}

fn newline(out: &mut String, style: &Style, level: usize) {
	if let Some(unit) = style.indent {
		out.push('\n');
		out.extend(std::iter::repeat_n(' ', unit * level));
	}
}

fn write_object(
	out: &mut String,
	mut entries: Vec<(&str, &Value)>,
	style: &Style,
	level: usize,
	sort: bool,
) {
	if entries.is_empty() {
		out.push_str("{}");
		return;
	}
	if sort {
		entries.sort_by(|a, b| a.0.cmp(b.0));
	}
	out.push('{');
	for (index, (key, value)) in entries.into_iter().enumerate() {
		if index > 0 {
			out.push_str(style.item_separator);
		}
		newline(out, style, level + 1);
		write_string(out, key, style.ascii);
		out.push_str(style.key_separator);
		write_value(out, value, style, level + 1);
	}
	newline(out, style, level);
	out.push('}');
}

fn write_value(out: &mut String, value: &Value, style: &Style, level: usize) {
	match value {
		Value::Null => out.push_str("null"),
		Value::Bool(true) => out.push_str("true"),
		Value::Bool(false) => out.push_str("false"),
		Value::Number(number) => match number.as_f64().filter(|_| number.is_f64()) {
			Some(float) => out.push_str(&python_float(float)),
			None => out.push_str(&number.to_string()),
		},
		Value::String(text) => write_string(out, text, style.ascii),
		Value::Array(items) => {
			if items.is_empty() {
				out.push_str("[]");
				return;
			}
			out.push('[');
			for (index, item) in items.iter().enumerate() {
				if index > 0 {
					out.push_str(style.item_separator);
				}
				newline(out, style, level + 1);
				write_value(out, item, style, level + 1);
			}
			newline(out, style, level);
			out.push(']');
		}
		Value::Object(map) => write_object(
			out,
			map.iter()
				.map(|(key, value)| (key.as_str(), value))
				.collect(),
			style,
			level,
			true,
		),
	}
}

/// A string literal as Python writes it: the short escapes, `\u00xx` for other controls, and in ASCII
/// mode everything outside space to `~` (so DEL too) as `\uxxxx` with surrogate pairs.
pub fn write_string(out: &mut String, text: &str, ascii: bool) {
	out.push('"');
	for c in text.chars() {
		match c {
			'"' => out.push_str("\\\""),
			'\\' => out.push_str("\\\\"),
			'\n' => out.push_str("\\n"),
			'\r' => out.push_str("\\r"),
			'\t' => out.push_str("\\t"),
			'\u{8}' => out.push_str("\\b"),
			'\u{c}' => out.push_str("\\f"),
			' '..='~' => out.push(c),
			c if !ascii && c >= '\u{20}' => out.push(c),
			c => {
				let mut units = [0u16; 2];
				for unit in c.encode_utf16(&mut units) {
					let _ = write!(out, "\\u{unit:04x}");
				}
			}
		}
	}
	out.push('"');
}

/// Python's `repr` of a float, for the rare document that holds one. A value of 1e15 or more that sits exactly halfway between
/// two shortest candidates may differ from Python in its last digit (Python rounds the tie to even).
pub fn python_float(value: f64) -> String {
	if value == 0.0 {
		return if value.is_sign_negative() {
			"-0.0".into()
		} else {
			"0.0".into()
		};
	}
	let scientific = format!("{:e}", value.abs());
	let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
	let exponent: i32 = exponent.parse().unwrap_or(0);
	let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
	let sign = if value < 0.0 { "-" } else { "" };
	if (-4..16).contains(&exponent) {
		if exponent >= 0 {
			let point = exponent as usize + 1;
			if digits.len() <= point {
				format!("{sign}{digits}{}.0", "0".repeat(point - digits.len()))
			} else {
				format!("{sign}{}.{}", &digits[..point], &digits[point..])
			}
		} else {
			format!("{sign}0.{}{digits}", "0".repeat((-exponent - 1) as usize))
		}
	} else {
		let direction = if exponent < 0 { '-' } else { '+' };
		format!("{sign}{mantissa}e{direction}{:02}", exponent.abs())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	#[test]
	fn keys_are_sorted_at_every_level_and_the_indent_is_two_spaces() {
		let text = dumps(&json!({"b": 1, "a": {"z": [1, 2], "y": null}}), false);
		assert_eq!(
			text,
			"{\n  \"a\": {\n    \"y\": null,\n    \"z\": [\n      1,\n      2\n    ]\n  },\n  \"b\": 1\n}\n"
		);
	}

	#[test]
	fn the_text_ends_with_one_newline() {
		assert!(dumps(&json!({}), false).ends_with("}\n"));
		assert!(!dumps(&json!([1]), false).ends_with("\n\n"));
		assert_eq!(dumps(&json!([]), false), "[]\n");
	}

	#[test]
	fn non_ascii_is_kept_unless_ascii_is_asked_for() {
		assert_eq!(dumps(&json!({"k": "é—"}), false), "{\n  \"k\": \"é—\"\n}\n");
		assert_eq!(
			dumps(&json!({"k": "é—"}), true),
			"{\n  \"k\": \"\\u00e9\\u2014\"\n}\n"
		);
	}

	#[test]
	fn write_uses_utf8_bytes() {
		let folder = tempfile::tempdir().unwrap();
		write(&folder.path().join("a.json"), &json!({"k": "é"}), false).unwrap();
		assert_eq!(
			std::fs::read(folder.path().join("a.json")).unwrap(),
			"{\n  \"k\": \"é\"\n}\n".as_bytes()
		);
	}

	#[test]
	fn keys_sort_by_code_point() {
		let text = compact(&json!({"é": 1, "z": 2, "Z": 3, "\u{1F600}": 4, "\u{FF5E}": 5}));
		assert_eq!(text, "{\"Z\":3,\"z\":2,\"é\":1,\"～\":5,\"😀\":4}");
	}

	#[test]
	fn escapes_match_python() {
		let value = json!("a\"b\\c\n\r\t\u{8}\u{c}\u{1}\u{1f}\u{7f}/");
		assert_eq!(
			compact(&value),
			"\"a\\\"b\\\\c\\n\\r\\t\\b\\f\\u0001\\u001f\u{7f}/\""
		);
		assert_eq!(
			dumps(&value, true),
			"\"a\\\"b\\\\c\\n\\r\\t\\b\\f\\u0001\\u001f\\u007f/\"\n"
		);
	}

	#[test]
	fn ascii_mode_writes_surrogate_pairs() {
		assert_eq!(dumps(&json!("😀"), true), "\"\\ud83d\\ude00\"\n");
	}

	#[test]
	fn indent_one_keeps_the_given_order_and_has_no_newline() {
		let text = dumps_indent1(&[
			("image", json!("remix.img")),
			("size", json!(4294967296u64)),
			("chunk", json!(8388608)),
			("normalForm", json!(1)),
		]);
		assert_eq!(
			text,
			"{\n \"image\": \"remix.img\",\n \"size\": 4294967296,\n \"chunk\": 8388608,\n \"normalForm\": 1\n}"
		);
		assert_eq!(dumps_indent1(&[]), "{}");
	}

	#[test]
	fn floats_are_written_as_python_repr_and_can_be_found() {
		for (value, text) in [
			(1.0, "1.0"),
			(0.5, "0.5"),
			(1e16, "1e+16"),
			(1e15, "1000000000000000.0"),
			(1.5e-5, "1.5e-05"),
			(0.0001, "0.0001"),
			(-2.25, "-2.25"),
			(123456.789, "123456.789"),
		] {
			assert_eq!(python_float(value), text);
		}
		assert!(contains_float(&json!({"a": [1, 2.5]})));
		assert!(!contains_float(&json!({"a": [1, 2], "b": "1.5"})));
	}

	fn rewritten(path: &Path) -> (Vec<u8>, Vec<u8>) {
		let bytes = std::fs::read(path).unwrap();
		let value: Value = serde_json::from_slice(&bytes).unwrap();
		(bytes, dumps_bytes(&value, false))
	}

	/// Every canonical document in the Python engine's tree reads and writes back to the same bytes.
	#[test]
	fn the_committed_documents_are_rewritten_byte_for_byte() {
		let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engine");
		let mut files = vec![engine.join("schema/recipe-schema.json")];
		let mut folders = vec![engine.join("tests/golden")];
		while let Some(folder) = folders.pop() {
			for entry in std::fs::read_dir(&folder).unwrap() {
				let path = entry.unwrap().path();
				if path.is_dir() {
					folders.push(path);
				} else if path
					.extension()
					.is_some_and(|extension| extension == "json")
				{
					files.push(path);
				}
			}
		}
		assert!(files.len() >= 3, "{files:?}");
		for path in files {
			let (bytes, again) = rewritten(&path);
			assert!(
				bytes == again,
				"{} is not rewritten to its own bytes",
				path.display()
			);
		}
	}
}
