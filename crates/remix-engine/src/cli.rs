// The command line: `remix-engine [--work DIR] [--memory-max BYTES] COMMAND [ARGS...]`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Exit 0 on success, 1 when the command failed, 2 on a usage error. Standard output carries results
//! only; messages go to standard error.

use std::ffi::OsString;
use std::io::{ErrorKind, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use clap::{Arg, ArgAction, CommandFactory, FromArgMatches, Parser, Subcommand};

use crate::commands::{self, Context};
use crate::core::errors::{EngineError, Failure};
use crate::core::events::check_standard_output;
use crate::core::work::resolve_work_from_environment;
use crate::host::memory::Memory;

/// The version `--version` shows after the name.
const VERSION_TAIL: &str = concat!(
	env!("CARGO_PKG_VERSION"),
	" (",
	env!("REMIX_ENGINE_COMMIT"),
	")"
);

/// The whole command line.
#[derive(Debug, Parser)]
#[command(name = "remix-engine", about = "The Remix Builder engine.", version = VERSION_TAIL, disable_version_flag = true, infer_long_args = true)]
pub struct Cli {
	/// The work folder (default $REMIX_WORK, else the host's cache folder).
	#[arg(long, value_name = "DIR")]
	pub work: Option<PathBuf>,
	/// Set the soft address-space limit (RLIMIT_AS) of the engine and its tool children; QEMU children get it lifted.
	#[arg(long, value_name = "BYTES", value_parser = parse_bytes, allow_negative_numbers = true)]
	pub memory_max: Option<u64>,
	/// The command to run.
	#[command(subcommand)]
	pub command: Command,
}

/// The ten commands.
#[derive(Debug, Subcommand)]
#[command(infer_long_args = true)]
pub enum Command {
	/// The `probe` command.
	#[command(about = commands::probe::HELP)]
	Probe(commands::probe::Args),
	/// The `doctor` command.
	#[command(about = commands::doctor::HELP)]
	Doctor(commands::doctor::Args),
	/// The `schema` command.
	#[command(about = commands::schema::HELP)]
	Schema(commands::schema::Args),
	/// The `explain` command.
	#[command(about = commands::explain::HELP)]
	Explain(commands::explain::Args),
	/// The `lock` command.
	#[command(about = commands::lock::HELP)]
	Lock(commands::lock::Args),
	/// The `inventory` command.
	#[command(about = commands::inventory::HELP)]
	Inventory(commands::inventory::Args),
	/// The `kit` command.
	#[command(about = commands::kit::HELP)]
	Kit(commands::kit::Args),
	/// The `remix-iso` command.
	#[command(about = commands::remix_iso::HELP)]
	RemixIso(commands::remix_iso::Args),
	/// The `remix-verify` command.
	#[command(about = commands::remix_verify::HELP)]
	RemixVerify(commands::remix_verify::Args),
	/// The `remix-image` command.
	#[command(about = commands::remix_image::HELP)]
	RemixImage(commands::remix_image::Args),
}

impl Command {
	/// The name on the command line.
	pub fn name(&self) -> &'static str {
		match self {
			Self::Probe(_) => commands::probe::NAME,
			Self::Doctor(_) => commands::doctor::NAME,
			Self::Schema(_) => commands::schema::NAME,
			Self::Explain(_) => commands::explain::NAME,
			Self::Lock(_) => commands::lock::NAME,
			Self::Inventory(_) => commands::inventory::NAME,
			Self::Kit(_) => commands::kit::NAME,
			Self::RemixIso(_) => commands::remix_iso::NAME,
			Self::RemixVerify(_) => commands::remix_verify::NAME,
			Self::RemixImage(_) => commands::remix_image::NAME,
		}
	}

	/// Whether the command's package has not landed, so it answers "not built yet" without touching the work folder.
	pub fn is_stub(&self) -> bool {
		match self {
			Self::Probe(_) => commands::probe::STUB,
			Self::Doctor(_) => commands::doctor::STUB,
			Self::Schema(_) => commands::schema::STUB,
			Self::Explain(_) => commands::explain::STUB,
			Self::Lock(_) => commands::lock::STUB,
			Self::Inventory(_) => commands::inventory::STUB,
			Self::Kit(_) => commands::kit::STUB,
			Self::RemixIso(_) => commands::remix_iso::STUB,
			Self::RemixVerify(_) => commands::remix_verify::STUB,
			Self::RemixImage(_) => commands::remix_image::STUB,
		}
	}

	/// The command's `--json` flag and `--events` value, for the check that they do not both want standard output.
	fn output_flags(&self) -> (bool, Option<&str>) {
		match self {
			Self::Probe(args) => (args.json, None),
			Self::Doctor(args) => (args.json, None),
			Self::Schema(args) => (args.json, None),
			Self::Explain(args) => (args.json, None),
			Self::RemixIso(args) => (false, args.events.as_deref()),
			Self::RemixVerify(args) => (false, args.events.as_deref()),
			Self::RemixImage(args) => (false, args.events.as_deref()),
			Self::Lock(_) | Self::Inventory(_) | Self::Kit(_) => (false, None),
		}
	}

	fn run(&self, context: &Context) -> Result<i32, Failure> {
		match self {
			Self::Probe(args) => commands::probe::run(args, context),
			Self::Doctor(args) => commands::doctor::run(args, context),
			Self::Schema(args) => commands::schema::run(args, context),
			Self::Explain(args) => commands::explain::run(args, context),
			Self::Lock(args) => commands::lock::run(args, context),
			Self::Inventory(args) => commands::inventory::run(args, context),
			Self::Kit(args) => commands::kit::run(args, context),
			Self::RemixIso(args) => commands::remix_iso::run(args, context),
			Self::RemixVerify(args) => commands::remix_verify::run(args, context),
			Self::RemixImage(args) => commands::remix_image::run(args, context),
		}
	}
}

