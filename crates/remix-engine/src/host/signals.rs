// Cancellation: SIGINT and SIGTERM set a flag a long step polls.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A command that can be cancelled asks [`Signals::install`] for a flag and checks it between steps, so
//! it can stop what it started and exit 130. Windows has no graceful stop: `remix` ends the process tree
//! there, so the flag never changes.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The cancel flag of this process.
#[derive(Debug, Clone, Default)]
pub struct Signals {
	flag: Arc<AtomicBool>,
}

impl Signals {
	/// A flag that nothing sets until [`install`](Self::install) or [`cancel`](Self::cancel).
	pub fn new() -> Self {
		Self::default()
	}

	/// Sets the flag when the process gets SIGINT or SIGTERM (Unix); elsewhere does nothing.
	pub fn install(&self) {
		#[cfg(unix)]
		for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
			// A failure leaves the default behaviour, which ends the process: still safe.
			let _ = signal_hook::flag::register(signal, Arc::clone(&self.flag));
		}
	}

	/// Whether a stop was asked for.
	pub fn cancelled(&self) -> bool {
		self.flag.load(Ordering::Relaxed)
	}

	/// Asks to stop, as a signal would.
	pub fn cancel(&self) {
		self.flag.store(true, Ordering::Relaxed);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_flag_starts_clear_and_cancel_sets_it() {
		let signals = Signals::new();
		assert!(!signals.cancelled());
		signals.clone().cancel();
		assert!(signals.cancelled());
	}

	#[cfg(unix)]
	#[test]
	fn sigterm_sets_the_flag_once_installed() {
		let signals = Signals::new();
		signals.install();
		nix::sys::signal::raise(nix::sys::signal::Signal::SIGTERM).unwrap();
		for _ in 0..200 {
			if signals.cancelled() {
				return;
			}
			std::thread::sleep(std::time::Duration::from_millis(5));
		}
		panic!("the flag was not set");
	}
}
