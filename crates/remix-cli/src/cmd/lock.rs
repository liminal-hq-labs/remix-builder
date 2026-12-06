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
use crate::context::Ctx;
use crate::engine::Engine;
use crate::error::CliError;
use crate::output::Reply;

/// Runs `lock`.
pub fn run(ctx: &Ctx) -> Result<Reply, CliError> {
	let folder = ctx.open_folder(true)?;
	let engine = Engine::connect(ctx)?;
	let lock = Ctx::lock_path(&folder);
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
