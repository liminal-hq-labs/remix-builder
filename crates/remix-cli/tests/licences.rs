// The licence manager through the binary: lists, declarations, sources, fetch, consent, offline and check.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix licences …` against a kit built in the test and a local server. Nothing leaves the machine.

mod common;
#[path = "../../remix-sources/tests/support/server.rs"]
mod server;

use std::path::PathBuf;
use std::process::Stdio;

use common::{World, golden, manifest, tree};
use remix_model::kit::build_test_kit;
use serde_json::{Value, json};
use server::{Route, Server};
use sha2::{Digest, Sha256};

const KIT_JSON: &str = r#"{"schema":1,"kind":"afterglow-fork","iso":{"sha256":"abc","size":3},"features":["savers","themes-10","typography","ui-font"]}"#;

fn repo() -> PathBuf {
	manifest().join("../..")
}

fn fixture(name: &str) -> Vec<u8> {
	std::fs::read(repo().join("tests/fixtures").join(name)).unwrap()
}

/// Writes a kit holding `sources` and the good licence fixture's listings, and returns its path.
fn kit(world: &World, sources: &[u8]) -> PathBuf {
	let disc = fixture("licences/good/disc-tree.json");
	let cab = fixture("licences/good/cab-tree.json");
	let files: Vec<(&str, &[u8])> = vec![
		("kit.json", KIT_JSON.as_bytes()),
		("sources.json", sources),
		("disc-tree.json", &disc),
		("cab-tree.json", &cab),
	];
	let path = world.root.join("kits").join("test.tar");
	std::fs::create_dir_all(path.parent().unwrap()).unwrap();
	std::fs::write(&path, build_test_kit(&files)).unwrap();
	path
}

/// A remix folder called `sunset` with the kit, a file `Sunset/TOOL.EXE` and a wallpaper.
fn folder(world: &World, kit: &std::path::Path) -> String {
	world.ok(&[
		"init",
		"sunset",
		"--pattern",
		"dark",
		"--base-iso",
		world.iso.to_str().unwrap(),
		"--kit",
		kit.to_str().unwrap(),
		"--title",
		"Sunset",
	]);
	let dir = world.root.join("sunset").to_string_lossy().to_string();
	let src = world.root.join("src");
	std::fs::create_dir_all(&src).unwrap();
	std::fs::write(src.join("TOOL.EXE"), b"tool binary").unwrap();
	std::fs::write(src.join("NOTES.TXT"), b"notes").unwrap();
	std::fs::write(src.join("lake.bmp"), common::bmp(16, 12, 90)).unwrap();
	std::fs::write(src.join("LICENSE-MIT"), b"MIT licence text").unwrap();
	world.ok(&[
		"--dir",
		&dir,
		"add",
		"file",
		src.join("TOOL.EXE").to_str().unwrap(),
		"Sunset/TOOL.EXE",
	]);
	world.ok(&[
		"--dir",
		&dir,
		"add",
		"file",
		src.join("NOTES.TXT").to_str().unwrap(),
		"Sunset/NOTES.TXT",
	]);
	world.ok(&[
		"--dir",
		&dir,
		"add",
		"wallpaper",
		src.join("lake.bmp").to_str().unwrap(),
		"--name",
		"Lake",
	]);
	dir
}

fn lines(output: &std::process::Output) -> Vec<Value> {
	String::from_utf8_lossy(&output.stdout)
		.lines()
		.map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("not JSON: {line:?}")))
		.collect()
}

/// A kit whose `reactos` source is `bytes` on the local server.
fn served(world: &World, server: &Server, bytes: &[u8]) -> PathBuf {
	let catalogue = json!({"schema": 1, "sources": [{
		"id": "reactos", "name": "ReactOS (test)", "url": server.url("/reactos.tar"),
		"sha256": hex::encode(Sha256::digest(bytes)), "size": bytes.len(),
		"licence": "GPL-2.0-or-later", "covers": ["reactos"], "fetchable": true
	}]});
	kit(world, catalogue.to_string().as_bytes())
}

