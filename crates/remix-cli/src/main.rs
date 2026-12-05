// The remix command line: make, check and build a remix of Afterglow for ReactOS.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The `remix` binary (SPEC "Command line", `docs/cli.md`).
//!
//! Every command the plan names is here and answers "not built yet" with the work package that
//! builds it, so the command line's shape, its help and its exit codes are fixed before any of
//! them works. Exit codes: 0 success, 1 the command failed (including "not built yet"), 2 the
//! command line was wrong.

mod commands;

use std::process::ExitCode;

use commands::{COMMANDS, Command};

const NAME: &str = "remix";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What the command line asked for.
#[derive(Debug, PartialEq, Eq)]
enum Request {
	Version,
	Help(Option<&'static Command>),
	Run {
		command: &'static Command,
		json: bool,
	},
}

/// A command line that could not be understood.
#[derive(Debug, PartialEq, Eq)]
struct UsageError(String);

fn parse(args: &[String]) -> Result<Request, UsageError> {
	let mut json = false;
	let mut command: Option<&'static Command> = None;
	let mut help = false;
	let mut iter = args.iter();
	while let Some(arg) = iter.next() {
		match arg.as_str() {
			"--json" => json = true,
			"--dir" => {
				if iter.next().is_none() {
					return Err(UsageError("--dir needs a folder".to_string()));
				}
			}
			"-h" | "--help" => help = true,
			"-V" | "--version" if command.is_none() => return Ok(Request::Version),
			"help" if command.is_none() => {
				let topic = iter.next();
				return match topic {
					None => Ok(Request::Help(None)),
					Some(name) => commands::find(name)
						.map(|found| Request::Help(Some(found)))
						.ok_or_else(|| UsageError(format!("there is no command called {name:?}"))),
				};
			}
			// A command's own arguments are its work package's to define; the scaffold takes them as they are.
			_ if command.is_some() => {}
			option if option.starts_with('-') => {
				return Err(UsageError(format!("unknown option {option:?}")));
			}
			name => match commands::find(name) {
				Some(found) => command = Some(found),
				None => return Err(UsageError(format!("there is no command called {name:?}"))),
			},
		}
	}
	match (command, help) {
		(found, true) => Ok(Request::Help(found)),
		(Some(command), false) => Ok(Request::Run { command, json }),
		(None, false) => Err(UsageError("a command is needed".to_string())),
	}
}

fn usage() -> String {
	let width = COMMANDS
		.iter()
		.map(|command| command.name.len())
		.max()
		.unwrap_or(0);
	let mut text = format!(
		"{NAME} {VERSION} — make your own remix of Afterglow for ReactOS\n\
		 An unofficial tool by Liminal HQ Labs, not made, endorsed or supported by the ReactOS Project.\n\n\
		 Usage: {NAME} [--dir DIR] [--json] COMMAND [ARGS...]\n\
		 \x20      {NAME} help COMMAND\n\
		 \x20      {NAME} --version\n\nCommands:\n"
	);
	for command in &COMMANDS {
		text.push_str(&format!("  {:width$}  {}\n", command.name, command.summary));
	}
	text.push_str(
		"\nOptions:\n\
		 \x20 --dir DIR      the remix folder (default: the current folder)\n\
		 \x20 --json         machine-readable output, one JSON object per line\n\
		 \x20 -h, --help     this help, or a command's with COMMAND --help\n\
		 \x20 -V, --version  the version\n\n\
		 Nothing is built yet: each command says which work package builds it (docs/work-packages.md).\n",
	);
	text
}

fn command_usage(command: &Command) -> String {
	format!(
		"Usage: {NAME} {}{}{}\n\n{}.\n\nNot built yet: {} ({}) builds it.\n",
		command.name,
		if command.usage.is_empty() { "" } else { " " },
		command.usage,
		command.summary,
		command.package,
		command.package_name,
	)
}

/// The "not built yet" error, as a line for people or as an event-protocol error object.
fn not_built(command: &Command, json: bool) -> String {
	if json {
		format!(
			"{{\"v\":1,\"kind\":\"error\",\"code\":\"not-built\",\"command\":\"{}\",\"package\":\"{}\",\"message\":\"remix {} is not built yet\"}}",
			command.name, command.package, command.name
		)
	} else {
		format!(
			"{NAME} {}: not built yet. {} ({}) builds it; see docs/work-packages.md.",
			command.name, command.package, command.package_name
		)
	}
}

fn main() -> ExitCode {
	let args: Vec<String> = std::env::args().skip(1).collect();
	match parse(&args) {
		Ok(Request::Version) => {
			println!("{NAME} {VERSION}");
			ExitCode::SUCCESS
		}
		Ok(Request::Help(None)) => {
			print!("{}", usage());
			ExitCode::SUCCESS
		}
		Ok(Request::Help(Some(command))) => {
			print!("{}", command_usage(command));
			ExitCode::SUCCESS
		}
		Ok(Request::Run { command, json }) => {
			if json {
				println!("{}", not_built(command, true));
			} else {
				eprintln!("{}", not_built(command, false));
			}
			ExitCode::FAILURE
		}
		Err(UsageError(message)) => {
			eprintln!("{NAME}: {message}\nRun `{NAME} --help` for the commands.");
			ExitCode::from(2)
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn args(line: &str) -> Vec<String> {
		line.split_whitespace().map(str::to_string).collect()
	}

	#[test]
	fn a_command_runs() {
		let request = parse(&args("--dir sunset build --test-boot")).unwrap();
		assert!(
			matches!(request, Request::Run { command, json: false } if command.name == "build")
		);
	}

	#[test]
	fn json_is_global() {
		let request = parse(&args("licences list --json")).unwrap();
		assert!(matches!(request, Request::Run { json: true, .. }));
	}

	#[test]
	fn help_after_a_command_is_that_command_s_help() {
		let request = parse(&args("init --help")).unwrap();
		assert!(matches!(request, Request::Help(Some(command)) if command.name == "init"));
	}

	#[test]
	fn unknown_commands_and_options_are_usage_errors() {
		assert!(parse(&args("kit")).is_err());
		assert!(parse(&args("--frobnicate")).is_err());
		assert!(parse(&args("--dir")).is_err());
		assert!(parse(&args("")).is_err());
	}

	#[test]
	fn not_built_names_the_package() {
		let command = commands::find("preview").unwrap();
		assert!(not_built(command, false).contains("WP-RMX-8"));
		assert!(not_built(command, true).starts_with("{\"v\":1,\"kind\":\"error\""));
	}
}
