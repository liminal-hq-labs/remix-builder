// lock: write remix.lock.json by running the engine.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix lock`: the engine writes `remix.lock.json`; `remix` hashes it for its own result and
//! records the schema the folder now agrees with.

use std::ffi::OsString;

use remix_model::hash_file;
use remix_model::{Schema, layout};
use serde_json::json;

use super::explain::engine_args;
use crate::build::preflight::{self, KitState};
use crate::context::Ctx;
use crate::engine::Engine;
use crate::error::CliError;
use crate::output::Reply;

/// The lock records the kit's hash, so a disc whose kit is not made yet gets it made first;
/// otherwise the first build makes the kit, finds the lock out of date and stops. A failure here
/// is left for the build to report.
fn make_kit_first(ctx: &Ctx, folder: &remix_model::RemixFolder, engine: &Engine) {
	let KitState::Make(path) = preflight::kit_state(ctx, folder) else {
		return;
	};
	let iso = folder.base().iso_path;
	if !iso.is_file() {
		return;
	}
	if let Some(parent) = path.parent()
		&& std::fs::create_dir_all(parent).is_err()
	{
		return;
	}
	let args = vec![
		OsString::from("kit"),
		OsString::from("--iso"),
		iso.into_os_string(),
		OsString::from("--out"),
		path.as_os_str().to_os_string(),
	];
	// A kit that cannot be made is the build's to report, in its own words.
	if engine.run(ctx, "kit", &args).is_err() {
		let _ = std::fs::remove_file(&path);
	}
}

/// Runs `lock`.
pub fn run(ctx: &Ctx) -> Result<Reply, CliError> {
	let folder = ctx.open_folder(true)?;
	let engine = Engine::connect(ctx)?;
	let lock = Ctx::lock_path(&folder);
	make_kit_first(ctx, &folder, &engine);
	let before = hash_file(&lock).ok().map(|(sum, _)| sum);
	let mut args = vec![OsString::from("lock")];
	args.extend(engine_args(ctx, &folder));
	engine.run(ctx, "lock", &args)?;
	let (sha256, _) = hash_file(&lock).map_err(|_| {
		CliError::new(
			"engine.failed",
			"remix-engine lock did not write remix.lock.json",
		)
		.arg("detail", "remix-engine lock did not write remix.lock.json.")
	})?;
	let digest = folder.root().join(layout::SCHEMA_DIGEST);
	std::fs::write(&digest, format!("{}\n", Schema::embedded().sha256()))
		.map_err(|error| remix_model::ModelError::io(&digest, error))?;
	let changed = before.as_deref() != Some(sha256.as_str());
	let human = if changed {
		format!("Wrote remix.lock.json ({sha256})\n")
	} else {
		"remix.lock.json is already up to date.\n".to_string()
	};
	Ok(Reply::new(
		json!({"lock": layout::LOCK, "sha256": sha256, "changed": changed}),
		human,
	))
}
