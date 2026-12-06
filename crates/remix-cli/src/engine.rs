// Finding and running remix-engine: the one place the Rust side's end of the engine boundary lives.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The engine boundary (`docs/briefs/engine/INTERFACES.md` "Runs as" and "Finding it"; RMX-68).
//!
//! The engine runs as `python3 -P -m remix_engine [--work W] [--memory-max B] COMMAND ...` with
//! `PYTHONPATH` set to its root (a folder holding `remix_engine/`, or a `.pyz` file) and a
//! controlled environment. It is found, first match wins, at `$REMIX_ENGINE`, beside the binary,
//! under `../share/remix-builder/`, or in a checkout's `engine/src`. Once per process `--version`
//! checks that what was found is `remix-engine`.

use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use remix_events::catalogue;
use serde_json::Value;

use crate::context::{Ctx, MEMORY_CAP_BYTES};
use crate::error::CliError;

/// The interpreter and flags every engine run starts with.
pub const ARGV: [&str; 4] = ["python3", "-P", "-m", "remix_engine"];

/// An engine that was found and answered its handshake.
#[derive(Clone, Debug)]
pub struct Engine {
	/// A folder holding `remix_engine/`, or a `.pyz` file.
	pub root: PathBuf,
	/// The version `--version` named.
	pub version: String,
	/// The commit it named, when it did.
	pub commit: Option<String>,
}

fn valid_root(path: &Path) -> bool {
	if path.is_file() {
		path.extension().is_some_and(|ext| ext == "pyz")
	} else {
		path.join("remix_engine").is_dir()
	}
}

/// Where the engine would be looked for, in order, from the binary at `exe`.
pub fn candidates(exe: &Path) -> Vec<PathBuf> {
	let mut found = Vec::new();
	if let Some(path) = std::env::var_os("REMIX_ENGINE")
		&& !path.is_empty()
	{
		found.push(PathBuf::from(path));
		return found;
	}
	let exe = remix_model::safe::resolve(exe);
	if let Some(dir) = exe.parent() {
		found.push(dir.join("remix-engine.pyz"));
		found.push(dir.join("../share/remix-builder/remix-engine.pyz"));
	}
	for ancestor in exe.ancestors().skip(1) {
		found.push(ancestor.join("engine/src"));
	}
	found
}

/// The engine's root, or the places tried.
pub fn locate(exe: &Path) -> Result<PathBuf, Vec<PathBuf>> {
	let tried = candidates(exe);
	tried
		.iter()
		.find(|path| valid_root(path))
		.cloned()
		.ok_or(tried)
}

fn missing(tried: &[PathBuf]) -> CliError {
	let list = tried
		.iter()
		.map(|path| path.display().to_string())
		.collect::<Vec<_>>();
	let shown = if list.len() > 4 {
		format!("{} and {} more", list[..4].join(", "), list.len() - 4)
	} else {
		list.join(", ")
	};
	let mut error = CliError::new(
		"engine.missing",
		format!("remix-engine was not found (looked in {shown})"),
	)
	.arg("tried", shown);
	error.detail = None;
	error
}

impl Engine {
	/// Finds the engine and checks it with `--version`.
	pub fn connect(ctx: &Ctx) -> Result<Engine, CliError> {
		let root = locate(&ctx.exe).map_err(|tried| missing(&tried))?;
		let mut engine = Engine {
			root,
			version: String::new(),
			commit: None,
		};
		let output = engine
			.command(&ctx.work, &[OsString::from("--version")], false)
			.output()
			.map_err(|error| {
				CliError::new(
					"engine.failed",
					format!("python3 could not be run: {error}"),
				)
			})?;
		let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
		let mut words = text.split_whitespace();
		if !output.status.success() || words.next() != Some("remix-engine") {
			return Err(CliError::new(
				"engine.protocol",
				format!(
					"{} did not answer --version as remix-engine",
					engine.root.display()
				),
			)
			.arg(
				"detail",
				format!(
					"{} did not answer --version as remix-engine.",
					engine.root.display()
				),
			)
			.detail(String::from_utf8_lossy(&output.stderr).trim().to_string()));
		}
		engine.version = words.next().unwrap_or("").to_string();
		engine.commit = words
			.next()
			.map(|word| word.trim_matches(|c| c == '(' || c == ')').to_string());
		Ok(engine)
	}

	/// The interpreter command: the controlled environment, then the global flags, then `args`.
	/// With `globals` the work folder and memory cap are passed (every command but the handshake).
	pub fn command(&self, work: &Path, args: &[OsString], globals: bool) -> Command {
		let mut command = Command::new(ARGV[0]);
		command.args(&ARGV[1..]);
		if globals {
			command.arg("--work").arg(work);
			command
				.arg("--memory-max")
				.arg(MEMORY_CAP_BYTES.to_string());
		}
		command.args(args);
		command
			.env("PYTHONPATH", &self.root)
			.env("PYTHONNOUSERSITE", "1")
			.env("PYTHONDONTWRITEBYTECODE", "1")
			.env("PYTHONUTF8", "1")
			.env_remove("PYTHONHOME")
			.env_remove("PYTHONSTARTUP")
			.stdin(Stdio::null());
		command
	}

