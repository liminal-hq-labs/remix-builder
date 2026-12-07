// The command line as a process: the version handshake, the stubs, usage errors, the work folder and `doctor`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Ported from `engine/tests/test_cli.py` (the parser and `doctor` parts; the memory cap is in `memory.rs`).

mod common;

use common::{binary, engine, have_any_tool, have_tools, run};
use serde_json::Value;

const STUBS: [(&str, &str, &[&str]); 9] = [
	("probe", "WP-RMX-R3", &["probe", "a.iso", "--json"]),
	("schema", "WP-RMX-R3", &["schema", "--json"]),
	("explain", "WP-RMX-R3", &["explain", "--dir", "x", "--json"]),
	("lock", "WP-RMX-R3", &["lock", "--dir", "x"]),
	(
		"inventory",
		"WP-RMX-R4",
		&["inventory", "--kit", "k", "--out", "y"],
	),
	("kit", "WP-RMX-R4", &["kit", "--iso", "i", "--out", "y"]),
	(
		"remix-iso",
		"WP-RMX-R5",
		&["remix-iso", "--dir", "x", "--kit", "k", "--out", "y"],
	),
	(
		"remix-verify",
		"WP-RMX-R6",
		&[
			"remix-verify",
			"--dir",
			"x",
			"--kit",
			"k",
			"--build",
			"b",
			"--out",
			"y",
		],
	),
	(
		"remix-image",
		"WP-RMX-R7",
		&[
			"remix-image",
			"--dir",
			"x",
			"--kit",
			"k",
			"--build",
			"b",
			"--out",
			"y",
		],
	),
];

fn work() -> tempfile::TempDir {
	tempfile::tempdir().unwrap()
}

#[test]
fn every_stub_exits_1_naming_its_package() {
	let folder = work();
	for (name, package, args) in STUBS {
		let output = run(folder.path(), args);
		assert_eq!(output.status.code(), Some(1), "{name}");
		assert_eq!(
			String::from_utf8_lossy(&output.stderr),
			format!("remix-engine {name}: not built yet ({package})\n")
		);
		assert!(output.stdout.is_empty(), "{name}");
	}
}

#[test]
fn a_stub_does_not_need_a_usable_work_folder() {
	let folder = work();
	std::fs::create_dir(folder.path().join(".git")).unwrap();
	let output = run(&folder.path().join("inside"), &["schema", "--json"]);
	assert_eq!(output.status.code(), Some(1));
	assert!(String::from_utf8_lossy(&output.stderr).contains("not built yet"));
}

#[test]
fn help_lists_every_command() {
	let output = engine().arg("--help").output().unwrap();
	assert_eq!(output.status.code(), Some(0));
	let text = String::from_utf8_lossy(&output.stdout);
	for name in [
		"probe",
		"doctor",
		"schema",
		"explain",
		"lock",
		"inventory",
		"kit",
		"remix-iso",
		"remix-verify",
		"remix-image",
	] {
		assert!(text.contains(name), "{name}");
	}
}

#[test]
fn usage_errors_exit_2() {
	for args in [
		&[][..],
		&["nope"],
		&["probe"],
		&["probe", "a.iso", "--bogus"],
		&["doctor", "extra"],
		&["--memory-max", "0", "doctor"],
		&["--memory-max", "lots", "doctor"],
	] {
		let output = engine().args(args).output().unwrap();
		assert_eq!(output.status.code(), Some(2), "{args:?}");
		assert!(output.stdout.is_empty(), "{args:?}");
	}
}

#[test]
fn the_version_is_one_line_with_the_name_first() {
	let output = engine().arg("--version").output().unwrap();
	assert_eq!(output.status.code(), Some(0));
	let text = String::from_utf8(output.stdout).unwrap();
	assert_eq!(text, format!("{}\n", remix_engine::VERSION_LINE));
	assert!(text.starts_with("remix-engine 0.1.0 ("), "{text}");
	assert!(text.trim_end().ends_with(')'));
}

#[test]
fn the_work_folder_is_refused_inside_a_git_checkout_or_a_remix_folder() {
	let folder = work();
	let root = folder.path();
	std::fs::create_dir_all(root.join("repo/.git")).unwrap();
	std::fs::create_dir_all(root.join("remix/.remix")).unwrap();
	std::fs::write(root.join("remix/.remix/owned"), "").unwrap();
	for inside in [
		root.join("repo/work"),
		root.join("repo"),
		root.join("remix/work"),
	] {
		let output = run(&inside, &["doctor"]);
		assert_eq!(output.status.code(), Some(1), "{inside:?}");
		let text = String::from_utf8_lossy(&output.stderr);
		assert!(
			text.starts_with(
				"remix-engine doctor: the work folder must be outside any git checkout or remix folder ("
			),
			"{text}"
		);
		assert!(text.trim_end().ends_with("[folder.unsafe]"), "{text}");
	}
	// The environment variable is refused the same way.
	let output = engine()
		.env("REMIX_WORK", root.join("repo/work"))
		.arg("doctor")
		.output()
		.unwrap();
	assert_eq!(output.status.code(), Some(1));
}

