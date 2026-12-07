// The folder is the interface: init and twenty edits, the journal, and a replay that gives the same folder.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Drives the binary through `init` and twenty edits, prints the journal, replays it into a fresh
//! folder and requires the two folders to be byte-identical (excluding `out/`).

mod common;

use std::time::Instant;

use common::{World, bmp, tree};

/// Twenty edits, as arguments after `--dir`.
fn edits(world: &World) -> Vec<Vec<String>> {
	let r = &world.root;
	let write = |name: &str, bytes: &[u8]| {
		let path = r.join("sources").join(name);
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, bytes).unwrap();
		path.to_string_lossy().to_string()
	};
	let exe = write("QUILL32.EXE", b"quill binary");
	let helper = write("HELPER.DLL", b"helper binary");
	let lake = write("lake.bmp", &bmp(16, 12, 90));
	let dunes = write("dunes.bmp", &bmp(16, 12, 200));
	let icon = write("quill.ico", b"icon bytes");
	let licence = write("LICENSE-MIT", b"MIT licence text");
	let s = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
	vec![
		s(&["set", "appearance.scheme", "ember"]),
		s(&["set", "remix.author", "Scott Morris"]),
		s(&["set", "desktop.icon_size", "32"]),
		s(&["set", "wallpapers.fit", "centre"]),
		s(&["set", "desktop.remove_links", "Help,Tour"]),
		s(&["set", "typography.contrast", "1500"]),
		vec![
			"add".into(),
			"file".into(),
			exe,
			"Quill/QUILL32.EXE".into(),
			"--component".into(),
			"quill".into(),
		],
		vec![
			"add".into(),
			"file".into(),
			helper,
			"Quill/HELPER.DLL".into(),
		],
		vec![
			"add".into(),
			"component".into(),
			"quill".into(),
			"--name".into(),
			"Quill".into(),
			"--licence".into(),
			"MIT".into(),
			"--licence-file".into(),
			licence,
		],
		vec![
			"add".into(),
			"wallpaper".into(),
			lake,
			"--name".into(),
			"Lake".into(),
			"--default".into(),
		],
		vec![
			"add".into(),
			"wallpaper".into(),
			dunes,
			"--name".into(),
			"Dunes".into(),
		],
		vec![
			"add".into(),
			"shortcut".into(),
			"Quill".into(),
			"C:\\Quill\\QUILL32.EXE".into(),
			"--icon".into(),
			icon,
			"--arguments".into(),
			"--fast".into(),
		],
		s(&["add", "startup", "Quill", "C:\\Quill\\QUILL32.EXE"]),
		s(&["unset", "wallpapers.fit"]),
		s(&["set", "iso.volume", "SUNSET DISC"]),
		s(&["remove", "file", "Quill/HELPER.DLL"]),
		s(&["remove", "wallpaper", "Dunes"]),
		s(&["set", "remix.distribution", "public"]),
		s(&["unset", "remix.author"]),
		s(&["set", "appearance.scheme", "indigo-light"]),
	]
}

fn dir_arg(dir: &str, args: &[String]) -> Vec<String> {
	let mut full = vec!["--json".to_string(), "--dir".to_string(), dir.to_string()];
	full.extend(args.iter().cloned());
	full
}

#[test]
fn init_twenty_edits_then_the_journal_replayed_gives_the_same_folder() {
	let world = World::new();
	let edits = edits(&world);
	assert_eq!(edits.len(), 20);
	let started = Instant::now();
	world.ok(&[
		"init",
		"first",
		"--pattern",
		"dark",
		"--base-iso",
		world.iso.to_str().unwrap(),
		"--title",
		"Sunset",
	]);
	let first = world.root.join("first");
	for edit in &edits {
		let args = dir_arg(first.to_str().unwrap(), edit);
		let output = world.run(&args.iter().map(String::as_str).collect::<Vec<_>>());
		assert!(
			output.status.success(),
			"{edit:?}: {}{}",
			String::from_utf8_lossy(&output.stdout),
			String::from_utf8_lossy(&output.stderr)
		);
	}
	let elapsed = started.elapsed();
	eprintln!("init plus 20 edits took {elapsed:?}");
	// The budget is a Linux figure; the macOS and Windows runners spawn processes several times slower, so they only guard against a hang.
	let budget = if cfg!(target_os = "linux") { 3.0 } else { 20.0 };
	assert!(
		elapsed.as_secs_f64() < budget,
		"init plus 20 edits took {elapsed:?}"
	);

	let journal = world.ok(&["--dir", first.to_str().unwrap(), "journal"]);
	let entries = journal["entries"].as_array().unwrap();
	assert_eq!(entries.len(), 21);

	// Replay: `init` runs inside the new folder as the journal says (`init .`), the rest with --dir.
	let second = world.root.join("second");
	std::fs::create_dir(&second).unwrap();
	for entry in entries {
		let argv: Vec<String> = entry["argv"]
			.as_array()
			.unwrap()
			.iter()
			.map(|a| a.as_str().unwrap().to_string())
			.collect();
		let output = if argv[0] == "init" {
			world
				.remix()
				.current_dir(&second)
				.args(&argv)
				.output()
				.unwrap()
		} else {
			let mut args = vec!["--dir".to_string(), second.to_string_lossy().to_string()];
			args.extend(argv.iter().cloned());
			world.remix().args(&args).output().unwrap()
		};
		assert!(
			output.status.success(),
			"replaying {argv:?}: {}{}",
			String::from_utf8_lossy(&output.stdout),
			String::from_utf8_lossy(&output.stderr)
		);
	}
	let (a, b) = (tree(&first), tree(&second));
	assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
	for (path, bytes) in &a {
		assert_eq!(
			bytes, &b[path],
			"{path} differs between the folder and its replay"
		);
	}
	assert!(a.contains_key("files/Quill/QUILL32.EXE") && a.contains_key("wallpapers/lake.bmp"));
	assert!(!a.contains_key("files/Quill/HELPER.DLL") && !a.contains_key("wallpapers/dunes.bmp"));
	let recipe = String::from_utf8(a["remix.toml"].clone()).unwrap();
	assert!(
		recipe.contains("indigo-light")
			&& recipe.contains("[[shortcuts]]")
			&& recipe.contains("[[components]]")
	);
}

