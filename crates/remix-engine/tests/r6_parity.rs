// The Python engine as an oracle for WP-RMX-R6: the test boot against the fake QEMU, on both engines, in the same scenarios.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Each scenario builds a remix folder, a stage folder (install CD, published disc, payload manifest) and a script for the fake
//! QEMU of the test kit, then runs `remix-verify` on the Rust engine and, when the oracle is there, on the Python engine too, each in
//! a sandbox of its own. The exit code, the event lines, the `[code]` of standard error and every file the run wrote (the report,
//! the screenshots, the logs) are compared; run folder names and whole seconds are masked. The Rust engine's own expectations
//! (exit code and outcome) are asserted whether or not the oracle runs, so macOS and Windows, which have no Python engine, still run
//! the scenarios that need no mtools. A package-owned runner like `r3_parity.rs`: the shared harness's case files cannot hold a
//! binary disk image, a script or an executable `qemu-system-i386` on `PATH`.
//!
//! The oracle runs when `REMIX_ENGINE_ORACLE` names `engine/src`; the scenarios that need mtools skip without it (an error with
//! `REMIX_REQUIRE_TOOLS=1`). The cancel scenario has no Python half: the Python engine has no cancel (a stop asked for kills it).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use regex_lite::Regex;
use remix_engine_testkit::fat::{fat_image, put};
use remix_engine_testkit::json::canonical;
use remix_engine_testkit::oracle::{Oracle, oracle};
use remix_engine_testkit::regf::{build_hive, dword, key, sz};
use remix_engine_testkit::{bin_path, find_tool, tools_or_skip};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// A stage that ends by itself. A short wait first: the Python engine looks for the socket file before it asks whether QEMU is
/// still there, so a fake that binds and exits within microseconds can be seen as one that never started.
const QUICK: &str = "[[\"wait\", 0.5], [\"exit\", 0]]";
const MTOOLS: [&str; 6] = ["mformat", "mcopy", "mmd", "mdir", "mtype", "mdel"];
const LOCK_TEXT: &[u8] = b"{\"remix\": \"lock\"}\n";
const FILE: &[u8] = b"readme text";
const DESKTOP: &str = "Control Panel\\Desktop";
const START: &str = "Documents and Settings/Default User/Start Menu/Programs";

fn sha(data: &[u8]) -> String {
	hex::encode(Sha256::digest(data))
}

fn kit() -> String {
	"b".repeat(64)
}

fn nonce() -> String {
	sha(format!("{}\n{}\n", sha(LOCK_TEXT), kit()).as_bytes())[..16].to_string()
}

fn good_serial() -> String {
	let n = nonce();
	format!("remix: start {n}\r\nremix: status shortcut-01 {n} 0\r\nremix: done {n}\r\n")
}

// ---------------------------------------------------------------------------------------------------------------------------
// The installed disk

fn user_hive() -> Vec<u8> {
	let desktop = key(vec![("FontSmoothingType", dword(2))], vec![]);
	build_hive(vec![(
		"Control Panel",
		key(vec![], vec![("Desktop", desktop)]),
	)])
}

/// A shortcut whose LinkInfo block names `target` as its local path.
fn link(target: &str) -> Vec<u8> {
	let base_offset = 28u32;
	let suffix_offset = base_offset + target.len() as u32 + 1;
	let mut info = Vec::new();
	for word in [suffix_offset + 1, 28, 1, 0, base_offset, 0, suffix_offset] {
		info.extend_from_slice(&word.to_le_bytes());
	}
	info.extend_from_slice(target.as_bytes());
	info.extend_from_slice(&[0, 0]);
	let mut data = vec![0u8; 0x4C];
	data[0] = 0x4C;
	data[0x14] = 2;
	data.extend(info);
	data
}

