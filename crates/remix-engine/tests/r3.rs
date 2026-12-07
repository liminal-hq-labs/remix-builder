// The commands WP-RMX-R3 builds, as processes: `probe` on the synthetic disc, `schema`, `explain` and `lock`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Ported from `test_probe.py`, `test_recipe_schema.py`, `test_recipe_lock.py` (the command parts) and `test_pattern_quill.py`.

mod common;
mod r3_common;

use std::path::Path;

use common::run;
use r3_common::{PUBLISHER, Tree, copy_tree, disc_tools, fixtures, repo, synthetic_disc};
use serde_json::{Value, json};

fn work() -> tempfile::TempDir {
	tempfile::tempdir().unwrap()
}

fn stdout(output: &std::process::Output) -> String {
	String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &std::process::Output) -> String {
	String::from_utf8_lossy(&output.stderr).into_owned()
}

fn probe_json(folder: &Path, iso: &Path) -> Value {
	let output = run(
		&folder.join("work"),
		&["probe", iso.to_str().unwrap(), "--json"],
	);
	assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
	serde_json::from_str(&stdout(&output)).unwrap()
}

#[test]
fn the_synthetic_disc_is_a_fork_disc_with_only_two_themes() {
	if !disc_tools() {
		return;
	}
	let folder = work();
	let iso = synthetic_disc(folder.path(), "fork", &Tree::default(), PUBLISHER);
	let document = probe_json(folder.path(), &iso);
	assert_eq!(document["kind"], "afterglow-fork");
	assert!(
		!document["features"]
			.as_array()
			.unwrap()
			.contains(&json!("themes-10"))
	);
	assert_eq!(document["features"], json!([]));
	assert_eq!(document["iso"]["volume"], "Afterglow");
	assert_eq!(document["iso"]["publisher"], PUBLISHER);
	assert_eq!(
		document["iso"]["size"],
		std::fs::metadata(&iso).unwrap().len()
	);
	assert_eq!(
		document["iso"]["sha256"],
		remix_engine::core::hashing::sha256_file(&iso).unwrap()
	);
	assert_eq!(
		document["boot"],
		json!({"platform": "x86", "image": "loader/isoboot.bin", "load_size": 4, "emulation": "none", "hybrid_mbr": true})
	);
	assert_eq!(
		document["setup"],
		json!({"cabinets": ["reactos.cab"], "hive_infs": ["caroots.inf", "registry.inf"], "unattended": false})
	);
	assert_eq!(document["files"], 15); // the fixture's 14 files and the cabinet the test makes; the boot catalogue is hidden
}

#[test]
fn a_tree_with_the_old_pipelines_cabinet_is_an_rl_disc() {
	if !disc_tools() {
		return;
	}
	let folder = work();
	let spec = Tree {
		rl: true,
		..Tree::default()
	};
	let iso = synthetic_disc(folder.path(), "rl", &spec, PUBLISHER);
	assert_eq!(probe_json(folder.path(), &iso)["kind"], "rl-disc");
}

#[test]
fn a_disc_without_the_forks_marks_is_unknown() {
	if !disc_tools() {
		return;
	}
	let folder = work();
	let spec = Tree {
		drop: &["README-AFTERGLOW.txt"],
		..Tree::default()
	};
	let iso = synthetic_disc(folder.path(), "other", &spec, PUBLISHER);
	assert_eq!(probe_json(folder.path(), &iso)["kind"], "unknown");
	let iso = synthetic_disc(folder.path(), "other2", &Tree::default(), "Someone else");
	assert_eq!(probe_json(folder.path(), &iso)["kind"], "unknown");
}

#[test]
fn a_text_file_and_a_missing_file_are_base_missing() {
	let folder = work();
	let text = folder.path().join("notes.txt");
	std::fs::write(&text, "not a disc").unwrap();
	for path in [
		text,
		folder.path().join("gone.iso"),
		folder.path().to_path_buf(),
	] {
		let output = run(
			&folder.path().join("work"),
			&["probe", path.to_str().unwrap()],
		);
		assert_eq!(output.status.code(), Some(1));
		assert!(
			stderr(&output).contains("[base.missing]"),
			"{}",
			stderr(&output)
		);
	}
}

