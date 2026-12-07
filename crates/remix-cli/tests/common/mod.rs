// Shared helpers for the binary's tests: a temporary world, the fake engine and golden files.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// The engine the tests run `remix` against: the Rust fake (`remix-engine-testkit`'s `fake-engine`, which `remix` finds as a native
/// engine) unless `REMIX_FAKE_ENGINE=python` asks for the Python fake in `tests/fake-engine/`, which stays until the Python engine
/// goes (WP-RMX-R9) and answers the same scenarios.
pub fn fake_engine() -> PathBuf {
	if std::env::var("REMIX_FAKE_ENGINE").is_ok_and(|value| value == "python") {
		manifest().join("tests/fake-engine")
	} else {
		remix_engine_testkit::fake_engine_as_remix_engine()
	}
}

/// A temporary home, work folder and base disc, with the fake engine and test patterns wired in.
pub struct World {
	pub tmp: tempfile::TempDir,
	pub root: PathBuf,
	pub iso: PathBuf,
}

pub fn manifest() -> PathBuf {
	PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

impl World {
	pub fn new() -> World {
		let tmp = tempfile::tempdir().unwrap();
		// `canonicalize` gives `\\?\C:\...` on Windows, which no command prints back.
		let root = remix_model::safe::resolve(tmp.path());
		std::fs::create_dir_all(root.join("home")).unwrap();
		std::fs::create_dir_all(root.join("work")).unwrap();
		let iso = root.join("discs").join("afterglow-test.iso");
		std::fs::create_dir_all(iso.parent().unwrap()).unwrap();
		std::fs::write(&iso, b"AGDISC pretend this is an Afterglow Remaster disc\n").unwrap();
		World { tmp, root, iso }
	}

	/// The `remix` binary with this world's environment.
	pub fn remix(&self) -> Command {
		let mut command = Command::new(env!("CARGO_BIN_EXE_remix"));
		command
			.env("HOME", self.root.join("home"))
			.env("REMIX_WORK", self.root.join("work"))
			.env("REMIX_ENGINE", fake_engine())
			.env(
				"REMIX_PATTERNS",
				manifest().join("../remix-model/tests/fixtures/patterns"),
			)
			.current_dir(&self.root);
		command
	}

	/// Like [`World::remix`] but with no engine to be found.
	pub fn remix_without_engine(&self) -> Command {
		let mut command = self.remix();
		command.env("REMIX_ENGINE", self.root.join("no-such-engine"));
		command
	}

	pub fn run(&self, args: &[&str]) -> Output {
		self.remix()
			.args(args)
			.output()
			.expect("the remix binary runs")
	}

	/// Runs a command that must succeed and returns the `data` of its `result` line.
	pub fn ok(&self, args: &[&str]) -> Value {
		let mut full = vec!["--json"];
		full.extend_from_slice(args);
		let output = self.run(&full);
		assert!(
			output.status.success(),
			"remix {args:?} failed: {}\n{}",
			String::from_utf8_lossy(&output.stdout),
			String::from_utf8_lossy(&output.stderr)
		);
		result_of(&output)
	}

	/// Runs a command that must fail with `code` and returns its `error` object.
	pub fn fails(&self, args: &[&str], code: &str) -> Value {
		let mut full = vec!["--json"];
		full.extend_from_slice(args);
		let output = self.run(&full);
		assert!(!output.status.success(), "remix {args:?} should fail");
		let line = String::from_utf8_lossy(&output.stdout)
			.lines()
			.last()
			.unwrap_or("")
			.to_string();
		let value: Value =
			serde_json::from_str(&line).unwrap_or_else(|_| panic!("not JSON: {line:?}"));
		assert_eq!(value["kind"], "error", "{line}");
		assert_eq!(value["code"], code, "{line}");
		value
	}

	/// Replaces this world's paths in a document with placeholders so goldens do not move.
	pub fn normalise(&self, value: &Value) -> Value {
		fn walk(value: &mut Value, root: &str) {
			match value {
				Value::String(text) if text.contains(root) => {
					// Windows paths use backslashes; the goldens use slashes.
					*text = text.replace(root, "<ROOT>");
					if cfg!(windows) {
						// Also the quotes a journal line puts round a path with backslashes.
						*text = unquote_root(&text.replace('\\', "/"));
					}
				}
				Value::Array(items) => items.iter_mut().for_each(|item| walk(item, root)),
				Value::Object(map) => map.values_mut().for_each(|item| walk(item, root)),
				_ => {}
			}
		}
		let mut value = value.clone();
		walk(&mut value, self.root.to_str().unwrap());
		value
	}
}

/// `'<ROOT>/a b'` as `<ROOT>/a b`: the shell quoting a Windows path needed and the goldens do not show.
fn unquote_root(text: &str) -> String {
	let mut out = String::new();
	let mut rest = text;
	while let Some(start) = rest.find("'<ROOT>") {
		out.push_str(&rest[..start]);
		let after = &rest[start + 1..];
		match after.find('\'') {
			Some(end) => {
				out.push_str(&after[..end]);
				rest = &after[end + 1..];
			}
			None => {
				out.push_str(&rest[start..]);
				return out;
			}
		}
	}
	out.push_str(rest);
	out
}

/// The `data` of the `result` line on standard output.
pub fn result_of(output: &Output) -> Value {
	let text = String::from_utf8_lossy(&output.stdout);
	let line = text.lines().last().expect("a result line");
	let value: Value = serde_json::from_str(line).unwrap_or_else(|_| panic!("not JSON: {line:?}"));
	assert_eq!(value["v"], 1);
	assert_eq!(value["kind"], "result", "{line}");
	value["data"].clone()
}

/// Compares `value` with `tests/golden/<name>.json`; `RMX_UPDATE_GOLDEN=1` rewrites it.
pub fn golden(name: &str, value: &Value) {
	let path = manifest().join("tests/golden").join(format!("{name}.json"));
	let text = serde_json::to_string_pretty(value).unwrap() + "\n";
	if std::env::var_os("RMX_UPDATE_GOLDEN").is_some() {
		std::fs::write(&path, text).unwrap();
		return;
	}
	let want = std::fs::read_to_string(&path).unwrap_or_else(|_| {
		panic!(
			"{} is missing; run with RMX_UPDATE_GOLDEN=1",
			path.display()
		)
	});
	assert_eq!(
		text, want,
		"golden {name} differs; RMX_UPDATE_GOLDEN=1 rewrites it"
	);
}

/// Every file under `root` except `out/`, by relative path, with its bytes.
pub fn tree(root: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
	fn walk(root: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
		for entry in std::fs::read_dir(dir).unwrap().flatten() {
			let path = entry.path();
			let relative = path
				.strip_prefix(root)
				.unwrap()
				.to_string_lossy()
				.replace('\\', "/");
			if relative == "out" {
				continue;
			}
			if path.is_dir() {
				out.insert(format!("{relative}/"), Vec::new());
				walk(root, &path, out);
			} else {
				out.insert(relative, std::fs::read(&path).unwrap());
			}
		}
	}
	let mut out = std::collections::BTreeMap::new();
	walk(root, root, &mut out);
	out
}

/// A 24-bit BMP of one colour.
pub fn bmp(width: u32, height: u32, shade: u8) -> Vec<u8> {
	let row = (width * 3).div_ceil(4) * 4;
	let size = 54 + row * height;
	let mut bytes = vec![0u8; size as usize];
	bytes[0] = b'B';
	bytes[1] = b'M';
	bytes[2..6].copy_from_slice(&size.to_le_bytes());
	bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
	bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
	bytes[18..22].copy_from_slice(&width.to_le_bytes());
	bytes[22..26].copy_from_slice(&height.to_le_bytes());
	bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
	bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
	for byte in &mut bytes[54..] {
		*byte = shade;
	}
	bytes
}
