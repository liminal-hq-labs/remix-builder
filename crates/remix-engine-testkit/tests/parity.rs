// The test kit against the Python helpers it ports: the disc, the hive writer, the fake QEMU and the fake engine.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Each test runs only with the oracle (`REMIX_ENGINE_ORACLE`, see `oracle.rs`), builds the same thing with the Python helper and
//! with the kit, and compares what the two did.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use remix_engine_testkit::oracle::oracle;
use remix_engine_testkit::{bin_path, disc, regf, tools_or_skip};
use serde_json::{Value, json};

fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
	fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
		for entry in std::fs::read_dir(dir).unwrap().flatten() {
			let path = entry.path();
			if path.is_dir() {
				walk(root, &path, out);
			} else {
				let name = path
					.strip_prefix(root)
					.unwrap()
					.to_string_lossy()
					.replace('\\', "/");
				out.insert(name, std::fs::read(&path).unwrap());
			}
		}
	}
	let mut out = BTreeMap::new();
	if root.is_dir() {
		walk(root, root, &mut out);
	}
	out
}

/// What an ISO holds: its files extracted (a cabinet by its members, since a cabinet carries the time it was made).
fn contents(iso: &Path, into: &Path) -> BTreeMap<String, Vec<u8>> {
	let output = Command::new("xorriso")
		.args(["-osirrox", "on", "-indev"])
		.arg(iso)
		.args(["-extract", "/"])
		.arg(into.join("files"))
		.output()
		.unwrap();
	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	let mut files = tree(&into.join("files"));
	for name in files
		.keys()
		.filter(|name| name.ends_with(".cab"))
		.cloned()
		.collect::<Vec<_>>()
	{
		let target = into.join("cab").join(&name);
		std::fs::create_dir_all(&target).unwrap();
		let source = into.join("files").join(&name);
		let output = Command::new("gcab")
			.arg("-x")
			.arg("-C")
			.arg(&target)
			.arg(&source)
			.output()
			.unwrap();
		assert!(
			output.status.success(),
			"{}",
			String::from_utf8_lossy(&output.stderr)
		);
		for (member, bytes) in tree(&target) {
			files.insert(format!("{name}!{member}"), bytes);
		}
		files.remove(&name);
	}
	files
}

#[test]
fn the_synthetic_disc_holds_what_fakedisc_py_builds() {
	let Some(oracle) = oracle() else { return };
	if !tools_or_skip(&["gcab", "xorriso"]) || !disc::tools_present() {
		return;
	}
	let work = tempfile::tempdir().unwrap();
	for rl in [false, true] {
		let python = work.path().join(format!("py-{rl}"));
		std::fs::create_dir_all(&python).unwrap();
		let script = "import sys, pathlib, fakedisc\nfakedisc.make_fork_disc(pathlib.Path(sys.argv[1]) / 'x.iso', pathlib.Path(sys.argv[1]), rl=sys.argv[2] == '1')";
		let mut command = oracle.python_command();
		command
			.env("PYTHONPATH", oracle.tests_dir())
			.args(["-c", script])
			.arg(&python)
			.arg(if rl { "1" } else { "0" });
		let output = command.output().unwrap();
		assert!(
			output.status.success(),
			"{}",
			String::from_utf8_lossy(&output.stderr)
		);
		let ours = work.path().join(format!("rs-{rl}"));
		std::fs::create_dir_all(&ours).unwrap();
		let kit = disc::synthetic_disc(&ours, rl);
		let (theirs, mine) = (
			std::fs::read(python.join("x.iso")).unwrap(),
			std::fs::read(&kit).unwrap(),
		);
		assert_eq!(
			theirs.len(),
			mine.len(),
			"rl={rl}: the discs are not the same size"
		);
		// The volume descriptors name the same volume, publisher and preparer, and carry the isohybrid signature.
		assert_eq!(theirs[32768 + 40..32768 + 72], mine[32768 + 40..32768 + 72]);
		assert_eq!(
			theirs[32768 + 318..32768 + 574],
			mine[32768 + 318..32768 + 574]
		);
		assert_eq!(&mine[510..512], &theirs[510..512]);
		let (a, b) = (
			contents(&python.join("x.iso"), &python),
			contents(&kit, &ours),
		);
		assert_eq!(
			a.keys().collect::<Vec<_>>(),
			b.keys().collect::<Vec<_>>(),
			"rl={rl}"
		);
		for (name, bytes) in &a {
			assert!(bytes == &b[name], "rl={rl}: {name} differs");
		}
	}
}

