// The commands that work, one by one, through the binary with the fake engine.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The commands that work, through the binary and the fake engine.

mod common;

use common::{World, bmp, golden};
use serde_json::{Value, json};

fn init(world: &World, dir: &str, pattern: &str) -> Value {
	world.ok(&[
		"init",
		dir,
		"--pattern",
		pattern,
		"--base-iso",
		world.iso.to_str().unwrap(),
		"--title",
		"Sunset",
	])
}

#[test]
fn patterns_list_what_can_be_used() {
	let world = World::new();
	let data = world.ok(&["patterns"]);
	golden("patterns", &world.normalise(&data));
	assert_eq!(data["patterns"][2]["available"], true);
}

#[test]
fn init_makes_the_folder() {
	let world = World::new();
	let data = init(&world, "sunset", "dark");
	golden("init", &world.normalise(&data));
	let folder = world.root.join("sunset");
	assert!(folder.join(".remix/owned").is_file());
	assert!(folder.join(".remix/schema.sha256").is_file());
	let recipe = std::fs::read_to_string(folder.join("remix.toml")).unwrap();
	assert!(recipe.contains("title = \"Sunset\""));
	assert!(recipe.contains("pattern = \"dark\""));
	assert!(!recipe.contains("[pattern]"));
	assert!(recipe.contains("iso_sha256 = \""));
	let journal = world.ok(&["--dir", "sunset", "journal"]);
	assert_eq!(journal["entries"].as_array().unwrap().len(), 1);
}

#[test]
fn init_is_refused_for_unsafe_targets_and_unknown_things() {
	let world = World::new();
	std::fs::create_dir(world.root.join("full")).unwrap();
	std::fs::write(world.root.join("full/notes.txt"), "keep").unwrap();
	let base = [
		"--pattern",
		"dark",
		"--base-iso",
		world.iso.to_str().unwrap(),
	];
	let mut args = vec!["init", "full"];
	args.extend(base);
	world.fails(&args, "folder.not-empty");
	assert_eq!(
		std::fs::read_to_string(world.root.join("full/notes.txt")).unwrap(),
		"keep"
	);
	let mut args = vec!["init", "discs"];
	args.extend(base);
	world.fails(&args, "folder.not-empty");
	let mut args = vec!["init", "home"];
	args.extend(base);
	world.fails(&args, "folder.unsafe");
	let mut args = vec!["init", "work"];
	args.extend(base);
	world.fails(&args, "folder.unsafe");
	world.fails(
		&[
			"init",
			"x",
			"--pattern",
			"nope",
			"--base-iso",
			world.iso.to_str().unwrap(),
		],
		"pattern.unknown",
	);
	world.fails(
		&[
			"init",
			"x",
			"--pattern",
			"dark",
			"--base-iso",
			"/no/such/disc.iso",
		],
		"base.missing",
	);
	assert!(!world.root.join("x").exists());
}

#[test]
fn a_disc_that_is_not_a_fork_disc_is_refused_when_the_engine_is_found() {
	let world = World::new();
	let old = world.root.join("discs/old.iso");
	std::fs::write(&old, b"RL an old disc").unwrap();
	world.fails(
		&[
			"init",
			"x",
			"--pattern",
			"dark",
			"--base-iso",
			old.to_str().unwrap(),
		],
		"base.kind",
	);
	assert!(!world.root.join("x").exists());
	// Without an engine the kind is checked at build.
	let output = world
		.remix_without_engine()
		.args([
			"init",
			"x",
			"--pattern",
			"dark",
			"--base-iso",
			old.to_str().unwrap(),
		])
		.output()
		.unwrap();
	assert!(output.status.success());
}

