// The remix command line: make, check and build a remix of Afterglow for ReactOS.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The `remix` binary (SPEC "Command line", `docs/cli.md`).
//!
//! Exit codes: 0 success; 1 the command failed (including "not built yet"); 2 the command line
//! was wrong; 3 `doctor` or `check` found a host problem a person must fix; 130 cancelled. With
//! `--json` a one-shot command prints zero or more `warning` lines and then one `result` or one
//! `error` object on standard output.

// A command fails once and exits, so the size of its error does not matter.
#![allow(clippy::result_large_err)]

mod build;
mod cli;
mod cmd;
mod commands;
mod context;
mod engine;
mod error;
mod output;

use std::process::ExitCode;

use clap::Parser;
use clap::error::ErrorKind;

use cli::Cli;
use context::Ctx;
use error::CliError;

/// A command line clap refused, as a usage error: an `error` object with `--json`, else clap's text.
fn usage_failure(error: clap::Error, args: &[String]) -> ExitCode {
	match error.kind() {
		ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
			print!("{error}");
			ExitCode::SUCCESS
		}
		_ if args.iter().any(|arg| arg == "--json") => {
			let rendered = error.render().to_string();
			let message = rendered
				.lines()
				.find(|line| !line.trim().is_empty())
				.unwrap_or("the command line was wrong")
				.trim_start_matches("error: ")
				.to_string();
			let usage = CliError::new("usage", message.clone())
				.arg("reason", format!("{}.", message.trim_end_matches('.')));
			output::failure(true, &usage)
		}
		_ => {
			eprint!("{}", error.render());
			ExitCode::from(2)
		}
	}
}

fn main() -> ExitCode {
	let args: Vec<String> = std::env::args().collect();
	let cli = match Cli::try_parse_from(&args) {
		Ok(cli) => cli,
		Err(error) => return usage_failure(error, &args),
	};
	let ctx = Ctx::new(cli.dir, cli.json, cli.work, cli.offline);
	let name = cmd::name(&cli.command);
	match cmd::dispatch(&ctx, cli.command) {
		Ok(reply) => output::success(name, ctx.json, reply),
		Err(error) => output::failure(ctx.json, &error),
	}
}
