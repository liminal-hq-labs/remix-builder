// The differential harness: the Rust engine against the Python oracle, case by case.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Runs both engines on the same inputs, in separate folders, and compares what they did. It runs only when
//! `REMIX_ENGINE_ORACLE` names the Python engine's `src` folder (`engine/src`) and `python3` 3.12 or later is on `PATH`; otherwise
//! it prints `SKIPPED` and why, and fails instead when `REMIX_REQUIRE_ORACLE=1` (CI's `Engine parity` job). The oracle is the
//! truth: there is no switch that rewrites an expectation.
//!
//! # Cases
//!
//! A case is a `[[case]]` table in a file of `tests/diff/*.toml` (a package adds files of its own and never edits another's;
//! `REMIX_DIFF_CASES` names another folder to read instead). The harness reads every file, in name order, and runs every case.
//!
//! ```toml
//! [[case]]
//! name = "probe-fork-disc"            # unique; names the folder both runs are kept in on a difference
//! argv = ["probe", "{iso}", "--json"] # the command line after the global flags
//! work = true                         # false: do not put `--work {work}` first (the default is true)
//! expect_exit = 0                     # both engines must exit with this (optional; they must always agree)
//! stderr = "code"                     # "code" (the default), "text" or "none", see below
//! mask_progress = false               # true: `progress` events' `done` values are not compared (chunk sizes may differ)
//! outputs = ["out"]                   # what to compare after the run, relative to the run folder (the default is ["out"])
//! timeout = 120                       # seconds each run may take
//! stub = "WP-RMX-R3"                  # only the Rust engine runs, and must say `not built yet (WP-RMX-R3)`; retires itself
//!
//! [case.requires]
//! tools = ["gcab"]                    # a tool this host must have: else the case is skipped (an error with REMIX_REQUIRE_TOOLS=1)
//! disc = true                         # needs what builds the synthetic disc (implied by `inputs.disc`)
//!
//! [case.inputs]
//! disc = "fork"                       # `{iso}` is the synthetic fork disc ("fork") or the old-pipeline one ("rl")
//! [case.inputs.files]                 # written under `{in}`; a name may have folders
//! "remix.toml" = "text"
//! [case.inputs.copy]                  # copied under `{in}` from a path relative to the repository
//! "kit.tar" = "tests/fixtures/x.tar"
//!
//! [case.env]                          # set for both engines (the `REMIX_*` of the test run are removed first)
//! REMIX_WORK = "{in}/work"
//!
//! [[case.mask]]                       # what may differ, removed from both sides before they are compared
//! target = "stdout"                   # "stdout", "stderr" or "file:PATH" (relative to the run folder)
//! regex = 'at \d+ ms'                 # a regular expression replaced by `to` ...
//! to = "at <n> ms"
//! [[case.mask]]
//! target = "stdout"
//! json = "tools[*].path"              # ... or a path into a JSON document: `a.b`, `a[*]`, `a[name=python3]`; `to` sets it, `drop` removes it
//! drop = true
//! ```
//!
//! In `argv`, `env` and `inputs`, `{iso}` is the synthetic disc, `{kit}` is `{in}/kit.tar`, `{in}` is the folder the inputs were
//! written to, `{work}` is the work folder and `{out}` the output folder; each run has its own. The run folder's own name is
//! replaced by `<ROOT>` in everything compared.
//!
//! # What is compared
//!
//! | What | How |
//! |---|---|
//! | exit code | equal |
//! | standard output | byte for byte, after the masks (a JSON document is also checked to be in the engine's canonical form) |
//! | standard error | `code`: the `[code]` token the last line ends with; `text`: byte for byte (for messages the engine writes itself, never for a tool's or a parser's text); `none`: not compared |
//! | `outputs` | the whole tree, file by file, byte for byte, after the masks |
//!
//! On a difference the first differing path and byte offset are printed, and both run folders are kept under the target folder
//! (`target/tmp/diff/<case>/{py,rs}`, or under the system temporary folder when the target folder is inside a git checkout, which the engine would refuse as a work folder).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use regex_lite::Regex;
use remix_engine_testkit::json::canonical;
use remix_engine_testkit::oracle::{Oracle, oracle};
use remix_engine_testkit::{disc, repo_root, tools_or_skip};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct CaseFile {
	case: Vec<Case>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(deny_unknown_fields)]
