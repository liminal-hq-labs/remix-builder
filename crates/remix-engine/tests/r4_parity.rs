// The Python engine as an oracle for WP-RMX-R4's commands: every case in `tests/r4-cases/*.toml` runs on both engines and the results,
// the files they write included, are compared byte for byte.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! This is the package's own runner, in the manner of `r3_parity.rs`: a kit with a git checkout, a kit the oracle made handed to
//! `inventory`, a damaged kit and a kit of the proxy disc are chains the shared harness's `tests/diff/*.toml` cannot say. The format
//! (one `[[case]]` per command run):
//!
//! - `name`, `argv`: the command line after the work folder. `{disc}`, `{kit}`, `{fork}`, `{commit}`, `{remix}` and `{out}` stand for the
//!   inputs below and the engine's own output folder.
//! - `disc`: `fork` (the synthetic fork disc), `rl`, `text`, `missing`, `proxy` (`REMIX_PROXY_ISO`, local only), or a table with `add`
//!   and `drop`, as `r3-cases` has.
//! - `fork`: a git checkout, `readme` (its README is the disc's), `readme-other` (it differs), `inventory` (the inventory tests'
//!   checkout) or `proxy` (`REMIX_FORK_CHECKOUT`, local only). `commit` replaces its commit in `{commit}`.
//! - `kit`: `none`, `folder` (the inventory tests' kit folder), `folder-fork` (that, with the checkout's commit and a Porchlight file),
//!   `min` (the fixture without its trees), `built` (the oracle's kit of `disc`, with `fork` and `commit` when given), `damaged` (a
//!   table: `mode` is `byte`, `no-sums`, `truncated`, `text`, `empty` or `schema`) or `proxy` (`REMIX_PROXY_KIT`, local only).
//! - `remix`: a folder of `engine/tests/fixtures/remixes` for `{remix}`, with `append` text added to its `remix.toml`.
//! - `compare`: any of `exit`, `stdout`, `stderr` and `file:NAME` (a file under `{out}`). The default is the first three.
//!
//! The oracle is `python3 -P -m remix_engine` with `PYTHONPATH` at `REMIX_ENGINE_ORACLE` (by default this checkout's `engine/src`) and
//! runs only when a `python3` of 3.12 or later is on the host; otherwise the test prints `SKIPPED`, or fails with
//! `REMIX_REQUIRE_ORACLE=1`. Cases that need a tool or the proxy disc skip the same way. A tar from the oracle is compared after its device
//! fields are blanked when the oracle's `tarfile` writes `0000000` there (Python 3.12 does; 3.13 and later leave them empty, as the
//! engine does), so what is compared is the rest of the bytes, checksums included.
#![cfg(unix)]

mod common;
mod r4_common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::engine;
use r4_common::{
	PUBLISHER, Tree, copy_tree, disc_tools, fixtures, fork_checkout, make_kit, repo,
	synthetic_disc, with_commit,
};

