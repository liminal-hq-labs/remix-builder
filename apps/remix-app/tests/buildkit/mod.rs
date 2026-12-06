// Fixtures for the S7 to S9 tests: a fake `remix`, recorded streams, a kit and an `out/` folder a build would leave.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use lintel_core::app::App;
use lintel_test::Harness;
use remix_events::Event;
use remix_model::kit::build_test_kit;

/// The tests that start the fake `remix` set environment variables the process shares, so they take turns.
static ENV: Mutex<()> = Mutex::new(());

pub fn serial() -> MutexGuard<'static, ()> {
	ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn tests_dir() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

/// Makes a script in `dir` that sets the fake's knobs and runs it, and makes the app use it as `remix`. The caller holds
/// [`serial`]. `knobs` are `NAME=value` pairs.
pub fn use_fake(dir: &Path, knobs: &[(&str, String)]) -> PathBuf {
	use std::os::unix::fs::PermissionsExt;
	let script = dir.join("remix");
	let mut text = String::from("#!/bin/sh\n");
	for (name, value) in knobs {
		text.push_str(&format!("export {name}='{value}'\n"));
	}
	text.push_str(&format!(
		"exec python3 '{}' \"$@\"\n",
		tests_dir().join("fake-remix.py").display()
	));
	std::fs::write(&script, text).unwrap();
	std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
	remix_app::child::override_bin(Some(script.clone()));
	script
}

pub fn stream(name: &str) -> Vec<Event> {
	let text = std::fs::read_to_string(tests_dir().join("streams").join(name)).unwrap();
	remix_events::LineReader::new(text.as_bytes())
		.map(|envelope| envelope.unwrap().event)
		.collect()
}

pub fn check_report(name: &str) -> remix_app::report::CheckReport {
	let text = std::fs::read_to_string(tests_dir().join("streams").join(name)).unwrap();
	let value: serde_json::Value = serde_json::from_str(text.trim()).unwrap();
	remix_app::report::CheckReport::from_data(&value["data"])
}

const KIT_INVENTORY: &str = r#"{"schema":1,"from":"table","components":[
{"id":"reactos","name":"ReactOS kernel, drivers and tools","origin":"reactos","version":"0.4.16","licence":"GPL-2.0-or-later (with exception)","source":"822e8647","paths":[]},
{"id":"wine","name":"Wine-derived DLLs","origin":"wine","licence":"LGPL-2.1-or-later","source":"in ReactOS","paths":[]},
{"id":"afterglow-themes","name":"Afterglow desktop theme","origin":"afterglow-themes","licence":"Apache-2.0 OR MIT","source":"fd023f4f","paths":[]}
],"files":[],"undeclared":[]}"#;

fn sources_json() -> String {
	format!(
		r#"{{"schema":1,"sources":[
{{"id":"reactos","name":"ReactOS 0.4.16 (commit 822e8647)","url":"https://github.com/reactos/reactos/archive/822e8647.tar.gz","sha256":"{a}","size":455000000,"licence":"GPL-2.0-or-later","covers":["reactos","wine"],"fetchable":true}},
{{"id":"gecko","name":"Wine Gecko 2.40","url":"https://dl.winehq.org/wine/wine-gecko/2.40/gecko.msi","sha256":"{b}","size":48000000,"licence":"MPL-2.0","covers":[],"fetchable":true}},
{{"id":"mingw","name":"MinGW runtime","url":null,"sha256":null,"size":null,"licence":"ZPL","covers":[],"fetchable":false}}
]}}"#,
		a = "a".repeat(64),
		b = "b".repeat(64)
	)
}

/// Writes the kit for `iso_sha256` into `work/kits/`.
pub fn write_kit(work: &Path, iso_sha256: &str) {
	let info = format!(
		r#"{{"schema":1,"kind":"afterglow-fork","iso":{{"sha256":"{iso_sha256}","size":3}},"features":[]}}"#
	);
	let sources = sources_json();
	let tar = build_test_kit(&[
		("kit.json", info.as_bytes()),
		("inventory.json", KIT_INVENTORY.as_bytes()),
		("sources.json", sources.as_bytes()),
	]);
	std::fs::create_dir_all(work.join("kits")).unwrap();
	std::fs::write(work.join("kits").join(format!("{iso_sha256}.tar")), tar).unwrap();
}

