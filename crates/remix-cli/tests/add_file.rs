// `remix add file`: the destination it stores is one the engine's `lock` accepts.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A remix with a file of its own can be locked. `remix add file` runs the model's edit and the
//! engine (`engine/src`, run by Python 3.12) locks and explains the folder it wrote, so the model
//! and the engine cannot disagree about the destination form again. A host without Python 3.12, and Windows (the Python engine
//! needs `fcntl`), prints a SKIPPED line and passes.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::{World, manifest};
use serde_json::Value;

fn python_ok() -> bool {
	// The Python engine needs `fcntl`, so it runs on Unix hosts only.
	if cfg!(windows) {
		return false;
	}
	Command::new("python3")
		.args(["-c", "import sys; sys.exit(sys.version_info < (3, 12))"])
		.output()
		.is_ok_and(|output| output.status.success())
}

fn engine(world: &World, verb: &str, folder: &Path) -> (bool, String, Value) {
	let output = Command::new("python3")
		.args(["-P", "-m", "remix_engine", "--work"])
		.arg(world.root.join("work"))
		.arg(verb)
		.arg("--dir")
		.arg(folder)
		.env("PYTHONPATH", manifest().join("../../engine/src"))
		.env("PYTHONDONTWRITEBYTECODE", "1")
		.output()
		.expect("python3 runs");
	let text = String::from_utf8_lossy(&output.stdout).to_string();
	let json = serde_json::from_str(&text).unwrap_or(Value::Null);
	(
		output.status.success(),
		format!("{text}{}", String::from_utf8_lossy(&output.stderr)),
		json,
	)
}

fn remix(world: &World) -> Command {
	let mut command = world.remix_without_engine();
	command.env_remove("REMIX_PATTERNS");
	command
}

fn run(world: &World, args: &[&str]) -> std::process::Output {
	remix(world).arg("--json").args(args).output().unwrap()
}

fn made(world: &World) -> PathBuf {
	let folder = world.root.join("remix-files");
	let output = run(
		world,
		&[
			"init",
			folder.to_str().unwrap(),
			"--pattern",
			"minimal",
			"--base-iso",
			world.iso.to_str().unwrap(),
		],
	);
	assert!(output.status.success(), "{output:?}");
	folder
}

fn add(world: &World, folder: &Path, source: &Path, destination: &str) -> std::process::Output {
	run(
		world,
		&[
			"--dir",
			folder.to_str().unwrap(),
			"add",
			"file",
			source.to_str().unwrap(),
			destination,
		],
	)
}

fn destinations(folder: &Path) -> Vec<String> {
	let value: toml::Value =
		toml::from_str(&std::fs::read_to_string(folder.join("remix.toml")).unwrap()).unwrap();
	value
		.get("files")
		.and_then(toml::Value::as_array)
		.map(|rows| {
			rows.iter()
				.map(|row| row["destination"].as_str().unwrap().to_string())
				.collect()
		})
		.unwrap_or_default()
}

#[test]
fn a_file_added_the_way_the_app_says_can_be_locked_and_explained() {
	if !python_ok() {
		println!("SKIPPED: python3 3.12 or later is not on this host");
		return;
	}
	let world = World::new();
	let folder = made(&world);
	let notes = world.root.join("readme.txt");
	std::fs::write(&notes, "hello\n").unwrap();
	let tool = world.root.join("tool.txt");
	std::fs::write(&tool, "tool\n").unwrap();
	for (source, destination) in [
		(&notes, "Sam/readme.txt"),
		(&tool, "Sam\\Tools\\tool.txt"),
		(&tool, "C:/Sam/Tools/again.txt"),
	] {
		let output = add(&world, &folder, source, destination);
		assert!(output.status.success(), "{destination}: {output:?}");
	}
	assert_eq!(
		destinations(&folder),
		[
			"C:\\Sam\\readme.txt",
			"C:\\Sam\\Tools\\tool.txt",
			"C:\\Sam\\Tools\\again.txt"
		]
	);
	let (ok, text, _) = engine(&world, "explain", &folder);
	assert!(ok, "{text}");
	let (ok, text, _) = engine(&world, "lock", &folder);
	assert!(ok, "{text}");
	let lock: Value =
		serde_json::from_slice(&std::fs::read(folder.join("remix.lock.json")).unwrap()).unwrap();
	let sources: Vec<&str> = lock["files"]
		.as_array()
		.unwrap()
		.iter()
		.map(|row| row["source"].as_str().unwrap())
		.collect();
	assert_eq!(
		sources,
		[
			"files/Sam/readme.txt",
			"files/Sam/Tools/tool.txt",
			"files/Sam/Tools/again.txt"
		]
	);
	let (ok, text, _) = engine(&world, "lock", &folder);
	assert!(ok, "{text}");
}

#[test]
fn a_remix_with_the_old_relative_form_opens_and_is_rewritten_by_the_next_edit() {
	if !python_ok() {
		println!("SKIPPED: python3 3.12 or later is not on this host");
		return;
	}
	let world = World::new();
	let folder = made(&world);
	let notes = world.root.join("readme.txt");
	std::fs::write(&notes, "hello\n").unwrap();
	assert!(
		add(&world, &folder, &notes, "Sam/readme.txt")
			.status
			.success()
	);
	let recipe = std::fs::read_to_string(folder.join("remix.toml")).unwrap();
	let old = recipe.replace("'C:\\Sam\\readme.txt'", "\"Sam/readme.txt\"");
	assert_ne!(old, recipe, "{recipe}");
	std::fs::write(folder.join("remix.toml"), old).unwrap();
	let (ok, text, _) = engine(&world, "lock", &folder);
	assert!(!ok && text.contains("under C:"), "{text}");
	let folder_text = folder.to_str().unwrap();
	let output = run(&world, &["--dir", folder_text, "set", "remix.title", "Sam"]);
	assert!(output.status.success(), "{output:?}");
	assert_eq!(destinations(&folder), ["C:\\Sam\\readme.txt"]);
	let (ok, text, _) = engine(&world, "lock", &folder);
	assert!(ok, "{text}");
	let output = run(
		&world,
		&["--dir", folder_text, "remove", "file", "Sam\\readme.txt"],
	);
	assert!(output.status.success(), "{output:?}");
	assert!(destinations(&folder).is_empty());
}

#[test]
fn bad_destinations_are_refused_in_plain_words_and_change_nothing() {
	let world = World::new();
	let folder = made(&world);
	let notes = world.root.join("readme.txt");
	std::fs::write(&notes, "hello\n").unwrap();
	for bad in [
		"D:\\Sam\\a.txt",
		"../up/a.txt",
		"Sam/..\\a.txt",
		"Sam/NUL.txt",
		"readme.txt",
		"\\Sam\\a.txt",
		"Sam/a?.txt",
	] {
		let error = world.fails(
			&[
				"--dir",
				folder.to_str().unwrap(),
				"add",
				"file",
				notes.to_str().unwrap(),
				bad,
			],
			"key.invalid",
		);
		assert!(
			error["message"]
				.as_str()
				.is_some_and(|text| !text.is_empty()),
			"{bad}: {error}"
		);
	}
	assert!(destinations(&folder).is_empty());
}