#[test]
fn the_hive_equals_the_one_hive_fixture_py_writes() {
	let Some(oracle) = oracle() else { return };
	let script = "import sys, hashlib\nfrom hive_fixture import *\nbig = bytes(n % 251 for n in range(BIG_DATA_BLOCK * 2 + 100))\nh = build_hive({'Software': key({'Name': sz('Afterglow'), 'Path': expand('%SystemRoot%\\\\system32'), 'Flags': dword(0xDEADBEEF), 'Short': binary(bytes([1, 2])), 'Blob': binary(big), 'List': multi('one', 'two')}, {'Inner': key({'Deep': sz('\\u00e9')})}), 'Empty': key()})\nsys.stdout.write(hashlib.sha256(h).hexdigest())";
	let mut command = oracle.python_command();
	command
		.env("PYTHONPATH", oracle.tests_dir())
		.args(["-c", script]);
	let output = command.output().unwrap();
	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	let ours = regf::sample();
	use sha2::{Digest, Sha256};
	assert_eq!(
		String::from_utf8_lossy(&output.stdout),
		hex::encode(Sha256::digest(ours))
	);
}

#[cfg(unix)]
mod qemu {
	use super::*;
	use std::io::{Read, Write};
	use std::os::unix::net::UnixStream;
	use std::time::{Duration, Instant};

	/// What one run of a fake QEMU did: its exit code, the pid file, the serial text, the picture and the disk afterwards.
	#[derive(Debug, PartialEq)]
	struct Outcome {
		code: Option<i32>,
		pid_written: bool,
		banner: String,
		serial: String,
		picture: Vec<u8>,
		disk: Vec<u8>,
	}

	fn start(
		mut command: Command,
		folder: &Path,
		script: &Value,
		stage: usize,
		monitor_work: bool,
		quit: bool,
	) -> Outcome {
		let _ = stage;
		std::fs::write(folder.join("script.json"), script.to_string()).unwrap();
		let (socket, serial, pid, disk, picture) = (
			folder.join("m.sock"),
			folder.join("serial.log"),
			folder.join("pid"),
			folder.join("disk.img"),
			folder.join("shot.ppm"),
		);
		std::fs::write(&disk, b"disk before").unwrap();
		let _ = std::fs::remove_file(&socket);
		let mut child = command
			.env("FAKE_QEMU_SCRIPT", folder.join("script.json"))
			.args([
				"-monitor",
				&format!("unix:{},server,nowait", socket.display()),
				"-serial",
				&format!("file:{}", serial.display()),
			])
			.args(["-pidfile"])
			.arg(&pid)
			.args([
				"-drive",
				&format!("file={},format=raw", disk.display()),
				"-drive",
				"file=x.iso,media=cdrom",
			])
			.spawn()
			.unwrap();
		let mut banner = String::new();
		if monitor_work {
			let start = Instant::now();
			let mut stream = loop {
				match UnixStream::connect(&socket) {
					Ok(stream) => break stream,
					Err(_) if start.elapsed() < Duration::from_secs(10) => {
						std::thread::sleep(Duration::from_millis(10))
					}
					Err(error) => panic!("no monitor: {error}"),
				}
			};
			stream
				.set_read_timeout(Some(Duration::from_secs(2)))
				.unwrap();
			let mut buffer = [0u8; 64];
			let read = stream.read(&mut buffer).unwrap();
			banner = String::from_utf8_lossy(&buffer[..read]).into_owned();
			let mut text = format!("screendump {}\n", picture.display());
			if quit {
				text.push_str("quit\n");
			}
			stream.write_all(text.as_bytes()).unwrap();
		}
		let code = child.wait().unwrap().code();
		Outcome {
			code,
			pid_written: std::fs::read_to_string(&pid)
				.is_ok_and(|text| text.trim().parse::<u32>().is_ok()),
			banner,
			serial: std::fs::read_to_string(&serial).unwrap_or_default(),
			picture: std::fs::read(&picture).unwrap_or_default(),
			disk: std::fs::read(&disk).unwrap(),
		}
	}

