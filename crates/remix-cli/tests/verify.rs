// `remix verify`: the test boot of the last build.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix verify` against the fake engine. It runs on every host; the cancel test sends `remix` SIGTERM, which only Unix has.

/// `remix build` ends by renaming the stage folder to `out/`, and on Windows that rename is refused ("Access is denied", os error 5)
/// in CI. Until that is fixed in `remix-model`'s `StagedOut::promote`, a test that completes a build says so and stops there.
macro_rules! skip_on_windows {
	() => {
		if cfg!(windows) {
			println!("SKIPPED on Windows: promoting the stage folder to out/ is refused there (see docs/briefs/rust-engine/R2-DECISION-ROWS.md)");
			return;
		}
	};
}

mod common;
mod support;

#[cfg(unix)]
use std::io::{BufRead, BufReader};
#[cfg(unix)]
use std::process::Stdio;
#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
use nix::sys::signal::{Signal, kill};
#[cfg(unix)]
use nix::unistd::Pid;
use serde_json::{Value, json};
use support::{Fixture, error_codes, events, last, stage_ids};

fn verify(fixture: &Fixture) -> (Option<i32>, Vec<Value>) {
	let output = fixture.run(&["--json", "verify"]);
	(output.status.code(), events(&output.stdout))
}

fn built(fixture: &Fixture) {
	let output = fixture.run(&["--json", "build"]);
	assert_eq!(output.status.code(), Some(0));
}

fn receipt(fixture: &Fixture) -> Value {
	serde_json::from_slice(&std::fs::read(fixture.out().join("receipt.json")).unwrap()).unwrap()
}

#[test]
fn verify_needs_a_build_in_out() {
	let fixture = Fixture::new();
	let (code, events) = verify(&fixture);
	assert_eq!(code, Some(1));
	assert_eq!(error_codes(&events), ["build.none"]);
	assert_eq!(last(&events)["outcome"], "failed");
	assert!(!fixture.out().exists());
}

#[test]
fn a_passed_test_boot_moves_into_out_and_the_receipt_says_verified() {
	skip_on_windows!();
	let fixture = Fixture::new();
	built(&fixture);
	assert_eq!(receipt(&fixture)["outcome"], "built");
	let sums = std::fs::read(fixture.out().join("SHA256SUMS")).unwrap();
	let (code, events) = verify(&fixture);
	assert_eq!(code, Some(0), "{events:#?}");
	assert_eq!(
		stage_ids(&events),
		["preflight", "boot_install", "boot_logon"]
	);
	let numbers: Vec<(u64, u64)> = events
		.iter()
		.filter(|e| e["kind"] == "stage")
		.map(|e| (e["n"].as_u64().unwrap(), e["of"].as_u64().unwrap()))
		.collect();
	assert_eq!(numbers, [(1, 3), (2, 3), (3, 3)]);
	assert_eq!(last(&events)["outcome"], "verified");
	assert_eq!(last(&events)["receipt"], "out/receipt.json");
	assert!(fixture.out().join("test-boot/report.json").is_file());
	assert!(fixture.out().join("verify.log").is_file());
	let after = receipt(&fixture);
	assert_eq!(after["outcome"], "verified");
	let ids: Vec<&str> = after["stages"]
		.as_array()
		.unwrap()
		.iter()
		.map(|s| s["id"].as_str().unwrap())
		.collect();
	assert!(ids.ends_with(&["boot_install", "boot_logon"]), "{ids:?}");
	assert!(
		after["artefacts"]
			.as_array()
			.unwrap()
			.iter()
			.any(|a| a["kind_of"] == "screenshot"
				&& a["path"] == "test-boot/screenshots/desktop.png")
	);
	// The disc and its sums are as the build left them.
	assert_eq!(
		std::fs::read(fixture.out().join("SHA256SUMS")).unwrap(),
		sums
	);
	assert!(fixture.stages().is_empty());
	// A second test boot replaces the first one's folder whole.
	std::fs::write(fixture.out().join("test-boot/old.txt"), "old").unwrap();
	assert_eq!(verify(&fixture).0, Some(0));
	assert!(!fixture.out().join("test-boot/old.txt").exists());
}

