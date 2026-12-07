// An exclusive lock on a shared path (a disk, a cache folder), held by an open file so it ends with the process.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `PathLock`: `flock` on Unix and `LockFileEx` on Windows through `File::try_lock`. The holder's
//! pid, start and purpose are written so a refusal can say who has it: into the lock file on Unix,
//! and into a `.json` file beside it on Windows, where a locked file cannot be read by another process.

use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

use crate::core::canonical;
use crate::core::errors::EngineError;
use crate::core::log::{Clock, SystemClock, local_datetime};

/// What the engine can ask of the host's process table, behind a trait so a test fakes it.
pub trait ProcTable: Send + Sync {
	/// When the process started, as seconds since the epoch, or `None` when the host does not say.
	fn started_at(&self, pid: u32) -> Option<f64>;
	/// Whether a process with this id exists and can be signalled.
	fn is_alive(&self, pid: u32) -> bool;
}

/// The real process table: `/proc` on Linux for the start time, and a signal-0 check (`tasklist` on Windows) for liveness.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemProcs;

impl ProcTable for SystemProcs {
	fn started_at(&self, pid: u32) -> Option<f64> {
		#[cfg(target_os = "linux")]
		{
			let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
			let boot = std::fs::read_to_string("/proc/stat").ok()?;
			let boot_time: f64 = boot
				.lines()
				.find_map(|line| line.strip_prefix("btime "))?
				.trim()
				.parse()
				.ok()?;
			started_from_stat(&stat, boot_time)
		}
		#[cfg(not(target_os = "linux"))]
		{
			let _ = pid;
			None
		}
	}

	fn is_alive(&self, pid: u32) -> bool {
		#[cfg(unix)]
		{
			i32::try_from(pid).is_ok_and(|raw| {
				nix::sys::signal::kill(nix::unistd::Pid::from_raw(raw), None).is_ok()
			})
		}
		#[cfg(windows)]
		{
			std::process::Command::new("tasklist")
				.args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
				.stdin(std::process::Stdio::null())
				.output()
				.is_ok_and(|output| {
					String::from_utf8_lossy(&output.stdout).contains(&format!("\"{pid}\""))
				})
		}
	}
}

/// The start of a process from the text of `/proc/PID/stat` and the boot time. The name field may hold spaces and
/// brackets, so the fields are counted from the last closing bracket; `starttime` is the 20th after it, in clock ticks
/// (always 100 a second in the user-space interface).
pub fn started_from_stat(stat: &str, boot_time: f64) -> Option<f64> {
	let after = &stat[stat.rfind(')')? + 2..];
	let ticks: f64 = after.split_whitespace().nth(19)?.parse().ok()?;
	Some(boot_time + ticks / 100.0)
}

/// Who holds a lock, as it was written.
#[derive(Debug, Clone, PartialEq)]
pub struct Holder {
	/// The holder's process id.
	pub pid: Option<u64>,
	/// When it started, in seconds since the epoch.
	pub started_at: Option<f64>,
	/// What it is doing.
	pub purpose: Option<String>,
}

/// An exclusive lock on `path`: `PathLock::new(path, "what it protects").acquire()?` and keep the guard.
pub struct PathLock {
	path: PathBuf,
	purpose: String,
	procs: Arc<dyn ProcTable>,
	clock: Arc<dyn Clock>,
}

/// The lock while it is held. Dropping it closes the file, which drops the lock; the lock file stays on disk.
#[derive(Debug)]
pub struct LockGuard {
	_file: File,
}

impl PathLock {
	/// A lock on `path` for `purpose`.
	pub fn new(path: impl Into<PathBuf>, purpose: impl Into<String>) -> Self {
		Self {
			path: path.into(),
			purpose: purpose.into(),
			procs: Arc::new(SystemProcs),
			clock: Arc::new(SystemClock),
		}
	}

	/// Uses another process table (a test's).
	pub fn with_procs(mut self, procs: Arc<dyn ProcTable>) -> Self {
		self.procs = procs;
		self
	}

