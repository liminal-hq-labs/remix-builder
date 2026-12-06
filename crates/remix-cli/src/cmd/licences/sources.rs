// licences sources: the packageable sources, their sizes and their state.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix licences sources`.

use remix_sources::{Cache, CacheState, SourceEntry, plan};
use serde_json::json;

use super::load::{self, human_bytes};
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

/// The word for where a source stands.
pub fn state_word(entry: &SourceEntry, cache: &Cache) -> &'static str {
	if entry.is_remix_folder() {
		return "local";
	}
	match cache.state(entry) {
		CacheState::Fetched => "fetched",
		CacheState::Partial(_) => "partial",
		CacheState::Missing => "missing",
		CacheState::NotAvailable => "not-available",
	}
}

/// Lists every source with its size and state, and what the included ones weigh.
pub fn run(ctx: &Ctx) -> Result<Reply, CliError> {
	let folder = ctx.open_folder(true)?;
	let recipe = load::read(&folder)?;
	let kit = load::require_kit(ctx, &folder)?;
	let catalogue = load::catalogue(&kit, &recipe)?;
	let cache = Cache::new(&ctx.work);
	let included: Vec<&SourceEntry> = catalogue
		.sources
		.iter()
		.filter(|entry| recipe.include.contains(&entry.id))
		.collect();
	let free = load::free_bytes(&ctx.work);
	let sizes = plan(&included, &cache, free);

	let mut rows = Vec::new();
	let mut human = String::new();
	for entry in &catalogue.sources {
		let is_included = recipe.include.contains(&entry.id);
		let state = state_word(entry, &cache);
		human.push_str(&format!(
			"[{}] {:<22} {:>11}  {:<13} {}\n",
			if is_included { "x" } else { " " },
			entry.id,
			entry
				.size
				.map(human_bytes)
				.unwrap_or_else(|| "-".to_string()),
			state,
			entry
				.url
				.as_deref()
				.unwrap_or("made from your remix folder at build time")
		));
		rows.push(json!({
			"id": entry.id,
			"name": entry.name,
			"size": entry.size,
			"url": entry.url,
			"sha256": entry.sha256,
			"state": state,
			"included": is_included,
		}));
	}
	human.push_str(&format!(
		"\nIncluded: {}. To download: {}. Free after: {}.\n",
		human_bytes(sizes.total),
		human_bytes(sizes.to_fetch),
		if sizes.free_after < 0 {
			format!("short by {}", human_bytes(sizes.free_after.unsigned_abs()))
		} else {
			human_bytes(sizes.free_after as u64)
		}
	));
	if !sizes.unknown.is_empty() {
		human.push_str(&format!(
			"Sizes not measured yet for: {}.\n",
			sizes.unknown.join(", ")
		));
	}
	Ok(Reply::new(
		json!({
			"sources": rows,
			"total_included_bytes": sizes.total,
			"to_fetch_bytes": sizes.to_fetch,
			"free_bytes": free,
		}),
		human,
	))
}
