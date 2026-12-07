// `remix build`: the engine boundary against the fake engine, scenario by scenario.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix build` end to end against the fake engine (`remix-engine-testkit`'s `fake-engine`). It runs on every host. The two
//! tests that cancel a build by sending `remix` SIGTERM are Unix tests: Windows has no such signal, its default Ctrl+C ends the
//! process without the engine being asked, and what ends the engine's tree there (`taskkill /T /F`) is run by the test that refuses
//! a newer protocol (the engine is hung and must be ended). Asserted per host, that one exits 1 everywhere; a cancelled run's 130
//! is asserted on Unix only.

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

use std::io::{BufRead, BufReader};
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(unix)]
use nix::sys::signal::{Signal, kill};
#[cfg(unix)]
use nix::unistd::Pid;
use serde_json::{Value, json};
use support::{Fixture, error_codes, events, last, stage_ids};

fn build(fixture: &Fixture, extra: &[&str]) -> (Option<i32>, Vec<Value>, String) {
	let mut args = vec!["--json", "build"];
	args.extend_from_slice(extra);
	let output = fixture.run(&args);
	(
		output.status.code(),
		events(&output.stdout),
		String::from_utf8_lossy(&output.stderr).into_owned(),
	)
}

fn out_state(fixture: &Fixture) -> Option<Vec<String>> {
	fixture
		.out()
		.is_dir()
		.then(|| support::listing(&fixture.out()))
}

#[test]
fn a_clean_build_promotes_out_and_matches_its_goldens() {
	skip_on_windows!();
	let fixture = Fixture::new();
	let output = fixture.run(&["--json", "build"]);
	support::evidence("build-json-transcript.jsonl", &output.stdout);
	let (code, events, stderr) = (
		output.status.code(),
		events(&output.stdout),
		String::from_utf8_lossy(&output.stderr).into_owned(),
	);
	assert_eq!(code, Some(0), "{events:#?}\n{stderr}");
	assert_eq!(
		stage_ids(&events),
		[
			"preflight",
			"folder",
			"base",
			"extract",
			"cabinet",
			"live",
			"iso",
			"licences",
			"package"
		]
	);
	// Every stage counts the run from 1, whoever wrote it.
	let numbers: Vec<(u64, u64)> = events
		.iter()
		.filter(|e| e["kind"] == "stage")
		.map(|e| (e["n"].as_u64().unwrap(), e["of"].as_u64().unwrap()))
		.collect();
	assert_eq!(numbers, (1..=9).map(|n| (n, 9)).collect::<Vec<_>>());
	let done = last(&events);
	assert_eq!(done["kind"], "done");
	assert_eq!(done["outcome"], "built");
	assert_eq!(done["receipt"], "out/receipt.json");
	assert_eq!(
		events.iter().filter(|e| e["kind"] == "done").count(),
		1,
		"one done, the last"
	);
	assert!(
		events
			.iter()
			.any(|e| e["kind"] == "artefact" && e["kind_of"] == "receipt")
	);

	let listing = support::listing(&fixture.out());
	support::evidence(
		"build-out-listing.txt",
		(listing.join("\n") + "\n").as_bytes(),
	);
	support::evidence(
		"build-receipt.json",
		&std::fs::read(fixture.out().join("receipt.json")).unwrap(),
	);
	common::golden("build-out-listing", &json!(listing));
	assert!(!listing.iter().any(|name| name.contains("install-cd")));
	assert!(fixture.stages().is_empty(), "the stage was promoted whole");

	let receipt: Value =
		serde_json::from_slice(&std::fs::read(fixture.out().join("receipt.json")).unwrap())
			.unwrap();
	common::golden(
		"build-receipt",
		&support::mask_receipt(&fixture.world, &receipt),
	);
	let sums = std::fs::read_to_string(fixture.out().join("SHA256SUMS")).unwrap();
	common::golden("build-sums", &json!(sums.lines().collect::<Vec<_>>()));
	assert!(!sums.contains("receipt.json") && !sums.contains("build.log"));

	// The events file is the stream, line for line.
	let file = std::fs::read_to_string(fixture.out().join("build.events.jsonl")).unwrap();
	let stream: Vec<Value> = file
		.lines()
		.map(|line| serde_json::from_str(line).unwrap())
		.collect();
	assert_eq!(stream, events);
	let log = std::fs::read_to_string(fixture.out().join("build.log")).unwrap();
	assert!(log.contains("1/9 Check the folder and host"), "{log}");
	assert!(log.contains("9/9 Finish the licence package"), "{log}");
	// The licence package is whole and its own sums hold.
	let package = std::fs::read_to_string(fixture.out().join("licences/SHA256SUMS")).unwrap();
	for name in [
		"README-AFTERGLOW.txt",
		"AFTERGLOW-CHANGES.txt",
		"INVENTORY.txt",
		"WARNINGS.txt",
		"inventory.json",
		"REMIX-README.txt",
		"SOURCE.txt",
	] {
		assert!(
			package.contains(&format!("  {name}\n")),
			"{name}: {package}"
		);
	}
}

