// The Python engine as an oracle for WP-RMX-R5: `remix-iso` on both engines, case by case, the whole stage folder compared byte for byte.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The package's own runner, in the manner of `r3_parity.rs` and `r4_parity.rs`: a build needs a base disc, a kit made from it (with the
//! kit features the case asks for), a remix folder with its lock and a stage folder, which the shared harness's `tests/diff/*.toml` cannot
//! say. A case is a `[[case]]` table in `tests/r5-cases/*.toml`:
//!
//! - `name`; `base`: `delta` or `trim`, the synthetic fork disc (`engine/tests/test_delta_support.py`, `trim_support.py`); `disc_edits`:
//!   files written into its tree (text, or `@bmp`); `disc_drop`: files taken out of it.
//! - `features`: `all` (the default), `switch` (all and the fork's `addons-switch`) or `none`.
//! - `sets` (dotted scalar keys) and `tables` (array tables) make `remix.toml`, with `[base]` filled in from the disc (`{iso}` and `{sha}`
//!   can be used in a value); `files` are the remix folder's other files (text, `@bmp`, `@mz`).
//! - `lock`: `write` (the default: the oracle's `lock`), `none` (no lock file) or `drift` (a key is changed after the lock).
//! - `install_cd`: `both` (the default: the case runs without and with `--install-cd`), `yes` or `no`.
//! - `expect_exit` (default 0), `env` (variables set for both engines), `twice` (the Rust engine runs again and must give the same
//!   bytes).
//!
//! What is compared, for every run: the exit code, standard output (the `--events -` lines, byte for byte), standard error with times and
//! folders masked, and every file the stage folder holds, byte for byte (the ISOs included: same host, same writer). The oracle runs
//! when a `python3` of 3.12 or later is on the host (`REMIX_ENGINE_ORACLE` names another `engine/src`); the Rust engine's own
//! expectations (exit code, an ISO that reads back) are asserted whether or not it does. `REMIX_REQUIRE_ORACLE=1` makes a missing oracle
//! a failure.
#![cfg(unix)]

mod common;
mod r3_common;
mod r5_common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use remix_engine_testkit::oracle::Oracle;
use serde_json::Value;

use common::engine;
use r3_common::{copy_tree, disc_tools};
use r5_common::{ALL_FEATURES, bmp};

fn required() -> bool {
	std::env::var("REMIX_REQUIRE_ORACLE").is_ok_and(|value| value == "1")
}

fn oracle() -> Option<Oracle> {
	let root = std::env::var_os("REMIX_ENGINE_ORACLE")
		.map(PathBuf::from)
		.unwrap_or_else(|| r3_common::repo().join("engine/src"));
	let why = if !root.join("remix_engine/__main__.py").is_file() {
		Some(format!(
			"{} is not the Python engine's source",
			root.display()
		))
	} else if let Some(python) = ["python3", "python"]
		.iter()
		.filter_map(|name| remix_engine_testkit::find_tool(name))
		.find(|python| {
			Command::new(python)
				.args([
					"-c",
					"import sys; sys.exit(0 if sys.version_info >= (3, 12) else 1)",
				])
				.status()
				.is_ok_and(|status| status.success())
		}) {
		return Some(Oracle {
			root: std::fs::canonicalize(&root).unwrap_or(root),
			python,
		});
	} else {
		Some("no python3 of 3.12 or later is on this host".to_string())
	};
	let why = why.unwrap_or_default();
	assert!(!required(), "REMIX_REQUIRE_ORACLE=1 and {why}");
	eprintln!("SKIPPED the oracle half: {why}");
	None
}

struct Run {
	code: Option<i32>,
	stdout: Vec<u8>,
	stderr: String,
}

fn text<'a>(case: &'a toml::Table, key: &str) -> Option<&'a str> {
	case.get(key).and_then(toml::Value::as_str)
}

fn pairs(value: Option<&toml::Value>) -> Vec<(String, String)> {
	value
		.and_then(toml::Value::as_table)
		.into_iter()
		.flatten()
		.map(|(key, value)| (key.clone(), value.as_str().unwrap_or("").to_string()))
		.collect()
}

fn content(spec: &str) -> Vec<u8> {
	match spec {
		"@bmp" => bmp(2, 2, 24),
		"@mz" => b"MZ".to_vec(),
		other => other.as_bytes().to_vec(),
	}
}

