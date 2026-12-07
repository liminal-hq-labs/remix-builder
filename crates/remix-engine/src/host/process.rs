// Spawning the external tools: a captured or null standard input, a process group of their own, and a runner a test can fake.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `ToolRunner` is the one way the engine runs a tool, so a test injects a fake that answers without one installed.

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use super::memory::Memory;

/// What a tool reads on standard input.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Stdin {
	/// Nothing: the null device.
	#[default]
	Null,
	/// These bytes, then end of file.
	Bytes(Vec<u8>),
}

/// One run of one tool.
#[derive(Debug, Clone)]
pub struct ToolCall {
	/// The file to run.
	pub program: PathBuf,
	/// Its arguments.
	pub args: Vec<OsString>,
	/// Its standard input.
	pub stdin: Stdin,
	/// Variables added to the environment.
	pub env: Vec<(String, String)>,
	/// Its working folder.
	pub cwd: Option<PathBuf>,
	/// Whether it leads a process group of its own (`process_group(0)` on Unix, `CREATE_NEW_PROCESS_GROUP` on Windows), so a cancel can end the tree.
	pub own_group: bool,
	/// Whether it starts without the memory cap (QEMU).
	pub lift_memory: bool,
	/// How long it may run before it is ended.
	pub timeout: Option<Duration>,
}

impl ToolCall {
	/// A call with no input, no extra environment, no group and no timeout.
	pub fn new(
		program: impl Into<PathBuf>,
		args: impl IntoIterator<Item = impl Into<OsString>>,
	) -> Self {
		Self {
			program: program.into(),
			args: args.into_iter().map(Into::into).collect(),
			stdin: Stdin::Null,
			env: Vec::new(),
			cwd: None,
			own_group: false,
			lift_memory: false,
			timeout: None,
		}
	}
}

/// What a tool wrote and how it ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolOutput {
	/// The exit code, or `None` when a signal ended it.
	pub code: Option<i32>,
	/// Standard output.
	pub stdout: Vec<u8>,
	/// Standard error.
	pub stderr: Vec<u8>,
}

impl ToolOutput {
	/// Standard output as text, with bad bytes replaced.
	pub fn stdout_text(&self) -> String {
		String::from_utf8_lossy(&self.stdout).into_owned()
	}

	/// Standard error as text, with bad bytes replaced.
	pub fn stderr_text(&self) -> String {
		String::from_utf8_lossy(&self.stderr).into_owned()
	}
}

/// Runs tools. The real one is [`SystemRunner`].
pub trait ToolRunner: Send + Sync {
	/// Runs the tool to its end and returns what it wrote. A tool that cannot start, or outlives its timeout, is an error.
	fn run(&self, call: &ToolCall) -> io::Result<ToolOutput>;
}

/// Runs real processes.
#[derive(Debug, Default, Clone)]
pub struct SystemRunner {
	memory: Option<Arc<Memory>>,
}

impl SystemRunner {
	/// A runner that starts a call with `lift_memory` outside the cap held by `memory`.
	pub fn new(memory: Arc<Memory>) -> Self {
		Self {
			memory: Some(memory),
		}
	}

	fn command(call: &ToolCall) -> Command {
		let mut command = Command::new(&call.program);
		command
			.args(&call.args)
			.envs(call.env.iter().map(|(key, value)| (key, value)));
		if let Some(cwd) = &call.cwd {
			command.current_dir(cwd);
		}
		command.stdin(if call.stdin == Stdin::Null {
			Stdio::null()
		} else {
			Stdio::piped()
		});
		command.stdout(Stdio::piped()).stderr(Stdio::piped());
		if call.own_group {
			own_group(&mut command);
		}
		command
	}
}

/// Gives the command a process group of its own.
pub fn own_group(command: &mut Command) {
	#[cfg(unix)]
	{
		use std::os::unix::process::CommandExt;
		command.process_group(0);
	}
	#[cfg(windows)]
	{
		use std::os::windows::process::CommandExt;
		// CREATE_NEW_PROCESS_GROUP
		command.creation_flags(0x0000_0200);
	}
	#[cfg(not(any(unix, windows)))]
	let _ = command;
}

