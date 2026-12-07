// The Python engine as an oracle for WP-RMX-R3's commands: every case in `tests/diff/r3-*.toml` runs on both engines and the results
// are compared. This is the package's own runner; WP-RMX-R2's shared harness takes the case files over when it lands.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The case format (one `[[case]]` per command run):
//!
//! - `name`, `argv`: the command line after the work folder. `{disc}`, `{kit}` and `{remix}` stand for the inputs below.
//! - `disc`: a synthetic disc built with `mkisofs`, `gcab` and `xorriso`: a table with `rl`, `drop`, `publisher`, `add`, `add_latin1` and
//!   `add_utf16` (file name to text), or the words `text`, `missing` and `dir` for what is not a disc. `proxy` is the proxy disc
//!   (`REMIX_PROXY_ISO`, local only).
//! - `kit`: `none`, `min` (the fixture kit), `all` (every feature), `bare`, `lacking-porchlight`, `nocommit`, `sources`, `other-kind`,
//!   `other-iso`, `proxy` (`REMIX_PROXY_KIT`, local only).
//! - the remix, one of `fixture` (a folder of `engine/tests/fixtures/remixes`), `pattern` (a `patterns/*.toml`, made as `remix init` does),
//!   `recipe` (keys appended to the smallest valid recipe) or `toml` (the whole file); `files` (path to text) and `bmp` (path to bits per
//!   pixel) add files to it.
//! - `pre_lock`: the oracle writes the lock first; `mutate` then edits the remix (`append`, `replace`, `write`, `remove`, `lock_delete`,
//!   `lock_set`).
//! - `toml_1_0_oracle`: the case is TOML 1.1 syntax, which `tomllib` refuses before Python 3.15 and reads from it; the case runs only
//!   when the oracle's `tomllib` is the 1.0 one.
//! - `compare`: any of `exit`, `stdout`, `stderr` and `file:PATH` (a file under the remix folder after the run). The default is the first
//!   three.
//!
//! The oracle is `python3 -P -m remix_engine` with `PYTHONPATH` at `REMIX_ENGINE_ORACLE` (a path to `engine/src`, by default this
//! checkout's) and runs only when a `python3` of 3.12 or later is on the host; otherwise the test prints `SKIPPED`, or fails with
//! `REMIX_REQUIRE_ORACLE=1`. Cases that need a tool or the proxy disc skip the same way. It runs on Unix hosts only: the Python engine's
//! messages hold the host's own paths.
#![cfg(unix)]

mod common;
mod r3_common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::engine;
use r3_common::{PUBLISHER, Tree, copy_tree, disc_tools, fixtures, repo, synthetic_disc};
use serde_json::{Value, json};

const ISO_SHA: &str = "832958e5f0b917b63de18b9d5f959289258383d7228111bced09c40b7080bdde";
const ALL: [&str; 8] = [
	"optional-droid",
	"optional-gecko",
	"optional-winevdm",
	"porchlight",
	"savers",
	"themes-10",
	"typography",
	"ui-font",
];

fn required() -> bool {
	std::env::var("REMIX_REQUIRE_ORACLE").is_ok_and(|value| value == "1")
}

/// Whether the oracle's `tomllib` reads TOML 1.1 (Python 3.15 and later do), so a 1.1-only case says nothing about the engine.
fn oracle_reads_toml_1_1(python: &str) -> bool {
	Command::new(python)
		.args(["-c", "import tomllib; tomllib.loads('a = \"\\\\e\"')"])
		.output()
		.is_ok_and(|output| output.status.success())
}

/// The oracle's `engine/src` and its interpreter, or why there is none.
fn oracle() -> Result<(PathBuf, String), String> {
	let source = std::env::var_os("REMIX_ENGINE_ORACLE")
		.map_or_else(|| repo().join("engine/src"), PathBuf::from);
	if !source.join("remix_engine/__main__.py").is_file() {
		return Err(format!(
			"{} is not the Python engine's source",
			source.display()
		));
	}
	for python in ["python3", "python"] {
		let Ok(output) = Command::new(python)
			.args(["-c", "import sys; print(sys.version_info >= (3, 12))"])
			.output()
		else {
			continue;
		};
		if String::from_utf8_lossy(&output.stdout).trim() == "True" {
			return Ok((source, python.to_string()));
		}
	}
	Err("no python3 of 3.12 or later is on this host".into())
}

struct Run {
	code: Option<i32>,
	stdout: Vec<u8>,
	stderr: String,
}

