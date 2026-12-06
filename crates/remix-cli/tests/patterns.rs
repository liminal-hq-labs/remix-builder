// The shipped configuration patterns: listed, initialised from, and made only of schema keys.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Each pattern in `patterns/` is read through the embedded list, started from with `remix init`
//! and checked against the engine's schema document. The resolve tests need `engine/` and
//! Python 3.12 and are `#[ignore]`d; run them with `cargo test --test patterns -- --ignored`.

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;

use common::{World, manifest};
use serde_json::Value;

const IDS: [&str; 7] = [
	"afterglow",
	"dark",
	"kiosk",
	"minimal",
	"quill-style",
	"quill-tryme",
	"retro",
];

fn repo() -> PathBuf {
	manifest().join("../..")
}

/// A world that uses the shipped patterns and no engine, so `init` cannot read the disc's features.
fn world() -> World {
	World::new()
}

fn remix(world: &World) -> Command {
	let mut command = world.remix_without_engine();
	command.env_remove("REMIX_PATTERNS");
	command
}

fn run_ok(world: &World, args: &[&str]) -> Value {
	let output = remix(world)
		.arg("--json")
		.args(args)
		.output()
		.expect("remix runs");
	assert!(
		output.status.success(),
		"remix {args:?}: {}{}",
		String::from_utf8_lossy(&output.stdout),
		String::from_utf8_lossy(&output.stderr)
	);
	common::result_of(&output)
}

fn init(world: &World, id: &str) -> PathBuf {
	let folder = world.root.join(format!("remix-{id}"));
	run_ok(
		world,
		&[
			"init",
			folder.to_str().unwrap(),
			"--pattern",
			id,
			"--base-iso",
			world.iso.to_str().unwrap(),
		],
	);
	folder
}

#[test]
fn every_pattern_is_listed_with_its_availability() {
	let world = world();
	let data = run_ok(&world, &["patterns"]);
	let rows = data["patterns"].as_array().unwrap();
	let ids: Vec<_> = rows.iter().filter_map(|r| r["id"].as_str()).collect();
	for id in IDS {
		assert!(ids.contains(&id), "{id} is not listed: {ids:?}");
	}
	for row in rows {
		let id = row["id"].as_str().unwrap();
		if !IDS.contains(&id) {
			continue;
		}
		if id == "minimal" {
			assert_eq!(row["available"], false);
			assert_eq!(row["needs"][0], "trim-on-disc");
			assert!(row["reason"].as_str().unwrap().contains("trim-on-disc"));
		} else {
			assert_eq!(row["available"], true, "{id}");
			assert!(row["reason"].is_null(), "{id}");
		}
	}
}

#[test]
fn the_pattern_files_are_short_and_headed() {
	for id in IDS {
		let text = std::fs::read_to_string(repo().join("patterns").join(format!("{id}.toml")))
			.expect("the pattern exists");
		let limit = if id == "quill-tryme" { 120 } else { 60 };
		assert!(
			text.lines().count() < limit,
			"{id} is {} lines",
			text.lines().count()
		);
		assert!(text.starts_with("# "), "{id} starts with a summary comment");
		assert!(text.contains("SPDX-License-Identifier: Apache-2.0 OR MIT"));
	}
}

#[test]
fn init_makes_a_folder_from_each_available_pattern() {
	let world = world();
	for id in IDS.into_iter().filter(|id| *id != "minimal") {
		let folder = init(&world, id);
		let text = std::fs::read_to_string(folder.join("remix.toml")).unwrap();
		assert!(
			text.contains(&format!("pattern = \"{id}\"")),
			"{id}: {text}"
		);
		assert!(!text.contains("[pattern]"), "{id} keeps its header");
	}
}

#[test]
fn minimal_is_refused_until_the_disc_can_be_trimmed() {
	let world = world();
	let folder = world.root.join("remix-minimal");
	let output = remix(&world)
		.args(["--json", "init"])
		.arg(&folder)
		.args(["--pattern", "minimal", "--base-iso"])
		.arg(&world.iso)
		.output()
		.unwrap();
	assert!(!output.status.success());
	let text = String::from_utf8_lossy(&output.stdout);
	assert!(text.contains("\"pattern.needs\""), "{text}");
	assert!(!folder.join("remix.toml").exists());
}

#[test]
fn quill_style_copies_its_placeholder_files() {
	let world = world();
	let folder = init(&world, "quill-style");
	for path in [
		"files/Quill/QUILL.EXE",
		"files/Quill/quill.ico",
		"licences/quill/LICENSE-APACHE",
		"licences/quill/LICENSE-MIT",
		"wallpapers/quill.bmp",
	] {
		assert!(folder.join(path).is_file(), "{path} was not copied");
	}
	let icon = std::fs::read(folder.join("files/Quill/quill.ico")).unwrap();
	assert_eq!(&icon[..4], [0, 0, 1, 0], "an icon file");
	assert_eq!((icon[6], icon[7]), (32, 32), "32 px");
}