#[test]
fn doctor_exits_1_and_names_what_a_build_needs_when_nothing_is_installed() {
	let folder = work();
	let empty = folder.path().join("empty");
	std::fs::create_dir(&empty).unwrap();
	let output = engine()
		.env("PATH", &empty)
		.arg("--work")
		.arg(folder.path().join("w"))
		.args(["doctor", "--json"])
		.output()
		.unwrap();
	assert_eq!(output.status.code(), Some(1));
	let document: Value = serde_json::from_slice(&output.stdout).unwrap();
	assert_eq!(document["schema"], 1);
	assert_eq!(document["engine"]["mode"], "binary");
	assert_eq!(document["engine"]["version"], "0.1.0");
	assert!(
		document["tools"]
			.as_array()
			.unwrap()
			.iter()
			.all(|tool| tool["ok"] == false && tool["path"].is_null() && tool["source"].is_null())
	);
	assert!(document["work"]["free_bytes"].as_u64().unwrap() > 0);
	assert!(
		String::from_utf8_lossy(&output.stderr)
			.contains("missing xorriso, gcab, cabextract, mkisofs or genisoimage")
	);
}

#[test]
fn doctor_finds_a_tool_by_its_environment_variable_and_says_so() {
	let folder = work();
	let empty = folder.path().join("empty");
	std::fs::create_dir(&empty).unwrap();
	let mut command = engine();
	command
		.env("PATH", &empty)
		.arg("--work")
		.arg(folder.path().join("w"))
		.args(["doctor", "--json"]);
	// Any file will do: the version stays unknown.
	for name in ["XORRISO", "GCAB", "CABEXTRACT", "MKISOFS"] {
		command.env(format!("REMIX_TOOL_{name}"), binary());
	}
	let output = command.output().unwrap();
	assert_eq!(
		output.status.code(),
		Some(0),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	let document: Value = serde_json::from_slice(&output.stdout).unwrap();
	let tools = document["tools"].as_array().unwrap();
	let xorriso = tools.iter().find(|tool| tool["name"] == "xorriso").unwrap();
	assert_eq!(
		(&xorriso["ok"], &xorriso["source"]),
		(&Value::Bool(true), &Value::String("env".into()))
	);
	assert_eq!(
		xorriso["path"].as_str().map(std::path::PathBuf::from),
		Some(binary())
	);
	assert!(tools.iter().find(|tool| tool["name"] == "zstd").unwrap()["ok"] == false);
}

#[test]
fn doctor_text_names_the_engine_and_every_tool() {
	let folder = work();
	let output = run(&folder.path().join("w"), &["doctor"]);
	let text = String::from_utf8_lossy(&output.stdout);
	// The host jobs run with `--nocapture`, so their logs hold what `doctor` says on each host.
	println!("{text}");
	assert!(
		text.starts_with(&format!("{:<18}0.1.0 (", "engine")),
		"{text}"
	);
	assert!(text.contains("running from a binary"));
	for name in [
		"xorriso",
		"mkisofs",
		"genisoimage",
		"gcab",
		"cabextract",
		"mcopy",
		"qemu-system-i386",
		"qemu-img",
		"zstd",
	] {
		assert!(text.contains(&format!("{name:<18}")), "{name}");
	}
	assert!(text.contains(&format!("{:<18}", "work folder")) && text.contains("GiB free"));
}

#[test]
fn doctor_on_a_host_with_the_tools_installed_exits_0() {
	let writer = if have_any_tool(&["mkisofs", "genisoimage"]) {
		"mkisofs"
	} else {
		"genisoimage"
	};
	if !have_tools(&["xorriso", "gcab", "cabextract"]) || !have_tools(&[writer]) {
		return;
	}
	let folder = work();
	let output = run(&folder.path().join("w"), &["doctor", "--json"]);
	assert_eq!(
		output.status.code(),
		Some(0),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	let document: Value = serde_json::from_slice(&output.stdout).unwrap();
	let xorriso = document["tools"]
		.as_array()
		.unwrap()
		.iter()
		.find(|tool| tool["name"] == "xorriso")
		.unwrap()
		.clone();
	assert!(xorriso["version"].is_string(), "{xorriso}");
}