#[test]
fn the_install_cd_is_made_by_the_engine_not_taken_from_out() {
	skip_on_windows!();
	let fixture = Fixture::new();
	built(&fixture);
	assert!(
		!support::listing(&fixture.out())
			.iter()
			.any(|n| n.contains("install-cd"))
	);
	fixture.write_scenario(json!({"commands": {"remix-verify": [
		{"op": "event", "event": {"kind": "stage", "id": "boot_install", "n": 1, "of": 2, "title": "Install"}},
		{"op": "done", "outcome": "verified"}
	]}}));
	assert_eq!(verify(&fixture).0, Some(0));
}

#[test]
fn a_boot_that_fails_keeps_its_evidence_and_the_receipt_says_failed() {
	skip_on_windows!();
	let fixture = Fixture::new();
	built(&fixture);
	fixture.write_scenario(json!({"commands": {"remix-verify": [
		{"op": "event", "event": {"kind": "stage", "id": "boot_install", "n": 1, "of": 2, "title": "Install"}},
		{"op": "write", "path": "screenshots/last.png", "text": "stuck"},
		{"op": "event", "event": {"kind": "error", "code": "boot.timeout", "message": "stuck", "detail": "no desktop", "subject": "boot_install"}},
		{"op": "done", "outcome": "failed"},
		{"op": "exit", "code": 1}
	]}}));
	let (code, events) = verify(&fixture);
	assert_eq!(code, Some(1));
	assert_eq!(error_codes(&events), ["boot.timeout"]);
	assert_eq!(receipt(&fixture)["outcome"], "failed");
	assert!(
		fixture
			.out()
			.join("test-boot/screenshots/last.png")
			.is_file()
	);
	// The disc is still there.
	assert!(fixture.out().join("sunset.iso").is_file());
}

#[test]
fn an_engine_that_dies_leaves_the_build_and_its_receipt_alone() {
	skip_on_windows!();
	let fixture = Fixture::new();
	built(&fixture);
	let before = std::fs::read(fixture.out().join("receipt.json")).unwrap();
	fixture.write_scenario(json!({"commands": {"remix-verify": [{"op": "exit", "code": 1}]}}));
	let (code, events) = verify(&fixture);
	assert_eq!(code, Some(1));
	assert_eq!(error_codes(&events), ["engine.failed"]);
	assert_eq!(
		std::fs::read(fixture.out().join("receipt.json")).unwrap(),
		before
	);
	assert!(!fixture.out().join("test-boot").exists());
}

#[test]
fn no_kvm_stops_verify_before_the_engine_runs() {
	skip_on_windows!();
	let fixture = Fixture::new();
	built(&fixture);
	fixture.write_scenario(json!({"doctor": {"kvm": false}}));
	let (code, events) = verify(&fixture);
	assert_eq!(code, Some(3));
	assert_eq!(error_codes(&events), ["kvm.absent"]);
}

#[cfg(unix)]
#[test]
fn a_cancelled_verify_is_130_and_leaves_out_alone() {
	let fixture = Fixture::new();
	built(&fixture);
	let before = std::fs::read(fixture.out().join("receipt.json")).unwrap();
	let ready = fixture.world.root.join("ready");
	fixture.write_scenario(json!({"commands": {"remix-verify": [
		{"op": "term", "mode": "honour"},
		{"op": "event", "event": {"kind": "stage", "id": "boot_install", "n": 1, "of": 2, "title": "Install"}},
		{"op": "touch", "path": ready},
		{"op": "sleep", "seconds": 30}
	]}}));
	let mut remix = fixture
		.remix()
		.args(["verify", "--events"])
		.stdout(Stdio::piped())
		.stderr(Stdio::null())
		.spawn()
		.unwrap();
	let stdout = remix.stdout.take().unwrap();
	let reader = std::thread::spawn(move || {
		BufReader::new(stdout)
			.lines()
			.map(|l| l.unwrap())
			.collect::<Vec<_>>()
	});
	assert!(support::wait_until(Duration::from_secs(20), || ready.exists()));
	kill(Pid::from_raw(remix.id() as i32), Signal::SIGTERM).unwrap();
	assert_eq!(remix.wait().unwrap().code(), Some(130));
	let lines = reader.join().unwrap();
	let events: Vec<Value> = lines
		.iter()
		.map(|l| serde_json::from_str(l).unwrap())
		.collect();
	assert_eq!(last(&events)["outcome"], "cancelled");
	assert_eq!(
		std::fs::read(fixture.out().join("receipt.json")).unwrap(),
		before
	);
	assert!(!fixture.out().join("test-boot").exists());
}
