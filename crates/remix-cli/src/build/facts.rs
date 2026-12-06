// The recipe's facts for the licence checker and the warnings, read from remix.toml.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `RecipeFacts` from the recipe: the distribution, the contact, the sources to package, the
//! user's components and the user's files. `remix-licence` takes plain facts and never reads the
//! recipe itself (RMX-35).

use std::path::Path;

use remix_licence::{Distribution, RecipeFacts, UserComponent, UserFile};

/// The facts in the recipe text; the folder's root says where the user's files are.
pub fn from_recipe(recipe: &str, root: &Path) -> RecipeFacts {
	let table: toml::Table = recipe.parse().unwrap_or_default();
	let text = |table: &toml::Table, key: &str| {
		table
			.get(key)
			.and_then(toml::Value::as_str)
			.map(str::to_string)
	};
	let remix = table.get("remix").and_then(toml::Value::as_table);
	let distribution = match remix
		.and_then(|remix| text(remix, "distribution"))
		.as_deref()
	{
		Some("public") => Distribution::Public,
		Some("commercial") => Distribution::Commercial,
		_ => Distribution::Private,
	};
	let sources_include = table
		.get("sources")
		.and_then(toml::Value::as_table)
		.and_then(|sources| sources.get("include"))
		.and_then(toml::Value::as_array)
		.map(|list| {
			list.iter()
				.filter_map(|value| value.as_str().map(str::to_string))
				.collect()
		})
		.unwrap_or_default();
	let entries = |name: &str| -> Vec<toml::Table> {
		table
			.get(name)
			.and_then(toml::Value::as_array)
			.map(|list| {
				list.iter()
					.filter_map(|value| value.as_table().cloned())
					.collect()
			})
			.unwrap_or_default()
	};
	let user_components = entries("components")
		.iter()
		.filter_map(|entry| {
			Some(UserComponent {
				id: text(entry, "id")?,
				licence: text(entry, "licence"),
				source_note: text(entry, "source_note"),
				licence_files: entry
					.get("licence_files")
					.and_then(toml::Value::as_array)
					.map(|list| {
						list.iter()
							.filter_map(toml::Value::as_str)
							.map(|path| path.rsplit('/').next().unwrap_or(path).to_string())
							.collect()
					})
					.unwrap_or_default(),
			})
		})
		.collect();
	let user_files = entries("files")
		.iter()
		.filter_map(|entry| {
			let source = text(entry, "source")?;
			Some(UserFile {
				source: Some(root.join(&source)),
				path: source,
				component: text(entry, "component"),
			})
		})
		.collect();
	RecipeFacts {
		distribution,
		contact: remix.and_then(|remix| text(remix, "contact")),
		sources_include,
		user_components,
		user_files,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_facts_come_from_the_recipe() {
		let recipe = r#"
[remix]
title = "Sunset"
distribution = "public"
contact = "me@example.invalid"

[sources]
include = ["reactos"]

[[components]]
id = "sunset-tools"
licence = "MIT"
source_note = "included"
licence_files = ["licences/sunset-tools/LICENSE-MIT"]

[[files]]
source = "files/Sunset/NOTES.TXT"
destination = "Sunset/NOTES.TXT"
component = "sunset-tools"
"#;
		let facts = from_recipe(recipe, Path::new("/r"));
		assert_eq!(facts.distribution, Distribution::Public);
		assert_eq!(facts.contact.as_deref(), Some("me@example.invalid"));
		assert_eq!(facts.sources_include, ["reactos"]);
		assert_eq!(facts.user_components[0].licence_files, ["LICENSE-MIT"]);
		assert_eq!(facts.user_files[0].path, "files/Sunset/NOTES.TXT");
		assert_eq!(
			facts.user_files[0].source.as_deref(),
			Some(Path::new("/r/files/Sunset/NOTES.TXT"))
		);
	}

	#[test]
	fn an_empty_recipe_is_a_private_remix() {
		let facts = from_recipe("", Path::new("/r"));
		assert_eq!(facts.distribution, Distribution::Private);
		assert!(facts.sources_include.is_empty());
	}
}