/// A 1024 by 768 picture with a vertical wash of `top` to `bottom`, as a PNG.
pub fn png(top: [u8; 3], bottom: [u8; 3]) -> Vec<u8> {
	let (width, height) = (1024_u32, 768_u32);
	let mut raw = Vec::with_capacity((width * height * 4) as usize);
	for y in 0..height {
		for _ in 0..width {
			let mix = |a: u8, b: u8| {
				(u32::from(a) * (height - y) + u32::from(b) * y) as u8 / (height as u8).max(1)
			};
			let _ = mix;
			let f = y as f32 / height as f32;
			let lerp = |a: u8, b: u8| (f32::from(a) * (1.0 - f) + f32::from(b) * f) as u8;
			raw.extend_from_slice(&[
				lerp(top[0], bottom[0]),
				lerp(top[1], bottom[1]),
				lerp(top[2], bottom[2]),
				255,
			]);
		}
	}
	remix_preview::encode_png(&remix_preview::RgbaImage::from_raw(width, height, raw).unwrap())
}

/// What a finished `build --test-boot` leaves in `<remix>/out`: the disc, its sums, the licence package, the payload
/// manifest, two test-boot pictures and the receipt.
pub fn write_out(remix: &Path, outcome: &str) {
	let out = remix.join("out");
	std::fs::create_dir_all(out.join("licences")).unwrap();
	std::fs::create_dir_all(out.join("test-boot")).unwrap();
	std::fs::write(out.join("sunset.iso"), vec![7_u8; 4096]).unwrap();
	std::fs::write(
		out.join("test-boot/install.png"),
		png([20, 40, 90], [90, 140, 200]),
	)
	.unwrap();
	std::fs::write(
		out.join("test-boot/desktop.png"),
		png([10, 80, 120], [200, 160, 60]),
	)
	.unwrap();
	std::fs::write(out.join("licences/inventory.json"), KIT_INVENTORY).unwrap();
	std::fs::write(
		out.join("sunset.payload.json"),
		r#"{"disc":{"added":[{"path":"i386/remix.cab","size":10},{"path":"i386/sunset.ini","size":2}],"changed":["i386/txtsetup.sif"],"removed":[]}}"#,
	)
	.unwrap();
	let sha = "1f0cab".to_string() + &"0".repeat(54) + "9a2e";
	std::fs::write(out.join("SHA256SUMS"), format!("{sha}  sunset.iso\n")).unwrap();
	let receipt = serde_json::json!({
		"v": 1,
		"remix": {"title": "Sunset", "version": "1", "folder": remix.to_string_lossy()},
		"outcome": outcome,
		"started": "2026-12-05T14:00:00Z",
		"finished": "2026-12-05T14:13:31Z",
		"recipe_sha256": "r", "lock_sha256": "l",
		"target": "iso",
		"stages": [
			{"id": "preflight", "title": "Check", "seconds": 2.0},
			{"id": "extract", "title": "Extract", "seconds": 38.0},
			{"id": "cabinet", "title": "Cabinet", "seconds": 29.0},
			{"id": "boot_install", "title": "Install", "seconds": 238.0}
		],
		"artefacts": [
			{"kind_of": "iso", "path": "sunset.iso", "sha256": sha, "size": 487_000_000},
			{"kind_of": "payload", "path": "sunset.payload.json", "sha256": "p", "size": 10},
			{"kind_of": "package", "path": "licences", "sha256": "q", "size": 10},
			{"kind_of": "screenshot", "path": "test-boot/install.png", "sha256": "s", "size": 10},
			{"kind_of": "screenshot", "path": "test-boot/desktop.png", "sha256": "t", "size": 10}
		],
		"licences": {"failures": [], "warnings": [{"code": "WARN-UNDECLARED", "subject": "x"}], "sources_packaged": ["reactos"]},
		"host": {"os": "linux", "arch": "x86_64", "kvm": true}
	});
	std::fs::write(
		out.join("receipt.json"),
		serde_json::to_string_pretty(&receipt).unwrap(),
	)
	.unwrap();
}

/// Pumps the harness until `done` is true, or panics after `seconds`.
pub fn wait_for<A: App>(ui: &mut Harness<A>, seconds: u64, what: &str, done: impl Fn(&A) -> bool) {
	let start = Instant::now();
	while !done(ui.app()) {
		assert!(
			start.elapsed() < Duration::from_secs(seconds),
			"timed out waiting for {what}"
		);
		std::thread::sleep(Duration::from_millis(20));
		ui.pump();
	}
}

/// Whether a process with this PID exists and is not a zombie.
pub fn alive(pid: u32) -> bool {
	match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
		Ok(stat) => stat
			.rsplit(')')
			.next()
			.and_then(|rest| rest.split_whitespace().next())
			.is_some_and(|state| state != "Z"),
		Err(_) => false,
	}
}
