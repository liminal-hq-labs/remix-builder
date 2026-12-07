// What the host says about a process, behind one small interface so identity checks can be tested with a fake.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Reading is all [`VmHost`] does, except [`VmHost::signal`] and [`VmHost::launch`], which the machine code calls only for a
//! process whose identity it has validated (or has just started). On Linux the identity is `/proc`: the start time in ticks,
//! the boot id and the command line. Elsewhere the host cannot say ([`VmHost::identifies`] is false), so the live child handle is
//! the only proof and a machine from an earlier run is `UNKNOWN` and never signalled (RMX-295's rule for an unreadable host).

use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::host::memory::Memory;
use crate::host::process::{ToolCall, ToolRunner, own_group};

/// A signal the machine code may send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
	/// Asks to stop.
	Term,
	/// Ends it.
	Kill,
}

impl Signal {
	/// The name the log and the tests use.
	pub fn name(self) -> &'static str {
		match self {
			Self::Term => "SIGTERM",
			Self::Kill => "SIGKILL",
		}
	}
}

/// A QEMU process this engine started.
pub trait QemuChild: Send {
	/// Its process id.
	fn pid(&self) -> u32;
	/// Its exit status when it has ended (negative: ended by that signal), else `None`.
	fn poll(&mut self) -> io::Result<Option<i32>>;
	/// Ends it (Windows has no other way, and it is the last resort elsewhere).
	fn kill(&mut self) -> io::Result<()>;
}

/// What the machine code asks of the host.
pub trait VmHost: Send + Sync {
	/// Whether this host can confirm a recorded process (start time, boot id and command line). False means the child handle is
	/// the only proof.
	fn identifies(&self) -> bool {
		true
	}
	/// The boot id of the host.
	fn boot_id(&self) -> io::Result<String>;
	/// The process's start time in clock ticks since boot, `Ok(None)` when no such process exists, an error when it cannot be read.
	fn start_ticks(&self, pid: u32) -> io::Result<Option<u64>>;
	/// The process's command line, `Ok(None)` when no such process exists.
	fn command_line(&self, pid: u32) -> io::Result<Option<Vec<String>>>;
	/// Signals a process. `NotFound` is a process that is already gone; `Unsupported` is a host with no such signal.
	fn signal(&self, pid: u32, signal: Signal) -> io::Result<()>;
	/// Starts a foreground child in a process group of its own, with its output kept in `stderr_path` and the memory cap lifted.
	fn launch(&self, argv: &[String], stderr_path: &Path) -> io::Result<Box<dyn QemuChild>>;
	/// The first line of `qemu -version`, or an empty string when it will not say.
	fn qemu_version(&self, binary: &Path) -> String;
	/// Whether the monitor at `socket` accepts a connection. The driver waits for this, not for the path to exist: on Windows a
	/// socket file may exist before it answers, and where it does not answer the file is no proof.
	fn monitor_ready(&self, socket: &Path) -> bool {
		super::monitor::connect(socket, Duration::from_millis(300)).is_ok()
	}
}

/// The start time field of `/proc/PID/stat`, counted from the last closing bracket since the name may hold spaces and brackets.
pub fn ticks_from_stat(stat: &str) -> Option<u64> {
	let after = stat.get(stat.rfind(')')? + 2..)?;
	after.split_whitespace().nth(19)?.parse().ok()
}

struct Spawned(std::process::Child);

impl QemuChild for Spawned {
	fn pid(&self) -> u32 {
		self.0.id()
	}

	fn poll(&mut self) -> io::Result<Option<i32>> {
		Ok(self.0.try_wait()?.map(|status| {
			#[cfg(unix)]
			{
				use std::os::unix::process::ExitStatusExt;
				status
					.code()
					.unwrap_or_else(|| -status.signal().unwrap_or(1))
			}
			#[cfg(not(unix))]
			{
				status.code().unwrap_or(-1)
			}
		}))
	}

	fn kill(&mut self) -> io::Result<()> {
		self.0.kill()
	}
}

/// The real host: `/proc` on Linux, the live child elsewhere.
pub struct SystemHost {
	memory: Arc<Memory>,
	runner: Arc<dyn ToolRunner>,
	env: Vec<(String, String)>,
}

impl SystemHost {
	/// A host that lifts `memory`'s cap around QEMU's spawn and asks `runner` for QEMU's version.
	pub fn new(memory: Arc<Memory>, runner: Arc<dyn ToolRunner>) -> Self {
		Self {
			memory,
			runner,
			env: Vec::new(),
		}
	}

