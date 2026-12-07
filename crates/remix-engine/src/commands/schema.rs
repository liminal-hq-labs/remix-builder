// `remix-engine schema --json`: the recipe schema.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine schema --json`: the recipe schema.

use super::{Context, not_built};
use crate::core::errors::Failure;

/// The command's name on the command line.
pub const NAME: &str = "schema";
/// One line of help.
pub const HELP: &str = "print the recipe schema: every key a remix can set";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R3";
/// Whether it still answers "not built yet".
pub const STUB: bool = true;

/// The command's arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
	/// Print the schema as JSON (the form the Rust side reads).
	#[arg(long)]
	pub json: bool,
}

/// Runs the command.
pub fn run(_args: &Args, _context: &Context) -> Result<i32, Failure> {
	not_built(NAME, PACKAGE)
}