#[test]
fn sources_lists_sizes_and_states_and_the_goldens_hold() {
	let world = World::new();
	let dir = folder(&world, &kit(&world, &fixture("sources/sources.json")));
	let data = world.ok(&["--dir", &dir, "licences", "sources"]);
	let ids: Vec<&str> = data["sources"]
		.as_array()
		.unwrap()
		.iter()
		.map(|s| s["id"].as_str().unwrap())
		.collect();
	assert_eq!(
		ids,
		[
			"reactos",
			"wine-gecko",
			"winevdm",
			"mingw-runtime",
			"remix-folder"
		]
	);
	let states: Vec<&str> = data["sources"]
		.as_array()
		.unwrap()
		.iter()
		.map(|s| s["state"].as_str().unwrap())
		.collect();
	assert_eq!(
		states,
		[
			"missing",
			"missing",
			"not-available",
			"not-available",
			"local"
		]
	);
	assert!(data["free_bytes"].as_u64().unwrap() > 0);
	let mut shown = world.normalise(&data);
	shown["free_bytes"] = json!(0);
	golden("licences-sources", &shown);

	world.ok(&[
		"--dir",
		&dir,
		"licences",
		"include",
		"reactos",
		"wine-gecko",
	]);
	let data = world.ok(&["--dir", &dir, "licences", "sources"]);
	assert_eq!(data["total_included_bytes"], 612_368_384u64 + 104_857_600);
	assert_eq!(data["sources"][0]["included"], true);
	assert_eq!(data["sources"][2]["included"], false);
	let mut shown = world.normalise(&data);
	shown["free_bytes"] = json!(0);
	golden("licences-sources-included", &shown);
}

#[test]
fn include_exclude_all_and_unknown_ids() {
	let world = World::new();
	let dir = folder(&world, &kit(&world, &fixture("sources/sources.json")));
	let data = world.ok(&["--dir", &dir, "licences", "include", "--all"]);
	assert_eq!(
		data["journal"],
		"remix licences include reactos wine-gecko winevdm mingw-runtime remix-folder"
	);
	let recipe = std::fs::read_to_string(world.root.join("sunset/remix.toml")).unwrap();
	assert!(
		recipe.contains("[sources]") && recipe.contains("\"remix-folder\""),
		"{recipe}"
	);
	world.ok(&[
		"--dir",
		&dir,
		"licences",
		"exclude",
		"winevdm",
		"mingw-runtime",
	]);
	let data = world.ok(&["--dir", &dir, "licences", "sources"]);
	let included: Vec<&str> = data["sources"]
		.as_array()
		.unwrap()
		.iter()
		.filter(|s| s["included"] == true)
		.map(|s| s["id"].as_str().unwrap())
		.collect();
	assert_eq!(included, ["reactos", "wine-gecko", "remix-folder"]);
	world.fails(
		&["--dir", &dir, "licences", "include", "nonsense"],
		"item.missing",
	);
	world.fails(
		&["--dir", &dir, "licences", "exclude", "winevdm"],
		"item.missing",
	);
	let output = world.run(&["--dir", &dir, "licences", "include"]);
	assert_eq!(output.status.code(), Some(2), "ids or --all are required");
}

#[test]
fn without_a_kit_the_catalogue_says_to_build_once() {
	let world = World::new();
	world.ok(&[
		"init",
		"bare",
		"--pattern",
		"dark",
		"--base-iso",
		world.iso.to_str().unwrap(),
	]);
	let error = world.fails(&["--dir", "bare", "licences", "sources"], "kit.missing");
	assert!(error["message"].as_str().unwrap().contains("no base kit"));
	let output = world.run(&["--dir", "bare", "licences", "sources"]);
	assert!(String::from_utf8_lossy(&output.stderr).contains("remix build"));
	// list and warnings still work without a kit.
	world.ok(&["--dir", "bare", "licences", "list"]);
	world.ok(&["--dir", "bare", "licences", "warnings"]);
}

