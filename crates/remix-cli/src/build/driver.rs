// What `build` and `verify` share: the end of a run, the kit and the engine's arguments.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Shared steps of the two streaming commands.

use std::ffi::OsString;
use std::path::Path;

use remix_events::Outcome;
use remix_model::RemixFolder;
use remix_model::kit::KitFiles;

use super::Stop;
use super::cancel::Cancel;
use super::preflight::{self, KitState};
use super::relay::Reporter;
use super::spawn::{Mode, run_engine};
use crate::context::Ctx;
use crate::engine::Engine;
use crate::error::CliError;
use crate::output::Reply;

/// Ends a run: the `error` event when it is not on the stream yet, then the one `done`. Returns the
/// reply that carries the exit code.
pub fn end(reporter: &mut Reporter, result: Result<Outcome, Stop>, receipt: Option<&str>) -> Reply {
	match result {
		Ok(outcome) => {
			reporter.done(outcome, receipt);
			Reply::streamed(0)
		}
		Err(Stop::Cancelled) => {
			reporter.done(Outcome::Cancelled, None);
			Reply::streamed(130)
		}
		Err(Stop::Failed { error, emitted }) => {
			if !emitted {
				reporter.error(&error);
			}
			reporter.done(Outcome::Failed, None);
			Reply::streamed(error.exit_code())
		}
	}
}

/// A run that failed before it could start (no folder to write in): the error, then `done`.
pub fn abort(ctx: &Ctx, events: bool, error: CliError) -> Reply {
	let mut reporter = Reporter::new(ctx.json || events, 1);
	end(
		&mut reporter,
		Err(Stop::Failed {
			error,
			emitted: false,
		}),
		None,
	)
}

/// The kit for this folder's disc: the named one, the cached one, or one made now with
/// `remix-engine kit`. Its own sums and its disc are checked.
pub fn ensure_kit(
	reporter: &mut Reporter,
	ctx: &Ctx,
	engine: &Engine,
	folder: &RemixFolder,
	cancel: &Cancel,
) -> Result<(KitFiles, std::path::PathBuf), Stop> {
	let base = folder.base();
	let path = match preflight::kit_state(ctx, folder) {
		KitState::Found(path) => path,
		KitState::Missing(path) => {
			return Err(CliError::new(
				"kit.missing",
				format!("the kit {} is not here", path.display()),
			)
			.arg("path", path.display().to_string())
			.into());
		}
		KitState::Make(path) => {
			if let Some(parent) = path.parent() {
				std::fs::create_dir_all(parent)
					.map_err(|error| remix_model::ModelError::io(parent, error))?;
			}
			reporter.log("Making the base kit from the disc; it is kept for the next build.");
			let args = vec![
				OsString::from("kit"),
				OsString::from("--iso"),
				base.iso_path.as_os_str().to_os_string(),
				OsString::from("--out"),
				path.as_os_str().to_os_string(),
			];
			if let Err(stop) = run_engine(reporter, engine, ctx, "kit", &args, Mode::Plain, cancel)
			{
				let _ = std::fs::remove_file(&path);
				return Err(stop);
			}
			path
		}
	};
	let kit = KitFiles::open(&path).map_err(CliError::from)?;
	kit.check_disc(&base.iso_sha256).map_err(CliError::from)?;
	Ok((kit, path))
}

/// `--dir D --kit K` for an engine command.
pub fn dir_and_kit(folder: &RemixFolder, kit: &Path) -> Vec<OsString> {
	vec![
		OsString::from("--dir"),
		folder.root().as_os_str().to_os_string(),
		OsString::from("--kit"),
		kit.as_os_str().to_os_string(),
	]
}