#[test]
fn the_command_prints_canonical_json_and_exits_1_for_a_text_file() {
	if !disc_tools() {
		return;
	}
	let folder = work();
	let iso = synthetic_disc(folder.path(), "fork", &Tree::default(), PUBLISHER);
	let output = run(
		&folder.path().join("work"),
		&["probe", iso.to_str().unwrap(), "--json"],
	);
	assert_eq!(output.status.code(), Some(0));
	let out = stdout(&output);
	assert!(out.ends_with("}\n"));
	assert_eq!(
		serde_json::from_str::<Value>(&out).unwrap()["kind"],
		"afterglow-fork"
	);
	let output = run(
		&folder.path().join("work"),
		&["probe", iso.to_str().unwrap()],
	);
	assert_eq!(output.status.code(), Some(0));
	assert!(stdout(&output).contains("afterglow-fork"));
	assert!(
		stdout(&output)
			.contains("  boot      x86 loader/isoboot.bin (load size 4, emulation none)")
	);
}

#[test]
#[ignore = "needs the proxy disc (REMIX_PROXY_ISO)"]
fn the_proxy_disc_is_a_fork_disc_with_its_features() {
	let Some(iso) = std::env::var_os("REMIX_PROXY_ISO") else {
		panic!("REMIX_PROXY_ISO names the proxy disc");
	};
	let folder = work();
	let document = probe_json(folder.path(), Path::new(&iso));
	assert_eq!(document["kind"], "afterglow-fork");
	assert!(document["iso"]["size"].as_u64().unwrap() > 400_000_000);
	assert_eq!(document["boot"]["hybrid_mbr"], true);
	assert_eq!(document["setup"]["cabinets"], json!(["reactos.cab"]));
	let features: Vec<&str> = document["features"]
		.as_array()
		.unwrap()
		.iter()
		.filter_map(Value::as_str)
		.collect();
	for wanted in ["savers", "themes-10", "typography", "ui-font"] {
		assert!(features.contains(&wanted), "{wanted} in {features:?}");
	}
}

#[test]
fn the_committed_schema_equals_the_command_output() {
	let folder = work();
	let output = run(&folder.path().join("work"), &["schema", "--json"]);
	assert_eq!(output.status.code(), Some(0));
	assert_eq!(
		output.stdout,
		std::fs::read(repo().join("engine/schema/recipe-schema.json")).unwrap()
	);
}

#[test]
fn the_schema_command_is_fast() {
	let folder = work();
	let started = std::time::Instant::now();
	run(&folder.path().join("work"), &["schema", "--json"]);
	// A debug build and a busy host: the budget is 20 ms for the release build, `remix` waits on it.
	assert!(started.elapsed().as_secs_f64() < 1.0);
}

#[test]
fn the_schema_command_prints_a_summary_without_json() {
	let folder = work();
	let output = run(&folder.path().join("work"), &["schema"]);
	assert_eq!(output.status.code(), Some(0));
	let out = stdout(&output);
	assert!(
		out.contains("appearance.scheme: enum (default 'dusk')"),
		"{out}"
	);
	assert!(out.contains("shortcuts: array of tables"));
	assert!(out.contains("desktop.remove_links: list (default [])"));
}

fn sunset(folder: &Path) -> std::path::PathBuf {
	let remix = folder.join("sunset");
	copy_tree(&fixtures().join("remixes/sunset"), &remix);
	remix
}

fn explain(folder: &Path, args: &[&str]) -> std::process::Output {
	let mut argv = vec!["explain"];
	argv.extend_from_slice(args);
	run(&folder.join("work"), &argv)
}