#[test]
fn declare_undeclare_list_and_warnings() {
	let world = World::new();
	let dir = folder(&world, &kit(&world, &fixture("sources/sources.json")));
	let before = world.ok(&["--dir", &dir, "licences", "warnings"]);
	assert_eq!(
		before["not_legal_advice"],
		"This package lists what the remix contains and where its source is. It is not legal advice."
	);
	let codes: Vec<&str> = before["warnings"]
		.as_array()
		.unwrap()
		.iter()
		.map(|w| w["code"].as_str().unwrap())
		.collect();
	assert!(
		codes.iter().all(|code| *code == "WARN-UNDECLARED"),
		"{codes:?}"
	);
	assert_eq!(codes.len(), 3);
	golden("licences-warnings-before", &world.normalise(&before));

	let licence = world.root.join("src/LICENSE-MIT");
	let data = world.ok(&[
		"--dir",
		&dir,
		"licences",
		"declare",
		"Sunset",
		"--licence",
		"MIT",
		"--copyright",
		"2026 Sunset",
		"--licence-file",
		licence.to_str().unwrap(),
		"--source",
		"included",
		"--source-note",
		"in the remix folder",
	]);
	golden("licences-declare", &world.normalise(&data));
	assert_eq!(
		data["journal"].as_str().unwrap().split(' ').nth(3),
		Some("Sunset")
	);
	let recipe = std::fs::read_to_string(world.root.join("sunset/remix.toml")).unwrap();
	assert!(
		recipe.contains("id = \"sunset\"") && recipe.contains("licence = \"MIT\""),
		"{recipe}"
	);
	assert!(
		world
			.root
			.join("sunset/licences/sunset/LICENSE-MIT")
			.is_file()
	);

	let listing = world.ok(&["--dir", &dir, "licences", "list", "--files"]);
	golden("licences-list", &world.normalise(&listing));
	let files = listing["files"].as_array().unwrap();
	let tool = files
		.iter()
		.find(|f| f["dest"] == "Sunset/TOOL.EXE")
		.unwrap();
	assert_eq!(
		(tool["component"].as_str(), tool["licence"].as_str()),
		(Some("sunset"), Some("MIT"))
	);
	let lake = files.iter().find(|f| f["dest"] == "Lake").unwrap();
	assert_eq!(lake["licence"], Value::Null);

	let after = world.ok(&["--dir", &dir, "licences", "warnings"]);
	let subjects: Vec<&str> = after["warnings"]
		.as_array()
		.unwrap()
		.iter()
		.map(|w| w["subject"].as_str().unwrap())
		.collect();
	assert_eq!(subjects.len(), 1, "{subjects:?}");
	assert!(subjects[0].contains("lake"), "{subjects:?}");

	world.ok(&["--dir", &dir, "licences", "undeclare", "Sunset/TOOL.EXE"]);
	let again = world.ok(&["--dir", &dir, "licences", "warnings"]);
	assert_eq!(again["warnings"].as_array().unwrap().len(), 2);

	world.fails(
		&[
			"--dir",
			&dir,
			"licences",
			"declare",
			"Nowhere.EXE",
			"--licence",
			"MIT",
		],
		"item.missing",
	);
	world.fails(
		&["--dir", &dir, "licences", "declare", "Sunset/NOTES.TXT"],
		"usage",
	);
}

#[test]
fn warnings_always_exit_zero_and_say_it_is_not_legal_advice() {
	let world = World::new();
	let dir = folder(&world, &kit(&world, &fixture("sources/sources.json")));
	let output = world.run(&["--dir", &dir, "licences", "warnings"]);
	assert_eq!(output.status.code(), Some(0));
	let text = String::from_utf8_lossy(&output.stdout);
	assert!(text.contains("WARN-UNDECLARED"));
	assert!(
		text.trim_end().ends_with("It is not legal advice."),
		"{text}"
	);
}

#[test]
fn declare_then_the_journal_replayed_gives_the_same_recipe() {
	let world = World::new();
	let dir = folder(&world, &kit(&world, &fixture("sources/sources.json")));
	let licence = world.root.join("src/LICENSE-MIT");
	world.ok(&[
		"--dir",
		&dir,
		"licences",
		"declare",
		"Sunset/TOOL.EXE",
		"Sunset/NOTES.TXT",
		"--licence",
		"MIT",
		"--licence-file",
		licence.to_str().unwrap(),
	]);
	world.ok(&[
		"--dir",
		&dir,
		"licences",
		"declare",
		"lake.bmp",
		"--component",
		"art",
		"--licence",
		"CC-BY-4.0",
		"--copyright",
		"A. Painter",
	]);
	world.ok(&[
		"--dir",
		&dir,
		"licences",
		"include",
		"reactos",
		"wine-gecko",
	]);
	world.ok(&["--dir", &dir, "licences", "exclude", "wine-gecko"]);
	world.ok(&["--dir", &dir, "licences", "undeclare", "Sunset/NOTES.TXT"]);
	let journal = world.ok(&["--dir", &dir, "journal"]);
	let entries = journal["entries"].as_array().unwrap();

	let second = world.root.join("second");
	std::fs::create_dir(&second).unwrap();
	for entry in entries {
		let argv: Vec<String> = entry["argv"]
			.as_array()
			.unwrap()
			.iter()
			.map(|v| v.as_str().unwrap().to_string())
			.collect();
		let mut command = world.remix();
		if argv[0] == "init" {
			command.current_dir(&second);
		} else {
			command.arg("--dir").arg(&second);
		}
		let output = command.args(&argv).output().unwrap();
		assert!(
			output.status.success(),
			"replaying {argv:?}: {}{}",
			String::from_utf8_lossy(&output.stdout),
			String::from_utf8_lossy(&output.stderr)
		);
	}
	let (a, b) = (tree(&world.root.join("sunset")), tree(&second));
	assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
	assert_eq!(
		a["remix.toml"], b["remix.toml"],
		"the recipe differs after a replay"
	);
	assert!(String::from_utf8_lossy(&a["remix.toml"]).contains("id = \"art\""));
}

