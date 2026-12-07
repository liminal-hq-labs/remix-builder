// `remix-engine kit --iso ISO --out KIT.tar [--fork DIR --fork-commit SHA]`: the base kit.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine kit --iso ISO --out KIT.tar [--fork DIR --fork-commit SHA]`: the base kit.

use std::path::PathBuf;

use super::{Context, not_built};
use crate::core::errors::Failure;

/// The command's name on the command line.
pub const NAME: &str = "kit";
/// One line of help.
pub const HELP: &str = "make the base kit of a fork disc";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R4";
/// Whether it still answers "not built yet".
pub const STUB: bool = true;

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
pub fn run(_args: &Args, _context: &Context) -> Result<i32, Failure> {
	not_built(NAME, PACKAGE)
}