/// Ends a child and, when it leads a group, the group.
pub fn kill(child: &mut Child, own_group: bool) {
	#[cfg(unix)]
	if own_group && let Ok(pid) = i32::try_from(child.id()) {
		let _ = nix::sys::signal::killpg(
			nix::unistd::Pid::from_raw(pid),
			nix::sys::signal::Signal::SIGKILL,
		);
	}
	#[cfg(not(unix))]
	let _ = own_group;
	let _ = child.kill();
}

fn drain(mut source: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
	thread::spawn(move || {
		let mut bytes = Vec::new();
		let _ = source.read_to_end(&mut bytes);
		bytes
	})
}

impl ToolRunner for SystemRunner {
	fn run(&self, call: &ToolCall) -> io::Result<ToolOutput> {
		let mut command = Self::command(call);
		let mut child = match (&self.memory, call.lift_memory) {
			(Some(memory), true) => memory.with_lifted(|| command.spawn()),
			_ => command.spawn(),
		}?;
		if let (Stdin::Bytes(bytes), Some(mut stdin)) = (&call.stdin, child.stdin.take()) {
			let bytes = bytes.clone();
			// A tool that stops reading closes the pipe; that is its business, not an error here.
			thread::spawn(move || {
				let _ = stdin.write_all(&bytes);
			});
		}
		let stdout = child.stdout.take().map(drain);
		let stderr = child.stderr.take().map(drain);
		let started = Instant::now();
		let status = loop {
			if let Some(status) = child.try_wait()? {
				break status;
			}
			if call.timeout.is_some_and(|limit| started.elapsed() >= limit) {
				kill(&mut child, call.own_group);
				let _ = child.wait();
				return Err(io::Error::new(
					io::ErrorKind::TimedOut,
					format!("{} ran past its time limit", call.program.display()),
				));
			}
			thread::sleep(Duration::from_millis(5));
		};
		let join = |handle: Option<thread::JoinHandle<Vec<u8>>>| {
			handle
				.and_then(|handle| handle.join().ok())
				.unwrap_or_default()
		};
		Ok(ToolOutput {
			code: status.code(),
			stdout: join(stdout),
			stderr: join(stderr),
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A program that exists on every host the tests run on: the test binary itself, asked for its `--help`.
	fn test_binary() -> PathBuf {
		std::env::current_exe().unwrap()
	}

	#[test]
	fn the_runner_captures_output_and_the_exit_code() {
		let mut call = ToolCall::new(test_binary(), ["--list"]);
		call.own_group = true;
		let output = SystemRunner::default().run(&call).unwrap();
		assert_eq!(output.code, Some(0));
		assert!(
			output.stdout_text().contains(": test"),
			"{}",
			output.stdout_text()
		);
	}

	#[test]
	fn a_program_that_is_not_there_is_an_error() {
		let call = ToolCall::new("/no/such/tool/anywhere", ["-x"]);
		assert!(SystemRunner::default().run(&call).is_err());
	}

	#[test]
	fn a_tool_past_its_timeout_is_ended() {
		// Reads the standard input it is given until it ends, and nobody ends it.
		let mut call = ToolCall::new(
			test_binary(),
			[
				"--exact",
				"host::process::tests::sleeps_for_the_timeout_test",
				"--ignored",
				"--nocapture",
			],
		);
		call.timeout = Some(Duration::from_millis(300));
		call.own_group = true;
		let error = SystemRunner::default().run(&call).unwrap_err();
		assert_eq!(error.kind(), io::ErrorKind::TimedOut);
	}

	#[test]
	#[ignore = "run only as a child of a_tool_past_its_timeout_is_ended"]
	fn sleeps_for_the_timeout_test() {
		thread::sleep(Duration::from_secs(30));
	}

	struct Fake;

	impl ToolRunner for Fake {
		fn run(&self, call: &ToolCall) -> io::Result<ToolOutput> {
			Ok(ToolOutput {
				code: Some(0),
				stdout: format!("{}", call.program.display()).into_bytes(),
				stderr: Vec::new(),
			})
		}
	}

	#[test]
	fn a_fake_runner_stands_in_for_a_tool() {
		let runner: &dyn ToolRunner = &Fake;
		assert_eq!(
			runner
				.run(&ToolCall::new("xorriso", ["-version"]))
				.unwrap()
				.stdout_text(),
			"xorriso"
		);
	}
}
