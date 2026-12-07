// `remix-engine remix-verify --dir REMIX --kit KIT --build STAGE --out DIR [--events FD]`: the test boot.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine remix-verify --dir REMIX --kit KIT --build STAGE --out DIR [--events FD]`: the test boot.

use std::path::PathBuf;

use super::{Context, not_built};
use crate::core::errors::Failure;

/// The command's name on the command line.
pub const NAME: &str = "remix-verify";
/// One line of help.
pub const HELP: &str = "test-boot the remix disc under QEMU and check what it installed";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R6";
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
	/// The folder `remix-iso --install-cd` wrote into.
	#[arg(long, value_name = "STAGE", required = true)]
	pub build: PathBuf,
	/// The folder the report, screenshots and logs go into.
	#[arg(long, value_name = "DIR", required = true)]
	pub out: PathBuf,
	/// Write event lines to this file descriptor; - is standard output.
	#[arg(long, value_name = "FD")]
	pub events: Option<String>,
	/// Keep the installed disk in the work folder's vm/ after the run.
	#[arg(long)]
	pub keep_disk: bool,
	/// Run without KVM, which is very slow, instead of failing with kvm.absent.
	#[arg(long)]
	pub allow_tcg: bool,
	/// How long each stage may run (default 1,800 with KVM).
	#[arg(long, value_name = "SECONDS", value_parser = crate::cli::parse_int, allow_negative_numbers = true)]
	pub timeout: Option<i64>,
}

/// Runs the command.
pub fn run(_args: &Args, _context: &Context) -> Result<i32, Failure> {
	not_built(NAME, PACKAGE)
}
