// `remix-engine explain --dir REMIX [--kit KIT] [--json]`: the resolved recipe and what it changes.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine explain --dir REMIX [--kit KIT] [--json]`: the resolved recipe and what it changes.

use std::path::PathBuf;

use super::{Context, not_built};
use crate::core::errors::Failure;

/// The command's name on the command line.
pub const NAME: &str = "explain";
/// One line of help.
pub const HELP: &str = "say what a remix's recipe resolves to and what each setting changes";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R3";
/// Whether it still answers "not built yet".
pub const STUB: bool = true;

/// The command's arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
	/// The remix folder.
	#[arg(long, value_name = "REMIX", required = true)]
	pub dir: PathBuf,
	/// The base kit (a KIT.tar or an unpacked folder), to check each key's needs.
	#[arg(long, value_name = "KIT")]
	pub kit: Option<PathBuf>,
	/// Print the explanation as JSON.
	#[arg(long)]
	pub json: bool,
}

/// Runs the command.
pub fn run(_args: &Args, _context: &Context) -> Result<i32, Failure> {
	not_built(NAME, PACKAGE)
}
