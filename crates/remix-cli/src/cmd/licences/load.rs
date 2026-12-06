// What the licence commands read: the recipe, the kit and its catalogue.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The recipe's licence facts, the kit when there is one, and the catalogue of sources.

use std::path::Path;

use remix_licence::inventory::Inventory;
use remix_licence::{Distribution, RecipeFacts, UserComponent, UserFile};
use remix_model::RemixFolder;
use remix_model::kit::KitFiles;
use remix_sources::Catalogue;

use crate::context::Ctx;
use crate::error::CliError;

/// A `[[components]]` entry.
#[derive(Clone, Debug, Default)]
pub struct Component {
	pub id: String,
	pub name: Option<String>,
	pub licence: Option<String>,
	pub licence_files: Vec<String>,
	pub source: Option<String>,
	pub source_note: Option<String>,
}

/// A `[[files]]` entry.
#[derive(Clone, Debug)]
pub struct FileItem {
	pub dest: String,
	pub source: String,
	pub component: Option<String>,
}

/// A `[[wallpapers.extra]]` entry.
#[derive(Clone, Debug)]
pub struct WallpaperItem {
	pub name: String,
	pub source: String,
	pub component: Option<String>,
}

/// What the licence commands need from `remix.toml`.
#[derive(Clone, Debug, Default)]
pub struct Recipe {
	pub distribution: Distribution,
	pub contact: Option<String>,
	pub include: Vec<String>,
	pub components: Vec<Component>,
	pub files: Vec<FileItem>,
	pub wallpapers: Vec<WallpaperItem>,
}

fn text(table: &toml::Table, key: &str) -> Option<String> {
	table
		.get(key)
		.and_then(toml::Value::as_str)
		.map(str::trim)
		.filter(|value| !value.is_empty())
		.map(str::to_string)
}

fn tables<'a>(root: &'a toml::Table, path: &[&str]) -> Vec<&'a toml::Table> {
	let mut table = root;
	for (index, part) in path.iter().enumerate() {
		match table.get(*part) {
			Some(toml::Value::Table(next)) if index + 1 < path.len() => table = next,
			Some(toml::Value::Array(list)) if index + 1 == path.len() => {
				return list.iter().filter_map(toml::Value::as_table).collect();
			}
			_ => return Vec::new(),
		}
	}
	Vec::new()
}

/// Reads the facts out of the folder's recipe.
pub fn read(folder: &RemixFolder) -> Result<Recipe, CliError> {
	let root: toml::Table = folder
		.recipe_text()
		.parse()
		.map_err(|error: toml::de::Error| {
			CliError::new(
				"key.invalid",
				format!("remix.toml is not readable: {error}"),
			)
		})?;
	let mut recipe = Recipe::default();
	if let Some(toml::Value::Table(remix)) = root.get("remix") {
		recipe.contact = text(remix, "contact");
		recipe.distribution = match text(remix, "distribution").as_deref() {
			Some("public") => Distribution::Public,
			Some("commercial") => Distribution::Commercial,
			_ => Distribution::Private,
		};
	}
	if let Some(toml::Value::Table(sources)) = root.get("sources")
		&& let Some(toml::Value::Array(list)) = sources.get("include")
	{
		recipe.include = list
			.iter()
			.filter_map(|value| value.as_str().map(str::to_string))
			.collect();
	}
	for table in tables(&root, &["components"]) {
		let Some(id) = text(table, "id") else {
			continue;
		};
		let licence_files = match table.get("licence_files") {
			Some(toml::Value::Array(list)) => list
				.iter()
				.filter_map(toml::Value::as_str)
				.map(|path| path.rsplit('/').next().unwrap_or(path).to_string())
				.collect(),
			_ => Vec::new(),
		};
		recipe.components.push(Component {
			id,
			name: text(table, "name"),
			licence: text(table, "licence"),
			licence_files,
			source: text(table, "source"),
			source_note: text(table, "source_note"),
		});
	}
	for table in tables(&root, &["files"]) {
		if let Some(dest) = text(table, "destination") {
			recipe.files.push(FileItem {
				dest,
				source: text(table, "source").unwrap_or_default(),
				component: text(table, "component"),
			});
		}
	}
	for table in tables(&root, &["wallpapers", "extra"]) {
		if let Some(name) = text(table, "name") {
			recipe.wallpapers.push(WallpaperItem {
				name,
				source: text(table, "source").unwrap_or_default(),
				component: text(table, "component"),
			});
		}
	}
	Ok(recipe)
}

impl Recipe {
	/// The component with this id.
	pub fn component(&self, id: &str) -> Option<&Component> {
		self.components.iter().find(|component| component.id == id)
	}

