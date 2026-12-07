// The memory cap: `--memory-max BYTES` sets the engine's soft `RLIMIT_AS` on Linux, which its tool children inherit.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The cap is enforced on Linux only. macOS does not enforce `RLIMIT_AS` and Windows would need a job
//! object, so there the limit is recorded and a log line says it is not enforced. A child that must
//! not carry the cap (QEMU, whose guest memory `-m` already bounds) is spawned inside
//! [`Memory::with_lifted`], which raises the soft limit back for the spawn: `pre_exec` is `unsafe` and
//! the workspace forbids it, so the parent changes its own limit around `spawn` instead.

use std::sync::Mutex;

use crate::core::errors::EngineError;
#[cfg(not(target_os = "linux"))]
use crate::core::log::log;

#[derive(Debug, Default)]
struct State {
	/// The soft and hard limits found before the first cap, on Linux.
	#[cfg(target_os = "linux")]
	original: Option<(u64, u64)>,
	/// The soft limit asked for, after it was held to the hard limit.
	capped: Option<u64>,
}

/// The memory cap of this process.
#[derive(Debug, Default)]
pub struct Memory {
	state: Mutex<State>,
}

#[cfg(target_os = "linux")]
mod rlimit {
	use nix::sys::resource::{RLIM_INFINITY, Resource, getrlimit, setrlimit};

	pub const INFINITY: u64 = RLIM_INFINITY;

	pub fn get() -> nix::Result<(u64, u64)> {
		getrlimit(Resource::RLIMIT_AS)
	}

	pub fn set(soft: u64, hard: u64) -> nix::Result<()> {
		setrlimit(Resource::RLIMIT_AS, soft, hard)
	}
}

impl Memory {
	/// A process with no cap applied.
	pub fn new() -> Self {
		Self::default()
	}

	fn state(&self) -> std::sync::MutexGuard<'_, State> {
		self.state
			.lock()
			.unwrap_or_else(std::sync::PoisonError::into_inner)
	}

	/// Whether this host enforces the cap.
	pub fn enforced() -> bool {
		cfg!(target_os = "linux")
	}

	/// The soft limit now in force, if a cap was applied.
	pub fn applied(&self) -> Option<u64> {
		self.state().capped
	}

	/// Sets the soft address-space limit to `limit` bytes, never above the hard limit, which is left alone. Returns the limit set.
	pub fn apply(&self, limit: u64) -> Result<u64, EngineError> {
		let mut state = self.state();
		#[cfg(target_os = "linux")]
		{
			let (soft, hard) = rlimit::get().map_err(|error| {
				EngineError::new(
					"memory.cap",
					format!("cannot read the memory limit: {error}"),
				)
			})?;
			state.original.get_or_insert((soft, hard));
			let wanted = if hard == rlimit::INFINITY {
				limit
			} else {
				limit.min(hard)
			};
			rlimit::set(wanted, hard).map_err(|error| {
				EngineError::new(
					"memory.cap",
					format!("cannot set the memory limit to {wanted} bytes: {error}"),
				)
			})?;
			state.capped = Some(wanted);
			Ok(wanted)
		}
		#[cfg(not(target_os = "linux"))]
		{
			state.capped = Some(limit);
			drop(state);
			log(
				"memory",
				&format!("--memory-max {limit} is recorded; this host does not enforce it"),
			);
			Ok(limit)
		}
	}

	/// Runs `spawn` with the soft limit back where it was before [`apply`](Self::apply), then caps the process again.
	/// Nothing else may allocate address space meanwhile, so call it only where the engine is single-threaded.
	pub fn with_lifted<T>(&self, spawn: impl FnOnce() -> T) -> T {
		#[cfg(target_os = "linux")]
		{
			let state = self.state();
			if let (Some((original, hard)), Some(capped)) = (state.original, state.capped) {
				let lifted = if original == rlimit::INFINITY {
					hard
				} else {
					original
				};
				let was_lifted = rlimit::set(lifted, hard).is_ok();
				let value = spawn();
				if was_lifted {
					let _ = rlimit::set(capped, hard);
				}
				return value;
			}
		}
		spawn()
	}

	/// Puts the soft limit back where it was before [`apply`](Self::apply) and forgets the cap.
	pub fn restore(&self) {
		let mut state = self.state();
		#[cfg(target_os = "linux")]
		if let Some((soft, hard)) = state.original {
			let _ = rlimit::set(soft, hard);
		}
		*state = State::default();
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn nothing_is_applied_until_asked() {
		let memory = Memory::new();
		assert_eq!(memory.applied(), None);
		assert_eq!(memory.with_lifted(|| 7), 7);
		memory.restore();
	}

	#[cfg(not(target_os = "linux"))]
	#[test]
	fn off_linux_the_limit_is_recorded_and_not_enforced() {
		let memory = Memory::new();
		assert!(!Memory::enforced());
		assert_eq!(memory.apply(3_500_000_000).unwrap(), 3_500_000_000);
		assert_eq!(memory.applied(), Some(3_500_000_000));
	}
}
