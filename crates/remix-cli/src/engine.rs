// Finding and running remix-engine: the one place the Rust side's end of the engine boundary lives.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The engine boundary (`docs/briefs/engine/INTERFACES.md` "Runs as" and "Finding it"; RMX-68).
//!
//! The engine is one of two kinds, and speaks the same contract either way. The Python engine runs as
//! `python3 -P -m remix_engine [--work W] [--memory-max B] COMMAND ...` with `PYTHONPATH` set to its
//! root (a folder holding `remix_engine/`, or a `.pyz` file) and a controlled environment. The
//! native engine is a file named `remix-engine` (`remix-engine.exe` on Windows) that runs directly,
//! with no interpreter and no `PYTHON*` variables. `$REMIX_ENGINE` names either, and when it is set
//! nothing else is tried. Unset, the Python candidates come first (`remix-engine.pyz` beside the
//! binary, under `../share/remix-builder/`, a checkout's `engine/src`) and then the native binary
//! beside `remix`; the order flips when the native engine becomes the default (WP-RMX-R8). Once per
//! process `--version` checks that what was found is `remix-engine`.

use std::ffi::OsString;
use std::io::{BufRead, BufReader};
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

/// The file name of the native engine on this host.
pub const NATIVE_NAME: &str = if cfg!(windows) {
	"remix-engine.exe"
} else {
	"remix-engine"
};

/// Which engine was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
	/// The Python engine: a `.pyz` or a folder holding `remix_engine/`, run by `python3`.
	Python,
	/// The native engine: a `remix-engine` binary, run directly.
	Native,
}

impl Kind {
	/// The word `remix doctor` uses for it.
	pub fn word(self) -> &'static str {
		match self {
			Kind::Python => "python",
			Kind::Native => "native",
		}
	}
}

/// An engine that was found and answered its handshake.
#[derive(Clone, Debug)]
pub struct Engine {
	/// A folder holding `remix_engine/`, or a `.pyz` file, or the native binary.
	pub root: PathBuf,
	/// The kind of engine `root` is.
	pub kind: Kind,
	/// The version `--version` named.
	pub version: String,
	/// The commit it named, when it did.
	pub commit: Option<String>,
}

/// What `path` is as an engine, or `None` when it is not one: a file called `remix-engine` or `remix-engine.exe` is the native
/// engine, any other `.pyz` file or a folder holding `remix_engine/` is the Python one.
pub fn kind_of(path: &Path) -> Option<Kind> {
	if path.is_file() {
		let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
		if name == "remix-engine" || name == "remix-engine.exe" {
			Some(Kind::Native)
		} else if path.extension().is_some_and(|ext| ext == "pyz") {
			Some(Kind::Python)
		} else {
			None
		}
	} else {
		path.join("remix_engine").is_dir().then_some(Kind::Python)
	}
}

fn valid_root(path: &Path) -> bool {
	kind_of(path).is_some()
}

/// Where the engine would be looked for, in order, from the binary at `exe`.
pub fn candidates(exe: &Path) -> Vec<PathBuf> {
	candidates_with(exe, std::env::var_os("REMIX_ENGINE"))
}

