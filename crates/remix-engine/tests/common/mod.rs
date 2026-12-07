// Helpers the integration tests share: the engine binary, a clean environment and the tools-or-skip rule.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

#![allow(dead_code, missing_docs)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use remix_engine::host::tools::Tools;

/// The built `remix-engine` binary.
pub fn binary() -> PathBuf {
	PathBuf::from(env!("CARGO_BIN_EXE_remix-engine"))
}

/// A command for the binary with the variables that steer it removed, so the host's own settings do not leak in.
pub fn engine() -> Command {
	let mut command = Command::new(binary());
	for (key, _) in std::env::vars_os() {
		if key.to_string_lossy().starts_with("REMIX_") {
			command.env_remove(key);
		}
	}
	command
}

/// Runs the binary with `args` and a work folder.
pub fn run(work: &Path, args: &[&str]) -> Output {
	engine()
		.arg("--work")
		.arg(work)
		.args(args)
		.output()
		.expect("the binary runs")
}

/// Whether at least one of the named tools is on this host (an ISO writer is `mkisofs` or `genisoimage`).
pub fn have_any_tool(names: &[&str]) -> bool {
	let tools = Tools::process();
	names.iter().any(|name| tools.find(name).is_some())
}

/// Whether every named tool is on this host. When one is not, a test skips with a printed reason, unless `REMIX_REQUIRE_TOOLS=1`
/// (CI's Linux image has every tool), which makes a missing tool a failure.
pub fn have_tools(names: &[&str]) -> bool {
	let tools = Tools::process();
	let missing: Vec<&&str> = names
		.iter()
		.filter(|name| tools.find(name).is_none())
		.collect();
	if missing.is_empty() {
		return true;
	}
	if std::env::var("REMIX_REQUIRE_TOOLS").is_ok_and(|value| value == "1") {
		panic!("REMIX_REQUIRE_TOOLS=1 and these tools are missing: {missing:?}");
	}
	eprintln!("SKIPPED: these tools are missing on this host: {missing:?}");
	false
}