fn text<'a>(case: &'a toml::Table, key: &str) -> Option<&'a str> {
	case.get(key).and_then(toml::Value::as_str)
}

fn table<'a>(case: &'a toml::Table, key: &str) -> Option<&'a toml::Table> {
	case.get(key).and_then(toml::Value::as_table)
}

fn strings(value: Option<&toml::Value>) -> Vec<String> {
	value
		.and_then(toml::Value::as_array)
		.into_iter()
		.flatten()
		.filter_map(|item| item.as_str().map(str::to_string))
		.collect()
}

/// The inputs of one run of the suite: discs and kits are made once.
struct Inputs {
	root: tempfile::TempDir,
	discs: BTreeMap<String, Option<PathBuf>>,
	kits: BTreeMap<String, Option<PathBuf>>,
}

impl Inputs {
	fn disc(&mut self, case: &toml::Table) -> Result<Option<PathBuf>, String> {
		let Some(spec) = case.get("disc") else {
			return Ok(None);
		};
		let key = spec.to_string();
		if let Some(found) = self.discs.get(&key) {
			return found.clone().map(Some).ok_or_else(|| "skip".to_string());
		}
		let made = self.make_disc(spec);
		self.discs.insert(key, made.clone().ok());
		made.map(Some)
	}

	fn make_disc(&self, spec: &toml::Value) -> Result<PathBuf, String> {
		let folder = self.root.path().join(format!("disc-{}", self.discs.len()));
		std::fs::create_dir_all(&folder).unwrap();
		match spec {
			toml::Value::String(word) => match word.as_str() {
				"text" => {
					let path = folder.join("notes.txt");
					std::fs::write(&path, "not a disc").unwrap();
					Ok(path)
				}
				"missing" => Ok(folder.join("gone.iso")),
				"dir" => Ok(folder),
				"proxy" => std::env::var_os("REMIX_PROXY_ISO")
					.map(PathBuf::from)
					.filter(|path| path.is_file())
					.ok_or_else(|| "skip".to_string()),
				other => Err(format!("unknown disc {other}")),
			},
			toml::Value::Table(spec) => {
				if !disc_tools() {
					return Err("skip".into());
				}
				let drop: Vec<String> = strings(spec.get("drop"));
				let drop_refs: Vec<&str> = drop.iter().map(String::as_str).collect();
				let mut added: Vec<(String, Vec<u8>)> = Vec::new();
				for (key, how) in [("add", 0), ("add_latin1", 1), ("add_utf16", 2)] {
					for (name, body) in table(spec, key).into_iter().flatten() {
						let body = body.as_str().unwrap_or("");
						let bytes = match how {
							0 => body.as_bytes().to_vec(),
							1 => body.chars().map(|c| c as u8).collect(),
							_ => {
								let mut out = vec![0xff, 0xfe];
								out.extend(body.encode_utf16().flat_map(u16::to_le_bytes));
								out
							}
						};
						added.push((name.clone(), bytes));
					}
				}
				let add_refs: Vec<(&str, &[u8])> = added
					.iter()
					.map(|(name, data)| (name.as_str(), data.as_slice()))
					.collect();
				let tree = Tree {
					rl: spec
						.get("rl")
						.and_then(toml::Value::as_bool)
						.unwrap_or(false),
					drop: &drop_refs,
					add: &add_refs,
				};
				let publisher = text(spec, "publisher").unwrap_or(PUBLISHER);
				Ok(synthetic_disc(&folder, "disc", &tree, publisher))
			}
			_ => Err("a disc is a word or a table".into()),
		}
	}

	fn kit(&mut self, name: &str) -> Result<Option<PathBuf>, String> {
		if name == "none" {
			return Ok(None);
		}
		if let Some(found) = self.kits.get(name) {
			return found.clone().map(Some).ok_or_else(|| "skip".to_string());
		}
		let made = self.make_kit(name);
		self.kits.insert(name.to_string(), made.clone().ok());
		made.map(Some)
	}