/// An integer as Python's `int()` reads it: surrounding space, a sign, and single underscores between digits.
pub fn parse_int(text: &str) -> Result<i64, String> {
	let bad = || format!("invalid int value: {text:?}");
	let trimmed = text.trim();
	let (negative, digits) = match trimmed.strip_prefix('-') {
		Some(rest) => (true, rest),
		None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
	};
	if digits.is_empty()
		|| digits.starts_with('_')
		|| digits.ends_with('_')
		|| digits.contains("__")
		|| !digits.bytes().all(|b| b.is_ascii_digit() || b == b'_')
	{
		return Err(bad());
	}
	let value: i128 = digits.replace('_', "").parse().map_err(|_| bad())?;
	i64::try_from(if negative { -value } else { value }).map_err(|_| bad())
}

/// A whole number of bytes above zero (`--memory-max`).
pub fn parse_bytes(text: &str) -> Result<u64, String> {
	let value = parse_int(text).map_err(|_| format!("{text:?} is not a number of bytes"))?;
	u64::try_from(value)
		.ok()
		.filter(|value| *value > 0)
		.ok_or_else(|| "the memory limit must be above zero".to_string())
}

/// The command line with `--version` (and no `-V`), as `argparse` had it.
pub fn command() -> clap::Command {
	Cli::command().arg(
		Arg::new("version")
			.long("version")
			.action(ArgAction::Version)
			.help("Print version"),
	)
}

/// Parses `argv` (the program name first) without exiting.
pub fn parse(argv: impl IntoIterator<Item = OsString>) -> Result<Cli, clap::Error> {
	let matches = command().try_get_matches_from(argv)?;
	Cli::from_arg_matches(&matches)
}

fn execute(cli: &Cli) -> Result<i32, Failure> {
	let (json, events) = cli.command.output_flags();
	check_standard_output(json, events)?;
	let memory = Arc::new(Memory::new());
	if let Some(limit) = cli.memory_max {
		memory.apply(limit)?;
	}
	let work = if cli.command.is_stub() {
		PathBuf::new()
	} else {
		resolve_work_from_environment(cli.work.as_deref().map(std::path::Path::as_os_str))?
	};
	cli.command.run(&Context::process(work, memory))
}