	#[test]
	fn the_fake_qemu_answers_as_the_python_one_does() {
		let Some(oracle) = oracle() else { return };
		let script = "import sys, vm_support\nsys.stdout.write(vm_support.FAKE_QEMU.format(python=sys.executable))";
		let mut command = oracle.python_command();
		command.env(
			"PYTHONPATH",
			format!(
				"{}{}{}",
				oracle.tests_dir().display(),
				if cfg!(windows) { ';' } else { ':' },
				oracle.root.display()
			),
		);
		let output = command.args(["-c", script]).output().unwrap();
		assert!(
			output.status.success(),
			"vm_support.py cannot be read (pytest missing?): {}",
			String::from_utf8_lossy(&output.stderr)
		);
		let work = tempfile::tempdir().unwrap();
		let python_fake = work.path().join("qemu-system-i386");
		std::fs::write(&python_fake, &output.stdout).unwrap();
		{
			use std::os::unix::fs::PermissionsExt;
			std::fs::set_permissions(&python_fake, std::fs::Permissions::from_mode(0o755)).unwrap();
		}
		let rust_fake = bin_path("fake-qemu");
		// The version line.
		let version = |program: &Path| Command::new(program).arg("-version").output().unwrap();
		let (a, b) = (version(&python_fake), version(&rust_fake));
		assert_eq!((a.status.code(), &a.stdout), (b.status.code(), &b.stdout));
		assert_eq!(
			String::from_utf8_lossy(&b.stdout),
			"QEMU emulator version 9.9.9 (fake)\n"
		);
		let copy = work.path().join("copy.img");
		std::fs::write(&copy, b"disk after").unwrap();
		let cases = [
			// The monitor takes a picture and asks it to quit.
			(
				json!({"text": [["serial", "boot\n"], ["wait", 30]], "gui": [], "logon": []}),
				true,
				true,
			),
			// A script that exits by itself.
			(
				json!({"text": [["serial", "one\n"], ["serial", "two\n"], ["exit", 3]], "gui": [], "logon": []}),
				false,
				false,
			),
			// The disk is replaced.
			(
				json!({"text": [["disk", copy], ["serial", "x"], ["exit", 0]], "gui": [], "logon": []}),
				false,
				false,
			),
			// The monitor answers while the script waits, and the run ends on its own.
			(
				json!({"text": [["wait", 0.3], ["serial", "late\n"], ["exit", 7]], "gui": [], "logon": []}),
				true,
				false,
			),
		];
		for (index, (script, monitor, quit)) in cases.iter().enumerate() {
			let (one, two) = (
				work.path().join(format!("p{index}")),
				work.path().join(format!("r{index}")),
			);
			std::fs::create_dir_all(&one).unwrap();
			std::fs::create_dir_all(&two).unwrap();
			let python = start(Command::new(&python_fake), &one, script, 0, *monitor, *quit);
			let rust = start(Command::new(&rust_fake), &two, script, 0, *monitor, *quit);
			assert_eq!(python, rust, "case {index}");
			assert!(rust.pid_written, "case {index}");
		}
	}