/// [`candidates`] with `$REMIX_ENGINE` given, so a test need not change the environment.
fn candidates_with(exe: &Path, named: Option<OsString>) -> Vec<PathBuf> {
	let mut found = Vec::new();
	if let Some(path) = named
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
	// Until the native engine is the default (WP-RMX-R8) it is the last resort.
	if let Some(dir) = exe.parent() {
		found.push(dir.join(NATIVE_NAME));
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
		let kind = kind_of(&root).unwrap_or(Kind::Python);
		let mut engine = Engine {
			root,
			kind,
			version: String::new(),
			commit: None,
		};
		let output = engine
			.command(&ctx.work, &[OsString::from("--version")], false)
			.output()
			.map_err(|error| {
				CliError::new(
					"engine.failed",
					format!("{} could not be run: {error}", engine.runner()),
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

	/// What runs the engine, for messages: `python3`, or the binary itself.
	pub fn runner(&self) -> String {
		match self.kind {
			Kind::Python => ARGV[0].to_string(),
			Kind::Native => self.root.display().to_string(),
		}
	}

	/// The words that start every engine run: `python3 -P -m remix_engine`, or the binary alone.
	pub fn argv(&self) -> Vec<String> {
		match self.kind {
			Kind::Python => ARGV.iter().map(|word| word.to_string()).collect(),
			Kind::Native => vec![self.root.display().to_string()],
		}
	}

	/// The environment an engine runs in: for Python the controlled `PYTHON*` variables, for a native engine none of them.
	fn set_environment(&self, command: &mut Command) {
		match self.kind {
			Kind::Python => {
				command
					.env("PYTHONPATH", &self.root)
					.env("PYTHONNOUSERSITE", "1")
					.env("PYTHONDONTWRITEBYTECODE", "1")
					.env("PYTHONUTF8", "1")
					.env_remove("PYTHONHOME")
					.env_remove("PYTHONSTARTUP");
			}
			Kind::Native => {
				for (name, _) in std::env::vars_os() {
					if name
						.to_string_lossy()
						.to_ascii_uppercase()
						.starts_with("PYTHON")
					{
						command.env_remove(name);
					}
				}
			}
		}
	}

	/// The engine command: the controlled environment, then the global flags, then `args`.
	/// With `globals` the work folder and memory cap are passed (every command but the handshake).
	pub fn command(&self, work: &Path, args: &[OsString], globals: bool) -> Command {
		let words = self.argv();
		let mut command = Command::new(&words[0]);
		command.args(&words[1..]);
		if globals {
			command.arg("--work").arg(work);
			command
				.arg("--memory-max")
				.arg(MEMORY_CAP_BYTES.to_string());
		}
		command.args(args);
		self.set_environment(&mut command);
		command.stdin(Stdio::null());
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
					format!("{} could not be run: {error}", self.runner()),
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
		let words = self.argv();
		let mut command = if scope {
			let mut command = Command::new("systemd-run");
			command
				.args(["--user", "--scope", "--quiet", "-p"])
				.arg(format!("MemoryMax={cap}"))
				.arg("--")
				.args(&words);
			command
		} else {
			let mut command = Command::new(&words[0]);
			command.args(&words[1..]);
			command
		};
		command
			.arg("--work")
			.arg(&ctx.work)
			.arg("--memory-max")
			.arg(cap.to_string())
			.args(args)
			.stdin(Stdio::null())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped());
		self.set_environment(&mut command);
		crate::sys::own_group(&mut command);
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

	/// A folder shaped like an install: `bin/remix` and whichever engines are asked for beside it.
	fn install(pyz: bool, native: bool) -> (tempfile::TempDir, PathBuf) {
		let dir = tempfile::tempdir().unwrap();
		let bin = remix_model::safe::resolve(dir.path()).join("bin");
		std::fs::create_dir_all(&bin).unwrap();
		let exe = bin.join("remix");
		std::fs::write(&exe, "").unwrap();
		if pyz {
			std::fs::write(bin.join("remix-engine.pyz"), "x").unwrap();
		}
		if native {
			std::fs::write(bin.join(NATIVE_NAME), "x").unwrap();
		}
		(dir, exe)
	}

	fn found(exe: &Path, named: Option<&str>) -> Option<PathBuf> {
		candidates_with(exe, named.map(OsString::from))
			.into_iter()
			.find(|path| valid_root(path))
	}

	#[test]
	fn a_file_named_remix_engine_is_the_native_engine_and_a_pyz_or_folder_is_python() {
		let (dir, exe) = install(true, true);
		let bin = exe.parent().unwrap();
		assert_eq!(kind_of(&bin.join(NATIVE_NAME)), Some(Kind::Native));
		assert_eq!(kind_of(&bin.join("remix-engine.pyz")), Some(Kind::Python));
		assert_eq!(kind_of(&bin.join("remix")), None);
		assert_eq!(kind_of(&dir.path().join("missing")), None);
		std::fs::create_dir_all(dir.path().join("src/remix_engine")).unwrap();
		assert_eq!(kind_of(&dir.path().join("src")), Some(Kind::Python));
	}

	#[test]
	fn remix_engine_names_one_engine_of_either_kind_and_nothing_else_is_tried() {
		let (_dir, exe) = install(true, true);
		let native = exe.parent().unwrap().join(NATIVE_NAME);
		assert_eq!(
			candidates_with(&exe, Some(native.clone().into())),
			std::slice::from_ref(&native)
		);
		assert_eq!(found(&exe, native.to_str()), Some(native));
		let pyz = exe.parent().unwrap().join("remix-engine.pyz");
		assert_eq!(found(&exe, pyz.to_str()), Some(pyz));
		// A name that is no engine finds nothing, though engines sit beside the binary.
		assert_eq!(found(&exe, Some("/no/such/engine")), None);
		let other = exe.parent().unwrap().join("remix");
		assert_eq!(found(&exe, other.to_str()), None);
		// An empty variable is no variable.
		assert!(found(&exe, Some("")).is_some());
	}

	#[test]
	fn unset_the_python_engines_come_first_and_the_native_one_beside_remix_is_the_last_resort() {
		let (_dir, exe) = install(true, true);
		let bin = exe.parent().unwrap();
		let list = candidates_with(&exe, None);
		assert_eq!(list[0], bin.join("remix-engine.pyz"));
		assert_eq!(list.last().unwrap(), &bin.join(NATIVE_NAME));
		let engine_src = list.iter().position(|path| path.ends_with("engine/src"));
		assert!(engine_src.unwrap() < list.len() - 1);
		assert_eq!(found(&exe, None), Some(bin.join("remix-engine.pyz")));
		let (_dir, exe) = install(false, true);
		assert_eq!(
			found(&exe, None),
			Some(exe.parent().unwrap().join(NATIVE_NAME))
		);
		let (_dir, exe) = install(false, false);
		assert_eq!(found(&exe, None), None);
	}

	#[test]
	fn a_native_engine_runs_directly_with_no_python_variables() {
		let command = |kind, root: &str| {
			let engine = Engine {
				root: PathBuf::from(root),
				kind,
				version: String::new(),
				commit: None,
			};
			let command = engine.command(Path::new("/w"), &[OsString::from("doctor")], true);
			let words: Vec<String> = std::iter::once(command.get_program())
				.chain(command.get_args())
				.map(|word| word.to_string_lossy().into_owned())
				.collect();
			let set: Vec<String> = command
				.get_envs()
				.filter(|(_, value)| value.is_some())
				.map(|(name, _)| name.to_string_lossy().into_owned())
				.collect();
			(engine.argv(), words, set)
		};
		let (argv, words, set) = command(Kind::Native, "/opt/remix-engine");
		assert_eq!(argv, ["/opt/remix-engine"]);
		assert_eq!(words[0], "/opt/remix-engine");
		assert_eq!(&words[1..3], ["--work", "/w"]);
		assert_eq!(words.last().unwrap(), "doctor");
		assert!(set.is_empty(), "{set:?}");
		let (argv, words, set) = command(Kind::Python, "/opt/remix-engine.pyz");
		assert_eq!(argv, ["python3", "-P", "-m", "remix_engine"]);
		assert_eq!(&words[..4], ["python3", "-P", "-m", "remix_engine"]);
		assert!(set.contains(&"PYTHONPATH".to_string()));
	}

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

	#[cfg(unix)]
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
