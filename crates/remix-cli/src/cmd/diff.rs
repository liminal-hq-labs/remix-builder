// diff: the recipe against the base, and the disc's files from the last build.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix diff [--against base|DIR]`. The recipe part is computed here from `remix.toml` and the
//! schema's defaults; the file part is the `disc` section of the last build's payload manifest
//! (`out/NAME.payload.json`), `null` before a build.

use std::path::Path;

use remix_model::{RemixFolder, layout, recipe_diff};
use serde_json::{Value, json};

use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

fn payload_files(folder: &RemixFolder) -> Value {
	let out = folder.root().join(layout::OUT);
	let Ok(entries) = std::fs::read_dir(&out) else {
		return Value::Null;
	};
	let mut manifests: Vec<_> = entries
		.flatten()
		.map(|entry| entry.path())
		.filter(|path| {
			path.file_name()
				.is_some_and(|name| name.to_string_lossy().ends_with(".payload.json"))
		})
		.collect();
	manifests.sort();
	let Some(path) = manifests.first() else {
		return Value::Null;
	};
	let Ok(text) = std::fs::read_to_string(path) else {
		return Value::Null;
	};
	let Ok(manifest) = serde_json::from_str::<Value>(&text) else {
		return Value::Null;
	};
	let disc = manifest.get("disc").cloned().unwrap_or(Value::Null);
	let list = |name: &str| -> Vec<Value> {
		disc.get(name)
			.and_then(Value::as_array)
			.map(|items| {
				items
					.iter()
					.map(|item| match item {
						Value::String(path) => json!({"path": path}),
						other => json!({"path": other.get("path"), "size": other.get("size")}),
					})
					.collect()
			})
			.unwrap_or_default()
	};
	json!({"added": list("added"), "changed": list("changed"), "removed": list("removed")})
}

/// Runs `diff`.
pub fn run(ctx: &Ctx, against: Option<&str>) -> Result<Reply, CliError> {
	let folder = ctx.open_folder(true)?;
	let doc = folder.document()?;
	let other = match against {
		None | Some("base") => None,
		Some(path) => {
			let other = remix_model::RemixFolder::open(Path::new(path))?;
			Some(other.document()?)
		}
	};
	let recipe = recipe_diff(folder.schema(), &doc, other.as_ref());
	let files = payload_files(&folder);
	let mut human = String::new();
	for op in &recipe {
		let text = |name: &str| match &op[name] {
			Value::String(s) => s.clone(),
			Value::Null => "(not set)".to_string(),
			other => other.to_string(),
		};
		match op["op"].as_str() {
			Some("set") => human.push_str(&format!(
				"set {}: {} → {}\n",
				text("key"),
				text("base"),
				text("remix")
			)),
			Some(verb) => human.push_str(&format!("{verb} {}: {}\n", text("key"), text("name"))),
			None => {}
		}
	}
	if recipe.is_empty() {
		human.push_str("The recipe sets nothing different from the base.\n");
	}
	match files.as_object() {
		Some(map) => {
			for (kind, items) in map {
				for item in items.as_array().into_iter().flatten() {
					human.push_str(&format!("{kind} {}\n", item["path"].as_str().unwrap_or("")));
				}
			}
		}
		None => human.push_str("No build yet, so the disc's files are not compared.\n"),
	}
	Ok(Reply::new(json!({"recipe": recipe, "files": files}), human))
}