fn mdel(image: &Path, name: &str) {
	let output = Command::new(find_tool("mdel").unwrap())
		.env("MTOOLS_SKIP_CHECK", "1")
		.args([
			"-i",
			&remix_engine_testkit::fat::spec(image),
			&format!("::/{name}"),
		])
		.output()
		.unwrap();
	assert!(output.status.success());
}

#[derive(Clone, Copy, PartialEq)]
enum Disk {
	/// Nothing: the scenario never gets to read one.
	None,
	/// The payload's file, the hives and the first-logon log.
	Clean,
	/// The same, with a file, a folder, a registry value and a shortcut the trim promised to leave off.
	Trimmed,
}

fn installed_disk(dir: &Path, kind: Disk) -> PathBuf {
	let image = dir.join("installed.img");
	fat_image(&image, 16);
	let software = if kind == Disk::Trimmed {
		build_hive(vec![(
			"Remix",
			key(vec![], vec![("Old", key(vec![("", sz("here"))], vec![]))]),
		)])
	} else {
		build_hive(vec![(
			"Remix",
			key(vec![], vec![("New", key(vec![("", sz("x"))], vec![]))]),
		)])
	};
	put(&image, "ReactOS/system32/config/SOFTWARE", &software, dir);
	put(&image, "ReactOS/REMIX-README.txt", FILE, dir);
	put(
		&image,
		"Documents and Settings/Default User/NTUSER.DAT",
		&user_hive(),
		dir,
	);
	put(
		&image,
		"Documents and Settings/Admin/NTUSER.DAT",
		&user_hive(),
		dir,
	);
	put(
		&image,
		"ReactOS/Remix/remix.log",
		good_serial().as_bytes(),
		dir,
	);
	put(
		&image,
		"ReactOS/Remix/remix.done",
		format!("{}\r\n", nonce()).as_bytes(),
		dir,
	);
	if kind == Disk::Trimmed {
		put(&image, "ReactOS/system32/notepad.exe", b"notepad", dir);
		put(
			&image,
			&format!("{START}/Accessories/Notepad.lnk"),
			&link("C:\\ReactOS\\system32\\notepad.exe"),
			dir,
		);
		put(&image, &format!("{START}/Startup/.keep"), b"", dir);
		mdel(&image, &format!("{START}/Startup/.keep"));
		put(&image, "ReactOS/system32/sol.exe", b"cards", dir);
		put(&image, "ReactOS/system32/gecko/xul.dll", b"gecko", dir);
		put(
			&image,
			&format!("{START}/Games/Spider.lnk"),
			&link("C:\\ReactOS\\system32\\spider.exe"),
			dir,
		);
	}
	image
}

// ---------------------------------------------------------------------------------------------------------------------------
// A scenario

struct Scenario {
	name: &'static str,
	/// The fake QEMU's steps for each stage (JSON).
	text: String,
	gui: String,
	logon: String,
	disk: Disk,
	/// `--timeout`, when the scenario has one.
	timeout: Option<u32>,
	/// The payload carries an `install.trim`.
	trim: bool,
	/// The exit code both engines must give.
	exit: i32,
	/// The report's outcome.
	outcome: &'static str,
	/// The report's `error`, when it fails.
	error: Option<&'static str>,
	/// Whether the scenario reads the installed disk (needs mtools).
	needs_mtools: bool,
}

fn steps(serial: &str, wait: f64) -> String {
	format!(
		"[[\"serial\", {}], [\"wait\", {wait}], [\"exit\", 0]]",
		serde_json::to_string(serial).unwrap()
	)
}

struct Sandbox {
	root: PathBuf,
	work: PathBuf,
	args: Vec<String>,
	out: PathBuf,
	path: std::ffi::OsString,
	script: PathBuf,
}

fn copy_fake_qemu(root: &Path) -> PathBuf {
	let bin = root.join("bin");
	std::fs::create_dir_all(&bin).unwrap();
	let target = bin.join(format!("qemu-system-i386{}", std::env::consts::EXE_SUFFIX));
	std::fs::copy(bin_path("fake-qemu"), &target).unwrap();
	bin
}

