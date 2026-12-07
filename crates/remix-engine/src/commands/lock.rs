// `remix-engine lock --dir REMIX [--kit KIT] [--check]`: write or check `remix.lock.json`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine lock --dir REMIX [--kit KIT] [--check]`: write or check `remix.lock.json`.

use std::path::PathBuf;

use super::Context;
use crate::core::errors::Failure;
use crate::core::log::log;
use crate::disc::inf::py_path;
use crate::recipe::{lockfile, recipe};

/// The command's name on the command line.
pub const NAME: &str = "lock";
/// One line of help.
pub const HELP: &str =
	"write remix.lock.json, or with --check, name the first thing that drifted from it";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R3";
/// Whether it still answers "not built yet".
pub const STUB: bool = false;

/// The command's arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
	/// The remix folder.
	#[arg(long, value_name = "REMIX", required = true)]
	pub dir: PathBuf,
	/// The base kit (a KIT.tar or an unpacked folder).
	#[arg(long, value_name = "KIT")]
	pub kit: Option<PathBuf>,
	/// Write nothing; exit 1 naming the first drift from the lock.
	#[arg(long)]
	pub check: bool,
}

/// Runs the command.
pub fn run(args: &Args, context: &Context) -> Result<i32, Failure> {
	let kit = args.kit.as_deref().map(recipe::load_kit).transpose()?;
	if args.check {
		lockfile::check(&args.dir, kit.as_ref())?;
		log(
			"lock",
			&format!(
				"{} in {} matches the remix",
				lockfile::NAME,
				py_path(&args.dir)
			),
		);
		return Ok(0);
	}
	let path = lockfile::write(&args.dir, kit.as_ref(), &context.work, &context.policy)?;
	log("lock", &format!("wrote {}", py_path(&path)));
	Ok(0)
}