	fn make_kit(&self, name: &str) -> Result<PathBuf, String> {
		if name == "proxy" {
			return std::env::var_os("REMIX_PROXY_KIT")
				.map(PathBuf::from)
				.filter(|path| path.exists())
				.ok_or_else(|| "skip".to_string());
		}
		let kit = self.root.path().join(format!("kit-{name}"));
		copy_tree(&fixtures().join("kit-min"), &kit);
		let mut info: Value =
			serde_json::from_slice(&std::fs::read(kit.join("kit.json")).unwrap()).unwrap();
		let features: Vec<&str> = match name {
			"min" => return Ok(kit),
			"all" | "sources" | "other-kind" | "other-iso" | "nocommit" => ALL.to_vec(),
			"bare" => vec![],
			"lacking-porchlight" => ALL.iter().copied().filter(|n| *n != "porchlight").collect(),
			"lacking-droid" => ALL
				.iter()
				.copied()
				.filter(|n| *n != "optional-droid")
				.collect(),
			"themes-typography" => vec!["themes-10", "typography"],
			other => return Err(format!("unknown kit {other}")),
		};
		info["features"] = json!(features);
		info["fork"]["commit"] = if name == "nocommit" {
			Value::Null
		} else {
			json!("65534646eb6c")
		};
		match name {
			"other-kind" => info["kind"] = json!("rl-disc"),
			"other-iso" => info["iso"]["sha256"] = json!("0".repeat(64)),
			"sources" => {
				std::fs::write(
					kit.join("sources.json"),
					r#"{"schema": 1, "sources": [{"id": "reactos", "url": "u", "sha256": null, "size": null}, {"id": "wine", "url": "w", "sha256": "a", "size": 5}]}"#,
				)
				.unwrap();
			}
			_ => {}
		}
		std::fs::write(
			kit.join("kit.json"),
			remix_engine::core::canonical::dumps(&info, false),
		)
		.unwrap();
		Ok(kit)
	}
}

fn bmp(bits: u16) -> Vec<u8> {
	let pixels = vec![
		0x10u8, 0x20, 0x30, 0x10, 0x20, 0x30, 0, 0, 0x10, 0x20, 0x30, 0x10, 0x20, 0x30, 0, 0,
	];
	let mut out = b"BM".to_vec();
	out.extend((54 + pixels.len() as u32).to_le_bytes());
	out.extend([0u8; 4]);
	out.extend(54u32.to_le_bytes());
	out.extend(40u32.to_le_bytes());
	out.extend(2i32.to_le_bytes());
	out.extend(2i32.to_le_bytes());
	out.extend(1u16.to_le_bytes());
	out.extend(bits.to_le_bytes());
	out.extend([0u8; 4]);
	out.extend((pixels.len() as u32).to_le_bytes());
	out.extend(2835i32.to_le_bytes());
	out.extend(2835i32.to_le_bytes());
	out.extend([0u8; 8]);
	out.extend(pixels);
	out
}

const BASE: &str = "[recipe]\nextends = \"base:afterglow\"\n[base]\nkind = \"afterglow-fork\"\niso_sha256 = \"ISO\"\n[remix]\ntitle = \"Test\"\n";

/// The kit's disc sum, so a recipe made for the proxy kit names the proxy disc.
fn iso_sha_of(kit: Option<&Path>) -> String {
	let Some(kit) = kit else {
		return ISO_SHA.into();
	};
	let bytes = if kit.is_dir() {
		std::fs::read(kit.join("kit.json")).ok()
	} else {
		let file = std::fs::File::open(kit).ok();
		file.and_then(|file| {
			let mut archive = tar::Archive::new(file);
			for entry in archive.entries().ok()? {
				let mut entry = entry.ok()?;
				if entry
					.path()
					.ok()?
					.to_string_lossy()
					.trim_start_matches("./")
					== "kit.json"
				{
					let mut out = Vec::new();
					std::io::Read::read_to_end(&mut entry, &mut out).ok()?;
					return Some(out);
				}
			}
			None
		})
	};
	bytes
		.and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
		.and_then(|info| info["iso"]["sha256"].as_str().map(str::to_string))
		.unwrap_or_else(|| ISO_SHA.into())
}