#[test]
fn explain_the_sunset_fixture_as_json() {
	let folder = work();
	let remix = sunset(folder.path());
	let kit = fixtures().join("kit-min");
	let output = explain(
		folder.path(),
		&[
			"--dir",
			remix.to_str().unwrap(),
			"--kit",
			kit.to_str().unwrap(),
			"--json",
		],
	);
	let text = stdout(&output);
	let document: Value = serde_json::from_str(&text).unwrap();
	assert_eq!(output.status.code(), Some(0));
	assert_eq!(stderr(&output), "");
	assert_eq!(text, remix_engine::core::canonical::dumps(&document, false));
	let mut keys: Vec<&String> = document.as_object().unwrap().keys().collect();
	keys.sort();
	assert_eq!(
		keys,
		[
			"changes",
			"refused",
			"resolved",
			"schema",
			"unchecked_needs"
		]
	);
	assert_eq!(document["resolved"]["appearance"]["scheme"], "ember");
	assert_eq!(document["resolved"]["remix"]["target"], "iso");
	assert_eq!(document["refused"], json!([]));
	assert_eq!(document["unchecked_needs"], json!([]));
	let scheme = document["changes"]
		.as_array()
		.unwrap()
		.iter()
		.find(|change| change["key"] == "appearance.scheme")
		.unwrap();
	assert_eq!(
		*scheme,
		json!({
			"key": "appearance.scheme",
			"value": "ember",
			"words": "Setup and the live disc start in the Ember palette, dark mode, with its wallpaper",
			"where": "i386/unattend.inf [Shell]",
		})
	);
	let wheres: Vec<&str> = document["changes"]
		.as_array()
		.unwrap()
		.iter()
		.filter_map(|change| change["where"].as_str())
		.collect();
	for wanted in [
		"i386/remixreg.inf",
		"i386/unattend.inf [Shell]",
		"remix.cab",
		"first logon",
		"freeldr.ini",
	] {
		assert!(wheres.contains(&wanted), "{wanted}");
	}
}

fn plain_remix(folder: &Path, extra: &str) -> std::path::PathBuf {
	let remix = folder.join("plain");
	std::fs::create_dir_all(remix.join(".remix")).unwrap();
	std::fs::write(remix.join(".remix/owned"), "owned\n").unwrap();
	std::fs::write(
		remix.join("remix.toml"),
		format!(
			"[recipe]\nextends = \"base:afterglow\"\n[base]\nkind = \"afterglow-fork\"\niso_sha256 = \"832958e5f0b917b63de18b9d5f959289258383d7228111bced09c40b7080bdde\"\n[remix]\ntitle = \"Test\"\n{extra}"
		),
	)
	.unwrap();
	remix
}

#[test]
fn explain_names_a_key_at_its_default_nowhere() {
	let folder = work();
	let remix = plain_remix(folder.path(), "[appearance]\nscheme = \"dusk\"\n");
	let output = explain(folder.path(), &["--dir", remix.to_str().unwrap()]);
	let out = stdout(&output);
	assert_eq!(output.status.code(), Some(0));
	assert!(
		!out.contains("appearance.scheme") && out.contains("remix.title"),
		"{out}"
	);
}

#[test]
fn explain_reports_refused_keys_and_unchecked_needs() {
	let folder = work();
	let remix = plain_remix(
		folder.path(),
		"[welcome]\ntour = \"menu\"\n[trim]\nextra = \"x\"\n[desktop]\nicon_size = 99\n",
	);
	let output = explain(folder.path(), &["--dir", remix.to_str().unwrap(), "--json"]);
	let document: Value = serde_json::from_str(&stdout(&output)).unwrap();
	assert_eq!(output.status.code(), Some(0));
	assert!(stderr(&output).contains("2 key(s) refused"));
	let keys: Vec<&str> = document["refused"]
		.as_array()
		.unwrap()
		.iter()
		.filter_map(|item| item["key"].as_str())
		.collect();
	assert_eq!(keys, ["desktop.icon_size", "trim.extra"]);
	assert_eq!(
		document["refused"][1],
		json!({
			"key": "trim.extra",
			"code": "key.unsupported",
			"message": "Use trim.files, which names installed paths (each one a file Setup installs from reactos.inf), or a trim.remove group",
		})
	);
	assert_eq!(
		document["unchecked_needs"],
		json!([{"key": "welcome.tour", "needs": ["porchlight"]}])
	);
	let output = explain(folder.path(), &["--dir", remix.to_str().unwrap()]);
	let text = stdout(&output);
	assert!(text.contains("Refused:") && text.contains("trim.extra [key.unsupported]"));
	assert!(text.contains("Not checked, no kit given: welcome.tour"));
}

