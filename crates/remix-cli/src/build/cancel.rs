// Cancellation: SIGINT and SIGTERM to remix set a flag the build loop watches.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The cancel flag. `signal-hook` sets it from the signal; the build loop reads it between
//! engine lines and forwards SIGTERM to the engine's own PID (never to anything else).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether SIGINT or SIGTERM has reached this process.
#[derive(Clone, Debug)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
	/// Starts listening for SIGINT and SIGTERM.
	pub fn install() -> Cancel {
		let flag = Arc::new(AtomicBool::new(false));
		crate::sys::on_interrupt(&flag);
		Cancel(flag)
	}

	/// Whether a cancel was asked for.
	pub fn requested(&self) -> bool {
		self.0.load(Ordering::Relaxed)
	}
}