#[test]
fn json_fetch_without_yes_is_refused_and_opens_no_socket() {
	let world = World::new();
	let bytes = vec![5u8; 50_000];
	let server = Server::start(vec![Route::bytes("/reactos.tar", &bytes)]);
	let dir = folder(&world, &served(&world, &server, &bytes));
	world.ok(&["--dir", &dir, "licences", "include", "reactos"]);
	let output = world.run(&["--json", "--dir", &dir, "licences", "fetch"]);
	assert_eq!(output.status.code(), Some(1));
	let events = lines(&output);
	assert_eq!(events[0]["kind"], "error");
	assert_eq!(events[0]["code"], "download.refused");
	let last = events.last().unwrap();
	assert_eq!(
		(last["kind"].as_str(), last["outcome"].as_str()),
		(Some("done"), Some("failed"))
	);
	assert_eq!(server.accepts(), 0);
}

#[test]
fn a_human_fetch_without_a_terminal_or_yes_is_refused() {
	let world = World::new();
	let bytes = vec![5u8; 10_000];
	let server = Server::start(vec![Route::bytes("/reactos.tar", &bytes)]);
	let dir = folder(&world, &served(&world, &server, &bytes));
	let output = world
		.remix()
		.args(["--dir", &dir, "licences", "fetch", "reactos"])
		.stdin(Stdio::null())
		.output()
		.unwrap();
	assert_eq!(output.status.code(), Some(1));
	assert!(String::from_utf8_lossy(&output.stderr).contains("--yes"));
	assert_eq!(server.accepts(), 0);
}

#[test]
fn fetch_with_yes_streams_progress_then_done_and_a_second_fetch_is_a_no_op() {
	let world = World::new();
	let bytes: Vec<u8> = (0..400_000u32).map(|i| (i % 253) as u8).collect();
	let server = Server::start(vec![Route::bytes("/reactos.tar", &bytes)]);
	let dir = folder(&world, &served(&world, &server, &bytes));
	let output = world.run(&[
		"--json", "--dir", &dir, "licences", "fetch", "--yes", "reactos",
	]);
	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	let events = lines(&output);
	assert_eq!(events[0]["kind"], "stage");
	assert_eq!(events[0]["of"], 1);
	let progress: Vec<&Value> = events.iter().filter(|e| e["kind"] == "progress").collect();
	assert!(!progress.is_empty());
	assert!(
		progress
			.iter()
			.all(|e| e["unit"] == "bytes" && e["id"] == "fetch")
	);
	let last = progress.last().unwrap();
	assert_eq!(
		(last["done"].as_u64(), last["total"].as_u64()),
		(Some(400_000), Some(400_000))
	);
	let end = events.last().unwrap();
	assert_eq!(
		(end["kind"].as_str(), end["outcome"].as_str()),
		(Some("done"), Some("built"))
	);
	assert!(events.iter().all(|e| e["v"] == 1));
	let cached = world
		.root
		.join("work/sources")
		.join(hex::encode(Sha256::digest(&bytes)));
	assert_eq!(std::fs::read(&cached).unwrap(), bytes);

	let accepts = server.accepts();
	let again = world.run(&[
		"--json", "--dir", &dir, "licences", "fetch", "--yes", "reactos",
	]);
	assert!(again.status.success());
	assert_eq!(lines(&again).last().unwrap()["outcome"], "built");
	assert_eq!(
		server.accepts(),
		accepts,
		"a cached source is not fetched again"
	);
	let sources = world.ok(&["--dir", &dir, "licences", "sources"]);
	assert_eq!(sources["sources"][0]["state"], "fetched");
}