	/// Uses another clock (a test's).
	pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
		self.clock = clock;
		self
	}

	/// The file the holder is written to.
	fn holder_path(&self) -> PathBuf {
		if cfg!(windows) {
			let mut name = self.path.clone().into_os_string();
			name.push(".json");
			PathBuf::from(name)
		} else {
			self.path.clone()
		}
	}

	/// Who holds the lock, as far as its file says.
	pub fn holder(&self) -> Option<Holder> {
		let text = std::fs::read_to_string(self.holder_path()).ok()?;
		let value: Value = serde_json::from_str(&text).ok()?;
		Some(Holder {
			pid: value.get("pid").and_then(Value::as_u64),
			started_at: value.get("started_at").and_then(Value::as_f64),
			purpose: value
				.get("purpose")
				.and_then(Value::as_str)
				.map(str::to_string),
		})
	}

	fn busy(&self) -> EngineError {
		let who = match self.holder() {
			Some(Holder {
				pid: Some(pid),
				started_at,
				purpose,
			}) => {
				let started = match started_at.filter(|at| *at != 0.0) {
					Some(at) => local_datetime(self.clock.as_ref(), at as i64),
					None => "at an unknown time".to_string(),
				};
				format!(
					"pid {pid}, started {started}, for {}",
					purpose.as_deref().unwrap_or("something")
				)
			}
			_ => "another process".to_string(),
		};
		EngineError::new(
			"build.locked",
			format!("{} is in use by {who}", self.path.display()),
		)
	}

	/// Takes the lock or says who has it (`build.locked`).
	pub fn acquire(&self) -> Result<LockGuard, EngineError> {
		let fail = |error: std::io::Error| {
			EngineError::new(
				"folder.unsafe",
				format!("cannot take the lock {}: {error}", self.path.display()),
			)
		};
		if let Some(parent) = self.path.parent() {
			std::fs::create_dir_all(parent).map_err(fail)?;
		}
		let mut file = OpenOptions::new()
			.read(true)
			.append(true)
			.create(true)
			.open(&self.path)
			.map_err(fail)?;
		match file.try_lock() {
			Ok(()) => {}
			Err(std::fs::TryLockError::WouldBlock) => return Err(self.busy()),
			Err(std::fs::TryLockError::Error(error)) => return Err(fail(error)),
		}
		let pid = std::process::id();
		let started_at = self
			.procs
			.started_at(pid)
			.unwrap_or_else(|| self.clock.now());
		let mut purpose = String::new();
		canonical::write_string(&mut purpose, &self.purpose, true);
		let text = format!(
			"{{\"pid\": {pid}, \"started_at\": {}, \"purpose\": {purpose}}}",
			canonical::python_float(started_at)
		);
		if cfg!(windows) {
			std::fs::write(self.holder_path(), text).map_err(fail)?;
		} else {
			file.set_len(0).map_err(fail)?;
			file.write_all(text.as_bytes()).map_err(fail)?;
			file.flush().map_err(fail)?;
		}
		Ok(LockGuard { _file: file })
	}

	/// The lock's path.
	pub fn path(&self) -> &Path {
		&self.path
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	struct FakeProcs;

	impl ProcTable for FakeProcs {
		fn started_at(&self, _: u32) -> Option<f64> {
			Some(1_700_000_000.0)
		}
		fn is_alive(&self, _: u32) -> bool {
			true
		}
	}

	struct Utc;

	impl Clock for Utc {
		fn now(&self) -> f64 {
			1_700_000_000.0
		}
		fn monotonic(&self) -> f64 {
			0.0
		}
		fn sleep(&self, _: f64) {}
		fn local_offset(&self, _: i64) -> i64 {
			0
		}
	}

	fn lock(path: &Path, purpose: &str) -> PathLock {
		PathLock::new(path, purpose)
			.with_procs(Arc::new(FakeProcs))
			.with_clock(Arc::new(Utc))
	}

	#[test]
	fn a_second_holder_is_refused_with_who_has_it() {
		let folder = tempfile::tempdir().unwrap();
		let path = folder.path().join("locks/build.lock");
		let held = lock(&path, "remix build demo").acquire().unwrap();
		let refused = lock(&path, "remix build other").acquire().unwrap_err();
		assert_eq!(refused.code, "build.locked");
		assert!(
			refused.message.contains("build.lock"),
			"{}",
			refused.message
		);
		assert!(
			refused
				.message
				.contains(&format!("pid {}", std::process::id())),
			"{}",
			refused.message
		);
		assert!(
			refused.message.contains("started 2023-11-14 22:13:20"),
			"{}",
			refused.message
		);
		assert!(
			refused.message.contains("for remix build demo"),
			"{}",
			refused.message
		);
		drop(held);
		// Released, so free again.
		lock(&path, "remix build other").acquire().unwrap();
	}

	#[test]
	fn two_locks_on_different_paths_do_not_collide() {
		let folder = tempfile::tempdir().unwrap();
		let _a = lock(&folder.path().join("a.lock"), "a").acquire().unwrap();
		let _b = lock(&folder.path().join("b.lock"), "b").acquire().unwrap();
	}

	#[test]
	fn the_holder_is_written_as_python_wrote_it() {
		let folder = tempfile::tempdir().unwrap();
		let path = folder.path().join("a.lock");
		let _held = lock(&path, "é").acquire().unwrap();
		let holder = lock(&path, "x").holder().unwrap();
		assert_eq!(
			holder,
			Holder {
				pid: Some(u64::from(std::process::id())),
				started_at: Some(1_700_000_000.0),
				purpose: Some("é".into())
			}
		);
		let written = std::fs::read_to_string(if cfg!(windows) {
			folder.path().join("a.lock.json")
		} else {
			path
		})
		.unwrap();
		assert_eq!(
			written,
			format!(
				"{{\"pid\": {}, \"started_at\": 1700000000.0, \"purpose\": \"\\u00e9\"}}",
				std::process::id()
			)
		);
	}

	#[test]
	fn a_lock_with_no_readable_holder_says_another_process() {
		let folder = tempfile::tempdir().unwrap();
		let path = folder.path().join("a.lock");
		let _held = lock(&path, "x").acquire().unwrap();
		std::fs::write(
			if cfg!(windows) {
				folder.path().join("a.lock.json")
			} else {
				path.clone()
			},
			"garbage",
		)
		.unwrap();
		let refused = lock(&path, "y").acquire().unwrap_err();
		assert!(
			refused.message.ends_with("is in use by another process"),
			"{}",
			refused.message
		);
	}

	#[test]
	fn the_start_time_comes_from_the_stat_fields_after_the_name() {
		let stat = "42 (a (weird) name) S 1 42 42 0 -1 4194304 100 0 0 0 1 1 0 0 20 0 1 0 12345 1000 100 18446744073709551615";
		assert_eq!(started_from_stat(stat, 1_000.0), Some(1_000.0 + 123.45));
		assert_eq!(started_from_stat("42 (x) S", 0.0), None);
	}

	#[test]
	fn this_process_is_alive_and_an_absurd_pid_is_not() {
		assert!(SystemProcs.is_alive(std::process::id()));
		assert!(!SystemProcs.is_alive(999_999_999));
	}

	#[cfg(target_os = "linux")]
	#[test]
	fn the_real_table_knows_when_this_process_started() {
		let started = SystemProcs.started_at(std::process::id()).unwrap();
		let now = SystemClock.now();
		assert!(
			started < now && now - started < 86_400.0 * 365.0,
			"{started}"
		);
	}
}