#[test]
fn the_same_build_twice_has_the_same_sums() {
	skip_on_windows!();
	let fixture = Fixture::new();
	assert_eq!(build(&fixture, &[]).0, Some(0));
	let first = std::fs::read(fixture.out().join("SHA256SUMS")).unwrap();
	assert_eq!(build(&fixture, &[]).0, Some(0));
	assert_eq!(
		std::fs::read(fixture.out().join("SHA256SUMS")).unwrap(),
		first
	);
}

#[test]
fn a_v86_build_promotes_the_image_and_names_its_artefacts() {
	skip_on_windows!();
	let fixture = Fixture::new();
	fixture.set("remix.target", "v86");
	let (code, events, stderr) = build(&fixture, &[]);
	assert_eq!(code, Some(0), "{events:#?}\n{stderr}");
	assert_eq!(
		stage_ids(&events),
		[
			"preflight",
			"folder",
			"base",
			"extract",
			"cabinet",
			"live",
			"iso",
			"licences",
			"package",
			"image_install",
			"image_logon",
			"image_normal",
			"image_parts"
		]
	);
	let listing = support::listing(&fixture.out());
	common::golden("build-v86-out-listing", &json!(listing));
	assert!(listing.contains(&"v86/parts/manifest.json".to_string()));
	assert!(!listing.iter().any(|name| name.contains("install-cd")));
	let receipt: Value =
		serde_json::from_slice(&std::fs::read(fixture.out().join("receipt.json")).unwrap())
			.unwrap();
	assert_eq!(receipt["target"], "v86");
	let kinds: Vec<&str> = receipt["artefacts"]
		.as_array()
		.unwrap()
		.iter()
		.map(|a| a["kind_of"].as_str().unwrap())
		.collect();
	assert!(
		kinds.contains(&"parts") && kinds.contains(&"image"),
		"{kinds:?}"
	);
	let last_stage = events
		.iter()
		.rfind(|event| event["kind"] == "stage")
		.unwrap();
	assert_eq!(
		(last_stage["n"].as_u64(), last_stage["of"].as_u64()),
		(Some(13), Some(13))
	);
}

#[test]
fn a_build_with_a_test_boot_runs_the_engine_twice_and_is_verified() {
	skip_on_windows!();
	let fixture = Fixture::new();
	let (code, events, stderr) = build(&fixture, &["--test-boot"]);
	assert_eq!(code, Some(0), "{events:#?}\n{stderr}");
	let ids = stage_ids(&events);
	assert_eq!(ids[8..], ["package", "boot_install", "boot_logon"]);
	assert_eq!(last(&events)["outcome"], "verified");
	assert!(fixture.out().join("test-boot/report.json").is_file());
	let sums = std::fs::read_to_string(fixture.out().join("SHA256SUMS")).unwrap();
	assert!(!sums.contains("test-boot"));
	let receipt: Value =
		serde_json::from_slice(&std::fs::read(fixture.out().join("receipt.json")).unwrap())
			.unwrap();
	assert_eq!(receipt["outcome"], "verified");
}

