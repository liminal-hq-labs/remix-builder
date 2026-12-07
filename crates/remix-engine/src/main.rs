// The `remix-engine` binary: argument parsing and the exit code only.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The command line of the engine; `remix` spawns this binary.

use std::ffi::OsString;
use std::io::Write as _;
use std::process::ExitCode;

fn main() -> ExitCode {
	let argv: Vec<OsString> = std::env::args_os().collect();
	// `remix` asks once per run, so this answers before anything else is set up.
	if argv.len() == 2 && argv[1] == "--version" {
		let _ = writeln!(std::io::stdout(), "{}", remix_engine::VERSION_LINE);
		return ExitCode::SUCCESS;
	}
	remix_engine::cli::run(argv)
}