fn sha_of(path: &Path) -> String {
	remix_engine::core::hashing::sha256_file(path).unwrap()
}

fn json_of(value: &toml::Value) -> Value {
	serde_json::to_value(value).expect("a TOML value is JSON")
}

/// `remix.toml` from dotted scalar keys and array tables, as `toml_text` does.
fn remix_toml(sets: &BTreeMap<String, Value>, tables: &BTreeMap<String, Vec<Value>>) -> String {
	let mut sections: BTreeMap<String, Vec<(String, &Value)>> = BTreeMap::new();
	for (key, value) in sets {
		let (section, name) = key.rsplit_once('.').unwrap_or(("", key));
		sections
			.entry(section.to_string())
			.or_default()
			.push((name.to_string(), value));
	}
	let mut out = String::new();
	for (section, body) in &sections {
		out.push_str(&format!("[{section}]\n"));
		for (name, value) in body {
			out.push_str(&format!(
				"{name} = {}\n",
				serde_json::to_string(value).unwrap()
			));
		}
		out.push('\n');
	}
	for (name, rows) in tables {
		for row in rows {
			out.push_str(&format!("[[{name}]]\n"));
			for (field, value) in row.as_object().into_iter().flatten() {
				out.push_str(&format!(
					"{field} = {}\n",
					serde_json::to_string(value).unwrap()
				));
			}
			out.push('\n');
		}
	}
	out
}

fn run_python(oracle: &Oracle, work: &Path, argv: &[String], env: &[(String, String)]) -> Run {
	let mut command = oracle.command();
	for (key, _) in std::env::vars_os() {
		if key.to_string_lossy().starts_with("REMIX_") {
			command.env_remove(key);
		}
	}
	command
		.arg("--work")
		.arg(work)
		.args(argv)
		.envs(env.iter().cloned());
	let output = command.output().expect("python runs");
	Run {
		code: output.status.code(),
		stdout: output.stdout,
		stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
	}
}

fn run_rust(work: &Path, argv: &[String], env: &[(String, String)]) -> Run {
	let output = engine()
		.arg("--work")
		.arg(work)
		.args(argv)
		.envs(env.iter().cloned())
		.stdin(std::process::Stdio::null())
		.output()
		.expect("the binary runs");
	Run {
		code: output.status.code(),
		stdout: output.stdout,
		stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
	}
}

/// The standard error with times and the folders of this run taken out.
fn tidy(stderr: &str, folders: &[&Path]) -> String {
	let mut text = stderr.to_string();
	for folder in folders {
		text = text.replace(&folder.display().to_string(), "<folder>");
	}
	text.lines()
		.map(|line| {
			match line
				.strip_prefix('[')
				.and_then(|rest| rest.split_once("] "))
			{
				Some((tag, rest)) if tag.contains(':') => {
					format!("[{}] {rest}", tag.split(' ').next().unwrap_or(""))
				}
				_ => line.to_string(),
			}
		})
		.collect::<Vec<_>>()
		.join("\n")
}

fn files_of(root: &Path) -> BTreeMap<String, Vec<u8>> {
	fn walk(base: &Path, folder: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
		let Ok(entries) = std::fs::read_dir(folder) else {
			return;
		};
		for entry in entries.flatten() {
			let path = entry.path();
			if path.is_dir() {
				walk(base, &path, out);
			} else {
				let name = path
					.strip_prefix(base)
					.unwrap()
					.to_string_lossy()
					.into_owned();
				out.insert(name, std::fs::read(&path).unwrap());
			}
		}
	}
	let mut out = BTreeMap::new();
	walk(root, root, &mut out);
	out
}

fn first_difference(a: &[u8], b: &[u8]) -> usize {
	a.iter()
		.zip(b)
		.position(|(x, y)| x != y)
		.unwrap_or(a.len().min(b.len()))
}

/// What differs between two stage folders.
fn tree_differences(py: &Path, rs: &Path) -> Vec<String> {
	let (a, b) = (files_of(py), files_of(rs));
	let mut found = Vec::new();
	for name in a
		.keys()
		.chain(b.keys())
		.collect::<std::collections::BTreeSet<_>>()
	{
		match (a.get(name), b.get(name)) {
			(Some(x), Some(y)) if x != y => found.push(format!(
				"{name}: python {} bytes, rust {} bytes, first difference at byte {}",
				x.len(),
				y.len(),
				first_difference(x, y)
			)),
			(Some(_), None) => found.push(format!("{name}: only python wrote it")),
			(None, Some(_)) => found.push(format!("{name}: only rust wrote it")),
			_ => {}
		}
	}
	found
}

