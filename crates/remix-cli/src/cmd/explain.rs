// explain: the resolved recipe and what the remix changes, from the engine.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix explain`: runs `remix-engine explain --dir D [--kit K] --json` and relays the document.

use std::ffi::OsString;

use remix_model::RemixFolder;
use serde_json::Value;

use crate::context::Ctx;
use crate::engine::Engine;
use crate::error::CliError;
use crate::output::Reply;

/// The `--dir` and `--kit` arguments the engine takes for this folder.
pub fn engine_args(ctx: &Ctx, folder: &RemixFolder) -> Vec<OsString> {
	let mut args = vec![
		OsString::from("--dir"),
		folder.root().as_os_str().to_os_string(),
	];
	if let Some(kit) = ctx.kit_path(folder) {
		args.push(OsString::from("--kit"));
		args.push(kit.into_os_string());
	}
	args
}

/// Runs `explain`.
pub fn run(ctx: &Ctx) -> Result<Reply, CliError> {
	let folder = ctx.open_folder(true)?;
	let engine = Engine::connect(ctx)?;
	let mut args = vec![OsString::from("explain")];
	args.extend(engine_args(ctx, &folder));
	args.push(OsString::from("--json"));
	let document = engine.run_json(ctx, "explain", &args)?;
	let mut human = String::new();
	if let Some(changes) = document.get("changes").and_then(Value::as_array) {
		if changes.is_empty() {
			human.push_str("This remix changes nothing on the disc.\n");
		}
		for change in changes {
			let text = |name: &str| change.get(name).and_then(Value::as_str).unwrap_or("");
			human.push_str(&format!(
				"{} = {}\n  {}",
				text("key"),
				text("value"),
				text("words")
			));
			if !text("where").is_empty() {
				human.push_str(&format!(" ({})", text("where")));
			}
			human.push('\n');
		}
	}
	if let Some(refused) = document.get("refused").and_then(Value::as_array) {
		for item in refused {
			let text = |name: &str| item.get(name).and_then(Value::as_str).unwrap_or("");
			human.push_str(&format!("Refused {}: {}\n", text("key"), text("message")));
		}
	}
	Ok(Reply::new(document, human))
}