	/// The facts `remix-licence` reads. `root` is the remix folder, for the files' bytes.
	pub fn facts(&self, root: &Path) -> RecipeFacts {
		let mut user_files: Vec<UserFile> = self
			.files
			.iter()
			.map(|file| UserFile {
				path: format!("files/{}", file.dest),
				component: file.component.clone(),
				source: Some(root.join(&file.source)),
			})
			.collect();
		user_files.extend(self.wallpapers.iter().map(|wallpaper| UserFile {
			path: if wallpaper.source.is_empty() {
				format!("wallpapers/{}", wallpaper.name)
			} else {
				wallpaper.source.clone()
			},
			component: wallpaper.component.clone(),
			source: None,
		}));
		RecipeFacts {
			distribution: self.distribution,
			contact: self.contact.clone(),
			sources_include: self.include.clone(),
			user_components: self
				.components
				.iter()
				.map(|component| UserComponent {
					id: component.id.clone(),
					licence: component.licence.clone(),
					source_note: component.source_note.clone(),
					licence_files: component.licence_files.clone(),
				})
				.collect(),
			user_files,
		}
	}
}

/// The kit the folder names or `remix` made, when there is one. A kit the folder names and that is
/// not there is `kit.missing`.
pub fn kit(ctx: &Ctx, folder: &RemixFolder) -> Result<Option<KitFiles>, CliError> {
	let base = folder.base();
	if let Some(named) = &base.kit_path
		&& !named.is_file()
	{
		return Err(CliError::new(
			"kit.missing",
			format!("the kit {} is not there", named.display()),
		)
		.arg("path", named.display().to_string()));
	}
	match ctx.kit_path(folder) {
		Some(path) => Ok(Some(KitFiles::open(&path)?)),
		None => Ok(None),
	}
}

/// The kit, or `kit.missing` with the advice to build once.
pub fn require_kit(ctx: &Ctx, folder: &RemixFolder) -> Result<KitFiles, CliError> {
	kit(ctx, folder)?.ok_or_else(|| {
		let expected = ctx
			.work
			.join("kits")
			.join(format!("{}.tar", folder.base().iso_sha256));
		let mut error = CliError::new("kit.missing", "there is no base kit yet");
		error.human = Some(
			"there is no base kit for this remix yet; run `remix build` once to make it, or point the folder at one with [base] kit_path"
				.to_string(),
		);
		error.arg("path", expected.display().to_string())
	})
}

/// The kit's catalogue, with the remix folder added covering the user's components.
pub fn catalogue(kit: &KitFiles, recipe: &Recipe) -> Result<Catalogue, CliError> {
	let bytes = kit.file("sources.json").ok_or_else(|| {
		CliError::new("kit.mismatch", "the kit has no sources.json")
			.arg("detail", "the kit has no sources.json")
	})?;
	let catalogue = Catalogue::from_json(bytes).map_err(|error| {
		CliError::new("kit.mismatch", error.to_string()).arg("detail", error.to_string())
	})?;
	Ok(catalogue.with_remix_folder(
		recipe
			.components
			.iter()
			.map(|component| component.id.clone())
			.collect(),
	))
}

/// The kit's inventory, or an empty one (the warnings read only the user's side of it).
pub fn inventory(kit: Option<&KitFiles>) -> Result<Inventory, CliError> {
	if let Some(bytes) = kit.and_then(|kit| kit.file("inventory.json")) {
		let text = String::from_utf8_lossy(bytes);
		return Inventory::from_json(&text).map_err(|error| {
			CliError::new("kit.mismatch", error.to_string()).arg("detail", error.to_string())
		});
	}
	Ok(Inventory {
		schema: 1,
		from: "none".to_string(),
		components: Vec::new(),
		files: Vec::new(),
		undeclared: Vec::new(),
	})
}

/// A size for people: `45.3 MiB`.
pub fn human_bytes(bytes: u64) -> String {
	const UNITS: [&str; 5] = ["bytes", "KiB", "MiB", "GiB", "TiB"];
	let mut value = bytes as f64;
	let mut unit = 0;
	while value >= 1024.0 && unit < UNITS.len() - 1 {
		value /= 1024.0;
		unit += 1;
	}
	if unit == 0 {
		format!("{bytes} bytes")
	} else {
		format!("{value:.1} {}", UNITS[unit])
	}
}

/// The free space where `path` would be written.
pub fn free_bytes(path: &Path) -> u64 {
	let mut probe = path.to_path_buf();
	while !probe.exists() && probe.pop() {}
	nix::sys::statvfs::statvfs(&probe)
		.map(|stat| stat.blocks_available() * stat.fragment_size())
		.unwrap_or(0)
}