struct Suite {
	root: tempfile::TempDir,
	oracle: Option<Oracle>,
	discs: BTreeMap<String, PathBuf>,
	kits: BTreeMap<String, PathBuf>,
	count: usize,
}

impl Suite {
	fn folder(&mut self, label: &str) -> PathBuf {
		self.count += 1;
		let folder = self.root.path().join(format!("{label}-{}", self.count));
		std::fs::create_dir_all(&folder).unwrap();
		folder
	}

	fn disc(&mut self, case: &toml::Table) -> PathBuf {
		let kind = text(case, "base").unwrap_or("delta").to_string();
		let edits: Vec<(String, Vec<u8>)> = pairs(case.get("disc_edits"))
			.into_iter()
			.map(|(path, spec)| (path, content(&spec)))
			.collect();
		let drop: Vec<String> = case
			.get("disc_drop")
			.and_then(toml::Value::as_array)
			.into_iter()
			.flatten()
			.filter_map(|item| item.as_str().map(str::to_string))
			.collect();
		let key = format!("{kind}|{edits:?}|{drop:?}");
		if let Some(found) = self.discs.get(&key) {
			return found.clone();
		}
		let folder = self.folder("disc");
		let iso = r5_common::disc(&folder, &kind, &edits, &drop);
		self.discs.insert(key, iso.clone());
		iso
	}

	/// Runs a setup command (`kit`, `lock`) on the oracle when there is one, else on the Rust engine.
	fn setup(&self, work: &Path, argv: &[String]) -> Run {
		match &self.oracle {
			Some(oracle) => run_python(oracle, work, argv, &[]),
			None => run_rust(work, argv, &[]),
		}
	}