/// A remix folder at `folder` for the case.
fn make_remix(case: &toml::Table, folder: &Path, kit: Option<&Path>) -> Result<(), String> {
	let sha = iso_sha_of(kit);
	if let Some(name) = text(case, "fixture") {
		copy_tree(&fixtures().join("remixes").join(name), folder);
	} else if let Some(name) = text(case, "pattern") {
		let source = repo().join("patterns").join(name);
		if source.is_dir() {
			copy_tree(&source, folder);
		} else {
			std::fs::create_dir_all(folder).unwrap();
		}
		let pattern = std::fs::read_to_string(repo().join("patterns").join(format!("{name}.toml")))
			.map_err(|error| error.to_string())?;
		let mut lines: Vec<&str> = pattern.split('\n').collect();
		if let Some(start) = lines.iter().position(|line| *line == "[pattern]") {
			let end = start
				+ lines[start..]
					.iter()
					.position(|line| line.is_empty())
					.unwrap_or(0);
			lines.drain(start..=end);
		}
		let mut body = lines.join("\n").replace(
			"kind = \"afterglow-fork\"",
			&format!("kind = \"afterglow-fork\"\niso_sha256 = \"{sha}\""),
		);
		if !body.contains("\n[remix]") {
			body.push_str("\n[remix]\ntitle = \"Pattern test\"\n");
		}
		std::fs::write(folder.join("remix.toml"), body).unwrap();
	} else {
		std::fs::create_dir_all(folder).unwrap();
		let body = match (text(case, "toml"), text(case, "recipe")) {
			(Some(whole), _) => whole.replace("ISO", &sha),
			(None, extra) => format!("{}{}", BASE.replace("ISO", &sha), extra.unwrap_or("")),
		};
		std::fs::write(folder.join("remix.toml"), body).unwrap();
	}
	std::fs::create_dir_all(folder.join(".remix")).unwrap();
	std::fs::write(folder.join(".remix/owned"), "owned\n").unwrap();
	if !folder.join("disc.iso").exists() {
		std::fs::write(folder.join("disc.iso"), b"not a disc").unwrap();
	}
	for (name, body) in table(case, "files").into_iter().flatten() {
		let path = folder.join(name);
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(path, body.as_str().unwrap_or("")).unwrap();
	}
	for (name, bits) in table(case, "bmp").into_iter().flatten() {
		let path = folder.join(name);
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(path, bmp(bits.as_integer().unwrap_or(24) as u16)).unwrap();
	}
	Ok(())
}

fn edit_lock(folder: &Path, path: &str, value: Option<Value>) {
	let file = folder.join("remix.lock.json");
	let mut document: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
	let mut parts: Vec<&str> = path.split('/').collect();
	let leaf = parts.pop().unwrap();
	let mut node = &mut document;
	for part in parts {
		node = match part.parse::<usize>() {
			Ok(index) => &mut node[index],
			Err(_) => &mut node[part],
		};
	}
	match (value, node) {
		(Some(value), Value::Object(map)) => {
			map.insert(leaf.to_string(), value);
		}
		(Some(value), Value::Array(items)) => {
			let at = leaf.parse::<usize>().unwrap();
			if at >= items.len() {
				items.push(value);
			} else {
				items[at] = value;
			}
		}
		(None, Value::Object(map)) => {
			map.remove(leaf);
		}
		(None, Value::Array(items)) => {
			items.remove(leaf.parse::<usize>().unwrap());
		}
		_ => panic!("{path} is not in the lock"),
	}
	std::fs::write(file, remix_engine::core::canonical::dumps(&document, false)).unwrap();
}

fn mutate(folder: &Path, steps: &[toml::Value]) {
	for step in steps {
		let step = step.as_table().expect("a mutation is a table");
		if let Some(name) = text(step, "append") {
			use std::io::Write as _;
			let mut file = std::fs::OpenOptions::new()
				.append(true)
				.open(folder.join(name))
				.unwrap();
			file.write_all(text(step, "text").unwrap_or("").as_bytes())
				.unwrap();
		} else if let Some(name) = text(step, "replace") {
			let path = folder.join(name);
			let body = std::fs::read_to_string(&path).unwrap();
			let from = text(step, "from").unwrap();
			assert!(body.contains(from), "{name} has no {from:?}");
			std::fs::write(path, body.replace(from, text(step, "to").unwrap_or(""))).unwrap();
		} else if let Some(name) = text(step, "write") {
			let path = folder.join(name);
			std::fs::create_dir_all(path.parent().unwrap()).unwrap();
			std::fs::write(path, text(step, "text").unwrap_or("")).unwrap();
		} else if let Some(name) = text(step, "remove") {
			std::fs::remove_file(folder.join(name)).unwrap();
		} else if let Some(path) = text(step, "lock_delete") {
			edit_lock(folder, path, None);
		} else if let Some(path) = text(step, "lock_set") {
			let value: Value = serde_json::from_str(text(step, "value").unwrap()).unwrap();
			edit_lock(folder, path, Some(value));
		} else {
			panic!("unknown mutation {step:?}");
		}
	}
}

