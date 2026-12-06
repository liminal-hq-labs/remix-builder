// Cancellation: SIGINT and SIGTERM to remix set a flag the build loop watches.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The cancel flag. `signal-hook` sets it from the signal; the build loop reads it between
//! engine lines and forwards SIGTERM to the engine's own PID (never to anything else).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use signal_hook::consts::{SIGINT, SIGTERM};

/// Whether SIGINT or SIGTERM has reached this process.
#[derive(Clone, Debug)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
	/// Starts listening for SIGINT and SIGTERM.
	pub fn install() -> Cancel {
		let flag = Arc::new(AtomicBool::new(false));
		for signal in [SIGINT, SIGTERM] {
			// A failure leaves the default behaviour (the process ends), which is still safe.
			let _ = signal_hook::flag::register(signal, Arc::clone(&flag));
		}
		Cancel(flag)
	}

	/// Whether a cancel was asked for.
	pub fn requested(&self) -> bool {
		self.0.load(Ordering::Relaxed)
	}
}
