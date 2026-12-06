// licences include and exclude: which sources go in the package.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix licences include ID...|--all` and `exclude ID...` set `[sources] include`. The journal
//! records the ids themselves, never `--all`, so a replay gives the same list.

use remix_model::ModelError;

use super::load;
use crate::cmd::{argv, edit_reply};
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

fn unknown(id: &str) -> CliError {
	CliError::from(ModelError::ItemMissing {
		name: id.to_string(),
	})
}

/// Adds sources to `[sources] include`, in the catalogue's order.
pub fn include(ctx: &Ctx, ids: Vec<String>, all: bool) -> Result<Reply, CliError> {
	let mut folder = ctx.open_folder(false)?;
	let recipe = load::read(&folder)?;
	let kit = load::require_kit(ctx, &folder)?;
	let catalogue = load::catalogue(&kit, &recipe)?;
	let wanted: Vec<String> = if all {
		catalogue
			.sources
			.iter()
			.map(|entry| entry.id.clone())
			.collect()
	} else {
		for id in &ids {
			catalogue.find(id).ok_or_else(|| unknown(id))?;
		}
		ids
	};
	let list: Vec<String> = catalogue
		.sources
		.iter()
		.map(|entry| entry.id.clone())
		.filter(|id| recipe.include.contains(id) || wanted.contains(id))
		.collect();
	let mut words = argv(&["licences", "include"]);
	words.extend(
		catalogue
			.sources
			.iter()
			.map(|entry| entry.id.clone())
			.filter(|id| wanted.contains(id)),
	);
	let change =
		folder.transaction(words.clone(), |tx| tx.set("sources.include", &array(&list)))?;
	Ok(edit_reply(&words, &change))
}

/// Takes sources out of `[sources] include`.
pub fn exclude(ctx: &Ctx, ids: Vec<String>) -> Result<Reply, CliError> {
	let mut folder = ctx.open_folder(false)?;
	let recipe = load::read(&folder)?;
	for id in &ids {
		if !recipe.include.contains(id) {
			return Err(unknown(id));
		}
	}
	let list: Vec<String> = recipe
		.include
		.iter()
		.filter(|id| !ids.contains(id))
		.cloned()
		.collect();
	let mut words = argv(&["licences", "exclude"]);
	words.extend(ids);
	let change =
		folder.transaction(words.clone(), |tx| tx.set("sources.include", &array(&list)))?;
	Ok(edit_reply(&words, &change))
}

/// A TOML array of strings.
fn array(list: &[String]) -> String {
	let items: Vec<String> = list.iter().map(|id| format!("\"{id}\"")).collect();
	format!("[{}]", items.join(", "))
}
