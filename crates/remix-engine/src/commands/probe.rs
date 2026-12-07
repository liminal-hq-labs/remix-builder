// `remix-engine probe ISO [--json]`: what disc this is.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine probe ISO [--json]`: what disc this is.

use std::path::PathBuf;

use super::{Context, not_built};
use crate::core::errors::Failure;

/// The command's name on the command line.
pub const NAME: &str = "probe";
/// One line of help.
pub const HELP: &str = "say what a disc is and list what it holds";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R3";
/// Whether it still answers "not built yet".
pub const STUB: bool = true;

/// The command's arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
	/// The disc image to read.
	pub iso: PathBuf,
	/// Print the probe document as JSON.
	#[arg(long)]
	pub json: bool,
}

/// Runs the command.
pub fn run(_args: &Args, _context: &Context) -> Result<i32, Failure> {
	not_built(NAME, PACKAGE)
}
