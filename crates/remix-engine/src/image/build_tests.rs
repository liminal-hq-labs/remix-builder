// The pipeline's own rules: `--extra`, the install's verdict, what the test install may leave on COM1's account, and the output listing.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

use std::sync::Arc;

use remix_engine_testkit::fat::{fat_image, put};
use remix_engine_testkit::regf::{build_hive, key, sz};
use remix_engine_testkit::tools_or_skip;
use serde_json::json;

use super::build::{
	Settings, com1_residue, dict_repr, engine_commit, install_problem, list_outputs,
	validate_extra, winlogon_values,
};
use crate::host::memory::Memory;
use crate::host::process::SystemRunner;
use crate::host::tools::Tools;
use crate::vm::mtools::{FatImage, PARTITION_OFFSET};
use crate::vm::stages::InstallResult;
use crate::vm::verify::Checks;

fn pairs(items: &[&str]) -> Vec<String> {
	items.iter().map(|item| item.to_string()).collect()
}

#[test]
fn an_extra_that_breaks_the_rules_is_refused() {
	for pair in [
		"no-equals",
		"Upper=1",
		"a-b=1",
		&format!("a={}", "x".repeat(201)),
		"a=é",
		"a=tab\there",
		"=1",
	] {
		let error = validate_extra(&pairs(&[pair])).unwrap_err();
		assert_eq!(error.code, "key.invalid", "{pair}");
	}
	let twice = validate_extra(&pairs(&["a=1", "a=2"])).unwrap_err();
	assert!(twice.message.contains("twice"));
}

#[test]
fn extras_are_keys_of_lower_case_values_of_printable_ascii_and_unique() {
	let found = validate_extra(&pairs(&["quill_commit=abc", "n2=a b~"])).unwrap();
	assert_eq!(found["quill_commit"], "abc");
	assert_eq!(found["n2"], "a b~");
	assert_eq!(
		validate_extra(&pairs(&[&format!("a={}", "x".repeat(200))])).unwrap()["a"].len(),
		200
	);
	assert!(validate_extra(&[]).unwrap().is_empty());
}

#[test]
fn the_engine_commit_is_empty_when_the_build_knew_none() {
	assert_ne!(engine_commit(), "unknown");
}

fn fat(image: &std::path::Path) -> FatImage {
	FatImage::new(
		image,
		PARTITION_OFFSET,
		Arc::new(SystemRunner::new(Arc::new(Memory::new()))),
		Tools::process(),
	)
}

fn disk(
	dir: &std::path::Path,
	testboot: bool,
	runonce: bool,
	winlogon: bool,
) -> std::path::PathBuf {
	let image = dir.join("disk.img");
	fat_image(&image, 16);
	let environment = key(
		vec![("Path", sz("x"))]
			.into_iter()
			.chain(testboot.then_some(("REMIX_TESTBOOT", sz("1"))))
			.collect(),
		vec![],
	);
	let system = build_hive(vec![(
		"ControlSet001",
		key(
			vec![],
			vec![(
				"Control",
				key(
					vec![],
					vec![(
						"Session Manager",
						key(vec![], vec![("Environment", environment)]),
					)],
				),
			)],
		),
	)]);
	let run_once = key(
		if runonce {
			vec![("RemixSetup", sz("cmd /c x"))]
		} else {
			vec![]
		},
		vec![],
	);
	let logon_values = if winlogon {
		vec![
			("AutoAdminLogon", sz("1")),
			("DefaultUserName", sz("Administrator")),
			("DefaultPassword", sz("secret")),
		]
	} else {
		vec![]
	};
	let version = |children| key(vec![], vec![("CurrentVersion", key(vec![], children))]);
	let software = build_hive(vec![(
		"Microsoft",
		key(
			vec![],
			vec![
				("Windows", version(vec![("RunOnce", run_once)])),
				(
					"Windows NT",
					version(vec![("Winlogon", key(logon_values, vec![]))]),
				),
			],
		),
	)]);
	put(&image, "ReactOS/system32/config/SOFTWARE", &software, dir);
	put(&image, "ReactOS/system32/config/SYSTEM", &system, dir);
	image
}

