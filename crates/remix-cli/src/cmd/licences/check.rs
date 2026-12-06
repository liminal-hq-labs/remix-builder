// licences check: the LIC-* checks over a licence package.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix licences check [DIR]` runs `remix_licence::check` on `DIR` (default `out/licences/`).
//! The kit's file listings are used when a kit is there. Exit 1 when a check failed.

use std::path::PathBuf;

use remix_licence::{PackageInput, try_check};
use serde_json::json;

use super::load;
use crate::cmd::absolute;
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

/// Checks a package folder.
pub fn run(ctx: &Ctx, package: Option<PathBuf>) -> Result<Reply, CliError> {
	let folder = ctx.open_folder(true)?;
	let recipe = load::read(&folder)?;
	let kit = load::kit(ctx, &folder)?;
	let package = match package {
		Some(path) => absolute(&path),
		None => folder.root().join("out").join("licences"),
	};
	let facts = recipe.facts(folder.root());

	// The kit's listings are bytes in a tar; the checker reads files, so they go in a folder of ours.
	let scratch = ctx
		.work
		.join("tmp")
		.join(format!("licences-check-{}", std::process::id()));
	let mut disc_tree = None;
	let mut cab_tree = None;
	if let Some(kit) = &kit {
		std::fs::create_dir_all(&scratch).map_err(|error| {
			CliError::new("folder.unsafe", format!("{}: {error}", scratch.display()))
				.arg("path", scratch.display().to_string())
				.arg("reason", error.to_string())
		})?;
		for (name, slot) in [
			("disc-tree.json", &mut disc_tree),
			("cab-tree.json", &mut cab_tree),
		] {
			if let Some(bytes) = kit.file(name) {
				let path = scratch.join(name);
				if std::fs::write(&path, bytes).is_ok() {
					*slot = Some(path);
				}
			}
		}
	}
	let input = PackageInput {
		package: &package,
		disc_tree: disc_tree.as_deref(),
		cab_tree: cab_tree.as_deref(),
		disc_notices: None,
		facts: &facts,
	};
	let outcome = try_check(&input);
	if scratch.starts_with(&ctx.work) && scratch.exists() {
		let _ = std::fs::remove_dir_all(&scratch);
	}
	let report = outcome.map_err(|error| {
		CliError::new("licence.package", error.to_string())
			.arg("path", package.display().to_string())
	})?;

	let mut human = String::new();
	for finding in &report.failures {
		human.push_str(&format!(
			"FAIL {}  {}\n  {}\n",
			finding.code, finding.subject, finding.text
		));
	}
	for finding in &report.warnings {
		human.push_str(&format!(
			"warn {}  {}\n  {}\n",
			finding.code, finding.subject, finding.text
		));
	}
	human.push_str(if report.is_ok() {
		"The licence package passes every check.\n"
	} else {
		"The licence package fails a check. That is the tool's own part; please report it.\n"
	});
	let mut reply = Reply::new(
		json!({
			"package": package.display().to_string(),
			"failures": report.failures,
			"warnings": report.warnings,
		}),
		human,
	);
	reply.exit = u8::from(!report.is_ok());
	Ok(reply)
}
