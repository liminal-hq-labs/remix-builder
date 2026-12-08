// The Python engine as an oracle for WP-RMX-R7: `remix-image` on both engines, case by case, against the fake QEMU and a prepared FAT disk.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A package-owned runner in the manner of `r5_parity.rs` and `r6_parity.rs`: a case needs a synthetic fork disc, a kit made from it, a
//! remix folder for the `v86` target with its lock, a stage folder, an installed disk and a script for the fake QEMU of the test kit,
//! which the shared harness's `tests/diff/*.toml` cannot say. A case is a `[[case]]` table in `tests/r7-cases/*.toml`:
//!
//! - `name`; `features`: `all` (the default), `switch` (all and the fork's `addons-switch`) or `none`; `sets`: dotted scalar keys of
//!   `remix.toml` (the `v86` target, a pattern and a small disk are the defaults; `false` takes a default key out).
//! - `stage`: `crafted` (the default: an install CD and a payload written by the test) or `empty` (the engines build the install CD
//!   with their disc assemblers, and the stage folders are compared too). `payload`: `plain` or `addons` (the `OfferAddons` row).
//! - `disk`: the installed disk the fake's text stage leaves: `clean`, `addons`, `testboot`, `runonce`, `dirty-hive` or `none`.
//!   `logon`: `good`, `wrong-nonce`, `no-done`, `hang`. `text`: `install` or `hang`. `cold`: `desktop`, `exits`, `serial`; `desktop`: whether the fake's pictures look like one (default true).
//! - `args`: more arguments; `timeout`: `--timeout`; `kit`: `ok` or `missing`; `out`: `stage` to write over the stage; `expect_exit` (default 0), `expect_code` (the `[code]` standard error ends with).
//!
//! What is compared, for every run: the exit code, the event lines (the one wall-clock `built` and the stage timings masked), the
//! `[code]` of standard error and every file the output folder holds, byte for byte. A successful run's output is then read by
//! Quill's own reader (`quill_reader.py`). The Rust engine's own expectations are asserted whether or not the oracle runs
//! (`REMIX_REQUIRE_ORACLE=1` makes a missing oracle a failure).
#![cfg(unix)]

mod r3_common;
mod r5_common;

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

use r3_common::{disc_tools, repo};
use r5_common::ALL_FEATURES;

const MTOOLS: [&str; 6] = ["mformat", "mcopy", "mmd", "mdir", "mtype", "mdel"];
const FILE: &[u8] = b"readme text";
const DESKTOP: &str = "Control Panel\\Desktop";
const QUICK: &str = "[[\"wait\", 0.5], [\"exit\", 0]]";

fn sha(data: &[u8]) -> String {
	hex::encode(Sha256::digest(data))
}

fn text<'a>(case: &'a toml::Table, key: &str) -> Option<&'a str> {
	case.get(key).and_then(toml::Value::as_str)
}

