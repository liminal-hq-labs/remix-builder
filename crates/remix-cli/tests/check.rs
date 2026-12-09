// `remix check`: each problem in turn, the exit code it earns and the item that names it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix check` against the fake engine.

mod common;
mod support;

use serde_json::{Value, json};
use support::Fixture;

fn check(fixture: &Fixture, extra: &[&str]) -> (Option<i32>, Value) {
	let mut args = vec!["--json", "check"];
	args.extend_from_slice(extra);
	let output = fixture.run(&args);
	let result = support::events(&output.stdout)
		.into_iter()
		.rfind(|event| event["kind"] == "result")
		.expect("a result line");
	(output.status.code(), result["data"].clone())
}

fn item<'a>(data: &'a Value, id: &str) -> &'a Value {
	data["items"]
		.as_array()
		.unwrap()
		.iter()
		.find(|item| item["id"] == id)
		.unwrap_or_else(|| panic!("no item {id}: {data}"))
}

fn failing(data: &Value) -> Vec<(String, String)> {
	data["items"]
		.as_array()
		.unwrap()
		.iter()
		.filter(|item| item["state"] == "failed")
		.map(|item| {
			(
				item["id"].as_str().unwrap().to_string(),
				item["code"].as_str().unwrap().to_string(),
			)
		})
		.collect()
}

/// Replaces the free-space figure on the disk item, which depends on the machine, with a placeholder.
fn without_free_space(mut data: Value) -> Value {
	for item in data["items"].as_array_mut().unwrap() {
		if item["id"] == "disk" && item["state"] == "ready" {
			let text = item["text"].as_str().unwrap();
			let (_, rest) = text.split_once(" free ").expect("a free-space figure");
			item["text"] = json!(format!("<SPACE> free {rest}"));
		}
	}
	data
}

#[test]
fn a_good_folder_is_ready_and_matches_its_golden() {
	let fixture = Fixture::new();
	let (code, data) = check(&fixture, &[]);
	assert_eq!(code, Some(0), "{data}");
	assert_eq!(data["ready"], true);
	assert!(failing(&data).is_empty());
	common::golden("check", &without_free_space(fixture.world.normalise(&data)));
	assert_eq!(item(&data, "kvm")["state"], "skipped");
}