	/// Adds a variable to the environment QEMU starts with (a test gives the fake QEMU its script this way).
	pub fn with_env(mut self, key: &str, value: &str) -> Self {
		self.env.push((key.to_string(), value.to_string()));
		self
	}
}

impl VmHost for SystemHost {
	fn identifies(&self) -> bool {
		cfg!(target_os = "linux")
	}

	fn boot_id(&self) -> io::Result<String> {
		if cfg!(target_os = "linux") {
			Ok(std::fs::read_to_string("/proc/sys/kernel/random/boot_id")?
				.trim()
				.to_string())
		} else {
			Err(io::ErrorKind::Unsupported.into())
		}
	}

	fn start_ticks(&self, pid: u32) -> io::Result<Option<u64>> {
		if !cfg!(target_os = "linux") {
			return Err(io::ErrorKind::Unsupported.into());
		}
		match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
			Ok(text) => ticks_from_stat(&text).map(Some).ok_or_else(|| {
				io::Error::new(io::ErrorKind::InvalidData, "an unreadable stat line")
			}),
			Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
			Err(error) => Err(error),
		}
	}

	fn command_line(&self, pid: u32) -> io::Result<Option<Vec<String>>> {
		if !cfg!(target_os = "linux") {
			return Err(io::ErrorKind::Unsupported.into());
		}
		match std::fs::read(format!("/proc/{pid}/cmdline")) {
			Ok(raw) => Ok(Some(
				raw.split(|byte| *byte == 0)
					.filter(|part| !part.is_empty())
					.map(|part| String::from_utf8_lossy(part).into_owned())
					.collect(),
			)),
			Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
			Err(error) => Err(error),
		}
	}

	fn signal(&self, pid: u32, signal: Signal) -> io::Result<()> {
		#[cfg(unix)]
		{
			let raw =
				i32::try_from(pid).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
			let number = match signal {
				Signal::Term => nix::sys::signal::Signal::SIGTERM,
				Signal::Kill => nix::sys::signal::Signal::SIGKILL,
			};
			nix::sys::signal::kill(nix::unistd::Pid::from_raw(raw), number).map_err(|errno| {
				if errno == nix::errno::Errno::ESRCH {
					io::Error::from(io::ErrorKind::NotFound)
				} else {
					io::Error::from(errno)
				}
			})
		}
		#[cfg(not(unix))]
		{
			let _ = (pid, signal);
			Err(io::ErrorKind::Unsupported.into())
		}
	}

	fn launch(&self, argv: &[String], stderr_path: &Path) -> io::Result<Box<dyn QemuChild>> {
		let sink = std::fs::File::create(stderr_path)?;
		let mut command = std::process::Command::new(&argv[0]);
		command
			.args(&argv[1..])
			.envs(self.env.iter().map(|(key, value)| (key, value)))
			.stdin(std::process::Stdio::null())
			.stdout(sink.try_clone()?)
			.stderr(sink);
		own_group(&mut command);
		let child = self.memory.with_lifted(|| command.spawn())?;
		Ok(Box::new(Spawned(child)))
	}

	fn qemu_version(&self, binary: &Path) -> String {
		let mut call = ToolCall::new(binary, ["-version"]);
		call.timeout = Some(Duration::from_secs(20));
		self.runner
			.run(&call)
			.ok()
			.and_then(|output| {
				output
					.stdout_text()
					.lines()
					.next()
					.map(|line| line.trim().to_string())
			})
			.unwrap_or_default()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_start_time_is_the_twentieth_field_after_the_name() {
		// The name holds a space and a bracket, so counting from the last closing bracket is the only safe way.
		let tail: Vec<String> = (3..=22).map(|n| n.to_string()).collect();
		let stat = format!("4000 (a b) c) S {}", tail.join(" "));
		assert_eq!(ticks_from_stat(&stat), Some(21));
		assert_eq!(ticks_from_stat("nonsense"), None);
	}

	#[cfg(target_os = "linux")]
	#[test]
	fn this_process_is_found_in_proc() {
		let host = SystemHost::new(
			Arc::new(Memory::new()),
			Arc::new(crate::host::process::SystemRunner::default()),
		);
		let pid = std::process::id();
		assert!(host.start_ticks(pid).unwrap().is_some());
		assert!(!host.boot_id().unwrap().is_empty());
		assert!(
			host.command_line(pid)
				.unwrap()
				.is_some_and(|line| !line.is_empty())
		);
		assert_eq!(host.start_ticks(u32::MAX - 1).unwrap(), None);
	}
}