	#[test]
	fn the_fake_qemu_starts_quickly_and_takes_the_stage_by_how_often_it_was_started() {
		let work = tempfile::tempdir().unwrap();
		let script = json!({"text": [["serial", "T"], ["exit", 1]], "gui": [["serial", "G"], ["exit", 2]], "logon": [["serial", "L"], ["exit", 3]]});
		let mut codes = Vec::new();
		for _ in 0..4 {
			let out = start(
				Command::new(bin_path("fake-qemu")),
				work.path(),
				&script,
				0,
				false,
				false,
			);
			codes.push(out.code);
		}
		assert_eq!(codes, [Some(1), Some(2), Some(3), Some(3)]);
		let begun = Instant::now();
		let output = Command::new(bin_path("fake-qemu"))
			.arg("-version")
			.output()
			.unwrap();
		assert!(
			begun.elapsed() < Duration::from_millis(500),
			"{:?}",
			begun.elapsed()
		);
		assert!(output.status.success());
	}
}

fn fixture_package() -> PathBuf {
	remix_engine_testkit::repo_root().join("tests/fixtures/licences/good/package")
}

/// A remix folder with a recipe that has several kinds of value, and a scenario for the fake engine.
fn folder(root: &Path, name: &str, scenario: &Value) -> (PathBuf, PathBuf) {
	let dir = root.join(name);
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(
		dir.join("remix.toml"),
		"[recipe]\nschema = 1\n\n[remix]\ntitle = \"Sunset Caf\u{e9}\"\n\n[theme]\naccent = \"orange\"\ndark = true\ncount = 3\nlist = [\"a\", \"b\"]\n\n[extra]\nname = \"it's\"\n",
	)
	.unwrap();
	let mut scenario = scenario.clone();
	scenario["fixture"] = json!(fixture_package());
	std::fs::write(root.join(format!("{name}.kit")), b"a pretend kit").unwrap();
	scenario["kit"] = json!(root.join(format!("{name}.kit")));
	let path = root.join(format!("{name}-scenario.json"));
	std::fs::write(&path, scenario.to_string()).unwrap();
	(dir, path)
}

/// Standard output, with event lines read as JSON (their keys come in another order and their times differ).
fn normalised(stdout: &[u8]) -> Vec<String> {
	String::from_utf8_lossy(stdout)
		.lines()
		.map(|line| match serde_json::from_str::<Value>(line) {
			Ok(Value::Object(mut event))
				if event.contains_key("v") && line.starts_with("{\"v\":1,") =>
			{
				event.remove("t");
				Value::Object(event).to_string()
			}
			_ => line.to_string(),
		})
		.collect()
}

