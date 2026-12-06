// licences warnings: what the remix's own files raise, never an error.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix licences warnings` always exits 0 and says it is not legal advice (RMX-42).

use remix_licence::{NOT_LEGAL_ADVICE, warnings};
use serde_json::json;

use super::load;
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

/// The warnings for the recipe as it stands, before any build.
pub fn run(ctx: &Ctx) -> Result<Reply, CliError> {
	let folder = ctx.open_folder(true)?;
	let recipe = load::read(&folder)?;
	let kit = load::kit(ctx, &folder)?;
	let inventory = load::inventory(kit.as_ref())?;
	let found = warnings(&recipe.facts(folder.root()), &inventory);
	let mut human = String::new();
	if found.is_empty() {
		human.push_str("No warnings.\n");
	}
	for finding in &found {
		human.push_str(&format!(
			"{}  {}\n  {}\n",
			finding.code, finding.subject, finding.text
		));
	}
	human.push('\n');
	human.push_str(NOT_LEGAL_ADVICE);
	human.push('\n');
	Ok(Reply::new(
		json!({"not_legal_advice": NOT_LEGAL_ADVICE, "warnings": found}),
		human,
	))
}