#[test]
fn explain_says_test_boot_only() {
	let folder = work();
	let remix = plain_remix(folder.path(), "[install]\ncomputer_name = \"TEST\"\n");
	let kit = fixtures().join("kit-min");
	let output = explain(
		folder.path(),
		&[
			"--dir",
			remix.to_str().unwrap(),
			"--kit",
			kit.to_str().unwrap(),
		],
	);
	let text = stdout(&output);
	assert_eq!(output.status.code(), Some(0));
	assert!(text.contains("Test boot only") && text.contains("test install CD"));
}

#[test]
fn explain_a_missing_remix_exits_1() {
	let folder = work();
	let nowhere = folder.path().join("nowhere");
	let output = explain(folder.path(), &["--dir", nowhere.to_str().unwrap()]);
	assert_eq!(output.status.code(), Some(1));
	assert!(stderr(&output).contains("[file.missing]"));
}

#[test]
fn the_commands_need_a_dir() {
	let folder = work();
	for command in ["explain", "lock"] {
		let output = run(&folder.path().join("work"), &[command]);
		assert_eq!(output.status.code(), Some(2), "{command}");
	}
}

#[test]
fn the_lock_command_writes_and_checks() {
	let folder = work();
	let remix = sunset(folder.path());
	let kit = fixtures().join("kit-min");
	let argv = |check: bool| -> Vec<String> {
		let mut argv: Vec<String> = [
			"lock",
			"--dir",
			remix.to_str().unwrap(),
			"--kit",
			kit.to_str().unwrap(),
		]
		.map(String::from)
		.to_vec();
		if check {
			argv.push("--check".into());
		}
		argv
	};
	let go = |check: bool| {
		let owned = argv(check);
		let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
		run(&folder.path().join("work"), &refs)
	};
	assert_eq!(go(false).status.code(), Some(0));
	assert!(remix.join("remix.lock.json").is_file());
	assert_eq!(go(true).status.code(), Some(0));
	std::fs::write(remix.join("reg/quill-errors.reg"), b"changed").unwrap();
	let output = go(true);
	assert_eq!(output.status.code(), Some(1));
	let err = stderr(&output);
	assert!(
		err.contains("drifted")
			&& err.contains("reg_files[reg/quill-errors.reg].sha256")
			&& err.contains("[lock.drift]"),
		"{err}"
	);
}

/// What `remix init --pattern quill-tryme` makes: the recipe without `[pattern]`, the disc sum and the placeholder files.
fn quill(folder: &Path) -> std::path::PathBuf {
	let remix = folder.join("quill");
	copy_tree(&repo().join("patterns/quill-tryme"), &remix);
	std::fs::create_dir_all(remix.join(".remix")).unwrap();
	std::fs::write(remix.join(".remix/owned"), "owned\n").unwrap();
	let text = std::fs::read_to_string(repo().join("patterns/quill-tryme.toml")).unwrap();
	let mut lines: Vec<&str> = text.split('\n').collect();
	let start = lines.iter().position(|line| *line == "[pattern]").unwrap();
	let end = start
		+ lines[start..]
			.iter()
			.position(|line| line.is_empty())
			.unwrap();
	lines.drain(start..=end);
	let text = lines.join("\n").replace(
		"kind = \"afterglow-fork\"",
		"kind = \"afterglow-fork\"\niso_sha256 = \"832958e5f0b917b63de18b9d5f959289258383d7228111bced09c40b7080bdde\"",
	);
	std::fs::write(remix.join("remix.toml"), text).unwrap();
	remix
}

fn kit_with(folder: &Path, name: &str, without: &[&str]) -> std::path::PathBuf {
	let kit = folder.join(name);
	copy_tree(&fixtures().join("kit-min"), &kit);
	let all = [
		"optional-droid",
		"optional-gecko",
		"optional-winevdm",
		"porchlight",
		"savers",
		"themes-10",
		"typography",
		"ui-font",
	];
	let mut info: Value =
		serde_json::from_slice(&std::fs::read(kit.join("kit.json")).unwrap()).unwrap();
	info["features"] = json!(
		all.iter()
			.filter(|name| !without.contains(name))
			.collect::<Vec<_>>()
	);
	std::fs::write(
		kit.join("kit.json"),
		remix_engine::core::canonical::dumps(&info, false),
	)
	.unwrap();
	kit
}

