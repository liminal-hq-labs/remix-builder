// What differs between hosts: signals, process groups, free space and the home folder, in one place.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Host differences. Unix (Linux and macOS) is the supported host for `remix build`: the engine
//! needs POSIX modules. Windows builds and runs the commands that edit and check a remix folder;
//! the engine is not run there, so its process control here is the plain minimum (end the child,
//! and its tree with `taskkill`).

use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The user's home folder: `$HOME`, and on Windows `%USERPROFILE%` when that is unset.
pub fn home_dir() -> Option<PathBuf> {
	let home = std::env::var_os("HOME").filter(|value| !value.is_empty());
	#[cfg(windows)]
	let home = home.or_else(|| std::env::var_os("USERPROFILE").filter(|value| !value.is_empty()));
	home.map(PathBuf::from)
}

/// The work folder when nothing names one: `~/.cache/remix-builder`, and on Windows
/// `%LOCALAPPDATA%\remix-builder`.
pub fn default_work() -> Option<PathBuf> {
	#[cfg(windows)]
	if let Some(base) = std::env::var_os("LOCALAPPDATA").filter(|value| !value.is_empty()) {
		return Some(PathBuf::from(base).join("remix-builder"));
	}
	home_dir().map(|home| home.join(".cache/remix-builder"))
}

/// The free bytes on the file system holding `path` (its nearest existing parent), 0 when unknown.
pub fn free_bytes(path: &Path) -> u64 {
	let mut probe = path.to_path_buf();
	while !probe.exists() && probe.pop() {}
	free_bytes_of(&probe)
}

#[cfg(unix)]
fn free_bytes_of(probe: &Path) -> u64 {
	// The field types differ by host (u32 blocks on macOS, u64 on Linux), so widen them first.
	#[allow(clippy::unnecessary_cast)]
	nix::sys::statvfs::statvfs(probe)
		.map(|stat| stat.blocks_available() as u64 * stat.fragment_size() as u64)
		.unwrap_or(0)
}

#[cfg(windows)]
fn free_bytes_of(probe: &Path) -> u64 {
	fs4::available_space(probe).unwrap_or(0)
}

/// Sets `flag` when the process is asked to stop (SIGINT or SIGTERM). On Windows the default
/// behaviour stands: Ctrl+C ends the process.
pub fn on_interrupt(flag: &Arc<AtomicBool>) {
	#[cfg(unix)]
	for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
		// A failure leaves the default behaviour (the process ends), which is still safe.
		let _ = signal_hook::flag::register(signal, Arc::clone(flag));
	}
	#[cfg(not(unix))]
	let _ = flag;
}

/// Puts the child in its own process group, so a cancel can end everything the engine started.
pub fn own_group(command: &mut std::process::Command) {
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

/// Asks the child to stop: SIGTERM to its own PID on Unix, `TerminateProcess` on Windows.
pub fn terminate(child: &mut Child) {
	#[cfg(unix)]
	{
		use nix::sys::signal::{Signal, kill};
		let _ = kill(pid_of(child), Signal::SIGTERM);
	}
	#[cfg(not(unix))]
	let _ = child.kill();
}

/// Ends the child's whole group: SIGKILL to the group it leads on Unix, `taskkill /T /F` on Windows.
pub fn kill_group(child: &Child) {
	#[cfg(unix)]
	{
		use nix::sys::signal::{Signal, killpg};
		let _ = killpg(pid_of(child), Signal::SIGKILL);
	}
	#[cfg(windows)]
	{
		let _ = std::process::Command::new("taskkill")
			.args(["/PID", &child.id().to_string(), "/T", "/F"])
			.stdin(std::process::Stdio::null())
			.stdout(std::process::Stdio::null())
			.stderr(std::process::Stdio::null())
			.status();
	}
	#[cfg(not(any(unix, windows)))]
	let _ = child;
}

#[cfg(unix)]
fn pid_of(child: &Child) -> nix::unistd::Pid {
	nix::unistd::Pid::from_raw(child.id() as i32)
}

/// Whether the child has exited. On Unix it looks without reaping, so a leader that has exited
/// still holds its group for [`kill_group`] (Linux); elsewhere it reaps.
pub fn has_exited(child: &mut Child) -> bool {
	#[cfg(any(target_os = "linux", target_os = "android"))]
	{
		use nix::sys::wait::{Id, WaitPidFlag, WaitStatus, waitid};
		matches!(
			waitid(
				Id::Pid(pid_of(child)),
				WaitPidFlag::WEXITED | WaitPidFlag::WNOHANG | WaitPidFlag::WNOWAIT
			),
			Ok(state) if state != WaitStatus::StillAlive
		)
	}
	#[cfg(not(any(target_os = "linux", target_os = "android")))]
	{
		// No `waitid` with `WNOWAIT` here (macOS has none), so it reaps. The group id stays valid
		// while any member lives, which is when a kill of the group matters.
		matches!(child.try_wait(), Ok(Some(_)))
	}
}

/// The signal that ended a process, on Unix.
pub fn signal_of(status: &ExitStatus) -> Option<i32> {
	#[cfg(unix)]
	{
		use std::os::unix::process::ExitStatusExt;
		status.signal()
	}
	#[cfg(not(unix))]
	{
		let _ = status;
		None
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn free_space_is_found_for_a_folder_that_does_not_exist_yet() {
		let dir = tempfile::tempdir().unwrap();
		assert!(free_bytes(&dir.path().join("a/b/c")) > 0);
	}

	#[test]
	fn the_default_work_folder_is_named_remix_builder() {
		if let Some(work) = default_work() {
			assert!(work.ends_with("remix-builder") || work.ends_with(".cache/remix-builder"));
		}
	}
}