#[test]
fn set_unset_add_and_remove_report_what_changed() {
	let world = World::new();
	init(&world, "sunset", "dark");
	let set = world.ok(&["--dir", "sunset", "set", "appearance.scheme", "ember"]);
	golden("set", &world.normalise(&set));
	let unset = world.ok(&["--dir", "sunset", "unset", "appearance.scheme"]);
	golden("unset", &world.normalise(&unset));

	let exe = world.root.join("QUILL32.EXE");
	std::fs::write(&exe, b"binary").unwrap();
	let added = world.ok(&[
		"--dir",
		"sunset",
		"add",
		"file",
		exe.to_str().unwrap(),
		"Quill/QUILL32.EXE",
		"--component",
		"quill",
	]);
	golden("add-file", &world.normalise(&added));

	let lake = world.root.join("lake.bmp");
	std::fs::write(&lake, bmp(8, 8, 40)).unwrap();
	let wallpaper = world.ok(&[
		"--dir",
		"sunset",
		"add",
		"wallpaper",
		lake.to_str().unwrap(),
		"--name",
		"Lake",
		"--default",
	]);
	golden("add-wallpaper", &world.normalise(&wallpaper));
	world.ok(&[
		"--dir",
		"sunset",
		"add",
		"shortcut",
		"Quill",
		"C:\\Quill\\QUILL32.EXE",
	]);
	world.ok(&[
		"--dir",
		"sunset",
		"add",
		"startup",
		"Quill",
		"C:\\Quill\\QUILL32.EXE",
	]);
	world.ok(&[
		"--dir",
		"sunset",
		"add",
		"component",
		"quill",
		"--licence",
		"MIT",
	]);
	let removed = world.ok(&["--dir", "sunset", "remove", "file", "Quill/QUILL32.EXE"]);
	golden("remove", &world.normalise(&removed));
	assert!(!world.root.join("sunset/files/Quill").exists());
}

#[test]
fn refusals_name_their_code_and_leave_the_folder_alone() {
	let world = World::new();
	init(&world, "sunset", "dark");
	world.ok(&["--dir", "sunset", "add", "startup", "Kiosk", "x"]);
	let before = common::tree(&world.root.join("sunset"));
	world.fails(&["--dir", "sunset", "set", "nope.key", "1"], "key.unknown");
	world.fails(
		&["--dir", "sunset", "set", "appearance.scheme", "pink"],
		"key.invalid",
	);
	world.fails(
		&[
			"--dir",
			"sunset",
			"set",
			"typography.ui_face",
			"adwaita-sans",
		],
		"key.unsupported",
	);
	world.fails(
		&["--dir", "sunset", "remove", "file", "Nope/NOPE.EXE"],
		"item.missing",
	);
	world.fails(
		&["--dir", "sunset", "add", "startup", "Kiosk", "y"],
		"item.exists",
	);
	let text = world.root.join("t.txt");
	std::fs::write(&text, "x").unwrap();
	let text = text.to_str().unwrap();
	world.fails(
		&["--dir", "sunset", "add", "file", text, "../up/t.txt"],
		"key.invalid",
	);
	world.fails(
		&["--dir", "sunset", "add", "file", text, "ROOT.TXT"],
		"key.invalid",
	);
	world.fails(
		&["--dir", "sunset", "add", "wallpaper", text, "--name", "T"],
		"image.unreadable",
	);
	world.fails(
		&["--dir", "nowhere", "set", "remix.title", "x"],
		"folder.not-remix",
	);
	assert_eq!(common::tree(&world.root.join("sunset")), before);
}

#[test]
fn journal_prints_shell_quoted_commands() {
	let world = World::new();
	init(&world, "sunset", "dark");
	world.ok(&["--dir", "sunset", "set", "remix.title", "My Sunset"]);
	let data = world.ok(&["--dir", "sunset", "journal"]);
	golden("journal", &world.normalise(&data));
	let lines: Vec<String> = data["entries"]
		.as_array()
		.unwrap()
		.iter()
		.map(|e| e["line"].as_str().unwrap().to_string())
		.collect();
	assert!(
		lines[1].ends_with("remix set remix.title 'My Sunset'"),
		"{lines:?}"
	);
	let plain = world.run(&["--dir", "sunset", "journal"]);
	assert_eq!(String::from_utf8_lossy(&plain.stdout).lines().count(), 2);
}

#[test]
fn explain_and_lock_run_the_engine() {
	let world = World::new();
	init(&world, "sunset", "dark");
	let explain = world.ok(&["--dir", "sunset", "explain"]);
	golden("explain", &world.normalise(&explain));
	let first = world.ok(&["--dir", "sunset", "lock"]);
	assert_eq!(first["changed"], true);
	assert_eq!(first["lock"], "remix.lock.json");
	assert_eq!(first["sha256"].as_str().unwrap().len(), 64);
	let second = world.ok(&["--dir", "sunset", "lock"]);
	assert_eq!(second["changed"], false);
	assert_eq!(second["sha256"], first["sha256"]);
	golden(
		"lock",
		&json!({"lock": second["lock"], "changed": second["changed"]}),
	);
}