fn prepare(scenario: &Scenario, which: &str, base: &Path, installed: Option<&Path>) -> Sandbox {
	let root = base.join(which);
	let _ = std::fs::remove_dir_all(&root);
	for folder in ["work", "remix", "stage", "out"] {
		std::fs::create_dir_all(root.join(folder)).unwrap();
	}
	std::fs::write(root.join("remix/remix.lock.json"), LOCK_TEXT).unwrap();
	std::fs::write(root.join("kit.tar"), b"kit").unwrap();
	std::fs::write(root.join("stage/x.install-cd.iso"), b"install cd").unwrap();
	std::fs::write(root.join("stage/x.iso"), b"published").unwrap();
	let mut install = json!({
		"files": [{"path": "ReactOS/REMIX-README.txt", "sha256": sha(FILE)}],
		"registry": [{"hive": "default-user", "root": "HKCU", "key": DESKTOP, "name": "FontSmoothingType", "type": "REG_DWORD", "data": "2", "source": "x"}],
		"first_logon": {"actions": [{"id": "shortcut-01", "what": "x"}]},
	});
	if scenario.trim {
		install["trim"] = json!({
			"profile": "compact",
			"groups": ["games"],
			"removed": [{"path": "ReactOS/system32/sol.exe", "sha256": "0".repeat(64), "size": 1, "component": "reactos"}],
			"absent": ["ReactOS/system32/gecko"],
			"registry_removed": [{"hive": "machine", "key": "SOFTWARE\\Remix\\Old", "name": ""}],
		});
	}
	let payload = json!({"lock": {"sha256": sha(LOCK_TEXT)}, "base": {"kit_sha256": kit()}, "install": install});
	std::fs::write(root.join("stage/x.payload.json"), payload.to_string()).unwrap();
	let text = match installed {
		Some(image) => format!(
			"[[\"disk\", {}], [\"wait\", 0.5], [\"exit\", 0]]",
			serde_json::to_string(&image.display().to_string()).unwrap()
		),
		None => scenario.text.clone(),
	};
	let text = if scenario.disk == Disk::None {
		scenario.text.clone()
	} else {
		text
	};
	let script = root.join("script.json");
	std::fs::write(
		&script,
		format!(
			"{{\"text\": {text}, \"gui\": {}, \"logon\": {}}}",
			scenario.gui, scenario.logon
		),
	)
	.unwrap();
	let bin = copy_fake_qemu(&root);
	let mut dirs = vec![bin];
	dirs.extend(std::env::split_paths(
		&std::env::var_os("PATH").unwrap_or_default(),
	));
	let mut args: Vec<String> = [
		"--work",
		&root.join("work").display().to_string(),
		"remix-verify",
		"--dir",
	]
	.map(String::from)
	.into();
	args.extend([
		root.join("remix").display().to_string(),
		"--kit".into(),
		root.join("kit.tar").display().to_string(),
		"--build".into(),
		root.join("stage").display().to_string(),
		"--out".into(),
		root.join("out").display().to_string(),
		"--events".into(),
		"-".into(),
		"--allow-tcg".into(),
	]);
	if let Some(seconds) = scenario.timeout {
		args.extend(["--timeout".into(), seconds.to_string()]);
	}
	Sandbox {
		out: root.join("out"),
		work: root.join("work"),
		path: std::env::join_paths(dirs).unwrap(),
		script,
		args,
		root,
	}
}

struct Outcome {
	code: Option<i32>,
	stdout: Vec<u8>,
	stderr: Vec<u8>,
	files: BTreeMap<String, Vec<u8>>,
}

