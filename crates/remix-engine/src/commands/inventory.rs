// `remix-engine inventory --kit KIT [--dir REMIX] --out FILE`: `inventory.json`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine inventory --kit KIT [--dir REMIX] --out FILE`: `inventory.json`.

use std::path::PathBuf;

use super::{Context, not_built};
use crate::core::errors::Failure;

/// The command's name on the command line.
pub const NAME: &str = "inventory";
/// One line of help.
pub const HELP: &str = "write the licence inventory of the base kit, and of a remix on it";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R4";
/// Whether it still answers "not built yet".
pub const STUB: bool = true;

/// The command's arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
	/// The base kit (a KIT.tar or an unpacked folder).
	#[arg(long, value_name = "KIT", required = true)]
	pub kit: PathBuf,
	/// A remix folder, to add its components and files.
	#[arg(long, value_name = "REMIX")]
	pub dir: Option<PathBuf>,
	/// Where to write inventory.json.
	#[arg(long, value_name = "FILE", required = true)]
	pub out: PathBuf,
	/// The fork's checkout, read with git show at the kit's commit (never changed).
	#[arg(long, value_name = "DIR")]
	pub fork: Option<PathBuf>,
	/// The kit's disc, for a kit that has no disc-tree.json or cab-tree.json yet.
	#[arg(long, value_name = "ISO")]
	pub iso: Option<PathBuf>,
}

/// Runs the command.
pub fn run(_args: &Args, _context: &Context) -> Result<i32, Failure> {
	not_built(NAME, PACKAGE)
}