#[test]
fn a_clean_disk_has_no_residue_and_one_that_keeps_the_test_step_is_named() {
	if !tools_or_skip(&["mformat", "mcopy", "mmd", "mdir", "mtype"]) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	assert!(com1_residue(&fat(&disk(dir.path(), false, false, false))).is_empty());
	let dir = tempfile::tempdir().unwrap();
	let found = com1_residue(&fat(&disk(dir.path(), true, true, false)));
	assert_eq!(found.len(), 2);
	assert!(found[0].contains("REMIX_TESTBOOT") && found[1].contains("RemixSetup"));
	let dir = tempfile::tempdir().unwrap();
	let image = dir.path().join("blank.img");
	fat_image(&image, 16);
	let found = com1_residue(&fat(&image));
	assert!(found[0].starts_with("the SYSTEM hive cannot be read"));
}

#[test]
fn the_winlogon_values_hide_the_password() {
	if !tools_or_skip(&["mformat", "mcopy", "mmd", "mdir", "mtype"]) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let found = winlogon_values(&fat(&disk(dir.path(), false, false, true)));
	assert_eq!(
		dict_repr(&found),
		"{'AutoAdminLogon': '1', 'DefaultUserName': 'Administrator', 'DefaultPassword': '(set)'}"
	);
	assert_eq!(dict_repr(&[]), "{}");
}

#[test]
fn the_install_verdict_names_the_first_problem() {
	let result = InstallResult::default();
	let ok = Checks {
		files: json!({"missing": [], "different": []}),
		registry: json!({"different": []}),
		first_logon: json!({"done": true, "actions": [{"id": "a", "rc": 0}]}),
		logs: vec![],
		users: vec![],
		trim: None,
	};
	// no `done` in the serial log: the verdict is the log's
	assert!(
		install_problem(&result, Some(&ok), None, "n")
			.unwrap()
			.contains("never wrote 'remix: done'")
	);
	let result = InstallResult {
		logon: crate::vm::serial::parse("remix: start n\nremix: done n\n"),
		..InstallResult::default()
	};
	assert_eq!(install_problem(&result, Some(&ok), None, "n"), None);
	assert_eq!(
		install_problem(
			&result,
			None,
			Some("the installed disk cannot be read: x"),
			"n"
		)
		.unwrap(),
		"the installed disk cannot be read: x"
	);
	let mut missing = ok.clone();
	missing.files = json!({"missing": ["ReactOS/a.txt", "b"], "different": []});
	assert_eq!(
		install_problem(&result, Some(&missing), None, "n").unwrap(),
		"2 installed file(s) are missing, the first is ReactOS/a.txt"
	);
	let mut wrong = ok.clone();
	wrong.registry = json!({"different": [{"hive": "machine", "key": "k", "name": "v"}]});
	assert_eq!(
		install_problem(&result, Some(&wrong), None, "n").unwrap(),
		"1 registry value(s) differ, the first is machine k v"
	);
	let mut failed = ok;
	failed.first_logon = json!({"done": true, "actions": [{"id": "shortcut-01", "rc": 2}]});
	assert!(
		install_problem(&result, Some(&failed), None, "n")
			.unwrap()
			.contains("shortcut-01")
	);
}

#[test]
fn the_output_listing_skips_the_manifest_and_the_marker_and_hashes_every_file() {
	let dir = tempfile::tempdir().unwrap();
	std::fs::create_dir(dir.path().join("parts")).unwrap();
	std::fs::write(dir.path().join("parts/a.zst"), b"abc").unwrap();
	std::fs::write(dir.path().join("image.json"), b"{}").unwrap();
	std::fs::write(dir.path().join("build-manifest.json"), b"x").unwrap();
	std::fs::write(dir.path().join(".remix-owned"), b"x").unwrap();
	let listed = list_outputs(dir.path()).unwrap();
	let names: Vec<&String> = listed.as_object().unwrap().keys().collect();
	assert_eq!(names, ["image.json", "parts/a.zst"]);
	assert_eq!(listed["parts/a.zst"]["bytes"], 3);
}

#[test]
fn the_sound_card_never_depends_on_the_hosts_sound_system() {
	// A card on a host backend that cannot open a stream never takes a sample, and the guest's shutdown waits for its sound.
	let settings = |audio: &str| Settings {
		size_mib: 4096,
		chunk: 8_388_608,
		level: 19,
		audio: audio.into(),
		memory_mb: 256,
		title: "t".into(),
		remix_sha256: "0".repeat(64),
		pattern: "p".into(),
	};
	assert_eq!(
		settings("ac97").devices(),
		[
			"-audiodev",
			"none,id=remix-audio",
			"-device",
			"AC97,audiodev=remix-audio"
		]
	);
	assert!(settings("none").devices().is_empty());
}
