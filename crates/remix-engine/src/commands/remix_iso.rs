// `remix-engine remix-iso --dir REMIX --kit KIT --out STAGE [--install-cd] [--events FD]`: the remix disc.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine remix-iso --dir REMIX --kit KIT --out STAGE [--install-cd] [--events FD]`: the remix disc.

use std::path::PathBuf;

use super::{Context, not_built};
use crate::core::errors::Failure;

/// The command's name on the command line.
pub const NAME: &str = "remix-iso";
/// One line of help.
pub const HELP: &str = "build the remix disc from the fork disc and the base kit";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R5";
/// Whether it still answers "not built yet".
pub const STUB: bool = true;

/// The command's arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
	/// The remix folder.
	#[arg(long, value_name = "REMIX", required = true)]
	pub dir: PathBuf,
	/// The base kit (a KIT.tar).
	#[arg(long, value_name = "KIT", required = true)]
	pub kit: PathBuf,
	/// The folder the build writes into (the engine writes only there).
	#[arg(long, value_name = "STAGE", required = true)]
	pub out: PathBuf,
	/// Also write the test install CD, NAME.install-cd.iso.
	#[arg(long)]
	pub install_cd: bool,
	/// Write event lines to this file descriptor; - is standard output.
	#[arg(long, value_name = "FD")]
	pub events: Option<String>,
}

/// Runs the command.
pub fn run(_args: &Args, _context: &Context) -> Result<i32, Failure> {
	not_built(NAME, PACKAGE)
}