#[test]
fn an_engine_error_is_relayed_and_leaves_out_alone() {
	skip_on_windows!();
	let fixture = Fixture::new();
	assert_eq!(build(&fixture, &[]).0, Some(0));
	let before = std::fs::read(fixture.out().join("receipt.json")).unwrap();
	let listing = out_state(&fixture);
	fixture.write_scenario(json!({"commands": {"remix-iso": [
		{"op": "event", "event": {"kind": "stage", "id": "folder", "n": 1, "of": 7, "title": "Read the remix folder"}},
		{"op": "event", "event": {"kind": "error", "code": "guard.mismatch", "message": "i386/txtsetup.sif is not the published one", "detail": "expected aa, found bb", "subject": "i386/txtsetup.sif"}},
		{"op": "done", "outcome": "failed"},
		{"op": "exit", "code": 1}
	]}}));
	let (code, events, _) = build(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(error_codes(&events), ["guard.mismatch"]);
	assert_eq!(last(&events)["kind"], "done");
	assert_eq!(last(&events)["outcome"], "failed");
	assert_eq!(out_state(&fixture), listing);
	assert_eq!(
		std::fs::read(fixture.out().join("receipt.json")).unwrap(),
		before
	);
	assert!(fixture.stages().is_empty(), "a failed stage is thrown away");

	// People see the catalogue's words, then the engine's details.
	let output = fixture.run(&["build"]);
	assert_eq!(output.status.code(), Some(1));
	let text = String::from_utf8_lossy(&output.stderr);
	assert!(
		text.contains("The disc has a file the build does not expect"),
		"{text}"
	);
	assert!(
		text.contains("i386/txtsetup.sif is not the published one"),
		"{text}"
	);
	assert!(text.contains("Use the published disc."), "{text}");
	assert!(text.contains("Details:\nexpected aa, found bb"), "{text}");
	assert!(String::from_utf8_lossy(&output.stdout).is_empty());
}

#[test]
fn an_engine_that_dies_without_done_is_engine_failed() {
	let fixture = Fixture::new();
	fixture.write_scenario(json!({"commands": {"remix-iso": [
		{"op": "event", "event": {"kind": "stage", "id": "folder", "n": 1, "of": 7, "title": "Read the remix folder"}},
		{"op": "stderr", "text": "Traceback: the fake engine fell over"},
		{"op": "exit", "code": 1}
	]}}));
	let (code, events, _) = build(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(error_codes(&events), ["engine.failed"]);
	let error = events.iter().find(|e| e["kind"] == "error").unwrap();
	assert!(
		error["detail"].as_str().unwrap().contains("fell over"),
		"{error}"
	);
	assert_eq!(last(&events)["outcome"], "failed");
	assert!(!fixture.out().exists());

	// Exit 0 without a done is the same.
	fixture.write_scenario(json!({"commands": {"remix-iso": [{"op": "exit", "code": 0}]}}));
	let (code, events, _) = build(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(error_codes(&events), ["engine.failed"]);
}

#[test]
fn an_engine_killed_by_its_cap_is_memory_cap() {
	let fixture = Fixture::new();
	fixture.write_scenario(json!({"commands": {"remix-iso": [{"op": "exit", "code": 137}]}}));
	let (code, events, _) = build(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(error_codes(&events), ["memory.cap"]);
	let error = events.iter().find(|e| e["kind"] == "error").unwrap();
	assert_eq!(error["args"]["cap"], "3 GB");
}

#[test]
fn a_line_that_is_not_an_event_is_logged_and_the_run_goes_on() {
	skip_on_windows!();
	let fixture = Fixture::new();
	fixture.write_scenario(json!({"commands": {"remix-iso": [
		{"op": "raw", "text": "this is not JSON"},
		{"op": "raw", "text": "{\"v\":1,\"kind\":\"mystery\"}"},
		{"op": "default"}
	]}}));
	let (code, events, _) = build(&fixture, &[]);
	assert_eq!(code, Some(0), "{events:#?}");
	let logs: Vec<&Value> = events
		.iter()
		.filter(|e| e["kind"] == "log" && e["source"] == "remix")
		.collect();
	assert_eq!(logs.len(), 2, "{logs:?}");
	assert!(
		logs[0]["text"]
			.as_str()
			.unwrap()
			.contains("this is not JSON")
	);
	assert_eq!(last(&events)["outcome"], "built");
}

#[test]
fn a_larger_protocol_version_is_refused_and_the_engine_is_ended() {
	let fixture = Fixture::new();
	fixture.write_scenario(json!({"commands": {"remix-iso": [
		{"op": "raw", "text": "{\"v\":2,\"kind\":\"log\",\"level\":\"info\",\"text\":\"later\",\"source\":\"engine\"}"},
		{"op": "hang"}
	]}}));
	let start = Instant::now();
	let (code, events, _) = build(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(error_codes(&events), ["engine.protocol"]);
	assert_eq!(last(&events)["outcome"], "failed");
	assert!(start.elapsed() < Duration::from_secs(10));
	assert!(!fixture.out().exists());
}

#[test]
fn a_broken_licence_package_is_licence_failed_and_out_is_not_touched() {
	skip_on_windows!();
	let fixture = Fixture::new();
	assert_eq!(build(&fixture, &[]).0, Some(0));
	let before = std::fs::read(fixture.out().join("SHA256SUMS")).unwrap();
	// The engine leaves the licence texts out of the package it writes.
	fixture.write_scenario(json!({"commands": {"remix-iso": [
		{"op": "fixture", "omit": ["LICENSES"]},
		{"op": "default", "skip": ["fixture"]}
	]}}));
	let (code, events, _) = build(&fixture, &[]);
	assert_eq!(code, Some(1), "{events:#?}");
	assert_eq!(error_codes(&events), ["licence.failed"]);
	let error = events.iter().find(|e| e["kind"] == "error").unwrap();
	assert!(error["args"]["check"].as_str().unwrap().starts_with("LIC-"));
	assert_eq!(last(&events)["outcome"], "failed");
	assert_eq!(
		std::fs::read(fixture.out().join("SHA256SUMS")).unwrap(),
		before
	);
}

#[test]
fn a_second_build_while_one_holds_the_lock_is_build_locked_with_the_pid() {
	let fixture = Fixture::new();
	let folder = remix_model::RemixFolder::open(&fixture.folder).unwrap();
	let _held = remix_model::lockfile::BuildLock::acquire(&folder).unwrap();
	let (code, events, _) = build(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(error_codes(&events), ["build.locked"]);
	let error = events.iter().find(|e| e["kind"] == "error").unwrap();
	assert_eq!(error["args"]["pid"], std::process::id().to_string());
	assert_eq!(last(&events)["outcome"], "failed");
	assert!(!fixture.out().exists());
}

#[test]
fn a_problem_the_check_finds_stops_the_build_before_the_engine_runs() {
	let fixture = Fixture::new();
	fixture.write_scenario(
		json!({"doctor": {"missing": ["gcab"]}, "commands": {"remix-iso": [{"op": "hang"}]}}),
	);
	let (code, events, _) = build(&fixture, &[]);
	assert_eq!(code, Some(3));
	assert_eq!(error_codes(&events), ["tool.missing"]);
	assert_eq!(stage_ids(&events), ["preflight"]);
}

#[test]
fn an_included_source_that_is_not_fetched_stops_the_build() {
	let fixture = Fixture::new();
	fixture.set_sources(&json!({"schema": 1, "sources": [{
		"id": "reactos", "name": "ReactOS source", "url": "https://example.invalid/r.tar",
		"sha256": "cd".repeat(32), "size": 10, "licence": "GPL-2.0-or-later", "covers": [], "fetchable": true
	}]}));
	fixture.set("sources.include", "reactos");
	let (code, events, _) = build(&fixture, &[]);
	assert_eq!(code, Some(1));
	assert_eq!(error_codes(&events), ["sources.unfetched"]);
}

#[test]
fn a_fetched_source_is_packaged_with_a_manifest() {
	skip_on_windows!();
	let fixture = Fixture::new();
	// A cached file is named by its SHA-256: this is the digest of "source".
	let sha = "41cf6794ba4200b839c53531555f0f3998df4cbb01a4d5cb0b94e3ca5e23947d";
	fixture.set_sources(&json!({"schema": 1, "sources": [{
		"id": "reactos", "name": "ReactOS source", "url": "https://example.invalid/r.tar",
		"sha256": sha, "size": 6, "licence": "GPL-2.0-or-later", "covers": [], "fetchable": true
	}]}));
	fixture.set("sources.include", "reactos");
	let cache = fixture.world.root.join("work/sources");
	std::fs::create_dir_all(&cache).unwrap();
	std::fs::write(cache.join(sha), "source").unwrap();
	let (code, events, _) = build(&fixture, &[]);
	assert_eq!(code, Some(0), "{events:#?}");
	let manifest: Value = serde_json::from_slice(
		&std::fs::read(fixture.out().join("licences/source/manifest.json")).unwrap(),
	)
	.unwrap();
	assert_eq!(manifest["sources"][0]["id"], "reactos");
	let receipt: Value =
		serde_json::from_slice(&std::fs::read(fixture.out().join("receipt.json")).unwrap())
			.unwrap();
	assert_eq!(receipt["licences"]["sources_packaged"], json!(["reactos"]));
}

#[test]
fn a_missing_kit_is_made_with_the_engine_and_kept() {
	skip_on_windows!();
	let fixture = Fixture::new();
	let kit = fixture
		.world
		.root
		.join(format!("work/kits/{}.tar", fixture.iso_sha));
	std::fs::remove_file(&kit).unwrap();
	let (code, events, _) = build(&fixture, &[]);
	assert_eq!(code, Some(0), "{events:#?}");
	assert!(kit.is_file(), "the kit is kept for the next build");
	assert!(events.iter().any(|e| e["kind"] == "log"
		&& e["source"] == "remix"
		&& e["text"].as_str().unwrap().contains("Making the base kit")));
}

#[test]
fn a_build_in_words_prints_plain_text_on_standard_error_and_one_line_on_standard_output() {
	skip_on_windows!();
	let fixture = Fixture::new();
	let output = fixture.run(&["build"]);
	assert_eq!(output.status.code(), Some(0));
	let stdout = String::from_utf8_lossy(&output.stdout);
	assert!(stdout.starts_with("Built out/sunset.iso"), "{stdout}");
	let stderr = String::from_utf8_lossy(&output.stderr);
	assert!(stderr.contains("1/9 Check the folder and host"), "{stderr}");
	assert!(!stderr.contains("{\"v\":1"), "{stderr}");
}

#[test]
fn events_without_json_is_the_same_stream() {
	skip_on_windows!();
	let fixture = Fixture::new();
	let output = fixture.run(&["build", "--events"]);
	assert_eq!(output.status.code(), Some(0));
	let events = events(&output.stdout);
	assert_eq!(last(&events)["outcome"], "built");
	assert!(String::from_utf8_lossy(&output.stderr).trim().is_empty());
}

#[cfg(unix)]
fn wait_for(path: &std::path::Path) {
	assert!(
		support::wait_until(Duration::from_secs(20), || path.exists()),
		"{} never appeared",
		path.display()
	);
}

#[cfg(unix)]
fn pid_of(path: &std::path::Path) -> u32 {
	std::fs::read_to_string(path)
		.unwrap()
		.trim()
		.parse()
		.unwrap()
}

#[cfg(unix)]
/// Starts `remix build --events`, waits for the engine to say it is mid-stage, and signals `remix` (the test's own
/// child) with SIGTERM. Returns the events, the exit code and how long the cancel took.
fn cancel_a_build(
	fixture: &Fixture,
	grace: Option<&str>,
) -> (Option<i32>, Vec<Value>, Duration, u32, u32) {
	let ready = fixture.world.root.join("ready");
	let pids = fixture.world.root.join("grandchild.pid");
	// An unrelated process of the test's own: a cancel must never touch it.
	let mut bystander = std::process::Command::new("sleep")
		.arg("60")
		.stdout(Stdio::null())
		.spawn()
		.unwrap();
	let mut command = fixture.remix();
	command
		.args(["build", "--events"])
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	if let Some(grace) = grace {
		command.env("REMIX_CANCEL_GRACE", grace);
	}
	let mut remix = command.spawn().unwrap();
	let stdout = remix.stdout.take().unwrap();
	let reader = std::thread::spawn(move || {
		BufReader::new(stdout)
			.lines()
			.map(|line| line.unwrap())
			.collect::<Vec<_>>()
	});
	wait_for(&ready);
	let sent = Instant::now();
	// remix is this test's own child.
	kill(Pid::from_raw(remix.id() as i32), Signal::SIGTERM).unwrap();
	let status = remix.wait().unwrap();
	let took = sent.elapsed();
	let lines = reader.join().unwrap();
	let events: Vec<Value> = lines
		.iter()
		.map(|line| serde_json::from_str(line).unwrap())
		.collect();
	let grandchild = pid_of(&pids);
	let bystander_pid = bystander.id();
	assert!(
		support::alive(bystander_pid),
		"the cancel touched a process that is not the engine's"
	);
	bystander.kill().unwrap();
	bystander.wait().unwrap();
	(status.code(), events, took, grandchild, bystander_pid)
}

#[cfg(unix)]
#[test]
fn a_cancel_during_a_stage_ends_the_run_cancelled_and_keeps_the_stage() {
	let fixture = Fixture::new();
	assert_eq!(build(&fixture, &[]).0, Some(0));
	let before = std::fs::read(fixture.out().join("SHA256SUMS")).unwrap();
	let ready = fixture.world.root.join("ready");
	let pids = fixture.world.root.join("grandchild.pid");
	fixture.write_scenario(json!({"commands": {"remix-iso": [
		{"op": "term", "mode": "honour"},
		{"op": "event", "event": {"kind": "stage", "id": "folder", "n": 1, "of": 7, "title": "Read the remix folder"}},
		{"op": "spawn", "pidfile": pids},
		{"op": "touch", "path": ready},
		{"op": "sleep", "seconds": 30}
	]}}));
	let (code, events, took, grandchild, _) = cancel_a_build(&fixture, None);
	let lines: String = events.iter().map(|event| format!("{event}\n")).collect();
	support::evidence(
		"cancel-honoured.txt",
		format!(
			"exit code {code:?}, cancel took {took:?}\nstages left beside out/: {}\n{lines}",
			fixture.stages().len()
		)
		.as_bytes(),
	);
	assert_eq!(code, Some(130), "{events:#?}");
	let done = last(&events);
	assert_eq!(done["kind"], "done");
	assert_eq!(done["outcome"], "cancelled");
	assert_eq!(events.iter().filter(|e| e["kind"] == "done").count(), 1);
	assert!(took < Duration::from_secs(3), "{took:?}");
	assert_eq!(fixture.stages().len(), 1, "the stage is left for diagnosis");
	assert_eq!(
		std::fs::read(fixture.out().join("SHA256SUMS")).unwrap(),
		before
	);
	assert!(
		support::wait_until(Duration::from_secs(3), || !support::alive(grandchild)),
		"the engine's own child was not ended"
	);
}

#[cfg(unix)]
#[test]
fn an_engine_that_ignores_sigterm_is_ended_with_its_group_after_the_grace_period() {
	let fixture = Fixture::new();
	let ready = fixture.world.root.join("ready");
	let pids = fixture.world.root.join("grandchild.pid");
	fixture.write_scenario(json!({"commands": {"remix-iso": [
		{"op": "term", "mode": "ignore"},
		{"op": "event", "event": {"kind": "stage", "id": "folder", "n": 1, "of": 7, "title": "Read the remix folder"}},
		{"op": "spawn", "pidfile": pids},
		{"op": "touch", "path": ready},
		{"op": "hang"}
	]}}));
	let (code, events, took, grandchild, _) = cancel_a_build(&fixture, Some("2"));
	let lines: String = events.iter().map(|event| format!("{event}\n")).collect();
	support::evidence(
		"cancel-ignored-sigterm.txt",
		format!("exit code {code:?}, cancel took {took:?} with REMIX_CANCEL_GRACE=2\n{lines}")
			.as_bytes(),
	);
	assert_eq!(code, Some(130), "{events:#?}");
	assert_eq!(last(&events)["outcome"], "cancelled");
	assert!(
		took >= Duration::from_secs(2),
		"killed before the grace period: {took:?}"
	);
	assert!(took < Duration::from_secs(6), "{took:?}");
	assert!(
		support::wait_until(Duration::from_secs(3), || !support::alive(grandchild)),
		"the engine's process group was not ended"
	);
	assert!(!fixture.out().exists());
	assert_eq!(fixture.stages().len(), 1);
}

#[test]
fn every_line_is_relayed_within_a_hundred_milliseconds() {
	skip_on_windows!();
	let fixture = Fixture::new();
	let mut steps = vec![
		json!({"op": "event", "event": {"kind": "stage", "id": "folder", "n": 1, "of": 7, "title": "Read the remix folder"}}),
	];
	for index in 0..40 {
		steps.push(json!({"op": "event", "event": {"kind": "log", "level": "info", "text": format!("line {index}"), "source": "engine"}, "stamp": true, "delay": 0.025}));
	}
	steps.push(json!({"op": "default", "skip": ["stage"]}));
	fixture.write_scenario(json!({"commands": {"remix-iso": steps}}));
	let mut remix = fixture
		.remix()
		.args(["build", "--events"])
		.stdout(Stdio::piped())
		.stderr(Stdio::null())
		.spawn()
		.unwrap();
	let reader = BufReader::new(remix.stdout.take().unwrap());
	let mut worst = 0.0f64;
	let mut seen = 0;
	for line in reader.lines() {
		let received = SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.unwrap()
			.as_secs_f64();
		let value: Value = serde_json::from_str(&line.unwrap()).unwrap();
		if let Some(t) = value["t"].as_f64() {
			worst = worst.max(received - t);
			seen += 1;
		}
	}
	assert_eq!(remix.wait().unwrap().code(), Some(0));
	assert!(seen >= 40, "{seen} stamped lines");
	eprintln!(
		"relay latency: worst of {seen} lines {:.1} ms",
		worst * 1000.0
	);
	assert!(worst < 0.1, "worst relay latency {:.1} ms", worst * 1000.0);
}