	/// The kit of `iso` with the features a case wants (the oracle makes it; both engines read the same tar).
	fn kit(&mut self, iso: &Path, features: &str) -> PathBuf {
		let key = format!("{}|{features}", iso.display());
		if let Some(found) = self.kits.get(&key) {
			return found.clone();
		}
		let folder = self.folder("kit");
		let plain = folder.join("plain.tar");
		let made = self.setup(
			&folder.join("work"),
			&[
				"kit".into(),
				"--iso".into(),
				iso.display().to_string(),
				"--out".into(),
				plain.display().to_string(),
			],
		);
		assert_eq!(
			made.code,
			Some(0),
			"the kit could not be made: {}",
			made.stderr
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
		info["features"] = serde_json::json!(list);
		files.insert(
			"kit.json".into(),
			remix_engine::core::canonical::dumps_bytes(&info, false),
		);
		let kit = folder.join("kit.tar");
		remix_engine::kit::kit::write_tar(&kit, &files).unwrap();
		self.kits.insert(key, kit.clone());
		kit
	}
}

/// The remix folder of a case, with its lock when the case wants one: from `fixture` (a folder of the Python engine's tests) or made
/// from `sets`, `tables` and `files`.
fn remix_folder(suite: &mut Suite, case: &toml::Table, iso: &Path, kit: Option<&Path>) -> PathBuf {
	let folder = suite.folder("remix");
	let sha = sha_of(iso);
	let wanted = case.to_string();
	let rl_iso = if wanted.contains("{rl_iso}") {
		let folder = suite.folder("rl");
		remix_engine_testkit::disc::synthetic_disc(&folder, true)
	} else {
		PathBuf::new()
	};
	let other_iso = if wanted.contains("{other_iso}") {
		let folder = suite.folder("other");
		r5_common::disc(&folder, "trim", &[], &[])
	} else {
		PathBuf::new()
	};
	let fill = |value: &str| {
		value
			.replace("{iso}", &iso.display().to_string())
			.replace("{sha}", &sha)
			.replace("{rl_iso}", &rl_iso.display().to_string())
			.replace("{other_iso}", &other_iso.display().to_string())
	};
	if let Some(fixture) = text(case, "fixture") {
		copy_tree(
			&r3_common::fixtures().join("remixes").join(fixture),
			&folder,
		);
		let file = folder.join("remix.toml");
		let body = std::fs::read_to_string(&file).unwrap();
		let needle =
			"iso_sha256 = \"832958e5f0b917b63de18b9d5f959289258383d7228111bced09c40b7080bdde\"";
		assert!(body.contains(needle), "the fixture's base line changed");
		let line = format!("iso_sha256 = \"{sha}\"\niso_path = \"{}\"", iso.display());
		std::fs::write(&file, body.replace(needle, &line)).unwrap();
		for (path, spec) in pairs(case.get("files")) {
			let target = folder.join(&path);
			std::fs::create_dir_all(target.parent().unwrap()).unwrap();
			std::fs::write(target, content(&spec)).unwrap();
		}
		return finish_lock(suite, case, folder, kit);
	}
	let mut sets: BTreeMap<String, Value> = BTreeMap::new();
	for (key, value) in [
		("recipe.extends", "base:afterglow"),
		("base.kind", "afterglow-fork"),
		("remix.title", "Test"),
	] {
		sets.insert(key.into(), Value::String(value.into()));
	}
	sets.insert("base.iso_sha256".into(), Value::String(sha.clone()));
	sets.insert(
		"base.iso_path".into(),
		Value::String(iso.display().to_string()),
	);
	if let Some(given) = case.get("sets").and_then(toml::Value::as_table) {
		for (key, value) in given {
			let mut value = json_of(value);
			if let Value::String(text) = &value {
				value = Value::String(fill(text));
			}
			sets.insert(key.clone(), value);
		}
	}
	let mut tables: BTreeMap<String, Vec<Value>> = BTreeMap::new();
	if let Some(given) = case.get("tables").and_then(toml::Value::as_table) {
		for (name, rows) in given {
			tables.insert(
				name.clone(),
				rows.as_array().into_iter().flatten().map(json_of).collect(),
			);
		}
	}
	std::fs::write(folder.join("remix.toml"), remix_toml(&sets, &tables)).unwrap();
	for (path, spec) in pairs(case.get("files")) {
		let target = folder.join(&path);
		std::fs::create_dir_all(target.parent().unwrap()).unwrap();
		std::fs::write(target, content(&spec)).unwrap();
	}
	finish_lock(suite, case, folder, kit)
}

/// A copy of a kit with one file of its `disc-tree.json` given another hash (`disc-tree`), so the extracted disc no longer matches it.
fn tamper(suite: &mut Suite, kit: &Path, mode: &str) -> PathBuf {
	assert_eq!(mode, "disc-tree", "unknown kit_mode");
	let mut files = remix_engine::kit::kit::read_members(kit).unwrap();
	files.remove("SHA256SUMS");
	let mut tree: Value = serde_json::from_slice(&files["disc-tree.json"]).unwrap();
	let files_list = tree["files"].as_array_mut().unwrap();
	let at = files_list
		.iter()
		.position(|entry| entry["path"] == "freeldr.ini")
		.expect("the synthetic disc has freeldr.ini");
	files_list[at]["sha256"] = Value::String("0".repeat(64));
	files.insert(
		"disc-tree.json".into(),
		remix_engine::core::canonical::dumps_bytes(&tree, false),
	);
	let target = suite.folder("tampered").join("kit.tar");
	remix_engine::kit::kit::write_tar(&target, &files).unwrap();
	target
}

/// Writes the lock the case wants beside the remix, and drifts the remix from it when asked.
fn finish_lock(
	suite: &mut Suite,
	case: &toml::Table,
	folder: PathBuf,
	kit: Option<&Path>,
) -> PathBuf {
	std::fs::create_dir_all(folder.join(".remix")).unwrap();
	std::fs::write(folder.join(".remix/owned"), "owned\n").unwrap();
	let lock = text(case, "lock").unwrap_or("write");
	if lock != "none" {
		let mut argv = vec![
			"lock".to_string(),
			"--dir".into(),
			folder.display().to_string(),
		];
		if let Some(kit) = kit {
			argv.extend(["--kit".into(), kit.display().to_string()]);
		}
		let work = suite.folder("lockwork");
		let made = suite.setup(&work, &argv);
		assert_eq!(
			made.code,
			Some(0),
			"the remix could not be locked: {}",
			made.stderr
		);
	}
	if lock == "drift" {
		let file = folder.join("remix.toml");
		let body = std::fs::read_to_string(&file).unwrap();
		std::fs::write(
			file,
			body.replace("title = \"Test\"", "title = \"Changed\""),
		)
		.unwrap();
	}
	folder
}

fn load_cases() -> Vec<(String, toml::Table)> {
	let mut files: Vec<PathBuf> =
		std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/r5-cases"))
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

#[test]
fn every_case_file_parses_and_names_are_unique() {
	let cases = load_cases();
	assert!(cases.len() >= 18, "{} cases", cases.len());
	let mut names: Vec<&String> = cases.iter().map(|(name, _)| name).collect();
	names.sort();
	names.dedup();
	assert_eq!(names.len(), cases.len());
}

#[test]
fn every_case_gives_the_python_engines_bytes() {
	if !disc_tools() || !remix_engine_testkit::tools_or_skip(&["cabextract"]) {
		return;
	}
	let oracle = oracle();
	let mut suite = Suite {
		root: tempfile::tempdir().unwrap(),
		oracle: oracle.clone(),
		discs: BTreeMap::new(),
		kits: BTreeMap::new(),
		count: 0,
	};
	let (mut ran, mut failures) = (0, Vec::<String>::new());
	for (name, case) in load_cases() {
		let only = std::env::var("REMIX_R5_CASE").ok();
		if only.as_deref().is_some_and(|wanted| wanted != name) {
			continue;
		}
		let iso = suite.disc(&case);
		let features = text(&case, "features").unwrap_or("all").to_string();
		let mut kit = suite.kit(&iso, &features);
		if let Some(mode) = text(&case, "kit_mode") {
			kit = tamper(&mut suite, &kit, mode);
		}
		let remix = remix_folder(&mut suite, &case, &iso, Some(&kit));
		let expect = case
			.get("expect_exit")
			.and_then(toml::Value::as_integer)
			.unwrap_or(0) as i32;
		let env: Vec<(String, String)> = pairs(case.get("env"));
		let variants: &[bool] = match text(&case, "install_cd").unwrap_or("both") {
			"yes" => &[true],
			"no" => &[false],
			_ => &[false, true],
		};
		for &install_cd in variants {
			let label = format!("{name}{}", if install_cd { "+install-cd" } else { "" });
			let sandbox = suite.folder("run");
			let mut runs: Vec<(Run, PathBuf)> = Vec::new();
			let sides: &[&str] = if oracle.is_some() {
				&["py", "rs"]
			} else {
				&["rs"]
			};
			for which in sides {
				let home = sandbox.join(which);
				copy_tree(&remix, &home.join("remix"));
				std::fs::create_dir_all(home.join("work")).unwrap();
				let mut argv: Vec<String> = vec![
					"remix-iso".into(),
					"--dir".into(),
					home.join("remix").display().to_string(),
					"--kit".into(),
					kit.display().to_string(),
					"--out".into(),
					home.join("stage").display().to_string(),
					"--events".into(),
					"-".into(),
				];
				if install_cd {
					argv.push("--install-cd".into());
				}
				let run = if *which == "py" {
					run_python(oracle.as_ref().unwrap(), &home.join("work"), &argv, &env)
				} else {
					run_rust(&home.join("work"), &argv, &env)
				};
				runs.push((run, home));
			}
			ran += 1;
			let rs = runs.last().unwrap();
			let mut found = Vec::new();
			if rs.0.code != Some(expect) {
				found.push(format!(
					"rust exited {:?}, not {expect}: {}",
					rs.0.code, rs.0.stderr
				));
			}
			if let Some(py) = runs.first().filter(|_| runs.len() == 2) {
				let said = rs.0.stderr.lines().last().unwrap_or("");
				eprintln!(
					"{label}: exit {:?} and {:?}{}",
					py.0.code,
					rs.0.code,
					if rs.0.code == Some(0) {
						String::new()
					} else {
						format!(": {said}")
					}
				);
				if py.0.code != rs.0.code {
					found.push(format!(
						"exit code: python {:?}, rust {:?}\n  python: {}\n  rust:   {}",
						py.0.code, rs.0.code, py.0.stderr, rs.0.stderr
					));
				}
				let (out_py, out_rs) = (
					tidy(&String::from_utf8_lossy(&py.0.stdout), &[&py.1]),
					tidy(&String::from_utf8_lossy(&rs.0.stdout), &[&rs.1]),
				);
				if out_py != out_rs {
					found.push(format!(
						"standard output differs:\n  python: {out_py}\n  rust:   {out_rs}"
					));
				}
				let one = tidy(&py.0.stderr, &[&py.1]);
				let two = tidy(&rs.0.stderr, &[&rs.1]);
				if one != two {
					found.push(format!(
						"standard error differs:\n  python: {one}\n  rust:   {two}"
					));
				}
				found.extend(tree_differences(&py.1.join("stage"), &rs.1.join("stage")));
			}
			if case.get("twice").and_then(toml::Value::as_bool) == Some(true)
				&& rs.0.code == Some(0)
			{
				let again = sandbox.join("again");
				copy_tree(&remix, &again.join("remix"));
				std::fs::create_dir_all(again.join("work")).unwrap();
				let mut argv: Vec<String> = vec![
					"remix-iso".into(),
					"--dir".into(),
					again.join("remix").display().to_string(),
					"--kit".into(),
					kit.display().to_string(),
					"--out".into(),
					again.join("stage").display().to_string(),
				];
				if install_cd {
					argv.push("--install-cd".into());
				}
				run_rust(&again.join("work"), &argv, &env);
				for line in tree_differences(&again.join("stage"), &rs.1.join("stage")) {
					found.push(format!("a second Rust build differs: {line}"));
				}
			}
			if !found.is_empty() {
				failures.push(format!("{label}: {}", found.join("\n")));
			}
		}
	}
	eprintln!("{ran} runs compared");
	assert!(
		failures.is_empty(),
		"{} of {ran} runs differ:\n{}",
		failures.len(),
		failures.join("\n\n")
	);
	assert!(
		ran >= 30 || std::env::var("REMIX_R5_CASE").is_ok(),
		"only {ran} runs"
	);
}

// ---- the proxy disc (local only) --------------------------------------------------------------------------------------------------

fn proxy(name: &str) -> Option<PathBuf> {
	std::env::var_os(name)
		.map(PathBuf::from)
		.filter(|path| path.is_file())
}

/// A remix folder of the proxy disc: a pattern of the repository's `patterns/` on it, or a recipe of `sets` with no pattern.
fn proxy_remix(folder: &Path, pattern: Option<&str>, extra: &str, iso: &Path) {
	let root = r3_common::repo();
	std::fs::create_dir_all(folder.join(".remix")).unwrap();
	std::fs::write(folder.join(".remix/owned"), "owned\n").unwrap();
	let mut body = match pattern {
		Some(name) => {
			std::fs::read_to_string(root.join("patterns").join(format!("{name}.toml"))).unwrap()
		}
		None => "[recipe]\nextends = \"base:afterglow\"\n".to_string(),
	};
	let pattern_table = regex_lite::Regex::new(r"(?s)\[pattern\].*?\n(\[)").unwrap();
	body = pattern_table.replace(&body, "$1").into_owned();
	let base_kind = regex_lite::Regex::new(r#"(?m)^\[base\]\nkind = "[^"]*"\n"#).unwrap();
	body = base_kind.replace_all(&body, "").into_owned();
	let sha = sha_of(iso);
	body.push_str(&format!(
		"\n[base]\nkind = \"afterglow-fork\"\niso_path = \"{}\"\niso_sha256 = \"{sha}\"\n{extra}",
		iso.display()
	));
	if !body.contains("\n[remix]\n") {
		body.push_str(&format!(
			"\n[remix]\ntitle = \"Proxy {}\"\n",
			pattern.unwrap_or("compact")
		));
	}
	std::fs::write(folder.join("remix.toml"), body).unwrap();
	if let Some(name) = pattern {
		let source = root.join("patterns").join(name);
		if source.is_dir() {
			copy_tree(&source, folder);
		}
	}
}

/// `quill-tryme` on a disc whose kit has a fork commit (`REMIX_TRIM_ISO`, `REMIX_TRIM_KIT`) and a `compact` trim with WineVDM off on the
/// proxy disc whose kit has the add-on switch (`REMIX_PROXY_ISO`, `REMIX_PROXY_KIT`), by each engine on this machine: the same stage
/// folder byte for byte (the ISO included), and the Rust engine inside a tenth of the Python engine's time.
#[test]
#[ignore = "needs the proxy disc (REMIX_PROXY_ISO), its kit (REMIX_PROXY_KIT) and the oracle"]
fn the_proxy_disc_gives_the_same_stage_folder_in_both_engines() {
	let oracle = oracle().expect("the oracle");
	let scratch = std::env::var_os("REMIX_R5_SCRATCH")
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from("/mnt/games/scratch/remix-builder/r5-proxy"));
	let _ = std::fs::remove_dir_all(&scratch);
	std::fs::create_dir_all(&scratch).unwrap();
	for (label, pattern, extra, (iso_name, kit_name)) in [
		(
			"quill-tryme",
			Some("quill-tryme"),
			"",
			("REMIX_TRIM_ISO", "REMIX_TRIM_KIT"),
		),
		(
			"compact",
			None,
			"\n[trim]\nprofile = \"compact\"\nremove = [\"winevdm\"]\n",
			("REMIX_PROXY_ISO", "REMIX_PROXY_KIT"),
		),
	] {
		let (Some(iso), Some(kit)) = (proxy(iso_name), proxy(kit_name)) else {
			panic!("{iso_name} and {kit_name} must name a fork disc and its kit");
		};
		let remix = scratch.join(format!("{label}-remix"));
		proxy_remix(&remix, pattern, extra, &iso);
		let lock = run_python(
			&oracle,
			&scratch.join(format!("{label}-lockwork")),
			&[
				"lock".into(),
				"--dir".into(),
				remix.display().to_string(),
				"--kit".into(),
				kit.display().to_string(),
			],
			&[],
		);
		assert_eq!(lock.code, Some(0), "{label}: {}", lock.stderr);
		let mut seconds = [0.0f64; 2];
		for (at, which) in ["py", "rs"].iter().enumerate() {
			let work = scratch.join(format!("{label}-{which}-work"));
			let argv = |out: &Path| -> Vec<String> {
				vec![
					"remix-iso".into(),
					"--dir".into(),
					remix.display().to_string(),
					"--kit".into(),
					kit.display().to_string(),
					"--out".into(),
					out.display().to_string(),
					"--install-cd".into(),
				]
			};
			let go = |out: &Path| {
				if *which == "py" {
					run_python(&oracle, &work, &argv(out), &[])
				} else {
					run_rust(&work, &argv(out), &[])
				}
			};
			// A first run fills the extraction cache; the second is the one that is timed.
			let cold = go(&scratch.join(format!("{label}-{which}-cold")));
			assert_eq!(cold.code, Some(0), "{label} {which}: {}", cold.stderr);
			let started = std::time::Instant::now();
			let warm = go(&scratch.join(format!("{label}-{which}")));
			seconds[at] = started.elapsed().as_secs_f64();
			assert_eq!(warm.code, Some(0), "{label} {which}: {}", warm.stderr);
			let _ = std::fs::remove_dir_all(scratch.join(format!("{label}-{which}-cold")));
		}
		let differences = tree_differences(
			&scratch.join(format!("{label}-py")),
			&scratch.join(format!("{label}-rs")),
		);
		let shas: Vec<String> = ["py", "rs"]
			.iter()
			.map(|which| {
				let folder = scratch.join(format!("{label}-{which}"));
				let iso = std::fs::read_dir(&folder)
					.unwrap()
					.flatten()
					.map(|entry| entry.path())
					.find(|path| {
						path.extension().is_some_and(|ext| ext == "iso")
							&& !path.to_string_lossy().ends_with(".install-cd.iso")
					})
					.expect("the stage folder holds the disc");
				sha_of(&iso)
			})
			.collect();
		eprintln!(
			"{label}: ISO SHA-256 python {} and rust {}; python {:.1} s, rust {:.1} s",
			shas[0], shas[1], seconds[0], seconds[1]
		);
		assert!(
			differences.is_empty(),
			"{label}: {}",
			differences.join("\n")
		);
		assert!(
			seconds[1] <= seconds[0] * 1.1 + 1.0,
			"{label}: the Rust build took {:.1} s against Python's {:.1} s",
			seconds[1],
			seconds[0]
		);
	}
}