/// The standard error with times and folders taken out, so two runs can be read against each other.
fn tidy(stderr: &[u8], folders: &[&Path]) -> String {
	let mut text = String::from_utf8_lossy(stderr).into_owned();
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

/// The `[code]` at the end of an error line, if the output has one.
fn code_of(stderr: &str) -> Option<&str> {
	stderr.lines().rev().find_map(|line| {
		line.trim_end()
			.strip_suffix(']')?
			.rsplit_once('[')
			.map(|(_, code)| code)
	})
}

fn argv_for(
	case: &toml::Table,
	disc: Option<&Path>,
	kit: Option<&Path>,
	remix: &Path,
) -> Vec<String> {
	strings(case.get("argv"))
		.into_iter()
		.map(|arg| {
			arg.replace(
				"{disc}",
				&disc.map(|p| p.display().to_string()).unwrap_or_default(),
			)
			.replace(
				"{kit}",
				&kit.map(|p| p.display().to_string()).unwrap_or_default(),
			)
			.replace("{remix}", &remix.display().to_string())
		})
		.collect()
}

fn run_python(python: &str, source: &Path, work: &Path, argv: &[String]) -> Run {
	let mut command = Command::new(python);
	command
		.args(["-P", "-m", "remix_engine", "--work"])
		.arg(work)
		.args(argv)
		.env("PYTHONPATH", source)
		.env("PYTHONDONTWRITEBYTECODE", "1");
	for (key, _) in std::env::vars_os() {
		if key.to_string_lossy().starts_with("REMIX_") {
			command.env_remove(key);
		}
	}
	let output = command.output().expect("python runs");
	Run {
		code: output.status.code(),
		stdout: output.stdout,
		stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
	}
}

fn run_rust(work: &Path, argv: &[String]) -> Run {
	let output = engine()
		.arg("--work")
		.arg(work)
		.args(argv)
		.output()
		.expect("the binary runs");
	Run {
		code: output.status.code(),
		stdout: output.stdout,
		stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
	}
}

/// What differs between two runs of one case, or nothing.
fn differences(
	case: &toml::Table,
	python: &Run,
	rust: &Run,
	folders: (&Path, &Path),
	remixes: (&Path, &Path),
) -> Vec<String> {
	let compare = {
		let wanted = strings(case.get("compare"));
		if wanted.is_empty() {
			vec!["exit".to_string(), "stdout".into(), "stderr".into()]
		} else {
			wanted
		}
	};
	let mut found = Vec::new();
	for what in compare {
		match what.as_str() {
			"exit" if python.code != rust.code => {
				found.push(format!(
					"exit code: python {:?}, rust {:?}",
					python.code, rust.code
				));
			}
			"stdout" if python.stdout != rust.stdout => {
				let at = python
					.stdout
					.iter()
					.zip(&rust.stdout)
					.position(|(a, b)| a != b)
					.unwrap_or(python.stdout.len().min(rust.stdout.len()));
				let show = |bytes: &[u8]| {
					String::from_utf8_lossy(&bytes[at.saturating_sub(40)..bytes.len().min(at + 80)])
						.into_owned()
				};
				found.push(format!(
					"stdout differs at byte {at}:\n  python: {:?}\n  rust:   {:?}",
					show(&python.stdout),
					show(&rust.stdout)
				));
			}
			"stderr" => {
				let one = tidy(python.stderr.as_bytes(), &[folders.0, remixes.0]);
				let two = tidy(rust.stderr.as_bytes(), &[folders.1, remixes.1]);
				// The parser's own words are not the engine's; the code says what happened.
				let own_words = |text: &str| {
					text.contains("cannot be read:") || text.contains("is not readable JSON:")
				};
				let same = if own_words(&one) && own_words(&two) {
					code_of(&one) == code_of(&two)
				} else {
					one == two
				};
				if !same {
					found.push(format!("stderr:\n  python: {one:?}\n  rust:   {two:?}"));
				}
			}
			other if other.starts_with("file:") => {
				let name = &other[5..];
				let (a, b) = (
					std::fs::read(remixes.0.join(name)).ok(),
					std::fs::read(remixes.1.join(name)).ok(),
				);
				if a != b {
					found.push(format!(
						"{name}: python {:?} bytes, rust {:?} bytes, and they differ",
						a.as_ref().map(Vec::len),
						b.as_ref().map(Vec::len)
					));
				}
			}
			_ => {}
		}
	}
	found
}

#[test]
fn every_case_gives_the_python_engines_bytes() {
	let (source, python) = match oracle() {
		Ok(found) => found,
		Err(why) => {
			assert!(!required(), "REMIX_REQUIRE_ORACLE=1 and {why}");
			eprintln!("SKIPPED: {why}");
			return;
		}
	};
	let mut cases: Vec<(String, toml::Table)> = Vec::new();
	let mut files: Vec<PathBuf> =
		std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/diff"))
			.unwrap()
			.map(|entry| entry.unwrap().path())
			.filter(|path| {
				path.file_name().is_some_and(|name| {
					name.to_string_lossy().starts_with("r3-")
						&& name.to_string_lossy().ends_with(".toml")
				})
			})
			.collect();
	files.sort();
	for file in &files {
		let document: toml::Table = std::fs::read_to_string(file).unwrap().parse().unwrap();
		for case in document["case"].as_array().expect("[[case]] tables") {
			let case = case.as_table().unwrap().clone();
			cases.push((text(&case, "name").expect("a name").to_string(), case));
		}
	}
	assert!(cases.len() > 100, "{} cases", cases.len());
	let mut inputs = Inputs {
		root: tempfile::tempdir().unwrap(),
		discs: BTreeMap::new(),
		kits: BTreeMap::new(),
	};
	let newer_toml = oracle_reads_toml_1_1(&python);
	let (mut ran, mut skipped) = (0, 0);
	let mut failures: Vec<String> = Vec::new();
	for (name, case) in &cases {
		if newer_toml && case.get("toml_1_0_oracle").and_then(toml::Value::as_bool) == Some(true) {
			skipped += 1;
			continue;
		}
		let disc = match inputs.disc(case) {
			Ok(disc) => disc,
			Err(why) if why == "skip" => {
				skipped += 1;
				continue;
			}
			Err(why) => panic!("{name}: {why}"),
		};
		let kit = match inputs.kit(text(case, "kit").unwrap_or("none")) {
			Ok(kit) => kit,
			Err(why) if why == "skip" => {
				skipped += 1;
				continue;
			}
			Err(why) => panic!("{name}: {why}"),
		};
		let case_root = inputs.root.path().join(format!("run-{ran}"));
		let (work_py, work_rs) = (case_root.join("work-py"), case_root.join("work-rs"));
		let (remix_py, remix_rs) = (case_root.join("remix-py"), case_root.join("remix-rs"));
		let has_remix = ["fixture", "pattern", "recipe", "toml"]
			.iter()
			.any(|key| case.contains_key(*key));
		if has_remix {
			make_remix(case, &remix_py, kit.as_deref())
				.unwrap_or_else(|why| panic!("{name}: {why}"));
			if case
				.get("pre_lock")
				.and_then(toml::Value::as_bool)
				.unwrap_or(false)
			{
				let mut argv = vec![
					"lock".to_string(),
					"--dir".into(),
					remix_py.display().to_string(),
				];
				if let Some(kit) = &kit {
					argv.extend(["--kit".to_string(), kit.display().to_string()]);
				}
				let first = run_python(&python, &source, &work_py, &argv);
				assert_eq!(
					first.code,
					Some(0),
					"{name}: the first lock: {}",
					first.stderr
				);
			}
			if let Some(steps) = case.get("mutate").and_then(toml::Value::as_array) {
				mutate(&remix_py, steps);
			}
			copy_tree(&remix_py, &remix_rs);
		}
		let argv_py = argv_for(case, disc.as_deref(), kit.as_deref(), &remix_py);
		let argv_rs = argv_for(case, disc.as_deref(), kit.as_deref(), &remix_rs);
		let python_run = run_python(&python, &source, &work_py, &argv_py);
		let rust_run = run_rust(&work_rs, &argv_rs);
		ran += 1;
		let found = differences(
			case,
			&python_run,
			&rust_run,
			(&work_py, &work_rs),
			(&remix_py, &remix_rs),
		);
		if !found.is_empty() {
			failures.push(format!("{name}: {}", found.join("\n")));
		}
	}
	let version = Command::new(&python)
		.arg("--version")
		.output()
		.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
		.unwrap_or_default();
	eprintln!(
		"{ran} cases compared, {skipped} skipped (oracle: {version}, reads TOML 1.1: {newer_toml})"
	);
	assert!(ran > 400, "only {ran} cases ran");
	assert!(
		failures.is_empty(),
		"{} of {ran} cases differ:\n{}",
		failures.len(),
		failures.join("\n\n")
	);
}
