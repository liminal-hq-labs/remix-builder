// Shared helpers for the build driver's tests: a remix folder, a kit, a scenario for the fake engine, and event streams.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::common::World;

/// The repository's licence fixtures: the good package, the disc's trees and notices.
pub fn good() -> PathBuf {
	super::common::manifest().join("../../tests/fixtures/licences/good")
}

fn read(path: &Path) -> Vec<u8> {
	std::fs::read(path).unwrap_or_else(|_| panic!("{} can be read", path.display()))
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
	for entry in std::fs::read_dir(dir).unwrap().flatten() {
		let path = entry.path();
		if path.is_dir() {
			collect(root, &path, out);
		} else {
			let name = path
				.strip_prefix(root)
				.unwrap()
				.to_string_lossy()
				.replace('\\', "/");
			out.push((name, std::fs::read(&path).unwrap()));
		}
	}
}

/// The kit tar for a disc: the good fixture's trees, inventory and notices, with this `sources.json`.
pub fn kit_bytes(iso_sha: &str, sources: &Value) -> Vec<u8> {
	let mut files: Vec<(String, Vec<u8>)> = vec![
		(
			"kit.json".into(),
			serde_json::to_vec(&json!({
				"schema": 1,
				"kind": "afterglow-fork",
				"iso": {"sha256": iso_sha, "size": 51},
				"fork": {"commit": "65534646eb6cc9f537c4d5b64d4a4278086bc17d"},
				"features": ["savers", "themes-10", "typography", "ui-font"],
			}))
			.unwrap(),
		),
		(
			"disc-tree.json".into(),
			read(&good().join("disc-tree.json")),
		),
		("cab-tree.json".into(), read(&good().join("cab-tree.json"))),
		(
			"inventory.json".into(),
			read(&good().join("package/inventory.json")),
		),
		("sources.json".into(), serde_json::to_vec(sources).unwrap()),
	];
	let mut notices = Vec::new();
	collect(
		&good().join("disc-notices"),
		&good().join("disc-notices"),
		&mut notices,
	);
	for (name, bytes) in notices {
		files.push((format!("notices/{name}"), bytes));
	}
	let borrowed: Vec<(&str, &[u8])> = files
		.iter()
		.map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
		.collect();
	remix_model::kit::build_test_kit(&borrowed)
}

/// A remix folder, its kit and a fake engine's scenario, in a temporary world.
pub struct Fixture {
	pub world: World,
	pub folder: PathBuf,
	pub scenario: PathBuf,
	pub iso_sha: String,
}

impl Fixture {
	/// A locked remix folder `sunset` made from the `dark` test pattern, with its kit cached.
	pub fn new() -> Fixture {
		let world = World::new();
		let iso_sha = hex::encode(Sha256::digest(read(&world.iso)));
		let kits = world.root.join("work/kits");
		std::fs::create_dir_all(&kits).unwrap();
		let kit = kit_bytes(&iso_sha, &json!({"schema": 1, "sources": []}));
		std::fs::write(kits.join(format!("{iso_sha}.tar")), &kit).unwrap();
		std::fs::write(world.root.join("kit-to-make.tar"), &kit).unwrap();
		let scenario = world.root.join("scenario.json");
		let fixture = Fixture {
			world,
			folder: PathBuf::new(),
			scenario,
			iso_sha,
		};
		fixture.world.ok(&[
			"init",
			"sunset",
			"--pattern",
			"dark",
			"--base-iso",
			fixture.world.iso.to_str().unwrap(),
			"--title",
			"Sunset",
		]);
		let mut fixture = fixture;
		fixture.folder = fixture.world.root.join("sunset");
		fixture.write_scenario(json!({}));
		fixture.lock();
		fixture
	}

	/// Writes the fake engine's scenario; the fixture paths are always added.
	pub fn write_scenario(&self, mut scenario: Value) {
		scenario["fixture"] = json!(good().join("package"));
		scenario["kit"] = json!(self.world.root.join("kit-to-make.tar"));
		std::fs::write(
			&self.scenario,
			serde_json::to_vec_pretty(&scenario).unwrap(),
		)
		.unwrap();
	}

	/// Replaces the cached kit with one whose `sources.json` is `sources`.
	pub fn set_sources(&self, sources: &Value) {
		let path = self
			.world
			.root
			.join(format!("work/kits/{}.tar", self.iso_sha));
		std::fs::write(path, kit_bytes(&self.iso_sha, sources)).unwrap();
	}

	/// `remix --dir sunset lock`.
	pub fn lock(&self) {
		self.world.ok(&["--dir", "sunset", "lock"]);
	}