#[test]
fn without_an_engine_explain_and_lock_say_so_and_everything_else_works() {
	let world = World::new();
	init(&world, "sunset", "dark");
	for command in ["explain", "lock"] {
		let output = world
			.remix_without_engine()
			.args(["--json", "--dir", "sunset", command])
			.output()
			.unwrap();
		assert_eq!(output.status.code(), Some(1));
		let line = String::from_utf8_lossy(&output.stdout).trim().to_string();
		let value: Value = serde_json::from_str(&line).unwrap();
		assert_eq!(value["code"], "engine.missing", "{line}");
		assert!(
			value["args"]["tried"]
				.as_str()
				.unwrap()
				.contains("no-such-engine")
		);
	}
	for args in [
		vec!["--dir", "sunset", "set", "remix.title", "Still works"],
		vec!["--dir", "sunset", "journal"],
		vec!["--dir", "sunset", "diff"],
		vec!["patterns"],
	] {
		let output = world.remix_without_engine().args(&args).output().unwrap();
		assert!(output.status.success(), "{args:?}");
	}
}

#[test]
fn diff_shows_the_recipe_and_the_last_builds_files() {
	let world = World::new();
	init(&world, "sunset", "dark");
	let data = world.ok(&["--dir", "sunset", "diff"]);
	assert_eq!(data["files"], Value::Null);
	let ops = data["recipe"].as_array().unwrap();
	assert!(ops.iter().any(|op| op["key"] == "appearance.scheme"
		&& op["remix"] == "graphite"
		&& op["base"] == "dusk"));
	let out = world.root.join("sunset/out");
	std::fs::create_dir_all(&out).unwrap();
	std::fs::write(
		out.join("sunset.payload.json"),
		r#"{"schema":"remix-payload/1","disc":{"added":[{"path":"i386/remix.cab","sha256":"x","size":10}],"changed":[{"path":"i386/txtsetup.sif","sha256":"y","size":20,"base_sha256":"z"}],"removed":[]}}"#,
	)
	.unwrap();
	let data = world.ok(&["--dir", "sunset", "diff"]);
	golden("diff", &world.normalise(&data));
}

#[test]
fn doctor_merges_the_engine_and_this_computer() {
	let world = World::new();
	let output = world.run(&["--json", "doctor"]);
	assert!(
		matches!(output.status.code(), Some(0) | Some(3)),
		"{:?}",
		output.status
	);
	let data = common::result_of(&output);
	assert_eq!(data["engine"]["found"], true);
	assert_eq!(data["engine"]["version"], "0.1.0");
	// The fake is a native engine, unless `REMIX_FAKE_ENGINE=python` asks for the Python one.
	let (kind, argv) = if std::env::var("REMIX_FAKE_ENGINE").is_ok_and(|value| value == "python") {
		("python", json!(["python3", "-P", "-m", "remix_engine"]))
	} else {
		("native", json!([data["engine"]["root"]]))
	};
	assert_eq!(data["engine"]["kind"], kind);
	assert_eq!(data["engine"]["argv"], argv);
	let names: Vec<_> = data["tools"]
		.as_array()
		.unwrap()
		.iter()
		.map(|t| t["name"].as_str().unwrap().to_string())
		.collect();
	assert!(names.contains(&"python3".to_string()) && names.contains(&"xorriso".to_string()));
	assert_eq!(data["disk"].as_array().unwrap().len(), 2);
	assert_eq!(data["disk"][0]["needed_bytes"], 19327352832u64);
	assert!(data["memory"]["method"].is_string());
	assert_eq!(output.status.code() == Some(0), data["ready"] == true);
	let output = world
		.remix_without_engine()
		.args(["--json", "doctor"])
		.output()
		.unwrap();
	assert_eq!(output.status.code(), Some(3));
	assert_eq!(common::result_of(&output)["engine"]["found"], false);
}