#[test]
fn quill_tryme_copies_its_placeholder_files_and_targets_v86() {
	let world = world();
	let folder = init(&world, "quill-tryme");
	let text = std::fs::read_to_string(folder.join("remix.toml")).unwrap();
	let value: toml::Value = toml::from_str(&text).unwrap();
	assert_eq!(value["remix"]["target"].as_str(), Some("v86"));
	assert_eq!(value["remix"]["distribution"].as_str(), Some("public"));
	assert_eq!(value["image"]["audio"].as_str(), Some("ac97"));
	assert_eq!(value["startup"].as_array().unwrap().len(), 3);
	assert_eq!(value["components"].as_array().unwrap().len(), 3);
	// Every file the recipe names exists, so the pattern resolves before Quill fills the folder.
	let mut named: Vec<&str> = value["files"]
		.as_array()
		.unwrap()
		.iter()
		.map(|file| file["source"].as_str().unwrap())
		.collect();
	named.push("wallpapers/quill-afterglow.bmp");
	named.push("reg/quill-errors.reg");
	for component in value["components"].as_array().unwrap() {
		for file in component["licence_files"].as_array().unwrap() {
			named.push(file.as_str().unwrap());
		}
	}
	for path in named {
		assert!(folder.join(path).is_file(), "{path} was not copied");
	}
}

/// Every dotted key (and array-table field) in `value`, with the array tables as one key.
fn keys_of(prefix: &str, value: &toml::Value, out: &mut Vec<String>) {
	match value {
		toml::Value::Table(table) => {
			for (name, inner) in table {
				let key = if prefix.is_empty() {
					name.clone()
				} else {
					format!("{prefix}.{name}")
				};
				keys_of(&key, inner, out);
			}
		}
		toml::Value::Array(items)
			if items.iter().all(toml::Value::is_table) && !items.is_empty() =>
		{
			out.push(prefix.to_string());
			for item in items {
				for name in item.as_table().unwrap().keys() {
					out.push(format!("{prefix}[].{name}"));
				}
			}
		}
		_ => out.push(prefix.to_string()),
	}
}

fn schema_keys() -> BTreeSet<String> {
	let text = std::fs::read_to_string(repo().join("engine/schema/recipe-schema.json")).unwrap();
	let schema: Value = serde_json::from_str(&text).unwrap();
	let mut keys = BTreeSet::new();
	for spec in schema["keys"].as_array().unwrap() {
		let key = spec["key"].as_str().unwrap();
		assert!(
			spec["bases"]
				.as_array()
				.unwrap()
				.iter()
				.any(|b| b == "afterglow-fork"),
			"{key}"
		);
		keys.insert(key.to_string());
		for field in spec["fields"].as_array().into_iter().flatten() {
			keys.insert(format!("{key}[].{}", field["key"].as_str().unwrap()));
		}
	}
	keys
}

#[test]
fn every_key_a_pattern_sets_is_in_the_schema() {
	let world = world();
	let known = schema_keys();
	let refused = [
		"iso.setup_theme",
		"wallpapers.scenes",
		"welcome.tour",
		"settings",
		"sounds",
		"trim",
		"regional",
		"boot.entry_name",
	];
	for id in IDS.into_iter().filter(|id| *id != "minimal") {
		let folder = init(&world, id);
		let text = std::fs::read_to_string(folder.join("remix.toml")).unwrap();
		let value: toml::Value = toml::from_str(&text).unwrap();
		let mut keys = Vec::new();
		keys_of("", &value, &mut keys);
		for key in keys {
			assert!(known.contains(&key), "{id}: {key} is not in the schema");
			// The try-me image keeps the tour in its menu, which a base without Porchlight refuses for now.
			if id == "quill-tryme" && key == "welcome.tour" {
				continue;
			}
			assert!(
				!refused
					.iter()
					.any(|r| key == *r || key.starts_with(&format!("{r}."))),
				"{id}: {key} is refused"
			);
		}
	}
	// `minimal` is refused by `init`, so read its file instead.
	let text = std::fs::read_to_string(repo().join("patterns/minimal.toml")).unwrap();
	let mut value: toml::Value = toml::from_str(&text).unwrap();
	value.as_table_mut().unwrap().remove("pattern");
	let mut keys = Vec::new();
	keys_of("", &value, &mut keys);
	for key in keys {
		assert!(known.contains(&key), "minimal: {key} is not in the schema");
	}
}

/// The engine's own `explain` on a folder made by `init`: nothing refused, and only
/// `unchecked_needs` for the kit-less run.
fn resolves(id: &str) {
	let world = world();
	let folder = init(&world, id);
	let engine = repo().join("engine/src");
	let output = Command::new("python3")
		.args(["-P", "-m", "remix_engine", "--work"])
		.arg(world.root.join("work"))
		.arg("explain")
		.arg("--dir")
		.arg(&folder)
		.arg("--json")
		.env("PYTHONPATH", &engine)
		.env("PYTHONDONTWRITEBYTECODE", "1")
		.output()
		.expect("python3 runs");
	let text = String::from_utf8_lossy(&output.stdout);
	assert!(
		output.status.success(),
		"{id}: {text}{}",
		String::from_utf8_lossy(&output.stderr)
	);
	let document: Value = serde_json::from_str(&text).unwrap();
	assert_eq!(document["refused"], serde_json::json!([]), "{id}");
}

macro_rules! resolve_tests {
	($($name:ident => $id:literal),* $(,)?) => {$(
		/// Needs `engine/` and Python 3.12.
		#[test]
		#[ignore = "needs engine/ and Python 3.12"]
		fn $name() {
			resolves($id);
		}
	)*};
}

resolve_tests! {
	afterglow_resolves => "afterglow",
	dark_resolves => "dark",
	kiosk_resolves => "kiosk",
	quill_style_resolves => "quill-style",
	quill_tryme_resolves => "quill-tryme",
	retro_resolves => "retro",
}