fn run_and_wait(mut command: Command, limit: Duration) -> Option<std::process::ExitStatus> {
	let mut child = command.spawn().expect("the engine starts");
	let begun = Instant::now();
	loop {
		match child.try_wait().unwrap() {
			Some(status) => return Some(status),
			None if begun.elapsed() > limit => {
				let _ = child.kill();
				let _ = child.wait();
				return None;
			}
			None => std::thread::sleep(Duration::from_millis(20)),
		}
	}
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

/// The disk the fake text stage leaves: the payload's file and registry values, the first-logon log and the COM1 check's hives.
fn installed_disk(dir: &Path, kind: &str, nonce: &str) -> PathBuf {
	let image = dir.join("installed.img");
	fat_image(&image, 16);
	let environment = key(
		vec![("Path", sz("x"))]
			.into_iter()
			.chain((kind == "testboot").then_some(("REMIX_TESTBOOT", sz("1"))))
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
		if kind == "runonce" {
			vec![("RemixSetup", sz("cmd /c x"))]
		} else {
			vec![]
		},
		vec![],
	);
	let winlogon = key(
		vec![
			("AutoAdminLogon", sz("1")),
			("DefaultUserName", sz("Administrator")),
			("DefaultPassword", sz("pw")),
		],
		vec![],
	);
	let version = |children| key(vec![], vec![("CurrentVersion", key(vec![], children))]);
	let mut tree = vec![(
		"Microsoft",
		key(
			vec![],
			vec![
				("Windows", version(vec![("RunOnce", run_once)])),
				("Windows NT", version(vec![("Winlogon", winlogon)])),
			],
		),
	)];
	if kind == "addons" {
		tree.push((
			"Liminal HQ",
			key(
				vec![],
				vec![(
					"Afterglow Setup",
					key(vec![("OfferAddons", dword(0))], vec![]),
				)],
			),
		));
	}
	let mut software = build_hive(tree);
	if kind == "dirty-hive" {
		software[4..8].copy_from_slice(&7u32.to_le_bytes());
	}
	put(&image, "ReactOS/system32/config/SOFTWARE", &software, dir);
	put(&image, "ReactOS/system32/config/SYSTEM", &system, dir);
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
	let log = good_serial(nonce);
	put(&image, "ReactOS/Remix/remix.log", log.as_bytes(), dir);
	put(
		&image,
		"ReactOS/Remix/remix.done",
		format!("{nonce}\r\n").as_bytes(),
		dir,
	);
	image
}

fn good_serial(nonce: &str) -> String {
	format!(
		"remix: start {nonce}\r\nremix: status shortcut-01 {nonce} 0\r\nremix: done {nonce}\r\n"
	)
}

fn steps(serial: &str, wait: f64) -> String {
	format!(
		"[[\"serial\", {}], [\"wait\", {wait}], [\"exit\", 0]]",
		serde_json::to_string(serial).unwrap()
	)
}

// ---------------------------------------------------------------------------------------------------------------------------
// The shared part of a run: the disc, the kit and the remix folder

struct Suite {
	root: PathBuf,
	oracle: Option<Oracle>,
	disc: Option<PathBuf>,
	kits: BTreeMap<String, PathBuf>,
}

fn run_setup(oracle: Option<&Oracle>, work: &Path, argv: &[String]) -> std::process::Output {
	let mut command = match oracle {
		Some(oracle) => oracle.command(),
		None => Command::new(env!("CARGO_BIN_EXE_remix-engine")),
	};
	for (key, _) in std::env::vars_os() {
		if key.to_string_lossy().starts_with("REMIX_") {
			command.env_remove(key);
		}
	}
	command
		.arg("--work")
		.arg(work)
		.args(argv)
		.stdin(Stdio::null())
		.output()
		.expect("the setup command runs")
}

impl Suite {
	fn folder(&self, name: &str) -> PathBuf {
		let folder = self.root.join(name);
		std::fs::create_dir_all(&folder).unwrap();
		folder
	}

	fn disc(&mut self) -> PathBuf {
		if self.disc.is_none() {
			self.disc = Some(r5_common::disc(&self.folder("disc"), "trim", &[], &[]));
		}
		self.disc.clone().unwrap()
	}

	/// The kit of the synthetic disc with the features a case wants (the oracle makes it, when there is one).
	fn kit(&mut self, features: &str) -> PathBuf {
		if let Some(found) = self.kits.get(features) {
			return found.clone();
		}
		let iso = self.disc();
		let folder = self.folder(&format!("kit-{features}"));
		let plain = folder.join("plain.tar");
		let made = run_setup(
			self.oracle.as_ref(),
			&folder.join("work"),
			&[
				"kit".into(),
				"--iso".into(),
				iso.display().to_string(),
				"--out".into(),
				plain.display().to_string(),
			],
		);
		assert!(
			made.status.success(),
			"the kit could not be made: {}",
			String::from_utf8_lossy(&made.stderr)
		);
		let mut files = remix_engine::kit::kit::read_members(&plain).unwrap();
		files.remove("SHA256SUMS");
		let mut info: Value = serde_json::from_slice(&files["kit.json"]).unwrap();
		let mut list: Vec<String> = match features {
			"none" => Vec::new(),
			_ => ALL_FEATURES.iter().map(|name| name.to_string()).collect(),
		};
		if features == "switch" {
			list.push("addons-switch".into());
		}
		list.sort();
		info["features"] = json!(list);
		files.insert(
			"kit.json".into(),
			remix_engine::core::canonical::dumps_bytes(&info, false),
		);
		let kit = folder.join("kit.tar");
		remix_engine::kit::kit::write_tar(&kit, &files).unwrap();
		self.kits.insert(features.to_string(), kit.clone());
		kit
	}

	/// A remix folder for the `v86` target with its lock.
	fn remix(&mut self, case: &toml::Table, kit: &Path, name: &str) -> PathBuf {
		let iso = self.disc();
		let folder = self.folder(&format!("remix-{name}"));
		let mut sets: BTreeMap<String, Value> = BTreeMap::new();
		for (key, value) in [
			("recipe.extends", json!("base:afterglow")),
			("base.kind", json!("afterglow-fork")),
			(
				"base.iso_sha256",
				json!(remix_engine::core::hashing::sha256_file(&iso).unwrap()),
			),
			("base.iso_path", json!(iso.display().to_string())),
			("remix.title", json!("Test")),
			("remix.target", json!("v86")),
			("remix.pattern", json!("quill-tryme")),
			("image.size_mib", json!(256)),
			("image.chunk", json!(1_048_576)),
			("image.level", json!(3)),
		] {
			sets.insert(key.into(), value);
		}
		if let Some(given) = case.get("sets").and_then(toml::Value::as_table) {
			for (key, value) in given {
				// `false` takes a default key out.
				match value.as_bool() {
					Some(false) => sets.remove(key),
					_ => sets.insert(key.clone(), serde_json::to_value(value).unwrap()),
				};
			}
		}
		let mut sections: BTreeMap<String, Vec<String>> = BTreeMap::new();
		for (key, value) in &sets {
			let (section, field) = key.rsplit_once('.').unwrap_or(("", key));
			sections
				.entry(section.to_string())
				.or_default()
				.push(format!(
					"{field} = {}\n",
					serde_json::to_string(value).unwrap()
				));
		}
		let mut body = String::new();
		for (section, lines) in sections {
			body.push_str(&format!("[{section}]\n{}\n", lines.concat()));
		}
		std::fs::create_dir_all(folder.join(".remix")).unwrap();
		std::fs::write(folder.join(".remix/owned"), "owned\n").unwrap();
		std::fs::write(folder.join("remix.toml"), body).unwrap();
		let made = run_setup(
			self.oracle.as_ref(),
			&self.folder(&format!("lockwork-{name}")),
			&[
				"lock".into(),
				"--dir".into(),
				folder.display().to_string(),
				"--kit".into(),
				kit.display().to_string(),
			],
		);
		assert!(
			made.status.success(),
			"the remix could not be locked: {}",
			String::from_utf8_lossy(&made.stderr)
		);
		folder
	}
}

// ---------------------------------------------------------------------------------------------------------------------------
// One side of a case

struct Sandbox {
	root: PathBuf,
	args: Vec<String>,
	path: std::ffi::OsString,
	script: PathBuf,
}

#[allow(clippy::too_many_arguments)]
fn prepare(
	case: &toml::Table,
	which: &str,
	base: &Path,
	remix: &Path,
	kit: &Path,
	installed: Option<&Path>,
	nonce: &str,
	lock_sha: &str,
	kit_sha: &str,
) -> Sandbox {
	let root = base.join(which);
	let _ = std::fs::remove_dir_all(&root);
	for folder in ["work", "stage", "out"] {
		std::fs::create_dir_all(root.join(folder)).unwrap();
	}
	r3_common::copy_tree(remix, &root.join("remix"));
	let kit_here = if text(case, "kit") == Some("missing") {
		root.join("nokit.tar")
	} else {
		kit.to_path_buf()
	};
	if text(case, "stage") != Some("empty") {
		std::fs::write(root.join("stage/x.install-cd.iso"), b"install cd").unwrap();
		let mut registry = vec![
			json!({"hive": "default-user", "root": "HKCU", "key": DESKTOP, "name": "FontSmoothingType", "type": "REG_DWORD", "data": "2", "source": "x"}),
		];
		if text(case, "payload") == Some("addons") {
			registry.push(json!({"hive": "machine", "root": "HKLM", "key": "Software\\Liminal HQ\\Afterglow Setup", "name": "OfferAddons", "type": "REG_DWORD", "data": "0", "source": "trim.addons"}));
		}
		let payload = json!({
			"lock": {"sha256": lock_sha},
			"base": {"kit_sha256": kit_sha},
			"install": {
				"files": [{"path": "ReactOS/REMIX-README.txt", "sha256": sha(FILE)}],
				"registry": registry,
				"first_logon": {"actions": [{"id": "shortcut-01", "what": "x"}]},
			},
		});
		std::fs::write(root.join("stage/x.payload.json"), payload.to_string()).unwrap();
	}
	let logon = match text(case, "logon").unwrap_or("good") {
		"wrong-nonce" => steps(&good_serial("0123456789abcdef"), 2.5),
		"no-done" => steps(
			&format!("remix: start {nonce}\r\nremix: status shortcut-01 {nonce} 0\r\n"),
			2.5,
		),
		"hang" => "[[\"serial\", \"nothing yet\\n\"]]".to_string(),
		_ => steps(&good_serial(nonce), 2.5),
	};
	let text_stage = match (text(case, "text").unwrap_or("install"), installed) {
		("hang", _) | (_, None) => "[[\"serial\", \"booting\\n\"]]".to_string(),
		(_, Some(image)) => format!(
			"[[\"disk\", {}], [\"wait\", 0.5], [\"exit\", 0]]",
			serde_json::to_string(&image.display().to_string()).unwrap()
		),
	};
	let cold = match text(case, "cold").unwrap_or("desktop") {
		"exits" => "[[\"exit\", 0]]".to_string(),
		"serial" => "[[\"serial\", \"remix: start 1\\r\\n\"]]".to_string(),
		_ => "[]".to_string(),
	};
	let script = root.join("script.json");
	std::fs::write(
		&script,
		format!("{{\"text\": {text_stage}, \"gui\": {QUICK}, \"logon\": {logon}, \"cold\": {cold}, \"desktop\": {}}}", case.get("desktop").and_then(toml::Value::as_bool).unwrap_or(true)),
	)
	.unwrap();
	let bin = root.join("bin");
	std::fs::create_dir_all(&bin).unwrap();
	std::fs::copy(bin_path("fake-qemu"), bin.join("qemu-system-i386")).unwrap();
	let mut dirs = vec![bin];
	dirs.extend(std::env::split_paths(
		&std::env::var_os("PATH").unwrap_or_default(),
	));
	let mut args: Vec<String> = vec![
		"--work".into(),
		root.join("work").display().to_string(),
		"remix-image".into(),
		"--dir".into(),
		root.join("remix").display().to_string(),
		"--kit".into(),
		kit_here.display().to_string(),
		"--build".into(),
		root.join("stage").display().to_string(),
		"--out".into(),
		if text(case, "out") == Some("stage") {
			root.join("stage")
		} else {
			root.join("out")
		}
		.display()
		.to_string(),
		"--events".into(),
		"-".into(),
		"--allow-tcg".into(),
		"--extra".into(),
		"quill_commit=abc123".into(),
	];
	if let Some(seconds) = case.get("timeout").and_then(toml::Value::as_integer) {
		args.extend(["--timeout".into(), seconds.to_string()]);
	}
	for arg in case
		.get("args")
		.and_then(toml::Value::as_array)
		.into_iter()
		.flatten()
	{
		args.push(arg.as_str().unwrap().to_string());
	}
	Sandbox {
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

fn execute(mut command: Command, sandbox: &Sandbox, compare_stage: bool) -> Outcome {
	for (key, _) in std::env::vars_os() {
		let name = key.to_string_lossy();
		if (name.starts_with("REMIX_") && key != "REMIX_TOOLS_DIR") || name.starts_with("PYTHON") {
			command.env_remove(&key);
		}
	}
	let (out_path, err_path) = (
		sandbox.root.join("stdout.txt"),
		sandbox.root.join("stderr.txt"),
	);
	command
		.args(&sandbox.args)
		.env("PATH", &sandbox.path)
		.env("FAKE_QEMU_SCRIPT", &sandbox.script)
		.current_dir(&sandbox.root)
		.stdin(Stdio::null())
		.stdout(std::fs::File::create(&out_path).unwrap())
		.stderr(std::fs::File::create(&err_path).unwrap());
	let status = run_and_wait(command, Duration::from_secs(600));
	let mut files = BTreeMap::new();
	tree(&sandbox.root, "out", &mut files);
	if compare_stage {
		tree(&sandbox.root, "stage", &mut files);
	}
	Outcome {
		code: status.and_then(|status| status.code()),
		stdout: std::fs::read(out_path).unwrap(),
		stderr: std::fs::read(err_path).unwrap(),
		files,
	}
}

/// What may differ between two runs: the run folders' names, the sandbox's own path, the one wall-clock field and the whole seconds
/// each stage took.
fn masked(name: &str, bytes: &[u8], root: &Path) -> Vec<u8> {
	let mut text = String::from_utf8_lossy(bytes).into_owned();
	for variant in [
		root.display().to_string(),
		root.display().to_string().replace('\\', "/"),
	] {
		text = text.replace(&variant, "<ROOT>");
	}
	text = Regex::new(r"image-\d{8}-\d{6}-\d+")
		.unwrap()
		.replace_all(&text, "image-<stamp>")
		.into_owned();
	text = Regex::new(r#"(detail":"|\n)(py|rs)/work/"#)
		.unwrap()
		.replace_all(&text, "${1}<side>/work/")
		.into_owned();
	if name == "out/build-manifest.json" {
		let mut manifest: Value = serde_json::from_str(&text).expect("the build manifest is JSON");
		manifest["built"] = json!("");
		manifest["timings_seconds"] = json!({});
		text = canonical(&manifest);
	}
	text.into_bytes()
}

fn trailing_code(stderr: &[u8]) -> Option<String> {
	let text = String::from_utf8_lossy(stderr);
	let ending = Regex::new(r"\[([a-z]+\.[a-z_.]+)\]\s*$").unwrap();
	text.lines()
		.rev()
		.find_map(|line| ending.captures(line).map(|found| found[1].to_string()))
}

fn differences(py: &Outcome, rs: &Outcome, py_root: &Path, rs_root: &Path) -> Vec<String> {
	let mut problems = Vec::new();
	if py.code != rs.code {
		problems.push(format!(
			"exit code: python {:?}, rust {:?}",
			py.code, rs.code
		));
	}
	let (a, b) = (
		masked("stdout", &py.stdout, py_root),
		masked("stdout", &rs.stdout, rs_root),
	);
	if a != b {
		problems.push(format!(
			"event lines differ:\n   python:\n{}\n   rust:\n{}",
			String::from_utf8_lossy(&a),
			String::from_utf8_lossy(&b)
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

fn load_cases() -> Vec<(String, toml::Table)> {
	let mut files: Vec<PathBuf> =
		std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/r7-cases"))
			.unwrap()
			.map(|entry| entry.unwrap().path())
			.filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
			.collect();
	files.sort();
	let mut cases = Vec::new();
	for file in &files {
		let document: toml::Table = std::fs::read_to_string(file).unwrap().parse().unwrap();
		for case in document["case"].as_array().expect("[[case]] tables") {
			let case = case.as_table().unwrap().clone();
			cases.push((text(&case, "name").expect("a name").to_string(), case));
		}
	}
	cases
}

/// Quill's own reader on a finished output: it stages the parts and checks them.
fn quill_reads(oracle: &Oracle, out: &Path, scratch: &Path) -> Result<(), String> {
	let reader = repo().join("engine/tests/fixtures/quill-reader/quill_reader.py");
	let script = "import importlib.util, json, sys\n\
		spec = importlib.util.spec_from_file_location('quill_reader', sys.argv[1])\n\
		module = importlib.util.module_from_spec(spec)\n\
		spec.loader.exec_module(module)\n\
		manifest = module.stage(sys.argv[2], sys.argv[3])\n\
		problems = module.check(sys.argv[3], manifest)\n\
		print(json.dumps({'built': manifest['built'], 'quill': manifest['quill'], 'problems': problems}))\n";
	let output = oracle
		.python_command()
		.args(["-c", script])
		.arg(&reader)
		.arg(out)
		.arg(scratch.join("web"))
		.output()
		.expect("python runs");
	if !output.status.success() {
		return Err(String::from_utf8_lossy(&output.stderr).into_owned());
	}
	let answer: Value =
		serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())?;
	if answer["problems"]
		.as_array()
		.is_some_and(|list| !list.is_empty())
		|| answer["quill"] != "abc123"
	{
		return Err(answer.to_string());
	}
	Ok(())
}

fn case_dir(index: usize, name: &str) -> PathBuf {
	// Short, so the monitor socket stays where Python puts it (a Unix socket path holds about 100 bytes).
	let short: String = name
		.chars()
		.filter(char::is_ascii_alphanumeric)
		.take(6)
		.collect();
	let dir = std::env::temp_dir()
		.join(format!("r7-{}", std::process::id()))
		.join(format!("{index}{short}"));
	let _ = std::fs::remove_dir_all(&dir);
	std::fs::create_dir_all(&dir).unwrap();
	dir
}

#[test]
fn every_case_file_parses_and_names_are_unique() {
	let cases = load_cases();
	assert!(cases.len() >= 14, "{} cases", cases.len());
	let mut names: Vec<&String> = cases.iter().map(|(name, _)| name).collect();
	names.sort();
	names.dedup();
	assert_eq!(names.len(), cases.len());
}

#[test]
fn every_case_gives_the_python_engines_bytes() {
	if !disc_tools() || !tools_or_skip(&["cabextract", "zstd"]) || !tools_or_skip(&MTOOLS) {
		return;
	}
	let oracle = oracle();
	let root = tempfile::Builder::new()
		.prefix("r7-suite-")
		.tempdir()
		.unwrap();
	let mut suite = Suite {
		root: root.path().to_path_buf(),
		oracle: oracle.clone(),
		disc: None,
		kits: BTreeMap::new(),
	};
	// Everything shared is made first, then the cases run side by side (each is a minute of fake machines, not of work).
	let mut jobs = Vec::new();
	for (index, (name, case)) in load_cases().into_iter().enumerate() {
		if std::env::var("REMIX_R7_CASE").is_ok_and(|wanted| wanted != name) {
			continue;
		}
		let kit = suite.kit(text(&case, "features").unwrap_or("all"));
		let remix = suite.remix(&case, &kit, &name);
		let lock_sha =
			remix_engine::core::hashing::sha256_file(&remix.join("remix.lock.json")).unwrap();
		let kit_sha = remix_engine::core::hashing::sha256_file(&kit).unwrap();
		let nonce = sha(format!("{lock_sha}\n{kit_sha}\n").as_bytes())[..16].to_string();
		jobs.push((index, name, case, kit, remix, lock_sha, kit_sha, nonce));
	}
	let results: Vec<(String, Vec<String>)> = std::thread::scope(|scope| {
		let handles: Vec<_> = jobs
			.iter()
			.map(
				|(index, name, case, kit, remix, lock_sha, kit_sha, nonce)| {
					let oracle = oracle.clone();
					scope.spawn(move || {
						let base = case_dir(*index, name);
						let kind = text(case, "disk").unwrap_or("clean");
						let installed =
							(kind != "none").then(|| installed_disk(&base, kind, nonce));
						let rs_box = prepare(
							case,
							"rs",
							&base,
							remix,
							kit,
							installed.as_deref(),
							nonce,
							lock_sha,
							kit_sha,
						);
						let py_box = oracle.as_ref().map(|_| {
							prepare(
								case,
								"py",
								&base,
								remix,
								kit,
								installed.as_deref(),
								nonce,
								lock_sha,
								kit_sha,
							)
						});
						let stage = text(case, "stage") == Some("empty");
						let (rs, py) = std::thread::scope(|inner| {
							let rust_run = inner.spawn(|| {
								execute(
									Command::new(env!("CARGO_BIN_EXE_remix-engine")),
									&rs_box,
									stage,
								)
							});
							let python_run = match (&oracle, &py_box) {
								(Some(oracle), Some(py_box)) => Some(
									inner.spawn(move || execute(oracle.command(), py_box, stage)),
								),
								_ => None,
							};
							(
								rust_run.join().unwrap(),
								python_run.map(|run| run.join().unwrap()),
							)
						});
						let mut found = Vec::new();
						let expect = case
							.get("expect_exit")
							.and_then(toml::Value::as_integer)
							.unwrap_or(0) as i32;
						if rs.code != Some(expect) {
							found.push(format!(
								"rust exited {:?}, not {expect}: {}",
								rs.code,
								String::from_utf8_lossy(&rs.stderr)
							));
						}
						if let Some(code) = text(case, "expect_code") {
							let seen = trailing_code(&rs.stderr);
							if seen.as_deref() != Some(code) {
								found.push(format!("rust ended with {seen:?}, not [{code}]"));
							}
						}
						if expect == 0 {
							let kinds: Vec<String> = String::from_utf8_lossy(&rs.stdout)
								.lines()
								.filter_map(|line| serde_json::from_str::<Value>(line).ok())
								.map(|event| event["kind"].as_str().unwrap_or_default().to_string())
								.collect();
							if kinds.last().map(String::as_str) != Some("done") {
								found.push("done is not the last event".into());
							}
							if !rs.files.contains_key("out/parts/manifest.json") {
								found.push("the parts manifest is missing".into());
							}
						}
						if let (Some(py), Some(py_box)) = (&py, &py_box) {
							found.extend(differences(py, &rs, &py_box.root, &rs_box.root));
						}
						let wants_quill = expect == 0
							&& case.get("quill").and_then(toml::Value::as_bool) == Some(true);
						if let (Some(oracle), true) = (oracle.as_ref(), wants_quill)
							&& let Err(why) =
								quill_reads(oracle, &rs_box.root.join("out"), &rs_box.root)
						{
							found.push(format!("Quill's reader refuses the Rust output: {why}"));
						}
						if found.is_empty() {
							let _ = std::fs::remove_dir_all(&base);
						} else {
							found.push(format!("(both runs are kept in {})", base.display()));
						}
						(name.clone(), found)
					})
				},
			)
			.collect();
		handles
			.into_iter()
			.map(|handle| handle.join().unwrap())
			.collect()
	});
	let mut failures = Vec::new();
	for (name, found) in &results {
		if found.is_empty() {
			eprintln!(
				"ok      {name}: {}",
				if oracle.is_some() {
					"Rust and Python agree"
				} else {
					"Rust only (no oracle here)"
				}
			);
		} else {
			failures.push(format!("{name}:\n - {}", found.join("\n - ")));
		}
	}
	assert!(
		failures.is_empty(),
		"{} of {} cases differ:\n{}",
		failures.len(),
		results.len(),
		failures.join("\n\n")
	);
	let _ = find_tool("zstd");
}

/// The steps after the install, on a copy of `golden` by each engine: the zeroing of free clusters, the normal form and the parts. The
/// two images and every part must be equal. Returns the image's SHA-256.
fn post_install_agrees(
	oracle: &Oracle,
	golden: &Path,
	scratch: &Path,
	chunk: u64,
	level: i64,
) -> String {
	let (first, second) = (scratch.join("py.img"), scratch.join("rs.img"));
	remix_engine::image::zerofree::copy_sparse(golden, &first).unwrap();
	remix_engine::image::zerofree::copy_sparse(golden, &second).unwrap();
	let py_parts = scratch.join("py-parts");
	let script = "import sys\nfrom pathlib import Path\n\
		from remix_engine.image.zerofree import zero_free_clusters\n\
		from remix_engine.image.normalform import apply_normal_form\n\
		from remix_engine.image.parts import make_parts\n\
		image, out = Path(sys.argv[1]), Path(sys.argv[2])\n\
		out.mkdir()\n\
		zero_free_clusters(image)\n\
		apply_normal_form(image, 1796083200)\n\
		make_parts(image, out, int(sys.argv[3]), int(sys.argv[4]), normal_form=1)\n";
	let done = oracle
		.python_command()
		.args(["-c", script])
		.arg(&first)
		.arg(&py_parts)
		.arg(chunk.to_string())
		.arg(level.to_string())
		.output()
		.unwrap();
	assert!(
		done.status.success(),
		"{}",
		String::from_utf8_lossy(&done.stderr)
	);
	let runner: std::sync::Arc<dyn remix_engine::host::process::ToolRunner> =
		std::sync::Arc::new(remix_engine::host::process::SystemRunner::new(
			std::sync::Arc::new(remix_engine::host::memory::Memory::new()),
		));
	let zstd = remix_engine::image::parts::Zstd::at(find_tool("zstd").unwrap(), runner);
	remix_engine::image::zerofree::zero_free_clusters(&second, None).unwrap();
	remix_engine::image::normalform::apply_normal_form(
		&second,
		remix_engine::delta::build::EPOCH,
		None,
	)
	.unwrap();
	let rs_parts = scratch.join("rs-parts");
	std::fs::create_dir(&rs_parts).unwrap();
	remix_engine::image::parts::make_parts(
		&zstd,
		&second,
		&rs_parts,
		chunk,
		level,
		None,
		Some(1),
		None,
	)
	.unwrap();
	let (one, two) = (
		remix_engine::core::hashing::sha256_file(&first).unwrap(),
		remix_engine::core::hashing::sha256_file(&second).unwrap(),
	);
	assert_eq!(one, two, "the normalised images differ");
	let mut found = 0;
	for entry in std::fs::read_dir(&py_parts).unwrap().flatten() {
		let name = entry.file_name();
		assert!(
			std::fs::read(entry.path()).unwrap() == std::fs::read(rs_parts.join(&name)).unwrap(),
			"the part {name:?} differs"
		);
		found += 1;
	}
	assert_eq!(found, std::fs::read_dir(&rs_parts).unwrap().count());
	one
}

#[test]
fn the_zero_free_step_the_normal_form_and_the_parts_equal_the_python_engines() {
	if !tools_or_skip(&MTOOLS) || !tools_or_skip(&["zstd"]) {
		return;
	}
	let Some(oracle) = oracle() else { return };
	let dir = tempfile::tempdir().unwrap();
	let golden = remix_engine_testkit::image::build_image(
		dir.path(),
		"golden.img",
		1_000_000_000,
		64,
		"PAGEFILE.SYS",
	);
	post_install_agrees(&oracle, &golden, dir.path(), 1_048_576, 3);
}

// ---- a real installed disk (local only) --------------------------------------------------------------------------------------------------

/// A real install of `quill-tryme` (`REMIX_R7_GOLDEN`, the raw disk `remix-image --keep-image` leaves in `$REMIX_WORK/images/`): the
/// steps after the install on a copy by each engine, with the recipe's own chunk (8 MiB) and level (19). Two real installs are never
/// the same disk (the disk signature, the volume serial, the hives' GUIDs and the logs differ; Python against Python differs as much
/// as Python against Rust), so the comparison starts from one installed disk. Run by hand: `REMIX_R7_GOLDEN=... REMIX_ENGINE_ORACLE=
/// engine/src cargo test -p remix-engine --test r7_parity -- --ignored --nocapture`.
#[test]
#[ignore = "needs a real installed disk (REMIX_R7_GOLDEN, about 4 GiB sparse) and the oracle"]
fn the_steps_after_a_real_install_equal_the_python_engines() {
	let oracle = oracle().expect("the oracle");
	let golden = std::env::var_os("REMIX_R7_GOLDEN")
		.map(PathBuf::from)
		.expect("REMIX_R7_GOLDEN names an installed raw disk");
	let scratch = std::env::var_os("REMIX_R7_SCRATCH")
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from("/mnt/games/scratch/remix-builder/r7-proxy/post"));
	let _ = std::fs::remove_dir_all(&scratch);
	std::fs::create_dir_all(&scratch).unwrap();
	let sha256 = post_install_agrees(&oracle, &golden, &scratch, 8_388_608, 19);
	eprintln!("the normalised image's SHA-256 from both engines: {sha256}");
}