#[test]
fn it_resolves_with_the_tour_only_refused_on_a_kit_without_porchlight() {
	let folder = work();
	let remix = quill(folder.path());
	let kit = kit_with(folder.path(), "kit", &["porchlight"]);
	let output = explain(
		folder.path(),
		&[
			"--dir",
			remix.to_str().unwrap(),
			"--kit",
			kit.to_str().unwrap(),
			"--json",
		],
	);
	let document: Value = serde_json::from_str(&stdout(&output)).unwrap();
	let keys: Vec<&str> = document["refused"]
		.as_array()
		.unwrap()
		.iter()
		.filter_map(|item| item["key"].as_str())
		.collect();
	assert_eq!(keys, ["welcome.tour"]);
}

#[test]
fn it_resolves_cleanly_and_its_keys_reach_the_lock() {
	let folder = work();
	let remix = quill(folder.path());
	let kit = kit_with(folder.path(), "kit", &[]);
	let output = run(
		&folder.path().join("work"),
		&[
			"lock",
			"--dir",
			remix.to_str().unwrap(),
			"--kit",
			kit.to_str().unwrap(),
		],
	);
	assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
	let lock: Value =
		serde_json::from_slice(&std::fs::read(remix.join("remix.lock.json")).unwrap()).unwrap();
	assert_eq!(lock["keys"]["remix.target"], "v86");
	assert_eq!(lock["keys"]["remix.distribution"], "public");
	assert_eq!(lock["keys"]["mouse.linear"], true);
	assert_eq!(lock["keys"]["desktop.hide_icons"], true);
	assert_eq!(lock["keys"]["wallpapers.default"], "Quill Afterglow");
	let ids: Vec<&str> = lock["components"]
		.as_array()
		.unwrap()
		.iter()
		.filter_map(|item| item["id"].as_str())
		.collect();
	assert_eq!(ids, ["quill", "v86-host-link", "ghostwriter"]);
	assert_eq!(lock["files"].as_array().unwrap().len(), 19);
	let regs: Vec<&str> = lock["reg_files"]
		.as_array()
		.unwrap()
		.iter()
		.filter_map(|item| item["source"].as_str())
		.collect();
	assert_eq!(regs[0], "reg/quill-errors.reg");
	assert_eq!(regs[regs.len() - 1], "reg/quill-state-size-logon.reg");
	assert_eq!(
		lock["keys"]["desktop.remove_links"],
		json!(["Afterglow Read Me", "Command Prompt", "Install ReactOS"])
	);
	let output = explain(
		folder.path(),
		&[
			"--dir",
			remix.to_str().unwrap(),
			"--kit",
			kit.to_str().unwrap(),
			"--json",
		],
	);
	let document: Value = serde_json::from_str(&stdout(&output)).unwrap();
	assert_eq!(document["refused"], json!([]));
	assert_eq!(
		document["resolved"]["registry"]["logon_files"],
		json!(["reg/quill-state-size-logon.reg"])
	);
	let startup: Vec<&str> = document["resolved"]["startup"]
		.as_array()
		.unwrap()
		.iter()
		.filter_map(|row| row["name"].as_str())
		.collect();
	assert_eq!(startup, ["Quill", "HostLink", "HostLinkTray"]);
	assert_eq!(document["resolved"]["image"]["size_mib"], 4096);
	assert_eq!(document["resolved"]["image"]["audio"], "ac97");
	let shortcuts: Vec<&str> = document["resolved"]["shortcuts"]
		.as_array()
		.unwrap()
		.iter()
		.filter_map(|row| row["name"].as_str())
		.collect();
	assert_eq!(shortcuts, ["Quill", "Quill (Windows 3.x, slow)"]);
	assert_eq!(
		document["resolved"]["startup"][0]["command"],
		"\"C:\\Quill\\QUILL32.EXE\" \"C:\\Quill\\DEMO.QLD\""
	);
}
