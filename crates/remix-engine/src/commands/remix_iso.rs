// `remix-engine remix-iso --dir REMIX --kit KIT --out STAGE [--install-cd] [--events FD]`: the remix disc.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine remix-iso --dir REMIX --kit KIT --out STAGE [--install-cd] [--events FD]`: the remix disc.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::Context;
use crate::core::errors::{EngineError, Failure};
use crate::core::events::Events;
use crate::core::log::log;
use crate::delta::build::{BuildResult, build as build_disc};
use crate::host::memory::Memory;

/// The command's name on the command line.
pub const NAME: &str = "remix-iso";
/// One line of help.
pub const HELP: &str = "build the remix disc from the fork disc and the base kit";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R5";
/// Whether it still answers "not built yet".
pub const STUB: bool = false;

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

/// Builds the remix disc of `remix_dir` on `kit` into `stage` (the Python API of `remix_iso.build`).
pub fn build(
	context: &Context,
	remix_dir: &Path,
	kit: &Path,
	stage: &Path,
	install_cd: bool,
	events: Option<&mut Events>,
) -> Result<BuildResult, EngineError> {
	build_disc(context, remix_dir, kit, stage, install_cd, events)
}

/// Makes the test install CD of a remix for `remix-verify`: the arguments are the remix folder, the kit, the stage folder and the work
/// folder; the answer is the install CD and its payload manifest.
pub fn build_install_cd(
	remix_dir: &Path,
	kit: &Path,
	stage: &Path,
	work: &Path,
) -> Result<(PathBuf, PathBuf), EngineError> {
	let context = Context::process(work.to_path_buf(), Arc::new(Memory::new()));
	let built = build(&context, remix_dir, kit, stage, true, None)?;
	let cd = built
		.install_cd
		.ok_or_else(|| EngineError::new("file.missing", "the build wrote no install CD"))?;
	Ok((cd, built.payload))
}

/// Runs the command.
pub fn run(args: &Args, context: &Context) -> Result<i32, Failure> {
	let mut events = Events::open(args.events.as_deref())?;
	match build(
		context,
		&args.dir,
		&args.kit,
		&args.out,
		args.install_cd,
		events.as_mut(),
	) {
		Ok(result) => {
			log(
				"remix-iso",
				&format!(
					"wrote {} (nonce {}, {})",
					crate::disc::inf::py_path(&result.iso),
					result.nonce,
					result.writer
				),
			);
			Ok(0)
		}
		Err(error) => {
			if let Some(events) = events.as_mut() {
				let _ = events.engine_error(&error);
				let _ = events.done("failed", None);
			}
			Err(error.into())
		}
	}
}