	/// The binary, for this folder.
	pub fn remix(&self) -> Command {
		let mut command = self.world.remix();
		command
			.env("FAKE_ENGINE_SCENARIO", &self.scenario)
			// The test computer's free space is not what is under test.
			.env("REMIX_DISK_FLOOR", "1")
			.args(["--dir", self.folder.to_str().unwrap()]);
		command
	}

	pub fn run(&self, args: &[&str]) -> Output {
		self.remix().args(args).output().unwrap()
	}

	/// A recipe change: `remix set`, then a new lock.
	pub fn set(&self, key: &str, value: &str) {
		self.world.ok(&["--dir", "sunset", "set", key, value]);
		self.lock();
	}

	pub fn out(&self) -> PathBuf {
		self.folder.join("out")
	}

	/// The stage folders a run left beside `out/`.
	pub fn stages(&self) -> Vec<PathBuf> {
		std::fs::read_dir(&self.folder)
			.unwrap()
			.flatten()
			.filter(|entry| {
				entry
					.file_name()
					.to_string_lossy()
					.starts_with(".out.rmx-stage-")
			})
			.map(|entry| entry.path())
			.collect()
	}
}

/// The JSON objects on a stream's lines.
pub fn events(bytes: &[u8]) -> Vec<Value> {
	String::from_utf8_lossy(bytes)
		.lines()
		.map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("not JSON: {line:?}")))
		.collect()
}

/// The `kind` of each event, in order.
pub fn kinds(events: &[Value]) -> Vec<String> {
	events
		.iter()
		.map(|event| event["kind"].as_str().unwrap().to_string())
		.collect()
}

/// The ids of the `stage` events, in order.
pub fn stage_ids(events: &[Value]) -> Vec<String> {
	events
		.iter()
		.filter(|event| event["kind"] == "stage")
		.map(|event| event["id"].as_str().unwrap().to_string())
		.collect()
}

/// The `error` events' codes.
pub fn error_codes(events: &[Value]) -> Vec<String> {
	events
		.iter()
		.filter(|event| event["kind"] == "error")
		.map(|event| event["code"].as_str().unwrap().to_string())
		.collect()
}

/// A run's last event.
pub fn last(events: &[Value]) -> &Value {
	events.last().expect("at least one event")
}

/// Every file under `dir`, `/`-separated and sorted.
pub fn listing(dir: &Path) -> Vec<String> {
	let mut out = Vec::new();
	let mut files = Vec::new();
	collect(dir, dir, &mut files);
	for (name, _) in files {
		out.push(name);
	}
	out.sort();
	out
}

/// Whether the process still runs (a zombie waiting to be reaped has ended). Only looks; sends nothing.
pub fn alive(pid: u32) -> bool {
	if let Ok(text) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
		let state = text
			.rsplit_once(')')
			.and_then(|(_, rest)| rest.trim().chars().next());
		return state != Some('Z') && state != Some('X');
	}
	// No procfs (macOS): ask `ps` for the process state; nothing printed means it is gone.
	let output = Command::new("ps")
		.args(["-o", "stat=", "-p", &pid.to_string()])
		.output();
	match output {
		Ok(output) => {
			let state = String::from_utf8_lossy(&output.stdout);
			let state = state.trim();
			!state.is_empty() && !state.starts_with('Z')
		}
		Err(_) => false,
	}
}

/// Waits up to `limit` for `done` to be true.
pub fn wait_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
	let start = Instant::now();
	while start.elapsed() < limit {
		if done() {
			return true;
		}
		std::thread::sleep(Duration::from_millis(20));
	}
	done()
}

/// Masks what changes from run to run in a receipt: times, durations and the computer.
pub fn mask_receipt(world: &World, receipt: &Value) -> Value {
	let mut value = world.normalise(receipt);
	value["started"] = json!("<TIME>");
	value["finished"] = json!("<TIME>");
	value["host"] = json!("<HOST>");
	// The recipe names the base disc by its path, so its hashes move with the temporary folder.
	value["recipe_sha256"] = json!("<SHA256>");
	value["lock_sha256"] = json!("<SHA256>");
	for stage in value["stages"].as_array_mut().unwrap() {
		stage["seconds"] = json!("<SECONDS>");
	}
	value
}

pub fn piped(command: &mut Command) -> &mut Command {
	command.stdout(Stdio::piped()).stderr(Stdio::piped())
}

/// Keeps a capture for review when `REMIX_EVIDENCE_DIR` names a folder; does nothing otherwise.
pub fn evidence(name: &str, bytes: &[u8]) {
	if let Some(dir) = std::env::var_os("REMIX_EVIDENCE_DIR") {
		let dir = PathBuf::from(dir);
		std::fs::create_dir_all(&dir).unwrap();
		std::fs::write(dir.join(name), bytes).unwrap();
	}
}