struct Inputs {
	disc: Option<String>,
	#[serde(default)]
	files: BTreeMap<String, String>,
	#[serde(default)]
	copy: BTreeMap<String, String>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(deny_unknown_fields)]
struct Requires {
	#[serde(default)]
	tools: Vec<String>,
	#[serde(default)]
	disc: bool,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
struct Mask {
	target: String,
	regex: Option<String>,
	json: Option<String>,
	to: Option<toml::Value>,
	#[serde(default)]
	drop: bool,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Case {
	name: String,
	argv: Vec<String>,
	#[serde(default = "yes")]
	work: bool,
	expect_exit: Option<i32>,
	#[serde(default = "code")]
	stderr: String,
	#[serde(default)]
	mask_progress: bool,
	outputs: Option<Vec<String>>,
	timeout: Option<u64>,
	stub: Option<String>,
	#[serde(default)]
	requires: Requires,
	#[serde(default)]
	inputs: Inputs,
	#[serde(default)]
	env: BTreeMap<String, String>,
	#[serde(default)]
	mask: Vec<Mask>,
}

fn yes() -> bool {
	true
}

fn code() -> String {
	"code".into()
}

fn cases_dir() -> PathBuf {
	std::env::var_os("REMIX_DIFF_CASES")
		.map(PathBuf::from)
		.unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/diff"))
}

fn load_cases(dir: &Path) -> Vec<(String, Case)> {
	let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
		.unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
		.flatten()
		.map(|entry| entry.path())
		.filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
		.collect();
	files.sort();
	let mut cases = Vec::new();
	let mut seen = std::collections::HashSet::new();
	for file in files {
		let text = std::fs::read_to_string(&file).unwrap();
		let parsed: CaseFile =
			toml::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
		for case in parsed.case {
			assert!(
				seen.insert(case.name.clone()),
				"the case name {:?} is used twice",
				case.name
			);
			assert!(
				["code", "text", "none"].contains(&case.stderr.as_str()),
				"{}: stderr must be code, text or none",
				case.name
			);
			let label = file.file_name().unwrap().to_string_lossy().into_owned();
			cases.push((label, case));
		}
	}
	cases
}

// ---------------------------------------------------------------------------------------------------------------------------
// Masks and comparison

#[derive(Debug, PartialEq)]
enum Step {
	Key(String),
	Each,
	Where(String, String),
}

fn path_steps(path: &str) -> Vec<Step> {
	path.replace('[', ".[")
		.split('.')
		.filter(|part| !part.is_empty())
		.map(|part| match part {
			"*" | "[*]" => Step::Each,
			part if part.starts_with('[') => {
				let (key, value) = part
					.trim_matches(|c| c == '[' || c == ']')
					.split_once('=')
					.expect("[key=value]");
				Step::Where(key.to_string(), value.to_string())
			}
			part => Step::Key(part.to_string()),
		})
		.collect()
}

/// Sets (`to`) or removes (`None`) what `steps` select in `value`.
fn mask_json(value: &mut Value, steps: &[Step], to: Option<&Value>) {
	let Some((step, rest)) = steps.split_first() else {
		return;
	};
	match (step, value) {
		(Step::Key(key), Value::Object(map)) => {
			if rest.is_empty() {
				match to {
					Some(to) if map.contains_key(key) => {
						map.insert(key.clone(), to.clone());
					}
					Some(_) => {}
					None => {
						map.remove(key);
					}
				}
			} else if let Some(child) = map.get_mut(key) {
				mask_json(child, rest, to);
			}
		}
		(Step::Each, Value::Array(items)) => {
			if rest.is_empty() && to.is_none() {
				items.clear();
			} else {
				items.iter_mut().for_each(|item| mask_json(item, rest, to));
			}
		}
		(Step::Each, Value::Object(map)) => {
			map.values_mut().for_each(|item| mask_json(item, rest, to))
		}
		(Step::Where(key, wanted), Value::Array(items)) => {
			let matches = |item: &Value| {
				item.get(key).is_some_and(|found| {
					found.as_str() == Some(wanted.as_str()) || &found.to_string() == wanted
				})
			};
			if rest.is_empty() && to.is_none() {
				items.retain(|item| !matches(item));
			} else {
				items
					.iter_mut()
					.filter(|item| matches(item))
					.for_each(|item| mask_json(item, rest, to));
			}
		}
		_ => {}
	}
}

/// One side's bytes for `target` after the case's masks (and the run folder's name made `<ROOT>`).
fn masked(
	case: &Case,
	target: &str,
	bytes: &[u8],
	root: &Path,
	notes: &mut Vec<String>,
) -> Vec<u8> {
	let mut text = String::from_utf8_lossy(bytes).into_owned();
	for variant in [
		root.display().to_string(),
		root.display().to_string().replace('\\', "/"),
	] {
		text = text.replace(&variant, "<ROOT>");
	}
	if case.mask_progress && target == "stdout" {
		let done = Regex::new(r#""done":\d+"#).unwrap();
		text = text
			.split_inclusive('\n')
			.map(|line| {
				if line.contains(r#""kind":"progress""#) {
					done.replace_all(line, r#""done":0"#).into_owned()
				} else {
					line.to_string()
				}
			})
			.collect();
	}
	for mask in case.mask.iter().filter(|mask| mask.target == target) {
		if let Some(pattern) = &mask.regex {
			let regex =
				Regex::new(pattern).unwrap_or_else(|error| panic!("{}: {error}", case.name));
			let to = mask.to.as_ref().and_then(toml::Value::as_str).unwrap_or("");
			text = regex.replace_all(&text, to).into_owned();
		}
		if let Some(path) = &mask.json {
			let Ok(mut document) = serde_json::from_str::<Value>(&text) else {
				notes.push(format!(
					"{target} is not a JSON document, so the mask {path} was not applied"
				));
				continue;
			};
			let to = mask.to.as_ref().map(|to| serde_json::to_value(to).unwrap());
			mask_json(
				&mut document,
				&path_steps(path),
				if mask.drop { None } else { to.as_ref() },
			);
			text = canonical(&document);
		}
	}
	text.into_bytes()
}

fn show(bytes: &[u8], at: usize) -> String {
	let start = at.saturating_sub(24);
	let end = (at + 40).min(bytes.len());
	format!("{:?}", String::from_utf8_lossy(&bytes[start..end]))
}

/// Where two byte strings first differ: the offset and what is around it on each side.
fn first_difference(left: &[u8], right: &[u8]) -> Option<String> {
	if left == right {
		return None;
	}
	let at = left
		.iter()
		.zip(right)
		.position(|(a, b)| a != b)
		.unwrap_or(left.len().min(right.len()));
	Some(format!(
		"at byte offset {at} (python {} bytes, rust {} bytes)\n      python: {}\n      rust:   {}",
		left.len(),
		right.len(),
		show(left, at),
		show(right, at)
	))
}

/// The `[code]` token a message ends with.
fn trailing_code(stderr: &[u8]) -> Option<String> {
	let text = String::from_utf8_lossy(stderr);
	let last = text.lines().rev().find(|line| !line.trim().is_empty())?;
	Regex::new(r"\[([A-Za-z0-9._-]+)\]\s*$")
		.unwrap()
		.captures(last)
		.map(|found| found[1].to_string())
}

// ---------------------------------------------------------------------------------------------------------------------------
// Running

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

fn tmp_root() -> PathBuf {
	// The engine refuses a work folder inside a git checkout, and CI's target folder is inside one; there the runs go under the
	// system's temporary folder.
	let target = Path::new(env!("CARGO_TARGET_TMPDIR"));
	if target.ancestors().any(|dir| dir.join(".git").exists()) {
		std::env::temp_dir().join("remix-engine-diff")
	} else {
		target.join("diff")
	}
}

/// The synthetic discs, built once per run, or `None` (printed) when this host cannot build them.
fn disc_for(kind: &str) -> Option<PathBuf> {
	static DISCS: OnceLock<BTreeMap<String, PathBuf>> = OnceLock::new();
	if !tools_or_skip(&["gcab", "xorriso"]) || !disc::tools_present() {
		return None;
	}
	let discs = DISCS.get_or_init(|| {
		let folder = tmp_root().join("discs");
		let _ = std::fs::remove_dir_all(&folder);
		std::fs::create_dir_all(&folder).unwrap();
		[("fork", false), ("rl", true)]
			.iter()
			.map(|(name, rl)| (name.to_string(), disc::synthetic_disc(&folder, *rl)))
			.collect()
	});
	discs.get(kind).cloned()
}

fn fill(text: &str, sandbox: &Path, iso: Option<&Path>) -> String {
	let slash = |path: PathBuf| path.display().to_string();
	text.replace(
		"{iso}",
		&iso.map(Path::to_path_buf).map(slash).unwrap_or_default(),
	)
	.replace("{kit}", &slash(sandbox.join("in/kit.tar")))
	.replace("{in}", &slash(sandbox.join("in")))
	.replace("{work}", &slash(sandbox.join("work")))
	.replace("{out}", &slash(sandbox.join("out")))
}

fn run_engine(command: &mut Command, case: &Case, sandbox: &Path) -> Outcome {
	for (key, _) in std::env::vars_os() {
		let name = key.to_string_lossy();
		if name.starts_with("REMIX_")
			&& name != "REMIX_TOOLS_DIR"
			&& !name.starts_with("REMIX_TOOL_")
		{
			command.env_remove(&key);
		}
	}
	let (out_path, err_path) = (sandbox.join("stdout.txt"), sandbox.join("stderr.txt"));
	let mut child = command
		.current_dir(sandbox)
		.stdin(Stdio::null())
		.stdout(std::fs::File::create(&out_path).unwrap())
		.stderr(std::fs::File::create(&err_path).unwrap())
		.spawn()
		.unwrap_or_else(|error| panic!("{}: the engine did not start: {error}", case.name));
	let limit = Duration::from_secs(case.timeout.unwrap_or(120));
	let begun = Instant::now();
	let status = loop {
		match child.try_wait().unwrap() {
			Some(status) => break Some(status),
			None if begun.elapsed() > limit => {
				let _ = child.kill();
				let _ = child.wait();
				break None;
			}
			None => std::thread::sleep(Duration::from_millis(5)),
		}
	};
	let mut files = BTreeMap::new();
	for relative in case.outputs.clone().unwrap_or_else(|| vec!["out".into()]) {
		tree(sandbox, &relative, &mut files);
	}
	Outcome {
		code: status.map(|status| status.code().unwrap_or(-1)),
		stdout: std::fs::read(out_path).unwrap(),
		stderr: std::fs::read(err_path).unwrap(),
		files,
	}
}

fn prepare(case: &Case, which: &str, iso: Option<&Path>) -> PathBuf {
	let sandbox = tmp_root().join(&case.name).join(which);
	let _ = std::fs::remove_dir_all(&sandbox);
	for folder in ["work", "in", "out"] {
		std::fs::create_dir_all(sandbox.join(folder)).unwrap();
	}
	for (name, text) in &case.inputs.files {
		let target = sandbox.join("in").join(name);
		std::fs::create_dir_all(target.parent().unwrap()).unwrap();
		std::fs::write(target, fill(text, &sandbox, iso)).unwrap();
	}
	for (name, from) in &case.inputs.copy {
		let target = sandbox.join("in").join(name);
		std::fs::create_dir_all(target.parent().unwrap()).unwrap();
		std::fs::copy(repo_root().join(from), target).unwrap();
	}
	sandbox
}

fn arguments(case: &Case, sandbox: &Path, iso: Option<&Path>) -> Vec<String> {
	let mut args = Vec::new();
	if case.work {
		args.extend(["--work".to_string(), fill("{work}", sandbox, iso)]);
	}
	args.extend(case.argv.iter().map(|arg| fill(arg, sandbox, iso)));
	args
}

fn run_python(oracle: &Oracle, case: &Case, sandbox: &Path, iso: Option<&Path>) -> Outcome {
	let mut command = oracle.command();
	command.args(arguments(case, sandbox, iso));
	for (key, value) in &case.env {
		command.env(key, fill(value, sandbox, iso));
	}
	run_engine(&mut command, case, sandbox)
}

fn run_rust(case: &Case, sandbox: &Path, iso: Option<&Path>) -> Outcome {
	let mut command = Command::new(env!("CARGO_BIN_EXE_remix-engine"));
	command.args(arguments(case, sandbox, iso));
	for (key, _) in std::env::vars_os() {
		if key.to_string_lossy().starts_with("PYTHON") {
			command.env_remove(key);
		}
	}
	for (key, value) in &case.env {
		command.env(key, fill(value, sandbox, iso));
	}
	run_engine(&mut command, case, sandbox)
}

/// What differs between the two runs of a case, one line each (empty when they match).
fn compare(case: &Case, py: &Outcome, rs: &Outcome, py_root: &Path, rs_root: &Path) -> Vec<String> {
	let mut problems = Vec::new();
	let mut notes = Vec::new();
	if py.code != rs.code {
		problems.push(format!(
			"exit code: python {:?}, rust {:?}",
			py.code, rs.code
		));
	}
	if let Some(expected) = case.expect_exit {
		for (name, outcome) in [("python", py), ("rust", rs)] {
			if outcome.code != Some(expected) {
				problems.push(format!(
					"{name} exited with {:?}, the case expects {expected}",
					outcome.code
				));
			}
		}
	}
	let (a, b) = (
		masked(case, "stdout", &py.stdout, py_root, &mut notes),
		masked(case, "stdout", &rs.stdout, rs_root, &mut notes),
	);
	if let Some(at) = first_difference(&a, &b) {
		problems.push(format!("standard output differs {at}"));
	}
	for (name, outcome) in [("python", py), ("rust", rs)] {
		let raw = String::from_utf8_lossy(&outcome.stdout);
		if let Ok(document @ Value::Object(_)) = serde_json::from_str::<Value>(&raw)
			&& canonical(&document) != raw
		{
			problems.push(format!(
				"{name}'s standard output is a JSON document that is not in the engine's canonical form"
			));
		}
	}
	match case.stderr.as_str() {
		"code" => {
			let (a, b) = (trailing_code(&py.stderr), trailing_code(&rs.stderr));
			if a != b {
				problems.push(format!("standard error's [code]: python {a:?}, rust {b:?}"));
			}
		}
		"text" => {
			let (a, b) = (
				masked(case, "stderr", &py.stderr, py_root, &mut notes),
				masked(case, "stderr", &rs.stderr, rs_root, &mut notes),
			);
			if let Some(at) = first_difference(&a, &b) {
				problems.push(format!("standard error differs {at}"));
			}
		}
		_ => {}
	}
	let names: std::collections::BTreeSet<&String> =
		py.files.keys().chain(rs.files.keys()).collect();
	for name in names {
		match (py.files.get(name), rs.files.get(name)) {
			(Some(a), Some(b)) => {
				let target = format!("file:{name}");
				let (a, b) = (
					masked(case, &target, a, py_root, &mut notes),
					masked(case, &target, b, rs_root, &mut notes),
				);
				if let Some(at) = first_difference(&a, &b) {
					problems.push(format!("{name} differs {at}"));
				}
			}
			(Some(_), None) => problems.push(format!("{name} is written by python only")),
			(None, Some(_)) => problems.push(format!("{name} is written by rust only")),
			(None, None) => {}
		}
	}
	problems.extend(notes.into_iter().map(|note| format!("note: {note}")));
	problems
}

fn first_command(case: &Case) -> &str {
	case.argv
		.iter()
		.find(|arg| !arg.starts_with('-'))
		.map(String::as_str)
		.unwrap_or("")
}

#[test]
fn every_case_file_parses() {
	let cases = load_cases(&cases_dir());
	assert!(!cases.is_empty(), "no cases in {}", cases_dir().display());
}

#[test]
fn the_engines_agree_on_every_case() {
	let Some(oracle) = oracle() else { return };
	let mut failures = Vec::new();
	let (mut passed, mut skipped, mut retired) = (0, 0, 0);
	for (file, case) in load_cases(&cases_dir()) {
		let iso = match case.inputs.disc.as_deref() {
			Some(kind) => match disc_for(kind) {
				Some(path) => Some(path),
				None => {
					println!(
						"SKIPPED {file}: {}: no tools to build the synthetic disc",
						case.name
					);
					skipped += 1;
					continue;
				}
			},
			None => None,
		};
		if (case.requires.disc && disc_for("fork").is_none())
			|| !tools_or_skip(
				&case
					.requires
					.tools
					.iter()
					.map(String::as_str)
					.collect::<Vec<_>>(),
			) {
			println!(
				"SKIPPED {file}: {}: a tool this case needs is missing",
				case.name
			);
			skipped += 1;
			continue;
		}
		if let Some(package) = &case.stub {
			let sandbox = prepare(&case, "rs", iso.as_deref());
			let outcome = run_rust(&case, &sandbox, iso.as_deref());
			let said = String::from_utf8_lossy(&outcome.stderr).into_owned();
			if said.contains("not built yet") {
				let wanted = format!(
					"remix-engine {}: not built yet ({package})",
					first_command(&case)
				);
				if outcome.code != Some(1) || !said.contains(&wanted) {
					failures.push(format!(
						"{} ({file}): a stub must exit 1 saying {wanted:?}; it exited {:?} and said {said:?}",
						case.name, outcome.code
					));
				}
				println!("STUB    {file}: {} ({package})", case.name);
			} else {
				println!(
					"RETIRED {file}: {} (the command is built; its package has its own cases)",
					case.name
				);
				retired += 1;
			}
			let _ = std::fs::remove_dir_all(tmp_root().join(&case.name));
			continue;
		}
		let (py_root, rs_root) = (
			prepare(&case, "py", iso.as_deref()),
			prepare(&case, "rs", iso.as_deref()),
		);
		let py = run_python(&oracle, &case, &py_root, iso.as_deref());
		let rs = run_rust(&case, &rs_root, iso.as_deref());
		let problems = compare(&case, &py, &rs, &py_root, &rs_root);
		if problems.is_empty() {
			println!("ok      {file}: {}", case.name);
			passed += 1;
			let _ = std::fs::remove_dir_all(tmp_root().join(&case.name));
		} else {
			println!("FAILED  {file}: {}", case.name);
			failures.push(format!(
				"{} ({file}):\n   - {}\n   both runs are kept in {}",
				case.name,
				problems.join("\n   - "),
				tmp_root().join(&case.name).display()
			));
		}
	}
	println!(
		"{passed} agree, {skipped} skipped, {retired} retired, {} differ",
		failures.len()
	);
	assert!(
		failures.is_empty(),
		"the engines differ:\n{}",
		failures.join("\n")
	);
}

#[cfg(test)]
mod masks {
	use super::*;
	use serde_json::json;

	#[test]
	fn a_json_path_selects_keys_each_element_and_a_named_element() {
		let mut value = json!({"a": {"b": 1}, "tools": [{"name": "x", "source": "p"}, {"name": "python3", "source": "q"}]});
		mask_json(&mut value, &path_steps("a.b"), Some(&json!(0)));
		mask_json(&mut value, &path_steps("tools[*].source"), None);
		mask_json(&mut value, &path_steps("tools[name=python3]"), None);
		assert_eq!(value, json!({"a": {"b": 0}, "tools": [{"name": "x"}]}));
	}

	#[test]
	fn the_first_difference_names_its_offset() {
		assert_eq!(first_difference(b"same", b"same"), None);
		assert!(
			first_difference(b"abcd", b"abXd")
				.unwrap()
				.starts_with("at byte offset 2 ")
		);
		assert!(
			first_difference(b"abc", b"abcd")
				.unwrap()
				.starts_with("at byte offset 3 ")
		);
	}

	#[test]
	fn the_code_is_the_last_token_of_the_last_line() {
		assert_eq!(
			trailing_code(b"remix-engine probe: x is not a file [base.missing]\n"),
			Some("base.missing".into())
		);
		assert_eq!(trailing_code(b"usage: x\nerror: nope\n"), None);
		assert_eq!(trailing_code(b""), None);
	}
}