fn required() -> bool {
	std::env::var("REMIX_REQUIRE_ORACLE").is_ok_and(|value| value == "1")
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

fn strings(value: Option<&toml::Value>) -> Vec<String> {
	value
		.and_then(toml::Value::as_array)
		.into_iter()
		.flatten()
		.filter_map(|item| item.as_str().map(str::to_string))
		.collect()
}

fn python_command(python: &str, source: &Path) -> Command {
	let mut command = Command::new(python);
	command
		.env("PYTHONPATH", source)
		.env("PYTHONDONTWRITEBYTECODE", "1");
	for (key, _) in std::env::vars_os() {
		if key.to_string_lossy().starts_with("REMIX_") {
			command.env_remove(key);
		}
	}
	command
}

fn run_python(python: &str, source: &Path, work: &Path, argv: &[String]) -> Run {
	let output = python_command(python, source)
		.args(["-P", "-m", "remix_engine", "--work"])
		.arg(work)
		.args(argv)
		.stdin(std::process::Stdio::null())
		.output()
		.expect("python runs");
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
		.stdin(std::process::Stdio::null())
		.output()
		.expect("the binary runs");
	Run {
		code: output.status.code(),
		stdout: output.stdout,
		stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
	}
}

/// Whether the oracle's `tarfile` writes `0000000` in the device fields of a plain file (Python 3.12) or leaves them empty.
fn oracle_writes_device_zeros(python: &str, source: &Path) -> bool {
	let output = python_command(python, source)
		.args([
			"-c",
			"import io, tarfile\nb = io.BytesIO()\nt = tarfile.open(fileobj=b, mode='w', format=tarfile.USTAR_FORMAT)\ni = tarfile.TarInfo('x')\nt.addfile(i)\nt.close()\nprint(b.getvalue()[329])",
		])
		.output()
		.expect("python runs");
	String::from_utf8_lossy(&output.stdout).trim() == "48"
}

/// A tar with its device fields blanked and its checksums made again.
fn blank_devices(data: &[u8]) -> Vec<u8> {
	let mut out = data.to_vec();
	let mut at = 0;
	while at + 512 <= out.len() && out[at..at + 512].iter().any(|byte| *byte != 0) {
		out[at + 329..at + 345].fill(0);
		out[at + 148..at + 156].fill(b' ');
		let sum: u32 = out[at..at + 512].iter().map(|byte| u32::from(*byte)).sum();
		out[at + 148..at + 155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
		let size = std::str::from_utf8(&out[at + 124..at + 135])
			.ok()
			.and_then(|digits| usize::from_str_radix(digits.trim_matches('\0').trim(), 8).ok())
			.unwrap_or(0);
		at += 512 + size.div_ceil(512) * 512;
	}
	out
}

/// The standard error with times and folders taken out, so two runs can be read against each other.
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

/// The `[code]` at the end of an error line, if the output has one.
fn code_of(stderr: &str) -> Option<&str> {
	stderr.lines().rev().find_map(|line| {
		line.trim_end()
			.strip_suffix(']')?
			.rsplit_once('[')
			.map(|(_, code)| code)
	})
}

/// The inputs of one run of the suite: discs, checkouts and kits are made once.
struct Inputs {
	root: tempfile::TempDir,
	python: String,
	source: PathBuf,
	discs: BTreeMap<String, Option<PathBuf>>,
	forks: BTreeMap<String, Option<(PathBuf, String)>>,
	kits: BTreeMap<String, Result<Option<PathBuf>, String>>,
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
				"proxy" => std::env::var_os("REMIX_PROXY_ISO")
					.map(PathBuf::from)
					.filter(|path| path.is_file())
					.ok_or_else(|| "skip".to_string()),
				"fork" | "rl" => {
					if !disc_tools() {
						return Err("skip".into());
					}
					let tree = Tree {
						rl: word == "rl",
						..Tree::default()
					};
					Ok(synthetic_disc(&folder, "disc", &tree, PUBLISHER))
				}
				other => Err(format!("unknown disc {other}")),
			},
			toml::Value::Table(spec) => {
				if !disc_tools() {
					return Err("skip".into());
				}
				let drop: Vec<String> = strings(spec.get("drop"));
				let drop_refs: Vec<&str> = drop.iter().map(String::as_str).collect();
				let mut added: Vec<(String, Vec<u8>)> = Vec::new();
				for (key, how) in [("add", 0), ("add_utf16", 1)] {
					for (name, body) in spec
						.get(key)
						.and_then(toml::Value::as_table)
						.into_iter()
						.flatten()
					{
						let body = body.as_str().unwrap_or("");
						let bytes = if how == 0 {
							body.as_bytes().to_vec()
						} else {
							let mut out = vec![0xff, 0xfe];
							out.extend(body.encode_utf16().flat_map(u16::to_le_bytes));
							out
						};
						added.push((name.clone(), bytes));
					}
				}
				let add_refs: Vec<(&str, &[u8])> = added
					.iter()
					.map(|(name, data)| (name.as_str(), data.as_slice()))
					.collect();
				let tree = Tree {
					rl: false,
					drop: &drop_refs,
					add: &add_refs,
				};
				Ok(synthetic_disc(&folder, "disc", &tree, PUBLISHER))
			}
			_ => Err("a disc is a word or a table".into()),
		}
	}

	fn fork(
		&mut self,
		name: &str,
		disc: Option<&Path>,
	) -> Result<Option<(PathBuf, String)>, String> {
		let key = format!(
			"{name}@{}",
			disc.map(|path| path.display().to_string())
				.unwrap_or_default()
		);
		if let Some(found) = self.forks.get(&key) {
			return found.clone().map(Some).ok_or_else(|| "skip".to_string());
		}
		let folder = self.root.path().join(format!("fork-{}", self.forks.len()));
		std::fs::create_dir_all(&folder).unwrap();
		let made = match name {
			"readme" | "readme-other" => {
				if !r4_common::have_git() {
					Err("skip".to_string())
				} else {
					let mut readme =
						std::fs::read(fixtures().join("synthetic-fork/README-AFTERGLOW.txt"))
							.unwrap();
					if name == "readme-other" {
						readme.extend(b"more\r\n");
					}
					Ok(remix_engine_testkit::checkout::fork_checkout(
						&folder, &readme,
					))
				}
			}
			"inventory" => {
				if !r4_common::have_git() {
					Err("skip".to_string())
				} else {
					let dusk = r4_common::sha256(
						&std::fs::read(
							fixtures().join("synthetic-fork/reactos/Web/Wallpaper/Dusk.bmp"),
						)
						.unwrap(),
					);
					Ok(fork_checkout(&folder, &dusk))
				}
			}
			"proxy" => {
				let path = std::env::var_os("REMIX_FORK_CHECKOUT")
					.map(PathBuf::from)
					.filter(|path| path.join(".git").exists());
				path.map(|path| (path, "65534646eb6cc9f537c4d5b64d4a4278086bc17d".to_string()))
					.ok_or_else(|| "skip".to_string())
			}
			other => Err(format!("unknown fork {other}")),
		};
		self.forks.insert(key, made.clone().ok());
		made.map(Some)
	}

	/// The kit a case reads, made once.
	fn kit(
		&mut self,
		case: &toml::Table,
		disc: Option<&Path>,
		fork: Option<&(PathBuf, String)>,
	) -> Result<Option<PathBuf>, String> {
		let spec = case
			.get("kit")
			.cloned()
			.unwrap_or_else(|| toml::Value::String("none".into()));
		let commit = text(case, "commit").map(str::to_string);
		let key = format!(
			"{spec}|{}|{}|{}",
			disc.map(|p| p.display().to_string()).unwrap_or_default(),
			fork.map(|f| f.1.clone()).unwrap_or_default(),
			commit.clone().unwrap_or_default()
		);
		if let Some(found) = self.kits.get(&key) {
			return found.clone();
		}
		let made = self.make_kit(&spec, disc, fork, commit.as_deref());
		self.kits.insert(key, made.clone());
		made
	}

	fn make_kit(
		&self,
		spec: &toml::Value,
		disc: Option<&Path>,
		fork: Option<&(PathBuf, String)>,
		commit: Option<&str>,
	) -> Result<Option<PathBuf>, String> {
		let folder = self.root.path().join(format!("kit-{}", self.kits.len()));
		std::fs::create_dir_all(&folder).unwrap();
		let word = spec.as_str().map(str::to_string).or_else(|| {
			spec.as_table()
				.and_then(|table| table.get("mode"))
				.map(|_| "damaged".to_string())
		});
		match word.as_deref() {
			Some("none") => Ok(None),
			Some("folder") => Ok(Some(make_kit(&folder, &[], &[]))),
			Some("folder-fork") => {
				let kit = make_kit(&folder, &[("reactos/system32/AGPORCH.EXE", b"tour\n")], &[]);
				let (_, found) = fork.ok_or("folder-fork needs a fork")?;
				with_commit(&kit, Some(commit.unwrap_or(found)));
				Ok(Some(kit))
			}
			Some("min") => {
				let kit = folder.join("kit");
				copy_tree(&fixtures().join("kit-min"), &kit);
				Ok(Some(kit))
			}
			Some("proxy") => std::env::var_os("REMIX_PROXY_KIT")
				.map(PathBuf::from)
				.filter(|path| path.exists())
				.map(Some)
				.ok_or_else(|| "skip".to_string()),
			Some("built") | Some("damaged") => {
				let disc = disc.ok_or("a built kit needs a disc")?;
				let out = folder.join("kit.tar");
				let mut argv: Vec<String> = vec![
					"kit".into(),
					"--iso".into(),
					disc.display().to_string(),
					"--out".into(),
					out.display().to_string(),
				];
				if let Some((repository, found)) = fork {
					argv.extend([
						"--fork".into(),
						repository.display().to_string(),
						"--fork-commit".into(),
						commit.unwrap_or(found).to_string(),
					]);
				}
				let made = run_python(&self.python, &self.source, &folder.join("work"), &argv);
				if made.code != Some(0) {
					return Err(format!(
						"the oracle could not make the kit: {}",
						made.stderr
					));
				}
				match spec
					.as_table()
					.and_then(|table| table.get("mode"))
					.and_then(toml::Value::as_str)
				{
					None => Ok(Some(out)),
					Some(mode) => Ok(Some(damage(&out, mode, &folder))),
				}
			}
			other => Err(format!("unknown kit {other:?}")),
		}
	}
}

