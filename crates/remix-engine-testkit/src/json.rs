// JSON as Python's `json` module writes it, for the fake engine and the differential harness.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The engine writes every document with `json.dumps(..., indent=2, sort_keys=True)` and the default `ensure_ascii`.

use serde_json::Value;

/// `text` with every character outside the printable ASCII range written as a `\uXXXX` escape (a pair for a surrogate pair), as
/// `ensure_ascii` does. A line break stays: it only ever separates lines in a document that is already one.
pub fn ascii(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	for c in text.chars() {
		if (' '..='~').contains(&c) || c == '\n' {
			out.push(c);
		} else {
			let mut units = [0u16; 2];
			for unit in c.encode_utf16(&mut units) {
				out.push_str(&format!("\\u{unit:04x}"));
			}
		}
	}
	out
}

/// `json.dumps(document, indent=2, sort_keys=True) + "\n"`.
pub fn canonical(document: &Value) -> String {
	ascii(&serde_json::to_string_pretty(document).expect("a document is JSON")) + "\n"
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn non_ascii_is_escaped_as_python_does() {
		assert_eq!(
			canonical(&serde_json::json!({"b": "caf\u{e9}", "a": "\u{1F600}"})),
			"{\n  \"a\": \"\\ud83d\\ude00\",\n  \"b\": \"caf\\u00e9\"\n}\n"
		);
	}
}