	/// Runs a command that prints one JSON document and returns it.
	pub fn run_json(&self, ctx: &Ctx, name: &str, args: &[OsString]) -> Result<Value, CliError> {
		let output = self.run(ctx, name, args)?;
		serde_json::from_slice(&output.stdout).map_err(|error| {
			CliError::new(
				"engine.protocol",
				format!("remix-engine {name} did not print JSON: {error}"),
			)
			.arg("detail", format!("remix-engine {name} did not print JSON."))
		})
	}

	/// Runs a command and returns its output when it succeeds.
	pub fn run(&self, ctx: &Ctx, name: &str, args: &[OsString]) -> Result<Output, CliError> {
		let output = self
			.command(&ctx.work, args, true)
			.output()
			.map_err(|error| {
				CliError::new(
					"engine.failed",
					format!("python3 could not be run: {error}"),
				)
			})?;
		if output.status.success() {
			return Ok(output);
		}
		Err(failure(name, &output))
	}
}

/// The error for an engine command that exited non-zero: its own code when the catalogue knows
/// it (the engine ends its message with `[code]`), else `engine.failed`.
fn failure(name: &str, output: &Output) -> CliError {
	let stderr = String::from_utf8_lossy(&output.stderr).to_string();
	let first = stderr
		.lines()
		.find(|line| !line.trim().is_empty())
		.unwrap_or("")
		.trim()
		.to_string();
	if let Some(open) = first.rfind(" [")
		&& first.ends_with(']')
	{
		let code = &first[open + 2..first.len() - 1];
		if catalogue::lookup(code).is_some() {
			let message = first[..open].to_string();
			let message = message
				.strip_prefix(&format!("remix-engine {name}: "))
				.unwrap_or(&message)
				.to_string();
			let mut error = CliError::new(code, message);
			let rest: Vec<&str> = stderr.lines().skip(1).collect();
			if !rest.is_empty() {
				error.detail = Some(rest.join("\n"));
			}
			return error;
		}
	}
	let status = output
		.status
		.code()
		.map(|code| format!("exit code {code}"))
		.unwrap_or_else(|| "a signal".to_string());
	CliError::new(
		"engine.failed",
		format!("remix-engine {name} stopped with {status}"),
	)
	.arg(
		"detail",
		format!("remix-engine {name} stopped with {status}."),
	)
	.detail(stderr.trim().to_string())
}

/// How a memory cap can be applied to the engine on this host.
pub fn cap_method() -> &'static str {
	let attempt = Command::new("systemd-run")
		.args([
			"--user",
			"--scope",
			"--quiet",
			"-p",
			"MemoryMax=3G",
			"--",
			"true",
		])
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.spawn();
	if let Ok(mut child) = attempt {
		let start = Instant::now();
		loop {
			match child.try_wait() {
				Ok(Some(status)) if status.success() => return "systemd-run",
				Ok(Some(_)) | Err(_) => break,
				Ok(None) if start.elapsed() > Duration::from_secs(5) => {
					let _ = child.kill();
					let _ = child.wait();
					break;
				}
				Ok(None) => std::thread::sleep(Duration::from_millis(20)),
			}
		}
	}
	let prlimit = Command::new("prlimit")
		.arg("--version")
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.status();
	if prlimit.is_ok_and(|status| status.success()) {
		"prlimit"
	} else {
		"none"
	}
}

/// A line from a running engine's standard output or standard error.
#[derive(Debug)]
pub enum Line {
	/// A line of standard output.
	Out(String),
	/// A line of standard error.
	Err(String),
}

/// An engine child whose output arrives line by line on a channel. The child leads its own
/// process group, so the group can be ended as a whole.
#[derive(Debug)]
pub struct Streaming {
	/// The child.
	pub child: Child,
	/// Its output, as it is written.
	pub lines: Receiver<Line>,
}

fn pump<R: std::io::Read + Send + 'static>(
	reader: R,
	sender: Sender<Line>,
	wrap: fn(String) -> Line,
) {
	std::thread::spawn(move || {
		let mut reader = BufReader::new(reader);
		let mut bytes = Vec::new();
		loop {
			bytes.clear();
			match reader.read_until(b'\n', &mut bytes) {
				Ok(0) | Err(_) => break,
				Ok(_) => {
					let text = String::from_utf8_lossy(&bytes);
					let line = text.trim_end_matches(['\n', '\r']).to_string();
					if sender.send(wrap(line)).is_err() {
						break;
					}
				}
			}
		}
	});
}