#[test]
fn a_hand_commented_recipe_keeps_every_comment_through_every_edit() {
	let world = World::new();
	world.ok(&[
		"init",
		"mine",
		"--pattern",
		"dark",
		"--base-iso",
		world.iso.to_str().unwrap(),
		"--title",
		"Mine",
	]);
	let recipe_path = world.root.join("mine/remix.toml");
	let mut text = std::fs::read_to_string(&recipe_path).unwrap();
	text = text.replace("[desktop]", "# my own note about settings\n[desktop]");
	text.push_str("\n# a comment at the very end\n");
	text = text.replace("title = \"Mine\"", "title = \"Mine\" # what it is called");
	std::fs::write(&recipe_path, &text).unwrap();
	let comments = [
		"# my own note about settings",
		"# a comment at the very end",
		"# what it is called",
		"# The palette.",
		"# dark",
	];
	let check = |label: &str| {
		let now = std::fs::read_to_string(&recipe_path).unwrap();
		for comment in comments {
			assert!(
				now.contains(comment),
				"{comment:?} was lost after {label}:\n{now}"
			);
		}
	};
	let dir = world.root.join("mine");
	let dir = dir.to_str().unwrap();
	let item = world.root.join("x.exe");
	std::fs::write(&item, b"x").unwrap();
	let item = item.to_str().unwrap();
	let steps: Vec<(&str, Vec<&str>)> = vec![
		("set", vec!["set", "appearance.scheme", "ember"]),
		(
			"set a new table",
			vec!["set", "typography.contrast", "1500"],
		),
		("set in the middle", vec!["set", "iso.volume", "ABC"]),
		("add file", vec!["add", "file", item, "App/x.exe"]),
		("add startup", vec!["add", "startup", "App", "x"]),
		("add shortcut", vec!["add", "shortcut", "App", "x"]),
		("remove file", vec!["remove", "file", "App/x.exe"]),
		("unset", vec!["unset", "typography.contrast"]),
		("remove startup", vec!["remove", "startup", "App"]),
		("remove shortcut", vec!["remove", "shortcut", "App"]),
	];
	for (label, args) in steps {
		let mut full = vec!["--dir", dir];
		full.extend(args);
		let output = world.run(&full);
		assert!(
			output.status.success(),
			"{label}: {}",
			String::from_utf8_lossy(&output.stderr)
		);
		check(label);
	}
	let now = std::fs::read_to_string(&recipe_path).unwrap();
	let order = [
		"[recipe]",
		"[base]",
		"[remix]",
		"[appearance]",
		"[desktop]",
		"[iso]",
	];
	let found: Vec<usize> = order
		.iter()
		.map(|t| now.find(t).unwrap_or_else(|| panic!("{t}:\n{now}")))
		.collect();
	assert!(
		found.windows(2).all(|w| w[0] < w[1]),
		"tables are out of order:\n{now}"
	);
}

#[test]
fn a_folder_written_against_another_schema_is_refused_until_it_is_locked() {
	let world = World::new();
	world.ok(&[
		"init",
		"mine",
		"--pattern",
		"dark",
		"--base-iso",
		world.iso.to_str().unwrap(),
	]);
	std::fs::write(
		world.root.join("mine/.remix/schema.sha256"),
		"0".repeat(64) + "\n",
	)
	.unwrap();
	world.fails(
		&["--dir", "mine", "set", "remix.title", "x"],
		"schema.drift",
	);
	world.ok(&["--dir", "mine", "lock"]);
	world.ok(&["--dir", "mine", "set", "remix.title", "x"]);
}
