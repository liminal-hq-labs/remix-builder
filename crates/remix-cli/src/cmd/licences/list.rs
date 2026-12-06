// licences list: every component and, with --files, every file.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix licences list [--files]`.

use std::collections::BTreeSet;

use remix_licence::inventory::Origin;
use serde_json::{Value, json};

use super::load;
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

/// Lists the base's components (from the kit's inventory) and the remix's own.
pub fn run(ctx: &Ctx, files: bool) -> Result<Reply, CliError> {
	let folder = ctx.open_folder(true)?;
	let recipe = load::read(&folder)?;
	let kit = load::kit(ctx, &folder)?;
	let inventory = load::inventory(kit.as_ref())?;

	// What the included sources cover: the ids the licence package will carry the source of.
	let mut packaged: BTreeSet<String> = BTreeSet::new();
	if let Some(kit) = &kit {
		let catalogue = load::catalogue(kit, &recipe)?;
		for id in &recipe.include {
			if let Some(entry) = catalogue.find(id) {
				packaged.extend(entry.covers.iter().cloned());
			}
		}
	}

	let mut components = Vec::new();
	let mut human = String::new();
	for component in inventory
		.components
		.iter()
		.filter(|component| component.origin != Origin::Remix)
	{
		let source = component.source.clone().unwrap_or_default();
		human.push_str(&format!(
			"{:<24} {:<28} {}{}\n",
			component.id,
			component.licence,
			if source.is_empty() {
				"no source pointer"
			} else {
				&source
			},
			if packaged.contains(&component.id) {
				"  [source packaged]"
			} else {
				""
			}
		));
		components.push(json!({
			"id": component.id,
			"name": component.name,
			"licence": component.licence,
			"origin": serde_json::to_value(component.origin).unwrap_or(Value::Null),
			"source": component.source,
			"packaged": packaged.contains(&component.id),
			"shipped_by": "tool",
		}));
	}
	for component in &recipe.components {
		let source = component
			.source
			.clone()
			.or_else(|| component.source_note.clone());
		let licence = component
			.licence
			.clone()
			.unwrap_or_else(|| "undeclared".to_string());
		let packaged_here = recipe.include.iter().any(|id| id == "remix-folder");
		human.push_str(&format!(
			"{:<24} {:<28} {}{}\n",
			component.id,
			licence,
			source.as_deref().unwrap_or("no source note"),
			if packaged_here {
				"  [source packaged]"
			} else {
				""
			}
		));
		components.push(json!({
			"id": component.id,
			"name": component.name.clone().unwrap_or_else(|| component.id.clone()),
			"licence": licence,
			"origin": "remix",
			"source": source,
			"packaged": packaged_here,
			"shipped_by": "you",
		}));
	}
	if components.is_empty() {
		human.push_str("No components yet. Add one with `remix add component`.\n");
	}

	let mut data = json!({"components": components});
	if files {
		let mut listed = Vec::new();
		human.push_str("\nFiles\n");
		let describe = |component: Option<&str>| {
			let found = component.and_then(|id| recipe.component(id));
			(
				found.and_then(|c| c.licence.clone()),
				found.and_then(|c| c.source_note.clone().or_else(|| c.source.clone())),
			)
		};
		for file in &recipe.files {
			let (licence, note) = describe(file.component.as_deref());
			human.push_str(&format!(
				"{:<40} {:<20} {}\n",
				file.dest,
				file.component.as_deref().unwrap_or("-"),
				licence.as_deref().unwrap_or("licence not declared")
			));
			listed.push(json!({
				"dest": file.dest,
				"kind": "file",
				"component": file.component,
				"licence": licence,
				"source_note": note,
			}));
		}
		for wallpaper in &recipe.wallpapers {
			let (licence, note) = describe(wallpaper.component.as_deref());
			human.push_str(&format!(
				"{:<40} {:<20} {}\n",
				wallpaper.name,
				wallpaper.component.as_deref().unwrap_or("-"),
				licence.as_deref().unwrap_or("licence not declared")
			));
			listed.push(json!({
				"dest": wallpaper.name,
				"kind": "wallpaper",
				"component": wallpaper.component,
				"licence": licence,
				"source_note": note,
			}));
		}
		if listed.is_empty() {
			human.push_str("No files of your own.\n");
		}
		data["files"] = Value::Array(listed);
	}
	Ok(Reply::new(data, human))
}