#[test]
fn the_fake_engine_answers_as_the_python_one_does() {
	let Some(oracle) = oracle() else { return };
	let python_fake = remix_engine_testkit::repo_root().join("crates/remix-cli/tests/fake-engine");
	let rust_fake = bin_path("fake-engine");
	let scenarios = [
		json!({}),
		json!({"doctor": {"kvm": false, "missing": ["gcab"]}}),
		json!({"commands": {"remix-iso": [{"op": "default", "skip": ["fixture"]}, {"op": "stderr", "text": "careful"}, {"op": "exit", "code": 4}], "remix-verify": [{"op": "raw", "text": "not json"}, {"op": "event", "event": {"kind": "log", "text": "caf\u{e9}"}, "stamp": true}, {"op": "done", "outcome": "failed"}, {"op": "exit", "code": 1}]}}),
	];
	let work = tempfile::tempdir().unwrap();
	let cases: Vec<(&str, Vec<&str>)> = vec![
		("schema", vec!["schema"]),
		("probe-missing", vec!["probe", "nothing.iso", "--json"]),
		("doctor", vec!["doctor", "--json"]),
		("explain", vec!["explain", "--dir", "{dir}", "--json"]),
		("lock", vec!["lock", "--dir", "{dir}"]),
		("lock-check", vec!["lock", "--dir", "{dir}", "--check"]),
		(
			"iso",
			vec![
				"remix-iso",
				"--dir",
				"{dir}",
				"--kit",
				"{kit}",
				"--out",
				"{out}",
				"--events",
				"-",
			],
		),
		(
			"iso-cd",
			vec![
				"remix-iso",
				"--dir",
				"{dir}",
				"--kit",
				"{kit}",
				"--out",
				"{out}",
				"--install-cd",
				"--events",
				"-",
			],
		),
		(
			"verify",
			vec![
				"remix-verify",
				"--dir",
				"{dir}",
				"--kit",
				"{kit}",
				"--build",
				"{out}",
				"--out",
				"{out}",
				"--events",
				"-",
			],
		),
		(
			"image",
			vec![
				"remix-image",
				"--dir",
				"{dir}",
				"--kit",
				"{kit}",
				"--build",
				"{out}",
				"--out",
				"{out}",
				"--events",
				"-",
			],
		),
		(
			"kit",
			vec!["kit", "--iso", "x.iso", "--out", "{out}/kit.tar"],
		),
		("unknown", vec!["nope"]),
	];
	for (number, scenario) in scenarios.iter().enumerate() {
		for (name, template) in &cases {
			let mut results = Vec::new();
			for which in ["py", "rs"] {
				let root = work.path().join(format!("{number}-{name}-{which}"));
				std::fs::create_dir_all(&root).unwrap();
				let (dir, scenario_file) = folder(&root, "sunset", scenario);
				let out = root.join("out");
				let args: Vec<String> = template
					.iter()
					.map(|arg| {
						arg.replace("{dir}", &dir.display().to_string())
							.replace("{kit}", &root.join("sunset.kit").display().to_string())
							.replace("{out}", &out.display().to_string())
					})
					.collect();
				let mut command = if which == "py" {
					let mut command = oracle.command();
					command.env("PYTHONPATH", &python_fake);
					command
				} else {
					Command::new(&rust_fake)
				};
				let output = command
					.arg("--work")
					.arg(root.join("w"))
					.args(&args)
					.env("FAKE_ENGINE_SCENARIO", &scenario_file)
					.current_dir(&root)
					.output()
					.unwrap();
				let mut files = tree(&out);
				// The lock file and the recipe sit in the folder, not in `out`.
				files.extend(
					tree(&dir)
						.into_iter()
						.map(|(name, bytes)| (format!("dir/{name}"), bytes)),
				);
				results.push((
					output.status.code(),
					normalised(&output.stdout),
					String::from_utf8_lossy(&output.stderr)
						.replace(&root.display().to_string(), "<ROOT>"),
					files,
				));
			}
			assert_eq!(
				results[0].0, results[1].0,
				"scenario {number} {name}: exit code"
			);
			assert_eq!(
				results[0].1, results[1].1,
				"scenario {number} {name}: standard output"
			);
			assert_eq!(
				results[0].2, results[1].2,
				"scenario {number} {name}: standard error"
			);
			// File contents may name the folder they were made in: compare after that is masked.
			let masked = |files: &BTreeMap<String, Vec<u8>>| -> BTreeMap<String, String> {
				files
					.iter()
					.map(|(name, bytes)| {
						(name.clone(), String::from_utf8_lossy(bytes).into_owned())
					})
					.collect()
			};
			assert_eq!(
				masked(&results[0].3),
				masked(&results[1].3),
				"scenario {number} {name}: files"
			);
		}
	}
}

#[test]
fn the_fake_engine_starts_quickly() {
	let begun = std::time::Instant::now();
	let output = Command::new(bin_path("fake-engine"))
		.arg("--version")
		.output()
		.unwrap();
	assert_eq!(
		String::from_utf8_lossy(&output.stdout),
		"remix-engine 0.1.0 (fa4e000)\n"
	);
	assert!(
		begun.elapsed() < std::time::Duration::from_millis(500),
		"{:?}",
		begun.elapsed()
	);
}
