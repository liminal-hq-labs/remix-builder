// The canonical writer against Python's `json.dumps`: every case in `golden/canonical-cases.json` was written by the Python engine's code.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The cases cover escapes, controls, DEL, astral characters, key order by code point and empty containers.

use remix_engine::core::canonical;
use serde_json::Value;

#[test]
fn the_writer_matches_python_byte_for_byte() {
	let text = std::fs::read_to_string(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/tests/golden/canonical-cases.json"
	))
	.unwrap();
	let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
	assert!(cases.len() > 20);
	for case in cases {
		let value = &case["value"];
		assert_eq!(
			canonical::dumps(value, false),
			case["pretty"].as_str().unwrap(),
			"{value}"
		);
		assert_eq!(
			canonical::dumps(value, true),
			case["ascii"].as_str().unwrap(),
			"{value}"
		);
		assert_eq!(
			canonical::compact(value),
			case["compact"].as_str().unwrap(),
			"{value}"
		);
	}
}

#[test]
fn floats_are_written_as_python_repr() {
	let text = std::fs::read_to_string(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/tests/golden/float-reprs.json"
	))
	.unwrap();
	let cases: Vec<Vec<String>> = serde_json::from_str(&text).unwrap();
	assert!(cases.len() > 50);
	for case in cases {
		let python = &case[0];
		let value: f64 = python.parse().unwrap();
		assert_eq!(&canonical::python_float(value), python);
	}
}
