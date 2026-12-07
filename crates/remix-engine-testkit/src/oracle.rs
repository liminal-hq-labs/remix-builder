// The Python engine as the oracle: where it is, whether it can run, and the command that runs it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The differential tests run only when `REMIX_ENGINE_ORACLE` names `engine/src` and `python3` 3.12 or later is present. Without
//! them they print `SKIPPED` and why, and fail instead when `REMIX_REQUIRE_ORACLE=1` (CI's parity job sets it).

use std::path::PathBuf;
use std::process::{Command, Stdio};

/// The Python engine and the interpreter that runs it.
#[derive(Clone, Debug)]
pub struct Oracle {
	/// A folder holding `remix_engine/` (the engine's `src`).
	pub root: PathBuf,
	/// The interpreter.
	pub python: PathBuf,
}

fn unavailable(reason: &str) -> Option<Oracle> {
	if std::env::var("REMIX_REQUIRE_ORACLE").is_ok_and(|value| value == "1") {
		panic!("REMIX_REQUIRE_ORACLE=1 and the oracle is not usable: {reason}");
	}
	eprintln!("SKIPPED: the Python oracle is not usable here: {reason}");
	None
}

/// The oracle, or `None` (after printing why) when it cannot run here.
pub fn oracle() -> Option<Oracle> {
	let Some(root) = std::env::var_os("REMIX_ENGINE_ORACLE").filter(|value| !value.is_empty())
	else {
		return unavailable("REMIX_ENGINE_ORACLE is not set");
	};
	let root = PathBuf::from(root);
	if !root.join("remix_engine").is_dir() {
		return unavailable(&format!("{} holds no remix_engine/", root.display()));
	}
	let Some(python) = crate::find_tool("python3").or_else(|| crate::find_tool("python")) else {
		return unavailable("python3 is not on PATH");
	};
	let check = Command::new(&python)
		.args([
			"-c",
			"import sys; sys.exit(0 if sys.version_info >= (3, 12) else 1)",
		])
		.stdin(Stdio::null())
		.status();
	if !check.is_ok_and(|status| status.success()) {
		return unavailable("python3 is older than 3.12");
	}
	Some(Oracle {
		root: std::fs::canonicalize(&root).unwrap_or(root),
		python,
	})
}

impl Oracle {
	/// `python3 -P -m remix_engine`, with the environment `remix` sets for it (docs/cli.md) and no input.
	pub fn command(&self) -> Command {
		let mut command = self.python_command();
		command.args(["-P", "-m", "remix_engine"]);
		command
	}

	/// The interpreter alone, with the same environment.
	pub fn python_command(&self) -> Command {
		let mut command = Command::new(&self.python);
		command
			.env("PYTHONPATH", &self.root)
			.env("PYTHONNOUSERSITE", "1")
			.env("PYTHONDONTWRITEBYTECODE", "1")
			.env("PYTHONUTF8", "1")
			.env_remove("PYTHONHOME")
			.env_remove("PYTHONSTARTUP")
			.stdin(Stdio::null());
		command
	}

	/// The engine's own test helpers (`fakedisc.py`, `hive_fixture.py`, `vm_support.py`).
	pub fn tests_dir(&self) -> PathBuf {
		self.root.join("../tests")
	}
}