impl Engine {
	/// Starts an engine command and returns its output as it is written. `cap` is the memory
	/// allowance in bytes: always passed as `--memory-max`, and enforced by a
	/// `systemd-run --user --scope` in front of the engine when `scope` is true (RMX-77).
	pub fn spawn_streaming(
		&self,
		ctx: &Ctx,
		args: &[OsString],
		cap: u64,
		scope: bool,
	) -> Result<Streaming, CliError> {
		let mut command = if scope {
			let mut command = Command::new("systemd-run");
			command
				.args(["--user", "--scope", "--quiet", "-p"])
				.arg(format!("MemoryMax={cap}"))
				.arg("--")
				.args(ARGV);
			command
		} else {
			let mut command = Command::new(ARGV[0]);
			command.args(&ARGV[1..]);
			command
		};
		command
			.arg("--work")
			.arg(&ctx.work)
			.arg("--memory-max")
			.arg(cap.to_string())
			.args(args)
			.env("PYTHONPATH", &self.root)
			.env("PYTHONNOUSERSITE", "1")
			.env("PYTHONDONTWRITEBYTECODE", "1")
			.env("PYTHONUTF8", "1")
			.env_remove("PYTHONHOME")
			.env_remove("PYTHONSTARTUP")
			.stdin(Stdio::null())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped())
			.process_group(0);
		let mut child = command.spawn().map_err(|error| {
			CliError::new(
				"engine.failed",
				format!("the engine could not be started: {error}"),
			)
			.arg("detail", "The engine could not be started.")
			.detail(error.to_string())
		})?;
		let (sender, lines) = std::sync::mpsc::channel();
		if let Some(stdout) = child.stdout.take() {
			pump(stdout, sender.clone(), Line::Out);
		}
		if let Some(stderr) = child.stderr.take() {
			pump(stderr, sender, Line::Err);
		}
		Ok(Streaming { child, lines })
	}
}

/// A bundled engine file whose bytes do not match the `.sha256` file beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleMismatch {
	/// The zipapp that was checked.
	pub file: PathBuf,
	/// The hash its `.sha256` file names.
	pub expected: String,
	/// The hash of the file as found.
	pub found: String,
}

/// Checks a zipapp engine against the `<name>.sha256` file beside it (the layout a bundle ships). Returns `None` when `root` is
/// not a file, has no readable `.sha256` beside it (a development checkout or a hand-placed engine), or the hashes agree.
pub fn check_bundle(root: &Path) -> Option<BundleMismatch> {
	use sha2::{Digest, Sha256};
	if !root.is_file() {
		return None;
	}
	let mut sidecar = root.as_os_str().to_os_string();
	sidecar.push(".sha256");
	let text = std::fs::read_to_string(PathBuf::from(sidecar)).ok()?;
	let expected = text.split_whitespace().next()?.to_ascii_lowercase();
	let found = match std::fs::read(root) {
		Ok(bytes) => hex::encode(Sha256::digest(bytes)),
		Err(error) => format!("unreadable: {error}"),
	};
	(found != expected).then(|| BundleMismatch {
		file: root.to_path_buf(),
		expected,
		found,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_root_is_a_folder_with_the_package_or_a_pyz() {
		let dir = tempfile::tempdir().unwrap();
		assert!(!valid_root(dir.path()));
		std::fs::create_dir(dir.path().join("remix_engine")).unwrap();
		assert!(valid_root(dir.path()));
		let pyz = dir.path().join("e.pyz");
		std::fs::write(&pyz, "x").unwrap();
		assert!(valid_root(&pyz));
		let other = dir.path().join("e.zip");
		std::fs::write(&other, "x").unwrap();
		assert!(!valid_root(&other));
	}

	#[test]
	fn the_engine_s_own_code_is_kept_when_the_catalogue_knows_it() {
		use std::os::unix::process::ExitStatusExt;
		let output = Output {
			status: std::process::ExitStatus::from_raw(1 << 8),
			stdout: Vec::new(),
			stderr: b"remix-engine explain: guard failed [guard.mismatch]\n  i386/txtsetup.sif\n"
				.to_vec(),
		};
		let error = failure("explain", &output);
		assert_eq!(error.code, "guard.mismatch");
		assert_eq!(error.message, "guard failed");
		assert!(error.detail.unwrap().contains("txtsetup"));
		let unknown = Output {
			status: std::process::ExitStatus::from_raw(1 << 8),
			stdout: Vec::new(),
			stderr: b"boom [no.such.code]\n".to_vec(),
		};
		assert_eq!(failure("lock", &unknown).code, "engine.failed");
	}

	#[test]
	fn a_bundled_engine_is_checked_against_its_sha256_file() {
		use sha2::{Digest, Sha256};
		let dir = tempfile::tempdir().unwrap();
		let pyz = dir.path().join("remix-engine.pyz");
		std::fs::write(&pyz, "engine bytes").unwrap();
		assert_eq!(check_bundle(&pyz), None, "no sidecar, nothing to check");
		assert_eq!(check_bundle(dir.path()), None, "a folder is not a bundle");
		let good = hex::encode(Sha256::digest(b"engine bytes"));
		std::fs::write(
			dir.path().join("remix-engine.pyz.sha256"),
			format!("{good}  remix-engine.pyz\n"),
		)
		.unwrap();
		assert_eq!(check_bundle(&pyz), None);
		std::fs::write(&pyz, "changed").unwrap();
		let mismatch = check_bundle(&pyz).unwrap();
		assert_eq!(mismatch.file, pyz);
		assert_eq!(mismatch.expected, good);
		assert_ne!(mismatch.found, good);
	}
}
