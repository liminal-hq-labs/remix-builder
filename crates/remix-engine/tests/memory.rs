// The memory cap on Linux: the soft `RLIMIT_AS` is set, children inherit it, and a child started through `with_lifted` does not.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A test of its own, because the cap is a property of the whole process. It restores the soft limit it found.
#![cfg(target_os = "linux")]

use std::process::Command;
use std::sync::Mutex;

use remix_engine::host::memory::Memory;

/// The two tests change one process-wide limit, so they take turns.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// What `sh` reports as its soft address-space limit, in kibibytes (or `unlimited`).
fn soft_limit_of_a_child() -> String {
	let output = Command::new("sh")
		.args(["-c", "ulimit -Sv"])
		.output()
		.expect("sh runs");
	String::from_utf8_lossy(&output.stdout).trim().to_string()
}

struct Restore<'a>(&'a Memory);

impl Drop for Restore<'_> {
	fn drop(&mut self) {
		self.0.restore();
	}
}

#[test]
fn the_cap_reaches_a_child_and_a_lifted_child_does_not_carry_it() {
	let _turn = ONE_AT_A_TIME
		.lock()
		.unwrap_or_else(|poisoned| poisoned.into_inner());
	let memory = Memory::new();
	let _restore = Restore(&memory);
	let before = soft_limit_of_a_child();
	let wanted = memory.apply(3_000_000_000).unwrap();
	assert!(wanted <= 3_000_000_000);
	assert_eq!(memory.applied(), Some(wanted));
	let capped = soft_limit_of_a_child();
	assert_eq!(capped, (wanted / 1024).to_string());
	let lifted = memory.with_lifted(soft_limit_of_a_child);
	assert_eq!(lifted, before);
	// And the cap is back after the spawn.
	assert_eq!(soft_limit_of_a_child(), capped);
	memory.restore();
	assert_eq!(soft_limit_of_a_child(), before);
}

#[test]
fn a_limit_above_the_hard_limit_is_held_to_it() {
	let _turn = ONE_AT_A_TIME
		.lock()
		.unwrap_or_else(|poisoned| poisoned.into_inner());
	let memory = Memory::new();
	let _restore = Restore(&memory);
	let wanted = memory.apply(u64::MAX / 2).unwrap();
	let hard = Command::new("sh")
		.args(["-c", "ulimit -Hv"])
		.output()
		.unwrap();
	let hard = String::from_utf8_lossy(&hard.stdout).trim().to_string();
	if hard != "unlimited" {
		assert_eq!(wanted / 1024, hard.parse::<u64>().unwrap());
	}
}