#[test]
fn a_change_to_the_recipe_after_the_lock_is_a_folder_problem() {
	let fixture = Fixture::new();
	fixture
		.world
		.ok(&["--dir", "sunset", "set", "appearance.scheme", "ember"]);
	let (code, data) = check(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(
		failing(&data),
		[("recipe_lock".to_string(), "lock.drift".to_string())]
	);
}

#[test]
fn a_file_the_lock_names_that_is_gone_or_changed() {
	let fixture = Fixture::new();
	let lock_path = fixture.folder.join("remix.lock.json");
	let mut lock: Value = serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();
	lock["files"] = json!([{"source": "files/Sunset/NOTES.TXT", "sha256": "00", "size": 1}]);
	std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).unwrap();
	let (code, data) = check(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(
		failing(&data),
		[("files".to_string(), "file.missing".to_string())]
	);
	std::fs::create_dir_all(fixture.folder.join("files/Sunset")).unwrap();
	std::fs::write(fixture.folder.join("files/Sunset/NOTES.TXT"), "changed").unwrap();
	let (code, data) = check(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(
		failing(&data),
		[("files".to_string(), "lock.drift".to_string())]
	);
}

#[test]
fn a_missing_base_disc_is_a_folder_problem() {
	let fixture = Fixture::new();
	std::fs::remove_file(&fixture.world.iso).unwrap();
	let (code, data) = check(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(
		failing(&data),
		[("base".to_string(), "base.missing".to_string())]
	);
}

#[test]
fn a_changed_base_disc_is_a_mismatch() {
	let fixture = Fixture::new();
	std::fs::write(&fixture.world.iso, b"AGDISC another disc entirely\n").unwrap();
	let (code, data) = check(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(
		failing(&data),
		[("base".to_string(), "base.mismatch".to_string())]
	);
}

#[test]
fn a_kit_the_recipe_names_that_is_not_there() {
	let fixture = Fixture::new();
	let recipe = fixture.folder.join("remix.toml");
	let text = std::fs::read_to_string(&recipe).unwrap();
	let text = text.replace(
		"[base]\n",
		&format!(
			"[base]\nkit_path = '{}'\n",
			fixture.world.root.join("nope.tar").display()
		),
	);
	std::fs::write(&recipe, text).unwrap();
	let (code, data) = check(&fixture, &[]);
	assert_eq!(code, Some(1));
	let failed = failing(&data);
	assert!(
		failed.contains(&("base".to_string(), "kit.missing".to_string())),
		"{failed:?}"
	);
}

#[test]
fn a_kit_that_fails_its_own_sums_is_a_mismatch() {
	let fixture = Fixture::new();
	let kit = fixture
		.world
		.root
		.join(format!("work/kits/{}.tar", fixture.iso_sha));
	std::fs::write(&kit, b"this is not a tar file").unwrap();
	let (code, data) = check(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(
		failing(&data),
		[("base".to_string(), "kit.mismatch".to_string())]
	);
}

#[test]
fn a_folder_written_against_another_schema_drifts() {
	let fixture = Fixture::new();
	std::fs::write(fixture.folder.join(".remix/schema.sha256"), "0000\n").unwrap();
	let (code, data) = check(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(
		failing(&data),
		[("folder".to_string(), "schema.drift".to_string())]
	);
}

#[test]
fn a_folder_that_is_not_a_remix_is_an_error() {
	let fixture = Fixture::new();
	std::fs::create_dir(fixture.world.root.join("plain")).unwrap();
	let output = fixture
		.world
		.remix()
		.env("FAKE_ENGINE_SCENARIO", &fixture.scenario)
		.args(["--json", "--dir", "plain", "check"])
		.output()
		.unwrap();
	assert_eq!(output.status.code(), Some(1));
	let events = support::events(&output.stdout);
	assert_eq!(support::error_codes(&events), ["folder.not-remix"]);
}

#[test]
fn a_missing_engine_is_reported_and_the_engine_items_are_skipped() {
	let fixture = Fixture::new();
	let output = fixture
		.remix()
		.env("REMIX_ENGINE", fixture.world.root.join("no-such-engine"))
		.args(["--json", "check"])
		.output()
		.unwrap();
	assert_eq!(output.status.code(), Some(1));
	let result = support::events(&output.stdout).pop().unwrap();
	let data = &result["data"];
	assert_eq!(
		failing(data),
		[("engine".to_string(), "engine.missing".to_string())]
	);
	assert_eq!(item(data, "doctor")["state"], "skipped");
	assert_eq!(item(data, "recipe_lock")["state"], "skipped");
}

#[test]
fn a_tool_that_is_missing_is_a_host_problem() {
	let fixture = Fixture::new();
	fixture.write_scenario(json!({"doctor": {"missing": ["gcab"]}}));
	let (code, data) = check(&fixture, &[]);
	assert_eq!(code, Some(3));
	assert_eq!(
		failing(&data),
		[("doctor".to_string(), "tool.missing".to_string())]
	);
}

#[test]
fn too_little_disk_is_a_host_problem() {
	let fixture = Fixture::new();
	let output = fixture
		.remix()
		.env("REMIX_DISK_FLOOR", "900000000000000")
		.args(["--json", "check"])
		.output()
		.unwrap();
	assert_eq!(output.status.code(), Some(3));
	let data = support::events(&output.stdout).pop().unwrap()["data"].clone();
	assert_eq!(
		failing(&data),
		[("disk".to_string(), "disk.space".to_string())]
	);
}

#[test]
fn no_kvm_matters_only_for_a_test_boot_or_the_v86_target() {
	let fixture = Fixture::new();
	fixture.write_scenario(json!({"doctor": {"kvm": false}}));
	let (code, _) = check(&fixture, &[]);
	assert_eq!(code, Some(0));
	let (code, data) = check(&fixture, &["--test-boot"]);
	assert_eq!(code, Some(3));
	assert_eq!(
		failing(&data),
		[("kvm".to_string(), "kvm.absent".to_string())]
	);
	fixture.set("remix.target", "v86");
	let (code, data) = check(&fixture, &[]);
	assert_eq!(code, Some(3));
	assert_eq!(
		failing(&data),
		[("kvm".to_string(), "kvm.absent".to_string())]
	);
}

#[test]
fn a_folder_problem_wins_over_a_host_problem() {
	let fixture = Fixture::new();
	fixture.write_scenario(json!({"doctor": {"missing": ["xorriso"]}}));
	std::fs::remove_file(&fixture.world.iso).unwrap();
	let (code, data) = check(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(failing(&data).len(), 2);
}

fn with_sources(fixture: &Fixture, sha: &str, size: u64) {
	fixture.set_sources(&json!({"schema": 1, "sources": [{
		"id": "reactos", "name": "ReactOS source", "url": "https://github.com/reactos/reactos.tar",
		"sha256": sha, "size": size, "licence": "GPL-2.0-or-later", "covers": ["reactos"], "fetchable": true
	}]}));
}

#[test]
fn an_included_source_is_a_download_online_and_unfetched_offline() {
	let fixture = Fixture::new();
	let sha = "ab".repeat(32);
	with_sources(&fixture, &sha, 1234);
	fixture.set("sources.include", "reactos");
	let (code, data) = check(&fixture, &[]);
	assert_eq!(code, Some(0), "{data}");
	assert_eq!(data["downloads"][0]["id"], "reactos");
	assert_eq!(data["downloads"][0]["host"], "github.com");
	assert_eq!(data["downloads"][0]["size"], 1234);
	let (code, data) = check(&fixture, &["--offline"]);
	assert_eq!(code, Some(1));
	assert_eq!(
		failing(&data),
		[("sources".to_string(), "sources.unfetched".to_string())]
	);
	// Once it is in the cache there is nothing to download.
	let cached = fixture.world.root.join("work/sources");
	std::fs::create_dir_all(&cached).unwrap();
	std::fs::write(cached.join(&sha), vec![0u8; 1234]).unwrap();
	let (code, data) = check(&fixture, &["--offline"]);
	assert_eq!(code, Some(0), "{data}");
	assert!(data["downloads"].as_array().unwrap().is_empty());
}

#[test]
fn the_licence_warnings_come_with_the_check_and_never_fail_it() {
	let fixture = Fixture::new();
	fixture.world.ok(&[
		"--dir",
		"sunset",
		"add",
		"file",
		fixture.world.iso.to_str().unwrap(),
		"Sunset/NOTES.TXT",
	]);
	fixture.lock();
	let (code, data) = check(&fixture, &[]);
	assert_eq!(code, Some(0), "{data}");
	let warnings = data["warnings"].as_array().unwrap();
	assert!(
		warnings.iter().any(|w| w["code"] == "WARN-UNDECLARED"),
		"{data}"
	);
}

#[test]
fn the_human_output_says_what_to_do() {
	let fixture = Fixture::new();
	std::fs::remove_file(&fixture.world.iso).unwrap();
	let output = fixture.run(&["check"]);
	assert_eq!(output.status.code(), Some(1));
	let text = String::from_utf8_lossy(&output.stdout);
	assert!(text.contains("PROBLEM"), "{text}");
	assert!(
		text.contains(
			"Choose your copy of the base disc on Start, or let Remix Builder download it."
		),
		"{text}"
	);
	assert!(text.contains("Not ready to build"), "{text}");
}