/// A damaged copy of a kit tar.
fn damage(kit: &Path, mode: &str, folder: &Path) -> PathBuf {
	let data = std::fs::read(kit).unwrap();
	let target = folder.join(format!("damaged-{mode}.tar"));
	match mode {
		"byte" => {
			let needle = b"\"afterglow-fork\"";
			let at = data
				.windows(needle.len())
				.position(|window| window == needle)
				.unwrap();
			let mut broken = data.clone();
			broken[at + 14] = b'j';
			std::fs::write(&target, broken).unwrap();
		}
		"truncated" => std::fs::write(&target, &data[..data.len() / 3]).unwrap(),
		"text" => std::fs::write(&target, "not a tar").unwrap(),
		"empty" => std::fs::write(&target, "").unwrap(),
		"no-sums" | "schema" => {
			// The same members without `SHA256SUMS` (or with the wrong schema and its own sums), written by the engine's own writer.
			let mut files = remix_engine::kit::kit::read_members(kit).unwrap();
			files.remove("SHA256SUMS");
			if mode == "schema" {
				let mut info: serde_json::Value =
					serde_json::from_slice(&files["kit.json"]).unwrap();
				info["schema"] = serde_json::json!(2);
				files.insert(
					"kit.json".into(),
					remix_engine::core::canonical::dumps_bytes(&info, false),
				);
				remix_engine::kit::kit::write_tar(&target, &files).unwrap();
			} else {
				let mut builder = tar::Builder::new(std::fs::File::create(&target).unwrap());
				for (name, bytes) in &files {
					let mut header = tar::Header::new_ustar();
					header.set_size(bytes.len() as u64);
					header.set_cksum();
					builder
						.append_data(&mut header, name, bytes.as_slice())
						.unwrap();
				}
				builder.finish().unwrap();
			}
		}
		other => panic!("unknown damage {other}"),
	}
	target
}

