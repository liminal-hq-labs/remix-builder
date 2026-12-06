// Embeds the configuration patterns in the repository's patterns/ folder at build time.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Writes `$OUT_DIR/patterns.rs`: every `patterns/*.toml`, and the files under `patterns/<id>/`
//! beside it (which `init` copies into a new folder), so a package that adds a pattern adds
//! files and no code. A missing `patterns/` folder gives empty lists.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

fn files_under(root: &Path, relative: &Path, out: &mut Vec<PathBuf>) {
	let Ok(entries) = fs::read_dir(root.join(relative)) else {
		return;
	};
	let mut names: Vec<_> = entries.flatten().map(|entry| entry.file_name()).collect();
	names.sort();
	for name in names {
		let path = relative.join(&name);
		if root.join(&path).is_dir() {
			files_under(root, &path, out);
		} else {
			out.push(path);
		}
	}
}

fn main() {
	let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it"));
	let patterns = manifest.join("../../patterns");
	println!("cargo:rerun-if-changed={}", patterns.display());
	println!("cargo:rerun-if-changed=build.rs");
	let mut tomls = Vec::new();
	let mut extras: Vec<(String, PathBuf)> = Vec::new();
	if let Ok(entries) = fs::read_dir(&patterns) {
		let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
		paths.sort();
		for path in paths {
			let name = path.file_name().unwrap().to_string_lossy().to_string();
			if path.is_file() && name.ends_with(".toml") {
				tomls.push(path);
			} else if path.is_dir() {
				let mut found = Vec::new();
				files_under(&path, Path::new(""), &mut found);
				for relative in found {
					extras.push((name.clone(), relative));
				}
			}
		}
	}
	let mut code = String::new();
	code.push_str("pub static PATTERN_TOMLS: &[&str] = &[\n");
	for path in &tomls {
		let absolute = path.canonicalize().unwrap();
		writeln!(
			code,
			"\tinclude_str!({:?}),",
			absolute.display().to_string()
		)
		.unwrap();
	}
	code.push_str("];\n\npub static PATTERN_FILES: &[(&str, &str, &[u8])] = &[\n");
	for (id, relative) in &extras {
		let absolute = patterns.join(id).join(relative).canonicalize().unwrap();
		writeln!(
			code,
			"\t({id:?}, {:?}, include_bytes!({:?})),",
			relative.to_string_lossy().replace('\\', "/"),
			absolute.display().to_string()
		)
		.unwrap();
	}
	code.push_str("];\n");
	let out = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets it")).join("patterns.rs");
	fs::write(out, code).expect("the build folder is writable");
}