#[test]
fn offline_is_refused_before_any_socket_even_with_yes_and_a_full_cache_is_fine() {
	let world = World::new();
	let bytes = vec![9u8; 30_000];
	let server = Server::start(vec![Route::bytes("/reactos.tar", &bytes)]);
	let dir = folder(&world, &served(&world, &server, &bytes));
	let output = world.run(&[
		"--json",
		"--offline",
		"--dir",
		&dir,
		"licences",
		"fetch",
		"--yes",
		"reactos",
	]);
	assert_eq!(output.status.code(), Some(1));
	assert_eq!(lines(&output)[0]["code"], "download.refused");
	assert_eq!(server.accepts(), 0);

	// Fill the cache the ordinary way, then go offline again: nothing to do, and no socket.
	let online = world.run(&[
		"--json", "--dir", &dir, "licences", "fetch", "--yes", "reactos",
	]);
	assert!(online.status.success());
	let accepts = server.accepts();
	assert_eq!(accepts, 1);
	let offline = world.run(&[
		"--json",
		"--offline",
		"--dir",
		&dir,
		"licences",
		"fetch",
		"--yes",
		"reactos",
	]);
	assert!(
		offline.status.success(),
		"{}",
		String::from_utf8_lossy(&offline.stdout)
	);
	assert_eq!(server.accepts(), accepts);
}

#[test]
fn a_fetch_with_a_wrong_pin_names_the_source_and_deletes_the_file() {
	let world = World::new();
	let bytes = vec![3u8; 20_000];
	let server = Server::start(vec![Route::bytes("/reactos.tar", &bytes)]);
	let catalogue = json!({"schema": 1, "sources": [{
		"id": "reactos", "name": "ReactOS (test)", "url": server.url("/reactos.tar"),
		"sha256": hex::encode(Sha256::digest(b"something else")), "size": bytes.len(),
		"licence": "GPL-2.0-or-later", "covers": ["reactos"], "fetchable": true
	}]});
	let dir = folder(&world, &kit(&world, catalogue.to_string().as_bytes()));
	let output = world.run(&[
		"--json", "--dir", &dir, "licences", "fetch", "--yes", "reactos",
	]);
	assert_eq!(output.status.code(), Some(1));
	let events = lines(&output);
	let error = events.iter().find(|e| e["kind"] == "error").unwrap();
	assert_eq!(error["code"], "download.mismatch");
	assert_eq!(error["subject"], "reactos");
	assert!(
		std::fs::read_dir(world.root.join("work/sources"))
			.unwrap()
			.next()
			.is_none()
	);
}

#[test]
fn an_unpinned_source_is_listed_and_never_fetched() {
	let world = World::new();
	let dir = folder(&world, &kit(&world, &fixture("sources/sources.json")));
	let output = world.run(&[
		"--json", "--dir", &dir, "licences", "fetch", "--yes", "winevdm",
	]);
	assert_eq!(output.status.code(), Some(1));
	let events = lines(&output);
	assert_eq!(events[0]["code"], "download.failed");
	assert_eq!(events[0]["subject"], "winevdm");
	world.ok(&["--dir", &dir, "licences", "include", "winevdm"]);
	// Included but not pinned: skipped with a warning, nothing to fetch, no socket.
	let output = world.run(&["--json", "--dir", &dir, "licences", "fetch", "--yes"]);
	assert!(output.status.success());
	let events = lines(&output);
	assert!(
		events
			.iter()
			.any(|e| e["kind"] == "warning" && e["code"] == "sources.unavailable")
	);
	assert_eq!(events.last().unwrap()["outcome"], "built");
}

#[test]
fn check_runs_the_good_fixture_and_fails_a_bad_one() {
	let world = World::new();
	let dir = folder(&world, &kit(&world, &fixture("sources/sources.json")));
	let good = repo().join("tests/fixtures/licences/good/package");
	let data = world.ok(&["--dir", &dir, "licences", "check", good.to_str().unwrap()]);
	assert_eq!(data["failures"], json!([]));
	let mut shown = data.clone();
	shown["package"] = json!("<PACKAGE>");
	golden("licences-check-good", &shown);

	let bad = repo().join("tests/fixtures/licences/fail-LIC-SOURCE/package");
	let output = world.run(&[
		"--json",
		"--dir",
		&dir,
		"licences",
		"check",
		bad.to_str().unwrap(),
	]);
	assert_eq!(output.status.code(), Some(1));
	let data = common::result_of(&output);
	assert_eq!(data["failures"][0]["code"], "LIC-SOURCE");

	let empty = world.root.join("not-a-package");
	std::fs::create_dir(&empty).unwrap();
	world.fails(
		&["--dir", &dir, "licences", "check", empty.to_str().unwrap()],
		"licence.package",
	);
	// The default is out/licences of the folder, which has not been built.
	world.fails(&["--dir", &dir, "licences", "check"], "licence.package");
}