fn fill(
	argv: &[String],
	disc: Option<&Path>,
	kit: Option<&Path>,
	fork: Option<&(PathBuf, String)>,
	commit: Option<&str>,
	remix: &Path,
	out: &Path,
) -> Vec<String> {
	let show = |path: Option<&Path>| path.map(|p| p.display().to_string()).unwrap_or_default();
	argv.iter()
		.map(|arg| {
			arg.replace("{disc}", &show(disc))
				.replace("{kit}", &show(kit))
				.replace("{fork}", &show(fork.map(|f| f.0.as_path())))
				.replace(
					"{commit}",
					commit.or(fork.map(|f| f.1.as_str())).unwrap_or(""),
				)
				.replace("{remix}", &remix.display().to_string())
				.replace("{out}", &out.display().to_string())
		})
		.collect()
}

/// What differs between two runs of one case, or nothing.
fn differences(
	case: &toml::Table,
	python: &Run,
	rust: &Run,
	folders: [&Path; 2],
	devices: bool,
) -> Vec<String> {
	let wanted = strings(case.get("compare"));
	let compare = if wanted.is_empty() {
		vec!["exit".to_string(), "stdout".into(), "stderr".into()]
	} else {
		wanted
	};
	let mut found = Vec::new();
	for what in compare {
		match what.as_str() {
			"exit" if python.code != rust.code => {
				found.push(format!(
					"exit code: python {:?}, rust {:?}\n  python: {}\n  rust:   {}",
					python.code, rust.code, python.stderr, rust.stderr
				));
			}
			"stdout" if python.stdout != rust.stdout => {
				found.push(format!(
					"stdout differs:\n  python: {:?}\n  rust:   {:?}",
					String::from_utf8_lossy(&python.stdout),
					String::from_utf8_lossy(&rust.stdout)
				));
			}
			"stderr" => {
				let one = tidy(&python.stderr, &[folders[0]]);
				let two = tidy(&rust.stderr, &[folders[1]]);
				if one != two {
					found.push(format!("stderr:\n  python: {one:?}\n  rust:   {two:?}"));
				}
			}
			"code" => {
				if code_of(&python.stderr) != code_of(&rust.stderr) {
					found.push(format!(
						"error code: python {:?}, rust {:?}",
						code_of(&python.stderr),
						code_of(&rust.stderr)
					));
				}
			}
			other if other.starts_with("file:") => {
				let name = &other[5..];
				let read = |folder: &Path, is_python: bool| {
					let bytes = std::fs::read(folder.join("out").join(name)).ok();
					match bytes {
						Some(bytes) if devices && is_python && name.ends_with(".tar") => {
							Some(blank_devices(&bytes))
						}
						other => other,
					}
				};
				let (a, b) = (read(folders[0], true), read(folders[1], false));
				if a != b {
					let at = match (&a, &b) {
						(Some(a), Some(b)) => a
							.iter()
							.zip(b)
							.position(|(x, y)| x != y)
							.unwrap_or(a.len().min(b.len())),
						_ => 0,
					};
					found.push(format!(
						"{name}: python {:?} bytes, rust {:?} bytes, first difference at byte {at}",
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

fn load_cases() -> Vec<(String, toml::Table)> {
	let mut files: Vec<PathBuf> =
		std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/r4-cases"))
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
	assert!(cases.len() >= 20, "{} cases", cases.len());
	let mut names: Vec<&String> = cases.iter().map(|(name, _)| name).collect();
	names.sort();
	names.dedup();
	assert_eq!(names.len(), cases.len());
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
	let devices = oracle_writes_device_zeros(&python, &source);
	let mut inputs = Inputs {
		root: tempfile::tempdir().unwrap(),
		python: python.clone(),
		source: source.clone(),
		discs: BTreeMap::new(),
		forks: BTreeMap::new(),
		kits: BTreeMap::new(),
	};
	let (mut ran, mut skipped) = (0, 0);
	let mut failures: Vec<String> = Vec::new();
	for (name, case) in load_cases() {
		let skip = |why: String, skipped: &mut i32| {
			if why != "skip" {
				panic!("{name}: {why}");
			}
			eprintln!("skipped {name}");
			*skipped += 1;
		};
		let disc = match inputs.disc(&case) {
			Ok(disc) => disc,
			Err(why) => {
				skip(why, &mut skipped);
				continue;
			}
		};
		let fork = match text(&case, "fork") {
			None => None,
			Some(kind) => match inputs.fork(kind, disc.as_deref()) {
				Ok(fork) => fork,
				Err(why) => {
					skip(why, &mut skipped);
					continue;
				}
			},
		};
		let kit = match inputs.kit(&case, disc.as_deref(), fork.as_ref()) {
			Ok(kit) => kit,
			Err(why) => {
				skip(why, &mut skipped);
				continue;
			}
		};
		let case_root = inputs.root.path().join(format!("run-{ran}"));
		let mut remixes = [PathBuf::new(), PathBuf::new()];
		let mut work = [PathBuf::new(), PathBuf::new()];
		for (at, which) in ["py", "rs"].iter().enumerate() {
			work[at] = case_root.join(format!("{which}/work"));
			std::fs::create_dir_all(case_root.join(format!("{which}/out"))).unwrap();
			remixes[at] = case_root.join(format!("{which}/remix"));
			if let Some(fixture) = text(&case, "remix") {
				copy_tree(&fixtures().join("remixes").join(fixture), &remixes[at]);
				if let Some(extra) = text(&case, "append") {
					let file = remixes[at].join("remix.toml");
					let body = std::fs::read_to_string(&file).unwrap();
					std::fs::write(file, format!("{body}{extra}")).unwrap();
				}
			}
		}
		let argv: Vec<String> = strings(case.get("argv"));
		let commit = text(&case, "commit");
		let argv_for = |at: usize, which: &str| {
			fill(
				&argv,
				disc.as_deref(),
				kit.as_deref(),
				fork.as_ref(),
				commit,
				&remixes[at],
				&case_root.join(format!("{which}/out")),
			)
		};
		let python_run = run_python(&python, &source, &work[0], &argv_for(0, "py"));
		let rust_run = run_rust(&work[1], &argv_for(1, "rs"));
		ran += 1;
		eprintln!("{name}: exit {:?} and {:?}", python_run.code, rust_run.code);
		let found = differences(
			&case,
			&python_run,
			&rust_run,
			[&case_root.join("py"), &case_root.join("rs")],
			devices,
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
		"{ran} cases compared, {skipped} skipped (oracle: {version}, writes device zeros: {devices})"
	);
	assert!(
		failures.is_empty(),
		"{} of {ran} cases differ:\n{}",
		failures.len(),
		failures.join("\n\n")
	);
	if disc_tools() && r4_common::have_git() {
		assert!(ran >= 20, "only {ran} cases ran");
	}
}

#[test]
fn the_kit_min_members_make_the_same_tar_in_both() {
	let (source, python) = match oracle() {
		Ok(found) => found,
		Err(why) => {
			assert!(!required(), "REMIX_REQUIRE_ORACLE=1 and {why}");
			eprintln!("SKIPPED: {why}");
			return;
		}
	};
	let folder = tempfile::tempdir().unwrap();
	let target = folder.path().join("py.tar");
	let script = r#"
import sys
from pathlib import Path
from remix_engine import kit
fixtures = Path(sys.argv[1])
files = {name: (fixtures / name).read_bytes() for name in ("kit.json", "base.json")}
files["notices/LICENSES/COPYING"] = b"copying\n"
files["notices/README-AFTERGLOW.txt"] = b""
files["d" * 120 + "/" + "f" * 60] = b"long name\n"
files["né.txt"] = "café\n".encode()
files["x" * 100] = b"x" * 513
kit.write_tar(Path(sys.argv[2]), files)
"#;
	let output = python_command(&python, &source)
		.args(["-P", "-c", script])
		.arg(fixtures().join("kit-min"))
		.arg(&target)
		.env("PYTHONPATH", &source)
		.output()
		.unwrap();
	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
	for name in ["kit.json", "base.json"] {
		files.insert(
			name.into(),
			std::fs::read(fixtures().join("kit-min").join(name)).unwrap(),
		);
	}
	files.insert("notices/LICENSES/COPYING".into(), b"copying\n".to_vec());
	files.insert("notices/README-AFTERGLOW.txt".into(), Vec::new());
	files.insert(
		format!("{}/{}", "d".repeat(120), "f".repeat(60)),
		b"long name\n".to_vec(),
	);
	files.insert("n\u{e9}.txt".into(), "caf\u{e9}\n".as_bytes().to_vec());
	files.insert("x".repeat(100), vec![b'x'; 513]);
	let theirs = std::fs::read(&target).unwrap();
	let theirs = if oracle_writes_device_zeros(&python, &source) {
		blank_devices(&theirs)
	} else {
		theirs
	};
	assert!(remix_engine::kit::kit::tar_bytes(&files).unwrap() == theirs);
}

// ---- the proxy disc (local only) --------------------------------------------------------------------------------------------------

fn proxy() -> Option<PathBuf> {
	std::env::var_os("REMIX_PROXY_ISO")
		.map(PathBuf::from)
		.filter(|path| path.is_file())
}

/// The kit of the proxy disc by each engine on this machine: the same SHA-256, and the reference kit's when the same tools made it.
#[test]
#[ignore = "needs the proxy disc (REMIX_PROXY_ISO) and the oracle"]
fn the_proxy_disc_makes_the_same_kit_in_both_engines() {
	let Some(iso) = proxy() else {
		panic!("REMIX_PROXY_ISO is not set");
	};
	let (source, python) = oracle().expect("the oracle");
	let folder = tempfile::tempdir().unwrap();
	let work = std::env::var_os("REMIX_WORK")
		.map(PathBuf::from)
		.unwrap_or_else(|| folder.path().join("work"));
	let timed = |label: &str, run: &dyn Fn(&Path) -> Run| {
		let out = folder.path().join(format!("{label}.tar"));
		let started = std::time::Instant::now();
		let ran = run(&out);
		assert_eq!(ran.code, Some(0), "{label}: {}", ran.stderr);
		let seconds = started.elapsed().as_secs_f64();
		let sha = remix_engine::core::hashing::sha256_file(&out).unwrap();
		eprintln!("{label}: {sha} in {seconds:.1} s");
		(out, sha, seconds)
	};
	let args = |out: &Path| {
		vec![
			"kit".to_string(),
			"--iso".into(),
			iso.display().to_string(),
			"--out".into(),
			out.display().to_string(),
		]
	};
	// A first run of each fills the extraction cache; the second is the one that is timed, as the brief's budget reads.
	let _ = timed("py-cold", &|out| {
		run_python(&python, &source, &work, &args(out))
	});
	let (py, py_sha, py_seconds) =
		timed("py", &|out| run_python(&python, &source, &work, &args(out)));
	let _ = timed("rs-cold", &|out| run_rust(&work, &args(out)));
	let (rs, rs_sha, rs_seconds) = timed("rs", &|out| run_rust(&work, &args(out)));
	assert_eq!(
		py_sha,
		rs_sha,
		"the kits differ: {} and {}",
		py.display(),
		rs.display()
	);
	eprintln!("python {py_seconds:.1} s, rust {rs_seconds:.1} s");
	assert!(
		rs_seconds <= py_seconds * 1.1 + 1.0,
		"the Rust kit took {rs_seconds:.1} s against Python's {py_seconds:.1} s"
	);
	// The reference kit of this machine was made with the fork's checkout and the commit named by `REMIX_PROXY_FORK_COMMIT`.
	if let (Some(reference), Some(fork), Some(commit)) = (
		std::env::var_os("REMIX_PROXY_KIT_REFERENCE").map(PathBuf::from),
		std::env::var_os("REMIX_FORK_CHECKOUT"),
		std::env::var("REMIX_PROXY_FORK_COMMIT").ok(),
	) {
		let wanted = remix_engine::core::hashing::sha256_file(&reference).unwrap();
		for (label, run) in [("py-fork", true), ("rs-fork", false)] {
			let out = folder.path().join(format!("{label}.tar"));
			let mut argv = args(&out);
			argv.extend([
				"--fork".into(),
				fork.to_string_lossy().into_owned(),
				"--fork-commit".into(),
				commit.clone(),
			]);
			let ran = if run {
				run_python(&python, &source, &work, &argv)
			} else {
				run_rust(&work, &argv)
			};
			assert_eq!(ran.code, Some(0), "{label}: {}", ran.stderr);
			let sha = remix_engine::core::hashing::sha256_file(&out).unwrap();
			eprintln!(
				"{label}: {sha}; reference {}: {wanted}",
				reference.display()
			);
			assert_eq!(sha, wanted, "{label} is not the reference kit");
		}
	}
}

#[test]
fn blanking_the_device_fields_turns_a_python_3_12_tar_into_the_engines() {
	let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
	files.insert("kit.json".into(), b"{}\n".to_vec());
	files.insert("notices/LICENSES/COPYING".into(), vec![b'x'; 700]);
	let ours = remix_engine::kit::kit::tar_bytes(&files).unwrap();
	// What Python 3.12 writes: `0000000` and a NUL in each device field, and the checksum that follows.
	let mut theirs = ours.clone();
	let mut at = 0;
	while at + 512 <= theirs.len() && theirs[at..at + 512].iter().any(|byte| *byte != 0) {
		theirs[at + 329..at + 337].copy_from_slice(b"0000000\0");
		theirs[at + 337..at + 345].copy_from_slice(b"0000000\0");
		theirs[at + 148..at + 156].fill(b' ');
		let sum: u32 = theirs[at..at + 512]
			.iter()
			.map(|byte| u32::from(*byte))
			.sum();
		theirs[at + 148..at + 155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
		let size =
			usize::from_str_radix(std::str::from_utf8(&theirs[at + 124..at + 135]).unwrap(), 8)
				.unwrap();
		at += 512 + size.div_ceil(512) * 512;
	}
	assert!(theirs != ours);
	assert!(blank_devices(&theirs) == ours);
	assert!(blank_devices(&ours) == ours);
}