fn tree(root: &Path, relative: &str, out: &mut BTreeMap<String, Vec<u8>>) {
	let path = root.join(relative);
	if path.is_dir() {
		for entry in std::fs::read_dir(&path).unwrap().flatten() {
			tree(
				root,
				&format!("{relative}/{}", entry.file_name().to_string_lossy()),
				out,
			);
		}
	} else if path.is_file() {
		out.insert(relative.to_string(), std::fs::read(&path).unwrap());
	}
}

fn execute(mut command: Command, sandbox: &Sandbox) -> Outcome {
	for (key, _) in std::env::vars_os() {
		if key.to_string_lossy().starts_with("REMIX_") && key != "REMIX_TOOLS_DIR" {
			command.env_remove(&key);
		}
	}
	for (key, _) in std::env::vars_os() {
		if key.to_string_lossy().starts_with("PYTHON") {
			command.env_remove(&key);
		}
	}
	let (out_path, err_path) = (
		sandbox.root.join("stdout.txt"),
		sandbox.root.join("stderr.txt"),
	);
	let mut child = command
		.args(&sandbox.args)
		.env("PATH", &sandbox.path)
		.env("FAKE_QEMU_SCRIPT", &sandbox.script)
		.current_dir(&sandbox.root)
		.stdin(Stdio::null())
		.stdout(std::fs::File::create(&out_path).unwrap())
		.stderr(std::fs::File::create(&err_path).unwrap())
		.spawn()
		.expect("the engine starts");
	let begun = Instant::now();
	let status = loop {
		match child.try_wait().unwrap() {
			Some(status) => break Some(status),
			None if begun.elapsed() > Duration::from_secs(240) => {
				let _ = child.kill();
				let _ = child.wait();
				break None;
			}
			None => std::thread::sleep(Duration::from_millis(20)),
		}
	};
	let mut files = BTreeMap::new();
	tree(&sandbox.root, "out", &mut files);
	Outcome {
		code: status.and_then(|status| status.code()),
		stdout: std::fs::read(out_path).unwrap(),
		stderr: std::fs::read(err_path).unwrap(),
		files,
	}
}

fn rust(sandbox: &Sandbox) -> Outcome {
	execute(Command::new(env!("CARGO_BIN_EXE_remix-engine")), sandbox)
}

fn python(oracle: &Oracle, sandbox: &Sandbox) -> Outcome {
	execute(oracle.command(), sandbox)
}

