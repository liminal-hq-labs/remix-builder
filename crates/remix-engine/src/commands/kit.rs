// `remix-engine kit --iso ISO --out KIT.tar [--fork DIR --fork-commit SHA]`: the base kit.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine kit --iso ISO --out KIT.tar [--fork DIR --fork-commit SHA]`: the base kit.

use std::io::Write as _;
use std::path::PathBuf;

use super::Context;
use crate::core::errors::Failure;
use crate::disc::cab::PathFlavour;
use crate::kit::kit::{self as kit_file, HttpOpener, KitFailure, Options, Outside, StdinPrompt};

/// The command's name on the command line.
pub const NAME: &str = "kit";
/// One line of help.
pub const HELP: &str = "make the base kit of a fork disc";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R4";
/// Whether it still answers "not built yet".
pub const STUB: bool = false;

/// The command's arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
	/// The fork disc.
	#[arg(long, value_name = "ISO", required = true)]
	pub iso: PathBuf,
	/// Where to write the kit.
	#[arg(long, value_name = "KIT.tar", required = true)]
	pub out: PathBuf,
	/// The fork's checkout, read with git show (never changed).
	#[arg(long, value_name = "DIR")]
	pub fork: Option<PathBuf>,
	/// The fork commit the disc was built from; the kit records it.
	#[arg(long, value_name = "SHA")]
	pub fork_commit: Option<String>,
	/// Download each source to fill its sha256 and size (asks first).
	#[arg(long)]
	pub measure_sources: bool,
	/// Agree to --measure-sources without asking.
	#[arg(long)]
	pub yes: bool,
}

/// Runs the command.
pub fn run(args: &Args, context: &Context) -> Result<i32, Failure> {
	let say = |message: &str| {
		let _ = writeln!(std::io::stderr(), "{message}");
	};
	if args.fork.is_some() && args.fork_commit.as_deref().is_none_or(str::is_empty) {
		say("remix-engine kit: --fork needs --fork-commit");
		return Ok(2);
	}
	if args.yes && !args.measure_sources {
		say("remix-engine kit: --yes only goes with --measure-sources");
		return Ok(2);
	}
	let options = Options {
		fork: args.fork.clone(),
		fork_commit: args.fork_commit.clone(),
		measure: args.measure_sources,
		yes: args.yes,
		flavour: PathFlavour::default(),
	};
	let mut prompt = StdinPrompt;
	let mut outside = Outside {
		opener: &HttpOpener,
		prompt: &mut prompt,
	};
	match kit_file::build(context, &args.iso, &args.out, &options, &mut outside) {
		Ok(_) => Ok(0),
		Err(KitFailure::Engine(error)) => Err(Failure::Engine(error)),
		Err(KitFailure::Io(error)) => Err(Failure::Io(error)),
		Err(KitFailure::Stop(code, message)) => {
			say(&message);
			Ok(code)
		}
	}
}