/// What a failed command prints on standard error and the exit code it gives.
pub fn report_failure(name: &str, failure: &Failure) -> i32 {
	let mut err = std::io::stderr().lock();
	match failure {
		Failure::Engine(EngineError {
			code,
			message,
			detail,
			..
		}) => {
			let _ = writeln!(err, "remix-engine {name}: {message} [{code}]");
			if let Some(detail) = detail.as_deref().filter(|detail| !detail.is_empty()) {
				let _ = writeln!(err, "  {detail}");
			}
			1
		}
		Failure::Usage(message) => {
			let _ = writeln!(err, "remix-engine: error: {message}");
			2
		}
		Failure::Io(error) if error.kind() == ErrorKind::BrokenPipe => 1,
		Failure::Io(error) => {
			let _ = writeln!(err, "remix-engine {name}: {error}");
			1
		}
	}
}

/// Parses the command line, runs the command and returns the exit code.
pub fn run(argv: Vec<OsString>) -> ExitCode {
	let cli = match parse(argv) {
		Ok(cli) => cli,
		Err(error) => error.exit(),
	};
	let code = match execute(&cli) {
		Ok(code) => code,
		Err(failure) => report_failure(cli.command.name(), &failure),
	};
	ExitCode::from(u8::try_from(code).unwrap_or(1))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn parsed(args: &[&str]) -> Result<Cli, clap::Error> {
		parse(
			std::iter::once("remix-engine")
				.chain(args.iter().copied())
				.map(OsString::from),
		)
	}

	#[test]
	fn every_command_parses_with_its_flags() {
		for args in [
			&["probe", "a.iso", "--json"][..],
			&["doctor", "--json"],
			&["schema", "--json"],
			&["explain", "--dir", "r", "--kit", "k", "--json"],
			&["lock", "--dir", "r", "--kit", "k", "--check"],
			&[
				"inventory",
				"--kit",
				"k",
				"--dir",
				"r",
				"--out",
				"o",
				"--fork",
				"f",
				"--iso",
				"i",
			],
			&[
				"kit",
				"--iso",
				"i",
				"--out",
				"k.tar",
				"--fork",
				"f",
				"--fork-commit",
				"abc",
				"--measure-sources",
				"--yes",
			],
			&[
				"remix-iso",
				"--dir",
				"r",
				"--kit",
				"k",
				"--out",
				"s",
				"--install-cd",
				"--events",
				"3",
			],
			&[
				"remix-verify",
				"--dir",
				"r",
				"--kit",
				"k",
				"--build",
				"s",
				"--out",
				"o",
				"--events",
				"-",
				"--keep-disk",
				"--allow-tcg",
				"--timeout",
				"60",
			],
			&[
				"remix-image",
				"--dir",
				"r",
				"--kit",
				"k",
				"--build",
				"s",
				"--out",
				"o",
				"--extra",
				"a=1",
				"--extra",
				"b_2=x y",
				"--events",
				"3",
				"--keep-image",
				"--allow-tcg",
				"--timeout",
				"60",
				"--shots",
				"p",
			],
		] {
			assert!(parsed(args).is_ok(), "{args:?}: {:?}", parsed(args).err());
		}
	}

	#[test]
	fn usage_errors_exit_2() {
		for args in [
			&[][..],
			&["nope"],
			&["probe"],
			&["probe", "a.iso", "--bogus"],
			&["doctor", "extra"],
			&["-V"],
			&["schema", "--work", "x"],
		] {
			let error = parsed(args).unwrap_err();
			assert_eq!(error.exit_code(), 2, "{args:?}");
		}
	}

	#[test]
	fn unique_prefixes_of_long_options_are_accepted() {
		let cli = parsed(&["--wor", "w", "--memory", "5", "doctor", "--js"]).unwrap();
		assert_eq!(
			(cli.work, cli.memory_max),
			(Some(PathBuf::from("w")), Some(5))
		);
		assert!(matches!(
			cli.command,
			Command::Doctor(commands::doctor::Args { json: true })
		));
		assert!(
			matches!(parsed(&["kit", "--iso", "i", "--out", "o", "--meas"]).unwrap().command, Command::Kit(args) if args.measure_sources)
		);
		// `--k` is both `--kit` and `--keep-disk` on remix-verify.
		assert!(
			parsed(&[
				"remix-verify",
				"--dir",
				"r",
				"--k",
				"x",
				"--build",
				"s",
				"--out",
				"o"
			])
			.is_err()
		);
	}

	#[test]
	fn the_version_flag_prints_the_version_line_and_not_short_v() {
		let error = parsed(&["--version"]).unwrap_err();
		assert_eq!(error.exit_code(), 0);
		assert_eq!(error.to_string(), format!("{}\n", crate::VERSION_LINE));
		assert_eq!(parsed(&["-V"]).unwrap_err().exit_code(), 2);
	}

	#[test]
	fn help_lists_every_command_and_exits_0() {
		let error = parsed(&["--help"]).unwrap_err();
		assert_eq!(error.exit_code(), 0);
		let text = error.to_string();
		for name in [
			"probe",
			"doctor",
			"schema",
			"explain",
			"lock",
			"inventory",
			"kit",
			"remix-iso",
			"remix-verify",
			"remix-image",
		] {
			assert!(text.contains(name), "{name}");
		}
	}

	#[test]
	fn memory_max_must_be_a_positive_whole_number() {
		for bad in ["0", "-5", "lots", "1.5", "", "_1", "1__0"] {
			assert_eq!(
				parsed(&["--memory-max", bad, "schema", "--json"])
					.unwrap_err()
					.exit_code(),
				2,
				"{bad:?}"
			);
		}
		for (good, value) in [
			("3500000000", 3_500_000_000),
			(" 7 ", 7),
			("1_000", 1000),
			("+9", 9),
		] {
			assert_eq!(
				parsed(&["--memory-max", good, "schema", "--json"])
					.unwrap()
					.memory_max,
				Some(value),
				"{good:?}"
			);
		}
	}

	#[test]
	fn the_timeout_is_a_python_int() {
		let cli = parsed(&[
			"remix-verify",
			"--dir",
			"r",
			"--kit",
			"k",
			"--build",
			"s",
			"--out",
			"o",
			"--timeout",
			"-5",
		])
		.unwrap();
		assert!(matches!(cli.command, Command::RemixVerify(args) if args.timeout == Some(-5)));
		assert!(
			parsed(&[
				"remix-verify",
				"--dir",
				"r",
				"--kit",
				"k",
				"--build",
				"s",
				"--out",
				"o",
				"--timeout",
				"soon"
			])
			.is_err()
		);
	}

	#[test]
	fn extra_wants_a_lower_case_key_and_a_printable_value() {
		let base = [
			"remix-image",
			"--dir",
			"r",
			"--kit",
			"k",
			"--build",
			"s",
			"--out",
			"o",
			"--extra",
		];
		let with = |value: &str| parsed(&[&base[..], &[value]].concat());
		assert!(with("quill_commit=abc123").is_ok());
		assert!(with("empty=").is_ok());
		for bad in [
			"novalue",
			"Upper=1",
			"=1",
			"k=\u{e9}",
			&format!("k={}", "x".repeat(201)),
		] {
			assert!(with(bad).is_err(), "{bad:?}");
		}
	}

	#[test]
	fn the_stubs_are_the_commands_whose_packages_have_not_landed() {
		let stub = |args: &[&str]| parsed(args).unwrap().command.is_stub();
		assert!(!stub(&["doctor"]));
		assert!(!stub(&["schema", "--json"]));
		assert!(!stub(&["kit", "--iso", "i", "--out", "o"]));
		assert!(!stub(&["inventory", "--kit", "k", "--out", "o"]));
		assert!(!stub(&[
			"remix-iso",
			"--dir",
			"r",
			"--kit",
			"k",
			"--out",
			"s"
		]));
		assert!(stub(&[
			"remix-image",
			"--dir",
			"r",
			"--kit",
			"k",
			"--build",
			"b",
			"--out",
			"o"
		]));
	}

	#[test]
	fn a_json_document_and_event_lines_cannot_share_standard_output() {
		assert!(check_standard_output(true, Some("-")).is_err());
	}
}
