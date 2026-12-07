// Says why the engine-driven tests are not run on a host without POSIX process control.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `build.rs` and `verify.rs` drive the fake engine (a Python program) and send signals to
//! process groups, so they are compiled on Unix hosts only. Here the skip is stated, and printed
//! (`cargo test -- --nocapture`), so a green run on Windows is not taken for more than it is.

#[test]
fn the_engine_driven_tests_run_on_unix_only() {
	if cfg!(unix) {
		return;
	}
	println!(
		"SKIPPED on this host: tests/build.rs and tests/verify.rs need POSIX signals and process \
		 groups and the Python engine, which is POSIX-only (docs/engine.md, Hosts)."
	);
}