/// What may differ between two runs: the run folders' names, the whole seconds each stage took and the sandbox's own path.
fn masked(name: &str, bytes: &[u8], root: &Path) -> Vec<u8> {
	let mut text = String::from_utf8_lossy(bytes).into_owned();
	for variant in [
		root.display().to_string(),
		root.display().to_string().replace('\\', "/"),
	] {
		text = text.replace(&variant, "<ROOT>");
	}
	text = Regex::new(r"run-\d{8}-\d{6}-\d+")
		.unwrap()
		.replace_all(&text, "run-<stamp>")
		.into_owned();
	// The last 400 characters of a log can start in the middle of a run folder's name.
	text = Regex::new(r#"(detail":"|\n)\d+/machines/"#)
		.unwrap()
		.replace_all(&text, "${1}<pid>/machines/")
		.into_owned();
	text = Regex::new(r#"(detail":"|\n)(py|rs)/work/"#)
		.unwrap()
		.replace_all(&text, "${1}<side>/work/")
		.into_owned();
	if name == "stdout" {
		// The report's own hash moves with the seconds in it.
		let report =
			Regex::new(r#""kind_of":"report","path":"report.json","sha256":"[0-9a-f]+""#).unwrap();
		text = report
			.replace_all(
				&text,
				r#""kind_of":"report","path":"report.json","sha256":"<sha>""#,
			)
			.into_owned();
	}
	if name == "out/report.json" {
		let mut report: Value = serde_json::from_str(&text).expect("the report is JSON");
		for stage in report["stages"].as_array_mut().into_iter().flatten() {
			stage["seconds"] = json!(0);
		}
		text = canonical(&report);
	}
	text.into_bytes()
}

fn trailing_code(stderr: &[u8]) -> Option<String> {
	let text = String::from_utf8_lossy(stderr);
	let last = text.lines().rev().find(|line| !line.trim().is_empty())?;
	Regex::new(r"\[([A-Za-z0-9._-]+)\]\s*$")
		.unwrap()
		.captures(last)
		.map(|found| found[1].to_string())
}

fn differences(py: &Outcome, rs: &Outcome, py_root: &Path, rs_root: &Path) -> Vec<String> {
	let mut problems = Vec::new();
	if py.code != rs.code {
		problems.push(format!(
			"exit code: python {:?}, rust {:?}",
			py.code, rs.code
		));
	}
	if masked("stdout", &py.stdout, py_root) != masked("stdout", &rs.stdout, rs_root) {
		problems.push(format!(
			"event lines differ:\n   python:\n{}\n   rust:\n{}",
			String::from_utf8_lossy(&masked("stdout", &py.stdout, py_root)),
			String::from_utf8_lossy(&masked("stdout", &rs.stdout, rs_root))
		));
	}
	let (a, b) = (trailing_code(&py.stderr), trailing_code(&rs.stderr));
	if a != b {
		problems.push(format!("standard error's [code]: python {a:?}, rust {b:?}"));
	}
	let names: std::collections::BTreeSet<&String> =
		py.files.keys().chain(rs.files.keys()).collect();
	for name in names {
		match (py.files.get(name), rs.files.get(name)) {
			(Some(a), Some(b)) => {
				let (a, b) = (masked(name, a, py_root), masked(name, b, rs_root));
				if a != b {
					let at = a
						.iter()
						.zip(&b)
						.position(|(x, y)| x != y)
						.unwrap_or(a.len().min(b.len()));
					problems.push(format!(
						"{name} differs at byte {at} (python {} bytes, rust {} bytes)\n      python: {:?}\n      rust:   {:?}",
						a.len(),
						b.len(),
						String::from_utf8_lossy(&a[at.saturating_sub(30)..(at + 60).min(a.len())]),
						String::from_utf8_lossy(&b[at.saturating_sub(30)..(at + 60).min(b.len())]),
					));
				}
			}
			(Some(_), None) => problems.push(format!("{name} is written by python only")),
			(None, Some(_)) => problems.push(format!("{name} is written by rust only")),
			(None, None) => {}
		}
	}
	problems
}

fn event_kinds(stdout: &[u8]) -> Vec<String> {
	String::from_utf8_lossy(stdout)
		.lines()
		.filter_map(|line| serde_json::from_str::<Value>(line).ok())
		.map(|event| event["kind"].as_str().unwrap_or_default().to_string())
		.collect()
}

fn scenario_dir(name: &str) -> PathBuf {
	// Short, so the monitor socket stays where Python puts it (a Unix socket path holds about 100 bytes).
	let short: String = name
		.trim_start_matches("r6-")
		.chars()
		.filter(|c| *c != '-')
		.take(8)
		.collect();
	let dir = std::env::temp_dir()
		.join(format!("r6-{}", std::process::id()))
		.join(short);
	let _ = std::fs::remove_dir_all(&dir);
	std::fs::create_dir_all(&dir).unwrap();
	dir
}

/// Runs a scenario: the Rust engine always, the Python one when it can, and the two compared.
fn check(scenario: Scenario) {
	if scenario.needs_mtools && !tools_or_skip(&MTOOLS) {
		return;
	}
	let base = scenario_dir(scenario.name);
	let installed = (scenario.disk != Disk::None).then(|| installed_disk(&base, scenario.disk));
	let rs_box = prepare(&scenario, "rs", &base, installed.as_deref());
	let oracle = oracle();
	let py_box = oracle
		.as_ref()
		.map(|_| prepare(&scenario, "py", &base, installed.as_deref()));
	let (rs, py) = std::thread::scope(|scope| {
		let rust_run = scope.spawn(|| rust(&rs_box));
		let python_run = match (&oracle, &py_box) {
			(Some(oracle), Some(py_box)) => Some(scope.spawn(move || python(oracle, py_box))),
			_ => None,
		};
		(
			rust_run.join().unwrap(),
			python_run.map(|run| run.join().unwrap()),
		)
	});
	let stderr = String::from_utf8_lossy(&rs.stderr).into_owned();
	assert_eq!(
		rs.code,
		Some(scenario.exit),
		"{}: the Rust engine's exit code; stderr:\n{stderr}",
		scenario.name
	);
	let report: Value = serde_json::from_slice(
		rs.files
			.get("out/report.json")
			.expect("the report is written"),
	)
	.expect("the report is JSON");
	assert_eq!(
		report["outcome"], scenario.outcome,
		"{}: {report}",
		scenario.name
	);
	assert_eq!(
		report["error"].as_str(),
		scenario.error,
		"{}: {report}",
		scenario.name
	);
	let kinds = event_kinds(&rs.stdout);
	assert_eq!(
		kinds.last().map(String::as_str),
		Some("done"),
		"{}: done is the last event",
		scenario.name
	);
	if let (Some(py), Some(py_box)) = (py, py_box) {
		let problems = differences(&py, &rs, &py_box.root, &rs_box.root);
		assert!(
			problems.is_empty(),
			"{}: the engines differ (both runs are kept in {}):\n - {}",
			scenario.name,
			base.display(),
			problems.join("\n - ")
		);
		println!(
			"ok      {}: Rust and Python agree ({} files, {} events)",
			scenario.name,
			rs.files.len(),
			kinds.len()
		);
	} else {
		println!("ok      {}: Rust only (no oracle here)", scenario.name);
	}
	let _ = std::fs::remove_dir_all(&base);
	let _ = &rs_box.work;
	let _ = &rs_box.out;
}

fn scenario(name: &'static str) -> Scenario {
	Scenario {
		name,
		text: QUICK.into(),
		gui: QUICK.into(),
		logon: steps(&good_serial(), 20.0),
		disk: Disk::Clean,
		timeout: None,
		trim: false,
		exit: 0,
		outcome: "verified",
		error: None,
		needs_mtools: true,
	}
}

#[test]
fn r6_a_good_run() {
	check(scenario("r6-good-run"));
}

#[test]
fn r6_a_logon_with_the_wrong_nonce() {
	let bad = good_serial().replace(&nonce(), "0123456789abcdef");
	check(Scenario {
		logon: steps(&bad, 2.5),
		exit: 1,
		outcome: "failed",
		error: Some("logon.failed"),
		..scenario("r6-wrong-nonce")
	});
}

#[test]
fn r6_a_logon_that_never_reports_done() {
	let n = nonce();
	let partial = format!("remix: start {n}\r\nremix: status shortcut-01 {n} 0\r\n");
	check(Scenario {
		logon: steps(&partial, 2.5),
		exit: 1,
		outcome: "failed",
		error: Some("logon.failed"),
		..scenario("r6-no-done")
	});
}

#[test]
fn r6_a_trim_the_disk_does_not_keep() {
	check(Scenario {
		logon: steps(&good_serial(), 2.5),
		disk: Disk::Trimmed,
		trim: true,
		exit: 1,
		outcome: "failed",
		error: Some("logon.failed"),
		..scenario("r6-trim-failure")
	});
}

#[test]
fn r6_a_timeout_in_the_first_stage() {
	check(Scenario {
		text: "[[\"serial\", \"booting\\n\"]]".into(),
		disk: Disk::None,
		timeout: Some(2),
		exit: 1,
		outcome: "failed",
		error: Some("boot.timeout"),
		needs_mtools: false,
		..scenario("r6-timeout")
	});
}

#[test]
fn r6_a_timeout_in_the_logon_stage() {
	check(Scenario {
		logon: "[[\"serial\", \"nothing yet\\n\"]]".into(),
		timeout: Some(2),
		exit: 1,
		outcome: "failed",
		error: Some("boot.timeout"),
		..scenario("r6-logon-timeout")
	});
}

#[test]
fn r6_a_qemu_that_fails() {
	check(Scenario {
		text: "[[\"wait\", 0.5], [\"exit\", 3]]".into(),
		disk: Disk::None,
		exit: 1,
		outcome: "failed",
		error: Some("logon.failed"),
		needs_mtools: false,
		..scenario("r6-qemu-error")
	});
}

/// A stop asked for ends QEMU, writes no report and ends the event stream with `done` `cancelled`, exit 130. The Python engine has
/// no cancel, so there is no oracle half.
#[cfg(unix)]
#[test]
fn r6_cancel() {
	let base = scenario_dir("r6-cancel");
	let hang = Scenario {
		text: "[[\"serial\", \"booting\\n\"]]".into(),
		disk: Disk::None,
		needs_mtools: false,
		..scenario("r6-cancel")
	};
	let sandbox = prepare(&hang, "rs", &base, None);
	let (out_path, err_path) = (
		sandbox.root.join("stdout.txt"),
		sandbox.root.join("stderr.txt"),
	);
	let mut child = Command::new(env!("CARGO_BIN_EXE_remix-engine"))
		.args(&sandbox.args)
		.env("PATH", &sandbox.path)
		.env("FAKE_QEMU_SCRIPT", &sandbox.script)
		.stdin(Stdio::null())
		.stdout(std::fs::File::create(&out_path).unwrap())
		.stderr(std::fs::File::create(&err_path).unwrap())
		.spawn()
		.unwrap();
	// Wait until QEMU is up (its pid file is written), then ask the engine to stop.
	let pid_file = || {
		let runs = std::fs::read_dir(sandbox.work.join("vm"))
			.ok()?
			.flatten()
			.next()?
			.path();
		std::fs::read_to_string(runs.join("machines/text/vm.pid"))
			.ok()?
			.trim()
			.parse::<i32>()
			.ok()
	};
	let begun = Instant::now();
	let qemu = loop {
		if let Some(pid) = pid_file() {
			break pid;
		}
		assert!(
			begun.elapsed() < Duration::from_secs(30),
			"QEMU never started"
		);
		std::thread::sleep(Duration::from_millis(50));
	};
	std::thread::sleep(Duration::from_millis(500));
	let engine = nix::unistd::Pid::from_raw(child.id() as i32);
	nix::sys::signal::kill(engine, nix::sys::signal::Signal::SIGTERM).unwrap();
	let status = loop {
		if let Some(status) = child.try_wait().unwrap() {
			break status;
		}
		assert!(
			begun.elapsed() < Duration::from_secs(60),
			"the engine did not stop"
		);
		std::thread::sleep(Duration::from_millis(50));
	};
	assert_eq!(
		status.code(),
		Some(130),
		"stderr:\n{}",
		std::fs::read_to_string(&err_path).unwrap()
	);
	let events = std::fs::read_to_string(&out_path).unwrap();
	let last: Value = serde_json::from_str(events.lines().last().unwrap()).unwrap();
	assert_eq!(
		(last["kind"].as_str(), last["outcome"].as_str()),
		(Some("done"), Some("cancelled")),
		"{events}"
	);
	assert!(!sandbox.out.join("report.json").exists());
	assert!(
		nix::sys::signal::kill(nix::unistd::Pid::from_raw(qemu), None).is_err()
			|| !std::path::Path::new(&format!("/proc/{qemu}")).exists()
			|| cfg!(not(target_os = "linux")),
		"QEMU (pid {qemu}) is still there"
	);
	let _ = std::fs::remove_dir_all(&base);
}
